//! T60 Unix（Linux/macOS）CUPS 系统打印后端。
//!
//! - **设备枚举**：`lpstat -a` 列出处于接受请求状态的打印队列（每行首字段为队列名）；
//!   `lpstat -d` 读取系统默认队列（输出形如 `system default destination: <name>`）。
//!   真实执行器固定 `LC_ALL=C`/`LANG=C`，保证英文诊断文本稳定可解析。
//! - **提交**：`lp -d <queue> -P <page-list> -- <pdf 临时文件>`。参数经
//!   `std::process::Command` 逐项传递，不经过 shell、不拼接命令字符串。
//! - **分页参数**：CUPS `lp(1)` 文档化的分页选项是 `-P page-list`（例如 `1,3-5,16`，页码指
//!   输出页），而不是 `-o page-ranges`。交给 `lp` 的 PDF 已按用户页码范围筛选成连续页
//!   1..N，因此这里显式传 `-P 1-N`（单页 `-P 1`）；即使队列的 PDF 过滤器忽略分页选项，
//!   文件本身也只含所选页。页数为 0 视为空范围，直接报错、不提交。
//! - **取消**：`run_print_job` 的 T70 协作式取消标记在生成前、生成后、提交前检查；一旦
//!   `lp` 把作业交给 CUPS 队列，作业由系统管理，应用无法再取消（打印窗口已说明）。
//! - **可测试性**：命令执行通过 [`CommandRunner`] 抽象；测试注入假执行器，覆盖设备枚举/
//!   默认解析、提交参数、页码范围、lp 缺失/非零退出/异常输出、注入字符拒绝与取消后不提交，
//!   不需要真实 CUPS 或打印机。该模块在 `cfg(any(test, all(unix, not(target_os = "android"))))`
//!   下编译：Linux/macOS 生产使用，任意平台测试构建可编译并运行这些测试；Android 保持
//!   “仅打印到文件”。

#[cfg(test)]
use crate::print::PrintBackend;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(all(unix, not(target_os = "android")))]
use std::process::Command;

/// 未安装 CUPS 客户端（找不到 `lpstat`）时的可读提示。
const CUPS_LPSTAT_MISSING_MSG: &str = "未找到 CUPS 命令 lpstat：请安装 CUPS 客户端（如 cups-client / cups）后重试，或改用“打印到文件（虚拟打印）”。";
/// 未安装 CUPS 客户端（找不到 `lp`）时的可读提示。
const CUPS_LP_MISSING_MSG: &str = "未找到 CUPS 命令 lp：请安装 CUPS 客户端（如 cups-client / cups）后重试，或改用“打印到文件（虚拟打印）”。";
/// `lpstat -a` 成功但没有列出任何队列时的可读提示。
const CUPS_NO_QUEUE_MSG: &str = "未检测到可用的系统打印队列；请确认已安装并启用 CUPS 打印服务，或改用“打印到文件（虚拟打印）”。";
/// 队列存在但系统没有默认队列时的提示（仍可手动选择队列打印）。
pub(crate) const CUPS_NO_DEFAULT_MSG: &str = "系统未设置默认打印队列，已选择第一个可用打印设备。";

/// 一次命令执行的结果（stdout/stderr 已按 UTF-8 有损解码，异常字节不会导致 panic）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CommandOutput {
    /// 进程退出码；被信号终止时为 None。
    pub(crate) status_code: Option<i32>,
    pub(crate) stdout: String,
    pub(crate) stderr: String,
}

/// 命令无法执行时的错误。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CommandError {
    /// 找不到可执行文件（如未安装 CUPS 客户端）。
    NotFound,
    /// 其它启动/等待失败（权限、IO 等）。
    Spawn { message: String },
}

/// 命令执行抽象：测试注入假执行器；生产使用 [`SystemCommandRunner`]。
pub(crate) trait CommandRunner {
    fn run(&self, program: &str, args: &[String]) -> Result<CommandOutput, CommandError>;
}

/// 真实系统命令执行器：直接逐项传递参数（不经 shell），并为 CUPS 命令固定英文输出环境。
#[cfg(all(unix, not(target_os = "android")))]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SystemCommandRunner;

#[cfg(all(unix, not(target_os = "android")))]
impl CommandRunner for SystemCommandRunner {
    fn run(&self, program: &str, args: &[String]) -> Result<CommandOutput, CommandError> {
        let output = Command::new(program)
            .args(args)
            .env("LC_ALL", "C")
            .env("LANG", "C")
            .output()
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::NotFound {
                    CommandError::NotFound
                } else {
                    CommandError::Spawn {
                        message: e.to_string(),
                    }
                }
            })?;
        Ok(CommandOutput {
            status_code: output.status.code(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }
}

/// 一次 CUPS 设备枚举的结果（设备、默认设备与可读诊断）。测试用。
#[cfg(test)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct CupsDiscovery {
    pub(crate) printers: Vec<String>,
    pub(crate) default: Option<String>,
    /// 可读诊断/提示（无 CUPS 命令、无设备、无默认队列等）；None 表示正常。
    pub(crate) issue: Option<String>,
}

/// 队列名白名单：仅 ASCII 字母/数字与 `_ - . @ +`，长度 1..=255，且不能以 `-` 开头。
///
/// CUPS 本身允许更多可打印字符（空格、Tab、`/`、`#` 除外）；这里采用更保守的白名单，
/// 直接拒绝空白、控制字符、`/`、`#` 与 shell 元字符（如 `;`、`` ` ``、`$`、引号）。
/// 这是防御层之一：所有 `lp`/`lpstat` 参数都经 `Command` 逐项传递，不经过 shell。
pub(crate) fn is_valid_queue_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '@' | '+'))
}

