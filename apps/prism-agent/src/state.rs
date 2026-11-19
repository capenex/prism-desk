//! 应用状态模型与事件/任务调度（Action 常量与种子数据分离至 `state_seed.rs`，零 UI 构建逻辑）

use crate::agent_worker::{
    build_rich_report_html, read_file_preview, run_agent_turn_sync, scan_workspace_files,
    spawn_agent_task, AgentConfig, ApiProvider, ChatTurn, SpawnTaskRequest, WorkerUpdate,
    WorkspaceFile,
};
use crate::animator::AgentAnimator;
use crate::glass_themes::{
    build_glass_tokens, build_solid_fallback_tokens, GlassPalette, GlassThemeTokens, GlassTier,
    MAX_BLUR_RADIUS_PX, MIN_BLUR_RADIUS_PX,
};
pub use crate::state_seed::*;
use prism_core::{
    AppCommandSink, AppEvent, DispatchedAction, KeyCode, SceneBackdrop, SystemAction,
    TextInputState, ThemeId, ThemeTransitionSpec, UiContext, WakeHandle, WidgetId, WindowCommand,
};
use prism_kit::modal::{modal_card_rect, should_dismiss, ModalInput, ModalMotion, ModalSpec, MODAL_SPRING};
use prism_kit::toast::toast_widget_id;
use prism_kit::{ToastKind, ToastQueue};
use prism_math::{LogicalPx, Point, ScaleFactor, Size, Spring};
use prism_webview_bridge::{open_detached_rich_window, EphemeralWindowReaper, RichContentSource};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};

const PREVIEW_MAX_LINES: usize = 34;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RightTab {
    Preview,
    Steps,
}

pub struct AgentAppState {
    pub workspace_root: PathBuf,
    pub workspace_name: String,
    pub all_files: Vec<WorkspaceFile>,
    pub selected_file: Option<String>,
    pub selected_preview: String,
    pub attached_file: Option<String>,
    pub turns: Vec<ChatTurn>,
    pub page_from_end: usize,
    pub next_turn_id: u64,
    pub is_running: bool,
    pub active_turn_id: Option<u64>,
    pub total_tokens: usize,
    pub last_duration_ms: u64,
    pub right_panel_open: bool,
    pub right_tab: RightTab,
    pub glass_enabled: bool,
    pub glass_palette: GlassPalette,
    pub glass_tier: GlassTier,
    pub blur_radius_px: f32,
    pub popover_open: bool,
    pub settings_open: bool,
    pub modal_spring: Spring,
    pub animator: AgentAnimator,
    pub config: AgentConfig,
    pub draft_provider: ApiProvider,
    pub last_viewport: Size<LogicalPx>,
    pub last_scale_factor: ScaleFactor,
    pub worker_tx: Sender<WorkerUpdate>,
    pub worker_rx: Receiver<WorkerUpdate>,
    pub wake_handle: Option<WakeHandle>,
    pub reaper: EphemeralWindowReaper,
    pub toasts: ToastQueue,
}

impl AgentAppState {
    #[cfg(test)]
    pub fn new() -> Self { Self::new_with_workspace(None) }

