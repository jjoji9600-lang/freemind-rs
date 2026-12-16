//! T70：后台异步任务基础设施（加载 / 保存 / 导出的一次性工作线程、取消标记与代际记录）。
//!
//! 设计要点：
//! - 不新增第三方依赖，直接使用 `std::thread` 与 `std::sync::mpsc`：
//!   每个耗时操作（读取并解析文件、序列化并写文件、生成导出字节并写文件）在独立线程执行；
//! - 每个任务在启动时记录发起它的**文档身份**（标签页 `uid`）与**内容版本**（`map_rev`），
//!   UI 线程在 [`AsyncTasks::take_finished`] 取回结果后再校验“标签页仍存在、内容版本未变、
//!   任务未被取消”。任一条件不满足即丢弃结果，绝不写入新文档或已关闭的文档；
//! - 取消是协作式的：取消标记为 `Arc<AtomicBool>`，同时把任务从待处理列表移除，
//!   因此即使工作线程已经算完，其结果也不会再被处理；工作线程在真正写盘前检查标记，
//!   已取消的任务不产生新的输出文件；
//! - 任务类型与结果负载由调用方（`app` 模块）定义，本模块只维护生命周期，
//!   保持与界面状态解耦，便于单独测试取消与丢弃行为。

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::thread;

/// 后台任务种类。携带路径是为了让完成处理逻辑无需再查应用状态即可知道目标。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum JobKind {
    /// 读取并解析 `.mm` 文件到目标标签页
    Open {
        path: PathBuf,
        /// 是否为本次打开新追加的空白标签页（失败且仍为空白时可回退关闭）
        created_tab: bool,
        /// 新开标签页时原活动标签页的 uid（失败回退用）
        prev_tab_uid: Option<u64>,
    },
    /// 把目标标签页的文档保存到指定路径
    Save { path: PathBuf },
    /// 按导出设置生成文件并写入指定路径（导出到独立文件，不修改文档状态）
    Export { path: PathBuf },
    /// 把当前主选分支另存为独立 `.mm` 文件
    ExportBranch { path: PathBuf },
    /// T60：按 T59 分页模型打印（写多页 PDF 文件或提交系统打印机）
    Print { kind: crate::print::PrintJobKind },
}

impl JobKind {
    /// 是否为打开（加载）任务。
    pub(crate) fn is_open(&self) -> bool {
        matches!(self, JobKind::Open { .. })
    }

    /// 是否为保存任务。
    pub(crate) fn is_save(&self) -> bool {
        matches!(self, JobKind::Save { .. })
    }

    /// 是否为打印任务（T60）。
    pub(crate) fn is_print(&self) -> bool {
        matches!(self, JobKind::Print { .. })
    }
}

/// 已完成任务：把任务元信息与工作线程的产物一并交回 UI 线程。
pub(crate) struct FinishedJob<T> {
    /// 任务序号（单调递增；仅用于调试与同标签页新旧判定）
    #[cfg_attr(not(test), allow(dead_code))]
    pub id: u64,
    pub kind: JobKind,
    /// 发起任务时所在标签页的稳定 uid（T25 文档身份）
    pub tab_uid: u64,
    /// 发起任务时文档的内容版本（`map_rev`）；完成时若不一致说明文档已被修改或替换
    pub map_rev: u64,
    /// 工作线程产物
    pub output: T,
}

/// 正在运行或等待取回的任务。
struct RunningJob<T> {
    id: u64,
    kind: JobKind,
    tab_uid: u64,
    map_rev: u64,
    cancel: Arc<AtomicBool>,
    rx: Receiver<T>,
}

/// 异步任务管理器：持有未完成任务，提供启动、取消、取回与查询接口。
///
/// `T` 是任务产物类型（见 `app.rs` 的 `JobOutput`），由 UI 线程独占访问；
/// 工作线程只通过通道发送产物，不直接接触应用状态。
pub(crate) struct AsyncTasks<T> {
    next_id: u64,
    jobs: Vec<RunningJob<T>>,
    /// 测试用闸门：设置后新启动的工作线程会先阻塞在闸门上，便于确定性地测试取消/切页时序。
    #[cfg(test)]
    pub(crate) test_gate: Option<Arc<TestGate>>,
}

impl<T> Default for AsyncTasks<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> AsyncTasks<T> {
    pub(crate) fn new() -> Self {
        Self {
            next_id: 1,
            jobs: Vec::new(),
            #[cfg(test)]
            test_gate: None,
        }
    }

