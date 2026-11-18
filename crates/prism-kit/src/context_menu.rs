//! GPU 无状态右键 / 托盘弹出菜单配方（铁律 2：Div + Text 拼装）
//!
//! - `MenuEntry`：普通项（快捷键副标题 / 禁用态）与分割线；
//! - `MenuNav`：键盘上下高亮（跳过分割线与禁用项、首尾循环）与回车激活；
//! - `place_menu`：右/下溢出时翻转到点击点左/上方，最终钳制进视口；
//! - `context_menu_view`：输出视口级叠加层，可点击项通过 `on_click` 回报 `action_tag`。

use prism_core::{overlay_at, Align, BoxStyle, Div, Justify, Text, ThemePalette, WidgetId};
use prism_math::{LogicalPx, Point, Size};

pub const ITEM_HEIGHT: f32 = 28.0;
pub const SEPARATOR_HEIGHT: f32 = 9.0;
pub const MENU_PADDING: f32 = 4.0;
pub const MIN_WIDTH: f32 = 168.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuEntry {
    Item {
        label: String,
        shortcut: Option<String>,
        action_tag: u32,
        disabled: bool,
    },
    Separator,
}

impl MenuEntry {
    pub fn item(label: impl Into<String>, action_tag: u32) -> Self {
        Self::Item {
            label: label.into(),
            shortcut: None,
            action_tag,
            disabled: false,
        }
    }

    pub fn shortcut(mut self, s: impl Into<String>) -> Self {
        if let Self::Item { shortcut, .. } = &mut self {
            *shortcut = Some(s.into());
        }
        self
    }

    pub fn disabled(mut self, v: bool) -> Self {
        if let Self::Item { disabled, .. } = &mut self {
            *disabled = v;
        }
        self
    }

    pub fn is_selectable(&self) -> bool {
        matches!(
            self,
            Self::Item {
                disabled: false,
                ..
            }
        )
    }

    fn height(&self) -> f32 {
        match self {
            Self::Item { .. } => ITEM_HEIGHT,
            Self::Separator => SEPARATOR_HEIGHT,
        }
    }
}

/// 键盘导航高亮状态（纯数据）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MenuNav {
    pub highlighted: Option<usize>,
}

impl MenuNav {
    fn step(&mut self, entries: &[MenuEntry], forward: bool) {
        let n = entries.len();
        if n == 0 {
            self.highlighted = None;
            return;
        }
        let start = match (self.highlighted, forward) {
            (Some(i), _) => i,
            (None, true) => n - 1,
            (None, false) => 0,
        };
        for k in 1..=n {
            let i = if forward {
                (start + k) % n
            } else {
                (start + n - k % n) % n
            };
            if entries[i].is_selectable() {
                self.highlighted = Some(i);
                return;
            }
        }
        self.highlighted = None;
    }

    pub fn next(&mut self, entries: &[MenuEntry]) {
        self.step(entries, true);
    }

    pub fn prev(&mut self, entries: &[MenuEntry]) {
        self.step(entries, false);
    }

    /// 鼠标悬停同步高亮（不可选项忽略）。
    pub fn hover(&mut self, entries: &[MenuEntry], index: usize) {
        if entries.get(index).is_some_and(MenuEntry::is_selectable) {
            self.highlighted = Some(index);
        }
    }

    /// 回车激活：返回高亮项的 `action_tag`。
    pub fn activate(&self, entries: &[MenuEntry]) -> Option<u32> {
        match entries.get(self.highlighted?)? {
            MenuEntry::Item {
                action_tag,
                disabled: false,
                ..
            } => Some(*action_tag),
            _ => None,
        }
    }
}

fn text_width(s: &str, font: f32) -> f32 {
    s.chars()
        .map(|c| if c.is_ascii() { font * 0.56 } else { font })
        .sum()
}