    pub fn new_with_workspace(workspace_override: Option<PathBuf>) -> Self {
        let workspace_root = resolve_workspace_root(workspace_override);
        let workspace_name = workspace_root.file_name().and_then(|n| n.to_str()).unwrap_or("sandbox").to_string();
        let all_files = scan_workspace_files(&workspace_root);
        let selected_file = all_files.iter().find(|f| f.rel_path == "Cargo.toml").or_else(|| all_files.first()).map(|f| f.rel_path.clone());
        let selected_preview = selected_file.as_deref()
            .map(|p| read_file_preview(&workspace_root, p, PREVIEW_MAX_LINES))
            .unwrap_or_else(|| "选择左侧源码文件可在此预览结构与代码。".into());
        let config = AgentConfig::from_env();
        let draft_provider = config.provider;
        let (worker_tx, worker_rx) = mpsc::channel();
        let turns = build_seed_turns(&workspace_name, &all_files, &config);
        let next_turn_id = turns.len() as u64 + 1;
        let total_tokens = turns.iter().map(|t| t.est_tokens).sum();
        let last_duration_ms = turns.last().map(|t| t.duration_ms).unwrap_or(34);

        Self {
            workspace_root, workspace_name, all_files, selected_file, selected_preview,
            attached_file: None, turns, page_from_end: 0, next_turn_id,
            is_running: false, active_turn_id: None, total_tokens, last_duration_ms,
            right_panel_open: true, right_tab: RightTab::Preview,
            glass_enabled: true, glass_palette: GlassPalette::TwilightInk,
            glass_tier: GlassTier::Balanced, blur_radius_px: GlassTier::Balanced.blur_radius_px(),
            popover_open: false, settings_open: false,
            modal_spring: Spring::with_config(0.0, MODAL_SPRING),
            animator: AgentAnimator::default(), config, draft_provider,
            last_viewport: Size::new(LogicalPx(1280.0), LogicalPx(820.0)),
            last_scale_factor: ScaleFactor::new(1.0),
            worker_tx, worker_rx, wake_handle: None,
            reaper: EphemeralWindowReaper::default(), toasts: ToastQueue::new(3),
        }
    }

    pub fn apply_cli_overrides(&mut self, model: Option<String>, base_url: Option<String>) {
        if let Some(m) = model.filter(|s| !s.trim().is_empty()) { self.config.model = m.trim().to_string(); }
        if let Some(u) = base_url.filter(|s| !s.trim().is_empty()) { self.config.base_url = u.trim().to_string(); }
        let lbl = self.config.effective_mode_label();
        for t in &mut self.turns { t.mode_label = lbl.clone(); }
    }

    pub fn apply_theme_cli(&mut self, palette: Option<GlassPalette>, tier: Option<GlassTier>, light: bool, open_popover: bool) {
        if let Some(p) = palette { self.glass_palette = p; self.glass_enabled = true; }
        if let Some(t) = tier { self.glass_tier = t; self.blur_radius_px = t.blur_radius_px(); self.glass_enabled = true; }
        if light && palette.is_none() && tier.is_none() { self.glass_enabled = false; }
        if open_popover {
            self.popover_open = true;
            self.animator.snap_popover_open(true);
        }
    }

    pub fn preferred_theme_id(&self) -> ThemeId {
        if self.glass_enabled && !self.glass_palette.is_light() { ThemeId::InkNight } else { ThemeId::NordicFrost }
    }

    pub fn mode_label_zh(&self) -> String {
        if self.config.api_key.trim().is_empty() { "本地分析器".into() } else { format!("AI · {}", self.config.model) }
    }

    pub fn active_backdrop(&self) -> Option<SceneBackdrop> {
        if !self.glass_enabled { return None; }
        Some(build_glass_tokens(self.glass_palette, self.glass_tier, self.blur_radius_px).backdrop)
    }

    pub fn active_glass_tokens(&self, ctx: &UiContext) -> GlassThemeTokens {
        if self.glass_enabled {
            build_glass_tokens(self.glass_palette, self.glass_tier, self.blur_radius_px)
        } else {
            build_solid_fallback_tokens(&ctx.palette(), self.glass_palette, self.glass_tier, self.blur_radius_px)
        }
    }

    pub fn run_batch_prompts_sync(&mut self, prompts: &[String]) {
        if prompts.is_empty() { return; }
        self.turns.clear();
        self.total_tokens = 0;
        self.next_turn_id = 1;
        for prompt in prompts {
            let trimmed = prompt.trim();
            if trimmed.is_empty() { continue; }
            let tid = self.next_turn_id;
            self.next_turn_id = self.next_turn_id.saturating_add(1);
            let turn = run_agent_turn_sync(&self.workspace_root, &self.config, &self.turns, trimmed, tid);
            self.total_tokens = self.total_tokens.saturating_add(turn.est_tokens);
            self.last_duration_ms = turn.duration_ms;
            self.turns.push(turn);
        }
        self.all_files = scan_workspace_files(&self.workspace_root);
        self.page_from_end = 0;
        self.right_panel_open = true;
        self.animator.snap_inspector_open(true);
        self.right_tab = RightTab::Steps;
    }

