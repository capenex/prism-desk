//! 顶栏与左侧 Stage 0/1 展区（二阶阻尼弹簧、IMM32 中文输入法、局部鼠标穿透舱）

use crate::state::{
    WorkbenchState, ACT_OPEN_RICH_DOC, ACT_SIM_DEVICE_LOST, ACT_SPRING_IMPULSE, ACT_SPRING_REVERSE,
    ACT_TOGGLE_INSPECTOR, ACT_TOGGLE_PASSTHROUGH, ACT_TOGGLE_THEME, ACT_TOGGLE_WARP,
    ACT_TOGGLE_WIN10_CORNER, ACT_WIN_CLOSE, ACT_WIN_MAXIMIZE, ACT_WIN_MINIMIZE,
};
use prism_core::{
    col, label, row, Align, BoxStyle, Div, ImageSvg, Justify, Text, TextInput, ThemePalette,
    UiContext, VectorIcon, WidgetId,
};
use prism_kit::{
    button, spring_switch, status_badge, theme_capsule_toggle, window_control_button, ButtonVariant,
};

/// 46px 极简自定义无边框顶栏（严格对齐 ui-aesthetic-baseline 单行工具栏标准）
pub fn build_titlebar(ctx: &mut UiContext, pal: &ThemePalette) -> Div {
    let inspector_variant = if ctx.inspector_open {
        ButtonVariant::Primary
    } else {
        ButtonVariant::Subtle
    };

    let left_brand = row()
        .align(Align::Center)
        .gap(10.0)
        .child(
            row()
                .center()
                .width(28.0)
                .height(28.0)
                .radius(7.0)
                .bg(pal.accent_subtle)
                .border(1.0, pal.accent_muted)
                .child(ImageSvg::icon(
                    VectorIcon::PrismMark,
                    16.0,
                    pal.accent_primary,
                )),
        )
        .child(
            Text::new("Prism-Desk · 自研轻量 GPU 引擎验收台 v0.3")
                .size(13.8)
                .semibold()
                .color(pal.text_primary),
        )
        .child(status_badge(
            "D3D11 + DWrite · 0 WebView2 Resident",
            pal.accent_primary,
            pal.accent_subtle,
            pal.accent_muted,
        ));

    let right_actions = row()
        .align(Align::Center)
        .gap(8.0)
        .child(theme_capsule_toggle(
            ctx,
            WidgetId::from_label("btn_theme_toggle"),
            ACT_TOGGLE_THEME,
        ))
        .child(button(
            ctx,
            WidgetId::from_label("btn_f12_inspector"),
            ACT_TOGGLE_INSPECTOR,
            if ctx.inspector_open {
                "F12 透视镜 [ON]"
            } else {
                "F12 透视镜"
            },
            Some(VectorIcon::InspectorEye),
            inspector_variant,
            true,
        ))
        .child(button(
            ctx,
            WidgetId::from_label("btn_open_rich_doc"),
            ACT_OPEN_RICH_DOC,
            "打开富排版阅读窗",
            Some(VectorIcon::ExternalWindow),
            ButtonVariant::Secondary,
            true,
        ))
        .child(Div::new().width(1.0).height(18.0).bg(pal.border_subtle))
        .child(window_control_button(
            ctx,
            WidgetId::from_label("win_min"),
            ACT_WIN_MINIMIZE,
            VectorIcon::Minimize,
            false,
        ))
        .child(window_control_button(
            ctx,
            WidgetId::from_label("win_max"),
            ACT_WIN_MAXIMIZE,
            VectorIcon::Maximize,
            false,
        ))
        .child(window_control_button(
            ctx,
            WidgetId::from_label("win_close"),
            ACT_WIN_CLOSE,
            VectorIcon::Close,
            true,
        ));

    row()
        .height(46.0)
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .padding_xy(16.0, 0.0)
        .bg(pal.bg_card)
        .border(1.0, pal.border_subtle)
        .child(left_brand)
        .child(right_actions)
}

