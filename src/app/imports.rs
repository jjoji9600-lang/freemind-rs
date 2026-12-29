//! 外部内容导入：文本/HTML/目录树与 XMind 导入。

use super::*;

impl FreemindApp {
    // -----------------------------------------------------------------------
    // T52 文本 / 结构化 HTML / 目录树导入
    // -----------------------------------------------------------------------

    /// 读取并准备导入当前打开的编码失败对话框（UI 用）。
    pub(crate) fn pending_text_decode(&self, ctx: &Context) -> Option<PendingTextDecode> {
        import_ctx_get(ctx, TEXT_DECODE_DIALOG_KEY)
    }

    /// 写入/清空编码失败待处理对话框（UI 用）。
    pub(crate) fn set_pending_text_decode(
        &self,
        ctx: &Context,
        pending: Option<PendingTextDecode>,
    ) {
        import_ctx_set(ctx, TEXT_DECODE_DIALOG_KEY, pending);
    }

    /// 当前目录树预览对话框（UI 用）。
    pub(crate) fn dir_import_dialog(&self, ctx: &Context) -> Option<DirImportDialog> {
        import_ctx_get(ctx, DIR_IMPORT_DIALOG_KEY)
    }

    /// 写入/清空目录树预览对话框（UI 用）。
    pub(crate) fn set_dir_import_dialog(&self, ctx: &Context, dialog: Option<DirImportDialog>) {
        import_ctx_set(ctx, DIR_IMPORT_DIALOG_KEY, dialog);
    }

    /// 关闭所有待确认的导入对话框（不修改当前导图）。
    pub(crate) fn clear_import_dialogs(&self, ctx: &Context) {
        import_ctx_set::<DirImportDialog>(ctx, DIR_IMPORT_DIALOG_KEY, None);
        import_ctx_set::<PendingTextDecode>(ctx, TEXT_DECODE_DIALOG_KEY, None);
        import_ctx_set::<XmindDialog>(ctx, XMIND_DIALOG_KEY, None);
    }

    /// T52：选择 TXT/HTML 文件并尝试导入（编码失败时进入可取消的待处理状态）。
    pub(in crate::app) fn action_import_text(&mut self, ctx: &Context, kind: ImportKind) {
        let (title, exts): (&str, &[&str]) = match kind {
            ImportKind::Txt => (crate::i18n::trc("TXT 缩进大纲"), &["txt"]),
            ImportKind::Html => (crate::i18n::trc("结构化 HTML"), &["html", "htm"]),
            _ => return,
        };
        let Some(path) = crate::platform::pick_file(title, exts) else {
            return;
        };
        match std::fs::read(&path) {
            Ok(bytes) => self.start_text_import(path, bytes, kind, ctx),
            Err(e) => self.set_status(ctx, crate::ui_fmt!("读取文件失败：{e}")),
        }
    }

    /// T52：对已读取的字节执行严格编码识别；失败时只挂起待处理对话框，
    /// 不调用 `apply_imported_map`，因此当前导图与撤销栈保持不变。
    pub(crate) fn start_text_import(
        &mut self,
        path: PathBuf,
        bytes: Vec<u8>,
        kind: ImportKind,
        ctx: &Context,
    ) {
        let text_kind = match kind {
            ImportKind::Html => TextImportKind::Html,
            _ => TextImportKind::Txt,
        };
        match import::decode_text_import(&bytes) {
            Ok(text) => self.finish_text_import(&path, &text, text_kind, ctx),
            Err(e) => {
                let reason = e.to_string();
                self.set_pending_text_decode(
                    ctx,
                    Some(PendingTextDecode {
                        path,
                        bytes,
                        kind: text_kind,
                        reason: reason.clone(),
                    }),
                );
                self.set_status(
                    ctx,
                    crate::ui_fmt!(
                        "无法识别文本编码：{reason}（当前导图未改动，请选择取消或强制导入）"
                    ),
                );
            }
        }
    }

    /// 解析并应用文本/HTML 导入；成功前不触碰当前导图，成功后替换并记录备份。
    pub(in crate::app) fn finish_text_import(
        &mut self,
        path: &Path,
        text: &str,
        kind: TextImportKind,
        ctx: &Context,
    ) {
        if !self.ensure_writable(ctx, crate::i18n::trc("导入文本/HTML")) {
            return;
        }
        self.set_pending_text_decode(ctx, None);
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(crate::i18n::trc("导入的大纲"));
        let label = match kind {
            TextImportKind::Txt => "TXT",
            TextImportKind::Html => "HTML",
        };
        let parsed = match kind {
            TextImportKind::Txt => import::from_txt(text, stem),
            TextImportKind::Html => import::from_html(text, stem),
        };
        match parsed {
            Ok(map) => {
                let backup = self.backup_current(ctx);
                self.apply_imported_map(map);
                let mut msg = crate::ui_fmt!("已导入 {label}：{}（请另存为 .mm）", path.display());
                if let Some(p) = backup {
                    msg.push_str(&crate::ui_fmt!("；旧内容备份到 {}", p.display()));
                }
                self.set_status(ctx, msg);
            }
            Err(e) => {
                self.set_status(
                    ctx,
                    crate::ui_fmt!("导入 {label} 失败：{e}（当前导图未改动）"),
                );
            }
        }
    }

    /// T52：取消编码失败后的待处理导入；当前导图不变。
    pub(crate) fn cancel_pending_text_decode(&mut self, ctx: &Context) {
        if import_ctx_take::<PendingTextDecode>(ctx, TEXT_DECODE_DIALOG_KEY).is_some() {
            self.set_status(ctx, crate::i18n::trc("已取消导入（当前导图未改动）"));
        }
    }

    /// T52：用户确认按指定编码有损强制导入。解析失败时仍不改动当前导图。
    pub(crate) fn force_pending_text_decode(
        &mut self,
        encoding: import::TextEncoding,
        ctx: &Context,
    ) {
        if !self.ensure_writable(ctx, crate::i18n::trc("强制导入文本/HTML")) {
            return;
        }
        let Some(pending) = import_ctx_take::<PendingTextDecode>(ctx, TEXT_DECODE_DIALOG_KEY)
        else {
            return;
        };
        let text = import::decode_text_lossy(&pending.bytes, encoding);
        self.finish_text_import(&pending.path, &text, pending.kind, ctx);
    }

    /// T52：目录树导入入口（先选目录，再显示只读预览）。
    pub(crate) fn action_import_directory(&mut self, ctx: &Context) {
        let Some(path) = pick_directory_dialog() else {
            return;
        };
        self.open_dir_import(path, ctx);
    }