    pub fn filtered_files(&self, ctx: &UiContext) -> Vec<WorkspaceFile> {
        let q = ctx.text_inputs.get(&WidgetId::from_label(ID_FILTER_INPUT)).map(|s| s.text.trim().to_ascii_lowercase()).unwrap_or_default();
        if q.is_empty() { return self.all_files.clone(); }
        self.all_files.iter().filter(|f| f.rel_path.to_ascii_lowercase().contains(&q)).cloned().collect()
    }

    pub fn sync_settings_inputs(&self, ctx: &mut UiContext) {
        ctx.text_inputs.insert(WidgetId::from_label(ID_CFG_BASE_URL), TextInputState::new(&self.config.base_url));
        ctx.text_inputs.insert(WidgetId::from_label(ID_CFG_MODEL), TextInputState::new(&self.config.model));
        ctx.text_inputs.insert(WidgetId::from_label(ID_CFG_API_KEY), TextInputState::new(""));
    }

    pub fn submit_prompt(&mut self, raw_prompt: &str, ctx: &mut UiContext) {
        let prompt = raw_prompt.trim().to_string();
        if prompt.is_empty() { return; }
        if self.is_running {
            self.toasts.push(ToastKind::Warn, "当前任务正在执行，请稍候");
            return;
        }
        if let Some(inp) = ctx.text_inputs.get_mut(&WidgetId::from_label(ID_COMPOSER_INPUT)) {
            inp.text.clear(); inp.cursor_chars = 0; inp.selection_anchor = None;
        }
        let turn_id = self.next_turn_id;
        self.next_turn_id = self.next_turn_id.saturating_add(1);
        let attached = self.attached_file.clone();
        let prior = self.turns.clone();
        self.turns.push(ChatTurn {
            id: turn_id, prompt: prompt.clone(), attached_file: attached.clone(), tools: Vec::new(),
            reply: "正在后台分析沙箱工作区与工具输出，完成后自动刷新...".into(), code: None,
            duration_ms: 0, est_tokens: 0, mode_label: self.config.effective_mode_label(),
        });
        self.page_from_end = 0;
        self.is_running = true;
        self.active_turn_id = Some(turn_id);
        self.animator.trigger_new_message_entrance();
        spawn_agent_task(SpawnTaskRequest {
            root: self.workspace_root.clone(), config: self.config.clone(), prior_turns: prior,
            prompt, attached_file: attached, turn_id, tx: self.worker_tx.clone(), wake: self.wake_handle,
        });
    }

    pub fn poll_worker(&mut self) {
        while let Ok(msg) = self.worker_rx.try_recv() {
            match msg {
                WorkerUpdate::ToolDone { turn_id, log } => {
                    if let Some(turn) = self.turns.iter_mut().find(|t| t.id == turn_id) {
                        if !log.output_preview.is_empty() { self.selected_preview = log.output_preview.clone(); }
                        turn.tools.push(log);
                    }
                }
                WorkerUpdate::Finished { turn_id, reply, code, duration_ms, est_tokens, mode_label } => {
                    if let Some(turn) = self.turns.iter_mut().find(|t| t.id == turn_id) {
                        turn.reply = reply; turn.code = code; turn.duration_ms = duration_ms;
                        turn.est_tokens = est_tokens; turn.mode_label = mode_label;
                    }
                    self.all_files = scan_workspace_files(&self.workspace_root);
                    self.total_tokens = self.total_tokens.saturating_add(est_tokens);
                    self.last_duration_ms = duration_ms;
                    if self.active_turn_id == Some(turn_id) { self.is_running = false; self.active_turn_id = None; }
                }
            }
        }
    }

