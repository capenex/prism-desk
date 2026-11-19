//! 应用状态模型、Action Tag 常量表、事件/任务调度（零 UI 构建逻辑）

use crate::agent_worker::{
    build_rich_report_html, read_file_preview, run_agent_turn_sync, scan_workspace_files,
    spawn_agent_task, AgentConfig, ApiProvider, ChatTurn, CodeSnippet, SpawnTaskRequest,
    ToolCallLog, WorkerUpdate, WorkspaceFile,
};
use crate::glass_themes::{
    build_glass_tokens, build_solid_fallback_tokens, GlassPalette, GlassThemeTokens, GlassTier,
};
use prism_core::{
    AppCommandSink, AppEvent, DispatchedAction, KeyCode, SceneBackdrop, SystemAction,
    TextInputState, UiContext, WakeHandle, WidgetId, WindowCommand,
};
use prism_kit::modal::{modal_card_rect, should_dismiss, ModalInput, ModalMotion, ModalSpec, MODAL_SPRING};
use prism_kit::toast::toast_widget_id;
use prism_kit::{ToastKind, ToastQueue};
use prism_math::{LogicalPx, Size, Spring};
use prism_webview_bridge::{open_detached_rich_window, EphemeralWindowReaper, RichContentSource};
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};

pub const ACT_WIN_MIN: u32 = 1; pub const ACT_WIN_MAX: u32 = 2; pub const ACT_WIN_CLOSE: u32 = 3;
pub const ACT_TOGGLE_THEME: u32 = 4; pub const ACT_OPEN_SETTINGS: u32 = 5;
pub const ACT_OPEN_RICH_REPORT: u32 = 6; pub const ACT_TOGGLE_RIGHT_PANEL: u32 = 7; pub const ACT_TOGGLE_GLASS_MODE: u32 = 8;
pub const ACT_PRESET_SCAN: u32 = 20; pub const ACT_PRESET_CHECK: u32 = 21; pub const ACT_PRESET_GIT: u32 = 22;
pub const ACT_PRESET_LOC: u32 = 23; pub const ACT_REFRESH_FILES: u32 = 24;
pub const ACT_SEND_PROMPT: u32 = 30; pub const ACT_CLEAR_ATTACHED: u32 = 31;
pub const ACT_PAGE_PREV: u32 = 32; pub const ACT_PAGE_NEXT: u32 = 33; pub const ACT_CLEAR_CHAT: u32 = 34;
pub const ACT_RIGHT_TAB_PREVIEW: u32 = 40; pub const ACT_RIGHT_TAB_STEPS: u32 = 41;
pub const ACT_ATTACH_SELECTED: u32 = 42; pub const ACT_COPY_PREVIEW: u32 = 43;
pub const ACT_SETTINGS_CLOSE: u32 = 50; pub const ACT_SETTINGS_BACKDROP: u32 = 51;
pub const ACT_SETTINGS_SAVE: u32 = 52; pub const ACT_SETTINGS_CLEAR_KEY: u32 = 53; pub const ACT_SETTINGS_PROVIDER_CYCLE: u32 = 54;
pub const ACT_DISMISS_TOAST: u32 = 60;
pub const ACT_PALETTE_ICE: u32 = 70; pub const ACT_PALETTE_SAKURA: u32 = 71;
pub const ACT_PALETTE_AMBER: u32 = 72; pub const ACT_PALETTE_EMERALD: u32 = 73;
pub const ACT_GLASS_AIRY: u32 = 80; pub const ACT_GLASS_BALANCED: u32 = 81; pub const ACT_GLASS_FROSTED: u32 = 82;
pub const ACT_FILE_ROW_BASE: u32 = 10_000; pub const ACT_COPY_CODE_BASE: u32 = 20_000; pub const ACT_SELECT_TURN_BASE: u32 = 30_000;

