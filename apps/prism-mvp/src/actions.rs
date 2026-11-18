//! Stage 1 & Stage 2 声明式控件 Action 分发处理

use crate::assets::EMBEDDED_RICH_DOC_HTML;
use crate::state::{
    WorkbenchState, ACT_CLOSE_MODAL, ACT_DISMISS_TOAST, ACT_KIT_COPY, ACT_KIT_CUT,
    ACT_KIT_INSERT_STAMP, ACT_KIT_PASTE, ACT_KIT_REDO, ACT_KIT_SELECT_ALL, ACT_KIT_UNDO,
    ACT_MODAL_BACKDROP, ACT_OPEN_CONTEXT_MENU, ACT_OPEN_MODAL, ACT_OPEN_RICH_DOC, ACT_PUSH_TOAST,
    ACT_REAP_ALL_RICH, ACT_RESTORE_PLACEMENT, ACT_RPC_PING_TEST, ACT_SAVE_PLACEMENT,
    ACT_SIM_DEVICE_LOST, ACT_SPRING_IMPULSE, ACT_SPRING_REVERSE, ACT_TOGGLE_FILE_DROP,
    ACT_TOGGLE_HOTKEY, ACT_TOGGLE_INSPECTOR, ACT_TOGGLE_LIVE_WAVE, ACT_TOGGLE_MODAL_BLOCKING,
    ACT_TOGGLE_PASSTHROUGH, ACT_TOGGLE_THEME, ACT_TOGGLE_TRAY, ACT_TOGGLE_WARP,
    ACT_TOGGLE_WIN10_CORNER, ACT_VLIST_END, ACT_VLIST_MID, ACT_VLIST_TOP, ACT_WIN_CLOSE,
    ACT_WIN_MAXIMIZE, ACT_WIN_MINIMIZE, HK_TOGGLE_INSPECTOR, TOAST_BASE_ID_LABEL,
    TOTAL_VIRTUAL_ROWS,
};
use prism_core::{
    AppCommandSink, DispatchedAction, EngineDiagCommand, SystemAction, SystemIoCommand, UiContext,
    WidgetId, WindowCommand,
};
use prism_kit::modal::{should_dismiss, ModalInput};
use prism_kit::toast::toast_widget_id;
use prism_kit::{MenuNav, ToastKind};
use prism_math::{LogicalPx, Point};
use prism_webview_bridge::{
    open_detached_rich_window, BridgeRpcChannel, HostRpcEvent, JsonValue, RichContentSource,
    RpcFrame, RpcResponse,
};
use std::time::Duration;

impl WorkbenchState {
    pub fn handle_actions(
        &mut self,
        actions: &[DispatchedAction],
        ctx: &mut UiContext,
        sink: &mut AppCommandSink,
    ) {
        for act in actions {
            self.dispatch_action_tag(act.action_tag, act.widget_id, ctx, sink);
        }
    }