    pub fn handle_event(&mut self, event: &AppEvent, ctx: &mut UiContext, sink: &mut AppCommandSink) {
        match event {
            AppEvent::Resized { logical_size, scale_factor, .. } => {
                self.last_viewport = *logical_size;
                self.last_scale_factor = *scale_factor;
            }
            AppEvent::UserWake => self.poll_worker(),
            AppEvent::KeyDown { key, .. } => {
                if *key == KeyCode::F12 { ctx.inspector_open = !ctx.inspector_open; }
                else if *key == KeyCode::Escape && self.popover_open {
                    self.popover_open = false;
                    self.animator.set_popover_open(false);
                }
                else if *key == KeyCode::Escape && self.settings_open {
                    let spec = self.settings_modal_spec();
                    if should_dismiss(&spec, modal_card_rect(&spec, 340.0, self.last_viewport), ModalInput::EscapePressed).is_some() {
                        self.close_settings();
                    }
                } else if *key == KeyCode::Enter && !self.settings_open && ctx.is_focused(WidgetId::from_label(ID_COMPOSER_INPUT)) {
                    let txt = ctx.text_inputs.get(&WidgetId::from_label(ID_COMPOSER_INPUT)).map(|s| s.text.clone()).unwrap_or_default();
                    self.submit_prompt(&txt, ctx);
                }
            }
            AppEvent::CloseRequested => { self.reaper.reap_all(); sink.window_commands.push(WindowCommand::Close); }
            _ => {}
        }
    }

    pub fn handle_actions(&mut self, actions: &[DispatchedAction], ctx: &mut UiContext, sink: &mut AppCommandSink) {
        for act in actions { self.dispatch_action(act.action_tag, act.widget_id, ctx, sink); }
    }

    fn set_palette(&mut self, pal: GlassPalette, ctx: &mut UiContext, sink: &mut AppCommandSink) {
        let changed = self.glass_palette != pal || !self.glass_enabled;
        self.glass_palette = pal;
        self.glass_enabled = true;
        let tid = self.preferred_theme_id();
        ctx.active_theme_id = tid;
        sink.window_commands.push(WindowCommand::SetDarkTitlebarHint(tid.is_dark()));
        if changed {
            let fallback = Point::new(
                LogicalPx((self.last_viewport.width.0 - 210.0).max(40.0)),
                LogicalPx(26.0),
            );
            let origin_phys = ctx.pointer_pos.unwrap_or(fallback).to_physical(self.last_scale_factor);
            let ring_color = build_glass_tokens(pal, self.glass_tier, self.blur_radius_px).accent;
            self.animator.trigger_theme_ripple(origin_phys, ring_color);
        }
    }

