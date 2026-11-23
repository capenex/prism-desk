//! 声明式全局/局部快捷键路由表（`KeyChord` / `ShortcutKey` / `ShortcutTable<A>`）
//!
//! 统一归一化 `KeyCode::CharA..Z` 与 `KeyCode::Other(vk)`，并提供输入框聚焦保护守卫。

use prism_platform_win32::{KeyCode, Modifiers};
use std::fmt;

/// 归一化后的快捷键主键枚举（覆盖字母、数字、功能键与导航键）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShortcutKey {
    A, B, C, D, E, F, G, H, I, J, K, L, M,
    N, O, P, Q, R, S, T, U, V, W, X, Y, Z,
    Digit0, Digit1, Digit2, Digit3, Digit4,
    Digit5, Digit6, Digit7, Digit8, Digit9,
    F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12,
    Enter, Escape, Tab, Space, Backspace, Delete,
    Up, Down, Left, Right, Home, End, PageUp, PageDown,
    Other(u16),
}

impl ShortcutKey {
    /// 将平台层 `KeyCode` 归一化为 `ShortcutKey`（`CharA..Z` 与 `Other(0x41..=0x5A)` 等价映射）
    pub const fn from_key_code(key: KeyCode) -> Self {
        match key {
            KeyCode::Backspace => Self::Backspace, KeyCode::Delete => Self::Delete,
            KeyCode::Enter => Self::Enter, KeyCode::Escape => Self::Escape,
            KeyCode::Tab => Self::Tab, KeyCode::Left => Self::Left,
            KeyCode::Right => Self::Right, KeyCode::Up => Self::Up,
            KeyCode::Down => Self::Down, KeyCode::Home => Self::Home,
            KeyCode::End => Self::End, KeyCode::PageUp => Self::PageUp,
            KeyCode::PageDown => Self::PageDown, KeyCode::F12 => Self::F12,
            KeyCode::CharA => Self::A, KeyCode::CharC => Self::C,
            KeyCode::CharV => Self::V, KeyCode::CharX => Self::X,
            KeyCode::CharZ => Self::Z, KeyCode::Other(vk) => Self::from_vk(vk),
        }
    }

    /// 将 Win32 虚拟键码映射为 `ShortcutKey`
    pub const fn from_vk(vk: u16) -> Self {
        match vk {
            0x08 => Self::Backspace, 0x09 => Self::Tab, 0x0D => Self::Enter,
            0x1B => Self::Escape, 0x20 => Self::Space, 0x21 => Self::PageUp,
            0x22 => Self::PageDown, 0x23 => Self::End, 0x24 => Self::Home,
            0x25 => Self::Left, 0x26 => Self::Up, 0x27 => Self::Right,
            0x28 => Self::Down, 0x2E => Self::Delete,
            0x30 => Self::Digit0, 0x31 => Self::Digit1, 0x32 => Self::Digit2,
            0x33 => Self::Digit3, 0x34 => Self::Digit4, 0x35 => Self::Digit5,
            0x36 => Self::Digit6, 0x37 => Self::Digit7, 0x38 => Self::Digit8,
            0x39 => Self::Digit9,
            0x41 => Self::A, 0x42 => Self::B, 0x43 => Self::C, 0x44 => Self::D,
            0x45 => Self::E, 0x46 => Self::F, 0x47 => Self::G, 0x48 => Self::H,
            0x49 => Self::I, 0x4A => Self::J, 0x4B => Self::K, 0x4C => Self::L,
            0x4D => Self::M, 0x4E => Self::N, 0x4F => Self::O, 0x50 => Self::P,
            0x51 => Self::Q, 0x52 => Self::R, 0x53 => Self::S, 0x54 => Self::T,
            0x55 => Self::U, 0x56 => Self::V, 0x57 => Self::W, 0x58 => Self::X,
            0x59 => Self::Y, 0x5A => Self::Z,
            0x70 => Self::F1, 0x71 => Self::F2, 0x72 => Self::F3, 0x73 => Self::F4,
            0x74 => Self::F5, 0x75 => Self::F6, 0x76 => Self::F7, 0x77 => Self::F8,
            0x78 => Self::F9, 0x79 => Self::F10, 0x7A => Self::F11, 0x7B => Self::F12,
            other => Self::Other(other),
        }
    }

    /// 是否为 `Escape` 或 `F1..=F12`（即使输入框聚焦也可安全触发的命令键）
    #[inline]
    pub const fn is_function_or_escape(self) -> bool {
        matches!(
            self,
            Self::Escape
                | Self::F1 | Self::F2 | Self::F3 | Self::F4 | Self::F5 | Self::F6
                | Self::F7 | Self::F8 | Self::F9 | Self::F10 | Self::F11 | Self::F12
        )
    }