    pub fn dispatch_action_tag(
        &mut self,
        action_tag: u32,
        widget_id: WidgetId,
        ctx: &mut UiContext,
        sink: &mut AppCommandSink,
    ) {
        match action_tag {
            ACT_TOGGLE_THEME => {
                let next = ctx.toggle_theme();
                sink.window_commands
                    .push(WindowCommand::SetDarkTitlebarHint(next.is_dark()));
                self.sync_theme_to_rich_windows(next.slug());
                self.context_menu_open = false;
            }
            ACT_TOGGLE_INSPECTOR => {
                ctx.inspector_open = !ctx.inspector_open;
                self.context_menu_open = false;
            }
            ACT_OPEN_RICH_DOC => self.open_rich_doc_window(ctx),
            ACT_WIN_MINIMIZE => sink.window_commands.push(WindowCommand::Minimize),
            ACT_WIN_MAXIMIZE => sink.window_commands.push(WindowCommand::ToggleMaximize),
            ACT_WIN_CLOSE => {
                self.reaper.reap_all();
                sink.system_commands.push(SystemIoCommand::SetTray(None));
                sink.system_commands.push(SystemIoCommand::ClearHotkeys);
                sink.system_commands
                    .push(SystemIoCommand::SetFileDropEnabled(false));
                sink.window_commands.push(WindowCommand::Close);
            }
            ACT_SPRING_IMPULSE => {
                self.impulse_click_count = self.impulse_click_count.wrapping_add(1);
                let dir = if self.demo_spring.position > 0.65 {
                    -6.5
                } else {
                    6.8
                };
                self.demo_spring.add_impulse(dir);
                self.context_menu_open = false;
            }
            ACT_SPRING_REVERSE => {
                self.demo_flip_high = !self.demo_flip_high;
                self.demo_spring
                    .set_target(if self.demo_flip_high { 0.86 } else { 0.16 });
            }
            ACT_SIM_DEVICE_LOST => {
                sink.diag_commands
                    .push(EngineDiagCommand::SimulateDeviceRemoved);
            }
            ACT_TOGGLE_WARP => {
                sink.diag_commands
                    .push(EngineDiagCommand::ToggleWarpBackend);
            }
            ACT_TOGGLE_WIN10_CORNER => {
                ctx.win10_corner_simulation = !ctx.win10_corner_simulation;
                sink.window_commands
                    .push(WindowCommand::SetWin10CornerFallbackSimulation(
                        ctx.win10_corner_simulation,
                    ));
            }
            ACT_TOGGLE_PASSTHROUGH => {
                self.passthrough_enabled = !self.passthrough_enabled;
            }
            ACT_TOGGLE_LIVE_WAVE => {
                self.live_harmonic_wave = !self.live_harmonic_wave;
            }
            ACT_VLIST_TOP => {
                ctx.virtual_list(WidgetId::from_label("main_100k_list"))
                    .scroll_spring
                    .set_target(0.0);
            }
            ACT_VLIST_MID => {
                ctx.virtual_list(WidgetId::from_label("main_100k_list"))
                    .scroll_spring
                    .set_target((50_000.0 * 30.0f32).max(0.0));
            }
            ACT_VLIST_END => {
                ctx.virtual_list(WidgetId::from_label("main_100k_list"))
                    .scroll_spring
                    .set_target(((TOTAL_VIRTUAL_ROWS.saturating_sub(10)) as f32) * 30.0);
            }
            ACT_TOGGLE_TRAY => self.toggle_tray(sink),
            ACT_TOGGLE_HOTKEY => self.toggle_hotkey(sink),
            ACT_TOGGLE_FILE_DROP => {
                self.file_drop_enabled = !self.file_drop_enabled;
                sink.system_commands
                    .push(SystemIoCommand::SetFileDropEnabled(self.file_drop_enabled));
                self.push_toast(
                    ToastKind::Info,
                    if self.file_drop_enabled {
                        "OLE 文件拖放接收已开启"
                    } else {
                        "OLE 文件拖放已释放 (RevokeDragDrop)"
                    },
                );
            }
            ACT_SAVE_PLACEMENT => {
                sink.system_commands
                    .push(SystemIoCommand::SaveWindowPlacement(self.placement_path.clone()));
            }
            ACT_RESTORE_PLACEMENT => {
                sink.system_commands
                    .push(SystemIoCommand::RestoreWindowPlacement(self.placement_path.clone()));
            }
            ACT_KIT_SELECT_ALL => self.kit_edit.select_all(),
            ACT_KIT_INSERT_STAMP => self.kit_edit.insert_str(" ✨"),
            ACT_KIT_COPY => {
                if !self.kit_edit.has_selection() {
                    self.kit_edit.select_all();
                }
                if let Some(sys_act) = self.kit_edit.copy_action() {
                    sink.system_actions.push(sys_act);
                    self.push_toast(ToastKind::Success, "已复制选区到系统剪贴板");
                }
            }
            ACT_KIT_CUT => {
                if !self.kit_edit.has_selection() {
                    self.kit_edit.select_all();
                }
                if let Some(cut_text) = self.kit_edit.cut() {
                    sink.system_actions
                        .push(SystemAction::SetClipboardText(cut_text));
                    self.push_toast(ToastKind::Warn, "已剪切选区并写入系统剪贴板");
                }
            }
            ACT_KIT_PASTE => {
                sink.system_actions.push(SystemAction::RequestClipboardText);
            }
            ACT_KIT_UNDO => {
                if !self.kit_edit.undo() {
                    self.push_toast(ToastKind::Info, "Undo 栈已到达起点");
                }
            }
            ACT_KIT_REDO => {
                if !self.kit_edit.redo() {
                    self.push_toast(ToastKind::Info, "Redo 栈暂无可重做记录");
                }
            }
            ACT_PUSH_TOAST => self.push_demo_toast(),
            ACT_DISMISS_TOAST => {
                let base = WidgetId::from_label(TOAST_BASE_ID_LABEL);
                let target_id = self
                    .toasts
                    .visible()
                    .find(|t| toast_widget_id(base, t.id) == widget_id)
                    .map(|t| t.id);
                if let Some(id) = target_id {
                    self.toasts.dismiss(id);
                }
            }
            ACT_OPEN_MODAL => {
                self.context_menu_open = false;
                self.modal_open = true;
                self.modal_spring.set_target(1.0);
            }
            ACT_CLOSE_MODAL => self.close_modal("按钮关闭"),
            ACT_MODAL_BACKDROP => {
                let card = self.modal_card_rect();
                let spec = self.modal_spec();
                if let Some(reason) =
                    should_dismiss(&spec, card, ModalInput::PointerDown(self.last_pointer_pos))
                {
                    self.close_modal(format!("遮罩关闭 ({reason:?})"));
                }
            }
            ACT_TOGGLE_MODAL_BLOCKING => {
                self.modal_blocking = !self.modal_blocking;
            }
            ACT_OPEN_CONTEXT_MENU => {
                self.context_menu_origin = Point::new(
                    LogicalPx((self.last_viewport.width.0 * 0.56).max(320.0)),
                    LogicalPx((self.last_viewport.height.0 * 0.54).max(240.0)),
                );
                self.context_menu_open = true;
                self.context_menu_nav = MenuNav::default();
                self.context_menu_last_cmd = "按钮唤起 GPU 菜单".to_string();
            }
            ACT_RPC_PING_TEST => {
                self.context_menu_open = false;
                self.run_rpc_ping_roundtrip();
            }
            ACT_REAP_ALL_RICH => {
                self.reaper.reap_all();
                self.active_rich_window_ids.clear();
                self.reaper_metrics_cache = self.reaper.metrics();
                self.push_toast(ToastKind::Info, "已强制清场所有 WebView2 逃生窗进程");
            }
            _ => {}
        }
    }