/// 把命令输出压成单行可读摘要：合并所有空白、去掉控制字符，并截断到 300 个字符。
///
/// 用于 stderr/stdout 的异常输出（多行、含 Tab/响铃、超长文本），避免撑爆错误提示或界面。
fn brief_output(text: &str) -> String {
    let collapsed = text
        .split_whitespace()
        .map(|word| word.chars().filter(|c| !c.is_control()).collect::<String>())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if collapsed.chars().count() > 300 {
        let mut out: String = collapsed.chars().take(300).collect();
        out.push('…');
        out
    } else {
        collapsed
    }
}

/// 进程退出状态的可读描述。
fn status_text(out: &CommandOutput) -> String {
    match out.status_code {
        Some(code) => format!("退出状态 {code}"),
        None => "进程被信号终止（无退出状态）".to_string(),
    }
}

/// 取 stderr 优先、其次 stdout 的单行摘要；两者都为空时给出“无错误输出”。
fn failure_detail(out: &CommandOutput) -> String {
    if !out.stderr.trim().is_empty() {
        let text = brief_output(&out.stderr);
        if !text.is_empty() {
            return text;
        }
    }
    if !out.stdout.trim().is_empty() {
        let text = brief_output(&out.stdout);
        if !text.is_empty() {
            return text;
        }
    }
    "无错误输出".to_string()
}

/// “退出状态 N：摘要”形式的失败详情（用于 lpstat 枚举失败）。
fn command_failure_detail(out: &CommandOutput) -> String {
    format!("{}：{}", status_text(out), failure_detail(out))
}

/// 解析 `lpstat -d` 的输出：取含 `destination` 的行的最后一个冒号之后部分作为默认队列名。
///
/// 标准输出为 `system default destination: <name>`；无默认时为
/// `no system default destination`（无冒号，返回 None）。真实执行器用 `LC_ALL=C` 固定英文。
pub(crate) fn parse_lpstat_d(text: &str) -> Option<String> {
    for line in text.lines() {
        let trimmed = line.trim();
        let Some((prefix, name)) = trimmed.rsplit_once(':') else {
            continue;
        };
        if !prefix.to_ascii_lowercase().contains("destination") {
            continue;
        }
        let name = name.trim();
        if is_valid_queue_name(name) {
            return Some(name.to_string());
        }
    }
    None
}

/// 解析 `lpstat -a` 的输出：每行至少两个字段（`<队列名> accepting ...`），首字段是队列名。
///
/// 只接受通过白名单的队列名并去重（保持输出顺序）；垃圾行、诊断行（如 `lpstat: ...`）、
/// 单字段异常行与重复行都被忽略，因此异常输出不会产生伪造设备。
pub(crate) fn parse_lpstat_a(stdout: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in stdout.lines() {
        let mut fields = line.split_whitespace();
        let Some(name) = fields.next() else {
            continue;
        };
        if fields.next().is_none() {
            continue;
        }
        if is_valid_queue_name(name) && !out.iter().any(|n| n == name) {
            out.push(name.to_string());
        }
    }
    out
}

/// 执行一次 `lpstat` 调用（参数单独传递）。
fn run_lpstat(runner: &dyn CommandRunner, arg: &str) -> Result<CommandOutput, CommandError> {
    let args = [arg.to_string()];
    runner.run("lpstat", &args)
}

/// 查询打印队列；失败时返回可读原因（包含 lpstat 缺失、非零退出与异常输出处理）。
fn query_printers(runner: &dyn CommandRunner) -> Result<Vec<String>, String> {
    match run_lpstat(runner, "-a") {
        Ok(out) => {
            if out.status_code == Some(0) {
                Ok(parse_lpstat_a(&out.stdout))
            } else {
                Err(format!(
                    "枚举系统打印队列失败（lpstat -a）：{}",
                    command_failure_detail(&out)
                ))
            }
        }
        Err(CommandError::NotFound) => Err(CUPS_LPSTAT_MISSING_MSG.to_string()),
        Err(CommandError::Spawn { message }) => {
            Err(format!("无法执行 CUPS 命令 lpstat：{message}"))
        }
    }
}

/// 枚举 CUPS 打印队列（`lpstat -a`）；命令缺失/失败/无队列时返回空列表。
pub(crate) fn list_printers(runner: &dyn CommandRunner) -> Vec<String> {
    query_printers(runner).unwrap_or_default()
}

/// 读取系统默认打印队列（`lpstat -d`）；无默认、命令缺失或解析失败返回 None。
pub(crate) fn default_printer(runner: &dyn CommandRunner) -> Option<String> {
    let out = run_lpstat(runner, "-d").ok()?;
    // 正常输出在 stdout；部分实现把提示写到 stderr，这里两处都尝试解析。
    parse_lpstat_d(&out.stdout).or_else(|| parse_lpstat_d(&out.stderr))
}

/// 枚举设备、默认队列与诊断信息（测试用；生产界面经 [`crate::print::system_printers_report`]
/// 分别调用 [`list_printers`] / [`default_printer`] 与 [`printer_issue`]）。
///
/// 诊断规则：
/// - 找不到 `lpstat`：提示安装 CUPS 客户端，不影响“打印到文件”；
/// - `lpstat -a` 失败：带退出状态与 stderr 摘要；
/// - 没有队列：提示确认 CUPS 打印服务已启用；
/// - 有队列但没有默认队列（或默认队列不在列表）：提示已选择第一个可用设备。
#[cfg(test)]
pub(crate) fn discover(runner: &dyn CommandRunner) -> CupsDiscovery {
    let mut issue: Option<String> = None;
    let printers = match query_printers(runner) {
        Ok(printers) => printers,
        Err(reason) => {
            issue = Some(reason);
            Vec::new()
        }
    };
    if printers.is_empty() {
        if issue.is_none() {
            issue = Some(CUPS_NO_QUEUE_MSG.to_string());
        }
        return CupsDiscovery {
            printers,
            default: None,
            issue,
        };
    }
    let default = default_printer(runner).filter(|name| printers.iter().any(|p| p == name));
    if default.is_none() {
        issue = Some(CUPS_NO_DEFAULT_MSG.to_string());
    }
    CupsDiscovery {
        printers,
        default,
        issue,
    }
}

