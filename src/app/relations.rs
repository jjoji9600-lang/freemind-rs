//! 节点关系：链接导航、箭头编辑与克隆节点。

use super::*;

impl FreemindApp {
    // -----------------------------------------------------------------------
    // 链接导航（T38）
    // -----------------------------------------------------------------------

    /// 打开主选节点的首选链接（主链接，主链接为空时取第一条额外链接）。
    ///
    /// 图内/跨图节点直接跳转并记录导航历史；外部 URL 与本地文件/目录先进入确认状态，
    /// 确认后才真正调用系统浏览器/启动器（T38）。
    pub(crate) fn open_link(&mut self, ctx: &Context) {
        let Some(id) = self.selected else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        let Some(link) = self
            .map
            .find(id)
            .and_then(|n| n.primary_link())
            .map(str::to_string)
        else {
            self.set_status(ctx, crate::i18n::trc("当前节点没有链接（Ctrl+E 可添加）"));
            return;
        };
        self.open_link_value(&link, ctx);
    }

    /// 打开指定链接文本（T38）。不修改节点上的链接；缺失目标/危险链接只提示不删除。
    pub(crate) fn open_link_value(&mut self, raw: &str, ctx: &Context) {
        let base_dir = self
            .file_path
            .as_ref()
            .and_then(|p| p.parent())
            .map(Path::to_path_buf);
        match classify_link(raw, base_dir.as_deref()) {
            LinkTarget::LocalNode { file_id } => match self.map.find_by_file_id(&file_id) {
                Some(node) => self.jump_to_link_node(node, ctx),
                None => self.show_link_notice(
                    ctx,
                    crate::ui_fmt!(
                        "当前导图中找不到节点 ID「{file_id}」（链接保留；可编辑链接或补回目标节点）"
                    ),
                ),
            },
            LinkTarget::CrossMapNode { path, file_id } => {
                self.jump_cross_map(&path, &file_id, ctx);
            }
            LinkTarget::MapFile { path } => {
                if !path.exists() {
                    self.show_link_notice(
                        ctx,
                        crate::ui_fmt!("导图文件不存在：{}", path.display()),
                    );
                    return;
                }
                self.record_link_history();
                self.open_path_with_backup(&path, ctx);
            }
            LinkTarget::Url(url) => {
                if !is_safe_link(&url) {
                    self.show_link_notice(
                        ctx,
                        crate::ui_fmt!(
                            "出于安全原因，仅支持打开 http/https/mailto 链接（当前：{url}）"
                        ),
                    );
                    return;
                }
                self.pending_link_open = Some(PendingLinkOpen {
                    kind: LinkOpenKind::Url,
                    raw: raw.trim().to_string(),
                    target: url,
                    path: None,
                });
                self.set_status(
                    ctx,
                    crate::i18n::trc("打开外部链接前请确认（在确认窗口中选择“打开”）"),
                );
            }
            LinkTarget::LocalPath { path } => {
                if !path.exists() {
                    self.show_link_notice(
                        ctx,
                        crate::ui_fmt!("链接指向的资源不存在：{}", path.display()),
                    );
                    return;
                }
                self.pending_link_open = Some(PendingLinkOpen {
                    kind: LinkOpenKind::LocalPath,
                    raw: raw.trim().to_string(),
                    target: path.display().to_string(),
                    path: Some(path),
                });
                self.set_status(
                    ctx,
                    crate::i18n::trc("打开外部资源前请确认（在确认窗口中选择“打开”）"),
                );
            }
            LinkTarget::RelativeWithoutBase { raw } => self.show_link_notice(
                ctx,
                crate::ui_fmt!(
                    "当前文档尚未保存，无法解析相对路径链接「{raw}」；请先保存文档再打开"
                ),
            ),
            LinkTarget::Unsafe { raw } => self.show_link_notice(
                ctx,
                crate::ui_fmt!("不支持的链接类型或出于安全原因已阻止打开：{raw}"),
            ),
            LinkTarget::Invalid { detail } => {
                self.show_link_notice(ctx, crate::ui_fmt!("链接无效：{detail}"))
            }
        }
    }

    /// 记录“缺失目标/危险链接”等提示（弹窗 + 状态栏）；链接本身保持原样。
    pub(in crate::app) fn show_link_notice(&mut self, ctx: &Context, msg: impl Into<String>) {
        let msg = msg.into();
        self.set_status(ctx, msg.clone());
        self.link_notice = Some(msg);
    }