    fn dispatch_action(&mut self, tag: u32, widget_id: WidgetId, ctx: &mut UiContext, sink: &mut AppCommandSink) {
        if tag >= ACT_SELECT_TURN_BASE {
            let idx = (tag - ACT_SELECT_TURN_BASE) as usize;
            if idx < self.turns.len() { self.page_from_end = self.turns.len() - 1 - idx; }
            return;
        }
        if tag >= ACT_COPY_CODE_BASE {
            let idx = (tag - ACT_COPY_CODE_BASE) as usize;
            if let Some(code) = self.turns.get(idx).and_then(|t| t.code.as_ref()) {
                sink.system_actions.push(SystemAction::SetClipboardText(code.content.clone()));
                self.toasts.push(ToastKind::Success, "已复制代码块到系统剪贴板");
            }
            return;
        }
        if tag >= ACT_FILE_ROW_BASE {
            let idx = (tag - ACT_FILE_ROW_BASE) as usize;
            if let Some(file) = self.filtered_files(ctx).get(idx).cloned() {
                self.selected_preview = read_file_preview(&self.workspace_root, &file.rel_path, PREVIEW_MAX_LINES);
                self.selected_file = Some(file.rel_path);
                self.right_panel_open = true;
                self.animator.set_inspector_open(true);
                self.right_tab = RightTab::Preview;
            }
            return;
        }
        if (ACT_BLUR_PRESET_BASE..=ACT_BLUR_PRESET_MAX).contains(&tag) {
            self.blur_radius_px = ((tag - ACT_BLUR_PRESET_BASE) as f32).clamp(MIN_BLUR_RADIUS_PX, MAX_BLUR_RADIUS_PX);
            return;
        }
        match tag {
            ACT_WIN_MIN => sink.window_commands.push(WindowCommand::Minimize),
            ACT_WIN_MAX => sink.window_commands.push(WindowCommand::ToggleMaximize),
            ACT_WIN_CLOSE => { self.reaper.reap_all(); sink.window_commands.push(WindowCommand::Close); }
            ACT_TOGGLE_POPOVER => {
                self.popover_open = !self.popover_open;
                self.animator.set_popover_open(self.popover_open);
            }
            ACT_CLOSE_POPOVER => {
                self.popover_open = false;
                self.animator.set_popover_open(false);
            }
            ACT_POPOVER_NOOP => {}
            ACT_PALETTE_TWILIGHT => self.set_palette(GlassPalette::TwilightInk, ctx, sink),
            ACT_PALETTE_ICE => self.set_palette(GlassPalette::IceSky, ctx, sink),
            ACT_PALETTE_SAKURA => self.set_palette(GlassPalette::SakuraDay, ctx, sink),
            ACT_PALETTE_AMBER => self.set_palette(GlassPalette::MorningAmber, ctx, sink),
            ACT_PALETTE_NORDIC => self.set_palette(GlassPalette::NordicFrost, ctx, sink),
            ACT_GLASS_AIRY => { self.glass_tier = GlassTier::Airy; self.blur_radius_px = GlassTier::Airy.blur_radius_px(); }
            ACT_GLASS_BALANCED => { self.glass_tier = GlassTier::Balanced; self.blur_radius_px = GlassTier::Balanced.blur_radius_px(); }
            ACT_GLASS_FROSTED => { self.glass_tier = GlassTier::Frosted; self.blur_radius_px = GlassTier::Frosted.blur_radius_px(); }
            ACT_BLUR_DEC => self.blur_radius_px = (self.blur_radius_px - 2.0).clamp(MIN_BLUR_RADIUS_PX, MAX_BLUR_RADIUS_PX),
            ACT_BLUR_INC => self.blur_radius_px = (self.blur_radius_px + 2.0).clamp(MIN_BLUR_RADIUS_PX, MAX_BLUR_RADIUS_PX),
            ACT_TOGGLE_RIGHT_PANEL => {
                self.right_panel_open = !self.right_panel_open;
                self.animator.set_inspector_open(self.right_panel_open);
            }
            ACT_RIGHT_TAB_PREVIEW => self.right_tab = RightTab::Preview,
            ACT_RIGHT_TAB_STEPS => self.right_tab = RightTab::Steps,
            ACT_ATTACH_SELECTED => if let Some(sel) = &self.selected_file {
                self.attached_file = Some(sel.clone());
                self.toasts.push(ToastKind::Info, format!("已附加上下文 @{sel}"));
            },
            ACT_COPY_PREVIEW => {
                sink.system_actions.push(SystemAction::SetClipboardText(self.selected_preview.clone()));
                self.toasts.push(ToastKind::Success, "已复制右侧预览内容");
            }
            ACT_CLEAR_ATTACHED => self.attached_file = None,
            ACT_REFRESH_FILES => {
                self.all_files = scan_workspace_files(&self.workspace_root);
                self.toasts.push(ToastKind::Info, format!("已重新索引 {} 个源码文件", self.all_files.len()));
            }
            ACT_PRESET_SCAN => self.submit_prompt("扫描当前工作区项目结构与文件分布", ctx),
            ACT_PRESET_CHECK => self.submit_prompt("运行 cargo check 检查工作区编译健康度", ctx),
            ACT_PRESET_PE => self.submit_prompt("检查当前工作区 PE 导入表与编译兼容性状态", ctx),
            ACT_SEND_PROMPT => {
                let txt = ctx.text_inputs.get(&WidgetId::from_label(ID_COMPOSER_INPUT)).map(|s| s.text.clone()).unwrap_or_default();
                self.submit_prompt(&txt, ctx);
            }
            ACT_CLEAR_CHAT => if !self.is_running {
                self.turns.clear(); self.page_from_end = 0; self.toasts.push(ToastKind::Info, "已清空当前对话流");
            },
            ACT_OPEN_SETTINGS => {
                self.popover_open = false;
                self.animator.set_popover_open(false);
                self.draft_provider = self.config.provider;
                self.sync_settings_inputs(ctx);
                self.settings_open = true;
                self.modal_spring.set_target(1.0);
            }
            ACT_SETTINGS_CLOSE | ACT_SETTINGS_BACKDROP => self.close_settings(),
            ACT_SETTINGS_PROVIDER_CYCLE => self.draft_provider = self.draft_provider.next(),
            ACT_SETTINGS_CLEAR_KEY => {
                self.config.api_key.clear();
                if let Some(inp) = ctx.text_inputs.get_mut(&WidgetId::from_label(ID_CFG_API_KEY)) { inp.text.clear(); inp.cursor_chars = 0; }
            }
            ACT_SETTINGS_SAVE => self.save_settings(ctx),
            ACT_OPEN_RICH_REPORT => self.open_report(ctx),
            ACT_DISMISS_TOAST => {
                let base = WidgetId::from_label(ID_TOAST_BASE);
                let tid = self.toasts.visible().find(|t| toast_widget_id(base, t.id) == widget_id).map(|t| t.id);
                if let Some(tid) = tid { self.toasts.dismiss(tid); }
            }
            _ => {}
        }
    }

