//! Android GameTextInput 快照 → winit `Ime` 事件转换（freemind-rs 临时补丁）。
//!
//! GameActivity 每次软键盘编辑都会给出整段编辑缓冲区（文本、选区、组合区），
//! 而 winit 0.30 的 Ime API 只支持“预编辑 + 提交”。本模块记住已经提交给应用
//! 的文本，把新快照转换成增量事件。思路来自 winit 上游 PR #4451 与 #4837。
//!
//! winit 0.30 没有 `Ime::DeleteSurrounding`，所以这里不处理输入法发起的删除；
//! 当前重点是补齐候选词提交和普通追加输入。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use android_activity::input::TextInputState;

use crate::event::Ime;

/// 与 Android 后端共享的 IME 状态：允许标志和事件转换器。
#[derive(Debug)]
pub(super) struct ImeState {
    allowed: AtomicBool,
    tracker: Mutex<Tracker>,
}

impl ImeState {
    pub(super) fn new() -> Self {
        Self {
            allowed: AtomicBool::new(false),
            tracker: Mutex::new(Tracker::default()),
        }
    }

    pub(super) fn is_allowed(&self) -> bool {
        self.allowed.load(Ordering::SeqCst)
    }

    /// 更新 IME 开关状态，返回是否发生了变化。
    ///
    /// 状态变化时清空追踪器：`Window::set_ime_allowed` 同时会把 GameTextInput
    /// 的缓冲区重置为空，两者必须保持一致，否则下一次输入会重复提交旧文本。
    pub(super) fn set_allowed(&self, allowed: bool) -> bool {
        let changed = self.allowed.swap(allowed, Ordering::SeqCst) != allowed;
        if changed {
            self.reset();
        }
        changed
    }

    /// 把一份新的 GameTextInput 快照转换成 winit IME 事件。
    pub(super) fn update(&self, state: &TextInputState) -> Vec<Ime> {
        self.lock_tracker().update(state)
    }

    /// 输入法动作键（如“完成”）到达时，结束当前尚未提交的预编辑文本。
    pub(super) fn finish(&self) -> Vec<Ime> {
        self.lock_tracker().finish()
    }

    pub(super) fn reset(&self) {
        *self.lock_tracker() = Tracker::default();
    }

    fn lock_tracker(&self) -> std::sync::MutexGuard<'_, Tracker> {
        self.tracker
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// 记录已经提交给应用的文本，以及当前展示的预编辑。
#[derive(Debug, Default)]
struct Tracker {
    /// 已提交、不含预编辑的字段文本。
    committed: String,
    /// 当前预编辑文本及选区（UTF-8 字节偏移）。
    preedit: Option<(String, (usize, usize))>,
}

impl Tracker {
    fn update(&mut self, state: &TextInputState) -> Vec<Ime> {
        // Android 快照包含整段缓冲区和 UTF-16 偏移；先拆出已提交部分与组合区。
        let mut committed = state.text.clone();
        let mut preedit = None;
        if let Some(span) = state.compose_region.as_ref() {
            let start = utf8_offset(&state.text, span.start);
            let end = utf8_offset(&state.text, span.end);
            if start < end {
                let cursor =
                    |offset: usize| utf8_offset(&state.text, offset).clamp(start, end) - start;
                let selection = (cursor(state.selection.start), cursor(state.selection.end));
                let text = committed[start..end].to_owned();
                committed.replace_range(start..end, "");
                preedit = Some((text, selection));
            }
        }

        // 只计算公共前缀，避免把此前已经提交的文本重复交给应用。
        let common = self
            .committed
            .chars()
            .zip(committed.chars())
            .take_while(|(old, new)| old == new)
            .map(|(old, _)| old.len_utf8())
            .sum::<usize>();
        let did_commit = committed.len() > common;
        let commit = did_commit.then(|| committed[common..].to_owned());

        let mut events = Vec::new();
        if let Some(commit) = commit {
            // egui 0.31 在 Commit 之前需要一次 Preedit 才能把待提交文本放入选区。
            // 这里先以该文本作为预编辑，再立即提交，语义等价于“输入后确认”。
            // 这是对 winit 0.30 标准事件序列（空 Preedit 后 Commit）的适配。
            events.push(Ime::Preedit(commit.clone(), Some((0, commit.len()))));
            events.push(Ime::Commit(commit));
        }

        let preedit_changed = self.preedit != preedit;
        match &preedit {
            Some((text, selection)) if did_commit || preedit_changed => {
                events.push(Ime::Preedit(text.clone(), Some(*selection)));
            }
            Some(_) => {}
            None if self.preedit.is_some() && !did_commit => {
                // 取消组合。使用 Some((0, 0))，让 egui-winit 收到真正的 Preedit("")
                // 并清除已插入的预编辑文本；None 只会禁用 IME，旧文本会残留。
                events.push(Ime::Preedit(String::new(), Some((0, 0))));
            }
            None => {}
        }

        self.committed = committed;
        self.preedit = preedit;
        events
    }

    /// 输入法动作键结束输入时提交当前预编辑。
    fn finish(&mut self) -> Vec<Ime> {
        let Some((text, _)) = self.preedit.take() else {
            return Vec::new();
        };
        vec![
            Ime::Preedit(text.clone(), Some((0, text.len()))),
            Ime::Commit(text),
        ]
    }
}

/// Java 的 UTF-16 偏移转成 UTF-8 字节偏移；落在代理对中间时取该字符起点。
fn utf8_offset(text: &str, units: usize) -> usize {
    let mut count = 0;
    for (byte, ch) in text.char_indices() {
        if count >= units {
            return byte;
        }
        count += ch.len_utf16();
    }
    text.len()
}
