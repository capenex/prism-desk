//! Stage 3 application controller: initialization, host events, shortcuts, file I/O, and idle-safe tick.

use crate::bridge::{
    palette_for_theme, render_markdown_to_rich_html, render_rich_preview_html, theme_tagline,
    RichInboundEvent, RichPreviewManager,
};
use crate::contract::{
    DocTab, FileKind, LuminaState, LuminaThemeId, SearchOverlayState, WorkspaceEntry,
    WIDGET_SEARCH_INPUT,
};
use crate::doc::{
    build_blocks, create_sample_tab, default_sample_doc, detect_file_kind, find_toc_by_anchor,
    load_text_document, mark_saved, open_file_tab, open_or_activate, save_text_document,
    scan_workspace_entries, step_search, TabMetaStore,
};
use prism_core::{
    AppCommandSink, AppEvent, KeyCode, Modifiers, MouseButton, SystemIoCommand, UiContext,
    WidgetId, WindowCommand,
};
use prism_kit::{MenuNav, ToastKind, ToastQueue};
use prism_math::{LogicalPx, Point, Size};
use std::path::{Path, PathBuf};

pub struct LuminaController {
    pub state: LuminaState,
    pub rich_mgr: RichPreviewManager,
    pub tab_meta: TabMetaStore,
    pub next_tab_id: u64,
    pub sample_cycle_idx: usize,
    pub help_modal_open: bool,
    pub context_menu_open: bool,
    pub context_menu_origin: Point<LogicalPx>,
    pub context_menu_nav: MenuNav,
    pub last_viewport: Size<LogicalPx>,
    bom_tabs: Vec<u64>,
}

impl LuminaController {
    pub fn new(initial_path: Option<&Path>, initial_theme: LuminaThemeId) -> Self {
        let palette = palette_for_theme(initial_theme);
        let rich_mgr = RichPreviewManager::new();
        let rich_session = rich_mgr.snapshot();

        let (workspace_root, workspace_entries, first_tab, initial_bom) =
            Self::load_initial_workspace(initial_path);

        let mut bom_tabs = Vec::new();
        if initial_bom {
            bom_tabs.push(first_tab.id);
        }

        Self {
            state: LuminaState {
                theme_id: initial_theme,
                palette,
                tabs: vec![first_tab],
                active_tab_idx: 0,
                sidebar_open: true,
                toc_open: true,
                quick_edit_open: false,
                theme_gallery_open: false,
                window_maximized: false,
                workspace_root,
                workspace_entries,
                search: SearchOverlayState::default(),
                rich_session,
                status_message: theme_tagline(initial_theme).to_string(),
                last_drop_hint: None,
                toasts: ToastQueue::new(3),
            },
            rich_mgr,
            tab_meta: TabMetaStore::default(),
            next_tab_id: 2,
            sample_cycle_idx: 0,
            help_modal_open: false,
            context_menu_open: false,
            context_menu_origin: Point::new(LogicalPx(480.0), LogicalPx(320.0)),
            context_menu_nav: MenuNav::default(),
            last_viewport: Size::new(LogicalPx(1280.0), LogicalPx(820.0)),
            bom_tabs,
        }
    }

    fn load_initial_workspace(
        initial_path: Option<&Path>,
    ) -> (Option<PathBuf>, Vec<WorkspaceEntry>, DocTab, bool) {
        if let Some(path) = initial_path {
            if path.is_dir() {
                let entries = scan_workspace_entries(path, 3);
                if let Some(first_md) = entries
                    .iter()
                    .find(|e| !e.is_dir && e.file_kind.is_markdown())
                    .or_else(|| entries.iter().find(|e| !e.is_dir))
                {
                    if let Ok((tab, had_bom)) = Self::build_tab_from_file(1, &first_md.path) {
                        return (Some(path.to_path_buf()), entries, tab, had_bom);
                    }
                }
                return (Some(path.to_path_buf()), entries, Self::make_default_sample_tab(1), false);
            } else if path.is_file() {
                let root = path.parent().map(Path::to_path_buf);
                let entries = root.as_deref().map(|r| scan_workspace_entries(r, 2)).unwrap_or_default();
                if let Ok((tab, had_bom)) = Self::build_tab_from_file(1, path) {
                    return (root, entries, tab, had_bom);
                }
            }
        }

        let cwd = std::env::current_dir().ok();
        let entries = cwd.as_deref().map(|p| scan_workspace_entries(p, 2)).unwrap_or_default();
        (cwd, entries, Self::make_default_sample_tab(1), false)
    }

