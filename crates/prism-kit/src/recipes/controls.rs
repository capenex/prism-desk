//! 标准化 shadcn 几何交互控件配方（分段标签 / 幽灵键 / 次级键 / 主色键 / 无框搜索框 / 防撞车文件行）

use crate::theme::{DesignTheme, MetricsTokens};
use prism_core::{col, row, Align, Div, ImageSvg, Justify, Text, TextInput, UiContext, WidgetId};
use prism_math::Color;

const SEARCH_ICON_SVG: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="7"/><line x1="20" y1="20" x2="16.5" y2="16.5"/></svg>"#;

/// `segmented_tabs` 单个选项卡描述
#[derive(Debug, Clone, Copy)]
pub struct TabItem<'a> {
    pub id: WidgetId,
    pub action_tag: u32,
    pub label: &'a str,
    pub active: bool,
}

/// shadcn 风格微凹分段标签（外轨 `r=10, pad=3` + 同心滑块 `r=7, h=28` + 激活微影）
pub fn segmented_tabs(ctx: &UiContext, theme: &DesignTheme, items: &[TabItem<'_>]) -> Div {
    let m = &theme.metrics;
    let s = &theme.semantic;
    let thumb_r = m.tab_thumb_radius();

    let mut track = row()
        .flex_shrink(0.0)
        .padding_all(m.tab_track_pad)
        .gap(m.tab_track_pad)
        .radius(m.tab_track_radius)
        .bg(s.tab_track_bg);

    for item in items {
        let hov = ctx.is_hovered(item.id);
        let label = if item.active {
            Text::new(item.label).size(12.0).semibold().color(s.text_primary)
        } else {
            Text::new(item.label)
                .size(12.0)
                .color(if hov { s.text_primary } else { s.text_muted })
        };
        let mut btn = row()
            .flex_grow(1.0)
            .height(m.control_sm)
            .radius(thumb_r)
            .center()
            .bg(if item.active {
                s.tab_active_bg
            } else if hov {
                s.hover_fill
            } else {
                Color::TRANSPARENT
            })
            .on_click(item.id, item.action_tag)
            .child(label);
        if item.active {
            btn = btn.shadow(4.0, 1.0, s.tab_active_shadow);
            if theme.surface.liquid_lens > 0.005 {
                let border_c = if theme.is_light {
                    Color::rgba(1.0, 1.0, 1.0, 0.78)
                } else {
                    Color::rgba(0.84, 0.94, 1.0, 0.28)
                };
                btn = btn
                    .border(1.0, border_c)
                    .backdrop_glass(0.92)
                    .liquid_lens(theme.surface.liquid_lens * 0.86)
                    .specular_rim(if theme.is_light { 0.72 } else { 0.82 })
                    .hover_sheen(theme.surface.hover_sheen * 0.85);
            }
        }
        track = track.child(btn);
    }
    track
}

/// 物理平滑滑动药丸分段标签（配合 `TabSlideState::value()` 使用）
/// - `track_width_px = Some(w)`：底层 `height(0.0)` 滑动药丸通过 `.visual_offset` 100% 零重排物理平移
/// - `track_width_px = None`：自适应宽度下按邻近权重 `1 - |active_pos - i|` 平滑交叉渐变
pub fn segmented_tabs_sliding(
    ctx: &UiContext,
    theme: &DesignTheme,
    items: &[TabItem<'_>],
    active_pos: f32,
    track_width_px: Option<f32>,
) -> Div {
    let m = &theme.metrics;
    let s = &theme.semantic;
    let pad = m.tab_track_pad;
    let thumb_r = m.tab_thumb_radius();

    if items.is_empty() {
        return row()
            .flex_shrink(0.0)
            .padding_all(pad)
            .radius(m.tab_track_radius)
            .bg(s.tab_track_bg);
    }

    let n = items.len();
    let pos = active_pos.clamp(0.0, (n.saturating_sub(1)) as f32);

    if let Some(track_w) = track_width_px {
        let inner_w = (track_w - pad * 2.0).max(0.0);
        let total_gap = pad * (n.saturating_sub(1)) as f32;
        let slot_w = ((inner_w - total_gap) / n as f32).max(0.0);
        let pill_x = pos * (slot_w + pad);

        let mut pill = Div::new()
            .width(slot_w)
            .height(m.control_sm)
            .flex_shrink(0.0)
            .radius(thumb_r)
            .bg(s.tab_active_bg)
            .shadow(4.0, 1.0, s.tab_active_shadow)
            .visual_offset(pill_x, 0.0);
        if theme.surface.liquid_lens > 0.005 {
            let border_c = if theme.is_light {
                Color::rgba(1.0, 1.0, 1.0, 0.78)
            } else {
                Color::rgba(0.84, 0.94, 1.0, 0.28)
            };
            pill = pill
                .border(1.0, border_c)
                .backdrop_glass(0.92)
                .liquid_lens(theme.surface.liquid_lens * 0.86)
                .specular_rim(if theme.is_light { 0.72 } else { 0.82 })
                .hover_sheen(theme.surface.hover_sheen * 0.85);
        }
        let pill_layer = row().height(0.0).align(Align::Start).child(pill);

        let mut btn_row = row().gap(pad);
        for (i, item) in items.iter().enumerate() {
            let hov = ctx.is_hovered(item.id);
            let weight = (1.0 - (pos - i as f32).abs()).clamp(0.0, 1.0);
            let base_fg = if hov { s.text_primary } else { s.text_muted };
            let fg = base_fg.lerp_linear(s.text_primary, weight);
            let label = if weight >= 0.5 {
                Text::new(item.label).size(12.0).semibold().color(fg)
            } else {
                Text::new(item.label).size(12.0).color(fg)
            };
            let bg = if hov && weight < 0.5 {
                s.hover_fill.with_alpha(s.hover_fill.a * (1.0 - weight))
            } else {
                Color::TRANSPARENT
            };
            btn_row = btn_row.child(
                row()
                    .flex_grow(1.0)
                    .min_width(0.0)
                    .height(m.control_sm)
                    .radius(thumb_r)
                    .center()
                    .bg(bg)
                    .on_click(item.id, item.action_tag)
                    .child(label),
            );
        }

        return col()
            .width(track_w)
            .flex_shrink(0.0)
            .padding_all(pad)
            .radius(m.tab_track_radius)
            .bg(s.tab_track_bg)
            .child(pill_layer)
            .child(btn_row);
    }

    let mut track = row()
        .flex_shrink(0.0)
        .padding_all(pad)
        .gap(pad)
        .radius(m.tab_track_radius)
        .bg(s.tab_track_bg);

    for (i, item) in items.iter().enumerate() {
        let hov = ctx.is_hovered(item.id);
        let weight = (1.0 - (pos - i as f32).abs()).clamp(0.0, 1.0);
        let base_fg = if hov { s.text_primary } else { s.text_muted };
        let fg = base_fg.lerp_linear(s.text_primary, weight);
        let label = if weight >= 0.5 {
            Text::new(item.label).size(12.0).semibold().color(fg)
        } else {
            Text::new(item.label).size(12.0).color(fg)
        };
        let base_bg = if hov { s.hover_fill } else { Color::TRANSPARENT };
        let bg = base_bg.lerp_linear(s.tab_active_bg, weight);
        let mut btn = row()
            .flex_grow(1.0)
            .height(m.control_sm)
            .radius(thumb_r)
            .center()
            .bg(bg)
            .on_click(item.id, item.action_tag)
            .child(label);
        if weight > 0.05 {
            btn = btn.shadow(4.0, 1.0, s.tab_active_shadow.with_alpha(s.tab_active_shadow.a * weight));
            if theme.surface.liquid_lens > 0.005 {
                let border_c = if theme.is_light {
                    Color::rgba(1.0, 1.0, 1.0, 0.78 * weight)
                } else {
                    Color::rgba(0.84, 0.94, 1.0, 0.28 * weight)
                };
                btn = btn
                    .border(1.0, border_c)
                    .backdrop_glass(0.92 * weight)
                    .liquid_lens(theme.surface.liquid_lens * 0.86 * weight)
                    .specular_rim((if theme.is_light { 0.72 } else { 0.82 }) * weight)
                    .hover_sheen(theme.surface.hover_sheen * 0.85 * weight);
            }
        }
        track = track.child(btn);
    }
    track
}

/// 轻量幽灵按钮（`h=28, r=6`，平衡悬停与激活态，适合顶栏/微操作栏）
pub fn ghost_button(
    ctx: &UiContext,
    theme: &DesignTheme,
    id: WidgetId,
    action_tag: u32,
    label: impl Into<String>,
    active: bool,
) -> Div {
    let m = &theme.metrics;
    let s = &theme.semantic;
    let hov = ctx.is_hovered(id);
    let fg = if active || hov {
        s.text_primary
    } else {
        s.text_secondary
    };
    row()
        .height(m.control_sm)
        .padding_xy(9.0, 0.0)
        .gap(6.0)
        .radius(m.radius_sm)
        .align(Align::Center)
        .bg(if active {
            s.topbar_active_fill
        } else if hov {
            s.hover_fill
        } else {
            Color::TRANSPARENT
        })
        .on_click(id, action_tag)
        .child(Text::new(label).size(12.0).color(fg))
}

/// 带前置 SVG 图标的轻量幽灵按钮（`h=28, r=6`）
pub fn ghost_icon_button(
    ctx: &UiContext,
    theme: &DesignTheme,
    id: WidgetId,
    action_tag: u32,
    icon: ImageSvg,
    label: impl Into<String>,
    active: bool,
) -> Div {
    let m = &theme.metrics;
    let s = &theme.semantic;
    let hov = ctx.is_hovered(id);
    let fg = if active || hov {
        s.text_primary
    } else {
        s.text_secondary
    };
    row()
        .height(m.control_sm)
        .padding_xy(9.0, 0.0)
        .gap(6.0)
        .radius(m.radius_sm)
        .align(Align::Center)
        .bg(if active {
            s.topbar_active_fill
        } else if hov {
            s.hover_fill
        } else {
            Color::TRANSPARENT
        })
        .on_click(id, action_tag)
        .child(icon)
        .child(Text::new(label).size(12.0).color(fg))
}

/// 通透白/暗玻璃次级按钮（`h=32, r=8`，光追预设下自动启用 3D 水滴折射胶囊质感）
pub fn secondary_button(
    ctx: &UiContext,
    theme: &DesignTheme,
    id: WidgetId,
    action_tag: u32,
    label: impl Into<String>,
    expand: bool,
) -> Div {
    let m = &theme.metrics;
    let s = &theme.semantic;
    let surf = &theme.surface;
    let hov = ctx.is_hovered(id);
    let is_liquid = surf.liquid_lens > 0.005;
    let mut btn = row()
        .height(m.control_md)
        .radius(if is_liquid { 999.0 } else { m.radius_md })
        .center()
        .bg(if hov {
            s.secondary_btn_hover_bg
        } else {
            s.secondary_btn_bg
        })
        .border(1.0, s.secondary_btn_border)
        .shadow(
            if is_liquid { 10.0 } else { 6.0 },
            if is_liquid { 3.0 } else { 1.5 },
            s.secondary_btn_shadow,
        )
        .on_click(id, action_tag);
    if is_liquid {
        btn = btn
            .backdrop_glass(0.94)
            .liquid_lens(surf.liquid_lens)
            .specular_rim(if theme.is_light { 0.78 } else { 0.86 })
            .hover_sheen(surf.hover_sheen);
    }
    btn = if expand {
        btn.flex_grow(1.0)
    } else {
        btn.padding_xy(if is_liquid { 15.0 } else { 14.0 }, 0.0)
    };
    let text = if expand || is_liquid {
        Text::new(label).size(12.0).semibold().color(s.text_primary)
    } else {
        Text::new(label)
            .size(12.0)
            .color(if hov { s.text_primary } else { s.text_secondary })
    };
    btn.child(text)
}

/// 主色强调按钮（`h=32, r=8`，高对比 `accent_fg`，光追预设下自动启用 3D 宝石折射胶囊质感）
pub fn primary_button(
    ctx: &UiContext,
    theme: &DesignTheme,
    id: WidgetId,
    action_tag: u32,
    label: impl Into<String>,
    icon: Option<ImageSvg>,
) -> Div {
    let m = &theme.metrics;
    let s = &theme.semantic;
    let surf = &theme.surface;
    let hov = ctx.is_hovered(id);
    let is_liquid = surf.liquid_lens > 0.005;
    let base_bg = if hov { s.accent_hover } else { s.accent };
    let mut btn = row()
        .height(m.control_md)
        .padding_xy(if is_liquid { 14.0 } else { 12.0 }, 0.0)
        .gap(6.0)
        .radius(if is_liquid { 999.0 } else { m.radius_md })
        .flex_shrink(0.0)
        .align(Align::Center)
        .justify(Justify::Center)
        .bg(if is_liquid {
            base_bg.with_alpha(if hov { 0.88 } else { 0.80 })
        } else {
            base_bg
        })
        .on_click(id, action_tag)
        .child(Text::new(label).size(13.0).semibold().color(s.accent_fg));
    if is_liquid {
        let rim_bdr = if theme.is_light {
            Color::rgba(0.90, 0.96, 1.0, 0.56)
        } else {
            Color::rgba(0.76, 0.92, 1.0, 0.42)
        };
        btn = btn
            .border(1.0, rim_bdr)
            .shadow(10.0, 3.0, s.bubble_shadow)
            .backdrop_glass(0.92)
            .liquid_lens(surf.liquid_lens * 0.88)
            .specular_rim(0.84)
            .hover_sheen(surf.hover_sheen);
    }
    if let Some(ic) = icon {
        btn = btn.child(ic);
    }
    btn
}

/// 内凹无硬框搜索输入框（`h=32, r=8` + 内置放大镜 + `TextInput::borderless()` 单聚焦环）
pub fn search_input(
    ctx: &UiContext,
    theme: &DesignTheme,
    id: WidgetId,
    placeholder: impl Into<String>,
) -> Div {
    let m = &theme.metrics;
    let s = &theme.semantic;
    let focused = ctx.is_focused(id);
    row()
        .height(m.control_md)
        .flex_shrink(0.0)
        .padding_ltrb(10.0, 0.0, 6.0, 0.0)
        .gap(0.0)
        .radius(m.radius_md)
        .align(Align::Center)
        .bg(s.input_bg)
        .border(1.0, if focused { s.accent_border } else { s.input_border })
        .child(ImageSvg::svg_tinted(SEARCH_ICON_SVG, 13.0, s.text_muted))
        .child(
            TextInput::new(id)
                .height((m.control_md - 2.0).max(24.0))
                .font_size(13.0)
                .placeholder(placeholder)
                .flex_grow(1.0)
                .style_colors(
                    Color::TRANSPARENT,
                    Color::TRANSPARENT,
                    Color::TRANSPARENT,
                    s.text_primary,
                    s.text_muted,
                    s.accent,
                )
                .borderless(),
        )
}

/// 侧栏防撞车文件行（`h=32, r=6`，下伸部安全裁切 + 省略号截断 + 右侧等宽元标签 + 克制选中态）
pub fn sidebar_file_row(
    ctx: &UiContext,
    theme: &DesignTheme,
    id: WidgetId,
    action_tag: u32,
    label: impl Into<String>,
    meta: Option<&str>,
    selected: bool,
) -> Div {
    sidebar_file_row_with_hover(
        ctx.hovered_widget,
        theme,
        id,
        action_tag,
        label,
        meta,
        selected,
    )
}

/// 适用于 `VirtualList` 闭包的侧栏文件行（直接传入捕获的 `hovered_widget`，避免借用 `UiContext`）
pub fn sidebar_file_row_with_hover(
    hovered_widget: Option<WidgetId>,
    theme: &DesignTheme,
    id: WidgetId,
    action_tag: u32,
    label: impl Into<String>,
    meta: Option<&str>,
    selected: bool,
) -> Div {
    let m = &theme.metrics;
    let s = &theme.semantic;
    let is_hov = hovered_widget == Some(id);
    let font_size = 13.0;
    let safe_h = MetricsTokens::min_text_row_height(font_size);

    let name_txt = if selected {
        Text::new(label)
            .size(font_size)
            .semibold()
            .color(s.text_primary)
            .ellipsis()
    } else {
        Text::new(label)
            .size(font_size)
            .color(if is_hov { s.text_primary } else { s.text_secondary })
            .ellipsis()
    };

    let mut r = row()
        .height(m.control_md)
        .padding_ltrb(8.0, 0.0, 10.0, 0.0)
        .gap(8.0)
        .radius(m.radius_sm)
        .align(Align::Center)
        .bg(if selected {
            s.active_fill
        } else if is_hov {
            s.hover_fill
        } else {
            Color::TRANSPARENT
        })
        .on_click(id, action_tag)
        .child(
            row()
                .flex_grow(1.0)
                .min_width(0.0)
                .height(safe_h)
                .align(Align::Center)
                .clip()
                .child(name_txt),
        );

    if let Some(meta_text) = meta {
        r = r.child(
            row()
                .flex_shrink(0.0)
                .align(Align::Center)
                .child(Text::new(meta_text).size(12.0).mono().color(s.text_muted)),
        );
    }
    r
}
