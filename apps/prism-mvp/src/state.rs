//! 应用状态模型、Action Tag 常量表与帧级状态推进（零 UI 构建逻辑）

use crate::assets::{
    build_embedded_glacier_bmp, build_embedded_nordic_png, build_tray_icon_rgba,
    resolve_rich_doc_asset_path,
};
use prism_core::{
    AppCommandSink, GlobalHotkeySpec, HotkeyModifiers, TrayIconSpec, TrayMenuItem, UiContext,
    WidgetId,
};
use prism_kit::modal::{modal_card_rect, ModalMotion, ModalSpec, MODAL_SPRING};
use prism_kit::{MenuEntry, MenuNav, TextEditState, ToastKind, ToastQueue, TooltipStyle};
use prism_math::{LogicalPx, Point, Rect, Size, Spring, SpringConfig};
use prism_webview_bridge::{
    EphemeralWindowReaper, ReaperMetrics, RichWindowRpcMessage, RuntimeStatus,
};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

pub const TOTAL_VIRTUAL_ROWS: usize = 100_000;

// 顶栏与基础控制
pub const ACT_TOGGLE_THEME: u32 = 1;
pub const ACT_TOGGLE_INSPECTOR: u32 = 2;
pub const ACT_OPEN_RICH_DOC: u32 = 3;
pub const ACT_WIN_MINIMIZE: u32 = 4;
pub const ACT_WIN_MAXIMIZE: u32 = 5;
pub const ACT_WIN_CLOSE: u32 = 6;

// Stage 1 物理、门禁与虚拟列表
pub const ACT_SPRING_IMPULSE: u32 = 10;
pub const ACT_SPRING_REVERSE: u32 = 11;
pub const ACT_SIM_DEVICE_LOST: u32 = 12;
pub const ACT_TOGGLE_WARP: u32 = 13;
pub const ACT_TOGGLE_WIN10_CORNER: u32 = 14;
pub const ACT_TOGGLE_PASSTHROUGH: u32 = 20;
pub const ACT_TOGGLE_LIVE_WAVE: u32 = 21;
pub const ACT_VLIST_TOP: u32 = 30;
pub const ACT_VLIST_MID: u32 = 31;
pub const ACT_VLIST_END: u32 = 32;

// Stage 2 系统 I/O 无句柄集成
pub const ACT_TOGGLE_TRAY: u32 = 40;
pub const ACT_TOGGLE_HOTKEY: u32 = 41;
pub const ACT_TOGGLE_FILE_DROP: u32 = 42;
pub const ACT_SAVE_PLACEMENT: u32 = 43;
pub const ACT_RESTORE_PLACEMENT: u32 = 44;

// Stage 2 prism-kit 组件套件与 RPC 交互
pub const ACT_KIT_SELECT_ALL: u32 = 50;
pub const ACT_KIT_COPY: u32 = 51;
pub const ACT_KIT_CUT: u32 = 52;
pub const ACT_KIT_PASTE: u32 = 53;
pub const ACT_KIT_UNDO: u32 = 54;
pub const ACT_KIT_REDO: u32 = 55;
pub const ACT_KIT_INSERT_STAMP: u32 = 56;

pub const ACT_PUSH_TOAST: u32 = 60;
pub const ACT_DISMISS_TOAST: u32 = 61;
pub const ACT_OPEN_MODAL: u32 = 62;
pub const ACT_CLOSE_MODAL: u32 = 63;
pub const ACT_MODAL_BACKDROP: u32 = 64;
pub const ACT_TOGGLE_MODAL_BLOCKING: u32 = 65;
pub const ACT_OPEN_CONTEXT_MENU: u32 = 66;
pub const ACT_RPC_PING_TEST: u32 = 67;
pub const ACT_REAP_ALL_RICH: u32 = 68;

// 全局热键与托盘菜单 ID
pub const HK_TOGGLE_INSPECTOR: u32 = 1;
pub const TRAY_MENU_TOGGLE_THEME: u32 = 101;
pub const TRAY_MENU_TOGGLE_INSPECTOR: u32 = 102;
pub const TRAY_MENU_PUSH_TOAST: u32 = 103;
pub const TRAY_MENU_EXIT: u32 = 104;

