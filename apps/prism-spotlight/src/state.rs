//! Prism Spotlight 核心状态机（键盘优先调度、微光夜璃主题、弹簧滑动、后台配额线程）

use crate::providers::{
    build_catalog, current_timestamp_snapshot, default_workspace_dir, generate_uuid_v4,
    launch_external_target, query_items, run_quota_script, BuiltinCmd, Category, ItemKind,
    SpotlightItem, TimestampSnapshot,
};
use prism_core::{
    AppCommandSink, AppEvent, ClickPulseSpec, DispatchedAction, KeyCode, Modifiers, SceneBackdrop,
    SystemAction, TextSpan, ThemeId, ThemeTransitionSpec, UiContext, WakeHandle, WidgetId,
    WindowCommand,
};
use prism_kit::motion::{ClickPulseState, TabSlideState, ThemeEngine};
use prism_kit::syntax::{highlight_code_block, CodeLang};
use prism_kit::theme::{ContrastProfile, DesignTheme, GlassTier, LiuliPalette, StylePreset};
use prism_kit::toast::{toast_widget_id, ToastKind, ToastQueue};
use prism_math::{LogicalPx, PhysicalPx, Point, ScaleFactor, Size};
use std::sync::mpsc::{self, Receiver};

pub const ID_SEARCH_INPUT: &str = "spotlight_search_input";
pub const ID_RESULT_VLIST: &str = "spotlight_result_vlist";
pub const ID_TOAST_BASE: &str = "spotlight_toast_base";

pub const ACT_WIN_CLOSE: u32 = 10;
pub const ACT_TOGGLE_CONTRAST: u32 = 11;
pub const ACT_CLEAR_QUERY: u32 = 12;
pub const ACT_TAB_BASE: u32 = 20;
pub const ACT_PRIMARY_EXEC: u32 = 30;
pub const ACT_SECONDARY_COPY: u32 = 31;
pub const ACT_DISMISS_TOAST: u32 = 40;
pub const ACT_ROW_BASE: u32 = 1000;
pub const RESULT_ROW_STRIDE: f32 = 46.0;

#[derive(Debug, Clone)]
pub enum QuotaState { Idle, Loading, Ready(String), Error(String) }

pub struct SpotlightState {
    pub theme_engine: ThemeEngine,
    pub high_contrast: bool,
    pub tab_slide: TabSlideState,
    pub click_pulse: ClickPulseState,
    pub toasts: ToastQueue,
    pub catalog: Vec<SpotlightItem>,
    pub category: Category,
    pub query: String,
    pub results: Vec<SpotlightItem>,
    pub selected_index: usize,
    pub cached_uuid: String,
    pub uuid_counter: u64,
    pub timestamp: TimestampSnapshot,
    pub quota_state: QuotaState,
    quota_rx: Option<Receiver<Result<String, String>>>,
    pub wake_handle: Option<WakeHandle>,
    pub last_viewport: Size<LogicalPx>,
    pub last_scale: ScaleFactor,
}

impl SpotlightState {
    pub fn new(initial_query: Option<String>, high_contrast: bool) -> Self {
        let mut theme_engine = ThemeEngine::new(StylePreset::Liuli {
            palette: LiuliPalette::TwilightInk,
            tier: GlassTier::Balanced,
        });
        theme_engine.set_contrast_profile(if high_contrast { ContrastProfile::High } else { ContrastProfile::Medium });
        let catalog = build_catalog();
        let query = initial_query.unwrap_or_default();
        let results = query_items(&catalog, &query, Category::All);
        Self {
            theme_engine,
            high_contrast,
            tab_slide: TabSlideState::new(0),
            click_pulse: ClickPulseState::default(),
            toasts: ToastQueue::new(2),
            catalog,
            category: Category::All,
            query,
            results,
            selected_index: 0,
            cached_uuid: generate_uuid_v4(1),
            uuid_counter: 1,
            timestamp: current_timestamp_snapshot(),
            quota_state: QuotaState::Idle,
            quota_rx: None,
            wake_handle: None,
            last_viewport: Size::new(LogicalPx(740.0), LogicalPx(490.0)),
            last_scale: ScaleFactor::new(1.0),
        }
    }