    fn make_default_sample_tab(id: u64) -> DocTab {
        let sample = default_sample_doc();
        let (blocks, toc) = build_blocks(sample.content, FileKind::Markdown);
        create_sample_tab(id, sample.id, sample.title, sample.content, blocks, toc)
    }

    fn build_tab_from_file(id: u64, path: &Path) -> Result<(DocTab, bool), String> {
        let loaded = load_text_document(path)?;
        let kind = detect_file_kind(path);
        let (blocks, toc) = build_blocks(&loaded.content, kind);
        let mut tab = open_file_tab(id, path.to_path_buf(), kind, loaded.content, blocks, toc);
        tab.encoding = loaded.encoding;
        tab.line_ending = loaded.line_ending;
        Ok((tab, loaded.had_bom))
    }

    pub fn apply_theme(
        &mut self,
        theme_id: LuminaThemeId,
        ctx: &mut UiContext,
        sink: &mut AppCommandSink,
    ) {
        self.state.theme_id = theme_id;
        self.state.palette = palette_for_theme(theme_id);
        self.state.status_message = theme_tagline(theme_id).to_string();
        ctx.set_theme(theme_id.to_core_theme_id());
        sink.window_commands
            .push(WindowCommand::SetDarkTitlebarHint(theme_id.is_dark()));
        self.rich_mgr.sync_theme(theme_id);
        self.state.rich_session = self.rich_mgr.snapshot();
    }

    pub fn handle_event(
        &mut self,
        event: &AppEvent,
        ctx: &mut UiContext,
        sink: &mut AppCommandSink,
    ) {
        match event {
            AppEvent::WindowReady => {
                sink.system_commands.push(SystemIoCommand::SetFileDropEnabled(true));
                sink.window_commands.push(WindowCommand::SetDarkTitlebarHint(self.state.theme_id.is_dark()));
            }
            AppEvent::Resized { logical_size, .. } => self.last_viewport = *logical_size,
            AppEvent::PointerDown { position, button: MouseButton::Right, .. } => {
                self.context_menu_origin = *position;
                self.context_menu_open = true;
                self.context_menu_nav = MenuNav::default();
            }
            AppEvent::PointerDown { button: MouseButton::Left, .. } => self.context_menu_open = false,
            AppEvent::DropFiles(df) => self.handle_drop_files(&df.paths, ctx),
            AppEvent::KeyDown { key, modifiers } => self.handle_keydown(*key, *modifiers, ctx),
            AppEvent::CloseRequested => {
                let _ = self.rich_mgr.reap_all();
                sink.system_commands.push(SystemIoCommand::SetFileDropEnabled(false));
                sink.window_commands.push(WindowCommand::Close);
            }
            _ => {}
        }
    }

    fn handle_drop_files(&mut self, paths: &[PathBuf], ctx: &mut UiContext) {
        let mut opened = 0usize;
        let mut last_name = String::new();
        for path in paths {
            if path.is_dir() {
                self.state.workspace_root = Some(path.clone());
                self.state.workspace_entries = scan_workspace_entries(path, 3);
                last_name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("文件夹")
                    .to_string();
                self.state
                    .toasts
                    .push(ToastKind::Info, format!("已加载工作区: {last_name}"));
            } else if path.is_file() && self.open_file_path(path, ctx) {
                opened += 1;
                last_name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("文件")
                    .to_string();
            }
        }
        if !last_name.is_empty() {
            self.state.last_drop_hint = Some(if opened > 1 {
                format!("已拖入 {opened} 个文件 ({last_name})")
            } else {
                format!("已拖入: {last_name}")
            });
        }
    }

