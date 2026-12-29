//! 编辑逻辑：节点编辑、剪贴板、兄弟排序、样式修改与格式刷。

use super::*;

impl FreemindApp {
    // -----------------------------------------------------------------------
    // 编辑操作、剪贴板、兄弟排序与样式修改
    // -----------------------------------------------------------------------

    pub(crate) fn start_edit(&mut self, id: NodeId, is_new: bool, prev_dirty: bool) {
        if self.prefs.read_only {
            return;
        }
        let text = self
            .map
            .find(id)
            .map(|n| n.text.clone())
            .unwrap_or_default();
        self.editing = Some(Editing {
            id,
            buf: text,
            is_new,
            prev_dirty,
            just_opened: true,
            select_all_on_open: false,
        });
        self.set_primary_selection(id);
        self.ensure_visible_pending = Some(id);
    }

    pub(in crate::app) fn rollback_new_edit(&mut self, ed: Editing) {
        let parent = self.map.parent_of(ed.id);
        if let Some(prev) = self.undo.pop() {
            self.map = prev;
            self.dirty = ed.prev_dirty;
            self.map_rev += 1;
        } else {
            self.map.remove_node(ed.id);
            self.map_rev += 1;
        }
        // T23：撤销新建节点后同步过滤视图与选区。
        self.reapply_filter_visibility();
        if self.filter.active {
            self.prune_hidden_selection();
        }
        // T41：回滚也恢复时间基线，避免把被取消的新建算作后续编辑。
        self.time_baseline = self.map.clone();
        let next = parent
            .filter(|id| self.map.find(*id).is_some())
            .or(Some(self.map.root.id));
        if let Some(id) = next {
            self.select_only(id);
        }
    }

    pub(crate) fn commit_edit(&mut self, ctx: &Context) {
        let Some(ed) = self.editing.take() else {
            return;
        };
        // T71：提交后释放内联编辑框焦点，避免紧接着的键入被焦点状态吞掉。
        let editor_id = egui::Id::new((self.current_pane_key(), "inline_node_editor", ed.id));
        ctx.memory_mut(|m| {
            m.surrender_focus(editor_id);
        });
        if self.prefs.read_only {
            return;
        }
        if self.map.unsupported_clone_affects(ed.id) {
            let id = ed.id;
            if ed.is_new {
                self.rollback_new_edit(ed);
            } else {
                self.set_primary_selection(id);
            }
            self.set_status(
                ctx,
                crate::i18n::trc("该节点位于不支持的 FreeMind 克隆保护范围，已取消文字修改"),
            );
            return;
        }
        let new_text = ed.buf.trim_end().to_string();
        let old_text = self
            .map
            .find(ed.id)
            .map(|n| n.text.clone())
            .unwrap_or_default();

        if ed.is_new && new_text.trim().is_empty() {
            self.rollback_new_edit(ed);
            return;
        }
        if new_text != old_text {
            if !ed.is_new {
                self.push_undo();
            }
            if let Some(n) = self.map.find_mut(ed.id) {
                n.text = new_text;
            }
            self.touch();
            self.set_status(ctx, crate::i18n::trc("已修改节点文字"));
        }
        self.set_primary_selection(ed.id);
        self.ensure_visible_pending = Some(ed.id);
    }

    pub(crate) fn cancel_edit(&mut self, ctx: &Context) {
        let Some(ed) = self.editing.take() else {
            return;
        };
        // T71：内联编辑框已移除，立即释放其焦点，避免下一帧直接键入被
        // `wants_keyboard_input` 误判拦截而丢字。
        let editor_id = egui::Id::new((self.current_pane_key(), "inline_node_editor", ed.id));
        ctx.memory_mut(|m| {
            m.surrender_focus(editor_id);
        });
        if ed.is_new {
            self.rollback_new_edit(ed);
        } else {
            self.set_primary_selection(ed.id);
        }
    }