    /// 确认打开等待中的外部资源（T38）：URL 交给系统浏览器，本地文件/目录交给系统启动器。
    pub(crate) fn confirm_link_open(&mut self, ctx: &Context) {
        let Some(pending) = self.pending_link_open.take() else {
            return;
        };
        match pending.kind {
            LinkOpenKind::Url => match webbrowser::open(&pending.target) {
                Ok(_) => self.set_status(ctx, crate::ui_fmt!("已在浏览器打开 {}", pending.target)),
                Err(e) => self.show_link_notice(ctx, crate::ui_fmt!("打开链接失败：{e}")),
            },
            LinkOpenKind::LocalPath => {
                let Some(path) = pending.path else {
                    self.show_link_notice(ctx, crate::i18n::trc("打开本地资源失败：路径缺失"));
                    return;
                };
                match crate::platform::open_local_path(&path) {
                    Ok(()) => {
                        self.set_status(ctx, crate::ui_fmt!("已交给系统打开 {}", path.display()))
                    }
                    Err(e) => self.show_link_notice(ctx, e),
                }
            }
        }
    }

    /// 取消打开外部资源（T38）。
    pub(crate) fn cancel_link_open(&mut self, ctx: &Context) {
        if self.pending_link_open.take().is_some() {
            self.set_status(ctx, crate::i18n::trc("已取消打开外部资源"));
        }
    }

    /// 关闭链接提示窗口（T38）。
    pub(crate) fn dismiss_link_notice(&mut self) {
        self.link_notice = None;
    }

    /// 跳转到当前导图中的目标节点：记录导航历史、展开祖先、选中并居中（T38）。
    pub(in crate::app) fn jump_to_link_node(&mut self, node: NodeId, ctx: &Context) {
        self.record_link_history();
        self.focus_linked_node(node, ctx, crate::i18n::trc("已通过链接跳转"));
    }

    /// 聚焦目标节点（展开祖先 + 选中 + 居中），用于链接跳转与前进/后退（T38）。
    ///
    /// 与 T23/T46/T47 视图协同：目标被条件过滤隐藏时先清除过滤；目标位于专注或
    /// 仅路径投影之外时由 `select_only` 自动退出对应视图（不改原树）。
    pub(in crate::app) fn focus_linked_node(&mut self, node: NodeId, ctx: &Context, prefix: &str) {
        if self.map.find(node).is_none() {
            self.show_link_notice(ctx, crate::i18n::trc("链接目标节点已不存在"));
            return;
        }
        let cleared_filter = self.reveal_link_target(node, ctx);
        let title = self
            .map
            .find(node)
            .map(node_title_plain)
            .unwrap_or_default();
        let brief: String = title.chars().take(24).collect();
        self.set_status(
            ctx,
            if cleared_filter {
                crate::ui_fmt!("{prefix}：{brief}（目标被条件过滤隐藏，已清除过滤）")
            } else {
                format!("{prefix}：{brief}")
            },
        );
    }

    /// 让链接目标在真实树中可见并选中：必要时清除条件过滤、展开祖先，并自动退出
    /// 专注/仅路径投影；返回是否清除了条件过滤（T23/T46/T47 协同，T38）。
    pub(in crate::app) fn reveal_link_target(&mut self, node: NodeId, ctx: &Context) -> bool {
        let cleared_filter = self
            .map
            .find(node)
            .map(|n| n.filter_hidden)
            .unwrap_or(false);
        if cleared_filter {
            self.clear_filter(ctx);
        }
        self.map.expand_ancestors(node);
        self.select_only(node);
        self.ensure_visible_pending = Some(node);
        self.center_node_pending = Some(node);
        cleared_filter
    }

