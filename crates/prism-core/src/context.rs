//! 扁平状态池（替代 Rc<RefCell> 树）与二阶弹簧、输入框、虚拟列表持久化状态管理

use crate::theme::{ThemeId, ThemePalette};
use crate::virtual_list_index::VariableHeightIndex;
use prism_math::{LogicalPx, PhysicalPx, Point, ScaleFactor, Spring, SpringConfig};
use prism_renderer_d3d11::RichTextSpan;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WidgetId(pub u64);

impl WidgetId {
    pub fn from_label(label: &str) -> Self {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        label.hash(&mut h);
        Self(h.finish())
    }

    pub const fn raw(id: u64) -> Self {
        Self(id)
    }
}

#[derive(Debug, Clone)]
pub struct TextInputState {
    pub text: String,
    pub cursor_chars: usize,
    pub selection_anchor: Option<usize>,
    pub preedit_text: String,
    pub preedit_cursor_utf16: usize,
    pub scroll_x: f32,
    pub scroll_y: f32,
    pub multiline: bool,
    pub preferred_caret_x: Option<f32>,
    pub(crate) caret_scroll_dirty: bool,
    pub blink_visible: bool,
    pub undo_stack: Vec<String>,
}

impl TextInputState {
    pub fn new(initial: &str) -> Self {
        let count = initial.chars().count();
        Self {
            text: initial.to_string(),
            cursor_chars: count,
            selection_anchor: None,
            preedit_text: String::new(),
            preedit_cursor_utf16: 0,
            scroll_x: 0.0,
            scroll_y: 0.0,
            multiline: false,
            preferred_caret_x: None,
            caret_scroll_dirty: true,
            blink_visible: true,
            undo_stack: Vec::with_capacity(16),
        }
    }

    pub fn char_len(&self) -> usize {
        self.text.chars().count()
    }

    pub fn clamp_invariants(&mut self) {
        let len = self.char_len();
        if self.cursor_chars > len {
            self.cursor_chars = len;
        }
        if let Some(a) = self.selection_anchor {
            if a > len {
                self.selection_anchor = Some(len);
            }
        }
    }

    pub fn selected_range(&self) -> Option<(usize, usize)> {
        let anchor = self.selection_anchor?;
        let len = self.char_len();
        let a = anchor.min(len);
        let c = self.cursor_chars.min(len);
        if a == c {
            None
        } else {
            Some((a.min(c), a.max(c)))
        }
    }

    pub fn selected_text(&self) -> Option<String> {
        let (start, end) = self.selected_range()?;
        Some(self.text.chars().skip(start).take(end - start).collect())
    }

    pub fn push_undo(&mut self) {
        if self.undo_stack.last().map(|s| s.as_str()) != Some(self.text.as_str()) {
            if self.undo_stack.len() >= 32 {
                self.undo_stack.remove(0);
            }
            self.undo_stack.push(self.text.clone());
        }
    }

    pub fn delete_selection(&mut self) -> bool {
        self.clamp_invariants();
        if let Some((start, end)) = self.selected_range() {
            self.push_undo();
            let b0 = char_to_byte_idx(&self.text, start);
            let b1 = char_to_byte_idx(&self.text, end).max(b0);
            self.text.replace_range(b0..b1, "");
            self.cursor_chars = start;
            self.selection_anchor = None;
            self.preferred_caret_x = None;
            self.caret_scroll_dirty = true;
            true
        } else {
            false
        }
    }

    pub fn insert_str(&mut self, s: &str) {
        self.clamp_invariants();
        let clean: String = if self.multiline {
            normalize_multiline_newlines(s)
        } else {
            s.chars().filter(|&c| c != '\r' && c != '\n').collect()
        };
        if clean.is_empty() {
            return;
        }
        if !self.delete_selection() {
            self.push_undo();
        }
        let byte_idx = char_to_byte_idx(&self.text, self.cursor_chars);
        self.text.insert_str(byte_idx, &clean);
        self.cursor_chars += clean.chars().count();
        self.selection_anchor = None;
        self.preferred_caret_x = None;
        self.caret_scroll_dirty = true;
        self.blink_visible = true;
    }

    pub fn backspace(&mut self) {
        self.clamp_invariants();
        if self.delete_selection() {
            self.blink_visible = true;
            return;
        }
        if self.cursor_chars > 0 {
            self.push_undo();
            let b1 = char_to_byte_idx(&self.text, self.cursor_chars);
            let b0 = char_to_byte_idx(&self.text, self.cursor_chars - 1).min(b1);
            self.text.replace_range(b0..b1, "");
            self.cursor_chars -= 1;
            self.preferred_caret_x = None;
            self.caret_scroll_dirty = true;
            self.blink_visible = true;
        }
    }

    pub fn delete_forward(&mut self) {
        self.clamp_invariants();
        if self.delete_selection() {
            self.blink_visible = true;
            return;
        }
        let len = self.char_len();
        if self.cursor_chars < len {
            self.push_undo();
            let b0 = char_to_byte_idx(&self.text, self.cursor_chars);
            let b1 = char_to_byte_idx(&self.text, self.cursor_chars + 1).max(b0);
            self.text.replace_range(b0..b1, "");
            self.preferred_caret_x = None;
            self.caret_scroll_dirty = true;
            self.blink_visible = true;
        }
    }