    pub fn active_theme(&self) -> &DesignTheme { self.theme_engine.theme() }
    pub fn preferred_theme_id(&self) -> ThemeId { ThemeId::InkNight }
    pub fn active_backdrop(&self) -> Option<SceneBackdrop> { self.theme_engine.backdrop() }
    pub fn active_theme_transition(&self) -> Option<ThemeTransitionSpec> { self.theme_engine.theme_transition() }
    pub fn active_click_pulse(&self) -> Option<ClickPulseSpec> { self.click_pulse.current_spec() }
    pub fn selected_item(&self) -> Option<&SpotlightItem> { self.results.get(self.selected_index) }
    pub fn contrast_label(&self) -> &'static str { if self.high_contrast { "高对比" } else { "中对比" } }

    pub fn needs_animation_frame(&self) -> bool {
        self.theme_engine.needs_animation_frame()
            || self.tab_slide.is_active()
            || self.click_pulse.is_active()
            || self.toasts.needs_tick()
    }

    pub fn init_focus_and_query(&mut self, ctx: &mut UiContext) {
        self.theme_engine.sync_ui_context(ctx);
        let search_id = WidgetId::from_label(ID_SEARCH_INPUT);
        let inp = ctx.text_input(search_id, &self.query);
        if inp.text != self.query {
            inp.text = self.query.clone();
            inp.cursor_chars = inp.char_len();
            inp.selection_anchor = None;
        }
        ctx.focused_widget = Some(search_id);
    }

    pub fn toggle_contrast(&mut self, origin: Option<Point<PhysicalPx>>) {
        self.high_contrast = !self.high_contrast;
        self.theme_engine.set_contrast_profile(if self.high_contrast { ContrastProfile::High } else { ContrastProfile::Medium });
        if let Some(pt) = origin { self.trigger_pulse(pt); }
        self.toasts.push(
            ToastKind::Info,
            if self.high_contrast { "微光夜璃 · 已切换至高对比模式" } else { "微光夜璃 · 已切换至中对比模式" },
        );
    }

    pub fn set_category(&mut self, next: Category, ctx: &mut UiContext, origin: Option<Point<PhysicalPx>>) {
        if self.category != next {
            self.category = next;
            self.tab_slide.set_index(next.index());
            self.rebuild_results(ctx, true);
        }
        if let Some(pt) = origin { self.trigger_pulse(pt); }
        ctx.focused_widget = Some(WidgetId::from_label(ID_SEARCH_INPUT));
    }

    pub fn rebuild_results(&mut self, ctx: &mut UiContext, reset_scroll: bool) {
        self.results = query_items(&self.catalog, &self.query, self.category);
        if self.results.is_empty() || self.selected_index >= self.results.len() {
            self.selected_index = 0;
        }
        if reset_scroll {
            ctx.virtual_list(WidgetId::from_label(ID_RESULT_VLIST)).scroll_spring.snap_to(0.0);
        }
    }

    pub fn sync_query_from_ctx(&mut self, ctx: &mut UiContext) {
        let cur = ctx
            .text_inputs
            .get(&WidgetId::from_label(ID_SEARCH_INPUT))
            .map(|s| s.text.clone())
            .unwrap_or_default();
        if cur != self.query {
            self.query = cur;
            self.selected_index = 0;
            self.rebuild_results(ctx, true);
        }
    }

    pub fn clear_query(&mut self, ctx: &mut UiContext) {
        let search_id = WidgetId::from_label(ID_SEARCH_INPUT);
        let inp = ctx.text_input(search_id, "");
        inp.text.clear();
        inp.cursor_chars = 0;
        inp.selection_anchor = None;
        self.query.clear();
        self.selected_index = 0;
        self.rebuild_results(ctx, true);
        ctx.focused_widget = Some(search_id);
    }

    pub fn handle_event(&mut self, event: &AppEvent, ctx: &mut UiContext, sink: &mut AppCommandSink) {
        match event {
            AppEvent::WindowReady => self.init_focus_and_query(ctx),
            AppEvent::Resized { logical_size, scale_factor, .. } => {
                self.last_viewport = *logical_size;
                self.last_scale = *scale_factor;
            }
            AppEvent::UserWake => self.poll_quota_worker(),
            AppEvent::CharInput(_) | AppEvent::ImeCommit(_) => self.sync_query_from_ctx(ctx),
            AppEvent::KeyDown { key, modifiers } => self.handle_keydown(*key, *modifiers, ctx, sink),
            AppEvent::CloseRequested => sink.window_commands.push(WindowCommand::Close),
            _ => {}
        }
    }