    /// 跳转到另一个 `.mm` 文件中的节点（T38）。
    ///
    /// 目标文件已打开时切换标签页并按文件内 ID 定位；未打开时先解析验证节点存在，
    /// 再通过现有打开流程载入，避免“先打开再报缺失”。路径解析基于当前文档目录，
    /// 因此整体移动地图目录后相对跨图链接仍然有效。
    pub(in crate::app) fn jump_cross_map(&mut self, path: &Path, file_id: &str, ctx: &Context) {
        if !path.exists() {
            self.show_link_notice(
                ctx,
                crate::ui_fmt!("跨图链接目标文件不存在：{}", path.display()),
            );
            return;
        }
        if let Some(idx) = self.find_tab_by_path(path) {
            let found = if idx == self.tabs.active {
                self.map.find_by_file_id(file_id)
            } else {
                self.tabs.entries[idx].doc.map.find_by_file_id(file_id)
            };
            if found.is_none() {
                self.show_link_notice(
                    ctx,
                    crate::ui_fmt!(
                        "目标文件 {} 中找不到节点 ID「{file_id}」（链接保留）",
                        path.display()
                    ),
                );
                return;
            }
            self.record_link_history();
            if idx != self.tabs.active {
                self.switch_tab(idx, ctx);
            }
            match self.map.find_by_file_id(file_id) {
                Some(runtime) => {
                    self.focus_linked_node(runtime, ctx, crate::i18n::trc("已跨图跳转"))
                }
                None => self.show_link_notice(ctx, crate::i18n::trc("跨图目标节点已不存在")),
            }
            return;
        }
        // 尚未打开：先解析验证，避免打开新标签页后才发现目标缺失。
        let parsed = std::fs::read(path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| mm::parse(&bytes).map_err(|e| format!("{e:#}")));
        match parsed {
            Ok(map) => {
                if map.find_by_file_id(file_id).is_none() {
                    self.show_link_notice(
                        ctx,
                        crate::ui_fmt!(
                            "目标文件 {} 中找不到节点 ID「{file_id}」（链接保留）",
                            path.display()
                        ),
                    );
                    return;
                }
            }
            Err(e) => {
                self.show_link_notice(ctx, crate::ui_fmt!("跨图链接目标文件无法解析：{e}"));
                return;
            }
        }
        self.record_link_history();
        self.open_path_with_backup(path, ctx);
        match self.map.find_by_file_id(file_id) {
            Some(runtime) => self.focus_linked_node(runtime, ctx, crate::i18n::trc("已跨图跳转")),
            None => self.show_link_notice(
                ctx,
                crate::ui_fmt!("已打开 {} 但未找到节点 ID「{file_id}」", path.display()),
            ),
        }
    }

    /// 记录当前选中位置到后退栈并清空前进栈（T38；最多保留 50 条）。
    pub(in crate::app) fn record_link_history(&mut self) {
        let Some(loc) = self.current_link_location() else {
            return;
        };
        if self.link_history.back.last() != Some(&loc) {
            self.link_history.back.push(loc);
            if self.link_history.back.len() > 50 {
                self.link_history.back.remove(0);
            }
        }
        self.link_history.forward.clear();
    }

    pub(in crate::app) fn current_link_location(&self) -> Option<LinkLocation> {
        let id = self.selected?;
        let node = self.map.find(id)?;
        Some(LinkLocation {
            path: self.file_path.clone(),
            file_id: node.file_id.clone().filter(|s| !s.trim().is_empty()),
            runtime_id: id,
            title: node_title_plain(node),
        })
    }

    /// 链接导航后退（T38）：恢复上一个链接跳转前的位置（可跨标签页）。
    pub(crate) fn link_back(&mut self, ctx: &Context) {
        let Some(loc) = self.link_history.back.pop() else {
            self.set_status(ctx, crate::i18n::trc("没有可后退的链接导航"));
            return;
        };
        // 标准历史语义：把“当前所在位置”压入前进栈，再回到后退目标。
        let current = self.current_link_location();
        if self.resolve_link_location(&loc, ctx) {
            let brief: String = loc.title.chars().take(24).collect();
            if let Some(cur) = current {
                self.link_history.forward.push(cur);
            }
            self.set_status(ctx, crate::ui_fmt!("链接后退到：{brief}"));
        } else {
            self.link_history.back.push(loc);
            self.show_link_notice(
                ctx,
                crate::i18n::trc("后退目标已不存在（标签页已关闭或节点已删除）；历史记录已保留"),
            );
        }
    }

    /// 链接导航前进（T38）。
    pub(crate) fn link_forward(&mut self, ctx: &Context) {
        let Some(loc) = self.link_history.forward.pop() else {
            self.set_status(ctx, crate::i18n::trc("没有可前进的链接导航"));
            return;
        };
        let current = self.current_link_location();
        if self.resolve_link_location(&loc, ctx) {
            let brief: String = loc.title.chars().take(24).collect();
            if let Some(cur) = current {
                self.link_history.back.push(cur);
            }
            self.set_status(ctx, crate::ui_fmt!("链接前进到：{brief}"));
        } else {
            self.link_history.forward.push(loc);
            self.show_link_notice(
                ctx,
                crate::i18n::trc("前进目标已不存在（标签页已关闭或节点已删除）；历史记录已保留"),
            );
        }
    }