/// 估算菜单整体尺寸。
pub fn menu_size(entries: &[MenuEntry]) -> Size<LogicalPx> {
    let mut w = MIN_WIDTH;
    let mut h = MENU_PADDING * 2.0;
    for e in entries {
        h += e.height();
        if let MenuEntry::Item {
            label, shortcut, ..
        } = e
        {
            let sc = shortcut
                .as_deref()
                .map_or(0.0, |s| text_width(s, 11.5) + 24.0);
            w = w.max(text_width(label, 13.0) + sc + 24.0 + MENU_PADDING * 2.0);
        }
    }
    Size::new(LogicalPx(w), LogicalPx(h))
}

/// 边界自适应：溢出则翻转到点击点另一侧，再钳制到视口安全区。
pub fn place_menu(
    click: Point<LogicalPx>,
    size: Size<LogicalPx>,
    viewport: Size<LogicalPx>,
    margin: f32,
) -> Point<LogicalPx> {
    let axis = |p: f32, len: f32, vp: f32| -> f32 {
        let v = if p + len > vp - margin { p - len } else { p };
        v.clamp(margin, (vp - margin - len).max(margin))
    };
    Point::new(
        LogicalPx(axis(click.x.0, size.width.0, viewport.width.0)),
        LogicalPx(axis(click.y.0, size.height.0, viewport.height.0)),
    )
}

/// 第 `index` 项的命中 ID（由菜单基 ID 派生，保证稳定）。
pub fn item_id(base: WidgetId, index: usize) -> WidgetId {
    WidgetId::raw(base.0 ^ (0x3E40_0000_0000 | index as u64).wrapping_mul(0x9E37_79B9))
}

fn entry_view(pal: &ThemePalette, base: WidgetId, i: usize, e: &MenuEntry, hi: bool) -> Div {
    match e {
        MenuEntry::Separator => Div::col()
            .height(SEPARATOR_HEIGHT)
            .justify(Justify::Center)
            .padding_xy(6.0, 0.0)
            .child(Div::new().height(1.0).width_full().bg(pal.border_subtle)),
        MenuEntry::Item {
            label,
            shortcut,
            action_tag,
            disabled,
        } => {
            let (fg, sub) = if *disabled {
                (pal.text_disabled, pal.text_disabled)
            } else if hi {
                (
                    pal.accent_on_primary,
                    pal.accent_on_primary.with_alpha(0.78),
                )
            } else {
                (pal.text_primary, pal.text_muted)
            };
            Div::row()
                .height(ITEM_HEIGHT)
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .gap(24.0)
                .padding_xy(10.0, 0.0)
                .radius(5.0)
                .when(hi && !disabled, |d| d.bg(pal.accent_primary))
                .when(!disabled, |d| d.on_click(item_id(base, i), *action_tag))
                .child(Text::new(label.as_str()).size(13.0).color(fg))
                .child_opt(
                    shortcut
                        .as_deref()
                        .map(|s| Text::new(s).size(11.5).mono().color(sub)),
                )
        }
    }
}

/// 菜单卡片本体。
pub fn menu_card(pal: &ThemePalette, base: WidgetId, entries: &[MenuEntry], nav: MenuNav) -> Div {
    let size = menu_size(entries);
    Div::col()
        .apply(&BoxStyle::popup(pal).padding_all(MENU_PADDING))
        .width(size.width.0)
        .children(
            entries
                .iter()
                .enumerate()
                .map(|(i, e)| entry_view(pal, base, i, e, nav.highlighted == Some(i))),
        )
}

/// 一站式：尺寸估算 + 边界自适应 + 叠加层输出。
pub fn context_menu_view(
    pal: &ThemePalette,
    base: WidgetId,
    entries: &[MenuEntry],
    nav: MenuNav,
    click: Point<LogicalPx>,
    viewport: Size<LogicalPx>,
) -> Div {
    let origin = place_menu(click, menu_size(entries), viewport, 4.0);
    overlay_at(origin, menu_card(pal, base, entries, nav))
}

#[cfg(test)]
mod tests {
    use super::*;
    use prism_core::Element;