    pub fn close_modal(&mut self, reason: impl Into<String>) {
        self.modal_open = false;
        self.modal_spring.set_target(0.0);
        self.modal_last_dismiss = reason.into();
    }

    fn toggle_tray(&mut self, sink: &mut AppCommandSink) {
        self.tray_enabled = !self.tray_enabled;
        if self.tray_enabled {
            sink.system_commands
                .push(SystemIoCommand::SetTray(Some(self.build_tray_spec())));
            self.tray_last_event = "托盘图标已常驻".to_string();
            self.push_toast(ToastKind::Success, "系统托盘图标已启用");
        } else {
            sink.system_commands.push(SystemIoCommand::SetTray(None));
            self.tray_last_event = "托盘已卸载".to_string();
            self.push_toast(ToastKind::Info, "系统托盘图标已移除");
        }
    }

    fn toggle_hotkey(&mut self, sink: &mut AppCommandSink) {
        self.hotkey_registered = !self.hotkey_registered;
        if self.hotkey_registered {
            sink.system_commands
                .push(SystemIoCommand::RegisterHotkey(Self::default_hotkey_spec()));
            self.hotkey_last_label = "Ctrl+Shift+P 已注册".to_string();
            self.push_toast(ToastKind::Success, "全局热键 Ctrl+Shift+P 已注册");
        } else {
            sink.system_commands
                .push(SystemIoCommand::UnregisterHotkey(HK_TOGGLE_INSPECTOR));
            self.hotkey_last_label = "热键已注销".to_string();
            self.push_toast(ToastKind::Info, "全局热键已注销");
        }
    }