pub const TOOLTIP_ANCHOR_ID_LABEL: &str = "stage2_tooltip_anchor";
pub const CONTEXT_MENU_BASE_ID_LABEL: &str = "stage2_context_menu";
pub const TOAST_BASE_ID_LABEL: &str = "stage2_toast_stack";
pub const MODAL_BACKDROP_ID_LABEL: &str = "stage2_modal_backdrop";

pub struct WorkbenchState {
    // Stage 1 状态
    pub demo_spring: Spring,
    pub demo_flip_high: bool,
    pub impulse_click_count: u32,
    pub wave_history: VecDeque<(f32, f32)>,
    pub live_harmonic_wave: bool,
    pub wave_phase: f32,
    pub passthrough_enabled: bool,
    pub wv2_status_label: String,
    pub reaper: EphemeralWindowReaper,
    pub reaper_metrics_cache: ReaperMetrics,
    pub rich_doc_path: PathBuf,
    pub wic_demo_png: Arc<[u8]>,
    pub wic_demo_bmp: Arc<[u8]>,

    // Stage 2 系统 I/O 状态
    pub tray_enabled: bool,
    pub tray_icon_rgba: Vec<u8>,
    pub tray_last_event: String,
    pub hotkey_registered: bool,
    pub hotkey_trigger_count: u32,
    pub hotkey_last_label: String,
    pub file_drop_enabled: bool,
    pub dropped_files: Vec<String>,
    pub last_drop_pos: Option<Point<LogicalPx>>,
    pub placement_path: PathBuf,
    pub placement_status: String,

    // Stage 2 prism-kit 组件状态
    pub kit_edit: TextEditState,
    pub toasts: ToastQueue,
    pub toast_cycle_idx: usize,
    pub modal_open: bool,
    pub modal_blocking: bool,
    pub modal_spring: Spring,
    pub modal_last_dismiss: String,
    pub context_menu_open: bool,
    pub context_menu_origin: Point<LogicalPx>,
    pub context_menu_nav: MenuNav,
    pub context_menu_last_cmd: String,
    pub tooltip_hover_secs: Option<f32>,
    pub last_pointer_pos: Point<LogicalPx>,
    pub last_viewport: Size<LogicalPx>,

    // Stage 2 WebView2 RPC 往返与 TTL 状态
    pub rpc_roundtrip_count: u64,
    pub rpc_last_summary: String,
    pub active_rich_window_ids: Vec<u64>,
}

impl WorkbenchState {
    pub fn new() -> Self {
        let mut sim = Spring::with_config(0.0, SpringConfig::BOUNCY_DEMO);
        sim.set_target(1.0);
        let mut history = VecDeque::with_capacity(140);
        for _ in 0..140 {
            sim.advance(1.0 / 120.0);
            history.push_back((sim.position, sim.velocity * 0.08));
        }

        let wv2_status = RuntimeStatus::probe().summary_label();
        let mut reaper = EphemeralWindowReaper::with_idle_ttl(Duration::from_secs(120));
        let reaper_metrics_cache = reaper.metrics();
        let placement_path = std::env::temp_dir().join("prism_mvp_placement.cfg");

        let mut kit_edit =
            TextEditState::new("Prism-Kit UTF-8 安全选区 · Copy/Cut/Paste & Undo/Redo");
        kit_edit.select_word_at(0);

        Self {
            demo_spring: Spring::with_config(0.22, SpringConfig::BOUNCY_DEMO),
            demo_flip_high: false,
            impulse_click_count: 0,
            wave_history: history,
            live_harmonic_wave: false,
            wave_phase: 0.0,
            passthrough_enabled: false,
            wv2_status_label: wv2_status,
            reaper,
            reaper_metrics_cache,
            rich_doc_path: resolve_rich_doc_asset_path(),
            wic_demo_png: Arc::from(build_embedded_nordic_png()),
            wic_demo_bmp: Arc::from(build_embedded_glacier_bmp()),

            tray_enabled: false,
            tray_icon_rgba: build_tray_icon_rgba(),
            tray_last_event: "点击开关启用托盘".to_string(),
            hotkey_registered: false,
            hotkey_trigger_count: 0,
            hotkey_last_label: "Ctrl+Shift+P (未注册)".to_string(),
            file_drop_enabled: true,
            dropped_files: Vec::new(),
            last_drop_pos: None,
            placement_path,
            placement_status: "未保存位置快照".to_string(),

            kit_edit,
            toasts: ToastQueue::new(3),
            toast_cycle_idx: 0,
            modal_open: false,
            modal_blocking: false,
            modal_spring: Spring::with_config(0.0, MODAL_SPRING),
            modal_last_dismiss: "未打开".to_string(),
            context_menu_open: false,
            context_menu_origin: Point::new(LogicalPx(540.0), LogicalPx(380.0)),
            context_menu_nav: MenuNav::default(),
            context_menu_last_cmd: "右键窗口或点击按钮".to_string(),
            tooltip_hover_secs: None,
            last_pointer_pos: Point::new(LogicalPx(640.0), LogicalPx(430.0)),
            last_viewport: Size::new(LogicalPx(1280.0), LogicalPx(860.0)),

            rpc_roundtrip_count: 0,
            rpc_last_summary: "Ready (0 calls)".to_string(),
            active_rich_window_ids: Vec::new(),
        }
    }

