//! 悬浮对话输入胶囊配方（`r=14, pad=6/12` 外胶囊 + 无框输入 + 聚焦单环外高亮 + 同心 `r=8` 发送键）

use crate::theme::DesignTheme;
use prism_core::{col, row, Align, Div, ImageSvg, Justify, Text, TextInput, UiContext, WidgetId};
use prism_math::Color;

const ARROW_RIGHT_SVG: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><line x1="5" y1="12" x2="19" y2="12"/><polyline points="12 5 19 12 12 19"/></svg>"#;

/// `prompt_composer` 参数描述
#[derive(Debug, Clone, Copy)]
pub struct ComposerProps<'a> {
    pub input_id: WidgetId,
    pub send_btn_id: WidgetId,
    pub send_action_tag: u32,
    pub placeholder: &'a str,
    pub send_label: &'a str,
    pub attachment_label: Option<&'a str>,
    pub clear_attachment_id: Option<WidgetId>,
    pub clear_attachment_tag: Option<u32>,
}

/// 标准化 AI Prompt 悬浮输入胶囊（严格同心圆角 + 追光玻璃反光 + 无双层黑框）
pub fn prompt_composer(ctx: &UiContext, theme: &DesignTheme, props: &ComposerProps<'_>) -> Div {
    let m = &theme.metrics;
    let s = &theme.semantic;
    let surf = &theme.surface;
    let focused = ctx.is_focused(props.input_id);

    let input = TextInput::new(props.input_id)
        .height(m.control_md)
        .font_size(14.0)
        .placeholder(props.placeholder)
        .flex_grow(1.0)
        .style_colors(
            Color::TRANSPARENT,
            Color::TRANSPARENT,
            Color::TRANSPARENT,
            s.text_primary,
            s.text_muted,
            s.accent,
        )
        .borderless();

    let send_hov = ctx.is_hovered(props.send_btn_id);
    let is_liquid = surf.liquid_lens > 0.005;
    let send_base = if send_hov { s.accent_hover } else { s.accent };
    let mut send_btn = row()
        .height(m.control_md)
        .padding_xy(12.0, 0.0)
        .gap(5.0)
        .radius(m.composer_btn_radius())
        .flex_shrink(0.0)
        .align(Align::Center)
        .justify(Justify::Center)
        .bg(if is_liquid {
            send_base.with_alpha(if send_hov { 0.88 } else { 0.80 })
        } else {
            send_base
        })
        .on_click(props.send_btn_id, props.send_action_tag)
        .child(Text::new(props.send_label).size(13.0).semibold().color(s.accent_fg))
        .child(ImageSvg::svg_tinted(ARROW_RIGHT_SVG, 12.0, s.accent_fg));
    if is_liquid {
        let rim_bdr = if theme.is_light {
            Color::rgba(0.90, 0.96, 1.0, 0.56)
        } else {
            Color::rgba(0.76, 0.92, 1.0, 0.42)
        };
        send_btn = send_btn
            .border(1.0, rim_bdr)
            .shadow(10.0, 3.0, s.bubble_shadow)
            .backdrop_glass(0.92)
            .liquid_lens(surf.liquid_lens * 0.88)
            .specular_rim(0.84)
            .hover_sheen(surf.hover_sheen);
    }

    let (border_w, border_c, shadow_y, shadow_c) = if focused {
        (1.5, s.accent_border, 8.0, s.accent_ring)
    } else {
        (1.0, s.composer_border, 9.0, s.bubble_shadow)
    };

    let capsule = row()
        .width_full()
        .padding_ltrb(m.composer_pad * 2.0, m.composer_pad, m.composer_pad, m.composer_pad)
        .gap(8.0)
        .radius(m.composer_radius)
        .align(Align::Center)
        .bg(s.surface_elevated)
        .backdrop_glass(surf.glass_strength)
        .specular_rim(surf.composer_rim)
        .hover_sheen(surf.hover_sheen)
        .border(border_w, border_c)
        .shadow(24.0, shadow_y, shadow_c)
        .child(input)
        .child(send_btn);

    let mut wrap = col().flex_shrink(0.0).gap(6.0);
    if let Some(att) = props.attachment_label {
        let mut att_row = row()
            .padding_xy(6.0, 0.0)
            .align(Align::Center)
            .gap(8.0)
            .child(Text::new(att).size(12.0).mono().color(s.accent));

        if let (Some(rm_id), Some(rm_tag)) = (props.clear_attachment_id, props.clear_attachment_tag)
        {
            let rm_hov = ctx.is_hovered(rm_id);
            att_row = att_row.child(
                row()
                    .height(24.0)
                    .padding_xy(8.0, 0.0)
                    .radius(5.0)
                    .align(Align::Center)
                    .bg(if rm_hov { s.hover_fill } else { Color::TRANSPARENT })
                    .on_click(rm_id, rm_tag)
                    .child(
                        Text::new("移除")
                            .size(12.0)
                            .color(if rm_hov { s.text_primary } else { s.text_muted }),
                    ),
            );
        }
        wrap = wrap.child(att_row);
    }

    wrap.child(capsule)
}