    fn handle_keydown(&mut self, key: KeyCode, modifiers: Modifiers, ctx: &mut UiContext, sink: &mut AppCommandSink) {
        self.sync_query_from_ctx(ctx);
        let search_id = WidgetId::from_label(ID_SEARCH_INPUT);
        match key {
            KeyCode::Down => {
                if !self.results.is_empty() {
                    self.selected_index = (self.selected_index + 1) % self.results.len();
                    self.ensure_selected_visible(ctx);
                }
                ctx.focused_widget = Some(search_id);
            }
            KeyCode::Up => {
                if !self.results.is_empty() {
                    self.selected_index = if self.selected_index == 0 { self.results.len() - 1 } else { self.selected_index - 1 };
                    self.ensure_selected_visible(ctx);
                }
                ctx.focused_widget = Some(search_id);
            }
            KeyCode::Tab => {
                let next = if modifiers.contains(Modifiers::SHIFT) { self.category.prev() } else { self.category.next() };
                self.set_category(next, ctx, None);
            }
            KeyCode::Enter => {
                let pt = self.default_pulse_origin(ctx);
                self.execute_selected(ctx, sink, Some(pt));
            }
            KeyCode::Escape => {
                if !self.query.is_empty() { self.clear_query(ctx); } else { sink.window_commands.push(WindowCommand::Close); }
            }
            _ => {}
        }
    }

    pub fn handle_actions(&mut self, actions: &[DispatchedAction], ctx: &mut UiContext, sink: &mut AppCommandSink) {
        for act in actions {
            self.dispatch_action(act.action_tag, act.widget_id, ctx, sink);
        }
    }

    fn dispatch_action(&mut self, tag: u32, widget_id: WidgetId, ctx: &mut UiContext, sink: &mut AppCommandSink) {
        self.last_scale = ctx.scale_factor;
        let origin = ctx.pointer_pos_physical().unwrap_or_else(|| self.default_pulse_origin(ctx));
        let search_id = WidgetId::from_label(ID_SEARCH_INPUT);

        if tag >= ACT_ROW_BASE {
            let idx = (tag - ACT_ROW_BASE) as usize;
            if idx < self.results.len() {
                if self.selected_index == idx {
                    self.execute_selected(ctx, sink, Some(origin));
                } else {
                    self.selected_index = idx;
                    if matches!(self.results.get(idx).map(|r| &r.kind), Some(ItemKind::Command(BuiltinCmd::Timestamp))) {
                        self.timestamp = current_timestamp_snapshot();
                    }
                    self.trigger_pulse(origin);
                }
            }
            ctx.focused_widget = Some(search_id);
            return;
        }
        if (ACT_TAB_BASE..ACT_TAB_BASE + 4).contains(&tag) {
            self.set_category(Category::from_index((tag - ACT_TAB_BASE) as usize), ctx, Some(origin));
            return;
        }
        match tag {
            ACT_WIN_CLOSE => sink.window_commands.push(WindowCommand::Close),
            ACT_TOGGLE_CONTRAST => { self.toggle_contrast(Some(origin)); ctx.focused_widget = Some(search_id); }
            ACT_CLEAR_QUERY => {
                self.trigger_pulse(origin);
                if !self.query.is_empty() { self.clear_query(ctx); } else { sink.window_commands.push(WindowCommand::Close); }
            }
            ACT_PRIMARY_EXEC => { self.execute_selected(ctx, sink, Some(origin)); ctx.focused_widget = Some(search_id); }
            ACT_SECONDARY_COPY => { self.copy_secondary_selected(sink, Some(origin)); ctx.focused_widget = Some(search_id); }
            ACT_DISMISS_TOAST => {
                let base = WidgetId::from_label(ID_TOAST_BASE);
                let tid = self.toasts.visible().find(|t| toast_widget_id(base, t.id) == widget_id).map(|t| t.id);
                if let Some(tid) = tid {
                    self.toasts.dismiss(tid);
                }
            }
            _ => {}
        }
    }