    pub fn build_tray_spec(&self) -> TrayIconSpec {
        TrayIconSpec {
            tooltip: "Prism-Desk · GPU 引擎验收台 (v0.3)".to_string(),
            icon_rgba: Some(self.tray_icon_rgba.clone()),
            icon_width: 16,
            icon_height: 16,
            menu: vec![
                TrayMenuItem::Action {
                    id: TRAY_MENU_TOGGLE_THEME,
                    label: "切换 Nordic / InkNight 主题".to_string(),
                    enabled: true,
                    checked: false,
                },
                TrayMenuItem::Action {
                    id: TRAY_MENU_TOGGLE_INSPECTOR,
                    label: "开关 F12 布局透视镜".to_string(),
                    enabled: true,
                    checked: false,
                },
                TrayMenuItem::Action {
                    id: TRAY_MENU_PUSH_TOAST,
                    label: "发送一条 Toast 轻提示".to_string(),
                    enabled: true,
                    checked: false,
                },
                TrayMenuItem::Separator,
                TrayMenuItem::Action {
                    id: TRAY_MENU_EXIT,
                    label: "退出 Prism-Desk".to_string(),
                    enabled: true,
                    checked: false,
                },
            ],
            visible: self.tray_enabled,
        }
    }

    pub fn default_hotkey_spec() -> GlobalHotkeySpec {
        GlobalHotkeySpec {
            id: HK_TOGGLE_INSPECTOR,
            modifiers: HotkeyModifiers::CTRL | HotkeyModifiers::SHIFT | HotkeyModifiers::NO_REPEAT,
            vk_code: 0x50, // 'P'
        }
    }

    pub fn context_menu_entries(&self) -> Vec<MenuEntry> {
        vec![
            MenuEntry::item("注入弹簧冲量", ACT_SPRING_IMPULSE).shortcut("Space"),
            MenuEntry::item("切换明暗主题", ACT_TOGGLE_THEME).shortcut("Theme"),
            MenuEntry::item("开关 F12 透视镜", ACT_TOGGLE_INSPECTOR).shortcut("Ctrl+Shift+P"),
            MenuEntry::Separator,
            MenuEntry::item("触发 Toast 轻提示", ACT_PUSH_TOAST).shortcut("Queue"),
            MenuEntry::item("打开弹簧 Modal", ACT_OPEN_MODAL).shortcut("Dialog"),
            MenuEntry::item("RPC Ping 往返探测", ACT_RPC_PING_TEST).shortcut("JSON-RPC"),
            MenuEntry::Separator,
            MenuEntry::item("已禁用示例项 (Disabled)", ACT_WIN_MINIMIZE).disabled(true),
        ]
    }

    pub fn modal_spec(&self) -> ModalSpec {
        let mut spec = ModalSpec::new("Prism-Desk Stage 2 · 居中弹簧模态框").width(440.0);
        if self.modal_blocking {
            spec = spec.blocking();
        }
        spec
    }