    /// 在当前内联编辑缓冲区中按字符光标拆分节点（T17）。
    ///
    /// 原节点保留前半段及其子节点、备注、LINK、ID、箭头等全部既有信息；新兄弟节点
    /// 接收后半段并复制视觉样式，但不复制备注、链接、属性、ID 与箭头。光标落在
    /// 组合字符/常见 emoji 序列内部时自动对齐到安全边界；只允许在文字内部拆分。
    pub(crate) fn split_editing_at(&mut self, char_index: usize, ctx: &Context) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("拆分节点")) {
            return false;
        }
        let Some(ed) = self.editing.as_ref() else {
            self.set_status(ctx, crate::i18n::trc("请先进入节点编辑再按光标拆分"));
            return false;
        };
        let id = ed.id;
        let buf = ed.buf.clone();
        let Some(parent) = self.map.parent_of(id) else {
            self.set_status(ctx, crate::i18n::trc("根节点不支持拆分"));
            return false;
        };
        if self
            .map
            .find(id)
            .map(|n| n.rich_html.is_some())
            .unwrap_or(false)
        {
            self.set_status(ctx, crate::i18n::trc("富文本节点不支持按光标拆分"));
            return false;
        }
        let Some(boundary) = grapheme_safe_split_index(&buf, char_index) else {
            self.set_status(ctx, crate::i18n::trc("请把光标放在文字中间再拆分"));
            return false;
        };
        let mut chars = buf.chars();
        let first: String = chars.by_ref().take(boundary).collect();
        let second: String = chars.collect();
        // 记录原节点的视觉样式与根级方向，之后复制到新兄弟节点（含 T32/T35 外观字段）。
        let (
            position,
            font,
            color,
            background,
            style,
            max_width,
            wrap,
            padding_x,
            padding_y,
            border_color,
            border_width,
            border_dash,
            icons,
            cloud,
            cloud_shape,
            edge,
        ) = {
            let Some(node) = self.map.find(id) else {
                self.set_status(ctx, crate::i18n::trc("节点已不存在"));
                return false;
            };
            (
                if parent == self.map.root.id {
                    node.position.clone()
                } else {
                    None
                },
                node.font.clone(),
                node.color.clone(),
                node.background.clone(),
                node.style.clone(),
                node.max_width,
                node.wrap,
                node.padding_x,
                node.padding_y,
                node.border_color.clone(),
                node.border_width,
                node.border_dash.clone(),
                node.icons.clone(),
                node.cloud.clone(),
                node.cloud_shape.clone(),
                node.edge.clone(),
            )
        };
        let prev_dirty = self.dirty;
        self.push_undo();
        if let Some(node) = self.map.find_mut(id) {
            node.text = first;
        }
        let Some(new_id) = self.map.add_sibling(id, second, true) else {
            if let Some(prev) = self.undo.pop() {
                self.map = prev;
                self.dirty = prev_dirty;
            }
            self.set_status(ctx, crate::i18n::trc("无法插入拆分后的兄弟节点"));
            return false;
        };
        if let Some(node) = self.map.find_mut(new_id) {
            node.position = position;
            node.font = font;
            node.color = color;
            node.background = background;
            node.style = style;
            node.max_width = max_width;
            node.wrap = wrap;
            node.padding_x = padding_x;
            node.padding_y = padding_y;
            node.border_color = border_color;
            node.border_width = border_width;
            node.border_dash = border_dash;
            node.icons = icons;
            node.cloud = cloud;
            node.cloud_shape = cloud_shape;
            node.edge = edge;
            node.folded = false;
        }
        self.editing = None;
        self.touch();
        self.select_only(new_id);
        self.ensure_visible_pending = Some(new_id);
        self.set_status(ctx, crate::i18n::trc("已按光标拆分节点"));
        true
    }

    /// 处理直接键入与 IME 事件（T16）。
    ///
    /// - IME 组合期间（含候选确认的 Enter 所在帧）返回 true 并消费文本/IME 事件，
    ///   避免 Enter 等落入全局快捷键而创建新节点；
    /// - 普通可打印文本（排除 Ctrl/Alt 组合与纯空白）会先取 IME 提交文本，再开始编辑
    ///   当前主选节点；文本追加到原文字末尾，Esc 可取消，原有文字不变。
    pub(in crate::app) fn handle_direct_typing(&mut self, ctx: &Context) -> bool {
        let (ime_active, typed) =
            ctx.input(|i| typing_events(&i.events, i.modifiers.command, i.modifiers.alt));
        let meaningful = typed.chars().any(|c| !c.is_whitespace() && !c.is_control());
        if !ime_active && !meaningful {
            return false;
        }
        if meaningful {
            self.begin_direct_typing(&typed, ctx);
        }
        // 消费本帧的文本/IME 事件，避免刚打开的 TextEdit 再次插入同一批字符。
        ctx.input_mut(|i| {
            i.events
                .retain(|e| !matches!(e, egui::Event::Text(_) | egui::Event::Ime(_)));
        });
        true
    }

    /// 在当前主选节点上按已键入文本开始内联编辑（追加到原文字末尾；T16）。
    pub(in crate::app) fn begin_direct_typing(&mut self, typed: &str, ctx: &Context) -> bool {
        if !self.ensure_writable(ctx, crate::i18n::trc("直接键入编辑")) {
            return false;
        }
        if typed.is_empty() {
            return false;
        }
        let Some(id) = self.selected else {
            return false;
        };
        let (is_rich, current) = match self.map.find(id) {
            Some(node) => (node.rich_html.is_some(), node.text.clone()),
            None => return false,
        };
        if is_rich {
            self.set_status(
                ctx,
                crate::i18n::trc("富文本节点请用 F2 或双击进行富文本编辑"),
            );
            return false;
        }
        // 空白新建/首次启动导图的占位根节点“中心主题”：直接输入即整体替换，避免变成“中心主题项目计划”。
        let placeholder_root = id == self.map.root.id && current == "中心主题";
        let buf = if placeholder_root {
            typed.to_string()
        } else {
            format!("{current}{typed}")
        };
        let prev_dirty = self.dirty;
        self.start_edit(id, false, prev_dirty);
        if let Some(ed) = self.editing.as_mut() {
            ed.buf = buf;
        }
        self.set_status(
            ctx,
            crate::i18n::trc("直接键入编辑：Enter 确认，Tab 确认并添加子节点，Esc 取消"),
        );
        true
    }

    /// 编辑中按 Tab / Shift+Tab：提交当前文字并继续新建子节点（Tab）或上方兄弟（Shift+Tab）。
    ///
    /// egui TextEdit 默认会把 Tab 当成制表符写进节点文本，这里在快捷键入口先拦截：
    /// 消费本帧 Tab 事件、提交编辑、再进入新节点的行内编辑（`just_opened` 跳过首帧判断）。
    pub(in crate::app) fn handle_edit_tab_key(&mut self, ctx: &Context) -> bool {
        if self.editing.as_ref().is_none_or(|ed| ed.just_opened) {
            return false;
        }
        // 其它窗口/搜索框打开时不拦截 Tab（交由对应输入控件处理）。
        if self.palette.is_some()
            || self.show_preferences
            || self.show_help
            || self.show_about
            || self.show_close_dialog
            || self.search.open
            || self.filter.open
            || self.note_editor.is_some()
            || self.rich_editor.is_some()
            || self.link_editor.is_some()
            || self.export_dialog.is_some()
            || self.print_dialog.is_some()
            || self.pending_save.is_some()
        {
            return false;
        }
        let (tab, ime_composing) = ctx.input(|i| {
            let ime = i.events.iter().any(|e| matches!(e, egui::Event::Ime(_)));
            let mut shift = false;
            let mut plain = false;
            for event in &i.events {
                if let egui::Event::Key {
                    key: Key::Tab,
                    pressed: true,
                    modifiers,
                    ..
                } = event
                {
                    if modifiers.command || modifiers.alt {
                        continue;
                    }
                    if modifiers.shift {
                        shift = true;
                    } else {
                        plain = true;
                    }
                }
            }
            (
                if shift {
                    Some(true)
                } else if plain {
                    Some(false)
                } else {
                    None
                },
                ime,
            )
        });
        let Some(shift) = tab else {
            return false;
        };
        if ime_composing {
            return false;
        }
        // 吃掉 Tab 事件，防止同一帧内 TextEdit 把 '\t' 插进节点文字。
        ctx.input_mut(|i| {
            i.events
                .retain(|e| !matches!(e, egui::Event::Key { key: Key::Tab, .. }));
        });
        self.commit_edit(ctx);
        if shift {
            self.add_sibling_before_node(ctx);
        } else {
            self.add_child_node(ctx);
        }
        true
    }

    pub(crate) fn add_child_node(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("添加子节点")) {
            return;
        }
        let parent = self
            .selected
            .filter(|id| self.map.find(*id).is_some())
            .unwrap_or(self.map.root.id);
        let prev_dirty = self.dirty;
        self.push_undo();
        if let Some(id) = self.map.add_child(parent, "", None) {
            self.touch();
            self.start_edit(id, true, prev_dirty);
            self.set_status(
                ctx,
                crate::i18n::trc("输入子节点文字，Enter 确认，Shift+Enter 换行，Esc 取消"),
            );
        }
    }

    pub(crate) fn add_sibling_node(&mut self, ctx: &Context) {
        self.add_sibling_node_at(ctx, true);
    }

    /// 在选中节点上方插入兄弟节点（T16，Shift+Enter）；根节点下等价于添加子节点。
    pub(crate) fn add_sibling_before_node(&mut self, ctx: &Context) {
        self.add_sibling_node_at(ctx, false);
    }

    pub(in crate::app) fn add_sibling_node_at(&mut self, ctx: &Context, after: bool) {
        if !self.ensure_writable(ctx, crate::i18n::trc("添加兄弟节点")) {
            return;
        }
        let Some(sel) = self.selected else {
            self.add_child_node(ctx);
            return;
        };
        // T47：专注临时根在视图里等同于根节点，新增兄弟按新增子节点处理。
        if self.focus_root == Some(sel) {
            self.add_child_node(ctx);
            return;
        }
        // 若是根节点的一级子节点，新建兄弟自动继承同一侧方向
        let inherit_pos = if self.map.parent_of(sel) == Some(self.map.root.id) {
            self.map.find(sel).and_then(|n| n.position.clone())
        } else {
            None
        };
        let prev_dirty = self.dirty;
        self.push_undo();
        if let Some(id) = self.map.add_sibling(sel, "", after) {
            if let Some(pos) = inherit_pos {
                if let Some(n) = self.map.find_mut(id) {
                    n.position = Some(pos);
                }
            }
            self.touch();
            self.start_edit(id, true, prev_dirty);
            self.set_status(
                ctx,
                if after {
                    crate::i18n::trc("输入兄弟节点文字，Enter 确认，Shift+Enter 换行，Esc 取消")
                } else {
                    crate::i18n::trc("输入上方兄弟节点文字，Enter 确认，Shift+Enter 换行，Esc 取消")
                },
            );
        }
    }

    /// 在当前编辑缓冲区或主选节点文字末尾追加当前 UTC 时间（T16）。
    ///
    /// 时间格式为 `YYYY-MM-DD HH:MM:SS UTC`；编辑中只改缓冲区，Esc 可丢弃；
    /// 非编辑状态记一次撤销。界面菜单明确标注 UTC，避免误认为本地时间。
    pub(crate) fn insert_current_time(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("插入时间")) {
            return;
        }
        let stamp = format_system_time_utc(SystemTime::now());
        if let Some(ed) = self.editing.as_mut() {
            if !ed.buf.is_empty()
                && !ed
                    .buf
                    .chars()
                    .last()
                    .map(|c| c.is_whitespace())
                    .unwrap_or(true)
            {
                ed.buf.push(' ');
            }
            ed.buf.push_str(&stamp);
            self.set_status(ctx, crate::i18n::trc("已插入当前时间（UTC）"));
            return;
        }
        let Some(id) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        self.push_undo();
        if let Some(node) = self.map.find_mut(id) {
            if !node.text.is_empty()
                && !node
                    .text
                    .chars()
                    .last()
                    .map(|c| c.is_whitespace())
                    .unwrap_or(true)
            {
                node.text.push(' ');
            }
            node.text.push_str(&stamp);
        }
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已插入当前时间（UTC）"));
    }

    /// 解析当前选择应合并的节点：按文档顺序返回，第一个节点为保留节点（T17）。
    ///
    /// 单选时与下一个相邻同级合并；多选时要求全部为同一父节点下的连续同级节点。
    pub(in crate::app) fn resolve_merge_run(&self) -> Result<Vec<NodeId>, String> {
        let selected = self.selected_ids();
        if selected.is_empty() {
            return Err(crate::i18n::trc("请先选择要合并的节点").into());
        }
        if selected.len() == 1 {
            let first = selected[0];
            let Some(parent) = self.map.parent_of(first) else {
                return Err(crate::i18n::trc("根节点不能合并").into());
            };
            let Some(children) = self.map.find(parent).map(|p| &p.children) else {
                return Err(crate::i18n::trc("父节点已不存在").into());
            };
            let Some(pos) = children.iter().position(|n| n.id == first) else {
                return Err(crate::i18n::trc("节点已不存在").into());
            };
            let Some(next) = children.get(pos + 1).map(|n| n.id) else {
                return Err(crate::i18n::trc("没有下一个相邻同级节点可合并").into());
            };
            return Ok(vec![first, next]);
        }
        if selected.iter().any(|id| self.map.parent_of(*id).is_none()) {
            return Err(crate::i18n::trc("根节点不能合并").into());
        }
        let Some(parent) = self.map.parent_of(selected[0]) else {
            return Err(crate::i18n::trc("根节点不能合并").into());
        };
        if selected
            .iter()
            .any(|id| self.map.parent_of(*id) != Some(parent))
        {
            return Err(crate::i18n::trc("只能合并同一父节点下的相邻同级节点").into());
        }
        let Some(children) = self.map.find(parent).map(|p| &p.children) else {
            return Err(crate::i18n::trc("父节点已不存在").into());
        };
        let mut pairs: Vec<(usize, NodeId)> = Vec::with_capacity(selected.len());
        for id in selected {
            let Some(pos) = children.iter().position(|n| n.id == id) else {
                return Err(crate::i18n::trc("节点已不存在").into());
            };
            pairs.push((pos, id));
        }
        pairs.sort_by_key(|(pos, _)| *pos);
        if pairs.windows(2).any(|w| w[1].0 != w[0].0 + 1) {
            return Err(crate::i18n::trc("只能合并同一父节点下相邻的同级节点").into());
        }
        Ok(pairs.into_iter().map(|(_, id)| id).collect())
    }

    /// 生成合并后的文本、备注、子节点计数等，并校验可无损保留的元数据（T17）。
    pub(in crate::app) fn plan_merge(&self, run: &[NodeId]) -> Result<MergePlan, String> {
        if run.len() < 2 {
            return Err(crate::i18n::trc("至少需要两个相邻同级节点才能合并").into());
        }
        let survivor = run[0];
        let Some(parent) = self.map.parent_of(survivor) else {
            return Err(crate::i18n::trc("根节点不能合并").into());
        };
        let Some(children) = self.map.find(parent).map(|p| &p.children) else {
            return Err(crate::i18n::trc("父节点已不存在").into());
        };
        let mut last: Option<usize> = None;
        for id in run {
            let Some(pos) = children.iter().position(|n| n.id == *id) else {
                return Err(crate::i18n::trc("合并节点已变化，请重新选择").into());
            };
            if let Some(prev) = last {
                if pos != prev + 1 {
                    return Err(crate::i18n::trc("只能合并同一父节点下相邻的同级节点").into());
                }
            }
            last = Some(pos);
        }
        let mut nodes: Vec<&Node> = Vec::with_capacity(run.len());
        for id in run {
            let Some(node) = self.map.find(*id) else {
                return Err(crate::i18n::trc("合并节点已不存在").into());
            };
            nodes.push(node);
        }
        if nodes.iter().any(|n| n.rich_html.is_some()) {
            return Err(crate::i18n::trc("合并包含富文本节点，暂不支持；请先转为纯文本").into());
        }
        // 一个节点只能保留一个 LINK：多个不同链接会丢失信息，直接拒绝。
        let mut links: Vec<String> = Vec::new();
        for node in &nodes {
            if let Some(link) = node.link.as_deref().filter(|s| !s.is_empty()) {
                if !links.iter().any(|existing| existing == link) {
                    links.push(link.to_string());
                }
            }
        }
        if links.len() > 1 {
            return Err(crate::ui_fmt!(
                "合并节点包含多个不同链接（{} 个），无法无损保留",
                links.len()
            ));
        }
        if nodes.iter().any(|n| !n.extra_links.is_empty()) {
            return Err(
                crate::i18n::trc("合并节点包含额外链接（多链接扩展），无法无损保留").into(),
            );
        }
        // 扩展属性同名不同值无法同时写回；同名同值可去重。
        let mut extra_attrs: Vec<(String, String)> = Vec::new();
        for node in &nodes {
            for (key, value) in &node.extra_attrs {
                if let Some((_, prev)) = extra_attrs.iter().find(|(k, _)| k == key) {
                    if prev != value {
                        return Err(crate::ui_fmt!("合并节点包含冲突的扩展属性：{key}"));
                    }
                } else {
                    extra_attrs.push((key.clone(), value.clone()));
                }
            }
        }
        let note_nodes: Vec<&Node> = nodes
            .iter()
            .copied()
            .filter(|n| {
                n.note
                    .as_deref()
                    .map(|s| !s.trim().is_empty())
                    .unwrap_or(false)
            })
            .collect();
        let note_sources = note_nodes.len();
        let (note, note_html, note_formatting_lost) = if note_sources == 0 {
            (None, None, false)
        } else if note_sources == 1 {
            let source = note_nodes[0];
            (source.note.clone(), source.note_html.clone(), false)
        } else {
            let mut combined = String::new();
            let mut lost = false;
            for source in &note_nodes {
                if !combined.is_empty() {
                    combined.push_str("\n\n");
                }
                if let Some(text) = source.note.as_deref() {
                    combined.push_str(text);
                }
                if source
                    .note_html
                    .as_deref()
                    .map(crate::rich::html_body_has_formatting)
                    .unwrap_or(false)
                {
                    lost = true;
                }
            }
            (Some(combined), None, lost)
        };
        let text = merge_combined_text(&nodes);
        let children_added = nodes.iter().skip(1).map(|n| n.children.len()).sum();
        let arrows_added = nodes.iter().skip(1).map(|n| n.arrowlinks.len()).sum();
        let attributes_added = nodes.iter().skip(1).map(|n| n.attributes.len()).sum();
        let extra_attributes_added = nodes.iter().skip(1).map(|n| n.extra_attrs.len()).sum();
        let extra_xml_added = nodes.iter().skip(1).map(|n| n.extra_xml.len()).sum();
        Ok(MergePlan {
            run: run.to_vec(),
            survivor,
            text,
            note,
            note_html,
            note_sources,
            note_formatting_lost,
            children_added,
            arrows_added,
            attributes_added,
            extra_attributes_added,
            extra_xml_added,
            unique_link: links.into_iter().next(),
        })
    }

    /// 合并相邻同级节点；多个备注需要拼接时先展示预览确认（T17）。
    pub(crate) fn merge_selected_siblings(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("合并节点")) {
            return;
        }
        if self
            .focus_root
            .map(|id| self.selected_ids().contains(&id))
            .unwrap_or(false)
        {
            self.set_status(ctx, crate::i18n::trc("专注临时根节点不能合并"));
            return;
        }
        if self.editing.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先结束当前编辑再合并节点"));
            return;
        }
        let run = match self.resolve_merge_run() {
            Ok(run) => run,
            Err(msg) => {
                self.set_status(ctx, msg);
                return;
            }
        };
        let plan = match self.plan_merge(&run) {
            Ok(plan) => plan,
            Err(msg) => {
                self.set_status(ctx, msg);
                return;
            }
        };
        if plan.note_sources > 1 {
            self.pending_merge = Some(plan);
            self.set_status(
                ctx,
                crate::i18n::trc("多个节点带备注：请检查合并预览后确认"),
            );
            return;
        }
        self.apply_merge_plan(&plan, ctx);
    }

    /// 确认备注冲突的合并预览（T17）。
    pub(crate) fn confirm_merge(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("确认合并")) {
            return;
        }
        let Some(pending) = self.pending_merge.take() else {
            return;
        };
        match self.plan_merge(&pending.run) {
            Ok(plan) => self.apply_merge_plan(&plan, ctx),
            Err(msg) => self.set_status(ctx, msg),
        }
    }

    /// 取消备注冲突的合并预览（T17）。
    pub(crate) fn cancel_merge(&mut self, ctx: &Context) {
        if self.pending_merge.take().is_some() {
            self.set_status(ctx, crate::i18n::trc("已取消合并"));
        }
    }

    /// 合并后若需要为保留节点补一个文件内 ID，则生成当前地图未使用的新 ID。
    pub(in crate::app) fn unique_merge_id(&self, runtime: NodeId) -> String {
        let used: HashSet<String> = mm::all_ids(&self.map).into_values().collect();
        let base = format!("ID_{runtime}");
        let mut candidate = base.clone();
        let mut suffix = 1;
        while used.contains(&candidate) {
            candidate = format!("{base}_{suffix}");
            suffix += 1;
        }
        candidate
    }

    /// 执行合并计划：文字、备注、子树、图标、属性、箭头按原顺序并入保留节点（T17）。
    ///
    /// 被合并节点的文件内 ID 不再保留；保留节点优先沿用自身 ID，必要时接管被合并
    /// 节点的 ID，或为仍有入边箭头的无 ID 节点生成新 ID。所有仍存活节点上指向被合并
    /// 节点的箭头与 `LINK="#ID"` 重映射到保留节点，避免悬空。
    pub(in crate::app) fn apply_merge_plan(&mut self, plan: &MergePlan, ctx: &Context) {
        let run = plan.run.clone();
        let survivor = plan.survivor;
        let Some(_parent) = self.map.parent_of(survivor) else {
            self.set_status(ctx, crate::i18n::trc("根节点不能合并"));
            return;
        };
        let Some(run_ok) = self.plan_merge(&run).ok() else {
            self.set_status(ctx, crate::i18n::trc("合并节点已变化，请重新选择"));
            return;
        };
        if run_ok.survivor != survivor {
            self.set_status(ctx, crate::i18n::trc("合并节点已变化，请重新选择"));
            return;
        }
        let removed_runtime: HashSet<NodeId> = run.iter().skip(1).copied().collect();
        let run_set: HashSet<NodeId> = run.iter().copied().collect();
        let run_file_ids: HashSet<String> = run
            .iter()
            .filter_map(|id| {
                self.map
                    .find(*id)
                    .and_then(|n| n.file_id.clone())
                    .filter(|s| !s.trim().is_empty())
            })
            .collect();
        let survivor_own_id = self
            .map
            .find(survivor)
            .and_then(|n| n.file_id.clone())
            .filter(|s| !s.trim().is_empty());
        let first_removed_id = run.iter().skip(1).find_map(|id| {
            self.map
                .find(*id)
                .and_then(|n| n.file_id.clone())
                .filter(|s| !s.trim().is_empty())
        });
        let mut survivor_id = survivor_own_id.or(first_removed_id);
        let mut need_id = false;
        self.map.for_each(|node| {
            for arrow in &node.arrowlinks {
                if let Some(target) = arrow.target {
                    if run_set.contains(&target) {
                        need_id = true;
                    }
                } else if run_file_ids.contains(&arrow.destination) {
                    need_id = true;
                }
            }
        });
        if need_id && survivor_id.is_none() {
            survivor_id = Some(self.unique_merge_id(survivor));
        }
        let mut removed_ids: Vec<String> = Vec::new();
        for id in &run {
            if let Some(fid) = self.map.find(*id).and_then(|n| n.file_id.clone()) {
                if fid.trim().is_empty() || Some(&fid) == survivor_id.as_ref() {
                    continue;
                }
                if !removed_ids.contains(&fid) {
                    removed_ids.push(fid);
                }
            }
        }

        self.push_undo();
        // 依次搬移被合并节点的子树、箭头、图标、属性与未知元素，保持原始顺序。
        for merged in run.iter().skip(1) {
            let Some((children, arrows, icons, attributes, extra_attrs, extra_xml)) =
                self.map.find_mut(*merged).map(|node| {
                    (
                        std::mem::take(&mut node.children),
                        std::mem::take(&mut node.arrowlinks),
                        std::mem::take(&mut node.icons),
                        std::mem::take(&mut node.attributes),
                        std::mem::take(&mut node.extra_attrs),
                        std::mem::take(&mut node.extra_xml),
                    )
                })
            else {
                continue;
            };
            let base_children = self
                .map
                .find(survivor)
                .map(|n| n.children.len())
                .unwrap_or(0);
            let mut adjusted_extra: Vec<ExtraXml> = extra_xml
                .into_iter()
                .map(|mut extra| {
                    extra.after_children = extra.after_children.saturating_add(base_children);
                    extra
                })
                .collect();
            let Some(target) = self.map.find_mut(survivor) else {
                continue;
            };
            target.children.extend(children);
            target.arrowlinks.extend(arrows);
            for icon in icons {
                if !target.icons.contains(&icon) {
                    target.icons.push(icon);
                }
            }
            target.attributes.extend(attributes);
            for (key, value) in extra_attrs {
                if !target.extra_attrs.iter().any(|(k, _)| k == &key) {
                    target.extra_attrs.push((key, value));
                }
            }
            target.extra_xml.append(&mut adjusted_extra);
        }
        if let Some(target) = self.map.find_mut(survivor) {
            target.text = plan.text.clone();
            target.note = plan.note.clone();
            target.note_html = plan.note_html.clone();
            target.link = plan.unique_link.clone();
            if let Some(id) = survivor_id.clone() {
                target.file_id = Some(id);
            }
            target.folded = false;
        }
        // 直接从父节点摘除被合并节点，其子树与箭头已搬移，不能用 remove_node 再清理。
        for merged in run.iter().skip(1) {
            let Some(id) = self.map.parent_of(*merged) else {
                continue;
            };
            if let Some(parent_node) = self.map.find_mut(id) {
                if let Some(pos) = parent_node.children.iter().position(|n| n.id == *merged) {
                    parent_node.children.remove(pos);
                }
            }
        }
        remap_merge_references(
            &mut self.map.root,
            survivor,
            &removed_runtime,
            survivor_id.as_deref(),
            &removed_ids,
        );
        self.touch();
        self.select_only(survivor);
        self.ensure_visible_pending = Some(survivor);
        self.set_status(ctx, crate::ui_fmt!("已合并 {} 个同级节点", run.len()));
    }

    /// 在选中节点与父节点之间插入新父节点，并进入命名编辑。
    pub(crate) fn insert_parent_node(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("插入父节点")) {
            return;
        }
        let targets = self.batch_top_level_selected();
        if targets.is_empty() {
            self.set_status(ctx, crate::i18n::trc("根节点不能插入父节点"));
            return;
        }
        if targets.len() == 1 {
            let id = targets[0];
            if !self.map.can_insert_parent(id) {
                self.set_status(ctx, crate::i18n::trc("根节点不能插入父节点"));
                return;
            }
            let prev_dirty = self.dirty;
            self.push_undo();
            if let Some(new_id) = self.map.insert_parent(id, "") {
                self.touch();
                self.start_edit(new_id, true, prev_dirty);
                self.set_status(
                    ctx,
                    crate::i18n::trc("输入新父节点文字，Enter 确认，Shift+Enter 换行，Esc 取消"),
                );
            } else {
                self.undo.pop();
                self.set_status(ctx, crate::i18n::trc("无法插入父节点"));
            }
            return;
        }

        // 多选：在第一个目标的原位置插入一个新父节点，再把所有顶层目标按文档顺序
        // 移入其下；节点 ID、子树、备注与引用保持不变（T21）。
        let first = targets[0];
        let Some(first_parent) = self.map.parent_of(first) else {
            self.set_status(ctx, crate::i18n::trc("无法插入共同父节点：节点已不存在"));
            return;
        };
        let Some(first_index) = self.map.index_of(first_parent, first) else {
            self.set_status(ctx, crate::i18n::trc("无法插入共同父节点：找不到节点位置"));
            return;
        };
        if targets
            .iter()
            .any(|id| self.map.find(*id).is_none() || self.map.parent_of(*id).is_none())
        {
            self.set_status(ctx, crate::i18n::trc("无法插入共同父节点：节点已不存在"));
            return;
        }
        let root_id = self.map.root.id;
        let removed_before = targets
            .iter()
            .filter(|id| {
                self.map.parent_of(**id) == Some(first_parent)
                    && self
                        .map
                        .index_of(first_parent, **id)
                        .map(|idx| idx < first_index)
                        .unwrap_or(false)
            })
            .count();
        let inherited_position = if first_parent == root_id {
            self.map.find(first).and_then(|n| n.position.clone())
        } else {
            None
        };
        let prev_dirty = self.dirty;
        self.push_undo();
        let Some(detached) = self.detach_nodes_for_move(&targets) else {
            if let Some(prev) = self.undo.pop() {
                self.map = prev;
                self.dirty = prev_dirty;
            }
            self.set_status(ctx, crate::i18n::trc("无法插入共同父节点"));
            return;
        };
        let insert_at = first_index.saturating_sub(removed_before);
        let Some(new_id) = self.map.add_child(first_parent, "", Some(insert_at)) else {
            if let Some(prev) = self.undo.pop() {
                self.map = prev;
                self.dirty = prev_dirty;
            }
            self.set_status(ctx, crate::i18n::trc("无法插入共同父节点"));
            return;
        };
        if let Some(parent_node) = self.map.find_mut(new_id) {
            parent_node.position = inherited_position;
            parent_node.children = detached;
            // 进入共同父节点后不再是根的直接子节点，清除根级分支方向。
            for child in &mut parent_node.children {
                child.position = None;
            }
        } else {
            if let Some(prev) = self.undo.pop() {
                self.map = prev;
                self.dirty = prev_dirty;
            }
            self.set_status(ctx, crate::i18n::trc("无法插入共同父节点"));
            return;
        }
        let moved = targets.len();
        self.touch();
        self.start_edit(new_id, true, prev_dirty);
        self.set_status(
            ctx,
            crate::ui_fmt!(
                "已插入共同父节点（{moved} 个节点）；输入文字，Enter 确认，Shift+Enter 换行，Esc 取消"
            ),
        );
    }

    /// 将选中节点升一级（保留子树、ID、顺序与引用）。
    pub(crate) fn promote_selected(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("升级节点")) {
            return;
        }
        let Some(id) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        if self.focus_root == Some(id) {
            self.set_status(ctx, crate::i18n::trc("专注临时根节点不能升一级"));
            return;
        }
        if !self.map.can_promote(id) {
            self.set_status(ctx, crate::i18n::trc("根节点或根的直接子节点不能升一级"));
            return;
        }
        self.push_undo();
        if self.map.promote_node(id) {
            self.touch();
            self.set_primary_selection(id);
            self.ensure_visible_pending = Some(id);
            self.set_status(ctx, crate::i18n::trc("已升一级"));
        } else {
            self.undo.pop();
            self.set_status(ctx, crate::i18n::trc("无法升一级"));
        }
    }

    /// 将选中节点降一级，挂到前一个同级节点下。
    pub(crate) fn demote_selected(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("降级节点")) {
            return;
        }
        let Some(id) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        if self.focus_root == Some(id) {
            self.set_status(ctx, crate::i18n::trc("专注临时根节点不能降一级"));
            return;
        }
        if !self.map.can_demote(id) {
            self.set_status(ctx, crate::i18n::trc("根节点或第一个同级节点不能降一级"));
            return;
        }
        self.push_undo();
        if self.map.demote_node(id) {
            self.touch();
            self.set_primary_selection(id);
            self.ensure_visible_pending = Some(id);
            self.set_status(ctx, crate::i18n::trc("已降一级"));
        } else {
            self.undo.pop();
            self.set_status(ctx, crate::i18n::trc("无法降一级"));
        }
    }

    /// 删除当前选区（T09：多选时只删除最上层节点；根节点不可删除；一次撤销）。
    ///
    /// 选区同时包含根节点时根节点被忽略，其余可删除节点照常处理。
    pub(crate) fn delete_selected(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("删除节点")) {
            return;
        }
        let selection = self.selected_ids();
        if selection.is_empty() {
            return;
        }
        let selected_set = selection.clone();
        let root = self.map.root.id;
        // 只保留非根、且没有被其它非根选中祖先的节点（最上层）
        let targets: Vec<NodeId> = selection
            .iter()
            .copied()
            .filter(|id| !self.map.is_root(*id))
            .filter(|id| self.focus_root != Some(*id))
            .filter(|id| {
                let mut cur = self.map.parent_of(*id);
                while let Some(parent) = cur {
                    if parent != root
                        && self.focus_root != Some(parent)
                        && selected_set.contains(&parent)
                    {
                        return false;
                    }
                    cur = self.map.parent_of(parent);
                }
                true
            })
            .collect();
        if targets.is_empty() {
            self.set_status(ctx, crate::i18n::trc("根节点不能删除"));
            return;
        }
        let single = selection.len() == 1;
        // 单选保持原有后继选择：下一兄弟 / 上一兄弟 / 父节点
        let single_next = if single {
            let id = targets[0];
            let parent = self.map.parent_of(id).unwrap_or(root);
            let idx = self.map.index_of(parent, id).unwrap_or(0);
            match self.map.find(parent).map(|p| &p.children) {
                Some(list) if idx + 1 < list.len() => Some(list[idx + 1].id),
                Some(list) if idx > 0 => Some(list[idx - 1].id),
                _ => Some(parent),
            }
        } else {
            None
        };
        // 多选删除后选区落在第一个被删目标的父节点（父节点不会在被删目标内）
        let batch_next = targets
            .first()
            .and_then(|id| self.map.parent_of(*id))
            .or(Some(root));
        self.push_undo();
        let mut removed = 0usize;
        for id in &targets {
            if self.map.remove_node(*id).is_some() {
                removed += 1;
            }
        }
        if removed == 0 {
            self.undo.pop();
            self.set_status(ctx, crate::i18n::trc("未删除任何节点"));
            return;
        }
        self.touch();
        let next = single_next.or(batch_next).or(Some(root));
        if let Some(id) = next {
            self.select_only(id);
        } else {
            self.clear_selection();
        }
        if single {
            self.set_status(ctx, crate::i18n::trc("已删除节点"));
        } else {
            self.set_status(ctx, crate::ui_fmt!("已删除 {removed} 个节点"));
        }
    }

    /// 统计“删除但保留孩子”会影响的引用（T18）。
    ///
    /// 返回（指向该节点的箭头链接数、该节点自身的箭头链接数、其它节点 `LINK="#ID"` 指向数）。
    pub(in crate::app) fn keep_delete_ref_counts(&self, id: NodeId) -> (usize, usize, usize) {
        let Some(node) = self.map.find(id) else {
            return (0, 0, 0);
        };
        let outgoing = node.arrowlinks.len();
        let file_id = node
            .file_id
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string);
        let mut incoming = 0usize;
        let mut link_refs = 0usize;
        self.map.for_each(|n| {
            if n.id == id {
                return;
            }
            for a in &n.arrowlinks {
                if a.target == Some(id) {
                    incoming += 1;
                } else if a.target.is_none() {
                    if let Some(fid) = file_id.as_deref() {
                        if a.destination == fid {
                            incoming += 1;
                        }
                    }
                }
            }
            if let Some(fid) = file_id.as_deref() {
                if n.link
                    .as_deref()
                    .and_then(|link| link.strip_prefix('#'))
                    .map(|rest| rest == fid)
                    .unwrap_or(false)
                {
                    link_refs += 1;
                }
            }
        });
        (incoming, outgoing, link_refs)
    }

    /// 删除当前主选节点但保留其直接孩子（T18，Shift+Delete）。
    ///
    /// 若存在受影响的箭头或本地链接，先弹出确认窗口；无引用时直接删除。
    pub(crate) fn delete_selected_keep_children(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("删除节点并保留孩子")) {
            return;
        }
        let Some(id) = self.selected else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        if self.focus_root == Some(id) {
            self.set_status(ctx, crate::i18n::trc("专注临时根节点不能删除"));
            return;
        }
        let Some(text) = self.map.find(id).map(|n| n.text.clone()) else {
            return;
        };
        if self.map.is_root(id) {
            self.set_status(ctx, crate::i18n::trc("根节点不能删除"));
            return;
        }
        let (incoming_arrows, outgoing_arrows, link_refs) = self.keep_delete_ref_counts(id);
        if incoming_arrows + outgoing_arrows + link_refs > 0 {
            self.pending_keep_delete = Some(PendingKeepDelete {
                id,
                text,
                incoming_arrows,
                outgoing_arrows,
                link_refs,
            });
            return;
        }
        self.perform_keep_delete(id, &text, ctx);
    }

    /// 确认“删除但保留孩子”（T18），先重新确认节点仍存在且不是根。
    pub(crate) fn confirm_keep_delete(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("确认删除")) {
            return;
        }
        let Some(pending) = self.pending_keep_delete.take() else {
            return;
        };
        if self.map.find(pending.id).is_none() {
            self.set_status(ctx, crate::i18n::trc("节点已不存在，已取消删除"));
            return;
        }
        if self.map.is_root(pending.id) {
            self.set_status(ctx, crate::i18n::trc("根节点不能删除"));
            return;
        }
        self.perform_keep_delete(pending.id, &pending.text, ctx);
    }

    /// 取消“删除但保留孩子”的引用确认（T18）。
    pub(crate) fn cancel_keep_delete(&mut self, ctx: &Context) {
        if self.pending_keep_delete.take().is_some() {
            self.set_status(ctx, crate::i18n::trc("已取消删除，节点与引用保持不变"));
        }
    }

    /// 真正执行“删除但保留孩子”：一次撤销、选中首个被提升的孩子或父节点（T18）。
    pub(in crate::app) fn perform_keep_delete(&mut self, id: NodeId, text: &str, ctx: &Context) {
        if self.map.is_root(id) {
            self.set_status(ctx, crate::i18n::trc("根节点不能删除"));
            return;
        }
        let parent = self.map.parent_of(id);
        self.push_undo();
        let Some(promoted) = self.map.remove_node_keep_children(id) else {
            self.undo.pop();
            self.set_status(ctx, crate::i18n::trc("无法删除节点"));
            return;
        };
        self.touch();
        let next = promoted
            .first()
            .copied()
            .or(parent)
            .unwrap_or(self.map.root.id);
        self.select_only(next);
        self.ensure_visible_pending = Some(next);
        if promoted.is_empty() {
            self.set_status(ctx, crate::ui_fmt!("已删除节点“{text}”"));
        } else {
            self.set_status(
                ctx,
                crate::ui_fmt!("已删除节点“{text}”并保留 {} 个孩子", promoted.len()),
            );
        }
    }

    /// 排序当前主选节点的同级节点（父节点下的直接孩子；T19）。
    pub(crate) fn sort_siblings(&mut self, mode: ChildSort, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("排序同级节点")) {
            return;
        }
        let Some(id) = self.selected else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        let Some(parent) = self.map.parent_of(id) else {
            self.set_status(
                ctx,
                crate::i18n::trc("根节点没有同级节点；请使用“排序子节点”"),
            );
            return;
        };
        self.sort_children_of(parent, mode, ctx);
    }

    /// 排序当前主选节点的直接孩子（T19）；根节点也可作为父节点。
    pub(crate) fn sort_selected_children(&mut self, mode: ChildSort, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("排序子节点")) {
            return;
        }
        let Some(id) = self.selected else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        if self.map.find(id).is_none() {
            return;
        }
        self.sort_children_of(id, mode, ctx);
    }

    /// 对 `parent` 的直接孩子做稳定排序；无实际变化时不留下撤销记录（T19）。
    pub(in crate::app) fn sort_children_of(
        &mut self,
        parent: NodeId,
        mode: ChildSort,
        ctx: &Context,
    ) {
        let Some(child_count) = self.map.find(parent).map(|n| n.children.len()) else {
            return;
        };
        if child_count < 2 {
            self.set_status(ctx, crate::i18n::trc("子节点不足两个，无需排序"));
            return;
        }
        self.push_undo();
        if !self.map.sort_children(parent, mode) {
            self.undo.pop();
            self.set_status(ctx, crate::i18n::trc("同级顺序未变化"));
            return;
        }
        self.touch();
        let selected_valid = self
            .selected
            .map(|id| self.map.find(id).is_some())
            .unwrap_or(false);
        if !selected_valid {
            self.select_only(parent);
        }
        self.ensure_visible_pending = self.selected.or(Some(parent));
        self.set_status(ctx, crate::ui_fmt!("已按{}排序同级节点", mode.label()));
    }

    /// 上移或下移同级兄弟顺序（`delta < 0` 上移，`delta > 0` 下移）。
    pub(crate) fn move_selected_sibling(&mut self, ctx: &Context, delta: isize) {
        if !self.ensure_writable(ctx, crate::i18n::trc("移动节点顺序")) {
            return;
        }
        let Some(id) = self.selected else {
            return;
        };
        if self.focus_root == Some(id) {
            self.set_status(ctx, crate::i18n::trc("专注临时根节点不能调整同级顺序"));
            return;
        }
        if self.map.is_root(id) {
            return;
        }
        self.push_undo();
        if self.map.move_sibling(id, delta) {
            self.touch();
            self.ensure_visible_pending = Some(id);
            self.set_status(
                ctx,
                if delta < 0 {
                    crate::i18n::trc("已上移节点")
                } else {
                    crate::i18n::trc("已下移节点")
                },
            );
        } else {
            self.undo.pop();
        }
    }

    /// 复制选中节点及其子树；多选时忽略根、去掉祖先已选中的后代，按文档顺序
    /// 保存全部顶层子树并写入系统剪贴板（T21）。
    pub(crate) fn copy_selected(&mut self, ctx: &Context) {
        let ids = self.copy_source_ids();
        if ids.is_empty() {
            self.set_status(ctx, crate::i18n::trc("请先选择要复制的节点"));
            return;
        }
        let mut nodes: Vec<Node> = ids
            .iter()
            .filter_map(|id| self.map.find(*id).cloned())
            .collect();
        if nodes.len() != ids.len() {
            self.set_status(ctx, crate::i18n::trc("复制失败：节点已不存在"));
            return;
        }
        // N-02：复制/剪切到剪贴板不携带 FreeMind 克隆 hook，避免粘贴后伪造克隆关系。
        for n in &mut nodes {
            crate::clone_persist::strip_clone_hooks_from_tree(n);
        }
        let text = self.forest_to_text(&ids);
        self.clipboard = nodes;
        self.clipboard_text = Some(text.clone());
        ctx.copy_text(text);
        let status = if ids.len() == 1 {
            crate::i18n::trc("已复制节点（含子树）").to_string()
        } else {
            crate::ui_fmt!("已复制 {} 个顶层节点（含子树）", ids.len())
        };
        self.set_status(ctx, status);
    }

    /// 剪切选中节点及其子树；多选时按顶层目标批量剪切，一次撤销（T21）。
    pub(crate) fn cut_selected(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("剪切节点")) {
            return;
        }
        let ids = self.batch_top_level_selected();
        if ids.is_empty() {
            let selected = self.selected_ids();
            let root_only = !selected.is_empty() && selected.iter().all(|id| self.map.is_root(*id));
            self.set_status(
                ctx,
                if root_only {
                    crate::i18n::trc("根节点不能剪切")
                } else {
                    crate::i18n::trc("请先选择非根节点")
                },
            );
            return;
        }
        let mut nodes: Vec<Node> = ids
            .iter()
            .filter_map(|id| self.map.find(*id).cloned())
            .collect();
        if nodes.len() != ids.len() {
            self.set_status(ctx, crate::i18n::trc("剪切失败：节点已不存在；未修改文档"));
            return;
        }
        // N-02：剪切复制到剪贴板不携带 FreeMind 克隆 hook，粘贴出的副本保持独立。
        for n in &mut nodes {
            crate::clone_persist::strip_clone_hooks_from_tree(n);
        }
        let text = self.forest_to_text(&ids);
        let prev_dirty = self.dirty;
        // 单选剪切保持原有的后继选择（下一兄弟 / 上一兄弟 / 父节点）；
        // 多选剪切后选区落到第一个目标的父节点（T21）。
        let follow = if ids.len() == 1 {
            let id = ids[0];
            let parent = self.map.parent_of(id).unwrap_or(self.map.root.id);
            let idx = self.map.index_of(parent, id).unwrap_or(0);
            match self.map.find(parent).map(|p| &p.children) {
                Some(list) if idx + 1 < list.len() => list[idx + 1].id,
                Some(list) if idx > 0 => list[idx - 1].id,
                _ => parent,
            }
        } else {
            ids.first()
                .and_then(|id| self.map.parent_of(*id))
                .unwrap_or(self.map.root.id)
        };
        self.push_undo();
        for id in ids.iter().rev() {
            if self.map.remove_node(*id).is_none() {
                if let Some(prev) = self.undo.pop() {
                    self.map = prev;
                    self.dirty = prev_dirty;
                }
                self.set_status(ctx, crate::i18n::trc("剪切失败；未修改文档"));
                return;
            }
        }
        self.clipboard = nodes;
        self.clipboard_text = Some(text.clone());
        ctx.copy_text(text);
        self.touch();
        self.select_only(follow);
        let status = if ids.len() == 1 {
            crate::i18n::trc("已剪切节点（含子树）").to_string()
        } else {
            crate::ui_fmt!("已剪切 {} 个顶层节点（含子树）", ids.len())
        };
        self.set_status(ctx, status);
    }

    /// 复制当前主选节点的纯文字到系统剪贴板；不改写内部子树剪贴板（T19）。
    pub(crate) fn copy_selected_text(&mut self, ctx: &Context) {
        let Some(id) = self.selected else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        let Some(text) = self.map.find(id).map(|n| n.text.clone()) else {
            return;
        };
        ctx.copy_text(text.clone());
        // 纯文字已占据系统剪贴板：清掉内部子树剪贴板，避免随后 Ctrl+V 误粘贴旧分支；
        // 同时记录文本，便于沿用“外部文本是否等于上次复制”的判定。
        self.clipboard.clear();
        self.clipboard_text = Some(text);
        self.set_status(ctx, crate::i18n::trc("已复制节点纯文字"));
    }

    /// 快速复制当前主选分支为同级兄弟（T19，Ctrl+D）。
    ///
    /// 副本经 `insert_subtree` 重新分配运行期 ID 并清除文件内 ID/箭头链接，
    /// 不会产生重复 ID；一次撤销。
    pub(crate) fn duplicate_selected_branch(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("复制分支")) {
            return;
        }
        let Some(id) = self.selected else {
            self.set_status(ctx, crate::i18n::trc("请先选择一个节点"));
            return;
        };
        if self.focus_root == Some(id) {
            self.set_status(ctx, crate::i18n::trc("专注临时根节点不能复制为同级分支"));
            return;
        }
        if self.map.is_root(id) {
            self.set_status(ctx, crate::i18n::trc("根节点不能复制为同级分支"));
            return;
        }
        let Some(parent) = self.map.parent_of(id) else {
            return;
        };
        let Some(index) = self.map.index_of(parent, id) else {
            return;
        };
        let Some(subtree) = self.map.find(id).cloned() else {
            return;
        };
        let parent_is_root = parent == self.map.root.id;
        self.push_undo();
        if let Some(new_id) = self.map.insert_subtree(parent, subtree, Some(index + 1)) {
            if !parent_is_root {
                if let Some(node) = self.map.find_mut(new_id) {
                    node.position = None;
                }
            }
            self.touch();
            self.select_only(new_id);
            self.ensure_visible_pending = Some(new_id);
            self.set_status(ctx, crate::i18n::trc("已快速复制分支"));
        } else {
            self.undo.pop();
            self.set_status(ctx, crate::i18n::trc("复制分支失败"));
        }
    }

    /// 粘贴到当前选中节点下：优先检测外部剪贴板文本，若与上次内部复制一致则无损粘贴完整子树。
    pub(crate) fn paste_into_selected(&mut self, ctx: &Context, external_text: Option<&str>) {
        if !self.ensure_writable(ctx, crate::i18n::trc("粘贴节点")) {
            return;
        }
        let parent = self
            .selected
            .filter(|id| self.map.find(*id).is_some())
            .unwrap_or(self.map.root.id);

        // 系统剪贴板在 Windows 上可能把换行规范化为 CRLF；比较时统一换行，
        // 避免批量复制后的 Ctrl+V 被误判为外部文本而丢失元数据（T21）。
        let normalize = |text: &str| {
            text.replace("\r\n", "\n")
                .replace('\r', "\n")
                .trim()
                .to_string()
        };
        let use_internal = match (external_text, self.clipboard_text.as_deref()) {
            (None, _) => true,
            (Some(ext), Some(saved)) => normalize(ext) == normalize(saved),
            (Some(_), None) => false,
        };

        if use_internal && !self.clipboard.is_empty() {
            let subtrees = self.clipboard.clone();
            let count = subtrees.len();
            let prev_dirty = self.dirty;
            self.push_undo();
            let mut new_ids = Vec::with_capacity(count);
            for sub in subtrees {
                if let Some(new_id) = self.map.insert_subtree(parent, sub, None) {
                    new_ids.push(new_id);
                } else {
                    if let Some(prev) = self.undo.pop() {
                        self.map = prev;
                        self.dirty = prev_dirty;
                    }
                    self.set_status(ctx, crate::i18n::trc("粘贴失败；未修改文档"));
                    return;
                }
            }
            if let Some(&first) = new_ids.first() {
                self.touch();
                self.select_group(&new_ids, first);
                self.ensure_visible_pending = Some(first);
                let status = if count == 1 {
                    crate::i18n::trc("已粘贴子树").to_string()
                } else {
                    crate::ui_fmt!("已粘贴 {count} 个顶层子树")
                };
                self.set_status(ctx, status);
                return;
            }
            // 空剪贴板不会进入此分支；保险回滚，避免留下空撤销记录。
            if let Some(prev) = self.undo.pop() {
                self.map = prev;
                self.dirty = prev_dirty;
            }
        }

        if let Some(raw) = external_text {
            let forest = import::parse_outline_forest(raw);
            if !forest.is_empty() {
                self.push_undo();
                let mut last_id = None;
                for sub in forest {
                    if let Some(id) = self.map.insert_subtree(parent, sub, None) {
                        last_id = Some(id);
                    }
                }
                if let Some(id) = last_id {
                    self.touch();
                    self.select_only(id);
                    self.ensure_visible_pending = Some(id);
                    self.set_status(ctx, crate::i18n::trc("已从剪贴板粘贴为子节点"));
                    return;
                } else {
                    self.undo.pop();
                }
            }
        }

        self.set_status(
            ctx,
            crate::i18n::trc("剪贴板为空（提示：可使用 Ctrl+V 粘贴外部多行文本）"),
        );
    }

    pub(crate) fn toggle_fold(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("折叠/展开节点")) {
            return;
        }
        let Some(id) = self.selected else {
            return;
        };
        let has_children = self
            .map
            .find(id)
            .map(|n| !n.children.is_empty())
            .unwrap_or(false);
        if !has_children {
            self.set_status(ctx, crate::i18n::trc("该节点没有子节点"));
            return;
        }
        self.push_undo();
        if let Some(n) = self.map.find_mut(id) {
            n.folded = !n.folded;
        }
        // T22：这是用户手动折叠/展开，不应在关闭搜索时被恢复逻辑覆盖。
        self.forget_search_fold(id);
        self.touch();
    }

    pub(crate) fn set_all_folded(&mut self, folded: bool, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("折叠/展开全部")) {
            return;
        }
        self.push_undo();
        fn rec(n: &mut Node, folded: bool) {
            if !n.children.is_empty() {
                n.folded = folded;
            }
            for c in &mut n.children {
                rec(c, folded);
            }
        }
        rec(&mut self.map.root, folded);
        self.map.root.folded = false;
        // T22：展开全部/折叠全部是用户明确操作，清空搜索临时展开备份。
        self.search.fold_backup.clear();
        self.touch();
        self.set_status(
            ctx,
            if folded {
                crate::i18n::trc("已折叠全部")
            } else {
                crate::i18n::trc("已展开全部")
            },
        );
    }

    /// 从最外层（最深可见层）开始逐层向内收起一层（对齐 FreeMind `FoldOneStage`）。
    ///
    /// 每次把当前最深可见层的节点及其更深层折叠，根节点始终展开；多次调用可逐步把
    /// 整棵树收拢到只剩根节点与一级子节点。只读拒绝；无实际变化时不写撤销/脏标记。
    pub(crate) fn fold_one_level(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("逐层收起/展开")) {
            return;
        }

        // 当前可见展开树的最大深度；根节点不参与折叠（与 FreeMind 禁止折叠根一致），
        // 折叠节点视为其所在深度即为最深可见层。
        fn max_depth(n: &Node, depth: usize, is_root: bool) -> usize {
            if n.children.is_empty() || (!is_root && n.folded) {
                return depth;
            }
            n.children
                .iter()
                .map(|c| max_depth(c, depth + 1, false))
                .max()
                .unwrap_or(depth)
        }

        let depth = max_depth(&self.map.root, 0, true);
        // FreeMind: foldStageN(root, maxDepth - 1)。根节点层始终展开，所以至少保留
        // 1 层；最大深度为 0/1 时只会把隐藏的深层节点规范化折叠，不改变可见层级。
        let levels = depth.saturating_sub(1).max(1);
        let root_was_folded = self.map.root.folded;
        let mut candidate = self.map.clone();
        let changed = candidate.fold_to_level(levels);
        if changed == 0 && !root_was_folded {
            self.set_status(ctx, crate::i18n::trc("没有可继续收起的层级"));
            return;
        }

        self.push_undo();
        self.map = candidate;
        // 全局折叠操作为用户明确动作：清空搜索临时展开备份，避免关闭搜索时旧折叠回写。
        self.search.fold_backup.clear();
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已逐层收起一层"));
    }

    /// 从最内侧（最浅折叠边界）开始逐层向外展开一层（对齐 FreeMind `UnfoldOneStage`）。
    ///
    /// 每次解开最浅的折叠边界并把更深层规范化折叠；根节点始终展开。已无折叠节点时
    /// 不写撤销/脏标记。
    pub(crate) fn unfold_one_level(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("逐层收起/展开")) {
            return;
        }

        // 最浅的折叠边界（限有子节点；根节点若被折叠也计入，便于恢复根展开）。
        fn min_folded_depth(n: &Node, depth: usize) -> Option<usize> {
            if !n.children.is_empty() && n.folded {
                return Some(depth);
            }
            if n.children.is_empty() {
                return None;
            }
            n.children
                .iter()
                .filter_map(|c| min_folded_depth(c, depth + 1))
                .min()
        }

        let Some(min_depth) = min_folded_depth(&self.map.root, 0) else {
            self.set_status(ctx, crate::i18n::trc("已展开全部"));
            return;
        };
        // FreeMind: unfoldStageN(root, minDepth + 1)：解开最浅折叠边界，并把更深层折叠。
        let levels = min_depth + 1;
        let root_was_folded = self.map.root.folded;
        let mut candidate = self.map.clone();
        let changed = candidate.fold_to_level(levels);
        if changed == 0 && !root_was_folded {
            self.set_status(ctx, crate::i18n::trc("已展开全部"));
            return;
        }

        self.push_undo();
        self.map = candidate;
        self.search.fold_backup.clear();
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已逐层展开一层"));
    }

    pub(crate) fn balance_sides(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("均衡分配分支")) {
            return;
        }
        self.push_undo();
        for (i, c) in self.map.root.children.iter_mut().enumerate() {
            c.position = Some(if i % 2 == 0 { "right" } else { "left" }.to_string());
        }
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已按左右均衡分配主分支"));
    }

    /// 设置根节点一级子节点的方向（`left` / `right`，E-01 多选批量）。
    ///
    /// 目标节点属于明确多选时作用于选区内全部一级节点（非一级/根节点安全跳过），
    /// 否则只作用于该节点；一次操作最多一条撤销，无变化不写撤销/时间。只读拒绝。
    pub(crate) fn set_branch_side(&mut self, id: NodeId, side: &str, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("调整分支方向")) {
            return;
        }
        let targets = self.action_target_ids(id);
        let multi = targets.len() > 1;
        let root = self.map.root.id;
        let side_text = side.to_string();
        let mut updates: Vec<(NodeId, String)> = Vec::new();
        for tid in targets {
            if self.map.parent_of(tid) != Some(root) {
                continue;
            }
            let Some(n) = self.map.find(tid) else {
                continue;
            };
            if n.position.as_deref() == Some(side) {
                continue;
            }
            updates.push((tid, side_text.clone()));
        }
        if updates.is_empty() {
            return;
        }
        let changed = updates.len();
        let primary = if updates.iter().any(|(tid, _)| *tid == id) {
            id
        } else {
            updates[0].0
        };
        self.push_undo();
        for (tid, pos) in updates {
            if let Some(n) = self.map.find_mut(tid) {
                n.position = Some(pos);
            }
        }
        self.touch();
        self.ensure_visible_pending = Some(primary);
        self.set_status(
            ctx,
            if multi {
                if side == "left" {
                    crate::ui_fmt!("已将 {} 个节点移到左侧分支", changed)
                } else {
                    crate::ui_fmt!("已将 {} 个节点移到右侧分支", changed)
                }
            } else if side == "left" {
                crate::i18n::trc("已移到左侧分支").to_string()
            } else {
                crate::i18n::trc("已移到右侧分支").to_string()
            },
        );
    }

    /// 切换节点的内置图标（T36；E-01 多选批量）。
    ///
    /// 目标节点属于明确多选时作用于全部选中节点：若全部已含该图标（按规范标识/别名
    /// 归一化匹配），则从全部节点移除；否则只给缺少该图标的节点添加，使选区结果统一
    /// 为“全部含此图标”。未知图标仍只按原名精确匹配；一次撤销；只读拒绝。
    pub(crate) fn toggle_node_icon(&mut self, id: NodeId, icon: &str, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点图标")) {
            return;
        }
        let targets = self.action_target_ids(id);
        let multi = targets.len() > 1;
        let valid: Vec<NodeId> = targets
            .iter()
            .copied()
            .filter(|tid| self.map.find(*tid).is_some())
            .collect();
        if valid.is_empty() {
            return;
        }
        let all_have = valid.iter().all(|tid| {
            self.map
                .find(*tid)
                .map(|n| {
                    n.icons
                        .iter()
                        .any(|code| crate::icons::same_icon(code, icon))
                })
                .unwrap_or(false)
        });
        let mut updates: Vec<(NodeId, Vec<String>)> = Vec::new();
        for tid in &valid {
            let Some(n) = self.map.find(*tid) else {
                continue;
            };
            let mut icons = n.icons.clone();
            if all_have {
                if let Some(pos) = icons
                    .iter()
                    .position(|code| crate::icons::same_icon(code, icon))
                {
                    icons.remove(pos);
                }
            } else if !icons.iter().any(|code| crate::icons::same_icon(code, icon)) {
                icons.push(icon.to_string());
            }
            if icons != n.icons {
                updates.push((*tid, icons));
            }
        }
        if updates.is_empty() {
            return;
        }
        let changed = updates.len();
        self.push_undo();
        for (tid, icons) in updates {
            if let Some(n) = self.map.find_mut(tid) {
                n.icons = icons;
            }
        }
        self.touch();
        self.set_status(
            ctx,
            if multi {
                if all_have {
                    crate::ui_fmt!("已为 {} 个节点移除图标", changed)
                } else {
                    crate::ui_fmt!("已为 {} 个节点添加图标", changed)
                }
            } else {
                crate::i18n::trc("已更新节点图标").to_string()
            },
        );
    }

    /// 移除节点上指定下标的图标；其余图标（含未知图标）的名称与相对顺序不变。
    /// T36/T47/E-01：只读拒绝；下标越界不产生撤销或时间更新。明确多选时以传入节点
    /// 在该下标的图标标识为准，从全部选中节点中移除同名图标（缺失者安全跳过），
    /// 不会误删其它节点同下标但不同名的图标。
    pub(crate) fn remove_node_icon_at(&mut self, id: NodeId, index: usize, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("移除节点图标")) {
            return;
        }
        let targets = self.action_target_ids(id);
        let multi = targets.len() > 1;
        let Some(code) = self.map.find(id).and_then(|n| n.icons.get(index).cloned()) else {
            return;
        };
        let mut updates: Vec<(NodeId, Vec<String>)> = Vec::new();
        for tid in &targets {
            let Some(n) = self.map.find(*tid) else {
                continue;
            };
            let pos = if multi {
                if *tid == id {
                    Some(index)
                } else {
                    n.icons
                        .iter()
                        .position(|icon| crate::icons::same_icon(icon, &code))
                }
            } else {
                (index < n.icons.len()).then_some(index)
            };
            let Some(pos) = pos else {
                continue;
            };
            if pos >= n.icons.len() {
                continue;
            }
            let mut icons = n.icons.clone();
            icons.remove(pos);
            updates.push((*tid, icons));
        }
        if updates.is_empty() {
            return;
        }
        let changed = updates.len();
        self.push_undo();
        for (tid, icons) in updates {
            if let Some(n) = self.map.find_mut(tid) {
                n.icons = icons;
            }
        }
        self.touch();
        self.set_status(
            ctx,
            if multi {
                crate::ui_fmt!("已从 {} 个节点移除图标", changed)
            } else {
                crate::i18n::trc("已移除节点图标").to_string()
            },
        );
    }

    /// 调整节点上图标顺序：`delta` 为 -1 左移、1 右移；未知图标同样参与排序并按原样保留。
    /// T36/T47/E-01：只读拒绝；越界移动不产生撤销或时间更新。明确多选时以传入节点
    /// 该下标的图标标识为准，在各自包含该图标的选中节点内移动；已到边缘/不含该图标的
    /// 节点安全跳过。
    pub(crate) fn move_node_icon(&mut self, id: NodeId, index: usize, delta: isize, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("调整图标顺序")) {
            return;
        }
        let targets = self.action_target_ids(id);
        let multi = targets.len() > 1;
        let Some(code) = self.map.find(id).and_then(|n| n.icons.get(index).cloned()) else {
            return;
        };
        let mut updates: Vec<(NodeId, Vec<String>)> = Vec::new();
        for tid in &targets {
            let Some(n) = self.map.find(*tid) else {
                continue;
            };
            let pos = if multi {
                if *tid == id {
                    Some(index)
                } else {
                    n.icons
                        .iter()
                        .position(|icon| crate::icons::same_icon(icon, &code))
                }
            } else {
                (index < n.icons.len()).then_some(index)
            };
            let Some(pos) = pos else {
                continue;
            };
            let Some(target) = pos.checked_add_signed(delta) else {
                continue;
            };
            if pos >= n.icons.len() || target >= n.icons.len() || target == pos {
                continue;
            }
            let mut icons = n.icons.clone();
            icons.swap(pos, target);
            updates.push((*tid, icons));
        }
        if updates.is_empty() {
            if multi {
                self.set_status(ctx, crate::i18n::trc("所选节点没有可移动的图标"));
            }
            return;
        }
        let changed = updates.len();
        self.push_undo();
        for (tid, icons) in updates {
            if let Some(n) = self.map.find_mut(tid) {
                n.icons = icons;
            }
        }
        self.touch();
        self.set_status(
            ctx,
            if multi {
                crate::ui_fmt!("已调整 {} 个节点的图标顺序", changed)
            } else {
                crate::i18n::trc("已调整图标顺序").to_string()
            },
        );
    }

    /// 清除节点上的全部图标（T36/T47/E-01：只读拒绝；无图标时不产生撤销/时间更新）。
    /// 明确多选时清除全部选中节点的图标（已为空的节点跳过），一次撤销。
    pub(crate) fn clear_node_icons(&mut self, id: NodeId, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("清除节点图标")) {
            return;
        }
        let targets = self.action_target_ids(id);
        let multi = targets.len() > 1;
        let changed: Vec<NodeId> = targets
            .iter()
            .copied()
            .filter(|tid| {
                self.map
                    .find(*tid)
                    .map(|n| !n.icons.is_empty())
                    .unwrap_or(false)
            })
            .collect();
        if changed.is_empty() {
            if multi {
                self.set_status(ctx, crate::i18n::trc("选中的节点均无图标"));
            }
            return;
        }
        let count = changed.len();
        self.push_undo();
        for tid in changed {
            if let Some(n) = self.map.find_mut(tid) {
                n.icons.clear();
            }
        }
        self.touch();
        self.set_status(
            ctx,
            if multi {
                crate::ui_fmt!("已清除 {} 个节点图标", count)
            } else {
                crate::i18n::trc("已清除节点图标").to_string()
            },
        );
    }

    /// 选择并导入一个用户自定义图标（T37）；通过文件对话框选择位图文件。
    ///
    /// 只读模式拒绝；取消选择无副作用。明确多选时导入后添加到全部缺少该图标的选中节点。
    pub(crate) fn import_custom_icon_dialog(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("导入自定义图标")) {
            return;
        }
        let Some(path) = crate::platform::pick_file(
            crate::i18n::trc("导入自定义图标"),
            crate::icons::CUSTOM_ICON_EXTS,
        ) else {
            return;
        };
        self.import_custom_icon_file(&path, ctx);
    }

    /// 导入自定义图标并添加到当前明确选区的节点（T37；E-01 多选批量）。
    ///
    /// - 已保存文档：校验后复制到 `<地图目录>/icons/`，不改用户原件；
    /// - 未保存文档：暂存内存，保存时写入 `icons/` 并把引用改写为 `user:<文件名>`；
    /// - 同名不同内容自动改名、不覆盖；只接受位图，拒绝 SVG/脚本/超大文件；
    /// - 只读模式拒绝；明确多选时添加到所有尚未含该图标的选中节点，一次撤销；
    ///   全部已有或没有选中节点时不产生撤销/时间更新。
    pub(crate) fn import_custom_icon_file(&mut self, path: &Path, ctx: &Context) -> Option<String> {
        if !self.ensure_writable(ctx, crate::i18n::trc("导入自定义图标")) {
            return None;
        }
        let targets = self.selected_ids();
        if targets.is_empty() {
            self.set_status(ctx, crate::i18n::trc("请先选择要添加自定义图标的节点"));
            return None;
        }
        let multi = targets.len() > 1;
        let base = self.map_base_dir();
        match crate::icons::import_custom_icon(base.as_deref(), path) {
            Ok(imported) => {
                let code = imported.code.clone();
                let changed: Vec<NodeId> = targets
                    .iter()
                    .copied()
                    .filter(|tid| {
                        self.map
                            .find(*tid)
                            .map(|n| {
                                !n.icons
                                    .iter()
                                    .any(|existing| crate::icons::same_icon(existing, &code))
                            })
                            .unwrap_or(false)
                    })
                    .collect();
                if changed.is_empty() {
                    self.set_status(
                        ctx,
                        if multi {
                            crate::ui_fmt!(
                                "已导入自定义图标：{}（{}；选中节点均已有此图标）",
                                imported.name,
                                imported.state.label()
                            )
                        } else {
                            crate::ui_fmt!(
                                "已导入自定义图标：{}（{}；当前节点已有此图标）",
                                imported.name,
                                imported.state.label()
                            )
                        },
                    );
                    return Some(code);
                }
                let count = changed.len();
                self.push_undo();
                for tid in changed {
                    if let Some(n) = self.map.find_mut(tid) {
                        n.icons.push(code.clone());
                    }
                }
                self.touch();
                self.set_status(
                    ctx,
                    if multi {
                        crate::ui_fmt!(
                            "已导入自定义图标：{}（{}）并添加到 {} 个选中节点（可撤销）",
                            imported.name,
                            imported.state.label(),
                            count
                        )
                    } else {
                        crate::ui_fmt!(
                            "已导入自定义图标：{}（{}）并添加到当前节点（可撤销）",
                            imported.name,
                            imported.state.label()
                        )
                    },
                );
                Some(code)
            }
            Err(e) => {
                self.set_status(ctx, crate::ui_fmt!("导入自定义图标失败：{e}"));
                None
            }
        }
    }

    /// 设置节点背景色（`None` 恢复主题默认）。T47 只读拒绝；颜色未变化不写撤销/时间。
    /// E-01：目标节点属于明确多选时作用于全部选中节点，一次撤销。
    pub(crate) fn set_node_background(&mut self, id: NodeId, hex: Option<&str>, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点背景")) {
            return;
        }
        let targets = self.action_target_ids(id);
        let multi = targets.len() > 1;
        let next = hex.map(str::to_string);
        let updates = collect_appearance_updates(&self.map, &targets, |n| {
            n.background = next.clone();
        });
        if updates.is_empty() {
            self.set_status(
                ctx,
                if multi {
                    crate::i18n::trc("所选节点背景色未变化")
                } else {
                    crate::i18n::trc("节点背景色未变化")
                },
            );
            return;
        }
        let changed = self.commit_appearance_updates(updates);
        self.set_status(
            ctx,
            if multi {
                crate::ui_fmt!("已更新 {} 个节点背景色", changed)
            } else {
                crate::i18n::trc("已更新节点背景色").to_string()
            },
        );
    }

    /// 批量设置当前选区所有节点的背景色（`None` 恢复主题默认）；一次撤销记录（T09）。
    /// T47：只读模式拒绝；只有至少一个节点真实变化时才写入撤销与时间戳（T41）。
    pub(crate) fn set_selected_background(&mut self, hex: Option<&str>, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("批量修改节点背景")) {
            return;
        }
        let ids = self.selected_ids();
        if ids.is_empty() {
            self.set_status(ctx, crate::i18n::trc("请先选择节点"));
            return;
        }
        let next = hex.map(str::to_string);
        let changed = ids.iter().any(|id| {
            self.map
                .find(*id)
                .map(|n| n.background != next)
                .unwrap_or(false)
        });
        if !changed {
            self.set_status(ctx, crate::i18n::trc("所选节点背景色未变化"));
            return;
        }
        self.push_undo();
        for id in &ids {
            if let Some(n) = self.map.find_mut(*id) {
                n.background = next.clone();
            }
        }
        self.touch();
        if ids.len() == 1 {
            self.set_status(ctx, crate::i18n::trc("已更新节点背景色"));
        } else {
            self.set_status(ctx, crate::ui_fmt!("已更新 {} 个节点背景色", ids.len()));
        }
    }

    /// 设置节点文字色（`None` 自动反色）。T47 只读拒绝；颜色未变化不写撤销/时间。
    /// E-01：目标节点属于明确多选时作用于全部选中节点，一次撤销。
    #[allow(dead_code)] // 保留给外部/测试直接调用的样式写入入口（实际面板走 update_node_look）
    pub(crate) fn set_node_color(&mut self, id: NodeId, hex: Option<&str>, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点文字颜色")) {
            return;
        }
        let targets = self.action_target_ids(id);
        let multi = targets.len() > 1;
        let next = hex.map(str::to_string);
        let updates = collect_appearance_updates(&self.map, &targets, |n| {
            n.color = next.clone();
        });
        if updates.is_empty() {
            self.set_status(ctx, crate::i18n::trc("节点文字色未变化"));
            return;
        }
        let changed = self.commit_appearance_updates(updates);
        self.set_status(
            ctx,
            if multi {
                crate::ui_fmt!("已更新 {} 个节点文字色", changed)
            } else {
                crate::i18n::trc("已更新节点文字色").to_string()
            },
        );
    }

    /// 开关或修改节点云框。T47 只读拒绝；无变化不写撤销/时间。
    /// E-01：目标节点属于明确多选时作用于全部选中节点（统一为同一云框状态），一次撤销。
    pub(crate) fn set_node_cloud(&mut self, id: NodeId, cloud: Option<String>, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点云框")) {
            return;
        }
        let targets = self.action_target_ids(id);
        let multi = targets.len() > 1;
        let updates = collect_appearance_updates(&self.map, &targets, |n| {
            if cloud.is_none() {
                // 关闭云框时同步清掉形状，避免残留形状在重新开启时意外生效
                n.cloud_shape = None;
            }
            n.cloud = cloud.clone();
        });
        if updates.is_empty() {
            self.set_status(ctx, crate::i18n::trc("节点云框未变化"));
            return;
        }
        let changed = self.commit_appearance_updates(updates);
        self.set_status(
            ctx,
            if multi {
                crate::ui_fmt!("已更新 {} 个节点云框", changed)
            } else {
                crate::i18n::trc("已更新节点云框").to_string()
            },
        );
    }

    /// 更新节点字体样式（T47 只读拒绝；样式实际未变化时不写撤销/时间）。
    /// E-01：目标节点属于明确多选时对全部选中节点应用同一闭包，一次撤销。
    #[allow(dead_code)] // 保留给外部/测试直接调用的样式写入入口
    pub(crate) fn update_node_font(
        &mut self,
        id: NodeId,
        mut f: impl FnMut(&mut NodeFont),
        ctx: &Context,
    ) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点字体")) {
            return;
        }
        let targets = self.action_target_ids(id);
        let multi = targets.len() > 1;
        let updates = collect_appearance_updates(&self.map, &targets, |n| {
            let mut font = n.font.clone().unwrap_or_default();
            f(&mut font);
            n.font = if font.name.is_none() && font.size.is_none() && !font.bold && !font.italic {
                None
            } else {
                Some(font)
            };
        });
        if updates.is_empty() {
            self.set_status(ctx, crate::i18n::trc("节点字体未变化"));
            return;
        }
        let changed = self.commit_appearance_updates(updates);
        self.set_status(
            ctx,
            if multi {
                crate::ui_fmt!("已更新 {} 个节点的字体", changed)
            } else {
                crate::i18n::trc("已更新节点字体").to_string()
            },
        );
    }

    /// 重置节点字体样式为默认（T47 只读拒绝；已无字体时不写撤销/时间）。
    /// E-01：目标节点属于明确多选时重置全部选中节点的字体，一次撤销。
    #[allow(dead_code)] // 保留给外部/测试直接调用的样式写入入口
    pub(crate) fn clear_node_font(&mut self, id: NodeId, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("清除节点字体")) {
            return;
        }
        let targets = self.action_target_ids(id);
        let multi = targets.len() > 1;
        let updates = collect_appearance_updates(&self.map, &targets, |n| {
            n.font = None;
        });
        if updates.is_empty() {
            self.set_status(ctx, crate::i18n::trc("节点字体已是默认"));
            return;
        }
        let changed = self.commit_appearance_updates(updates);
        self.set_status(
            ctx,
            if multi {
                crate::ui_fmt!("已清除 {} 个节点的字体", changed)
            } else {
                crate::i18n::trc("已恢复默认字体").to_string()
            },
        );
    }

    /// 更新节点连线样式（T47 只读拒绝；样式实际未变化时不写撤销/时间）。
    /// E-01：目标节点属于明确多选时对全部选中节点应用同一闭包，一次撤销。
    #[allow(dead_code)] // 保留给外部/测试直接调用的样式写入入口
    pub(crate) fn update_node_edge(
        &mut self,
        id: NodeId,
        mut f: impl FnMut(&mut EdgeStyle),
        ctx: &Context,
    ) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改分支连线样式")) {
            return;
        }
        let targets = self.action_target_ids(id);
        let multi = targets.len() > 1;
        let updates = collect_appearance_updates(&self.map, &targets, |n| {
            let mut edge = n.edge.clone().unwrap_or_default();
            f(&mut edge);
            n.edge = if edge.color.is_none()
                && edge.style.is_none()
                && edge.width.is_none()
                && edge.dash.is_none()
            {
                None
            } else {
                Some(edge)
            };
        });
        if updates.is_empty() {
            self.set_status(ctx, crate::i18n::trc("节点连线样式未变化"));
            return;
        }
        let changed = self.commit_appearance_updates(updates);
        self.set_status(
            ctx,
            if multi {
                crate::ui_fmt!("已更新 {} 个节点的连线样式", changed)
            } else {
                crate::i18n::trc("已更新连线样式").to_string()
            },
        );
    }

    /// 清除节点连线样式（T47 只读拒绝；已无连线样式时不写撤销/时间）。
    /// E-01：目标节点属于明确多选时清除全部选中节点的连线样式，一次撤销。
    #[allow(dead_code)] // 保留给外部/测试直接调用的样式写入入口
    pub(crate) fn clear_node_edge(&mut self, id: NodeId, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("清除分支连线样式")) {
            return;
        }
        let targets = self.action_target_ids(id);
        let multi = targets.len() > 1;
        let updates = collect_appearance_updates(&self.map, &targets, |n| {
            n.edge = None;
        });
        if updates.is_empty() {
            self.set_status(ctx, crate::i18n::trc("节点连线样式已是默认"));
            return;
        }
        let changed = self.commit_appearance_updates(updates);
        self.set_status(
            ctx,
            if multi {
                crate::ui_fmt!("已清除 {} 个节点的连线样式", changed)
            } else {
                crate::i18n::trc("已恢复默认连线样式").to_string()
            },
        );
    }

    /// 通用节点外观修改（T32/T35/T47；E-01 多选批量）：合并为一条撤销记录。
    ///
    /// 只读模式先由 `ensure_writable` 拦截；目标节点属于明确多选时对所有选中节点应用
    /// 同一闭包（一次撤销/一次 touch）。先在副本上应用修改并比较外观快照：无真实变化时
    /// 不写入撤销、不清空重做、不更新 T41 时间戳，也不触发 T23 过滤刷新。
    pub(crate) fn update_node_look(
        &mut self,
        id: NodeId,
        msg: &str,
        ctx: &Context,
        f: impl FnMut(&mut Node),
    ) {
        if !self.ensure_writable(ctx, crate::i18n::trc("修改节点外观")) {
            return;
        }
        let targets = self.action_target_ids(id);
        let multi = targets.len() > 1;
        let updates = collect_appearance_updates(&self.map, &targets, f);
        if updates.is_empty() {
            self.set_status(ctx, crate::i18n::trc("节点外观未变化"));
            return;
        }
        let changed = self.commit_appearance_updates(updates);
        self.set_status(
            ctx,
            if multi {
                crate::ui_fmt!("已更新 {} 个节点外观", changed)
            } else {
                msg.to_string()
            },
        );
    }

    /// 一键重置节点外观（T32/T47；E-01 多选批量）：清空颜色、背景、形状、字体、云框、连线、
    /// 最大宽度/折行、内边距与边框；保留文字、链接、备注、属性、图标与箭头。
    /// 只读模式拒绝；已是默认外观时不写撤销/时间。明确多选时作用于全部选中节点，一次撤销。
    pub(crate) fn reset_node_appearance(&mut self, id: NodeId, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("重置节点外观")) {
            return;
        }
        let targets = self.action_target_ids(id);
        let multi = targets.len() > 1;
        let changed: Vec<NodeId> = targets
            .iter()
            .copied()
            .filter(|tid| {
                self.map
                    .find(*tid)
                    .map(theme::node_has_custom_appearance)
                    .unwrap_or(false)
            })
            .collect();
        if changed.is_empty() {
            self.set_status(ctx, crate::i18n::trc("节点外观已是默认，无需重置"));
            return;
        }
        let count = changed.len();
        self.push_undo();
        for tid in changed {
            if let Some(n) = self.map.find_mut(tid) {
                theme::clear_node_appearance(n);
            }
        }
        self.touch();
        self.set_status(
            ctx,
            if multi {
                crate::ui_fmt!("已重置 {} 个节点外观", count)
            } else {
                crate::i18n::trc("已重置节点外观").to_string()
            },
        );
    }

    /// E-01：按副本差异提交批量外观更新（一次撤销、一次 touch）。
    pub(in crate::app) fn commit_appearance_updates(
        &mut self,
        updates: Vec<(NodeId, NodeAppearance)>,
    ) -> usize {
        let changed = updates.len();
        if changed == 0 {
            return 0;
        }
        self.push_undo();
        for (id, appearance) in updates {
            if let Some(n) = self.map.find_mut(id) {
                let _ = appearance.apply_to(n);
            }
        }
        self.touch();
        changed
    }

    // -----------------------------------------------------------------------
    // 格式刷与按层级规则（T33）
    // -----------------------------------------------------------------------

    /// 复制指定节点的外观到格式刷（T33）。
    ///
    /// 只读取节点外观快照，不修改文档，因此只读模式下仍可复制；
    /// 不包含文字、链接、备注、图标、属性与箭头，也不会清空撤销/重做栈。
    pub(crate) fn copy_node_style(&mut self, id: NodeId, ctx: &Context) -> bool {
        let Some(node) = self.map.find(id) else {
            self.set_status(ctx, crate::i18n::trc("节点已不存在，未复制样式"));
            return false;
        };
        let appearance = NodeAppearance::capture(node);
        let source_depth = self.map.depth_of(id).unwrap_or(0);
        let title = node
            .text
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .chars()
            .take(16)
            .collect::<String>();
        let source_label = if title.is_empty() {
            crate::i18n::trc("（空节点）").to_string()
        } else {
            title
        };
        self.style_brush = Some(StyleBrush {
            source_label: source_label.clone(),
            source_depth,
            appearance,
        });
        self.set_status(
            ctx,
            crate::ui_fmt!(
                "已复制样式：{source_label}（选择目标节点后套用；不影响文字/链接/备注）"
            ),
        );
        true
    }

    /// 清除已复制的格式刷（T33）；不影响文档。
    pub(crate) fn clear_style_brush(&mut self, ctx: &Context) {
        // T47：只读模式阻止清除格式刷瞬态（与套用一致；退出只读后可清除）。
        if !self.ensure_writable(ctx, crate::i18n::trc("取消格式刷")) {
            return;
        }
        if self.style_brush.take().is_some() {
            self.set_status(ctx, crate::i18n::trc("已取消格式刷"));
        }
    }

    /// 当前格式刷可作用的目标节点（T33）。
    ///
    /// 目标严格来自当前明确选区：`level_only` 为 true 时再按来源节点所在层级筛选，
    /// 不会扩展到未选中的兄弟、后代或过滤隐藏节点。
    pub(crate) fn style_brush_targets(&self, level_only: bool) -> Vec<NodeId> {
        let Some(brush) = &self.style_brush else {
            return Vec::new();
        };
        self.selected_ids()
            .into_iter()
            .filter(|id| {
                if self.map.find(*id).is_none() {
                    return false;
                }
                !level_only || self.map.depth_of(*id) == Some(brush.source_depth)
            })
            .collect()
    }

    /// 把已复制的样式套用到当前明确选区（T33）；`level_only` 时只套用同层级。
    ///
    /// 一次操作最多产生一条撤销记录；没有真实变化时不写撤销、不更新时间戳；
    /// 只读模式由 `ensure_writable` 拦截。只修改 T32/T35 外观字段，
    /// 文字、链接、备注、富文本、属性、图标、箭头与 CREATED 均保持不变。
    pub(crate) fn apply_style_to_selected(&mut self, ctx: &Context, level_only: bool) -> usize {
        let what = if level_only {
            crate::i18n::trc("按层级套用格式刷")
        } else {
            crate::i18n::trc("套用格式刷")
        };
        if !self.ensure_writable(ctx, what) {
            return 0;
        }
        let Some(brush) = self.style_brush.clone() else {
            self.set_status(
                ctx,
                crate::i18n::trc("尚未复制样式：请先在样式面板点击“复制样式”"),
            );
            return 0;
        };
        let targets = self.style_brush_targets(level_only);
        if targets.is_empty() {
            self.set_status(
                ctx,
                if level_only {
                    crate::ui_fmt!(
                        "当前选区中没有与来源同层级（第 {} 层）的节点，未修改",
                        brush.source_depth + 1
                    )
                } else {
                    crate::i18n::trc("请先明确选中要套用样式的节点").to_string()
                },
            );
            return 0;
        }
        // 先计算真正会变化的节点：样式已一致时不产生撤销/时间戳更新。
        let mut changed: Vec<NodeId> = Vec::new();
        for id in targets {
            if let Some(node) = self.map.find(id) {
                if NodeAppearance::capture(node) != brush.appearance {
                    changed.push(id);
                }
            }
        }
        if changed.is_empty() {
            self.set_status(
                ctx,
                crate::i18n::trc("样式未变化：目标节点与格式刷样式一致"),
            );
            return 0;
        }
        self.push_undo();
        for id in &changed {
            if let Some(node) = self.map.find_mut(*id) {
                brush.appearance.apply_to(node);
            }
        }
        self.touch();
        let n = changed.len();
        self.set_status(
            ctx,
            crate::ui_fmt!(
                "已将样式套用到 {n} 个节点{}（可撤销）",
                if level_only {
                    crate::i18n::trc("（按层级）")
                } else {
                    ""
                }
            ),
        );
        n
    }

    /// 批量清除当前明确选区中所有节点的自定义外观（T33）。
    ///
    /// 只作用于当前选中的节点，不扩展到兄弟/后代或过滤隐藏节点；一次撤销；
    /// 保留文字、链接、备注、富文本、属性、图标与箭头；只读模式拒绝；没有变化时不写撤销。
    pub(crate) fn clear_selected_appearance(&mut self, ctx: &Context) -> usize {
        if !self.ensure_writable(ctx, crate::i18n::trc("批量清除节点外观")) {
            return 0;
        }
        let targets = self.selected_ids();
        if targets.is_empty() {
            self.set_status(ctx, crate::i18n::trc("请先明确选中要清除外观的节点"));
            return 0;
        }
        let changed: Vec<NodeId> = targets
            .into_iter()
            .filter(|id| {
                self.map
                    .find(*id)
                    .map(theme::node_has_custom_appearance)
                    .unwrap_or(false)
            })
            .collect();
        if changed.is_empty() {
            self.set_status(ctx, crate::i18n::trc("选中节点的外观已是默认，无需清除"));
            return 0;
        }
        self.push_undo();
        for id in &changed {
            if let Some(node) = self.map.find_mut(*id) {
                theme::clear_node_appearance(node);
            }
        }
        self.touch();
        let n = changed.len();
        self.set_status(
            ctx,
            crate::ui_fmt!("已清除 {n} 个选中节点的自定义外观（可撤销）"),
        );
        n
    }

    /// 添加一条从 `from` 指向 `to` 的跨分支箭头链接。
    pub(crate) fn add_arrowlink(&mut self, from: NodeId, to: NodeId, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("创建箭头链接")) {
            return;
        }
        if from == to {
            self.set_status(ctx, crate::i18n::trc("不能将节点链接到自身"));
            return;
        }
        let exists = self
            .map
            .find(from)
            .map(|n| n.arrowlinks.iter().any(|a| a.target == Some(to)))
            .unwrap_or(false);
        if exists {
            self.set_status(ctx, crate::i18n::trc("这两个节点之间已有箭头链接"));
            return;
        }
        self.push_undo();
        // T39：目标节点需要稳定的文件内 ID；缺失时分配（保存前由 emitted_ids 保证写出）。
        let destination = self
            .map
            .ensure_file_id(to)
            .unwrap_or_else(|| format!("ID_{to}"));
        if let Some(n) = self.map.find_mut(from) {
            n.arrowlinks.push(ArrowLink {
                destination,
                target: Some(to),
                start_arrow: Some("None".to_string()),
                end_arrow: Some("Default".to_string()),
                color: None,
                extra_attrs: Vec::new(),
            });
        }
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已添加跨分支箭头链接"));
    }

    pub(crate) fn remove_arrowlink(&mut self, from: NodeId, index: usize, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("删除箭头链接")) {
            return;
        }
        self.push_undo();
        if let Some(n) = self.map.find_mut(from) {
            if index < n.arrowlinks.len() {
                n.arrowlinks.remove(index);
            }
        }
        self.touch();
        self.set_status(ctx, crate::i18n::trc("已删除箭头链接"));
    }
}