    pub fn execute_selected(&mut self, ctx: &mut UiContext, sink: &mut AppCommandSink, origin: Option<Point<PhysicalPx>>) {
        let Some(item) = self.results.get(self.selected_index).cloned() else { return };
        if let Some(pt) = origin { self.trigger_pulse(pt); }
        match item.kind {
            ItemKind::Calc(res) => {
                sink.system_actions.push(SystemAction::SetClipboardText(res.formatted.clone()));
                self.toasts.push(ToastKind::Success, format!("已复制计算结果 {}", res.formatted));
            }
            ItemKind::App { target, .. } => match launch_external_target(&target) {
                Ok(()) => { self.toasts.push(ToastKind::Success, format!("正在启动 {}", item.title)); }
                Err(e) => { self.toasts.push(ToastKind::Error, e); }
            },
            ItemKind::Command(BuiltinCmd::Quota) => self.spawn_quota_fetch(),
            ItemKind::Command(BuiltinCmd::Uuid) => {
                let val = self.cached_uuid.clone();
                sink.system_actions.push(SystemAction::SetClipboardText(val.clone()));
                self.toasts.push(ToastKind::Success, format!("已复制 UUID · {}", &val[..8]));
                self.uuid_counter += 1;
                self.cached_uuid = generate_uuid_v4(self.uuid_counter);
            }
            ItemKind::Command(BuiltinCmd::Timestamp) => {
                self.timestamp = current_timestamp_snapshot();
                let secs = self.timestamp.unix_secs.to_string();
                sink.system_actions.push(SystemAction::SetClipboardText(secs.clone()));
                self.toasts.push(ToastKind::Success, format!("已复制 Unix 时间戳 {secs}"));
            }
            ItemKind::Command(BuiltinCmd::OpenWorkspace) => {
                let ws = default_workspace_dir().to_string_lossy().into_owned();
                match launch_external_target(&ws) {
                    Ok(()) => { self.toasts.push(ToastKind::Success, "已打开 Prism 工作区"); }
                    Err(e) => { self.toasts.push(ToastKind::Error, e); }
                }
            }
        }
        ctx.focused_widget = Some(WidgetId::from_label(ID_SEARCH_INPUT));
    }

    fn copy_secondary_selected(&mut self, sink: &mut AppCommandSink, origin: Option<Point<PhysicalPx>>) {
        let Some(item) = self.results.get(self.selected_index).cloned() else { return };
        if let Some(pt) = origin { self.trigger_pulse(pt); }
        match item.kind {
            ItemKind::Calc(res) => {
                let text = res.hex.unwrap_or(res.formatted);
                sink.system_actions.push(SystemAction::SetClipboardText(text.clone()));
                self.toasts.push(ToastKind::Info, format!("已复制 {text}"));
            }
            ItemKind::App { target, .. } => {
                sink.system_actions.push(SystemAction::SetClipboardText(target));
                self.toasts.push(ToastKind::Info, "已复制目标路径");
            }
            ItemKind::Command(BuiltinCmd::Timestamp) => {
                sink.system_actions.push(SystemAction::SetClipboardText(self.timestamp.iso_local_cst.clone()));
                self.toasts.push(ToastKind::Info, "已复制 ISO-8601 时间");
            }
            ItemKind::Command(BuiltinCmd::Quota) => {
                if let QuotaState::Ready(txt) = &self.quota_state {
                    sink.system_actions.push(SystemAction::SetClipboardText(txt.clone()));
                    self.toasts.push(ToastKind::Info, "已复制配额信息");
                }
            }
            ItemKind::Command(BuiltinCmd::Uuid) => {
                self.uuid_counter += 1;
                self.cached_uuid = generate_uuid_v4(self.uuid_counter);
                self.toasts.push(ToastKind::Info, "已刷新下一条 UUID");
            }
            ItemKind::Command(BuiltinCmd::OpenWorkspace) => {
                sink.system_actions.push(SystemAction::SetClipboardText(default_workspace_dir().to_string_lossy().into_owned()));
                self.toasts.push(ToastKind::Info, "已复制工作区路径");
            }
        }
    }

    fn spawn_quota_fetch(&mut self) {
        if matches!(self.quota_state, QuotaState::Loading) { return; }
        self.quota_state = QuotaState::Loading;
        self.toasts.push(ToastKind::Info, "正在后台查询实时模型配额...");
        let (tx, rx) = mpsc::channel();
        self.quota_rx = Some(rx);
        let wake = self.wake_handle;
        std::thread::spawn(move || {
            let _ = tx.send(run_quota_script());
            if let Some(w) = wake { w.wake(); }
        });
    }