/// 设备列表为空（或无默认队列）时的可读原因；用于 `PrintBackend::printer_issue`。
///
/// 无 CUPS 命令/枚举失败/无队列时返回具体原因；队列存在但没有默认队列时提示已选择第一个设备；
/// 一切正常返回 None。
pub(crate) fn printer_issue(runner: &dyn CommandRunner) -> Option<String> {
    match query_printers(runner) {
        Err(reason) => Some(reason),
        Ok(printers) if printers.is_empty() => Some(CUPS_NO_QUEUE_MSG.to_string()),
        Ok(printers) => {
            let has_default = default_printer(runner)
                .filter(|name| printers.iter().any(|p| p == name))
                .is_some();
            if has_default {
                None
            } else {
                Some(CUPS_NO_DEFAULT_MSG.to_string())
            }
        }
    }
}

/// 把“已筛选 PDF 的页数”转换为 CUPS `lp -P` 的 page-list。
///
/// 1 页 → `1`；多页 N → `1-N`；0 页（空范围）→ 错误，调用方不得提交任务。
pub(crate) fn page_list_for_count(page_count: usize) -> Result<String, String> {
    match page_count {
        0 => Err("没有可打印的页面".to_string()),
        1 => Ok("1".to_string()),
        n => Ok(format!("1-{n}")),
    }
}

/// 临时 PDF 文件序号，避免同一进程内同一纳秒的并发任务重名。
static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// 把 PDF 写到临时目录并返回路径；写失败时清理残留并返回可读错误。
fn write_temp_pdf(scratch_dir: &Path, pdf: &[u8], job_name: &str) -> Result<PathBuf, String> {
    std::fs::create_dir_all(scratch_dir).map_err(|e| format!("创建临时打印目录失败：{e}"))?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let safe_job: String = job_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .collect();
    let stem = if safe_job.is_empty() {
        "print".to_string()
    } else {
        safe_job
    };
    let path = scratch_dir.join(format!("{stem}-{}-{stamp}-{seq}.pdf", std::process::id()));
    if let Err(e) = std::fs::write(&path, pdf) {
        let _ = std::fs::remove_file(&path);
        return Err(format!("写出临时打印文件失败：{e}"));
    }
    Ok(path)
}

/// 通过 CUPS `lp` 把 PDF 提交到指定队列；`scratch_dir` 便于测试指定可写目录。
///
/// 参数顺序：`lp -d <queue> [-P <page-list>] -- <临时 PDF>`，全部作为独立 argv 传递。
/// 提交前先校验队列名白名单；`page_count == Some(0)` 时直接报错、不写临时文件、不调用 `lp`。
/// 无论 `lp` 成功、失败还是找不到命令，返回前都会清理临时 PDF（`lp` 返回时数据已交给 CUPS）。
/// `page_count == None` 时不附加 `-P`（打印整份文件）。
pub(crate) fn submit_pdf_in(
    runner: &dyn CommandRunner,
    scratch_dir: &Path,
    device: &str,
    pdf: &[u8],
    job_name: &str,
    page_count: Option<usize>,
) -> Result<(), String> {
    if !is_valid_queue_name(device) {
        return Err(format!(
            "打印队列名无效：{device}（仅允许字母、数字和 _ - . @ +，且不能以 - 开头）"
        ));
    }
    let mut args: Vec<String> = vec!["-d".to_string(), device.to_string()];
    if let Some(count) = page_count {
        // CUPS lp(1) 文档化的分页参数是 `-P page-list`；页码指输出页。传入的 PDF 已按
        // 用户页码范围筛选成连续页 1..count，这里显式只打印这些输出页。
        args.push("-P".to_string());
        args.push(page_list_for_count(count)?);
    }
    let temp_path = write_temp_pdf(scratch_dir, pdf, job_name)?;
    // `--` 明确结束选项，随后只跟临时 PDF 路径（路径不以 `-` 开头，仍加 `--` 作防御）。
    args.push("--".to_string());
    args.push(temp_path.to_string_lossy().into_owned());
    let result = match runner.run("lp", &args) {
        Ok(out) if out.status_code == Some(0) => Ok(()),
        Ok(out) => Err(format!(
            "CUPS 提交失败（lp {}）：{}",
            status_text(&out),
            failure_detail(&out)
        )),
        Err(CommandError::NotFound) => Err(CUPS_LP_MISSING_MSG.to_string()),
        Err(CommandError::Spawn { message }) => Err(format!("无法执行 CUPS 命令 lp：{message}")),
    };
    // lp 返回后 CUPS 已上传/接收作业数据，临时 PDF 可立即删除（含失败与缺失 lp 路径）。
    let _ = std::fs::remove_file(&temp_path);
    result
}

/// 生产入口：使用系统临时目录提交（Linux/macOS 的 `SystemPrintBackend` 调用）。
#[cfg(all(unix, not(target_os = "android")))]
pub(crate) fn submit_pdf(
    runner: &dyn CommandRunner,
    device: &str,
    pdf: &[u8],
    job_name: &str,
    page_count: Option<usize>,
) -> Result<(), String> {
    submit_pdf_in(
        runner,
        &std::env::temp_dir(),
        device,
        pdf,
        job_name,
        page_count,
    )
}