    pub fn modal_card_rect(&self) -> Rect<LogicalPx> {
        modal_card_rect(&self.modal_spec(), 230.0, self.last_viewport)
    }

    pub fn modal_motion(&self, dark: bool) -> ModalMotion {
        ModalMotion::from_progress(self.modal_spring.position, dark)
    }

    pub fn push_toast(&mut self, kind: ToastKind, msg: impl Into<String>) {
        self.toasts.push(kind, msg);
    }

    pub fn sync_theme_to_rich_windows(&mut self, theme_slug: &str) {
        let msg = RichWindowRpcMessage::SyncTheme {
            theme_slug: theme_slug.to_string(),
        };
        for &id in &self.active_rich_window_ids {
            if let Some(ch) = self.reaper.find_rpc_channel(id) {
                if ch.host_send_message(&msg).is_ok() {
                    self.rpc_roundtrip_count = self.rpc_roundtrip_count.saturating_add(1);
                    self.rpc_last_summary = format!("SyncTheme({theme_slug}) -> #{id}");
                }
            }
        }
    }

    pub fn tick(&mut self, dt_secs: f32, ctx: &mut UiContext, sink: &mut AppCommandSink) {
        let spring_moving = self.demo_spring.advance(dt_secs);
        let modal_moving = self.modal_spring.advance(dt_secs);

        if spring_moving || !ctx.theme_mix_spring.is_settled() {
            if self.wave_history.len() >= 140 {
                self.wave_history.pop_front();
            }
            let sample_pos = if spring_moving {
                self.demo_spring.position
            } else {
                ctx.theme_mix_spring.position
            };
            let sample_vel = if spring_moving {
                self.demo_spring.velocity * 0.08
            } else {
                ctx.theme_mix_spring.velocity * 0.12
            };
            self.wave_history.push_back((sample_pos, sample_vel));
        } else if self.live_harmonic_wave {
            self.wave_phase = (self.wave_phase + dt_secs * 4.2) % core::f32::consts::TAU;
            if self.wave_history.len() >= 140 {
                self.wave_history.pop_front();
            }
            let p = self.wave_phase;
            let y = 0.5 + 0.32 * p.sin() + 0.12 * (p * 2.7).cos();
            let v = 0.28 * p.cos() - 0.10 * (p * 2.7).sin();
            self.wave_history.push_back((y, v));
        }

        // Toast 队列仅在非空时衰减，零空转
        if self.toasts.needs_tick() {
            let _ = self.toasts.tick(dt_secs);
        }

        // Tooltip 悬停延迟计时：达到阈值后停止强制续帧
        let tooltip_id = WidgetId::from_label(TOOLTIP_ANCHOR_ID_LABEL);
        let mut tooltip_warming = false;
        if ctx.hovered_widget == Some(tooltip_id) {
            let delay = TooltipStyle::default().show_delay_secs;
            let t = self.tooltip_hover_secs.get_or_insert(0.0);
            if *t < delay {
                *t += dt_secs;
                tooltip_warming = true;
            }
        } else {
            self.tooltip_hover_secs = None;
        }

        // 定期巡检 WebView2 逃生窗存活 / Idle TTL 回收并拉取回传 RPC 事件
        for &id in &self.active_rich_window_ids {
            if let Some(ch) = self.reaper.find_rpc_channel(id) {
                let events = ch.host_poll_events();
                if !events.is_empty() {
                    self.rpc_roundtrip_count =
                        self.rpc_roundtrip_count.saturating_add(events.len() as u64);
                    self.rpc_last_summary = format!("Rx {} RPC ev (#{id})", events.len());
                }
            }
        }
        self.reaper_metrics_cache = self.reaper.metrics();
        self.active_rich_window_ids
            .retain(|&id| self.reaper.find_rpc_channel(id).is_some());

        if spring_moving
            || modal_moving
            || self.live_harmonic_wave
            || self.toasts.needs_tick()
            || tooltip_warming
        {
            sink.force_continuous_tick = true;
        }
    }
}
