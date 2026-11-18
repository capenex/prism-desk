//! Stage 1 & Stage 2 宿主事件处理（WindowReady / Tray / Hotkey / DropFiles / Clipboard / Keyboard）

use crate::state::{
    WorkbenchState, ACT_TOGGLE_INSPECTOR, ACT_TOGGLE_THEME, ACT_WIN_CLOSE, HK_TOGGLE_INSPECTOR,
    TRAY_MENU_EXIT, TRAY_MENU_PUSH_TOAST, TRAY_MENU_TOGGLE_INSPECTOR, TRAY_MENU_TOGGLE_THEME,
};
use prism_core::{
    AppCommandSink, AppEvent, KeyCode, MouseButton, SystemIoCommand, TrayEvent, UiContext, WidgetId,
};
use prism_kit::context_menu::{menu_size, place_menu};
use prism_kit::modal::{should_dismiss, ModalInput};
use prism_kit::{MenuNav, ToastKind};
use prism_math::{LogicalPx, Point, Rect};

impl WorkbenchState {
    pub fn handle_event(
        &mut self,
        event: &AppEvent,
        ctx: &mut UiContext,
        sink: &mut AppCommandSink,
    ) {
        match event {
            AppEvent::WindowReady => {
                if self.tray_enabled {
                    sink.system_commands
                        .push(SystemIoCommand::SetTray(Some(self.build_tray_spec())));
                }
                if self.hotkey_registered {
                    sink.system_commands
                        .push(SystemIoCommand::RegisterHotkey(Self::default_hotkey_spec()));
                }
                if self.file_drop_enabled {
                    sink.system_commands
                        .push(SystemIoCommand::SetFileDropEnabled(true));
                }
            }
            AppEvent::Resized { logical_size, .. } => {
                self.last_viewport = *logical_size;
            }
            AppEvent::PointerMoved { position, .. } => {
                self.last_pointer_pos = *position;
            }
            AppEvent::PointerDown {
                position,
                button: MouseButton::Right,
                ..
            } => {
                self.last_pointer_pos = *position;
                if !self.modal_open {
                    self.context_menu_origin = *position;
                    self.context_menu_open = true;
                    self.context_menu_nav = MenuNav::default();
                    self.context_menu_last_cmd =
                        format!("右键弹出 @ ({:.0}, {:.0})", position.x.0, position.y.0);
                }
            }
            AppEvent::PointerDown {
                position,
                button: MouseButton::Left,
                ..
            } => {
                self.last_pointer_pos = *position;
                if self.context_menu_open && !self.is_point_in_context_menu(*position) {
                    self.context_menu_open = false;
                }
            }
            AppEvent::KeyDown { key, .. } => self.handle_keydown(*key, ctx, sink),
            AppEvent::Tray {
                event: tray_ev,
                screen_logical,
                ..
            } => self.handle_tray_event(*tray_ev, *screen_logical, ctx, sink),
            AppEvent::Hotkey(hk) => {
                self.hotkey_trigger_count = self.hotkey_trigger_count.saturating_add(1);
                if hk.id == HK_TOGGLE_INSPECTOR {
                    ctx.inspector_open = !ctx.inspector_open;
                    let state_str = if ctx.inspector_open { "开启" } else { "关闭" };
                    self.hotkey_last_label =
                        format!("Ctrl+Shift+P (#{} · 透视镜{state_str})", self.hotkey_trigger_count);
                    self.push_toast(
                        ToastKind::Info,
                        format!(
                            "全局热键触发 #{}：F12 透视镜已{state_str}",
                            self.hotkey_trigger_count
                        ),
                    );
                }
            }
            AppEvent::DropFiles(df) => {
                self.last_drop_pos = Some(df.position);
                self.dropped_files = df
                    .paths
                    .iter()
                    .take(4)
                    .map(|p| {
                        p.file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("file")
                            .to_string()
                    })
                    .collect();
                self.push_toast(
                    ToastKind::Success,
                    format!(
                        "OLE 拖放接收 {} 个文件 @ ({:.0}, {:.0})",
                        df.paths.len(),
                        df.position.x.0,
                        df.position.y.0
                    ),
                );
            }
            AppEvent::ClipboardText(maybe_text) => {
                if let Some(txt) = maybe_text {
                    self.kit_edit.paste(txt);
                    self.push_toast(
                        ToastKind::Success,
                        format!("从系统剪贴板粘贴 {} 字符", txt.chars().count()),
                    );
                } else {
                    self.push_toast(ToastKind::Warn, "系统剪贴板暂无可用文本");
                }
            }
            AppEvent::PlacementSaved(st) => {
                self.placement_status = format!(
                    "已保存 ({}, {}) {}x{}",
                    st.normal_x, st.normal_y, st.normal_width, st.normal_height
                );
                self.push_toast(ToastKind::Success, format!("窗口位置{}", self.placement_status));
            }
            AppEvent::PlacementRestored(st) => {
                self.placement_status = format!(
                    "已恢复 ({}, {}) {}x{}",
                    st.normal_x, st.normal_y, st.normal_width, st.normal_height
                );
                self.push_toast(ToastKind::Info, format!("窗口位置{}", self.placement_status));
            }
            AppEvent::SystemIoError(err) => {
                if err.contains("hotkey") || err.contains("HotKey") || err.contains("热键") {
                    self.hotkey_registered = false;
                    self.hotkey_last_label = "热键注册冲突".to_string();
                }
                if err.contains("Shell_NotifyIconW") || err.contains("tray") {
                    self.tray_enabled = false;
                    self.tray_last_event = "托盘不可用 (当前会话)".to_string();
                }
                self.push_toast(ToastKind::Warn, format!("系统 I/O 提示: {err}"));
            }
            AppEvent::CloseRequested => {
                self.reaper.reap_all();
                sink.system_commands.push(SystemIoCommand::SetTray(None));
                sink.system_commands.push(SystemIoCommand::ClearHotkeys);
                sink.system_commands
                    .push(SystemIoCommand::SetFileDropEnabled(false));
            }
            _ => {}
        }
    }