    /// 启动一个后台任务，返回任务序号。
    ///
    /// `repaint` 在工作线程发送完成消息后被调用，用于唤醒界面刷新（真实窗口下为
    /// `egui::Context::request_repaint`；测试中为空操作）。
    pub(crate) fn spawn<F, R>(
        &mut self,
        kind: JobKind,
        tab_uid: u64,
        map_rev: u64,
        repaint: R,
        work: F,
    ) -> u64
    where
        T: Send + 'static,
        F: FnOnce(&AtomicBool) -> T + Send + 'static,
        R: FnOnce() + Send + 'static,
    {
        let id = self.next_id;
        self.next_id += 1;
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel::<T>();
        let thread_cancel = cancel.clone();
        #[cfg(test)]
        let gate = self.test_gate.clone();
        // 线程创建失败时任务不会进入待处理列表，调用方会在下一次取回时看不到它；
        // 这里保留在列表里没有意义，失败时直接不登记（调用方会因超时/无结果而丢弃）。
        let spawned = thread::Builder::new()
            .name(format!("fm-async-{id}"))
            .spawn(move || {
                #[cfg(test)]
                if let Some(gate) = gate {
                    gate.wait(&thread_cancel);
                }
                let output = work(&thread_cancel);
                // 接收端可能已随应用关闭而释放；发送失败时静默退出。
                if tx.send(output).is_ok() {
                    repaint();
                }
            });
        if spawned.is_ok() {
            self.jobs.push(RunningJob {
                id,
                kind,
                tab_uid,
                map_rev,
                cancel,
                rx,
            });
        }
        id
    }

    /// 取回所有已结束的任务（保持启动顺序），并从待处理列表移除。
    ///
    /// 已被取消的任务不在列表中；通道断开（工作线程异常结束）的任务会被丢弃且不产生结果。
    pub(crate) fn take_finished(&mut self) -> Vec<FinishedJob<T>> {
        let mut finished = Vec::new();
        let mut still_running = Vec::new();
        for mut job in self.jobs.drain(..) {
            match job.rx.try_recv() {
                Ok(output) => finished.push(FinishedJob {
                    id: job.id,
                    kind: job.kind,
                    tab_uid: job.tab_uid,
                    map_rev: job.map_rev,
                    output,
                }),
                Err(TryRecvError::Empty) => still_running.push(job),
                Err(TryRecvError::Disconnected) => {
                    // 工作线程在发送结果前异常结束（例如 panic）：不产生结果，避免悬挂。
                    let _ = &mut job.cancel;
                }
            }
        }
        self.jobs = still_running;
        finished
    }

    /// 取消某个任务：置取消标记并立即移除，使其结果永远不会被处理。
    #[cfg(test)]
    pub(crate) fn cancel_job(&mut self, id: u64) -> bool {
        if let Some(pos) = self.jobs.iter().position(|job| job.id == id) {
            let job = self.jobs.remove(pos);
            job.cancel.store(true, Ordering::SeqCst);
            true
        } else {
            false
        }
    }

    /// 取消指定标签页上满足条件的任务（例如关闭标签页时取消其全部任务）。
    /// 返回取消的任务数量。
    pub(crate) fn cancel_where<F>(&mut self, mut pred: F) -> usize
    where
        F: FnMut(&JobKind, u64) -> bool,
    {
        let mut cancelled = 0;
        let mut keep = Vec::with_capacity(self.jobs.len());
        for job in self.jobs.drain(..) {
            if pred(&job.kind, job.tab_uid) {
                job.cancel.store(true, Ordering::SeqCst);
                cancelled += 1;
            } else {
                keep.push(job);
            }
        }
        self.jobs = keep;
        cancelled
    }

    /// 取消某个标签页上的全部任务（切换/关闭文档时使用；切换本身不取消，关闭才取消）。
    pub(crate) fn cancel_for_tab(&mut self, tab_uid: u64) -> usize {
        self.cancel_where(|_, uid| uid == tab_uid)
    }

    /// 取消某个标签页上满足类型条件的任务（例如同一标签页重新发起打开时取消旧的打开任务）。
    pub(crate) fn cancel_kind_for_tab<F>(&mut self, tab_uid: u64, mut pred: F) -> usize
    where
        F: FnMut(&JobKind) -> bool,
    {
        self.cancel_where(|kind, uid| uid == tab_uid && pred(kind))
    }

    /// 是否存在满足条件的待处理任务（测试与打印对话框的“正在打印”状态共用）。
    pub(crate) fn has_pending<F>(&self, mut pred: F) -> bool
    where
        F: FnMut(&JobKind, u64) -> bool,
    {
        self.jobs.iter().any(|job| pred(&job.kind, job.tab_uid))
    }

    /// 是否存在某个标签页上的保存任务。
    pub(crate) fn has_pending_save(&self, tab_uid: u64) -> bool {
        self.jobs
            .iter()
            .any(|job| job.kind.is_save() && job.tab_uid == tab_uid)
    }

    /// 是否存在任何待处理任务。
    #[cfg(test)]
    pub(crate) fn is_busy(&self) -> bool {
        !self.jobs.is_empty()
    }
}

impl<T> Drop for AsyncTasks<T> {
    fn drop(&mut self) {
        // 应用销毁时通知所有工作线程停止；线程会在写盘前的取消检查点退出，不阻塞退出流程。
        for job in &self.jobs {
            job.cancel.store(true, Ordering::SeqCst);
        }
    }
}