    /// 在已打开标签页中查找符合历史位置的标签页（T38）。
    ///
    /// 以文件路径匹配；未保存文档（`path=None`）也参与匹配。节点优先按文件内 ID 定位，
    /// 没有文件内 ID 时退回运行期 ID（同一文档内稳定）。
    pub(in crate::app) fn find_tab_for_location(&self, loc: &LinkLocation) -> Option<usize> {
        for idx in 0..self.tabs.entries.len() {
            let (map, path) = if idx == self.tabs.active {
                (&self.map, self.file_path.as_deref())
            } else {
                (
                    &self.tabs.entries[idx].doc.map,
                    self.tabs.entries[idx].doc.file_path.as_deref(),
                )
            };
            let path_ok = match (&loc.path, path) {
                (Some(a), Some(b)) => paths_same(a, b),
                (None, None) => true,
                _ => false,
            };
            if !path_ok {
                continue;
            }
            let node_ok = match loc.file_id.as_deref() {
                Some(fid) => map.find_by_file_id(fid).is_some(),
                None => map.find(loc.runtime_id).is_some(),
            };
            if node_ok {
                return Some(idx);
            }
        }
        None
    }

    /// 跳转到一个历史位置：必要时切换标签页，优先按文件内 ID 定位（T38）。
    pub(in crate::app) fn resolve_link_location(
        &mut self,
        loc: &LinkLocation,
        ctx: &Context,
    ) -> bool {
        let Some(idx) = self.find_tab_for_location(loc) else {
            return false;
        };
        if idx != self.tabs.active {
            self.switch_tab(idx, ctx);
        }
        let target = match loc.file_id.as_deref() {
            Some(fid) => self.map.find_by_file_id(fid),
            None => self.map.find(loc.runtime_id).map(|n| n.id),
        };
        let Some(target) = target else {
            return false;
        };
        self.reveal_link_target(target, ctx);
        true
    }

    /// 打开节点链接管理窗口（T38）。
    pub(crate) fn open_link_editor(&mut self, ctx: &Context) {
        let Some(id) = self.selected else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        if self.map.find(id).is_none() {
            self.set_status(ctx, crate::i18n::trc("节点已不存在"));
            return;
        }
        self.link_editor = Some(LinkEditorState {
            id,
            ..Default::default()
        });
    }

    /// 关闭链接管理窗口（T38）。
    pub(crate) fn close_link_editor(&mut self) {
        self.link_editor = None;
    }

    /// 确保节点拥有文件内 ID 并作为一次可撤销修改；返回 `(ID, 是否新分配)`（T38）。
    pub(in crate::app) fn ensure_target_file_id_for_command(
        &mut self,
        id: NodeId,
    ) -> Option<(String, bool)> {
        let existing = self
            .map
            .find(id)?
            .file_id
            .clone()
            .filter(|s| !s.trim().is_empty());
        if let Some(fid) = existing {
            return Some((fid, false));
        }
        self.push_undo();
        match self.map.ensure_file_id(id) {
            Some(fid) => {
                self.touch();
                Some((fid, true))
            }
            None => {
                self.undo.pop();
                None
            }
        }
    }

    /// 复制主选节点的图内链接（`#ID`）到系统剪贴板（T38）。
    ///
    /// 目标节点没有文件内 ID 时，先分配唯一 ID（可撤销、标记未保存），保证链接保存后仍可解析。
    pub(crate) fn copy_node_link_local(&mut self, ctx: &Context) {
        let Some(id) = self.selected else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        if self.map.find(id).is_none() {
            self.set_status(ctx, crate::i18n::trc("节点已不存在"));
            return;
        }
        // T47：只读模式允许复制已有 ID 的链接，但禁止为目标节点补写 ID。
        let needs_id = self
            .map
            .find(id)
            .map(|n| n.file_id.as_deref().map(str::trim).unwrap_or("").is_empty())
            .unwrap_or(false);
        if needs_id
            && !self.ensure_writable(ctx, crate::i18n::trc("复制节点链接时为目标节点分配 ID"))
        {
            return;
        }
        let Some((fid, added)) = self.ensure_target_file_id_for_command(id) else {
            self.set_status(ctx, crate::i18n::trc("节点已不存在"));
            return;
        };
        let link = format!("#{fid}");
        self.clipboard.clear();
        self.clipboard_text = Some(link.clone());
        ctx.copy_text(link.clone());
        self.set_status(
            ctx,
            if added {
                crate::ui_fmt!("已复制节点链接 {link}（已为目标节点分配 ID）")
            } else {
                crate::ui_fmt!("已复制节点链接 {link}")
            },
        );
    }