    /// 人类可读的按键标签文本（用于菜单徽章与快捷键提示卡）
    pub fn label(self) -> String {
        match self {
            Self::A => "A", Self::B => "B", Self::C => "C", Self::D => "D",
            Self::E => "E", Self::F => "F", Self::G => "G", Self::H => "H",
            Self::I => "I", Self::J => "J", Self::K => "K", Self::L => "L",
            Self::M => "M", Self::N => "N", Self::O => "O", Self::P => "P",
            Self::Q => "Q", Self::R => "R", Self::S => "S", Self::T => "T",
            Self::U => "U", Self::V => "V", Self::W => "W", Self::X => "X",
            Self::Y => "Y", Self::Z => "Z",
            Self::Digit0 => "0", Self::Digit1 => "1", Self::Digit2 => "2",
            Self::Digit3 => "3", Self::Digit4 => "4", Self::Digit5 => "5",
            Self::Digit6 => "6", Self::Digit7 => "7", Self::Digit8 => "8",
            Self::Digit9 => "9",
            Self::F1 => "F1", Self::F2 => "F2", Self::F3 => "F3", Self::F4 => "F4",
            Self::F5 => "F5", Self::F6 => "F6", Self::F7 => "F7", Self::F8 => "F8",
            Self::F9 => "F9", Self::F10 => "F10", Self::F11 => "F11", Self::F12 => "F12",
            Self::Enter => "Enter", Self::Escape => "Esc", Self::Tab => "Tab",
            Self::Space => "Space", Self::Backspace => "Backspace", Self::Delete => "Del",
            Self::Up => "Up", Self::Down => "Down", Self::Left => "Left",
            Self::Right => "Right", Self::Home => "Home", Self::End => "End",
            Self::PageUp => "PgUp", Self::PageDown => "PgDn",
            Self::Other(vk) => return format!("VK(0x{vk:02X})"),
        }
        .to_string()
    }
}

/// 修饰键 + 主键组合弦（例如 `Ctrl+S`、`Ctrl+Shift+P`、`Alt+Left`）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyChord {
    pub modifiers: Modifiers,
    pub key: ShortcutKey,
}

impl KeyChord {
    pub const fn new(modifiers: Modifiers, key: ShortcutKey) -> Self { Self { modifiers, key } }
    pub const fn bare(key: ShortcutKey) -> Self { Self::new(Modifiers::empty(), key) }
    pub const fn ctrl(key: ShortcutKey) -> Self { Self::new(Modifiers::CTRL, key) }
    pub const fn shift(key: ShortcutKey) -> Self { Self::new(Modifiers::SHIFT, key) }
    pub const fn alt(key: ShortcutKey) -> Self { Self::new(Modifiers::ALT, key) }
    pub const fn ctrl_shift(key: ShortcutKey) -> Self {
        Self::new(Modifiers::CTRL.union(Modifiers::SHIFT), key)
    }
    pub const fn ctrl_alt(key: ShortcutKey) -> Self {
        Self::new(Modifiers::CTRL.union(Modifiers::ALT), key)
    }

    #[inline]
    pub fn matches(&self, key: KeyCode, modifiers: Modifiers) -> bool {
        self.modifiers == modifiers && self.key == ShortcutKey::from_key_code(key)
    }

    /// 输入框聚焦时是否允许触发（放行 Ctrl/Alt 组合弦与 Escape/F1..F12，拦截裸字符键）
    #[inline]
    pub const fn allowed_when_text_focused(&self) -> bool {
        self.modifiers.contains(Modifiers::CTRL)
            || self.modifiers.contains(Modifiers::ALT)
            || self.key.is_function_or_escape()
    }

    /// 格式化人类可读组合键徽章文本（如 `"Ctrl+Shift+P"`、`"Shift+Tab"`）
    pub fn label(&self) -> String {
        let mut parts: Vec<String> = Vec::with_capacity(4);
        if self.modifiers.contains(Modifiers::CTRL) { parts.push("Ctrl".into()); }
        if self.modifiers.contains(Modifiers::ALT) { parts.push("Alt".into()); }
        if self.modifiers.contains(Modifiers::SHIFT) { parts.push("Shift".into()); }
        parts.push(self.key.label());
        parts.join("+")
    }
}

impl fmt::Display for KeyChord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(&self.label()) }
}

/// 单条快捷键绑定记录
#[derive(Debug, Clone)]
pub struct ShortcutBinding<A> {
    pub chord: KeyChord,
    pub action: A,
}

/// 泛型声明式快捷键路由表
#[derive(Debug, Clone)]
pub struct ShortcutTable<A> {
    bindings: Vec<ShortcutBinding<A>>,
}