pub const ID_FILTER_INPUT: &str = "agent_file_filter"; pub const ID_COMPOSER_INPUT: &str = "agent_composer_input";
pub const ID_CFG_BASE_URL: &str = "cfg_base_url"; pub const ID_CFG_MODEL: &str = "cfg_model"; pub const ID_CFG_API_KEY: &str = "cfg_api_key";
pub const ID_FILE_VLIST: &str = "agent_file_vlist"; pub const ID_CHAT_VLIST: &str = "agent_chat_vlist";
pub const ID_SETTINGS_BACKDROP: &str = "settings_backdrop"; pub const ID_TOAST_BASE: &str = "agent_toast_base";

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
    pub settings_open: bool,
    pub modal_spring: Spring,
    pub config: AgentConfig,
    pub draft_provider: ApiProvider,
    pub last_viewport: Size<LogicalPx>,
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
            .map(|p| read_file_preview(&workspace_root, p, 24))
            .unwrap_or_else(|| "选择左侧源码文件可在此预览结构与代码。".into());
        let config = AgentConfig::from_env();
        let draft_provider = config.provider;
        let (worker_tx, worker_rx) = mpsc::channel();
        let turns = build_seed_turns(&workspace_name, &all_files, &config);
        let next_turn_id = turns.len() as u64 + 1;
        let total_tokens = turns.iter().map(|t| t.est_tokens).sum();
        let last_duration_ms = turns.last().map(|t| t.duration_ms).unwrap_or(14);

        Self {
            workspace_root, workspace_name, all_files, selected_file, selected_preview,
            attached_file: None, turns, page_from_end: 0, next_turn_id,
            is_running: false, active_turn_id: None, total_tokens, last_duration_ms,
            right_panel_open: true, right_tab: RightTab::Preview,
            glass_enabled: true, glass_palette: GlassPalette::IceCyan, glass_tier: GlassTier::Balanced,
            settings_open: false, modal_spring: Spring::with_config(0.0, MODAL_SPRING), config, draft_provider,
            last_viewport: Size::new(LogicalPx(1280.0), LogicalPx(820.0)),
            worker_tx, worker_rx, wake_handle: None, reaper: EphemeralWindowReaper::default(), toasts: ToastQueue::new(3),
        }
    }

    pub fn apply_cli_overrides(&mut self, model: Option<String>, base_url: Option<String>) {
        if let Some(m) = model.filter(|s| !s.trim().is_empty()) { self.config.model = m.trim().to_string(); }
        if let Some(u) = base_url.filter(|s| !s.trim().is_empty()) { self.config.base_url = u.trim().to_string(); }
        let lbl = self.config.effective_mode_label();
        for t in &mut self.turns { t.mode_label = lbl.clone(); }
    }

    pub fn apply_theme_cli(&mut self, palette: Option<GlassPalette>, tier: Option<GlassTier>, light: bool) {
        if let Some(p) = palette { self.glass_palette = p; self.glass_enabled = true; }
        if let Some(t) = tier { self.glass_tier = t; self.glass_enabled = true; }
        if light && palette.is_none() && tier.is_none() { self.glass_enabled = false; }
    }

    pub fn active_backdrop(&self) -> Option<SceneBackdrop> {
        if !self.glass_enabled { return None; }
        Some(build_glass_tokens(self.glass_palette, self.glass_tier).backdrop)
    }

    pub fn active_glass_tokens(&self, ctx: &UiContext) -> GlassThemeTokens {
        if self.glass_enabled {
            build_glass_tokens(self.glass_palette, self.glass_tier)
        } else {
            build_solid_fallback_tokens(&ctx.palette(), self.glass_palette, self.glass_tier)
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
        self.right_tab = RightTab::Steps;
    }

    pub fn filtered_files(&self, ctx: &UiContext) -> Vec<WorkspaceFile> {
        let q = ctx.text_inputs.get(&WidgetId::from_label(ID_FILTER_INPUT)).map(|s| s.text.trim().to_ascii_lowercase()).unwrap_or_default();
        if q.is_empty() { return self.all_files.clone(); }
        self.all_files.iter().filter(|f| f.rel_path.to_ascii_lowercase().contains(&q)).cloned().collect()
    }

    pub fn visible_turn_index(&self) -> Option<usize> {
        if self.turns.is_empty() { return None; }
        let off = self.page_from_end.min(self.turns.len().saturating_sub(1));
        Some(self.turns.len() - 1 - off)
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
            AppEvent::Resized { logical_size, .. } => self.last_viewport = *logical_size,
            AppEvent::UserWake => self.poll_worker(),
            AppEvent::KeyDown { key, .. } => {
                if *key == KeyCode::F12 { ctx.inspector_open = !ctx.inspector_open; }
                else if *key == KeyCode::Escape && self.settings_open {
                    let spec = self.settings_modal_spec();
                    if should_dismiss(&spec, modal_card_rect(&spec, 340.0, self.last_viewport), ModalInput::EscapePressed).is_some() {
                        self.close_settings();
                    }
                } else if *key == KeyCode::Enter && !self.settings_open && ctx.focused_widget == Some(WidgetId::from_label(ID_COMPOSER_INPUT)) {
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
                self.selected_preview = read_file_preview(&self.workspace_root, &file.rel_path, 24);
                self.selected_file = Some(file.rel_path);
                self.right_panel_open = true;
                self.right_tab = RightTab::Preview;
            }
            return;
        }
        match tag {
            ACT_WIN_MIN => sink.window_commands.push(WindowCommand::Minimize),
            ACT_WIN_MAX => sink.window_commands.push(WindowCommand::ToggleMaximize),
            ACT_WIN_CLOSE => { self.reaper.reap_all(); sink.window_commands.push(WindowCommand::Close); }
            ACT_TOGGLE_THEME => {
                let next = ctx.toggle_theme();
                sink.window_commands.push(WindowCommand::SetDarkTitlebarHint(next.is_dark()));
            }
            ACT_TOGGLE_GLASS_MODE => {
                self.glass_enabled = !self.glass_enabled;
                sink.window_commands.push(WindowCommand::SetDarkTitlebarHint(self.glass_enabled || ctx.active_theme_id.is_dark()));
            }
            ACT_PALETTE_ICE => { self.glass_palette = GlassPalette::IceCyan; self.glass_enabled = true; }
            ACT_PALETTE_SAKURA => { self.glass_palette = GlassPalette::SakuraMist; self.glass_enabled = true; }
            ACT_PALETTE_AMBER => { self.glass_palette = GlassPalette::AmberSunset; self.glass_enabled = true; }
            ACT_PALETTE_EMERALD => { self.glass_palette = GlassPalette::EmeraldGlade; self.glass_enabled = true; }
            ACT_GLASS_AIRY => { self.glass_tier = GlassTier::Airy; self.glass_enabled = true; }
            ACT_GLASS_BALANCED => { self.glass_tier = GlassTier::Balanced; self.glass_enabled = true; }
            ACT_GLASS_FROSTED => { self.glass_tier = GlassTier::Frosted; self.glass_enabled = true; }
            ACT_TOGGLE_RIGHT_PANEL => self.right_panel_open = !self.right_panel_open,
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
            ACT_PRESET_GIT => self.submit_prompt("检查当前 Git 工作区变更与 diff 摘要", ctx),
            ACT_PRESET_LOC => self.submit_prompt("执行源码行数体检并统计文件分布", ctx),
            ACT_SEND_PROMPT => {
                let txt = ctx.text_inputs.get(&WidgetId::from_label(ID_COMPOSER_INPUT)).map(|s| s.text.clone()).unwrap_or_default();
                self.submit_prompt(&txt, ctx);
            }
            ACT_PAGE_PREV => if self.page_from_end < self.turns.len().saturating_sub(1) { self.page_from_end += 1; },
            ACT_PAGE_NEXT => self.page_from_end = self.page_from_end.saturating_sub(1),
            ACT_CLEAR_CHAT => if !self.is_running {
                self.turns.clear(); self.page_from_end = 0; self.toasts.push(ToastKind::Info, "已清空当前对话流");
            },
            ACT_OPEN_SETTINGS => {
                self.draft_provider = self.config.provider;
                self.sync_settings_inputs(ctx);
                self.settings_open = true;
                self.modal_spring.set_target(1.0);
            }
            ACT_SETTINGS_CLOSE | ACT_SETTINGS_BACKDROP => self.close_settings(),
            ACT_SETTINGS_PROVIDER_CYCLE => self.draft_provider = self.draft_provider.next(),
            ACT_SETTINGS_CLEAR_KEY => {
                self.config.api_key.clear();
                if let Some(inp) = ctx.text_inputs.get_mut(&WidgetId::from_label(ID_CFG_API_KEY)) {
                    inp.text.clear(); inp.cursor_chars = 0;
                }
            }
            ACT_SETTINGS_SAVE => {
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
            ACT_OPEN_RICH_REPORT => {
                let sel = self.selected_file.as_deref().map(|p| (p, self.selected_preview.as_str()));
                let html = build_rich_report_html(&self.workspace_root, &self.turns, sel);
                match open_detached_rich_window("Prism Coder · 会话精读与 Diff 报告", RichContentSource::InlineHtml(&html), ctx.active_theme_id.slug()) {
                    Ok(win) => { let id = win.id; self.reaper.track(win); self.toasts.push(ToastKind::Success, format!("已打开独立报告窗 #{id}")); }
                    Err(e) => { self.toasts.push(ToastKind::Error, format!("打开报告窗失败: {e}")); }
                }
            }
            ACT_DISMISS_TOAST => {
                let base = WidgetId::from_label(ID_TOAST_BASE);
                let tid = self.toasts.visible().find(|t| toast_widget_id(base, t.id) == widget_id).map(|t| t.id);
                if let Some(tid) = tid { self.toasts.dismiss(tid); }
            }
            _ => {}
        }
    }

    pub fn tick(&mut self, dt_secs: f32, sink: &mut AppCommandSink) {
        self.poll_worker();
        let modal_moving = self.modal_spring.advance(dt_secs);
        if self.toasts.needs_tick() { let _ = self.toasts.tick(dt_secs); }
        self.reaper.poll_cleanup();
        if modal_moving || self.toasts.needs_tick() { sink.force_continuous_tick = true; }
    }

    pub fn close_settings(&mut self) { self.settings_open = false; self.modal_spring.set_target(0.0); }
    pub fn settings_modal_spec(&self) -> ModalSpec { ModalSpec::new("模型与 API 配置").width(460.0) }
    pub fn modal_motion(&self, dark: bool) -> ModalMotion { ModalMotion::from_progress(self.modal_spring.position, dark) }
}

fn input_val(ctx: &UiContext, label: &str, fallback: &str) -> String {
    ctx.text_inputs.get(&WidgetId::from_label(label)).map(|s| s.text.trim().to_string()).unwrap_or_else(|| fallback.into())
}

fn resolve_workspace_root(workspace_override: Option<PathBuf>) -> PathBuf {
    if let Some(dir) = workspace_override.filter(|d| d.is_dir()) { return fs::canonicalize(&dir).unwrap_or(dir); }
    if let Ok(cwd) = std::env::current_dir() {
        if cwd.join("Cargo.toml").is_file() && cwd.join("crates").is_dir() { return cwd; }
    }
    let fb = PathBuf::from(r"E:\antigravity\prism-desk");
    if fb.join("Cargo.toml").is_file() { return fb; }
    std::env::current_dir().unwrap_or(fb)
}

fn build_seed_turns(ws_name: &str, files: &[WorkspaceFile], config: &AgentConfig) -> Vec<ChatTurn> {
    let mode = config.effective_mode_label();
    let r1 = ChatTurn {
        id: 1,
        prompt: format!("初始化工作区 `{ws_name}` 沙箱锁与源码索引。"),
        attached_file: files.first().map(|f| f.rel_path.clone()),
        tools: vec![ToolCallLog {
            tool: "list_files".into(), detail: format!("{} files · Canonical Jail", files.len()),
            duration_ms: 2, ok: true, output_preview: String::new(),
        }],
        reply: format!(
            "工作区 `{ws_name}` 已锁定在 **Canonical Path Jail** 路径沙箱内，共索引 **{} 个源码文件** 🚀。已启用 *DirectWrite 富文本混排* 与纯 GPU 双程高斯毛玻璃管线，所有工具均经 `sandbox_tools` 校验 ✨。",
            files.len()
        ),
        code: None, duration_ms: 11, est_tokens: 142, mode_label: mode.clone(),
    };
    let target_file = files.iter().find(|f| f.rel_path.ends_with("algo.py"))
        .or_else(|| files.get(1)).or_else(|| files.first()).map(|f| f.rel_path.clone());
    let fix_snippet = "def binary_search(nums: list[int], target: int) -> int:\n    left, right = 0, len(nums) - 1\n    while left <= right:  # 修复右边界与单元素数组遗漏\n        mid = (left + right) // 2\n        if nums[mid] == target: return mid\n        left, right = (mid + 1, right) if nums[mid] < target else (left, mid - 1)\n    return -1";
    let r2 = ChatTurn {
        id: 2,
        prompt: "定位 `algo.py` 二分查找边界缺陷并核验 `test_algo.py` 单元测试。".into(),
        attached_file: target_file,
        tools: vec![
            ToolCallLog { tool: "read_file".into(), detail: "algo.py (13L)".into(), duration_ms: 1, ok: true, output_preview: String::new() },
            ToolCallLog { tool: "run_command".into(), detail: "python test_algo.py · 4/4 PASS".into(), duration_ms: 28, ok: true, output_preview: String::new() },
        ],
        reply: "已定位第 5 行循环条件 `while left < right` 会在 **右边界与单元素数组** 提前退出。已修正为 `while left <= right`，*全部 4 组边界断言验证通过* ✅：".into(),
        code: Some(CodeSnippet { lang: "python".into(), title: "algo.py · binary_search (Verified)".into(), content: fix_snippet.into() }),
        duration_ms: 34, est_tokens: 268, mode_label: mode,
    };
    vec![r1, r2]
}