    pub fn poll_quota_worker(&mut self) {
        let Some(rx) = self.quota_rx.as_ref() else { return };
        if let Ok(res) = rx.try_recv() {
            match res {
                Ok(out) => {
                    self.quota_state = QuotaState::Ready(out);
                    self.toasts.push(ToastKind::Success, "已更新实时模型配额");
                }
                Err(err) => {
                    self.quota_state = QuotaState::Error(err);
                    self.toasts.push(ToastKind::Error, "配额查询失败，详情见右侧预览");
                }
            }
            self.quota_rx = None;
        }
    }

    pub fn tick(&mut self, dt_secs: f32) {
        self.poll_quota_worker();
        self.theme_engine.tick(dt_secs);
        self.tab_slide.advance(dt_secs);
        self.click_pulse.advance(dt_secs);
        self.toasts.tick(dt_secs);
    }

    pub fn command_preview_spans(&self, cmd: BuiltinCmd) -> Vec<TextSpan> {
        let syn = &self.active_theme().syntax;
        let (code, lang) = match cmd {
            BuiltinCmd::Quota => match &self.quota_state {
                QuotaState::Idle => (
                    "# 按 Enter 实时执行 check_quota.py\ncmd = \"python e:\\\\antigravity\\\\check_quota.py\"\nstatus = \"ready\"\nmode = \"async-thread\"".into(),
                    CodeLang::Toml,
                ),
                QuotaState::Loading => ("# 正在后台线程拉取实时配额...\nstatus = \"fetching\"\nblocking_ui = false".into(), CodeLang::Toml),
                QuotaState::Ready(out) => (out.clone(), CodeLang::Plain),
                QuotaState::Error(err) => (format!("# 执行异常\nerror = \"{err}\""), CodeLang::Toml),
            },
            BuiltinCmd::Uuid => (
                format!(
                    "{{\n  \"version\": \"v4\",\n  \"uuid\": \"{}\",\n  \"upper\": \"{}\"\n}}",
                    self.cached_uuid,
                    self.cached_uuid.to_ascii_uppercase()
                ),
                CodeLang::Json,
            ),
            BuiltinCmd::Timestamp => (
                format!(
                    "unix_secs   = {}\nunix_millis = {}\niso_cst     = \"{}\"\niso_utc     = \"{}\"",
                    self.timestamp.unix_secs, self.timestamp.unix_millis, self.timestamp.iso_local_cst, self.timestamp.iso_utc
                ),
                CodeLang::Toml,
            ),
            BuiltinCmd::OpenWorkspace => (
                format!(
                    "[workspace]\nroot = \"{}\"\nengine = \"Prism-Desk\"\ntheme = \"TwilightInk\"",
                    default_workspace_dir().to_string_lossy().replace('\\', "/")
                ),
                CodeLang::Toml,
            ),
        };
        highlight_code_block(&code, lang, syn)
    }

    fn ensure_selected_visible(&self, ctx: &mut UiContext) {
        let vl = ctx.virtual_list(WidgetId::from_label(ID_RESULT_VLIST));
        let view_h = (self.last_viewport.height.0 - 156.0).max(120.0);
        let row_top = self.selected_index as f32 * RESULT_ROW_STRIDE;
        let row_bottom = row_top + RESULT_ROW_STRIDE;
        if row_top < vl.scroll_spring.target {
            vl.scroll_spring.set_target(row_top);
        } else if row_bottom > vl.scroll_spring.target + view_h {
            vl.scroll_spring.set_target((row_bottom - view_h).max(0.0));
        }
    }

    fn trigger_pulse(&mut self, origin: Point<PhysicalPx>) {
        let theme = self.active_theme();
        self.click_pulse.trigger(origin, theme.semantic.accent, if theme.is_glass { 0.86 } else { 0.65 });
    }

    fn default_pulse_origin(&self, ctx: &UiContext) -> Point<PhysicalPx> {
        Point::new(LogicalPx(self.last_viewport.width.0 * 0.5), LogicalPx(self.last_viewport.height.0 * 0.42))
            .to_physical(ctx.scale_factor)
    }
}