    fn sample() -> Vec<MenuEntry> {
        vec![
            MenuEntry::item("复制", 1).shortcut("Ctrl+C"),
            MenuEntry::item("剪切", 2).disabled(true),
            MenuEntry::Separator,
            MenuEntry::item("粘贴", 3).shortcut("Ctrl+V"),
        ]
    }

    #[test]
    fn nav_skips_disabled_and_separators_with_wrap() {
        let e = sample();
        let mut n = MenuNav::default();
        n.next(&e);
        assert_eq!(n.highlighted, Some(0));
        n.next(&e);
        assert_eq!(n.highlighted, Some(3));
        n.next(&e);
        assert_eq!(n.highlighted, Some(0));
        n.prev(&e);
        assert_eq!(n.highlighted, Some(3));
        let mut fresh = MenuNav::default();
        fresh.prev(&e);
        assert_eq!(fresh.highlighted, Some(3));
    }

    #[test]
    fn nav_handles_empty_and_all_disabled() {
        let mut n = MenuNav::default();
        n.next(&[]);
        assert_eq!(n.highlighted, None);
        let e = vec![MenuEntry::Separator, MenuEntry::item("x", 9).disabled(true)];
        n.next(&e);
        assert_eq!(n.highlighted, None);
        assert_eq!(n.activate(&e), None);
    }

    #[test]
    fn hover_and_activate() {
        let e = sample();
        let mut n = MenuNav::default();
        n.hover(&e, 1);
        assert_eq!(n.highlighted, None);
        n.hover(&e, 3);
        assert_eq!(n.activate(&e), Some(3));
    }

    #[test]
    fn size_accounts_for_separators_and_shortcuts() {
        let s = menu_size(&sample());
        assert_eq!(
            s.height.0,
            MENU_PADDING * 2.0 + ITEM_HEIGHT * 3.0 + SEPARATOR_HEIGHT
        );
        assert!(s.width.0 >= MIN_WIDTH);
        let wide = menu_size(&[MenuEntry::item("很".repeat(20), 1)]);
        assert!(wide.width.0 > MIN_WIDTH);
    }

    #[test]
    fn placement_flips_and_clamps() {
        let vp = Size::new(LogicalPx(400.0), LogicalPx(300.0));
        let sz = Size::new(LogicalPx(170.0), LogicalPx(120.0));
        let o = place_menu(Point::new(LogicalPx(50.0), LogicalPx(40.0)), sz, vp, 4.0);
        assert_eq!((o.x.0, o.y.0), (50.0, 40.0));
        let f = place_menu(Point::new(LogicalPx(380.0), LogicalPx(290.0)), sz, vp, 4.0);
        assert_eq!((f.x.0, f.y.0), (210.0, 170.0));
        let c = place_menu(Point::new(LogicalPx(100.0), LogicalPx(100.0)), sz, vp, 4.0);
        assert_eq!(c.y.0, 100.0);
        let big = Size::new(LogicalPx(500.0), LogicalPx(50.0));
        assert_eq!(
            place_menu(Point::new(LogicalPx(10.0), LogicalPx(0.0)), big, vp, 4.0)
                .x
                .0,
            4.0
        );
    }

    #[test]
    fn view_marks_only_enabled_items_clickable() {
        let pal = ThemePalette::nordic_frost();
        let base = WidgetId::from_label("menu");
        let card = menu_card(
            &pal,
            base,
            &sample(),
            MenuNav {
                highlighted: Some(0),
            },
        );
        let tags: Vec<Option<u32>> = card
            .children
            .iter()
            .map(|c| match c {
                Element::Div(d) => d.action_tag,
                _ => None,
            })
            .collect();
        assert_eq!(tags, vec![Some(1), None, None, Some(3)]);
        assert_ne!(item_id(base, 0), item_id(base, 3));
        let v = context_menu_view(
            &pal,
            base,
            &sample(),
            MenuNav::default(),
            Point::new(LogicalPx(5.0), LogicalPx(5.0)),
            Size::new(LogicalPx(800.0), LogicalPx(600.0)),
        );
        assert_eq!(v.child_count(), 1);
    }
}