    pub fn undo(&mut self) {
        if let Some(prev) = self.undo_stack.pop() {
            self.text = prev;
            self.cursor_chars = self.char_len();
            self.selection_anchor = None;
            self.preferred_caret_x = None;
            self.caret_scroll_dirty = true;
            self.blink_visible = true;
        }
    }
}

fn normalize_multiline_newlines(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push('\n');
        } else {
            out.push(c);
        }
    }
    out
}

/// 只读正文 / 代码块划词选中状态（与 `Text::selectable(WidgetId)` 绑定）
#[derive(Debug, Clone, Default)]
pub struct TextSelectionState {
    pub anchor_chars: usize,
    pub focus_chars: usize,
    pub text_snapshot: String,
    pub(crate) spans_snapshot: Option<Vec<RichTextSpan>>,
}

impl TextSelectionState {
    pub fn clamp_invariants(&mut self) {
        let len = self.text_snapshot.chars().count();
        if self.anchor_chars > len {
            self.anchor_chars = len;
        }
        if self.focus_chars > len {
            self.focus_chars = len;
        }
    }

    pub fn selected_range(&self) -> Option<(usize, usize)> {
        let len = self.text_snapshot.chars().count();
        let a = self.anchor_chars.min(len);
        let f = self.focus_chars.min(len);
        if a == f {
            None
        } else {
            Some((a.min(f), a.max(f)))
        }
    }

    pub fn selected_text(&self) -> Option<String> {
        let (start, end) = self.selected_range()?;
        Some(
            self.text_snapshot
                .chars()
                .skip(start)
                .take(end - start)
                .collect(),
        )
    }

    pub fn clear(&mut self) {
        self.focus_chars = self.anchor_chars;
    }
}

pub fn char_to_byte_idx(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(i, _)| i)
        .unwrap_or(s.len())
}

#[derive(Debug, Clone)]
pub struct VirtualListState {
    pub scroll_spring: Spring,
    pub dragging_thumb: bool,
    pub drag_grab_offset_y: f32,
    pub height_index: VariableHeightIndex,
    pub last_total_height: Option<f32>,
    pub last_step_height: f32,
}

impl Default for VirtualListState {
    fn default() -> Self {
        Self {
            scroll_spring: Spring::with_config(
                0.0,
                SpringConfig {
                    mass: 1.0,
                    stiffness: 420.0,
                    damping: 40.0,
                    rest_displacement: 0.25,
                    rest_velocity: 1.0,
                },
            ),
            dragging_thumb: false,
            drag_grab_offset_y: 0.0,
            height_index: VariableHeightIndex::default(),
            last_total_height: None,
            last_step_height: 0.0,
        }
    }
}

impl VirtualListState {
    /// 主动失效不定高行高缓存（列表数据源大幅切换或字号缩放时调用）
    pub fn invalidate_heights(&mut self) {
        self.height_index.invalidate_heights();
        self.last_total_height = None;
    }

    /// 返回当前已知的精确累计总高度（优先使用不定高索引，否则回退至最近布局快照）
    pub fn total_height_px(&mut self) -> f32 {
        if !self.height_index.is_empty() {
            self.height_index.total_height_px()
        } else {
            self.last_total_height.unwrap_or(0.0)
        }
    }
}

pub struct UiContext {
    pub active_theme_id: ThemeId,
    pub frost_palette: ThemePalette,
    pub ink_palette: ThemePalette,
    pub theme_mix_spring: Spring,

    pub springs: HashMap<WidgetId, Spring>,
    pub text_inputs: HashMap<WidgetId, TextInputState>,
    pub text_selections: HashMap<WidgetId, TextSelectionState>,
    pub virtual_lists: HashMap<WidgetId, VirtualListState>,

    pub focused_widget: Option<WidgetId>,
    /// 当前焦点是否由键盘导航（`Tab` / `Shift+Tab`）触发，用于控制可见键盘焦点环显示
    pub focus_via_keyboard: bool,
    /// 待同步到平台层的强制取消 IME 组合标记（支持业务侧编程切换焦点后主动撤销挂起预编辑）
    pub pending_cancel_ime: bool,
    pub hovered_widget: Option<WidgetId>,
    pub captured_widget: Option<WidgetId>,
    pub pointer_pos: Option<Point<LogicalPx>>,
    pub scale_factor: ScaleFactor,
    pub inspector_open: bool,
    pub win10_corner_simulation: bool,
}

impl Default for UiContext {
    fn default() -> Self {
        Self::new(ThemeId::NordicFrost)
    }
}

