//! 应用状态模型与事件/任务调度（由 `prism_kit::motion::ThemeEngine` 统一托管 4 大预设家族与波纹转场）

use crate::agent_worker::{
    read_file_preview, run_agent_turn_sync, scan_workspace_files, spawn_agent_task, AgentConfig,
    ApiProvider, ChatTurn, SpawnTaskRequest, WorkerUpdate, WorkspaceFile,
};
use crate::animator::AgentAnimator;
pub use crate::state_seed::*;
#[cfg(not(test))]
use crate::visual_prefs::default_visual_prefs_path;
use crate::visual_prefs::load_visual_prefs_from;
use crate::wallpaper_dialog::load_wallpaper_file;
use prism_core::{
    AppCommandSink, ClickPulseSpec, SceneBackdrop, TextInputState, TextSpan, ThemeId,
    ThemeTransitionSpec, UiContext, WakeHandle, WidgetId,
};
use prism_kit::modal::{ModalMotion, ModalSpec, MODAL_SPRING};
use prism_kit::motion::{ClickPulseState, ThemeEngine};
use prism_kit::recipes::{AppearanceTab, SplitterState};
use prism_kit::syntax::highlight_numbered_preview;
use prism_kit::theme::{DesignTheme, GlassTier, LiuliPalette, StylePreset, VisualTuning};
use prism_kit::{ToastKind, ToastQueue};
use prism_math::{Color, LogicalPx, PhysicalPx, Point, ScaleFactor, Size, Spring};
use prism_webview_bridge::EphemeralWindowReaper;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};

pub(crate) const PREVIEW_MAX_LINES: usize = 34;

#[derive(Debug, Clone, PartialEq, Eq)]
struct PreviewSpansCacheKey {
    file: Option<String>,
    content_len: usize,
    content_hash: u64,
    preset: StylePreset,
    tuning_bits: [u32; 5],
}