    fn save_settings(&mut self, ctx: &UiContext) {
        let base_url = input_val(ctx, ID_CFG_BASE_URL, &self.config.base_url);
        let model = input_val(ctx, ID_CFG_MODEL, &self.config.model);
        let entered_key = input_val(ctx, ID_CFG_API_KEY, "");
        let api_key = if entered_key.is_empty() { self.config.api_key.clone() } else { entered_key };
        self.config = AgentConfig {
            provider: self.draft_provider,
            base_url: if base_url.is_empty() { "https://generativelanguage.googleapis.com/v1beta".into() } else { base_url },
            model: if model.is_empty() { "gemini-4-neon".into() } else { model },
            api_key,
        };
        self.close_settings();
        self.toasts.push(ToastKind::Success, format!("配置已保存 · {}", self.config.effective_mode_label()));
    }

    fn open_report(&mut self, ctx: &UiContext) {
        let sel = self.selected_file.as_deref().map(|p| (p, self.selected_preview.as_str()));
        let html = build_rich_report_html(&self.workspace_root, &self.turns, sel);
        match open_detached_rich_window("Prism Coder · 会话精读与 Diff 报告", RichContentSource::InlineHtml(&html), ctx.active_theme_id.slug()) {
            Ok(win) => {
                let id = win.id;
                self.reaper.track(win);
                self.toasts.push(ToastKind::Success, format!("已打开独立报告窗 #{id}"));
            }
            Err(e) => {
                self.toasts.push(ToastKind::Error, format!("打开报告窗失败: {e}"));
            }
        }
    }

    pub fn tick(&mut self, dt_secs: f32, _sink: &mut AppCommandSink) {
        self.poll_worker();
        let _ = self.animator.advance(dt_secs);
        let _ = self.modal_spring.advance(dt_secs);
        if self.toasts.needs_tick() { let _ = self.toasts.tick(dt_secs); }
        self.reaper.poll_cleanup();
    }

    pub fn active_theme_transition(&self) -> Option<ThemeTransitionSpec> {
        self.animator.theme_transition()
    }

    pub fn needs_animation_frame(&self) -> bool {
        self.animator.is_active() || !self.modal_spring.is_settled() || self.toasts.needs_tick()
    }

    pub fn close_settings(&mut self) { self.settings_open = false; self.modal_spring.set_target(0.0); }
    pub fn settings_modal_spec(&self) -> ModalSpec { ModalSpec::new("模型与 API 配置").width(460.0) }
    pub fn modal_motion(&self, dark: bool) -> ModalMotion { ModalMotion::from_progress(self.modal_spring.position, dark) }
}