    fn handle_keydown(&mut self, key: KeyCode, modifiers: Modifiers, ctx: &mut UiContext) {
        let ctrl = modifiers.contains(Modifiers::CTRL);
        let shift = modifiers.contains(Modifiers::SHIFT);

        match key {
            KeyCode::Escape => {
                self.state.theme_gallery_open = false;
                self.help_modal_open = false;
                self.context_menu_open = false;
                if self.state.search.open { self.close_search_bar(ctx); }
            }
            KeyCode::Other(0x70) => self.help_modal_open = !self.help_modal_open,
            KeyCode::F12 => {
                ctx.inspector_open = !ctx.inspector_open;
                let s = if ctx.inspector_open { "开启" } else { "关闭" };
                self.state.status_message = format!("F12 透视镜已{s}");
            }
            KeyCode::Other(0x74) => self.open_rich_preview(),
            KeyCode::Tab if ctrl && !self.state.tabs.is_empty() => {
                let len = self.state.tabs.len();
                let next = if shift {
                    (self.state.active_tab_idx + len - 1) % len
                } else {
                    (self.state.active_tab_idx + 1) % len
                };
                self.switch_to_tab(next, ctx);
            }
            KeyCode::Enter
                if self.state.search.open
                    && ctx.focused_widget == Some(WidgetId::from_label(WIDGET_SEARCH_INPUT)) =>
            {
                self.sync_search_from_ctx(ctx);
                if let Some(line) = step_search(&mut self.state.search, !shift) {
                    self.jump_active_tab_to_line(line, ctx);
                }
            }
            KeyCode::Other(0x53) if ctrl => self.save_active_tab(),
            KeyCode::Other(0x46) if ctrl => self.open_search_and_focus(ctx),
            KeyCode::Other(0x57) if ctrl => self.close_tab_at(self.state.active_tab_idx, ctx),
            KeyCode::Other(0x42) if ctrl => self.state.sidebar_open = !self.state.sidebar_open,
            KeyCode::Other(0x4F) if ctrl => self.state.toc_open = !self.state.toc_open,
            KeyCode::Other(0x45) if ctrl => self.toggle_quick_edit(ctx),
            KeyCode::Other(0x4D) if ctrl => self.cycle_view_mode(),
            KeyCode::Other(0x50) if ctrl && shift => self.open_rich_preview(),
            _ => {}
        }
    }

    pub fn open_file_path(&mut self, path: &Path, ctx: &mut UiContext) -> bool {
        let id = self.next_tab_id;
        match Self::build_tab_from_file(id, path) {
            Ok((tab, had_bom)) => {
                let title = tab.title.clone();
                if open_or_activate(&mut self.state.tabs, &mut self.state.active_tab_idx, tab)
                    .is_some()
                {
                    if self.state.tabs.iter().any(|t| t.id == id) {
                        self.next_tab_id += 1;
                        if had_bom {
                            self.bom_tabs.push(id);
                        }
                    }
                    self.sync_active_tab_inputs(ctx);
                    self.state.status_message = format!("已打开 {title}");
                    true
                } else {
                    self.state
                        .toasts
                        .push(ToastKind::Warn, "已达最大标签上限 (40)");
                    false
                }
            }
            Err(err) => {
                self.state.toasts.push(ToastKind::Error, err);
                false
            }
        }
    }

    pub fn save_active_tab(&mut self) {
        let workspace_root = self.state.workspace_root.clone();
        let Some(tab) = self.state.active_tab_mut() else {
            return;
        };
        let has_bom = self.bom_tabs.contains(&tab.id);
        let target_path = tab.path.clone().unwrap_or_else(|| {
            let base = workspace_root.unwrap_or_else(|| PathBuf::from("."));
            let name = if tab.title.ends_with(".md") {
                tab.title.clone()
            } else {
                format!("{}.md", tab.title)
            };
            base.join(name)
        });
        match save_text_document(&target_path, &tab.content, &tab.line_ending, has_bom) {
            Ok(()) => {
                let assigned = tab.path.is_none().then_some(target_path);
                mark_saved(tab, assigned);
                let name = tab.title.clone();
                if let Some(root) = self.state.workspace_root.as_deref() {
                    self.state.workspace_entries = scan_workspace_entries(root, 2);
                }
                self.state.toasts.push(ToastKind::Success, format!("已原子保存: {name}"));
            }
            Err(err) => {
                self.state.toasts.push(ToastKind::Error, err);
            }
        }
    }

    pub fn open_rich_preview(&mut self) {
        let Some(tab) = self.state.active_tab() else { return };
        let html = if tab.file_kind.is_markdown() {
            render_markdown_to_rich_html(&tab.title, self.state.theme_id, &tab.content)
        } else {
            render_rich_preview_html(&tab.title, self.state.theme_id, &tab.blocks)
        };
        match self.rich_mgr.open_html(&tab.title, &html, self.state.theme_id) {
            Ok(id) => { self.state.toasts.push(ToastKind::Success, format!("已打开独立精读窗 #{id}")); }
            Err(err) => { self.state.toasts.push(ToastKind::Error, err); }
        }
        self.state.rich_session = self.rich_mgr.snapshot();
    }

