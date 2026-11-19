//! Stage 2 宿主系统 I/O 无句柄桥接层（铁律 1：彻底剥离 `RawWindowHandle` / `HWND`）
//!
//! 将 `prism-platform-win32` 的托盘、全局热键、OLE 拖放、窗口持久化与系统剪贴板
//! 封装为纯数据命令 `SystemIoCommand` 与纯数据事件 `AppEvent`，供 `PrismApplication` 按需使用。

use crate::interaction::DragEvent;
use crate::system_action::{ClipboardProvider, SystemAction, SystemClipboard};
use prism_math::{LogicalPx, PhysicalPx, Point, ScaleFactor, Size};
use prism_platform_win32::{
    apply_window_placement, capture_window_placement, load_placement_file, log_diagnostic_error,
    save_placement_file, DropFilesEvent, GlobalHotkeyRegistry, GlobalHotkeySpec, HotkeyEvent,
    KeyCode, Modifiers, MouseButton, PlatformEvent, SystemThemeInfo, TrayEvent, TrayIconHost,
    TrayIconSpec, WindowDropTarget, WindowPlacementState,
};
use std::path::PathBuf;

const DEFAULT_TRAY_UID: u32 = 1;

/// 传递给 `PrismApplication::on_event` 的平台无关输入与系统 I/O 事件（零原生窗口句柄）。
#[derive(Debug, Clone, PartialEq)]
pub enum AppEvent {
    /// 主窗口已完成创建且宿主句柄已就绪（可在首帧显示前恢复窗口位置、挂载托盘或拖放）。
    WindowReady,
    Resized {
        logical_size: Size<LogicalPx>,
        scale_factor: ScaleFactor,
        is_maximized: bool,
    },
    PointerMoved {
        position: Point<LogicalPx>,
        modifiers: Modifiers,
    },
    PointerLeft,
    PointerDown {
        position: Point<LogicalPx>,
        button: MouseButton,
        modifiers: Modifiers,
    },
    PointerUp {
        position: Point<LogicalPx>,
        button: MouseButton,
        modifiers: Modifiers,
    },
    /// 通用指针拖拽生命周期事件（由 `Div::on_drag` 捕获触发，支持分栏 Splitter 与连续滑块）
    Drag(DragEvent),
    MouseWheel {
        position: Point<LogicalPx>,
        delta_x: f32,
        delta_y: f32,
        modifiers: Modifiers,
    },
    KeyDown {
        key: KeyCode,
        modifiers: Modifiers,
    },
    CharInput(char),
    ImePreedit {
        text: String,
        cursor_utf16: usize,
    },
    ImeCommit(String),
    ImeEnd,
    FocusChanged(bool),
    UserWake,
    Tray {
        event: TrayEvent,
        screen_physical: Point<PhysicalPx>,
        screen_logical: Point<LogicalPx>,
    },
    Hotkey(HotkeyEvent),
    DropFiles(DropFilesEvent),
    ClipboardText(Option<String>),
    PlacementSaved(WindowPlacementState),
    PlacementRestored(WindowPlacementState),
    SystemThemeChanged(SystemThemeInfo),
    SystemIoError(String),
    CloseRequested,
}

/// 业务层向引擎宿主发出的声明式系统 I/O 命令（纯数据，零原生句柄）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SystemIoCommand {
    /// 启用/更新系统托盘图标与菜单（传 `None` 或 `visible == false` 移除驻留图标）。
    SetTray(Option<TrayIconSpec>),
    /// 注册单个系统级全局热键。
    RegisterHotkey(GlobalHotkeySpec),
    /// 按业务 ID 注销单个全局热键。
    UnregisterHotkey(u32),
    /// 注销当前窗口注册的全部全局热键。
    ClearHotkeys,
    /// 按需开启或关闭窗口级 OLE 文件拖拽投放（关闭时立即 `RevokeDragDrop` + `OleUninitialize`）。
    SetFileDropEnabled(bool),
    /// 捕获当前窗口几何并持久化保存至指定配置文件路径。
    SaveWindowPlacement(PathBuf),
    /// 从配置文件加载窗口几何，经多屏与 DPI 越界夹紧后应用至主窗口。
    RestoreWindowPlacement(PathBuf),
}

pub(crate) struct HostIoRuntime {
    hwnd_raw: Option<isize>,
    min_logical_size: Size<LogicalPx>,
    last_known_placement: Option<WindowPlacementState>,
    tray: Option<TrayIconHost>,
    hotkeys: Option<GlobalHotkeyRegistry>,
    drop_target: Option<WindowDropTarget>,
    clipboard: SystemClipboard,
}