impl PreviewSpansCacheKey {
    fn compute(file: Option<&str>, content: &str, preset: StylePreset, tuning: VisualTuning) -> Self {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        content.hash(&mut h);
        Self {
            file: file.map(str::to_string),
            content_len: content.len(),
            content_hash: h.finish(),
            preset,
            tuning_bits: [
                tuning.contrast.to_bits(),
                tuning.saturation.to_bits(),
                tuning.panel_opacity.to_bits(),
                tuning.text_contrast.to_bits(),
                tuning.edge_refraction.to_bits(),
            ],
        }
    }
}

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
    cached_preview_spans: Vec<TextSpan>,
    preview_spans_key: Option<PreviewSpansCacheKey>,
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
    pub left_splitter: SplitterState,
    pub right_splitter: SplitterState,
    pub theme_engine: ThemeEngine,
    pub popover_open: bool,
    pub appearance_tab: AppearanceTab,
    pub settings_open: bool,
    pub modal_spring: Spring,
    pub animator: AgentAnimator,
    pub click_pulse: ClickPulseState,
    pub config: AgentConfig,
    pub draft_provider: ApiProvider,
    pub last_viewport: Size<LogicalPx>,
    pub last_scale_factor: ScaleFactor,
    pub worker_tx: Sender<WorkerUpdate>,
    pub worker_rx: Receiver<WorkerUpdate>,
    pub wake_handle: Option<WakeHandle>,
    pub reaper: EphemeralWindowReaper,
    pub toasts: ToastQueue,
    pub persist_visual_prefs: bool,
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
        let default_preset = StylePreset::Liuli { palette: LiuliPalette::TwilightInk, tier: GlassTier::Balanced };

        let mut state = Self {
            workspace_root, workspace_name, all_files, selected_file, selected_preview,
            cached_preview_spans: Vec::new(), preview_spans_key: None,
            attached_file: None, turns, page_from_end: 0, next_turn_id,
            is_running: false, active_turn_id: None, total_tokens, last_duration_ms,
            right_panel_open: true, right_tab: RightTab::Preview,
            left_splitter: SplitterState::new(240.0, 180.0, 380.0),
            right_splitter: SplitterState::new(crate::animator::INSPECTOR_EXPANDED_WIDTH, 260.0, 520.0),
            theme_engine: ThemeEngine::new(default_preset),
            popover_open: false, appearance_tab: AppearanceTab::Presets, settings_open: false,
            modal_spring: Spring::with_config(0.0, MODAL_SPRING),
            animator: AgentAnimator::default(), click_pulse: ClickPulseState::default(),
            config, draft_provider,
            last_viewport: Size::new(LogicalPx(1280.0), LogicalPx(820.0)),
            last_scale_factor: ScaleFactor::new(1.0),
            worker_tx, worker_rx, wake_handle: None,
            reaper: EphemeralWindowReaper::default(), toasts: ToastQueue::new(3),
            persist_visual_prefs: true,
        };
        state.refresh_preview_spans_cache();
        state
    }

    /// 仅当 `selected_file` / `selected_preview` 内容、主题 `preset` 或 `VisualTuning` 变化时重新词法高亮
    pub fn refresh_preview_spans_cache(&mut self) {
        let key = PreviewSpansCacheKey::compute(
            self.selected_file.as_deref(),
            &self.selected_preview,
            self.theme_engine.preset(),
            self.theme_engine.tuning(),
        );
        if self.preview_spans_key.as_ref() == Some(&key) { return; }
        let theme = self.theme_engine.theme();
        self.cached_preview_spans = highlight_numbered_preview(
            self.selected_preview.as_str(), self.selected_file.as_deref(), &theme.syntax, theme.semantic.text_muted,
        );
        self.preview_spans_key = Some(key);
    }

    #[cfg(not(test))]
    pub fn load_persisted_visual_prefs(&mut self) {
        if let Some(path) = default_visual_prefs_path() {
            self.load_visual_prefs_from_path(&path);
        }
    }

    pub fn load_visual_prefs_from_path(&mut self, path: &Path) {
        let Some(prefs) = load_visual_prefs_from(path) else { return; };
        if let Some(p) = prefs.preset {
            self.theme_engine.switch_preset(p, None);
        }
        if let Some(blur) = prefs.blur_override {
            if self.theme_engine.preset().is_glass() {
                self.theme_engine.set_blur(blur);
            }
        }
        self.theme_engine.set_tuning(prefs.tuning);
        self.sync_tier_slide_snapped();
        self.refresh_preview_spans_cache();
    }

    pub fn save_persisted_visual_prefs(&self) {
        #[cfg(not(test))]
        if self.persist_visual_prefs {
            if let Some(path) = default_visual_prefs_path() {
                let _ = crate::visual_prefs::save_visual_prefs_to(
                    &path,
                    self.theme_engine.preset(),
                    self.theme_engine.blur_override(),
                    self.theme_engine.tuning(),
                );
            }
        }
    }

    pub fn preview_spans(&self) -> &[TextSpan] { &self.cached_preview_spans }

    pub fn apply_cli_overrides(&mut self, model: Option<String>, base_url: Option<String>) {
        if let Some(m) = model.filter(|s| !s.trim().is_empty()) { self.config.model = m.trim().to_string(); }
        if let Some(u) = base_url.filter(|s| !s.trim().is_empty()) { self.config.base_url = u.trim().to_string(); }
        let lbl = self.config.effective_mode_label();
        for t in &mut self.turns { t.mode_label = lbl.clone(); }
    }

    pub fn apply_theme_cli(
        &mut self,
        preset: Option<StylePreset>,
        palette: Option<LiuliPalette>,
        tier: Option<GlassTier>,
        light: bool,
        open_popover: bool,
        open_tuning: bool,
    ) {
        if let Some(p) = preset {
            self.theme_engine.switch_preset(p, None);
            if let Some(t) = tier.filter(|_| matches!(p, StylePreset::Liuli { .. })) {
                self.theme_engine.set_tier(t);
            }
        } else if palette.is_some() || tier.is_some() {
            if let Some(p) = palette { self.theme_engine.set_liuli_palette(p, None); }
            if let Some(t) = tier { self.theme_engine.set_tier(t); }
        } else if light {
            self.theme_engine.switch_preset(StylePreset::NordicClean, None);
        }
        if open_popover || open_tuning {
            self.popover_open = true;
            self.animator.snap_popover_open(true);
        }
        if open_tuning {
            self.appearance_tab = AppearanceTab::Tuning;
            self.animator.snap_appearance_tab(AppearanceTab::Tuning);
        }
        self.sync_tier_slide_snapped();
        self.refresh_preview_spans_cache();
    }

    pub fn apply_popover_progress(&mut self, progress: f32) {
        let p = progress.clamp(0.0, 1.0);
        self.popover_open = p > 0.0;
        self.animator.snap_popover_progress(p);
    }

    pub fn apply_wallpaper_path(&mut self, path: &Path) -> Result<String, String> {
        let (key, bytes, label) = load_wallpaper_file(path)?;
        self.theme_engine.set_custom_wallpaper(key, Some(bytes));
        if !self.theme_engine.preset().is_glass() {
            self.theme_engine.set_liuli_palette(LiuliPalette::TwilightInk, None);
            self.sync_tier_slide_snapped();
            self.refresh_preview_spans_cache();
        }
        Ok(label)
    }

    fn sync_tier_slide_snapped(&mut self) {
        if let StylePreset::Liuli { tier, .. } = self.theme_engine.preset() {
            self.animator.snap_tier(tier);
        }
    }

    pub(crate) fn trigger_click_pulse(&mut self, origin_phys: Point<PhysicalPx>) {
        let col = if self.active_theme().is_light {
            self.active_theme().semantic.accent
        } else {
            Color::from_rgba8(205, 232, 255, 255)
        };
        self.click_pulse.trigger(origin_phys, col, 0.72);
    }

    pub fn preferred_theme_id(&self) -> ThemeId {
        if self.theme_engine.theme().is_light { ThemeId::NordicFrost } else { ThemeId::InkNight }
    }

    pub fn mode_label_zh(&self) -> String {
        if self.config.api_key.trim().is_empty() { "本地分析器".into() } else { format!("AI · {}", self.config.model) }
    }

    pub fn active_theme(&self) -> &DesignTheme { self.theme_engine.theme() }
    pub fn active_backdrop(&self) -> Option<SceneBackdrop> { self.theme_engine.backdrop() }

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
        self.animator.snap_right_tab_index(1);
    }

    pub fn filtered_files(&self, ctx: &UiContext) -> Vec<WorkspaceFile> {
        let q = ctx.text_inputs.get(&WidgetId::from_label(ID_FILTER_INPUT))
            .map(|s| s.text.trim().to_ascii_lowercase()).unwrap_or_default();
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
                    let mut preview_updated = false;
                    if let Some(turn) = self.turns.iter_mut().find(|t| t.id == turn_id) {
                        if !log.output_preview.is_empty() { self.selected_preview = log.output_preview.clone(); preview_updated = true; }
                        turn.tools.push(log);
                    }
                    if preview_updated { self.refresh_preview_spans_cache(); }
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

    pub fn tick(&mut self, dt_secs: f32, _sink: &mut AppCommandSink) {
        self.poll_worker();
        let _ = self.theme_engine.tick(dt_secs);
        let _ = self.animator.advance(dt_secs);
        let _ = self.click_pulse.advance(dt_secs);
        let _ = self.modal_spring.advance(dt_secs);
        if self.toasts.needs_tick() { let _ = self.toasts.tick(dt_secs); }
        self.reaper.poll_cleanup();
    }

    pub fn active_theme_transition(&self) -> Option<ThemeTransitionSpec> { self.theme_engine.theme_transition() }
    pub fn active_click_pulse(&self) -> Option<ClickPulseSpec> { self.click_pulse.current_spec() }

    pub fn needs_animation_frame(&self) -> bool {
        self.theme_engine.needs_animation_frame()
            || self.animator.is_active()
            || self.click_pulse.is_active()
            || !self.modal_spring.is_settled()
            || self.toasts.needs_tick()
    }

    pub fn close_settings(&mut self) { self.settings_open = false; self.modal_spring.set_target(0.0); }
    pub fn settings_modal_spec(&self) -> ModalSpec { ModalSpec::new("模型与 API 配置").width(460.0) }
    pub fn modal_motion(&self, dark: bool) -> ModalMotion { ModalMotion::from_progress(self.modal_spring.position, dark) }
}