impl UiContext {
    pub fn new(initial_theme: ThemeId) -> Self {
        let init_mix = if initial_theme == ThemeId::InkNight {
            1.0
        } else {
            0.0
        };
        Self {
            active_theme_id: initial_theme,
            frost_palette: ThemePalette::nordic_frost(),
            ink_palette: ThemePalette::ink_night(),
            theme_mix_spring: Spring::with_config(init_mix, SpringConfig::PANEL_TRANSITION),
            springs: HashMap::with_capacity(64),
            text_inputs: HashMap::with_capacity(8),
            text_selections: HashMap::with_capacity(8),
            virtual_lists: HashMap::with_capacity(4),
            focused_widget: None,
            focus_via_keyboard: false,
            pending_cancel_ime: false,
            hovered_widget: None,
            captured_widget: None,
            pointer_pos: None,
            scale_factor: ScaleFactor::new(1.0),
            inspector_open: false,
            win10_corner_simulation: false,
        }
    }

    /// 返回当前指针的实时物理像素坐标（始终跟随当前窗口真实 DPI，避免首帧未触发 Resized 时坐标按 1.0 缩放偏移）
    pub fn pointer_pos_physical(&self) -> Option<Point<PhysicalPx>> {
        self.pointer_pos.map(|pt| pt.to_physical(self.scale_factor))
    }

    pub fn is_focused(&self, id: WidgetId) -> bool {
        self.focused_widget == Some(id)
    }

    pub fn is_hovered(&self, id: WidgetId) -> bool {
        self.hovered_widget == Some(id)
    }

    pub fn is_captured(&self, id: WidgetId) -> bool {
        self.captured_widget == Some(id)
    }

    /// 判断当前焦点是否正位于任意 `TextInput` 内（配合 `ShortcutTable::resolve_respecting_text_focus` 使用）
    pub fn is_text_input_focused(&self) -> bool {
        self.focused_widget
            .is_some_and(|id| self.text_inputs.contains_key(&id))
    }

    /// 清理指定输入框残留的 IME 预编辑串与光标偏移；若原本存在预编辑内容返回 `true`
    pub fn clear_ime_preedit_for(&mut self, id: WidgetId) -> bool {
        if let Some(input) = self.text_inputs.get_mut(&id) {
            let had_preedit = !input.preedit_text.is_empty() || input.preedit_cursor_utf16 != 0;
            input.preedit_text.clear();
            input.preedit_cursor_utf16 = 0;
            return had_preedit;
        }
        false
    }

    /// 请求本帧向 Win32 平台层下发 `WindowCommand::CancelIme`
    pub fn request_cancel_ime(&mut self) {
        self.pending_cancel_ime = true;
    }

    /// 消费并重置待下发的 `CancelIme` 标记
    pub fn take_pending_cancel_ime(&mut self) -> bool {
        std::mem::replace(&mut self.pending_cancel_ime, false)
    }

    pub fn palette(&self) -> ThemePalette {
        ThemePalette::lerp_linear(
            &self.frost_palette,
            &self.ink_palette,
            self.theme_mix_spring.position,
        )
    }

    pub fn set_theme(&mut self, theme: ThemeId) {
        self.active_theme_id = theme;
        self.theme_mix_spring
            .set_target(if theme == ThemeId::InkNight { 1.0 } else { 0.0 });
    }

    pub fn toggle_theme(&mut self) -> ThemeId {
        let next = self.active_theme_id.toggle();
        self.set_theme(next);
        next
    }

    pub fn use_spring(&mut self, id: WidgetId, initial: f32, config: SpringConfig) -> &mut Spring {
        self.springs
            .entry(id)
            .or_insert_with(|| Spring::with_config(initial, config))
    }

    pub fn spring_value(&mut self, id: WidgetId, target: f32, config: SpringConfig) -> f32 {
        let s = self
            .springs
            .entry(id)
            .or_insert_with(|| Spring::with_config(target, config));
        s.set_target(target);
        s.position
    }

    pub fn text_input(&mut self, id: WidgetId, default_text: &str) -> &mut TextInputState {
        self.text_inputs
            .entry(id)
            .or_insert_with(|| TextInputState::new(default_text))
    }

    pub fn text_selection(&mut self, id: WidgetId) -> &mut TextSelectionState {
        self.text_selections.entry(id).or_default()
    }

    pub fn virtual_list(&mut self, id: WidgetId) -> &mut VirtualListState {
        self.virtual_lists.entry(id).or_default()
    }

    /// 推进全部活跃弹簧，返回是否仍有动画未收敛（false -> 主线程进入 WaitMessage 0% CPU 休眠）
    pub fn advance_animations(&mut self, dt_secs: f32) -> bool {
        let mut active = self.theme_mix_spring.advance(dt_secs);
        for s in self.springs.values_mut() {
            if s.advance(dt_secs) {
                active = true;
            }
        }
        for vl in self.virtual_lists.values_mut() {
            if vl.scroll_spring.advance(dt_secs) {
                active = true;
            }
        }
        active
    }

    pub fn has_active_animations(&self) -> bool {
        if !self.theme_mix_spring.is_settled() {
            return true;
        }
        if self.springs.values().any(|s| !s.is_settled()) {
            return true;
        }
        self.virtual_lists
            .values()
            .any(|v| !v.scroll_spring.is_settled())
    }
}