impl HostIoRuntime {
    pub(crate) fn new(min_logical_width: f32, min_logical_height: f32) -> Self {
        Self {
            hwnd_raw: None,
            min_logical_size: Size::new(
                LogicalPx(min_logical_width),
                LogicalPx(min_logical_height),
            ),
            last_known_placement: None,
            tray: None,
            hotkeys: None,
            drop_target: None,
            clipboard: SystemClipboard,
        }
    }

    pub(crate) fn bind_window(&mut self, hwnd_raw: isize) {
        self.hwnd_raw = (hwnd_raw != 0).then_some(hwnd_raw);
        self.refresh_cached_placement();
    }

    pub(crate) fn refresh_cached_placement(&mut self) {
        if let Some(hwnd) = self.hwnd_raw {
            if let Ok(state) = capture_window_placement(hwnd) {
                self.last_known_placement = Some(state);
            }
        }
    }

    pub(crate) fn shutdown(&mut self) {
        self.drop_target = None;
        self.tray = None;
        self.hotkeys = None;
    }

    pub(crate) fn translate_platform_event(
        ev: &PlatformEvent,
        current_is_maximized: bool,
    ) -> Option<AppEvent> {
        match ev {
            PlatformEvent::Created { .. } => Some(AppEvent::WindowReady),
            PlatformEvent::Resized {
                physical_size,
                scale_factor,
                is_maximized,
            } => Some(AppEvent::Resized {
                logical_size: physical_size.to_logical(*scale_factor),
                scale_factor: *scale_factor,
                is_maximized: *is_maximized,
            }),
            PlatformEvent::DpiChanged {
                scale_factor,
                physical_size,
            } => Some(AppEvent::Resized {
                logical_size: physical_size.to_logical(*scale_factor),
                scale_factor: *scale_factor,
                is_maximized: current_is_maximized,
            }),
            PlatformEvent::PointerMoved {
                position,
                modifiers,
            } => Some(AppEvent::PointerMoved {
                position: *position,
                modifiers: *modifiers,
            }),
            PlatformEvent::PointerLeft => Some(AppEvent::PointerLeft),
            PlatformEvent::PointerDown {
                position,
                button,
                modifiers,
            } => Some(AppEvent::PointerDown {
                position: *position,
                button: *button,
                modifiers: *modifiers,
            }),
            PlatformEvent::PointerUp {
                position,
                button,
                modifiers,
            } => Some(AppEvent::PointerUp {
                position: *position,
                button: *button,
                modifiers: *modifiers,
            }),
            PlatformEvent::MouseWheel {
                position,
                delta_x,
                delta_y,
                modifiers,
            } => Some(AppEvent::MouseWheel {
                position: *position,
                delta_x: *delta_x,
                delta_y: *delta_y,
                modifiers: *modifiers,
            }),
            PlatformEvent::KeyDown { key, modifiers } => Some(AppEvent::KeyDown {
                key: *key,
                modifiers: *modifiers,
            }),
            PlatformEvent::CharInput(c) => Some(AppEvent::CharInput(*c)),
            PlatformEvent::ImePreedit { text, cursor_utf16 } => Some(AppEvent::ImePreedit {
                text: text.clone(),
                cursor_utf16: *cursor_utf16,
            }),
            PlatformEvent::ImeCommit(s) => Some(AppEvent::ImeCommit(s.clone())),
            PlatformEvent::ImeEnd => Some(AppEvent::ImeEnd),
            PlatformEvent::FocusChanged(f) => Some(AppEvent::FocusChanged(*f)),
            PlatformEvent::UserWake => Some(AppEvent::UserWake),
            PlatformEvent::Tray {
                event,
                screen_physical,
                screen_logical,
            } => Some(AppEvent::Tray {
                event: *event,
                screen_physical: *screen_physical,
                screen_logical: *screen_logical,
            }),
            PlatformEvent::Hotkey(hk) => Some(AppEvent::Hotkey(*hk)),
            PlatformEvent::DropFiles(df) => Some(AppEvent::DropFiles(df.clone())),
            PlatformEvent::SystemThemeChanged(info) => Some(AppEvent::SystemThemeChanged(*info)),
            PlatformEvent::CloseRequested => Some(AppEvent::CloseRequested),
            PlatformEvent::Minimized
            | PlatformEvent::BlinkTick
            | PlatformEvent::RedrawRequested => None,
        }
    }

