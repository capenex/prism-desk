//! Stage 2 (v0.3) 平台无关系统 I/O 纯数据契约。
//! 严禁在本模块引入 `windows` crate 或任何 `HWND` / `HICON` / `HGLOBAL` 原生句柄。

use bitflags::bitflags;
use prism_math::{LogicalPx, Point};
use std::path::PathBuf;

/// 系统托盘图标与右键菜单声明式描述
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TrayIconSpec {
    pub tooltip: String,
    pub icon_rgba: Option<Vec<u8>>,
    pub icon_width: u32,
    pub icon_height: u32,
    pub menu: Vec<TrayMenuItem>,
    pub visible: bool,
}

/// 托盘上下文菜单项
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayMenuItem {
    Action {
        id: u32,
        label: String,
        enabled: bool,
        checked: bool,
    },
    Separator,
}

/// 托盘交互事件
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    LeftClick,
    DoubleClick,
    RightClick,
    MenuSelected { id: u32 },
}

bitflags! {
    /// 全局热键修饰键位掩码（与 Win32 MOD_* 对齐但不暴露 Win32 类型）
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
    pub struct HotkeyModifiers: u32 {
        const ALT       = 0x0001;
        const CTRL      = 0x0002;
        const SHIFT     = 0x0004;
        const WIN       = 0x0008;
        const NO_REPEAT = 0x4000;
    }
}

/// 全局热键注册规格
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GlobalHotkeySpec {
    pub id: u32,
    pub modifiers: HotkeyModifiers,
    pub vk_code: u16,
}

/// 全局热键触发事件
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HotkeyEvent {
    pub id: u32,
    pub modifiers: HotkeyModifiers,
    pub vk_code: u16,
}

/// 跨层剪贴板标准载荷（文本 / 文件列表 / RGBA 位图）
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ClipboardPayload {
    #[default]
    Empty,
    Text(String),
    FileList(Vec<PathBuf>),
    ImageRgba {
        width: u32,
        height: u32,
        pixels: Vec<u8>,
    },
}

/// 外部文件拖拽投放事件（逻辑坐标 + 规范化路径列表）
#[derive(Debug, Clone, PartialEq)]
pub struct DropFilesEvent {
    pub position: Point<LogicalPx>,
    pub paths: Vec<PathBuf>,
}

/// 窗口位置与最大化持久化状态（严禁含 HWND）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WindowPlacementState {
    pub normal_x: i32,
    pub normal_y: i32,
    pub normal_width: i32,
    pub normal_height: i32,
    pub is_maximized: bool,
    pub dpi: u32,
}
