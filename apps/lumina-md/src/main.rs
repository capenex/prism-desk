#![windows_subsystem = "windows"]

//! Lumina MD — Stage 3 Pure GPU Native Markdown Reader & Escaped Rich Viewer.

mod bridge;
mod contract;
mod doc;
mod ui;

use crate::bridge::{palette_for_theme, render_rich_preview_html, theme_tagline, RichPreviewManager};
use crate::contract::{
    LuminaState, LuminaThemeId, SearchOverlayState, ACT_CLOSE_SEARCH, ACT_CLOSE_TAB_BASE,
    ACT_CYCLE_THEME, ACT_DISMISS_OVERLAYS, ACT_OPEN_RICH_PREVIEW, ACT_OPEN_SEARCH,
    ACT_REAP_RICH_WINDOWS, ACT_SELECT_TAB_BASE, ACT_SELECT_THEME_BASE, ACT_TOGGLE_SIDEBAR,
    ACT_TOGGLE_THEME_GALLERY, ACT_TOGGLE_TOC, ACT_TOGGLE_VIEW_MODE, ACT_WIN_CLOSE,
    ACT_WIN_MAXIMIZE, ACT_WIN_MINIMIZE,
};
use crate::doc::{
    close_tab, create_sample_tab, default_sample_doc, extract_toc_from_blocks,
    parse_document_blocks, scan_workspace_entries, select_tab,
};
use crate::ui::{build_app_overlays, build_app_view};
use prism_core::{
    run_app, AppCommandSink, AppEvent, DispatchedAction, Element, EngineFrameMetrics,
    PrismApplication, UiContext, WakeHandle, WindowCommand, WindowConfig,
};
use prism_kit::{ToastKind, ToastQueue};
use std::path::PathBuf;

struct LuminaMdApp {
    state: LuminaState,
    rich_mgr: RichPreviewManager,
    next_tab_id: u64,
}

impl LuminaMdApp {
    fn new() -> Self {
        let theme_id = LuminaThemeId::InkNight;
        let palette = palette_for_theme(theme_id);
        let sample = default_sample_doc();
        let blocks = parse_document_blocks(sample.content, true);
        let toc = extract_toc_from_blocks(&blocks);
        let first_tab = create_sample_tab(1, sample.id, sample.title, sample.content, blocks, toc);
        let rich_mgr = RichPreviewManager::new();
        let rich_session = rich_mgr.snapshot();
        let cwd = std::env::current_dir().ok();
        let workspace_entries = cwd
            .as_deref()
            .map(|p| scan_workspace_entries(p, 2))
            .unwrap_or_default();

        Self {
            state: LuminaState {
                theme_id,
                palette,
                tabs: vec![first_tab],
                active_tab_idx: 0,
                sidebar_open: true,
                toc_open: true,
                quick_edit_open: false,
                theme_gallery_open: false,
                window_maximized: false,
                workspace_root: cwd,
                workspace_entries,
                search: SearchOverlayState::default(),
                rich_session,
                status_message: theme_tagline(theme_id).to_string(),
                last_drop_hint: None,
                toasts: ToastQueue::new(3),
            },
            rich_mgr,
            next_tab_id: 2,
        }
    }

    fn apply_theme(&mut self, theme_id: LuminaThemeId, ctx: &mut UiContext) {
        self.state.theme_id = theme_id;
        self.state.palette = palette_for_theme(theme_id);
        self.state.status_message = theme_tagline(theme_id).to_string();
        ctx.set_theme(theme_id.to_core_theme_id());
        self.rich_mgr.sync_theme(theme_id);
        self.state.rich_session = self.rich_mgr.snapshot();
    }
}

impl PrismApplication for LuminaMdApp {
    fn on_init(&mut self, _ctx: &mut UiContext, _wake: WakeHandle) {}

    fn on_event(&mut self, event: &AppEvent, _ctx: &mut UiContext, sink: &mut AppCommandSink) {
        if matches!(event, AppEvent::CloseRequested) {
            let _ = self.rich_mgr.reap_all();
            sink.window_commands.push(WindowCommand::Close);
        }
    }