/// 仅测试使用的 CUPS 后端：把注入的命令执行器接入 [`PrintBackend`]，
/// 可端到端测试 `run_print_job` 的取消、页码范围、设备校验与提交路径。
#[cfg(test)]
pub(crate) struct CupsBackend<R: CommandRunner> {
    runner: R,
    scratch_dir: PathBuf,
}

#[cfg(test)]
impl<R: CommandRunner> CupsBackend<R> {
    pub(crate) fn new(runner: R, scratch_dir: PathBuf) -> Self {
        Self {
            runner,
            scratch_dir,
        }
    }
}

#[cfg(test)]
impl<R: CommandRunner> PrintBackend for CupsBackend<R> {
    fn printers(&self) -> Vec<String> {
        list_printers(&self.runner)
    }

    fn default_printer(&self) -> Option<String> {
        default_printer(&self.runner)
    }

    fn printer_issue(&self) -> Option<String> {
        printer_issue(&self.runner)
    }

    fn submit_pdf(&self, device: &str, pdf: &[u8], job_name: &str) -> Result<(), String> {
        submit_pdf_in(&self.runner, &self.scratch_dir, device, pdf, job_name, None)
    }

    fn submit_pdf_pages(
        &self,
        device: &str,
        pdf: &[u8],
        job_name: &str,
        page_count: usize,
    ) -> Result<(), String> {
        submit_pdf_in(
            &self.runner,
            &self.scratch_dir,
            device,
            pdf,
            job_name,
            Some(page_count),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::print::{run_print_job, PrintFit, PrintJobKind, PrintOptions, PRINT_CANCELLED_MSG};
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    /// 命令调用记录：(程序名, 参数列表)。
    type CallList = Vec<(String, Vec<String>)>;

    /// 测试用假命令执行器：按程序/参数返回预置输出，记录所有调用与 `lp` 收到的 PDF。
    struct FakeRunner {
        lpstat_a: Result<CommandOutput, CommandError>,
        lpstat_d: Result<CommandOutput, CommandError>,
        lp_result: Result<CommandOutput, CommandError>,
        calls: Rc<RefCell<CallList>>,
        submitted: Rc<RefCell<Vec<Vec<u8>>>>,
    }

    fn ok_output(stdout: &str) -> Result<CommandOutput, CommandError> {
        Ok(CommandOutput {
            status_code: Some(0),
            stdout: stdout.to_string(),
            stderr: String::new(),
        })
    }

    fn fail_output(code: i32, stderr: &str) -> Result<CommandOutput, CommandError> {
        Ok(CommandOutput {
            status_code: Some(code),
            stdout: String::new(),
            stderr: stderr.to_string(),
        })
    }

    impl FakeRunner {
        fn new(list_stdout: &str, default_stdout: &str) -> Self {
            Self {
                lpstat_a: ok_output(list_stdout),
                lpstat_d: ok_output(default_stdout),
                lp_result: ok_output("request id is Printer-1 (1 file(s))\n"),
                calls: Rc::new(RefCell::new(Vec::new())),
                submitted: Rc::new(RefCell::new(Vec::new())),
            }
        }

        fn with_lpstat_a(mut self, result: Result<CommandOutput, CommandError>) -> Self {
            self.lpstat_a = result;
            self
        }

        fn with_lp_result(mut self, result: Result<CommandOutput, CommandError>) -> Self {
            self.lp_result = result;
            self
        }
    }

    impl CommandRunner for FakeRunner {
        fn run(&self, program: &str, args: &[String]) -> Result<CommandOutput, CommandError> {
            self.calls
                .borrow_mut()
                .push((program.to_string(), args.to_vec()));
            match program {
                "lpstat" if args == ["-a".to_string()] => self.lpstat_a.clone(),
                "lpstat" if args == ["-d".to_string()] => self.lpstat_d.clone(),
                "lpstat" => Err(CommandError::NotFound),
                "lp" => {
                    // lp 返回前（临时文件仍存在时）读取最后参数指向的 PDF，便于核对字节。
                    if self.lp_result.is_ok() {
                        if let Some(path) = args.last() {
                            if let Ok(bytes) = std::fs::read(path) {
                                self.submitted.borrow_mut().push(bytes);
                            }
                        }
                    }
                    self.lp_result.clone()
                }
                _ => Err(CommandError::NotFound),
            }
        }
    }

    /// 测试临时目录放在 target 下（与既有测试一致，避免系统临时目录权限差异）。
    fn test_dir(name: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("cups-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// T60 Unix：CUPS 设备枚举、默认解析、无 CUPS 命令/无队列/无默认/失败与异常输出。
    #[test]
    fn t60_unix_队列枚举与默认解析() {
        // 正常：两个队列（重复行去重）+ 默认在列表中
        let runner = FakeRunner::new(
            "HP_LaserJet accepting requests since Mon 01 Jan 2024\nOffice accepting requests since Mon 01 Jan 2024\nOffice accepting requests since Tue 02 Jan 2024\n",
            "system default destination: Office\n",
        );
        let found = discover(&runner);
        assert_eq!(
            found.printers,
            vec!["HP_LaserJet".to_string(), "Office".to_string()]
        );
        assert_eq!(found.default.as_deref(), Some("Office"));
        assert!(
            found.issue.is_none(),
            "正常枚举不应有诊断：{:?}",
            found.issue
        );
        {
            let calls = runner.calls.borrow();
            assert_eq!(calls.len(), 2, "枚举应只调用 lpstat -a 与 lpstat -d");
            assert_eq!(calls[0], ("lpstat".to_string(), vec!["-a".to_string()]));
            assert_eq!(calls[1], ("lpstat".to_string(), vec!["-d".to_string()]));
        }
        assert_eq!(
            list_printers(&runner),
            vec!["HP_LaserJet".to_string(), "Office".to_string()]
        );
        assert_eq!(default_printer(&runner).as_deref(), Some("Office"));

        // 无默认队列：枚举仍成功，给出明确提示，默认回退 None（由界面选第一个设备）
        let runner = FakeRunner::new(
            "Office accepting requests since x\n",
            "no system default destination\n",
        );
        let found = discover(&runner);
        assert_eq!(found.printers, vec!["Office".to_string()]);
        assert_eq!(found.default, None);
        assert_eq!(found.issue.as_deref(), Some(CUPS_NO_DEFAULT_MSG));

        // 默认队列不在 lpstat -a 列表：忽略该默认并提示
        let runner = FakeRunner::new(
            "Office accepting requests since x\n",
            "system default destination: Ghost\n",
        );
        let found = discover(&runner);
        assert_eq!(found.printers, vec!["Office".to_string()]);
        assert_eq!(found.default, None);
        assert_eq!(found.issue.as_deref(), Some(CUPS_NO_DEFAULT_MSG));

        // 无 CUPS 命令：明确提示安装 CUPS 客户端并保留“打印到文件”指引
        let runner = FakeRunner::new("", "").with_lpstat_a(Err(CommandError::NotFound));
        let found = discover(&runner);
        assert!(found.printers.is_empty());
        assert_eq!(found.issue.as_deref(), Some(CUPS_LPSTAT_MISSING_MSG));
        let issue = found.issue.expect("应有提示");
        assert!(
            issue.contains("未找到 CUPS 命令 lpstat") && issue.contains("打印到文件"),
            "{issue}"
        );
        assert!(list_printers(&runner).is_empty());
        assert_eq!(default_printer(&runner), None);

        // lpstat 无法启动（权限/IO 等）：给出可读错误而不是 panic
        let runner = FakeRunner::new("", "").with_lpstat_a(Err(CommandError::Spawn {
            message: "permission denied".to_string(),
        }));
        let found = discover(&runner);
        assert!(found.printers.is_empty());
        let issue = found.issue.expect("应有启动失败提示");
        assert!(
            issue.contains("无法执行 CUPS 命令 lpstat") && issue.contains("permission denied"),
            "{issue}"
        );

        // lpstat 非零退出：错误信息包含参数、退出状态与 stderr 摘要
        let runner = FakeRunner::new("", "").with_lpstat_a(fail_output(
            1,
            "lpstat: Unable to connect to server: Bad file descriptor\n",
        ));
        let found = discover(&runner);
        assert!(found.printers.is_empty());
        let issue = found.issue.expect("应有失败提示");
        assert!(
            issue.contains("lpstat -a") && issue.contains("Unable to connect to server"),
            "{issue}"
        );

        // lpstat 成功但无任何队列（空输出 / 只有垃圾行）：明确提示无队列
        for stdout in ["", "garbage\nlpstat: No destinations added.\nonlyone\n"] {
            let runner = FakeRunner::new(stdout, "");
            let found = discover(&runner);
            assert!(
                found.printers.is_empty(),
                "异常输出不得产生设备：{stdout:?}"
            );
            assert_eq!(found.issue.as_deref(), Some(CUPS_NO_QUEUE_MSG));
        }

        // 解析器：只接受“至少两个字段 + 合法队列名”的行；诊断行/单字段行忽略
        assert_eq!(
            parse_lpstat_a(
                "garbage\nlpstat: No destinations added.\nPrinter1 accepting requests since x\nPrinter1 accepting since y\n\n"
            ),
            vec!["Printer1".to_string()]
        );
        assert!(parse_lpstat_a("onlyone\n").is_empty());
        // 队列名白名单：拒绝空白/控制字符/路径分隔符/shell 元字符/选项前缀
        for bad in [
            "",
            "Bad Name",
            "Bad\tName",
            "Bad\nName",
            "-Evil",
            "a/b",
            "a#b",
            "a;b",
            "$(id)",
            "a`b`",
            "a'b",
            "a\"b",
            "a>b",
            "a&b",
            "a|b",
            "a\\b",
        ] {
            assert!(!is_valid_queue_name(bad), "应拒绝非法队列名：{bad:?}");
        }
        assert!(is_valid_queue_name("Printer-1_2.3@server+foo"));
        assert!(is_valid_queue_name("HP_LaserJet_MFP_M129-M134"));
        // 默认输出解析：非 destination 行不当作默认
        assert_eq!(parse_lpstat_d("no system default destination\n"), None);
        assert_eq!(parse_lpstat_d("error: Printer1\n"), None);
        assert_eq!(
            parse_lpstat_d("system default destination: Printer2\n").as_deref(),
            Some("Printer2")
        );
    }

    /// T60 Unix：提交指定队列与分页参数（单页/多页/未指定/空页数）、无 shell 拼接、拒绝注入。
    #[test]
    fn t60_unix_提交指定设备与分页参数() {
        let dir = test_dir("submit");
        let runner = FakeRunner::new(
            "Printer1 accepting requests since x\nPrinter2 accepting requests since y\n",
            "system default destination: Printer2\n",
        );
        let pdf = b"%PDF-1.7\nfake-cups-pdf-bytes\n".to_vec();

        // 多页：lp -d Printer2 -P 1-3 -- <tmp.pdf>，参数逐项传递，临时文件提交后清理
        submit_pdf_in(&runner, &dir, "Printer2", &pdf, "freemind-rs", Some(3)).unwrap();
        {
            let calls = runner.calls.borrow();
            let (program, args) = calls.last().expect("应调用 lp");
            assert_eq!(program, "lp");
            assert_eq!(
                &args[..5],
                &[
                    "-d".to_string(),
                    "Printer2".to_string(),
                    "-P".to_string(),
                    "1-3".to_string(),
                    "--".to_string()
                ],
                "lp 参数应为 -d <queue> -P <page-list> --：{args:?}"
            );
            let path = args.last().expect("应有临时 PDF 路径");
            assert!(path.ends_with(".pdf"), "{path}");
            assert!(
                path.starts_with(&dir.to_string_lossy().to_string()),
                "临时 PDF 应位于指定目录：{path}"
            );
            assert!(
                !std::path::Path::new(path).exists(),
                "提交后应清理临时 PDF：{path}"
            );
        }
        assert_eq!(
            runner.submitted.borrow().as_slice(),
            std::slice::from_ref(&pdf)
        );

        // 单页：-P 1
        submit_pdf_in(&runner, &dir, "Printer1", &pdf, "job", Some(1)).unwrap();
        {
            let calls = runner.calls.borrow();
            let args = &calls.last().unwrap().1;
            assert_eq!(&args[..5], &["-d", "Printer1", "-P", "1", "--"]);
        }

        // 未指定页数（直接调用后端）：不附加 -P，打印整份文件
        submit_pdf_in(&runner, &dir, "Printer1", &pdf, "job", None).unwrap();
        {
            let calls = runner.calls.borrow();
            let args = &calls.last().unwrap().1;
            assert_eq!(&args[..3], &["-d", "Printer1", "--"]);
            assert!(
                !args.iter().any(|a| a == "-P"),
                "None 不应附加分页参数：{args:?}"
            );
        }

        // 页数 0（空范围）：报错且不调用 lp、不写临时文件
        let before = runner.calls.borrow().len();
        let err = submit_pdf_in(&runner, &dir, "Printer1", &pdf, "job", Some(0)).unwrap_err();
        assert!(err.contains("没有可打印的页面"), "{err}");
        assert_eq!(runner.calls.borrow().len(), before, "空页数不应调用 lp");
        assert_eq!(page_list_for_count(1).unwrap(), "1");
        assert_eq!(page_list_for_count(2).unwrap(), "1-2");
        assert_eq!(page_list_for_count(12).unwrap(), "1-12");
        assert!(page_list_for_count(0)
            .unwrap_err()
            .contains("没有可打印的页面"));

        // 注入字符/非法队列名：拒绝且不调用 lp
        let before = runner.calls.borrow().len();
        for bad in [
            "Printer; rm -rf /",
            "Printer\nX",
            "Printer\tX",
            "-o",
            "-d",
            "a/b",
            "a#b",
            "$(id)",
            "`id`",
            "",
            "Bad Name",
        ] {
            let err = submit_pdf_in(&runner, &dir, bad, &pdf, "job", Some(1)).unwrap_err();
            assert!(
                err.contains("打印队列名无效"),
                "设备 {bad:?} 应被拒绝：{err}"
            );
        }
        assert_eq!(runner.calls.borrow().len(), before, "非法队列名不得调用 lp");

        // 合法特殊字符（@ + .）作为单个参数传递，不拼接 shell
        submit_pdf_in(
            &runner,
            &dir,
            "Printer-1_2.3@server+foo",
            &pdf,
            "job",
            Some(2),
        )
        .unwrap();
        {
            let calls = runner.calls.borrow();
            let args = &calls.last().unwrap().1;
            assert_eq!(args[1], "Printer-1_2.3@server+foo");
            assert_eq!(args[3], "1-2");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T60 Unix：lp 缺失、非零退出、stderr 摘要、信号终止、异常输出与临时文件清理。
    #[test]
    fn t60_unix_lp缺失与非零失败与异常输出() {
        let dir = test_dir("errors");
        let pdf = b"%PDF-1.7\nx\n".to_vec();
        let base = || {
            FakeRunner::new(
                "Printer1 accepting requests since x\n",
                "system default destination: Printer1\n",
            )
        };

        // lp 缺失：明确提示安装 CUPS 客户端并可改用“打印到文件”
        let runner = base().with_lp_result(Err(CommandError::NotFound));
        let err =
            submit_pdf_in(&runner, &dir, "Printer1", &pdf, "freemind-rs", Some(1)).unwrap_err();
        assert!(
            err.contains("未找到 CUPS 命令 lp") && err.contains("打印到文件"),
            "{err}"
        );

        // lp 无法启动（权限/IO 等）：给出可读错误
        let runner = base().with_lp_result(Err(CommandError::Spawn {
            message: "permission denied".to_string(),
        }));
        let err =
            submit_pdf_in(&runner, &dir, "Printer1", &pdf, "freemind-rs", Some(1)).unwrap_err();
        assert!(
            err.contains("无法执行 CUPS 命令 lp") && err.contains("permission denied"),
            "{err}"
        );

        // 非零退出：信息包含“CUPS 提交失败”、退出状态与 stderr 内容
        let runner =
            base().with_lp_result(fail_output(1, "lp: The printer or class does not exist.\n"));
        let err =
            submit_pdf_in(&runner, &dir, "Printer1", &pdf, "freemind-rs", Some(1)).unwrap_err();
        assert!(
            err.contains("CUPS 提交失败")
                && err.contains("退出状态 1")
                && err.contains("The printer or class does not exist"),
            "{err}"
        );

        // 被信号终止（无退出码）
        let runner = base().with_lp_result(Ok(CommandOutput {
            status_code: None,
            stdout: String::new(),
            stderr: "killed by signal\n".to_string(),
        }));
        let err =
            submit_pdf_in(&runner, &dir, "Printer1", &pdf, "freemind-rs", Some(1)).unwrap_err();
        assert!(err.contains("无退出状态") || err.contains("信号"), "{err}");

        // 异常输出：多行 + Tab + 控制字符 + 超长文本 → 压成单行摘要并截断
        let noisy = format!("error:\t{}\n\u{7} more\n", "x".repeat(2000));
        let runner = base().with_lp_result(fail_output(2, &noisy));
        let err =
            submit_pdf_in(&runner, &dir, "Printer1", &pdf, "freemind-rs", Some(1)).unwrap_err();
        assert!(err.contains("退出状态 2"), "{err}");
        assert!(
            !err.contains('\n') && !err.contains('\t') && !err.contains('\u{7}'),
            "错误信息应压成单行：{err:?}"
        );
        assert!(
            err.chars().count() < 420,
            "错误信息应截断（当前 {} 字符）：{err}",
            err.chars().count()
        );

        // 成功但 stderr 有警告：仍视为成功（lp 退出码 0 即已提交）
        let runner = base().with_lp_result(Ok(CommandOutput {
            status_code: Some(0),
            stdout: "request id is Printer1-3 (1 file(s))\n".to_string(),
            stderr: "warning: something\n".to_string(),
        }));
        assert!(
            submit_pdf_in(&runner, &dir, "Printer1", &pdf, "freemind-rs", Some(1)).is_ok(),
            "lp 退出 0 时警告不应导致失败"
        );

        // 所有失败路径都应清理临时 PDF
        let leftovers = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().map(|x| x == "pdf").unwrap_or(false))
            .count();
        assert_eq!(leftovers, 0, "失败路径应清理临时 PDF");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T60 Unix：端到端打印任务（设备校验、页码范围 → PDF → lp -P）、取消后不提交与错误路径。
    #[test]
    fn t60_unix_端到端打印任务与取消不提交() {
        let dir = test_dir("e2e");
        let style = crate::layout::LayoutStyle::default();
        let mut map = crate::model::MindMap::with_root_text("CUPS 打印根");
        for i in 0..70 {
            map.add_child(1, format!("CUPS 节点 {i:02} 分页测试"), None)
                .unwrap();
        }
        let opts = PrintOptions {
            fit: PrintFit::Tile,
            scale: 1.0,
            ..PrintOptions::default()
        };
        let plan = crate::export::print_plan(&map, &style, None, &opts).unwrap();
        assert!(
            plan.page_count() >= 3,
            "测试导图应至少 3 页：{}",
            plan.page_count()
        );
        let list = "Printer1 accepting requests since x\nPrinter2 accepting requests since y\n";
        let default = "system default destination: Printer2\n";

        // 取消：第三次取消检查（已校验设备、提交前）返回 true → 不调用 lp，任务取消
        let runner = FakeRunner::new(list, default);
        let calls = runner.calls.clone();
        let backend = CupsBackend::new(runner, dir.clone());
        let checks = Cell::new(0usize);
        let cancel = || {
            let n = checks.get() + 1;
            checks.set(n);
            n >= 3
        };
        let err = run_print_job(
            &map,
            &style,
            None,
            &opts,
            "",
            &PrintJobKind::Printer {
                device: "Printer2".to_string(),
            },
            &backend,
            &cancel,
        )
        .unwrap_err();
        assert_eq!(err, PRINT_CANCELLED_MSG);
        {
            let calls = calls.borrow();
            assert!(
                calls.iter().all(|(program, _)| program != "lp"),
                "取消后不得提交 lp：{calls:?}"
            );
            assert!(
                calls
                    .iter()
                    .any(|(program, args)| program == "lpstat"
                        && args.as_slice() == ["-a".to_string()]),
                "提交前应已校验设备列表：{calls:?}"
            );
        }

        // 正常：范围 1-2 → 生成 2 页 PDF → lp -d Printer2 -P 1-2 -- <tmp>，页数正确
        let runner = FakeRunner::new(list, default);
        let calls = runner.calls.clone();
        let submitted = runner.submitted.clone();
        let backend = CupsBackend::new(runner, dir.clone());
        let outcome = run_print_job(
            &map,
            &style,
            None,
            &opts,
            "1-2",
            &PrintJobKind::Printer {
                device: "Printer2".to_string(),
            },
            &backend,
            &|| false,
        )
        .unwrap();
        assert_eq!(outcome.pages, 2);
        assert_eq!(outcome.device.as_deref(), Some("Printer2"));
        assert!(outcome.path.is_none());
        {
            let pdf = submitted.borrow();
            let pdf = pdf.first().cloned().expect("lp 应收到 PDF");
            assert_eq!(&pdf[..8], b"%PDF-1.7");
            assert_eq!(
                crate::export_pdf::debug_page_count(&pdf),
                2,
                "筛选后的 PDF 应只有 2 页"
            );
        }
        {
            let calls = calls.borrow();
            let args = calls
                .iter()
                .find(|(program, _)| program == "lp")
                .map(|(_, args)| args.clone())
                .expect("应调用 lp");
            assert_eq!(
                &args[..5],
                &[
                    "-d".to_string(),
                    "Printer2".to_string(),
                    "-P".to_string(),
                    "1-2".to_string(),
                    "--".to_string()
                ],
                "多页范围应传 -P 1-2：{args:?}"
            );
        }

        // 单页范围 “3”（>=3 页）：筛选后只有 1 页 → -P 1
        let runner = FakeRunner::new(list, default);
        let calls = runner.calls.clone();
        let backend = CupsBackend::new(runner, dir.clone());
        let outcome = run_print_job(
            &map,
            &style,
            None,
            &opts,
            "3",
            &PrintJobKind::Printer {
                device: "Printer1".to_string(),
            },
            &backend,
            &|| false,
        )
        .unwrap();
        assert_eq!(outcome.pages, 1);
        {
            let calls = calls.borrow();
            let args = calls
                .iter()
                .find(|(program, _)| program == "lp")
                .map(|(_, args)| args.clone())
                .expect("应调用 lp");
            assert_eq!(&args[..5], &["-d", "Printer1", "-P", "1", "--"]);
        }

        // 无打印机：lpstat -a 成功但无队列 → 明确错误，不调用 lp
        let runner = FakeRunner::new("", "");
        let calls = runner.calls.clone();
        let backend = CupsBackend::new(runner, dir.clone());
        let err = run_print_job(
            &map,
            &style,
            None,
            &opts,
            "",
            &PrintJobKind::Printer {
                device: "Printer2".to_string(),
            },
            &backend,
            &|| false,
        )
        .unwrap_err();
        assert!(err.contains("未检测到可用的系统打印队列"), "{err}");
        assert!(
            calls.borrow().iter().all(|(program, _)| program != "lp"),
            "无设备不得调用 lp"
        );

        // 非法页码范围：在调用任何 CUPS 命令前报错
        let runner = FakeRunner::new(list, default);
        let calls = runner.calls.clone();
        let backend = CupsBackend::new(runner, dir.clone());
        let err = run_print_job(
            &map,
            &style,
            None,
            &opts,
            "999",
            &PrintJobKind::Printer {
                device: "Printer1".to_string(),
            },
            &backend,
            &|| false,
        )
        .unwrap_err();
        assert!(err.contains("超出范围"), "{err}");
        assert!(
            calls.borrow().is_empty(),
            "非法页码不应调用任何 CUPS 命令：{:?}",
            calls.borrow()
        );

        // 设备不存在（不在 lpstat -a 列表）：明确错误，不调用 lp
        let runner = FakeRunner::new(list, default);
        let calls = runner.calls.clone();
        let backend = CupsBackend::new(runner, dir.clone());
        let err = run_print_job(
            &map,
            &style,
            None,
            &opts,
            "",
            &PrintJobKind::Printer {
                device: "Ghost".to_string(),
            },
            &backend,
            &|| false,
        )
        .unwrap_err();
        assert!(err.contains("未找到打印设备"), "{err}");
        assert!(
            calls.borrow().iter().all(|(program, _)| program != "lp"),
            "不存在的设备不得调用 lp"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// T60 Unix：新增 CUPS 提示与模板已登记英文翻译（缺翻译回退中文；动态模板按占位符重排）。
    #[test]
    fn t60_unix_提示文案已接入中英文资源() {
        use crate::i18n::{tr, translate, UiLocale};
        for zh in [
            CUPS_LPSTAT_MISSING_MSG,
            CUPS_LP_MISSING_MSG,
            CUPS_NO_QUEUE_MSG,
            CUPS_NO_DEFAULT_MSG,
        ] {
            let english = tr(UiLocale::En, zh);
            assert_ne!(english, zh, "应登记英文翻译：{zh}");
            assert!(
                english.contains("CUPS") || english.contains("default print queue"),
                "英文翻译应可读：{english}"
            );
            assert_eq!(tr(UiLocale::ZhCn, zh), zh, "中文模式应原样返回");
        }
        assert_eq!(
            translate(
                UiLocale::En,
                "CUPS 提交失败（lp 退出状态 1）：lp: The printer or class does not exist."
            ),
            "CUPS submission failed (lp 退出状态 1): lp: The printer or class does not exist."
        );
        assert_eq!(
            translate(
                UiLocale::En,
                "打印队列名无效：Bad Name（仅允许字母、数字和 _ - . @ +，且不能以 - 开头）"
            ),
            "Invalid print queue name: Bad Name (only letters, digits, and _ - . @ + are allowed, and it must not start with -)"
        );
        assert_eq!(
            translate(
                UiLocale::En,
                "枚举系统打印队列失败（lpstat -a）：退出状态 1：lpstat: Unable to connect"
            ),
            "Failed to enumerate system print queues (lpstat -a): 退出状态 1：lpstat: Unable to connect"
        );
        assert_eq!(
            translate(UiLocale::En, "无法执行 CUPS 命令 lp：permission denied"),
            "Cannot run the CUPS command lp: permission denied"
        );
        // 未登记翻译的文本仍回退中文原文，而不是显示空串或内部键。
        assert_eq!(
            translate(UiLocale::En, "尚未翻译的 CUPS 提示"),
            "尚未翻译的 CUPS 提示"
        );
    }

    /// T60 Unix：真实命令执行器在 Unix 上可执行命令、捕获 stdout 与退出码，并把缺失命令
    /// 映射为 `NotFound`。
    ///
    /// 只在 Linux/macOS 编译并运行（Windows 本机不执行）；不调用真实 CUPS，仅用系统 `echo`
    /// 验证执行器本身；真实 `lpstat`/`lp` 的路径由注入执行器的测试覆盖行为。
    #[cfg(all(unix, not(target_os = "android")))]
    #[test]
    fn t60_unix_真实命令执行器执行与缺失命令() {
        let runner = SystemCommandRunner;
        let out = runner
            .run("echo", &["freemind-rs-cups".to_string()])
            .expect("Unix 上 echo 应可执行");
        assert_eq!(out.status_code, Some(0));
        assert_eq!(out.stdout.trim(), "freemind-rs-cups");
        let missing = runner.run("freemind-rs-command-that-should-not-exist-7f3a", &[]);
        assert_eq!(missing, Err(CommandError::NotFound));
    }
}