impl<A> Default for ShortcutTable<A> {
    fn default() -> Self { Self::new() }
}

impl<A> ShortcutTable<A> {
    pub fn new() -> Self { Self { bindings: Vec::new() } }

    /// 注册或覆盖一条快捷键绑定（相同组合弦后者覆盖前者）
    pub fn bind(&mut self, chord: KeyChord, action: A) -> &mut Self {
        if let Some(existing) = self.bindings.iter_mut().find(|b| b.chord == chord) {
            existing.action = action;
        } else {
            self.bindings.push(ShortcutBinding { chord, action });
        }
        self
    }

    pub fn with(mut self, chord: KeyChord, action: A) -> Self { self.bind(chord, action); self }
    pub fn bindings(&self) -> &[ShortcutBinding<A>] { &self.bindings }

    pub fn resolve(&self, key: KeyCode, modifiers: Modifiers) -> Option<&A> {
        self.bindings.iter().find(|b| b.chord.matches(key, modifiers)).map(|b| &b.action)
    }

    /// 带 `TextInput` 聚焦守卫的快捷键路由：输入框聚焦时忽略裸键/Shift+字母，仍放行 Ctrl/Alt/Esc/F 键
    pub fn resolve_respecting_text_focus(
        &self,
        key: KeyCode,
        modifiers: Modifiers,
        text_input_focused: bool,
    ) -> Option<&A> {
        self.bindings
            .iter()
            .find(|b| {
                b.chord.matches(key, modifiers)
                    && (!text_input_focused || b.chord.allowed_when_text_focused())
            })
            .map(|b| &b.action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Cmd { Save, Palette, Close, PlayPause, Back, Undo }

    #[test]
    fn matches_char_variants_and_other_vk_equivalently() {
        let table = ShortcutTable::new()
            .with(KeyChord::ctrl(ShortcutKey::S), Cmd::Save)
            .with(KeyChord::ctrl_shift(ShortcutKey::P), Cmd::Palette)
            .with(KeyChord::ctrl(ShortcutKey::Z), Cmd::Undo)
            .with(KeyChord::alt(ShortcutKey::Left), Cmd::Back)
            .with(KeyChord::bare(ShortcutKey::Space), Cmd::PlayPause)
            .with(KeyChord::bare(ShortcutKey::Escape), Cmd::Close);

        assert_eq!(table.resolve(KeyCode::Other(0x53), Modifiers::CTRL), Some(&Cmd::Save));
        assert_eq!(table.resolve(KeyCode::Other(0x50), Modifiers::CTRL | Modifiers::SHIFT), Some(&Cmd::Palette));
        assert_eq!(table.resolve(KeyCode::CharZ, Modifiers::CTRL), Some(&Cmd::Undo));
        assert_eq!(table.resolve(KeyCode::Other(0x5A), Modifiers::CTRL), Some(&Cmd::Undo));
        assert_eq!(table.resolve(KeyCode::Left, Modifiers::ALT), Some(&Cmd::Back));
        assert_eq!(table.resolve(KeyCode::Other(0x20), Modifiers::empty()), Some(&Cmd::PlayPause));
        assert_eq!(KeyChord::ctrl_shift(ShortcutKey::P).label(), "Ctrl+Shift+P");
        assert_eq!(KeyChord::shift(ShortcutKey::Tab).label(), "Shift+Tab");
    }

    #[test]
    fn text_focus_guard_blocks_bare_keys_but_allows_ctrl_and_escape() {
        let table = ShortcutTable::new()
            .with(KeyChord::bare(ShortcutKey::J), Cmd::PlayPause)
            .with(KeyChord::bare(ShortcutKey::Space), Cmd::PlayPause)
            .with(KeyChord::ctrl(ShortcutKey::S), Cmd::Save)
            .with(KeyChord::bare(ShortcutKey::Escape), Cmd::Close);

        assert_eq!(table.resolve_respecting_text_focus(KeyCode::Other(0x4A), Modifiers::empty(), false), Some(&Cmd::PlayPause));
        assert_eq!(table.resolve_respecting_text_focus(KeyCode::Other(0x4A), Modifiers::empty(), true), None);
        assert_eq!(table.resolve_respecting_text_focus(KeyCode::Other(0x20), Modifiers::empty(), true), None);
        assert_eq!(table.resolve_respecting_text_focus(KeyCode::Other(0x53), Modifiers::CTRL, true), Some(&Cmd::Save));
        assert_eq!(table.resolve_respecting_text_focus(KeyCode::Escape, Modifiers::empty(), true), Some(&Cmd::Close));
    }
}