    fn on_actions(
        &mut self,
        actions: &[DispatchedAction],
        ctx: &mut UiContext,
        sink: &mut AppCommandSink,
    ) {
        for act in actions {
            match act.action_tag {
                ACT_WIN_MINIMIZE => sink.window_commands.push(WindowCommand::Minimize),
                ACT_WIN_MAXIMIZE => {
                    self.state.window_maximized = !self.state.window_maximized;
                    sink.window_commands.push(WindowCommand::ToggleMaximize);
                }
                ACT_WIN_CLOSE => {
                    let _ = self.rich_mgr.reap_all();
                    sink.window_commands.push(WindowCommand::Close);
                }
                ACT_CYCLE_THEME => self.apply_theme(self.state.theme_id.next(), ctx),
                ACT_TOGGLE_THEME_GALLERY => {
                    self.state.theme_gallery_open = !self.state.theme_gallery_open;
                }
                t if (ACT_SELECT_THEME_BASE..ACT_SELECT_THEME_BASE + 4).contains(&t) => {
                    let id = LuminaThemeId::from_index((t - ACT_SELECT_THEME_BASE) as usize);
                    self.apply_theme(id, ctx);
                    self.state.theme_gallery_open = false;
                }
                ACT_TOGGLE_SIDEBAR => self.state.sidebar_open = !self.state.sidebar_open,
                ACT_TOGGLE_TOC => self.state.toc_open = !self.state.toc_open,
                ACT_TOGGLE_VIEW_MODE => {
                    if let Some(tab) = self.state.active_tab_mut() {
                        tab.view_mode = tab.view_mode.next();
                    }
                }
                ACT_OPEN_SEARCH => self.state.search.open = !self.state.search.open,
                ACT_CLOSE_SEARCH => self.state.search.open = false,
                ACT_DISMISS_OVERLAYS => {
                    self.state.theme_gallery_open = false;
                    self.state.search.open = false;
                }
                ACT_OPEN_RICH_PREVIEW => {
                    if let Some(tab) = self.state.active_tab() {
                        let html = render_rich_preview_html(&tab.title, self.state.theme_id, &tab.blocks);
                        match self.rich_mgr.open_html(&tab.title, &html, self.state.theme_id) {
                            Ok(id) => {
                                let _ = self.state.toasts.push(ToastKind::Success, format!("已打开独立精读窗 #{id}"));
                            }
                            Err(e) => {
                                let _ = self.state.toasts.push(ToastKind::Error, e);
                            }
                        }
                        self.state.rich_session = self.rich_mgr.snapshot();
                    }
                }
                ACT_REAP_RICH_WINDOWS => {
                    let count = self.rich_mgr.reap_all();
                    self.state.rich_session = self.rich_mgr.snapshot();
                    self.state.toasts.push(ToastKind::Info, format!("已回收 {count} 个精读窗"));
                }
                t if (ACT_SELECT_TAB_BASE..ACT_SELECT_TAB_BASE + 40).contains(&t) => {
                    let idx = (t - ACT_SELECT_TAB_BASE) as usize;
                    let _ = select_tab(&self.state.tabs, &mut self.state.active_tab_idx, idx);
                }
                t if (ACT_CLOSE_TAB_BASE..ACT_CLOSE_TAB_BASE + 40).contains(&t) => {
                    let idx = (t - ACT_CLOSE_TAB_BASE) as usize;
                    let _ = close_tab(&mut self.state.tabs, &mut self.state.active_tab_idx, idx);
                }
                _ => {
                    let _ = (self.next_tab_id, PathBuf::new());
                }
            }
        }
    }

    fn on_tick(&mut self, dt_secs: f32, _ctx: &mut UiContext, _sink: &mut AppCommandSink) {
        let _ = self.state.toasts.tick(dt_secs);
        if self.rich_mgr.tick_reap() > 0 {
            self.state.rich_session = self.rich_mgr.snapshot();
        }
    }

    fn view(&mut self, ctx: &mut UiContext, metrics: &EngineFrameMetrics) -> Element {
        let pal = self.state.palette;
        build_app_view(&self.state, ctx, &pal, metrics)
    }

    fn overlays(&mut self, ctx: &mut UiContext, _metrics: &EngineFrameMetrics) -> Vec<Element> {
        let pal = self.state.palette;
        build_app_overlays(&self.state, ctx, &pal)
    }
}

fn main() {
    prism_core::install_crash_hook();
    let config = WindowConfig {
        title: "Lumina MD · Prism-Desk".to_string(),
        logical_width: 1280.0,
        logical_height: 820.0,
        min_logical_width: 920.0,
        min_logical_height: 620.0,
        dark_mode: true,
    };
    if run_app(config, LuminaMdApp::new()).is_err() {
        std::process::exit(1);
    }
}