    /// 复制主选节点的跨图相对链接（`文件名.mm#ID`）到系统剪贴板（T38）。
    ///
    /// 链接以当前导图文件名为基准，适用于同目录下的其它导图；未保存文档无法生成。
    pub(crate) fn copy_node_link_cross_map(&mut self, ctx: &Context) {
        let Some(id) = self.selected else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        let Some(path) = self.file_path.clone() else {
            self.set_status(
                ctx,
                crate::i18n::trc("当前文档尚未保存，无法生成跨图相对链接；请先保存"),
            );
            return;
        };
        let Some(fname) = path
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::to_string)
        else {
            self.set_status(ctx, crate::i18n::trc("当前文件路径无法生成跨图链接"));
            return;
        };
        if self.map.find(id).is_none() {
            self.set_status(ctx, crate::i18n::trc("节点已不存在"));
            return;
        }
        let needs_id = self
            .map
            .find(id)
            .map(|n| n.file_id.as_deref().map(str::trim).unwrap_or("").is_empty())
            .unwrap_or(false);
        if needs_id
            && !self.ensure_writable(ctx, crate::i18n::trc("复制跨图链接时为目标节点分配 ID"))
        {
            return;
        }
        let Some((fid, added)) = self.ensure_target_file_id_for_command(id) else {
            self.set_status(ctx, crate::i18n::trc("节点已不存在"));
            return;
        };
        let link = format!("{fname}#{fid}");
        self.clipboard.clear();
        self.clipboard_text = Some(link.clone());
        ctx.copy_text(link.clone());
        self.set_status(
            ctx,
            if added {
                crate::ui_fmt!("已复制跨图相对链接 {link}（已为目标节点分配 ID）")
            } else {
                crate::ui_fmt!("已复制跨图相对链接 {link}（相对于同目录导图）")
            },
        );
    }

    /// 向节点添加一条链接（自由文本；去重；主链接为空时写 `LINK`，否则存为额外链接，T38）。
    pub(crate) fn add_node_link(&mut self, id: NodeId, raw: &str, ctx: &Context) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("添加节点链接")) {
            return false;
        }
        let raw = raw.trim();
        if raw.is_empty() {
            self.set_status(ctx, crate::i18n::trc("链接不能为空，未修改"));
            return false;
        }
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, crate::i18n::trc("节点已不存在"));
            return false;
        };
        if node.all_links().iter().any(|l| l.trim() == raw) {
            self.set_status(ctx, crate::i18n::trc("该链接已存在，未修改"));
            return false;
        }
        let primary = node.link.as_deref().map(str::trim).unwrap_or("").is_empty();
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            n.add_link_value(raw);
        }
        self.touch();
        self.set_status(
            ctx,
            if primary {
                crate::ui_fmt!("已添加主链接 {raw}")
            } else {
                crate::ui_fmt!(
                    "已添加额外链接 {raw}（FreeMind 只识别 LINK 主链接，本程序保存完整）"
                )
            },
        );
        true
    }

    /// 删除节点的指定链接（`0` 为主链接；删除主链接时提升第一条额外链接，T38）。
    pub(crate) fn remove_node_link(&mut self, id: NodeId, index: usize, ctx: &Context) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("删除节点链接")) {
            return false;
        }
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, crate::i18n::trc("节点已不存在"));
            return false;
        };
        if index >= node.all_links().len() {
            self.set_status(ctx, crate::i18n::trc("链接已不存在，未修改"));
            return false;
        }
        self.push_undo();
        let removed = self
            .map
            .find_mut(id)
            .map(|n| n.remove_link_at(index))
            .unwrap_or(false);
        if !removed {
            self.undo.pop();
            self.set_status(ctx, crate::i18n::trc("链接已不存在，未修改"));
            return false;
        }
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已删除链接"));
        true
    }

    /// 把节点的指定链接提升为主链接（`LINK`），T38。
    pub(crate) fn promote_node_link(&mut self, id: NodeId, index: usize, ctx: &Context) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("设为主链接")) {
            return false;
        }
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, crate::i18n::trc("节点已不存在"));
            return false;
        };
        if index == 0 || index >= node.all_links().len() {
            self.set_status(
                ctx,
                crate::i18n::trc("无法提升该链接（已是主链接或不存在）"),
            );
            return false;
        }
        self.push_undo();
        let promoted = self
            .map
            .find_mut(id)
            .map(|n| n.promote_link(index))
            .unwrap_or(false);
        if !promoted {
            self.undo.pop();
            return false;
        }
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已设为主链接（写入 FreeMind LINK）"));
        true
    }

    /// 把节点链接到当前导图中的另一个节点（目标选择，T38）。
    ///
    /// 自动确保目标拥有唯一文件内 ID，添加 `#ID` 链接；一次撤销，失败不修改文档。
    pub(crate) fn add_internal_link_to_node(
        &mut self,
        from: NodeId,
        target: NodeId,
        ctx: &Context,
    ) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("添加内部链接")) {
            return false;
        }
        if from == target {
            self.set_status(ctx, crate::i18n::trc("不能把节点链接到自身"));
            return false;
        }
        if self.map.find(from).is_none() || self.map.find(target).is_none() {
            self.set_status(ctx, crate::i18n::trc("节点已不存在"));
            return false;
        }
        let existing_fid = self
            .map
            .find(target)
            .and_then(|n| n.file_id.clone())
            .filter(|s| !s.trim().is_empty());
        if let Some(fid) = existing_fid.as_deref() {
            let candidate = format!("#{fid}");
            if self
                .map
                .find(from)
                .map(|n| n.all_links().iter().any(|l| l.trim() == candidate))
                .unwrap_or(false)
            {
                self.set_status(ctx, crate::i18n::trc("该节点已链接到目标节点"));
                return false;
            }
        }
        self.push_undo();
        let Some(fid) = self.map.ensure_file_id(target) else {
            self.undo.pop();
            self.set_status(ctx, crate::i18n::trc("目标节点已不存在"));
            return false;
        };
        let raw = format!("#{fid}");
        let added = self
            .map
            .find_mut(from)
            .map(|n| n.add_link_value(&raw))
            .unwrap_or(false);
        if !added {
            if let Some(prev) = self.undo.pop() {
                self.map = prev;
            }
            self.set_status(
                ctx,
                crate::i18n::trc("未添加链接（节点已不存在或链接已存在）"),
            );
            return false;
        }
        self.touch();
        let title = self
            .map
            .find(target)
            .map(node_title_plain)
            .unwrap_or_default();
        let brief: String = title.chars().take(24).collect();
        self.set_status(ctx, crate::ui_fmt!("已链接到节点「{brief}」"));
        true
    }

    // -----------------------------------------------------------------------
    // 箭头编辑（T39）
    // -----------------------------------------------------------------------

    /// 打开箭头编辑窗口（T39）：预填当前属性原文（保留无法解析的扩展文本，不擅自改写）。
    pub(crate) fn open_arrow_editor(&mut self, from: NodeId, index: usize, ctx: &Context) {
        let Some(arrow) = self
            .map
            .find(from)
            .and_then(|n| n.arrowlinks.get(index))
            .cloned()
        else {
            self.arrow_editor = None;
            self.set_status(ctx, crate::i18n::trc("箭头链接已不存在"));
            return;
        };
        self.arrow_editor = Some(ArrowEditorState {
            from,
            index,
            start_arrow: arrow.start_arrow.clone().unwrap_or_default(),
            end_arrow: arrow.end_arrow.clone().unwrap_or_default(),
            color: arrow.color.clone().unwrap_or_default(),
            shape: arrow.extra_value("SHAPE").unwrap_or("").to_string(),
            start_inclination: arrow
                .extra_value("STARTINCLINATION")
                .unwrap_or("")
                .to_string(),
            end_inclination: arrow
                .extra_value("ENDINCLINATION")
                .unwrap_or("")
                .to_string(),
            status: String::new(),
        });
    }

    /// 关闭箭头编辑窗口（T39）。
    pub(crate) fn close_arrow_editor(&mut self) {
        self.arrow_editor = None;
    }

    /// 校验箭头编辑表单并应用（T39）；失败时只更新窗口内提示，不修改文档/撤销栈。
    pub(crate) fn apply_arrow_editor_form(
        &mut self,
        ctx: &Context,
        state: &ArrowEditorState,
    ) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("编辑箭头链接")) {
            if let Some(editor) = self.arrow_editor.as_mut() {
                editor.status = self.status.clone();
            }
            return false;
        }
        fn trim_opt(s: &str) -> Option<String> {
            let t = s.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_string())
            }
        }
        // 读取现有箭头属性原文：未改动的文本保持原样，改动后规范化写入，避免破坏已知格式。
        let existing = self
            .map
            .find(state.from)
            .and_then(|n| n.arrowlinks.get(state.index))
            .cloned();
        let existing_color = existing.as_ref().and_then(|a| a.color.clone());
        let existing_shape = existing
            .as_ref()
            .and_then(|a| a.extra_value("SHAPE"))
            .map(str::to_string);
        let existing_start = existing
            .as_ref()
            .and_then(|a| a.extra_value("STARTINCLINATION"))
            .map(str::to_string);
        let existing_end = existing
            .as_ref()
            .and_then(|a| a.extra_value("ENDINCLINATION"))
            .map(str::to_string);

        let raw_color = trim_opt(&state.color);
        let color = match raw_color {
            Some(c) => {
                if !c.starts_with('#') || crate::theme::parse_hex(&c).is_none() {
                    return arrow_editor_invalid(
                        self,
                        ctx,
                        crate::ui_fmt!("颜色格式不合法：{c}（需要 #RGB 或 #RRGGBB，留空恢复默认）"),
                    );
                }
                if existing_color.as_deref() == Some(c.as_str()) {
                    Some(c)
                } else {
                    // 规范化成 FreeMind 常见的 #rrggbb 小写写法。
                    let col = crate::theme::parse_hex(&c).unwrap_or(Color32::BLACK);
                    Some(format!("#{:02x}{:02x}{:02x}", col.r(), col.g(), col.b()))
                }
            }
            None => None,
        };
        let shape = trim_opt(&state.shape);
        if let Some(s) = &shape {
            if s.chars().any(|c| c.is_control() || c.is_whitespace()) {
                return arrow_editor_invalid(
                    self,
                    ctx,
                    crate::ui_fmt!(
                        "形状名称不合法：{s}（可填 CUBIC_CURVE / LINE / FLOW，留空恢复默认）"
                    ),
                );
            }
        }
        let shape = shape.map(|s| {
            if existing_shape.as_deref() == Some(s.as_str()) {
                s
            } else {
                match s.to_ascii_uppercase().as_str() {
                    "CUBIC_CURVE" | "LINE" | "FLOW" => s.to_ascii_uppercase(),
                    _ => s,
                }
            }
        });
        let raw_start_inclination = trim_opt(&state.start_inclination);
        let start_inclination = match raw_start_inclination {
            Some(s) => match parse_inclination(&s) {
                Some(p) => {
                    if existing_start.as_deref() == Some(s.as_str()) {
                        Some(s)
                    } else {
                        Some(format_inclination(p))
                    }
                }
                None => {
                    return arrow_editor_invalid(
                        self,
                        ctx,
                        crate::ui_fmt!(
                            "起点控制点格式不合法：{s}（需要 “x;y” 或 “x;y;”，留空恢复默认）"
                        ),
                    )
                }
            },
            None => None,
        };
        let raw_end_inclination = trim_opt(&state.end_inclination);
        let end_inclination = match raw_end_inclination {
            Some(s) => match parse_inclination(&s) {
                Some(p) => {
                    if existing_end.as_deref() == Some(s.as_str()) {
                        Some(s)
                    } else {
                        Some(format_inclination(p))
                    }
                }
                None => {
                    return arrow_editor_invalid(
                        self,
                        ctx,
                        crate::ui_fmt!(
                            "终点控制点格式不合法：{s}（需要 “x;y” 或 “x;y;”，留空恢复默认）"
                        ),
                    )
                }
            },
            None => None,
        };
        let edit = ArrowLinkEdit {
            start_arrow: trim_opt(&state.start_arrow),
            end_arrow: trim_opt(&state.end_arrow),
            color,
            shape,
            start_inclination,
            end_inclination,
        };
        self.apply_arrowlink_edit(state.from, state.index, &edit, ctx)
    }

    /// 应用箭头编辑（T39）：只修改方向/颜色/形状/控制点；`DESTINATION`、运行期目标与
    /// 未知扩展属性（如箭头 `ID`）原样保留。无变化不产生撤销，失败不修改文档。
    pub(crate) fn apply_arrowlink_edit(
        &mut self,
        from: NodeId,
        index: usize,
        edit: &ArrowLinkEdit,
        ctx: &Context,
    ) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("编辑箭头链接")) {
            return false;
        }
        let Some(old) = self
            .map
            .find(from)
            .and_then(|n| n.arrowlinks.get(index))
            .cloned()
        else {
            self.set_status(ctx, crate::i18n::trc("箭头链接已不存在，未修改"));
            return false;
        };
        let mut preview = old.clone();
        if !edit.apply(&mut preview) {
            if let Some(editor) = self.arrow_editor.as_mut() {
                editor.status = crate::i18n::trc("箭头属性未变化").to_string();
            }
            self.set_status(ctx, crate::i18n::trc("箭头属性未变化，未修改"));
            return false;
        }
        self.push_undo();
        if let Some(n) = self.map.find_mut(from) {
            if let Some(a) = n.arrowlinks.get_mut(index) {
                *a = preview;
            }
        }
        self.touch();
        self.arrow_editor = None;
        self.set_status(
            ctx,
            crate::i18n::trc("已更新箭头链接（方向/颜色/形状/控制点）"),
        );
        true
    }

    // -----------------------------------------------------------------------
    // 克隆节点（T42）
    // -----------------------------------------------------------------------

    /// 为主选节点创建克隆兄弟（Ctrl+Shift+D；与普通复制分开）。
    ///
    /// 克隆拥有完整子树与独立 ID，并与源节点双向同步；根节点、已有克隆组内的节点
    /// 或包含克隆成员的子树会被拒绝且不修改文档。保存 `.mm` 时写入 FreeMind 完整克隆
    /// hook，重开后可恢复同步（T42 / N-02）。
    pub(crate) fn clone_selected_branch(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("创建克隆节点")) {
            return;
        }
        let Some(id) = self.selected else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        // 先预检再入撤销栈：失败不修改文档、不清空重做栈、不留下空撤销记录。
        if let Err(msg) = self.map.can_clone_node(id) {
            self.set_status(ctx, crate::ui_fmt!("无法创建克隆节点：{msg}"));
            return;
        }
        self.push_undo();
        match self.map.clone_node_after(id) {
            Ok(new_id) => {
                self.touch();
                self.select_only(new_id);
                self.ensure_visible_pending = Some(new_id);
                self.set_status(
                    ctx,
                    crate::i18n::trc("已创建克隆节点：与源节点双向同步子树；保存时写入 FreeMind 克隆 hook，重开或原版软件可继续同步"),
                );
            }
            Err(msg) => {
                // 失败不保留撤销记录、不修改文档。
                self.undo.pop();
                self.set_status(ctx, crate::ui_fmt!("无法创建克隆节点：{msg}"));
            }
        }
    }

    /// 解除主选节点的克隆关系（T42）：解除后该节点成为独立节点，其余成员继续同步。
    pub(crate) fn detach_clone_selected(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("解除克隆关系")) {
            return;
        }
        let Some(id) = self.selected else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        if self.map.unsupported_clone_affects(id) {
            self.set_status(
                ctx,
                crate::i18n::trc(
                    "该节点属于不支持的 FreeMind 克隆组（children-only/嵌套），无法在 freemind-rs 中解除；请保留原样或在 FreeMind 中处理",
                ),
            );
            return;
        }
        if !self.map.is_clone_member(id) {
            self.set_status(
                ctx,
                crate::i18n::trc("当前节点不是克隆成员（克隆组内后代节点不可单独解除）"),
            );
            return;
        }
        self.push_undo();
        if !self.map.detach_clone(id) {
            self.undo.pop();
            self.set_status(ctx, crate::i18n::trc("当前节点不是克隆成员"));
            return;
        }
        self.touch();
        self.set_status(
            ctx,
            crate::i18n::trc("已解除克隆关系：该节点成为独立副本，其余成员继续同步"),
        );
    }
}