    fn push_demo_toast(&mut self) {
        self.context_menu_open = false;
        let (kind, msg) = match self.toast_cycle_idx % 4 {
            0 => (ToastKind::Info, "Info: GPU 2-DrawCall 合批正常 · 零阻塞"),
            1 => (ToastKind::Success, "Success: Stage 2 系统 I/O 桥接链路畅通"),
            2 => (ToastKind::Warn, "Warn: 仅可见 Toast 会消耗 TTL 倒计时"),
            _ => (ToastKind::Error, "Error 演示色: 点击任意卡片即可立即关闭"),
        };
        self.toast_cycle_idx = self.toast_cycle_idx.wrapping_add(1);
        self.push_toast(kind, msg);
    }

    fn open_rich_doc_window(&mut self, ctx: &UiContext) {
        let slug = ctx.active_theme_id.slug();
        let src = RichContentSource::FileOrEmbedded {
            preferred_path: &self.rich_doc_path,
            embedded_html: EMBEDDED_RICH_DOC_HTML,
        };
        match open_detached_rich_window("Prism-Desk 架构白皮书 · 独立富排版逃生舱", src, slug)
        {
            Ok(win) => {
                let wid = win.id;
                self.reaper.track(win);
                self.active_rich_window_ids.push(wid);
                self.reaper_metrics_cache = self.reaper.metrics();
                self.push_toast(
                    ToastKind::Success,
                    format!("已拉起独立逃生窗 #{wid} (Idle TTL 120s)"),
                );
            }
            Err(err) => {
                self.push_toast(ToastKind::Error, format!("逃生窗拉起失败: {err}"));
            }
        }
    }

    fn run_rpc_ping_roundtrip(&mut self) {
        let ch = self
            .active_rich_window_ids
            .last()
            .and_then(|&id| self.reaper.find_rpc_channel(id))
            .unwrap_or_else(BridgeRpcChannel::new);

        let params = JsonValue::object([
            ("source", JsonValue::Str("prism-mvp".to_string())),
            (
                "roundtrip",
                JsonValue::Int((self.rpc_roundtrip_count + 1) as i64),
            ),
        ]);
        if let Ok(req_id) = ch.host_call("prism.telemetry.ping", params, Duration::from_secs(3)) {
            let outbound = ch.guest_drain_outbound();
            let resp = RpcFrame::Response(RpcResponse::success(
                req_id,
                JsonValue::object([("pong", JsonValue::Bool(true))]),
            ));
            let _ = ch.guest_send_frame(&resp);
            let events = ch.host_poll_events();
            let matched = events.iter().find_map(|ev| match ev {
                HostRpcEvent::ResponseMatched {
                    method, elapsed, ..
                } => Some((method.clone(), *elapsed)),
                _ => None,
            });
            if let Some((method, elapsed)) = matched {
                self.rpc_roundtrip_count = self.rpc_roundtrip_count.saturating_add(1);
                self.rpc_last_summary = format!(
                    "{method} #{} ({:.2}ms, {}B)",
                    self.rpc_roundtrip_count,
                    elapsed.as_secs_f64() * 1000.0,
                    outbound.iter().map(String::len).sum::<usize>()
                );
                self.push_toast(
                    ToastKind::Success,
                    format!("JSON-RPC 2.0 往返成功: {}", self.rpc_last_summary),
                );
            }
        }
    }
}