    /// T52：扫描目录并打开预览对话框（不修改当前导图）。
    pub(crate) fn open_dir_import(&mut self, path: PathBuf, ctx: &Context) {
        let options = import::DirImportOptions::default();
        match import::preview_directory(&path, &options) {
            Ok(plan) => {
                let msg = crate::ui_fmt!(
                    "目录树预览：{}（{} 个节点；确认导入前不会修改当前导图）",
                    path.display(),
                    plan.total_nodes()
                );
                self.set_dir_import_dialog(
                    ctx,
                    Some(DirImportDialog {
                        path,
                        options,
                        plan,
                        error: None,
                    }),
                );
                self.set_status(ctx, msg);
            }
            Err(e) => self.set_status(ctx, crate::ui_fmt!("扫描目录失败：{e}")),
        }
    }

    /// T52：按对话框中的当前选项重新扫描并刷新预览。
    pub(crate) fn refresh_dir_import(&mut self, ctx: &Context) {
        let Some(dialog) = self.dir_import_dialog(ctx) else {
            return;
        };
        match import::preview_directory(&dialog.path, &dialog.options) {
            Ok(plan) => {
                let count = plan.total_nodes();
                self.set_dir_import_dialog(
                    ctx,
                    Some(DirImportDialog {
                        plan,
                        error: None,
                        ..dialog
                    }),
                );
                self.set_status(ctx, crate::ui_fmt!("已刷新目录预览：{count} 个节点"));
            }
            Err(e) => {
                self.set_dir_import_dialog(
                    ctx,
                    Some(DirImportDialog {
                        error: Some(crate::ui_fmt!("扫描目录失败：{e}")),
                        ..dialog
                    }),
                );
            }
        }
    }