    pub fn tick(&mut self, dt_secs: f32, ctx: &mut UiContext, sink: &mut AppCommandSink) {
        if self.state.toasts.needs_tick() {
            let _ = self.state.toasts.tick(dt_secs);
        }

        if self.state.rich_session.active_window_count > 0 {
            let inbound = self.rich_mgr.poll_inbound_events();
            let mut changed = !inbound.is_empty();
            for ev in inbound {
                match ev {
                    RichInboundEvent::ThemeChanged { theme_id, .. } => {
                        self.apply_theme(theme_id, ctx, sink);
                    }
                    RichInboundEvent::SectionNavigated { anchor, .. } => {
                        if let Some(item) = self
                            .state
                            .active_tab()
                            .and_then(|t| find_toc_by_anchor(&t.toc, &anchor))
                            .cloned()
                        {
                            self.scroll_to_block_and_line(item.block_idx, item.line_number, ctx);
                        }
                    }
                    RichInboundEvent::WindowClosed { .. } => {}
                }
            }
            if self.rich_mgr.tick_reap() > 0 {
                changed = true;
            }
            if changed {
                self.state.rich_session = self.rich_mgr.snapshot();
            }
        }

        let animations_active = self.state.toasts.needs_tick()
            || !ctx.theme_mix_spring.is_settled()
            || ctx.springs.values().any(|s| !s.is_settled())
            || ctx
                .virtual_lists
                .values()
                .any(|v| !v.scroll_spring.is_settled());

        if animations_active || self.state.rich_session.active_window_count > 0 {
            sink.force_continuous_tick = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::{ACT_CYCLE_THEME, ACT_OPEN_SEARCH, ACT_TOGGLE_SIDEBAR};
    use prism_core::DispatchedAction;

    #[test]
    fn cold_start_idle_has_zero_continuous_tick_and_no_toasts() {
        let mut ctrl = LuminaController::new(None, LuminaThemeId::InkNight);
        assert!(ctrl.state.toasts.visible().next().is_none());
        assert_eq!(ctrl.state.rich_session.active_window_count, 0);

        let mut ctx = UiContext::new(ctrl.state.theme_id.to_core_theme_id());
        let mut sink = AppCommandSink::default();
        ctrl.tick(0.016, &mut ctx, &mut sink);
        assert!(!sink.force_continuous_tick);
    }

    #[test]
    fn keyboard_shortcuts_and_actions_wire_cleanly() {
        let mut ctrl = LuminaController::new(None, LuminaThemeId::NordicFrost);
        let mut ctx = UiContext::new(ctrl.state.theme_id.to_core_theme_id());
        let mut sink = AppCommandSink::default();

        ctrl.handle_event(
            &AppEvent::KeyDown { key: KeyCode::Other(0x46), modifiers: Modifiers::CTRL },
            &mut ctx,
            &mut sink,
        );
        assert!(ctrl.state.search.open);
        assert_eq!(ctx.focused_widget, Some(WidgetId::from_label(WIDGET_SEARCH_INPUT)));

        ctrl.handle_event(
            &AppEvent::KeyDown { key: KeyCode::Escape, modifiers: Modifiers::empty() },
            &mut ctx,
            &mut sink,
        );
        assert!(!ctrl.state.search.open);

        ctrl.handle_event(
            &AppEvent::KeyDown { key: KeyCode::F12, modifiers: Modifiers::empty() },
            &mut ctx,
            &mut sink,
        );
        assert!(ctx.inspector_open);

        ctrl.handle_actions(
            &[
                DispatchedAction { widget_id: WidgetId::raw(1), action_tag: ACT_CYCLE_THEME },
                DispatchedAction { widget_id: WidgetId::raw(2), action_tag: ACT_TOGGLE_SIDEBAR },
                DispatchedAction { widget_id: WidgetId::raw(3), action_tag: ACT_OPEN_SEARCH },
            ],
            &mut ctx,
            &mut sink,
        );
        assert_eq!(ctrl.state.theme_id, LuminaThemeId::KyotoEditorial);
        assert!(!ctrl.state.sidebar_open);
        assert!(ctrl.state.search.open);
    }
}
