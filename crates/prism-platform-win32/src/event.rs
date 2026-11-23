//! 平台无关标准化事件枚举：严禁向 L2/L3 暴露 HWND / WPARAM / LPARAM。

use crate::stage2_contract::{DropFilesEvent, HotkeyEvent, TrayEvent};
use crate::window::theme::SystemThemeInfo;
use bitflags::bitflags;
use prism_math::{LogicalPx, PhysicalPx, Point, Rect, ScaleFactor, Size};

/// 跨层传递的不透明原生窗口句柄（仅 L1 渲染层可解包，L2/L3 无法操作其内部）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RawWindowHandle(pub isize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorIcon {
    Default,
    Pointer,
    Text,
    Grab,
    ColResize,
    RowResize,
}

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    pub struct Modifiers: u8 {
        const CTRL  = 0b0001;
        const SHIFT = 0b0010;
        const ALT   = 0b0100;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyCode {
    Backspace,
    Delete,
    Enter,
    Escape,
    Tab,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    F12,
    CharA,
    CharC,
    CharV,
    CharX,
    CharZ,
    Other(u16),
}

impl KeyCode {
    /// Win32 空格虚拟键码（`VK_SPACE = 0x20`）
    pub const VK_SPACE: u16 = 0x20;

    /// 判断是否为空格键（无需扩展 `KeyCode` 变体，保持全工作区详尽 `match` 零破坏）
    #[inline]
    pub const fn is_space(self) -> bool {
        matches!(self, Self::Other(Self::VK_SPACE))
    }
}

#[derive(Debug, Clone)]
pub enum PlatformEvent {
    Created {
        raw_handle: RawWindowHandle,
        physical_size: Size<PhysicalPx>,
        scale_factor: ScaleFactor,
    },
    Resized {
        physical_size: Size<PhysicalPx>,
        scale_factor: ScaleFactor,
        is_maximized: bool,
    },
    Minimized,
    DpiChanged {
        scale_factor: ScaleFactor,
        physical_size: Size<PhysicalPx>,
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
    BlinkTick,
    UserWake,
    Tray {
        event: TrayEvent,
        screen_physical: Point<PhysicalPx>,
        screen_logical: Point<LogicalPx>,
    },
    Hotkey(HotkeyEvent),
    DropFiles(DropFilesEvent),
    SystemThemeChanged(SystemThemeInfo),
    RedrawRequested,
    CloseRequested,
}

/// 平台窗口事件别名（v0.4 契约公开导出）
pub type WindowEvent = PlatformEvent;

/// 每帧回调向平台层返回的调度指令与窗口几何热区配置
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameSchedule {
    /// 所有弹簧均已收敛：主循环调用 WaitMessage 挂起，静止 CPU = 0.0%
    SleepUntilEvent,
    /// 存在未收敛的弹簧动画或连续波形：按 VSync 节拍驱动下一帧
    ContinueAnimation,
    /// 退出主消息循环
    Exit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowCommand {
    Minimize,
    ToggleMaximize,
    Close,
    SetDarkTitlebarHint(bool),
    SetWin10CornerFallbackSimulation(bool),
    CancelIme,
}

/// 由上层声明式布局每帧同步给平台 Hit-Test 层的热区几何配置（逻辑像素）
#[derive(Debug, Clone, Default)]
pub struct HitTestRegions {
    /// 自定义无边框顶栏高度（默认 46px）
    pub caption_height: LogicalPx,
    /// 窗口边缘八向拖拽缩放热区厚度（默认 6px）
    pub resize_border: LogicalPx,
    /// 顶栏内部可点击的按钮区域（排除拖拽，保证按钮正常响应点击与悬停）
    pub caption_interactive_rects: Vec<Rect<LogicalPx>>,
    /// 局部鼠标穿透镂空区域列表（命中后返回 HTTRANSPARENT 并穿透点击桌面后方窗口）
    pub passthrough_rects: Vec<Rect<LogicalPx>>,
}