    pub(crate) fn execute_commands(
        &mut self,
        commands: &mut Vec<SystemIoCommand>,
        system_actions: &mut Vec<SystemAction>,
        feedback: &mut Vec<AppEvent>,
    ) {
        for action in system_actions.drain(..) {
            match action {
                SystemAction::SetClipboardText(text) => {
                    if !self.clipboard.set_text(&text) {
                        feedback.push(AppEvent::SystemIoError(
                            "SystemClipboard::set_text failed".to_string(),
                        ));
                    }
                }
                SystemAction::RequestClipboardText => {
                    feedback.push(AppEvent::ClipboardText(self.clipboard.get_text()));
                }
                SystemAction::OpenExternal(_) => {}
            }
        }

        for cmd in commands.drain(..) {
            if let Err(err) = self.apply_single_command(cmd, feedback) {
                log_diagnostic_error(&err);
                feedback.push(AppEvent::SystemIoError(err));
            }
        }
    }

    fn apply_single_command(
        &mut self,
        cmd: SystemIoCommand,
        feedback: &mut Vec<AppEvent>,
    ) -> Result<(), String> {
        let hwnd = self
            .hwnd_raw
            .ok_or_else(|| "SystemIoCommand issued before window creation".to_string())?;

        match cmd {
            SystemIoCommand::SetTray(Some(spec)) => {
                if self.tray.is_none() {
                    self.tray = Some(
                        TrayIconHost::new(hwnd, DEFAULT_TRAY_UID).map_err(|e| e.to_string())?,
                    );
                }
                if let Some(host) = self.tray.as_mut() {
                    host.apply_spec(spec).map_err(|e| e.to_string())?;
                }
            }
            SystemIoCommand::SetTray(None) => {
                self.tray = None;
            }
            SystemIoCommand::RegisterHotkey(spec) => {
                let reg = self
                    .hotkeys
                    .get_or_insert_with(|| GlobalHotkeyRegistry::new(Some(hwnd)));
                reg.register(spec).map_err(|e| e.to_string())?;
            }
            SystemIoCommand::UnregisterHotkey(id) => {
                if let Some(reg) = self.hotkeys.as_mut() {
                    reg.unregister(id).map_err(|e| e.to_string())?;
                }
            }
            SystemIoCommand::ClearHotkeys => {
                if let Some(reg) = self.hotkeys.as_mut() {
                    reg.unregister_all();
                }
            }
            SystemIoCommand::SetFileDropEnabled(enabled) => {
                if enabled {
                    if self.drop_target.is_none() {
                        self.drop_target =
                            Some(WindowDropTarget::register(hwnd).map_err(|e| e.to_string())?);
                    }
                } else {
                    self.drop_target = None;
                }
            }
            SystemIoCommand::SaveWindowPlacement(path) => {
                let state = match capture_window_placement(hwnd) {
                    Ok(live) => {
                        self.last_known_placement = Some(live);
                        live
                    }
                    Err(e) => self
                        .last_known_placement
                        .ok_or_else(|| e.to_string())?,
                };
                save_placement_file(&path, &state).map_err(|e| e.to_string())?;
                feedback.push(AppEvent::PlacementSaved(state));
            }
            SystemIoCommand::RestoreWindowPlacement(path) => {
                let saved = load_placement_file(&path).map_err(|e| e.to_string())?;
                let applied = apply_window_placement(hwnd, &saved, self.min_logical_size)
                    .map_err(|e| e.to_string())?;
                self.last_known_placement = Some(applied);
                feedback.push(AppEvent::PlacementRestored(applied));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use prism_platform_win32::{HotkeyModifiers, RawWindowHandle};

    #[test]
    fn created_strips_raw_hwnd_and_stage2_events_translate_losslessly() {
        let created = PlatformEvent::Created {
            raw_handle: RawWindowHandle(0x1234_5678),
            physical_size: Size::new(PhysicalPx(1800.0), PhysicalPx(1200.0)),
            scale_factor: ScaleFactor::new(1.5),
        };
        assert_eq!(
            HostIoRuntime::translate_platform_event(&created, false),
            Some(AppEvent::WindowReady)
        );

        let hk = HotkeyEvent {
            id: 42,
            modifiers: HotkeyModifiers::CTRL | HotkeyModifiers::SHIFT,
            vk_code: 0x50,
        };
        assert_eq!(
            HostIoRuntime::translate_platform_event(&PlatformEvent::Hotkey(hk), false),
            Some(AppEvent::Hotkey(hk))
        );

        let theme = SystemThemeInfo {
            dark_mode: true,
            high_contrast: false,
        };
        assert_eq!(
            HostIoRuntime::translate_platform_event(
                &PlatformEvent::SystemThemeChanged(theme),
                false,
            ),
            Some(AppEvent::SystemThemeChanged(theme))
        );
    }
}