pub fn build_spring_card(state: &WorkbenchState, ctx: &mut UiContext, pal: &ThemePalette) -> Div {
    let spring_settled = state.demo_spring.is_settled() && !ctx.has_active_animations();
    let bar_norm = state.demo_spring.position.clamp(0.02, 1.0);
    let card_style = BoxStyle::card(pal).padding_xy(15.0, 12.0).gap(8.0);

    col()
        .apply(&card_style)
        .child(
            row()
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .child(
                    Text::new("1. 二阶阻尼弹簧与门禁自愈")
                        .size(14.0)
                        .semibold()
                        .color(pal.text_primary),
                )
                .child(status_badge(
                    if spring_settled {
                        "SETTLED · 0% CPU"
                    } else {
                        "SPRING ACTIVE"
                    },
                    if spring_settled {
                        pal.status_success
                    } else {
                        pal.accent_primary
                    },
                    pal.bg_subtle,
                    pal.border_subtle,
                )),
        )
        .child(
            col()
                .gap(4.0)
                .child(
                    row()
                        .height(12.0)
                        .radius(999.0)
                        .bg(pal.bg_subtle)
                        .border(1.0, pal.border_subtle)
                        .padding_xy(2.0, 2.0)
                        .child(
                            Div::new()
                                .width((404.0 * bar_norm).clamp(12.0, 404.0))
                                .height(6.0)
                                .radius(999.0)
                                .bg(pal.accent_primary),
                        ),
                )
                .child(
                    row()
                        .justify(Justify::SpaceBetween)
                        .child(
                            Text::new(format!(
                                "x = {:+6.3}   v = {:+6.2} /s",
                                state.demo_spring.position, state.demo_spring.velocity
                            ))
                            .size(11.2)
                            .mono()
                            .color(pal.text_muted),
                        )
                        .child(
                            Text::new(format!("连点冲量: #{}", state.impulse_click_count))
                                .size(11.2)
                                .mono()
                                .color(pal.text_muted),
                        ),
                ),
        )
        .child(
            row()
                .gap(8.0)
                .child(button(
                    ctx,
                    WidgetId::from_label("btn_spring_impulse"),
                    ACT_SPRING_IMPULSE,
                    "注入冲量 (连点)",
                    Some(VectorIcon::Bolt),
                    ButtonVariant::Primary,
                    false,
                ))
                .child(button(
                    ctx,
                    WidgetId::from_label("btn_spring_reverse"),
                    ACT_SPRING_REVERSE,
                    "反向打断",
                    None,
                    ButtonVariant::Secondary,
                    false,
                )),
        )
        .child(
            row()
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .gap(6.0)
                .child(button(
                    ctx,
                    WidgetId::from_label("btn_sim_device_lost"),
                    ACT_SIM_DEVICE_LOST,
                    "显卡重置自愈",
                    None,
                    ButtonVariant::Subtle,
                    false,
                ))
                .child(button(
                    ctx,
                    WidgetId::from_label("btn_toggle_warp"),
                    ACT_TOGGLE_WARP,
                    "硬件/WARP",
                    None,
                    ButtonVariant::Subtle,
                    false,
                ))
                .child(
                    row()
                        .align(Align::Center)
                        .gap(5.0)
                        .child(label("Win10圆角", 11.5, pal.text_secondary))
                        .child(spring_switch(
                            ctx,
                            WidgetId::from_label("sw_win10_corner"),
                            ACT_TOGGLE_WIN10_CORNER,
                            ctx.win10_corner_simulation,
                        )),
                ),
        )
}

pub fn build_ime_card(ctx: &mut UiContext, pal: &ThemePalette) -> Div {
    let input_id = WidgetId::from_label("ime_demo_input");
    let default_sample = "双子星引擎 🚀✨ · 点击体验中文输入法光标跟随";
    let (char_count, has_ime_preedit) = {
        let st = ctx.text_input(input_id, default_sample);
        (st.char_len(), !st.preedit_text.is_empty())
    };
    let card_style = BoxStyle::card(pal).padding_xy(15.0, 11.0).gap(7.0);

    col()
        .apply(&card_style)
        .child(
            row()
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .child(
                    Text::new("2. TextInput 原生中文输入法跟随")
                        .size(13.8)
                        .semibold()
                        .color(pal.text_primary),
                )
                .child(status_badge(
                    if has_ime_preedit {
                        "IME COMPOSING"
                    } else {
                        "IMM32 READY"
                    },
                    if has_ime_preedit {
                        pal.status_warning
                    } else {
                        pal.text_muted
                    },
                    pal.bg_subtle,
                    pal.border_subtle,
                )),
        )
        .child(
            TextInput::new(input_id)
                .default_value(default_sample)
                .placeholder("输入中英文/Emoji，支持 Ctrl+A/C/V/X/Z...")
                .height(34.0)
                .style_colors(
                    pal.bg_canvas,
                    pal.border_default,
                    pal.border_focus,
                    pal.text_primary,
                    pal.text_disabled,
                    pal.accent_primary,
                ),
        )
        .child(
            row()
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .gap(8.0)
                .child(
                    Text::new("ImmSetCompositionWindow + CandidateExclude")
                        .size(11.0)
                        .color(pal.text_muted)
                        .ellipsis(),
                )
                .child(
                    Text::new(format!("{char_count} chars"))
                        .size(11.2)
                        .mono()
                        .color(pal.text_muted),
                ),
        )
}

pub fn build_passthrough_card(
    state: &WorkbenchState,
    ctx: &mut UiContext,
    pal: &ThemePalette,
) -> Div {
    let hole = if state.passthrough_enabled {
        col()
            .height(64.0)
            .center()
            .radius(9.0)
            .border(1.5, pal.accent_primary)
            .passthrough_hole(true)
            .child(
                Text::new("穿透已激活 · 鼠标移入此镂空框直达底层桌面")
                    .size(12.0)
                    .semibold()
                    .color(pal.accent_primary),
            )
    } else {
        row()
            .height(64.0)
            .center()
            .gap(8.0)
            .padding_xy(12.0, 6.0)
            .radius(9.0)
            .bg(pal.bg_subtle)
            .border(1.0, pal.border_default)
            .child(ImageSvg::icon(
                VectorIcon::PassthroughTarget,
                18.0,
                pal.text_muted,
            ))
            .child(
                Text::new("开启右上角开关，切换为全透明镂空 + 真实鼠标穿透")
                    .size(12.0)
                    .color(pal.text_secondary)
                    .wrap(),
            )
    };

    col()
        .apply(&BoxStyle::card(pal).padding_xy(15.0, 11.0).gap(7.0))
        .child(
            row()
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .child(
                    row()
                        .align(Align::Center)
                        .gap(6.0)
                        .child(ImageSvg::icon(
                            VectorIcon::PassthroughTarget,
                            14.0,
                            pal.accent_primary,
                        ))
                        .child(
                            Text::new("3. 局部鼠标穿透舱 (HTTRANSPARENT)")
                                .size(13.8)
                                .semibold()
                                .color(pal.text_primary),
                        ),
                )
                .child(spring_switch(
                    ctx,
                    WidgetId::from_label("sw_passthrough_hole"),
                    ACT_TOGGLE_PASSTHROUGH,
                    state.passthrough_enabled,
                )),
        )
        .child(hole)
}