#[cfg(test)]
impl<T> AsyncTasks<T> {
    /// 设置测试闸门：之后启动的任务会先阻塞在闸门上，直到测试调用 `release()`。
    pub(crate) fn set_test_gate(&mut self) -> Arc<TestGate> {
        let gate = TestGate::new();
        self.test_gate = Some(gate.clone());
        gate
    }

    /// 清除测试闸门：之后启动的任务立即执行。
    pub(crate) fn clear_test_gate(&mut self) {
        self.test_gate = None;
    }
}

/// 测试用闸门：让工作线程在真正执行前等待测试放行，从而稳定复现“任务进行中切页/关闭/编辑”。
#[cfg(test)]
pub(crate) struct TestGate {
    state: std::sync::Mutex<bool>,
    cv: std::sync::Condvar,
}

#[cfg(test)]
impl TestGate {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self {
            state: std::sync::Mutex::new(false),
            cv: std::sync::Condvar::new(),
        })
    }

    /// 放行所有等待中的工作线程。
    pub(crate) fn release(&self) {
        let mut released = self.state.lock().unwrap_or_else(|e| e.into_inner());
        *released = true;
        self.cv.notify_all();
    }

    /// 工作线程等待放行；每 5ms 检查一次取消标记，已取消则立即返回（由调用方在后续检查点退出）。
    /// 最多等待 5 秒，避免测试失败时永久挂住线程。
    pub(crate) fn wait(&self, cancel: &AtomicBool) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut released = self.state.lock().unwrap_or_else(|e| e.into_inner());
        while !*released && !cancel.load(Ordering::SeqCst) {
            let now = std::time::Instant::now();
            if now >= deadline {
                return;
            }
            let (guard, _) = self
                .cv
                .wait_timeout(released, std::time::Duration::from_millis(5))
                .unwrap_or_else(|e| e.into_inner());
            released = guard;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 最小测试：任务完成后可取回结果，且取回后列表清空。
    #[test]
    fn 异步任务完成后可取回且列表清空() {
        let mut tasks = AsyncTasks::<u32>::new();
        let id = tasks.spawn(
            JobKind::Open {
                path: PathBuf::from("a.mm"),
                created_tab: false,
                prev_tab_uid: None,
            },
            7,
            3,
            || {},
            |cancel| {
                assert!(!cancel.load(Ordering::SeqCst));
                42
            },
        );
        assert!(tasks.is_busy());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut got = Vec::new();
        while got.is_empty() && std::time::Instant::now() < deadline {
            got = tasks.take_finished();
            if got.is_empty() {
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        }
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].id, id);
        assert_eq!(got[0].tab_uid, 7);
        assert_eq!(got[0].map_rev, 3);
        assert_eq!(got[0].output, 42);
        assert!(!tasks.is_busy());
    }

    /// 取消后的任务立即从列表移除，结果永远不会被取回。
    #[test]
    fn 取消任务后结果被丢弃() {
        let mut tasks = AsyncTasks::<u32>::new();
        let gate = TestGate::new();
        tasks.test_gate = Some(gate.clone());
        let id = tasks.spawn(
            JobKind::Save {
                path: PathBuf::from("a.mm"),
            },
            9,
            1,
            || {},
            |cancel| {
                if cancel.load(Ordering::SeqCst) {
                    return 1;
                }
                2
            },
        );
        assert!(tasks.has_pending_save(9));
        assert!(!tasks.has_pending_save(10));
        assert!(tasks.cancel_job(id));
        assert!(!tasks.is_busy());
        assert!(!tasks.cancel_job(id));
        gate.release();
        // 给工作线程足够时间完成并尝试发送；由于任务已被移除，结果不会出现。
        std::thread::sleep(std::time::Duration::from_millis(30));
        assert!(tasks.take_finished().is_empty());
    }

    /// 按标签页与类型取消：只取消匹配的任务，其他标签页的任务继续保留。
    #[test]
    fn 按标签页取消只影响匹配任务() {
        let mut tasks = AsyncTasks::<u32>::new();
        let gate = TestGate::new();
        tasks.test_gate = Some(gate.clone());
        let open_a = JobKind::Open {
            path: PathBuf::from("a.mm"),
            created_tab: false,
            prev_tab_uid: None,
        };
        let save_b = JobKind::Save {
            path: PathBuf::from("b.mm"),
        };
        let _id_a = tasks.spawn(open_a, 1, 1, || {}, |_| 10);
        let _id_b = tasks.spawn(save_b, 2, 1, || {}, |_| 20);
        assert_eq!(tasks.cancel_kind_for_tab(1, |k| k.is_open()), 1);
        assert!(tasks.has_pending(|kind, uid| uid == 2 && kind.is_save()));
        assert!(!tasks.has_pending(|kind, uid| uid == 1 && kind.is_open()));
        gate.release();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut got = Vec::new();
        while got.is_empty() && std::time::Instant::now() < deadline {
            got = tasks.take_finished();
            if got.is_empty() {
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        }
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].tab_uid, 2);
        assert_eq!(got[0].output, 20);
    }
}
