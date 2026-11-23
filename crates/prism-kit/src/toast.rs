//! 非阻塞轻提示：队列状态（纯数据 + 定时衰减）与无状态视图配方
//!
//! - `ToastQueue`：push / dismiss / tick，超出可见上限的条目排队等待、不计时；
//! - `ToastKind`：Info / Success / Warn / Error 语义色严格取自 `ThemePalette`；
//! - `toast_stack_view`：右上角或底部居中堆叠的全视口叠加层，单条可点击关闭。

use crate::theme::DesignTheme;
use prism_core::{Align, BoxStyle, Div, Justify, Text, ThemePalette, WidgetId};
use prism_math::Color;
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Warn,
    Error,
}

impl ToastKind {
    /// 语义主色（对齐主题 Token）。
    pub fn accent(self, pal: &ThemePalette) -> Color {
        match self {
            Self::Info => pal.accent_primary,
            Self::Success => pal.status_success,
            Self::Warn => pal.status_warning,
            Self::Error => pal.status_danger,
        }
    }

    /// 默认停留时长（秒）：错误更久。
    pub const fn default_ttl(self) -> f32 {
        match self {
            Self::Error => 6.0,
            Self::Warn => 4.5,
            _ => 3.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Toast {
    pub id: u64,
    pub kind: ToastKind,
    pub message: String,
    pub remaining_secs: f32,
    pub ttl_secs: f32,
}

impl Toast {
    /// 剩余寿命比例（1 → 0），可驱动进度条或淡出。
    pub fn life_ratio(&self) -> f32 {
        if self.ttl_secs <= 0.0 {
            0.0
        } else {
            (self.remaining_secs / self.ttl_secs).clamp(0.0, 1.0)
        }
    }
}

/// 轻提示队列。
#[derive(Debug, Clone)]
pub struct ToastQueue {
    items: VecDeque<Toast>,
    next_id: u64,
    pub max_visible: usize,
    pub max_queued: usize,
}

impl Default for ToastQueue {
    fn default() -> Self {
        Self::new(3)
    }
}

impl ToastQueue {
    pub fn new(max_visible: usize) -> Self {
        Self {
            items: VecDeque::new(),
            next_id: 1,
            max_visible: max_visible.max(1),
            max_queued: 32,
        }
    }

    pub fn push(&mut self, kind: ToastKind, message: impl Into<String>) -> u64 {
        self.push_with_ttl(kind, message, kind.default_ttl())
    }

    pub fn push_with_ttl(&mut self, kind: ToastKind, message: impl Into<String>, ttl: f32) -> u64 {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        if self.items.len() >= self.max_queued {
            self.items.pop_front();
        }
        self.items.push_back(Toast {
            id,
            kind,
            message: message.into(),
            remaining_secs: ttl,
            ttl_secs: ttl,
        });
        id
    }

    pub fn dismiss(&mut self, id: u64) -> bool {
        let before = self.items.len();
        self.items.retain(|t| t.id != id);
        self.items.len() != before
    }

    /// 推进计时（仅可见条目衰减），返回是否有条目过期移除。
    pub fn tick(&mut self, dt_secs: f32) -> bool {
        let dt = dt_secs.max(0.0);
        for t in self.items.iter_mut().take(self.max_visible) {
            t.remaining_secs -= dt;
        }
        let before = self.items.len();
        self.items.retain(|t| t.remaining_secs > 0.0);
        self.items.len() != before
    }

    pub fn visible(&self) -> impl Iterator<Item = &Toast> {
        self.items.iter().take(self.max_visible)
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// 无条目时宿主可停止为 toast 计时而续帧（铁律 5 零空转）。
    pub fn needs_tick(&self) -> bool {
        !self.items.is_empty()
    }
}

/// 堆叠锚点。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastAnchor {
    TopRight,
    BottomRight,
    BottomCenter,
}

/// 单条关闭点击 ID（由基 ID 与 toast id 派生）。
pub fn toast_widget_id(base: WidgetId, toast_id: u64) -> WidgetId {
    WidgetId::raw(base.0 ^ toast_id.wrapping_mul(0x9E37_79B9_7F4A_7C15))
}

/// 单条轻提示卡片：左侧语义色条 + 文本，点击关闭。
pub fn toast_card(pal: &ThemePalette, base: WidgetId, dismiss_tag: u32, t: &Toast) -> Div {
    let accent = t.kind.accent(pal);
    prism_core::row()
        .apply(
            &BoxStyle::popup(pal)
                .radius(8.0)
                .padding_xy(12.0, 9.0)
                .gap(10.0),
        )
        .align(Align::Center)
        .width(300.0)
        .min_height(40.0)
        .immune_to_punch_hole(true)
        .on_click(toast_widget_id(base, t.id), dismiss_tag)
        .child(Div::new().width(3.0).height(18.0).radius(2.0).bg(accent))
        .child(
            Text::new(t.message.as_str())
                .size(13.0)
                .color(pal.text_primary)
                .wrap(),
        )
}

/// 全视口叠加层：按锚点堆叠可见条目。
pub fn toast_stack_view(
    pal: &ThemePalette,
    queue: &ToastQueue,
    anchor: ToastAnchor,
    base: WidgetId,
    dismiss_tag: u32,
) -> Div {
    let (justify, align) = match anchor {
        ToastAnchor::TopRight => (Justify::Start, Align::End),
        ToastAnchor::BottomRight => (Justify::End, Align::End),
        ToastAnchor::BottomCenter => (Justify::End, Align::Center),
    };
    Div::col()
        .width_full()
        .height_full()
        .padding_all(16.0)
        .gap(8.0)
        .justify(justify)
        .align(align)
        .children(
            queue
                .visible()
                .map(|t| toast_card(pal, base, dismiss_tag, t)),
        )
}

/// 统一 `&DesignTheme` 版本的全视口轻提示叠加层（严格不透明 `popover_bg`，`liquid_lens = 0.0` 防穿透）
pub fn toast_stack_view_themed(
    theme: &DesignTheme,
    queue: &ToastQueue,
    anchor: ToastAnchor,
    base: WidgetId,
    dismiss_tag: u32,
) -> Div {
    let s = &theme.semantic;
    let (justify, align) = match anchor {
        ToastAnchor::TopRight => (Justify::Start, Align::End),
        ToastAnchor::BottomRight => (Justify::End, Align::End),
        ToastAnchor::BottomCenter => (Justify::End, Align::Center),
    };
    Div::col()
        .width_full()
        .height_full()
        .padding_all(16.0)
        .gap(8.0)
        .justify(justify)
        .align(align)
        .children(queue.visible().map(|t| {
            let accent = match t.kind {
                ToastKind::Info => s.accent,
                ToastKind::Success => s.status_success,
                ToastKind::Warn => theme.kit_palette.status_warning,
                ToastKind::Error => s.status_danger,
            };
            prism_core::row()
                .bg(s.popover_bg)
                .border(1.0, s.popover_border)
                .radius(theme.metrics.radius_md)
                .shadow(16.0, 6.0, s.popover_shadow)
                .padding_xy(12.0, 9.0)
                .gap(10.0)
                .align(Align::Center)
                .width(308.0)
                .min_height(40.0)
                .immune_to_punch_hole(true)
                .on_click(toast_widget_id(base, t.id), dismiss_tag)
                .child(Div::new().width(3.0).height(18.0).radius(2.0).bg(accent))
                .child(
                    Text::new(t.message.as_str())
                        .size(12.5)
                        .color(s.text_primary)
                        .wrap(),
                )
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semantic_colors_follow_theme() {
        let pal = ThemePalette::ink_night();
        assert_eq!(ToastKind::Info.accent(&pal), pal.accent_primary);
        assert_eq!(ToastKind::Success.accent(&pal), pal.status_success);
        assert_eq!(ToastKind::Warn.accent(&pal), pal.status_warning);
        assert_eq!(ToastKind::Error.accent(&pal), pal.status_danger);
    }

    #[test]
    fn only_visible_toasts_age_and_expire() {
        let mut q = ToastQueue::new(2);
        let a = q.push_with_ttl(ToastKind::Info, "a", 1.0);
        q.push_with_ttl(ToastKind::Success, "b", 2.0);
        q.push_with_ttl(ToastKind::Warn, "c", 1.0);
        assert!(!q.tick(0.5));
        assert!(q.tick(0.6));
        assert_eq!(q.len(), 2);
        assert!(q.visible().all(|t| t.id != a));
        let c = q.visible().nth(1).map(|t| t.remaining_secs);
        assert_eq!(c, Some(1.0));
        assert!(q.needs_tick());
    }

    #[test]
    fn dismiss_and_capacity() {
        let mut q = ToastQueue::new(3);
        q.max_queued = 2;
        let a = q.push(ToastKind::Error, "a");
        let b = q.push(ToastKind::Info, "b");
        q.push(ToastKind::Info, "c");
        assert_eq!(q.len(), 2);
        assert!(!q.dismiss(a));
        assert!(q.dismiss(b));
        assert!(!q.is_empty());
        assert_ne!(a, b);
    }

    #[test]
    fn life_ratio_and_ttl_defaults() {
        let mut q = ToastQueue::default();
        q.push(ToastKind::Error, "boom");
        q.tick(3.0);
        let r = q.visible().next().map(Toast::life_ratio);
        assert_eq!(r, Some(0.5));
        assert!(ToastKind::Error.default_ttl() > ToastKind::Info.default_ttl());
    }

    #[test]
    fn stack_view_respects_anchor_and_visibility() {
        let pal = ThemePalette::nordic_frost();
        let mut q = ToastQueue::new(2);
        for i in 0..4 {
            q.push(ToastKind::Info, format!("t{i}"));
        }
        let base = WidgetId::raw(11);
        let v = toast_stack_view(&pal, &q, ToastAnchor::TopRight, base, 5);
        assert_eq!(v.child_count(), 2);
        assert_eq!(v.layout.align, Align::End);
        let b = toast_stack_view(&pal, &q, ToastAnchor::BottomCenter, base, 5);
        assert_eq!(b.layout.justify, Justify::End);
        assert_ne!(toast_widget_id(base, 1), toast_widget_id(base, 2));
    }
}