    fn handle_keydown(&mut self, key: KeyCode, ctx: &mut UiContext, sink: &mut AppCommandSink) {
        if self.modal_open && key == KeyCode::Escape {
            let spec = self.modal_spec();
            let card = self.modal_card_rect();
            if let Some(reason) = should_dismiss(&spec, card, ModalInput::EscapePressed) {
                self.close_modal(format!("ESC 关闭 ({reason:?})"));
            }
            return;
        }
        if self.context_menu_open {
            let entries = self.context_menu_entries();
            match key {
                KeyCode::Escape => self.context_menu_open = false,
                KeyCode::Down => self.context_menu_nav.next(&entries),
                KeyCode::Up => self.context_menu_nav.prev(&entries),
                KeyCode::Enter => {
                    if let Some(tag) = self.context_menu_nav.activate(&entries) {
                        self.context_menu_last_cmd = format!("键盘回车激活 action={tag}");
                        self.dispatch_action_tag(tag, WidgetId::raw(0), ctx, sink);
                    }
                    self.context_menu_open = false;
                }
                _ => {}
            }
        }
    }

    fn handle_tray_event(
        &mut self,
        tray_ev: TrayEvent,
        screen_logical: Point<LogicalPx>,
        ctx: &mut UiContext,
        sink: &mut AppCommandSink,
    ) {
        match tray_ev {
            TrayEvent::LeftClick | TrayEvent::DoubleClick => {
                self.tray_last_event = format!(
                    "托盘左键 @ ({:.0}, {:.0})",
                    screen_logical.x.0, screen_logical.y.0
                );
                self.push_toast(ToastKind::Info, "收到系统托盘左键点击事件");
            }
            TrayEvent::RightClick => {
                self.tray_last_event = format!(
                    "托盘右键 @ ({:.0}, {:.0})",
                    screen_logical.x.0, screen_logical.y.0
                );
            }
            TrayEvent::MenuSelected { id } => {
                self.tray_last_event = format!("托盘菜单 #{id}");
                match id {
                    TRAY_MENU_TOGGLE_THEME => {
                        self.dispatch_action_tag(ACT_TOGGLE_THEME, WidgetId::raw(0), ctx, sink);
                    }
                    TRAY_MENU_TOGGLE_INSPECTOR => {
                        self.dispatch_action_tag(ACT_TOGGLE_INSPECTOR, WidgetId::raw(0), ctx, sink);
                    }
                    TRAY_MENU_PUSH_TOAST => {
                        self.dispatch_action_tag(crate::state::ACT_PUSH_TOAST, WidgetId::raw(0), ctx, sink);
                    }
                    TRAY_MENU_EXIT => {
                        self.dispatch_action_tag(ACT_WIN_CLOSE, WidgetId::raw(0), ctx, sink);
                    }
                    _ => {}
                }
            }
        }
    }

    fn is_point_in_context_menu(&self, p: Point<LogicalPx>) -> bool {
        let entries = self.context_menu_entries();
        let size = menu_size(&entries);
        let origin = place_menu(self.context_menu_origin, size, self.last_viewport, 4.0);
        Rect::logical_xywh(origin.x.0, origin.y.0, size.width.0, size.height.0).contains(p)
    }
}
