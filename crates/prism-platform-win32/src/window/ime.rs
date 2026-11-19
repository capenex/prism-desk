//! 窗口级 `WM_CHAR` UTF-16 代理对解码与 `WM_IME_*` 组合事件桥接。
//! 仅单向依赖 `crate::event` 与 `crate::ime`，零兄弟模块依赖。

use crate::event::{KeyCode, Modifiers, PlatformEvent};
use crate::ime::{handle_ime_composition, set_ime_cursor_area};
use prism_math::{LogicalPx, Rect, ScaleFactor};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F12, VK_HOME,
    VK_LEFT, VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_TAB, VK_UP,
};

/// 读取当前修饰键（Ctrl / Shift / Alt）实时按下状态。
pub(crate) fn current_modifiers() -> Modifiers {
    let mut m = Modifiers::empty();
    unsafe {
        if (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0 {
            m |= Modifiers::CTRL;
        }
        if (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0 {
            m |= Modifiers::SHIFT;
        }
        if (GetKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0 {
            m |= Modifiers::ALT;
        }
    }
    m
}

/// 将 Win32 虚拟键码映射为平台无关 `KeyCode`。
pub(crate) fn translate_vk(vk: u16) -> KeyCode {
    match vk {
        x if x == VK_BACK.0 => KeyCode::Backspace,
        x if x == VK_DELETE.0 => KeyCode::Delete,
        x if x == VK_RETURN.0 => KeyCode::Enter,
        x if x == VK_ESCAPE.0 => KeyCode::Escape,
        x if x == VK_TAB.0 => KeyCode::Tab,
        x if x == VK_LEFT.0 => KeyCode::Left,
        x if x == VK_RIGHT.0 => KeyCode::Right,
        x if x == VK_UP.0 => KeyCode::Up,
        x if x == VK_DOWN.0 => KeyCode::Down,
        x if x == VK_HOME.0 => KeyCode::Home,
        x if x == VK_END.0 => KeyCode::End,
        x if x == VK_PRIOR.0 => KeyCode::PageUp,
        x if x == VK_NEXT.0 => KeyCode::PageDown,
        x if x == VK_F12.0 => KeyCode::F12,
        0x41 => KeyCode::CharA,
        0x43 => KeyCode::CharC,
        0x56 => KeyCode::CharV,
        0x58 => KeyCode::CharX,
        0x5A => KeyCode::CharZ,
        other => KeyCode::Other(other),
    }
}

/// 解码单个 `WM_CHAR` UTF-16 码元（完整支持 Emoji / CJK 扩展汉字代理对），过滤控制字符。
pub(crate) fn decode_wm_char(
    code_unit: u16,
    pending_high_surrogate: &mut Option<u16>,
) -> Option<char> {
    if (0xD800..=0xDBFF).contains(&code_unit) {
        *pending_high_surrogate = Some(code_unit);
        return None;
    }
    if (0xDC00..=0xDFFF).contains(&code_unit) {
        if let Some(high) = pending_high_surrogate.take() {
            if let Some(Ok(ch)) = char::decode_utf16([high, code_unit]).next() {
                if !ch.is_control() {
                    return Some(ch);
                }
            }
        }
        return None;
    }
    *pending_high_surrogate = None;
    char::from_u32(code_unit as u32).filter(|ch| !ch.is_control())
}

/// 将输入法光标/候选框同步到当前激活输入框逻辑矩形。
#[inline]
pub(crate) fn sync_ime_caret(hwnd: HWND, caret: Rect<LogicalPx>, scale: ScaleFactor) {
    set_ime_cursor_area(hwnd, caret, scale);
}

/// 拉取 `WM_IME_COMPOSITION` 上屏串与预编辑串，转为标准化 `PlatformEvent` 列表。
/// 返回 `true` 表示事件已消费，无需透传 `DefWindowProcW`。
pub(crate) fn collect_ime_composition_events(
    hwnd: HWND,
    flags: u32,
    out: &mut Vec<PlatformEvent>,
) -> bool {
    let upd = handle_ime_composition(hwnd, flags);
    let mut handled = false;
    if let Some(committed) = upd.committed {
        out.push(PlatformEvent::ImeCommit(committed));
        handled = true;
    }
    if let Some((preedit, cursor_utf16)) = upd.preedit {
        out.push(PlatformEvent::ImePreedit {
            text: preedit,
            cursor_utf16,
        });
        handled = true;
    }
    handled
}