    /// T52：确认目录树预览后导入；替换前备份旧内容，失败时当前导图不变。
    pub(crate) fn confirm_dir_import(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("导入目录树")) {
            return;
        }
        let Some(dialog) = import_ctx_take::<DirImportDialog>(ctx, DIR_IMPORT_DIALOG_KEY) else {
            return;
        };
        let fallback = dialog
            .path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(crate::i18n::trc("目录树"));
        let node_count = dialog.plan.total_nodes();
        match dialog.plan.to_mind_map(fallback) {
            Ok(map) => {
                let backup = self.backup_current(ctx);
                self.apply_imported_map(map);
                let mut msg = crate::ui_fmt!(
                    "已导入目录树：{}（{} 个节点，请另存为 .mm）",
                    dialog.path.display(),
                    node_count
                );
                if let Some(p) = backup {
                    msg.push_str(&crate::ui_fmt!("；旧内容备份到 {}", p.display()));
                }
                self.set_status(ctx, msg);
            }
            Err(e) => {
                self.set_status(ctx, crate::ui_fmt!("导入目录树失败：{e}（当前导图未改动）"));
            }
        }
    }

    /// T52：取消目录树导入；当前导图不变。
    pub(crate) fn cancel_dir_import(&mut self, ctx: &Context) {
        if import_ctx_take::<DirImportDialog>(ctx, DIR_IMPORT_DIALOG_KEY).is_some() {
            self.set_status(ctx, crate::i18n::trc("已取消目录树导入（当前导图未改动）"));
        }
    }

    // -----------------------------------------------------------------------
    // T54 XMind 导入（多画布选择 + 预览报告 + 确认/取消）
    // -----------------------------------------------------------------------

    /// 当前 XMind 选择/预览对话框（UI 用）。
    pub(crate) fn xmind_dialog(&self, ctx: &Context) -> Option<XmindDialog> {
        import_ctx_get(ctx, XMIND_DIALOG_KEY)
    }

    /// 写入/清空 XMind 导入对话框（UI 用）。
    pub(crate) fn set_xmind_dialog(&self, ctx: &Context, dialog: Option<XmindDialog>) {
        import_ctx_set(ctx, XMIND_DIALOG_KEY, dialog);
    }

    /// T54：选择 XMind 文件并列出画布（只读；不修改当前导图）。
    pub(in crate::app) fn action_import_xmind(&mut self, ctx: &Context) {
        let Some(path) = crate::platform::pick_file(crate::i18n::trc("XMind 文件"), &["xmind"])
        else {
            return;
        };
        match std::fs::read(&path) {
            Ok(bytes) => self.start_xmind_import(path, bytes, ctx),
            Err(e) => self.set_status(ctx, crate::ui_fmt!("读取文件失败：{e}")),
        }
    }

    /// T54：解析 XMind 画布列表并打开选择对话框；失败只报状态，不修改当前图。
    pub(crate) fn start_xmind_import(&mut self, path: PathBuf, bytes: Vec<u8>, ctx: &Context) {
        match import::xmind_list_sheets(&bytes) {
            Ok(sheets) => {
                let count = sheets.len();
                self.set_xmind_dialog(
                    ctx,
                    Some(XmindDialog {
                        path: path.clone(),
                        bytes,
                        sheets,
                        selected: 0,
                        preview: None,
                        error: None,
                    }),
                );
                self.set_status(
                    ctx,
                    crate::ui_fmt!(
                        "XMind 画布：{}（共 {count} 个画布；选择并预览，确认前不会修改当前导图）",
                        path.display()
                    ),
                );
            }
            Err(e) => {
                self.set_status(
                    ctx,
                    crate::ui_fmt!("读取 XMind 失败：{e}（当前导图未改动）"),
                );
            }
        }
    }

    /// T54：按对话框中选中的画布生成导图预览与未支持内容报告（尚未替换当前图）。
    pub(crate) fn preview_xmind_sheet(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.xmind_dialog(ctx) else {
            return;
        };
        let stem = dialog
            .path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("XMind")
            .to_string();
        match import::from_xmind_sheet(&dialog.bytes, dialog.selected, &stem) {
            Ok(preview) => {
                dialog.preview = Some(preview);
                dialog.error = None;
            }
            Err(e) => {
                dialog.preview = None;
                dialog.error = Some(crate::ui_fmt!("导入 XMind 画布失败：{e}"));
            }
        }
        self.set_xmind_dialog(ctx, Some(dialog));
    }

    /// T54：用户确认预览后替换当前导图；替换前备份旧内容，成功后清空对话框。
    pub(crate) fn confirm_xmind_import(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("导入 XMind")) {
            return;
        }
        let Some(mut dialog) = import_ctx_take::<XmindDialog>(ctx, XMIND_DIALOG_KEY) else {
            return;
        };
        let Some(preview) = dialog.preview.take() else {
            // 没有预览时不应确认；保持当前导图不变。
            self.set_status(
                ctx,
                crate::i18n::trc("XMind 导入尚未生成预览（当前导图未改动）"),
            );
            return;
        };
        let backup = self.backup_current(ctx);
        let report = preview.report;
        self.apply_imported_map(preview.map);
        let mut msg = crate::ui_fmt!(
            "已导入 XMind：{}（{} 个节点，请另存为 .mm）",
            dialog.path.display(),
            report.node_count
        );
        if let Some(p) = backup {
            msg.push_str(&crate::ui_fmt!("；旧内容备份到 {}", p.display()));
        }
        if !report.unsupported.is_empty() {
            msg.push_str(&crate::ui_fmt!(
                "；未映射内容 {} 项（详见导入预览报告）",
                report.unsupported.len()
            ));
        }
        self.set_status(ctx, msg);
    }

    /// T54：取消 XMind 导入；当前导图与撤销栈不变。
    pub(crate) fn cancel_xmind_import(&mut self, ctx: &Context) {
        if import_ctx_take::<XmindDialog>(ctx, XMIND_DIALOG_KEY).is_some() {
            self.set_status(ctx, crate::i18n::trc("已取消 XMind 导入（当前导图未改动）"));
        }
    }

    pub(in crate::app) fn apply_imported_map(&mut self, map: MindMap) {
        self.reset_transient_state();
        self.map = map;
        self.map_rev += 1;
        self.time_baseline = self.map.clone();
        self.undo.clear();
        self.redo.clear();
        self.select_only(self.map.root.id);
        self.file_path = None;
        self.dirty = true;
        self.fit_pending = true;
    }

    /// 保存到当前路径（无路径则弹出另存为），返回是否成功。
    pub(crate) fn save_document(&mut self, ctx: &Context) -> bool {
        if !self.ensure_writable_for_save(ctx, crate::i18n::trc("保存文档")) {
            return false;
        }
        if self.pending_save.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理保存风险提示"));
            return false;
        }
        if self.pending_conflict.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理保存冲突提示"));
            return false;
        }
        match self.file_path.clone() {
            Some(path) => {
                if self.check_external_conflict(&path, ctx) {
                    return false;
                }
                if self.risky_save_guard(&path, false, ctx) {
                    return false;
                }
                self.write_file(&path, ctx)
            }
            None => self.save_as(ctx),
        }
    }

    pub(crate) fn save_as(&mut self, ctx: &Context) -> bool {
        if !self.ensure_writable_for_save(ctx, crate::i18n::trc("另存为")) {
            return false;
        }
        if self.pending_save.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理保存风险提示"));
            return false;
        }
        if self.pending_conflict.is_some() {
            self.set_status(ctx, crate::i18n::trc("请先处理保存冲突提示"));
            return false;
        }
        let default_name = self
            .file_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| crate::i18n::trc("未命名.mm").to_string());
        let Some(path) = crate::platform::save_file(
            crate::i18n::trc("FreeMind 思维导图"),
            &["mm"],
            &default_name,
            self.file_path.as_ref().and_then(|p| p.parent()),
        ) else {
            return false;
        };
        let path = if path.extension().is_none() {
            path.with_extension("mm")
        } else {
            path
        };
        self.save_as_path(&path, ctx)
    }

    /// 将当前文档另存到指定路径（另存为与冲突处理复用；T12）。
    pub(in crate::app) fn save_as_path(&mut self, path: &Path, ctx: &Context) -> bool {
        if self.check_external_conflict(path, ctx) {
            return false;
        }
        if self.risky_save_guard(path, true, ctx) {
            return false;
        }
        if self.write_file(path, ctx) {
            self.prefs.record_recent(path);
            true
        } else {
            false
        }
    }

    /// 保存前拦截：把未保留内容 / 无法解析的箭头列为风险并等待确认。
    ///
    /// 返回 true 表示已转为待确认状态、未写入文件；无风险时返回 false。
    pub(in crate::app) fn risky_save_guard(
        &mut self,
        path: &Path,
        from_save_as: bool,
        ctx: &Context,
    ) -> bool {
        let risks = self.map.save_risks();
        if risks.is_empty() {
            return false;
        }
        self.pending_save = Some(PendingSave {
            path: path.to_path_buf(),
            risks,
            from_save_as,
        });
        self.set_status(
            ctx,
            crate::i18n::trc("检测到可能丢失的内容，请先确认保存方式"),
        );
        true
    }

    /// 用户在风险提示中明确选择“仍然保存”：写回目标路径，并清理解析阶段的保留风险。
    pub(crate) fn confirm_pending_save(&mut self, ctx: &Context) -> bool {
        if !self.ensure_writable_for_save(ctx, crate::i18n::trc("确认保存")) {
            return false;
        }
        let Some(pending) = self.pending_save.take() else {
            return false;
        };
        // 等待风险确认期间外部文件也可能变化；若冲突则恢复待保存提示，不写入。
        if self.check_external_conflict(&pending.path, ctx) {
            self.pending_save = Some(pending);
            return false;
        }
        if self.write_file(&pending.path, ctx) {
            self.prefs.record_recent(&pending.path);
            self.set_status(
                ctx,
                crate::ui_fmt!(
                    "已按确认写入 {}（未保留内容已丢弃）",
                    pending.path.display()
                ),
            );
            true
        } else {
            false
        }
    }

    /// 用户选择“另存为副本…”：写入新路径并把当前文档切换到副本，原文件保持不变。
    pub(crate) fn confirm_pending_save_as(&mut self, path: &Path, ctx: &Context) -> bool {
        let Some(pending) = self.pending_save.take() else {
            return false;
        };
        if pending.path.as_path() == path {
            self.pending_save = Some(pending);
            self.set_status(
                ctx,
                crate::i18n::trc("请选择与原文件不同的路径，或使用“仍然保存”"),
            );
            return false;
        }
        if self.write_file(path, ctx) {
            self.prefs.record_recent(path);
            self.set_status(
                ctx,
                crate::ui_fmt!("已另存副本 {}；原文件保持不变", path.display()),
            );
            true
        } else {
            false
        }
    }

    /// 取消待确认保存：不写文件，原文件与未保存状态保持不变。
    pub(crate) fn cancel_pending_save(&mut self, ctx: &Context) {
        if self.pending_save.take().is_some() {
            self.set_status(ctx, crate::i18n::trc("已取消保存，原文件未改动"));
        }
    }

    /// 新建/打开前若目标即当前文件，则沿用当前文档（T12：同路径复用文档）。
    pub(in crate::app) fn same_path_as_current(&self, path: &Path) -> bool {
        self.file_path
            .as_deref()
            .map(|current| paths_same(current, path))
            .unwrap_or(false)
    }

    /// 获取当前文件的跨实例编辑锁；被其它实例占用时设置 `other_instance`（T12）。
    pub(in crate::app) fn acquire_doc_lock(&mut self, path: &Path) {
        acquire_lock_at(
            &mut self.doc_lock,
            &mut self.other_instance,
            self.backup_root.as_deref(),
            path,
        );
    }

    /// 记录刚打开/保存成功文件的内容指纹，并刷新编辑锁（T12）。
    pub(in crate::app) fn remember_disk_state(&mut self, path: &Path, bytes: &[u8]) {
        self.remember_disk_state_hash(path, content_hash(bytes));
    }

    /// 只凭已算好的内容指纹记录磁盘状态（异步任务在后台线程已算好指纹；T70）。
    pub(in crate::app) fn remember_disk_state_hash(&mut self, path: &Path, hash: u64) {
        self.disk_state = Some(DiskState {
            path: path.to_path_buf(),
            hash,
        });
        self.acquire_doc_lock(path);
    }

    /// 保存前检查外部改写/删除与第二实例编辑；冲突时进入待确认状态并返回 true（T12）。
    pub(in crate::app) fn check_external_conflict(&mut self, path: &Path, ctx: &Context) -> bool {
        if self.pending_conflict.is_some() {
            return true;
        }
        if !self.same_path_as_current(path) {
            return false;
        }
        let mut conflict = PendingConflict {
            path: path.to_path_buf(),
            ..PendingConflict::default()
        };
        if self.other_instance {
            // 另一实例可能已关闭：重新尝试获取锁
            self.acquire_doc_lock(path);
            if self.other_instance {
                conflict.other_instance = true;
            }
        }
        if let Some(state) = self
            .disk_state
            .as_ref()
            .filter(|s| paths_same(&s.path, path))
        {
            match std::fs::read(path) {
                Ok(bytes) => {
                    if content_hash(&bytes) != state.hash {
                        conflict.changed = true;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => conflict.deleted = true,
                Err(_) => conflict.changed = true,
            }
        }
        if conflict.changed || conflict.deleted || conflict.other_instance {
            self.set_status(
                ctx,
                crate::i18n::trc("检测到文件外部变化或其它实例编辑，保存已暂停；原文件未覆盖"),
            );
            self.pending_conflict = Some(conflict);
            true
        } else {
            false
        }
    }

    /// 冲突窗口“取消”：不写文件，保留当前未保存状态（T12）。
    pub(crate) fn cancel_conflict(&mut self, ctx: &Context) {
        if self.pending_conflict.take().is_some() {
            self.set_status(ctx, crate::i18n::trc("已取消保存，外部文件未被覆盖"));
        }
    }

    /// 冲突窗口“重新加载”：先备份当前未保存修改，再从磁盘重载（T12）。
    pub(crate) fn reload_conflicted_file(&mut self, ctx: &Context) -> bool {
        let Some(conflict) = self.pending_conflict.clone() else {
            return false;
        };
        if conflict.deleted {
            self.set_status(
                ctx,
                crate::i18n::trc("文件已被外部删除或移走，无法重新加载；请另存为"),
            );
            return false;
        }
        let backup = if self.dirty {
            match self.backup_current(ctx) {
                Some(p) => Some(p),
                None => {
                    self.set_status(
                        ctx,
                        crate::i18n::trc("当前未保存修改无法备份，已取消重新加载"),
                    );
                    return false;
                }
            }
        } else {
            None
        };
        // load_file 成功后会重置冲突确认状态；失败时保留冲突窗口与当前文档。
        if !self.load_file(&conflict.path, ctx) {
            return false;
        }
        let mut msg = crate::ui_fmt!("已重新加载外部修改后的 {}", conflict.path.display());
        if let Some(p) = backup {
            msg.push_str(&crate::ui_fmt!(
                "；重载前的未保存修改已备份到 {}",
                p.display()
            ));
        }
        self.set_status(ctx, msg);
        true
    }

    /// 冲突窗口“另存为…”：清除冲突状态并复用现有另存为流程（T12）。
    pub(crate) fn conflict_save_as(&mut self, ctx: &Context) -> bool {
        if self.pending_conflict.is_none() {
            return false;
        }
        self.pending_conflict = None;
        self.save_as(ctx)
    }

    pub(in crate::app) fn write_file(&mut self, path: &Path, ctx: &Context) -> bool {
        // T70：同步写文件（保存副本/风险确认/关闭确认/右键另存等）前，取消当前标签页
        // 正在进行的异步保存，避免旧异步结果稍后覆盖这里的磁盘基线。
        let active_uid = self.current_tab_uid();
        self.async_tasks
            .cancel_kind_for_tab(active_uid, |kind| kind.is_save());
        // 保存成功后将清理本来源的自动草稿/备份；先记录保存前的来源（未命名 → 另存为后为命名）。
        let draft_source_before = self.current_draft_source();
        // T29/T31：保存前先把未命名文档的暂存图片写入 images/，另存为/首次保存时迁移已有资源
        // 并改写为相对路径；目标已有同名不同内容文件时自动改名，不覆盖、不删除原资源。
        let new_base = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."));
        let old_base = self.map_base_dir();
        // 写入失败时回滚地图/编辑器引用，避免出现“资源已迁移但文件未写入”的不一致。
        let map_before = self.map.clone();
        let editor_before = self.rich_editor.as_ref().map(|e| e.html.clone());
        let viewer_before = self.image_viewer.as_ref().map(|v| v.src.clone());
        let (resource_report, mapping) = match crate::media::prepare_save_resources(
            &mut self.map,
            old_base.as_deref(),
            &new_base,
            true,
        ) {
            Ok(v) => v,
            Err(e) => {
                self.set_status(ctx, crate::ui_fmt!("准备图片资源失败，未写入：{e}"));
                return false;
            }
        };
        if !mapping.is_empty() {
            if let Some(editor) = self.rich_editor.as_mut() {
                let (new_html, _) = crate::media::rewrite_html_image_srcs(&editor.html, &mapping);
                editor.html = new_html;
            }
            if let Some(viewer) = self.image_viewer.as_mut() {
                if let Some(new_src) = mapping.get(&viewer.src) {
                    viewer.src = new_src.clone();
                }
            }
        }
        // T22：搜索临时展开的折叠状态不写入文档；序列化前临时还原为搜索前状态，
        // 写完后再恢复搜索展开显示（不改变用户文档内容）。
        let search_folds = self.search.fold_backup.clone();
        for (id, was_folded) in &search_folds {
            if let Some(node) = self.map.find_mut(*id) {
                node.folded = *was_folded;
            }
        }
        let serialized = mm::to_xml(&self.map);
        for (id, _) in &search_folds {
            if let Some(node) = self.map.find_mut(*id) {
                node.folded = false;
            }
        }
        match serialized {
            Ok(xml) => match write_file_atomic(path, xml.as_bytes()) {
                Ok(_) => {
                    self.file_path = Some(path.to_path_buf());
                    self.dirty = false;
                    // 解析阶段未保留内容已随本次写入丢弃；无法解析的箭头仍由 save_risks() 动态提示
                    self.map.clear_save_risks();
                    // T37：保存成功后才丢弃已物化的暂存图标；写入失败时内存暂存保留可重试。
                    crate::icons::discard_pending_icons_in_map(&map_before);
                    // T41：保存时写入/迁移图片资源并改写相对路径不代表用户编辑节点内容，
                    // 同步时间基线，避免下次编辑误把改写过 src 的节点标成已修改。
                    self.time_baseline = self.map.clone();
                    // T28/T29/T31：保存时图片资源可能被迁移或把暂存 token 改写为相对路径，
                    // 常驻备注面板的未保存草稿同步改写图片 src，避免之后保存备注把旧路径写回去。
                    if !mapping.is_empty() {
                        for draft in self.note_panel.drafts.values_mut() {
                            let (new_html, _) =
                                crate::media::rewrite_html_image_srcs(&draft.html, &mapping);
                            draft.html = new_html;
                        }
                        // T29/T31 + T69：保存迁移可能把暂存/外部图片改写为相对路径（富文本与
                        // base_dir 变化）。即使不推进 map_rev，也要让增量布局、缩略图与大纲缓存
                        // 失效并重新测量富文本图片尺寸，避免继续显示旧布局/旧缓存。
                        self.layout_rev = self.layout_rev.wrapping_sub(1);
                        self.minimap_cache = None;
                        self.outline_cache = None;
                    }
                    // 记录本次写入内容作为后续外部修改检测基线，并刷新跨实例锁（T12）
                    self.remember_disk_state(path, xml.as_bytes());
                    // 保存成功后记录一版历史快照（内容未变时自动跳过；T14）
                    self.capture_history_version();
                    let mut msg = crate::ui_fmt!("已保存 {}", path.display());
                    if resource_report.copied > 0 || resource_report.reused > 0 {
                        msg.push_str(&crate::ui_fmt!(
                            "（图片资源：复制/写入 {} 个，复用 {} 个）",
                            resource_report.copied,
                            resource_report.reused
                        ));
                    }
                    if !resource_report.missing.is_empty() {
                        msg.push_str(&crate::ui_fmt!(
                            "；{} 个图片引用缺失未复制",
                            resource_report.missing.len()
                        ));
                    }
                    if resource_report.icons_copied > 0 || resource_report.icons_reused > 0 {
                        msg.push_str(&crate::ui_fmt!(
                            "（自定义图标：复制/写入 {} 个，复用 {} 个）",
                            resource_report.icons_copied,
                            resource_report.icons_reused
                        ));
                    }
                    if !resource_report.icons_missing.is_empty() {
                        msg.push_str(&crate::ui_fmt!(
                            "；{} 个自定义图标缺失未复制（名称与顺序保留）",
                            resource_report.icons_missing.len()
                        ));
                    }
                    self.set_status(ctx, msg.clone());
                    self.toast(ctx, ToastKind::Success, msg);
                    // 保存成功：清理本来源的自动草稿与旧备份，避免下次启动重复提示。
                    self.prune_drafts_for_source(&draft_source_before);
                    self.prune_drafts_for_source(&DraftSource::Named(path.to_path_buf()));
                    true
                }
                Err(e) => {
                    self.restore_resources_after_failed_write(
                        map_before,
                        &mapping,
                        &new_base,
                        editor_before,
                        viewer_before,
                    );
                    self.set_status(ctx, crate::ui_fmt!("写入失败：{e}（原文件未改动，可重试）"));
                    false
                }
            },
            Err(e) => {
                self.restore_resources_after_failed_write(
                    map_before,
                    &mapping,
                    &new_base,
                    editor_before,
                    viewer_before,
                );
                self.set_status(ctx, crate::ui_fmt!("序列化失败：{e}"));
                false
            }
        }
    }

    /// 保存写入失败后回滚资源迁移：恢复地图/编辑器引用，并把已消费的暂存图片按原 token 放回内存。
    pub(in crate::app) fn restore_resources_after_failed_write(
        &mut self,
        map_before: MindMap,
        mapping: &HashMap<String, String>,
        new_base: &Path,
        editor_before: Option<String>,
        viewer_before: Option<String>,
    ) {
        if !mapping.is_empty() {
            for (old, new) in mapping {
                if crate::media::is_pending_image(old) {
                    let path = new_base.join(new);
                    if let Ok(bytes) = std::fs::read(&path) {
                        let name = path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("image.png");
                        crate::media::restore_pending_image(old, name, bytes);
                    }
                }
            }
        }
        self.map = map_before;
        if let (Some(editor), Some(html)) = (self.rich_editor.as_mut(), editor_before) {
            editor.html = html;
        }
        if let (Some(viewer), Some(src)) = (self.image_viewer.as_mut(), viewer_before) {
            viewer.src = src;
        }
    }

    /// 打开导出设置窗口（T55/T56）：先选范围/折叠/备注/位图参数，确认后再选择保存位置。
    pub(crate) fn open_export_dialog(&mut self, kind: ExportKind) {
        self.export_dialog = Some(ExportDialogState::new(kind));
    }

    /// 关闭导出设置窗口（取消或点右上角关闭）。
    pub(crate) fn close_export_dialog(&mut self) {
        self.export_dialog = None;
    }

    /// 打开打印预览窗口（T59/T60）：初始化打印设置、枚举系统打印设备并准备预览。
    ///
    /// 只读取当前文档与样式；打开预览不修改地图、选区、撤销栈或脏标记，只读模式也可使用。
    pub(crate) fn open_print_preview(&mut self) {
        let report = crate::print::system_printers_report();
        let mut state = PrintDialogState {
            options: PrintOptions::default(),
            range: String::new(),
            to_printer: false,
            printers: Vec::new(),
            printer: None,
            printer_issue: None,
            preview: None,
            error: None,
        };
        state.apply_printer_report(report);
        self.print_dialog = Some(state);
    }

    /// 关闭打印预览窗口。
    pub(crate) fn close_print_dialog(&mut self) {
        self.print_dialog = None;
    }

    /// 重新枚举系统打印设备（保留仍然存在的当前选择）。
    pub(crate) fn refresh_print_printers(&mut self) {
        let report = crate::print::system_printers_report();
        if let Some(dialog) = self.print_dialog.as_mut() {
            dialog.apply_printer_report(report);
        }
    }

    /// 打印预览签名：文档修订号、布局修订号、打印设置与导图主题任一变化都会触发重建。
    pub(in crate::app) fn print_preview_signature(&self, options: &PrintOptions) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.map_rev.hash(&mut hasher);
        self.layout_rev.hash(&mut hasher);
        format!(
            "{options:?}|{:?}|{:?}",
            self.style.map_theme, self.style.custom_map_theme
        )
        .hash(&mut hasher);
        hasher.finish()
    }

    /// 确保打印预览缓存与当前文档/设置一致（每帧绘制窗口前调用）。
    ///
    /// 缓存按签名失效；预览重新生成时使用与 PDF 输出相同的分页计划与几何，因此页面缩略图
    /// 真实显示每页内容，且页数与输出一致。渲染在离屏 egui 上下文中进行，不依赖窗口大小。
    pub(crate) fn ensure_print_preview(&mut self, ctx: &Context) {
        let Some(dialog) = self.print_dialog.as_ref() else {
            return;
        };
        let signature = self.print_preview_signature(&dialog.options);
        if dialog.preview.as_ref().map(|p| p.signature) == Some(signature) {
            return;
        }
        let options = dialog.options.clone();
        let base_dir = self
            .file_path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf());
        let rendered = crate::export::render_print_preview(
            &self.map,
            &self.style,
            base_dir.as_deref(),
            &options,
            crate::print::PREVIEW_WIDTH_PX,
        );
        let (plan, textures, error) = match rendered {
            Ok((plan, bitmaps)) => {
                let mut textures = Vec::with_capacity(bitmaps.len());
                for (index, bitmap) in bitmaps.iter().enumerate() {
                    let image = egui::ColorImage::from_rgba_unmultiplied(
                        [bitmap.width as usize, bitmap.height as usize],
                        &bitmap.rgba,
                    );
                    textures.push(ctx.load_texture(
                        format!("print-preview-{signature}-{index}"),
                        image,
                        egui::TextureOptions::LINEAR,
                    ));
                }
                (Some(plan), textures, None)
            }
            Err(e) => (None, Vec::new(), Some(format!("生成打印预览失败：{e}"))),
        };
        // 生成期间设置可能被改动：仅当签名仍一致时写入缓存，否则下一帧会按新设置重建。
        let still_current = self
            .print_dialog
            .as_ref()
            .map(|dialog| self.print_preview_signature(&dialog.options))
            == Some(signature);
        if still_current {
            if let Some(dialog) = self.print_dialog.as_mut() {
                dialog.preview = Some(PrintPreviewCache {
                    signature,
                    plan,
                    textures,
                    error,
                });
            }
        }
    }

    /// 校验当前打印对话框的页码范围，返回选中的 0 起始页下标（按页序升序去重）。
    ///
    /// 页数来自当前预览的分页计划；预览未生成/生成失败或范围非法时返回中文错误说明。
    pub(crate) fn print_dialog_pages(&self) -> Result<Vec<usize>, String> {
        let Some(dialog) = self.print_dialog.as_ref() else {
            return Err("打印窗口未打开".to_string());
        };
        let Some(preview) = dialog.preview.as_ref() else {
            return Err("打印预览尚未生成".to_string());
        };
        let Some(plan) = preview.plan.as_ref() else {
            return Err(preview
                .error
                .clone()
                .unwrap_or_else(|| "打印预览生成失败".to_string()));
        };
        crate::print::parse_page_range(&dialog.range, plan.page_count())
    }

    /// 当前标签页是否有正在进行的打印任务（T60：对话框显示“正在打印”与取消按钮）。
    pub(crate) fn print_job_running(&self) -> bool {
        let uid = self.current_tab_uid();
        self.async_tasks
            .has_pending(|kind, job_uid| kind.is_print() && job_uid == uid)
    }

    /// 取消当前标签页上正在进行的打印任务（T60）。
    ///
    /// 任务从待处理列表移除并置取消标记，工作线程在生成前/写盘或提交前检查标记，
    /// 已取消的任务不产生输出文件、不提交打印机、也不再回传状态栏提示。
    pub(crate) fn cancel_print_job(&mut self, ctx: &Context) {
        let uid = self.current_tab_uid();
        let cancelled = self
            .async_tasks
            .cancel_where(|kind, job_uid| kind.is_print() && job_uid == uid);
        if cancelled > 0 {
            self.set_status(ctx, crate::i18n::trc("已取消打印"));
        } else {
            self.set_status(ctx, crate::i18n::trc("没有正在进行的打印任务"));
        }
    }

    /// 打印输出文件的默认名称：已保存文档沿用文件名，未命名文档使用“思维导图.pdf”。
    pub(in crate::app) fn print_default_file_name(&self) -> String {
        let stem = self
            .file_path
            .as_ref()
            .and_then(|p| p.file_stem())
            .and_then(|s| s.to_str())
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.to_string())
            .unwrap_or_else(|| crate::i18n::trc("思维导图").to_string());
        format!("{stem}.pdf")
    }

    /// 确认打印（T60）：校验页码与设备后启动后台打印任务。
    ///
    /// - 虚拟打印：弹出保存对话框选择多页 PDF 输出路径（取消保存则保持窗口不启动任务）；
    /// - 系统打印：要求已枚举到设备且选中了有效设备，否则在窗口内给出明确错误；
    /// - 启动成功后窗口保持打开，可看到“正在打印…”并取消尚未提交的任务。
    pub(crate) fn confirm_print_dialog(&mut self, ctx: &Context) -> bool {
        if self.print_dialog.is_none() {
            return false;
        }
        if let Err(message) = self.print_dialog_pages() {
            if let Some(dialog) = self.print_dialog.as_mut() {
                dialog.error = Some(message);
            }
            return false;
        }
        let Some(dialog) = self.print_dialog.as_ref() else {
            return false;
        };
        let options = dialog.options.clone();
        let range = dialog.range.clone();
        let to_printer = dialog.to_printer;
        let printer = dialog.printer.clone();
        let printers = dialog.printers.clone();
        let printer_issue = dialog.printer_issue.clone();
        if to_printer {
            if printers.is_empty() {
                if let Some(dialog) = self.print_dialog.as_mut() {
                    // 优先显示平台诊断（如 Unix 未安装 CUPS 命令）；没有诊断时回退通用提示。
                    dialog.error = Some(
                        printer_issue.unwrap_or_else(|| crate::print::NO_PRINTER_MSG.to_string()),
                    );
                }
                return false;
            }
            let Some(device) = printer else {
                if let Some(dialog) = self.print_dialog.as_mut() {
                    dialog.error = Some("请选择要使用的打印机".to_string());
                }
                return false;
            };
            if !printers.iter().any(|x| x == &device) {
                if let Some(dialog) = self.print_dialog.as_mut() {
                    dialog.error = Some(format!("未找到打印设备：{device}"));
                }
                return false;
            }
            if let Some(dialog) = self.print_dialog.as_mut() {
                dialog.error = None;
            }
            self.start_print_job(PrintJobKind::Printer { device }, options, range, ctx);
            return true;
        }
        // 虚拟打印：先让用户选择输出文件；取消保存对话框不启动任务。
        let default_name = self.print_default_file_name();
        let Some(path) =
            crate::platform::save_file(crate::i18n::trc("PDF 文档"), &["pdf"], &default_name, None)
        else {
            return false;
        };
        let path = if path.extension().is_none() {
            path.with_extension("pdf")
        } else {
            path
        };
        if let Some(dialog) = self.print_dialog.as_mut() {
            dialog.error = None;
        }
        self.start_print_job(PrintJobKind::File { path }, options, range, ctx);
        true
    }

    /// 启动后台打印任务（T59/T60 × T70）。
    ///
    /// 多页 PDF 生成与写盘/设备提交都在工作线程完成；只读取当前文档的副本，不修改地图、
    /// 撤销栈、选区与脏标记，也不阻塞界面。任务带协作式取消标记，完成提示只对仍存在的
    /// 活动标签页显示；关闭标签页会取消其打印任务且不写文件。
    pub(crate) fn start_print_job(
        &mut self,
        kind: PrintJobKind,
        options: PrintOptions,
        range: String,
        ctx: &Context,
    ) {
        let uid = self.current_tab_uid();
        let map_rev = self.map_rev;
        let map = self.map.clone();
        let style = self.style.clone();
        let base_dir = self
            .file_path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf());
        let repaint_ctx = ctx.clone();
        let job_kind = kind.clone();
        self.async_tasks.spawn(
            JobKind::Print { kind },
            uid,
            map_rev,
            move || repaint_ctx.request_repaint(),
            move |cancel| {
                let is_cancelled = || cancel.load(Ordering::SeqCst);
                let backend = crate::print::SystemPrintBackend;
                let result = crate::print::run_print_job(
                    &map,
                    &style,
                    base_dir.as_deref(),
                    &options,
                    &range,
                    &job_kind,
                    &backend,
                    &is_cancelled,
                );
                JobOutput::Print(result)
            },
        );
        self.set_status(ctx, crate::i18n::trc("正在准备打印…"));
    }

    /// 按导出设置执行导出：选择保存路径后写出文件（T55/T56 × T70）。
    ///
    /// 只读取当前文档并导出派生副本，不修改地图、撤销栈、选中、脏标记与路径；
    /// SVG/位图按统一选项（范围/折叠/备注）在离屏上下文中测量布局，位图为离屏整图渲染，
    /// 与窗口大小和当前视图无关。
    ///
    /// T70：生成字节与写文件都在后台线程执行（大图位图渲染/离线 HTML 导出可能耗时数百毫秒），
    /// 界面与其它标签页保持可交互。导出任务不直接改文档；完成时仅当发起导出的标签页仍存在
    /// 且仍为活动标签页时才更新状态栏。用户关闭该标签页会取消任务，工作线程在写盘前检查取消标记，
    /// 已取消的导出不产生输出文件。
    pub(crate) fn confirm_export_dialog(&mut self, ctx: &Context) {
        let Some(state) = self.export_dialog.take() else {
            return;
        };
        if state.branch_only
            && self
                .selected
                .filter(|id| self.map.find(*id).is_some())
                .is_none()
        {
            self.set_status(ctx, crate::i18n::trc("请先选择要导出的分支节点"));
            return;
        }
        let (filter_name, ext, default_name) = export_kind_meta(state.kind);
        let Some(path) = crate::platform::save_file(filter_name, &[ext], default_name, None) else {
            return;
        };
        let path = if path.extension().is_none() {
            path.with_extension(ext)
        } else {
            path
        };
        // 富文本节点里的相对图片路径以当前 .mm 所在目录为基准
        let base_dir = self
            .file_path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.to_path_buf());
        self.start_export_job(state, path, base_dir, ctx);
    }

    /// 启动导出后台任务（导出设置窗口与自动测试共用）。
    ///
    /// 导出只读当前文档：把地图/样式/选区复制一份交给后台线程生成字节并写盘，
    /// 不修改地图、撤销栈、选中、脏标记与路径。任务完成时由 `finish_async_export`
    /// 校验标签页身份，标签页已关闭或不是活动标签页时不写状态栏。
    pub(crate) fn start_export_job(
        &mut self,
        state: ExportDialogState,
        path: PathBuf,
        base_dir: Option<PathBuf>,
        ctx: &Context,
    ) {
        // 导出只读当前文档：把地图/样式/选区复制一份交给后台线程，不持有应用状态。
        let uid = self.current_tab_uid();
        let map_rev = self.map_rev;
        let map = self.map.clone();
        let style = self.style.clone();
        let selected = self.selected;
        let repaint_ctx = ctx.clone();
        let worker_path = path.clone();
        self.async_tasks.spawn(
            JobKind::Export { path: path.clone() },
            uid,
            map_rev,
            move || repaint_ctx.request_repaint(),
            move |cancel| {
                if cancel.load(Ordering::SeqCst) {
                    return JobOutput::Export(Err("导出已取消，未写出文件".to_string()));
                }
                let bytes =
                    match export_bytes_for(&map, &style, selected, &state, base_dir.as_deref()) {
                        Ok(bytes) => bytes,
                        Err(e) => return JobOutput::Export(Err(format!("导出失败：{e}"))),
                    };
                // 写盘前最后一次检查取消：标签页已关闭/任务已取消时不写输出文件。
                if cancel.load(Ordering::SeqCst) {
                    return JobOutput::Export(Err("导出已取消，未写出文件".to_string()));
                }
                match write_file_atomic(&worker_path, &bytes) {
                    Ok(()) => JobOutput::Export(Ok(())),
                    Err(e) => JobOutput::Export(Err(format!("导出失败：{e}"))),
                }
            },
        );
        self.set_status(ctx, crate::ui_fmt!("正在导出 {} …", path.display()));
    }

    /// 按导出设置生成文件字节（不选择路径、不修改文档；分支选项按当前主选解析）。
    ///
    /// 供 [`Self::confirm_export_dialog`] 与自动测试复用，覆盖全部导出格式与范围/折叠/备注/位图选项。
    #[allow(dead_code)] // 保留给自动测试与程序化导出复用（界面已改走后台线程）
    pub(crate) fn export_dialog_bytes(
        &self,
        state: &ExportDialogState,
        base_dir: Option<&Path>,
    ) -> anyhow::Result<Vec<u8>> {
        export_bytes_for(&self.map, &self.style, self.selected, state, base_dir)
    }

    /// T55：把当前主选分支另存为独立 `.mm` 文件（T70：后台线程生成并写盘）。
    ///
    /// 不修改当前文档（地图、路径、脏标记、撤销栈、选中均保持不变），只读取并克隆分支；
    /// 分支保留全部后代（含折叠隐藏的节点）、备注与分支内部箭头链接，指向分支外的箭头链接会被清理。
    /// 与导出设置窗口相同：任务完成时只对仍存在的原标签页提示，标签页关闭即取消且不写文件。
    pub(crate) fn export_selected_branch_mm(&mut self, ctx: &Context) {
        let Some(id) = self.selected.filter(|id| self.map.find(*id).is_some()) else {
            self.set_status(ctx, crate::i18n::trc("请先选择要另存的分支节点"));
            return;
        };
        let title = self
            .map
            .find(id)
            .map(|n| n.text.clone())
            .unwrap_or_default();
        let default_name = format!("{}.mm", safe_branch_file_stem(&title));
        let Some(path) = crate::platform::save_file(
            crate::i18n::trc("FreeMind 分支"),
            &["mm"],
            &default_name,
            None,
        ) else {
            return;
        };
        let path = if path.extension().is_none() {
            path.with_extension("mm")
        } else {
            path
        };
        self.start_branch_export_job(id, path, ctx);
    }

    /// 启动“分支另存”后台任务（分支另存入口与自动测试共用）：后台线程克隆分支并写盘。
    pub(crate) fn start_branch_export_job(&mut self, id: NodeId, path: PathBuf, ctx: &Context) {
        let uid = self.current_tab_uid();
        let map_rev = self.map_rev;
        let map = self.map.clone();
        let repaint_ctx = ctx.clone();
        let worker_path = path.clone();
        self.async_tasks.spawn(
            JobKind::ExportBranch { path: path.clone() },
            uid,
            map_rev,
            move || repaint_ctx.request_repaint(),
            move |cancel| {
                if cancel.load(Ordering::SeqCst) {
                    return JobOutput::Export(Err("另存分支已取消，未写出文件".to_string()));
                }
                let xml = match export::branch_to_mm(&map, id) {
                    Ok(xml) => xml,
                    Err(e) => return JobOutput::Export(Err(format!("另存分支失败：{e}"))),
                };
                if cancel.load(Ordering::SeqCst) {
                    return JobOutput::Export(Err("另存分支已取消，未写出文件".to_string()));
                }
                match write_file_atomic(&worker_path, xml.as_bytes()) {
                    Ok(()) => JobOutput::Export(Ok(())),
                    Err(e) => JobOutput::Export(Err(format!("另存分支失败：{e}"))),
                }
            },
        );
        self.set_status(ctx, crate::ui_fmt!("正在另存分支：{} …", path.display()));
    }

    /// T55：把主选分支的 `.mm` 文本写入指定路径（不修改当前文档状态）。供“分支另存”与测试复用。
    #[allow(dead_code)] // 保留给自动测试与程序化分支导出复用（界面已改走后台线程）
    pub(crate) fn export_branch_mm_to_path(&self, id: NodeId, path: &Path) -> anyhow::Result<()> {
        let xml = export::branch_to_mm(&self.map, id)?;
        write_file_atomic(path, xml.as_bytes()).map_err(|e| anyhow::anyhow!("{e}"))
    }

    /// T55：把另一个 `.mm` 文件作为子树插入当前导图（仅修改当前目标图，可一步撤销）。
    pub(crate) fn insert_map_dialog(&mut self, ctx: &Context) {
        if !self.ensure_writable(ctx, crate::i18n::trc("插入导图")) {
            return;
        }
        let Some(path) = crate::platform::pick_file(crate::i18n::trc("插入导图（.mm）"), &["mm"])
        else {
            return;
        };
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                self.set_status(ctx, crate::ui_fmt!("读取 {} 失败：{e}", path.display()));
                return;
            }
        };
        let external = match mm::parse(&bytes) {
            Ok(m) => m,
            Err(e) => {
                self.set_status(
                    ctx,
                    crate::ui_fmt!("插入导图失败：不是有效的 .mm 文件：{e}"),
                );
                return;
            }
        };
        let count = external.total_nodes();
        if self.insert_external_map(external).is_some() {
            self.set_status(
                ctx,
                crate::ui_fmt!(
                    "已插入导图：{}（{count} 个节点，可一步撤销）",
                    path.display()
                ),
            );
        } else {
            self.set_status(ctx, crate::i18n::trc("插入导图失败，未修改文档"));
        }
    }

    /// T55：把外部导图（解析结果）的根子树插入当前选中节点下（无选区时为根节点下）。
    ///
    /// 只改当前目标图：经 `insert_subtree` 重新分配运行期 ID 并清理文件内 ID 与箭头链接，
    /// 内容保留（备注、富文本、属性等）；插入节点作为新的主选并展开可见。
    /// 成功后可用一次撤销还原；失败时不改地图、不留下撤销记录。
    pub(crate) fn insert_external_map(&mut self, external: MindMap) -> Option<NodeId> {
        if self.prefs.read_only {
            return None;
        }
        let parent = self
            .selected
            .filter(|id| self.map.find(*id).is_some())
            .unwrap_or(self.map.root.id);
        self.map.find(parent)?;
        let mut root = external.root;
        // 被插入的根作为普通子节点：方位不继承、自身折叠展开，避免插入后看不到内容
        root.position = None;
        root.folded = false;
        self.push_undo();
        match self.map.insert_subtree(parent, root, None) {
            Some(new_id) => {
                self.touch();
                self.select_only(new_id);
                self.ensure_visible_pending = Some(new_id);
                Some(new_id)
            }
            None => {
                if let Some(prev) = self.undo.pop() {
                    self.map = prev;
                }
                None
            }
        }
    }
}
