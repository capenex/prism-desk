//! 右侧悬浮微深玻璃详情预览卡（算式大字与进制换算 / 应用路径详情 / 指令语法着色预览）

use crate::math_eval::MathResult;
use crate::providers::{BuiltinCmd, ItemKind, SpotlightItem};
use crate::state::{QuotaState, SpotlightState, ACT_PRIMARY_EXEC, ACT_SECONDARY_COPY};
use crate::ui_view::item_badge_visual;
use prism_core::{col, divider, row, Align, Div, ImageSvg, Justify, Text, UiContext, WidgetId};
use prism_kit::recipes::{primary_button, secondary_button};
use prism_kit::theme::DesignTheme;
use prism_math::Color;

pub fn build_preview_pane(state: &SpotlightState, ctx: &UiContext, theme: &DesignTheme) -> Div {
    let s = &theme.semantic;
    let card = col()
        .flex_grow(1.0)
        .min_width(0.0)
        .min_height(0.0)
        .padding_all(14.0)
        .gap(12.0)
        .radius(12.0)
        .bg(s.inspector_bg)
        .backdrop_glass(theme.surface.bubble_glass)
        .specular_rim(theme.surface.specular_rim)
        .hover_sheen(theme.surface.hover_sheen * 0.55)
        .border(1.0, s.code_border)
        .shadow(16.0, 5.0, s.bubble_shadow);

    let Some(item) = state.selected_item() else {
        return card
            .justify(Justify::Center)
            .align(Align::Center)
            .child(Text::new("选择左侧条目查看实时详情").size(12.5).color(s.text_muted));
    };

    match &item.kind {
        ItemKind::Calc(res) => build_calc_preview(card, res, ctx, theme),
        ItemKind::App { target, source_label } => {
            build_app_preview(card, item, target, source_label, ctx, theme)
        }
        ItemKind::Command(cmd) => build_cmd_preview(card, state, item, *cmd, ctx, theme),
    }
}

fn build_calc_preview(card: Div, res: &MathResult, ctx: &UiContext, theme: &DesignTheme) -> Div {
    let s = &theme.semantic;
    let header = row()
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .child(Text::new("即时计算器").size(11.5).semibold().color(s.text_muted))
        .child(pill_badge("实时求值", s.accent, s.accent_soft));

    let num_size = if res.formatted.len() > 14 { 21.0 } else { 30.0 };
    let mut hero = col()
        .flex_grow(1.0)
        .min_height(0.0)
        .padding_xy(14.0, 16.0)
        .gap(10.0)
        .radius(10.0)
        .justify(Justify::Center)
        .bg(s.code_bg)
        .border(1.0, s.code_border)
        .child(Text::new(res.expr.as_str()).size(12.0).mono().color(s.text_muted).wrap())
        .child(Text::new(res.formatted.as_str()).size(num_size).semibold().color(s.text_primary).wrap());

    if let (Some(hex), Some(bin)) = (&res.hex, &res.bin) {
        hero = hero
            .child(divider(s.hairline, false))
            .child(kv_line(theme, "HEX", hex, s.code_inline_fg))
            .child(kv_line(theme, "BIN", bin, s.tool_fg));
    }

    let mut actions = row().gap(8.0).flex_shrink(0.0).child(
        primary_button(ctx, theme, WidgetId::from_label("btn_exec_calc"), ACT_PRIMARY_EXEC, "↵ 复制结果", None)
            .flex_grow(1.0),
    );
    if res.hex.is_some() {
        actions = actions.child(secondary_button(
            ctx, theme, WidgetId::from_label("btn_copy_hex"), ACT_SECONDARY_COPY, "HEX", false,
        ));
    }
    card.child(header).child(hero).child(actions)
}

fn build_app_preview(
    card: Div,
    item: &SpotlightItem,
    target: &str,
    source_label: &str,
    ctx: &UiContext,
    theme: &DesignTheme,
) -> Div {
    let s = &theme.semantic;
    let (icon_svg, icon_fg, icon_bg) = item_badge_visual(&item.kind, theme);

    let top = row()
        .align(Align::Center)
        .gap(10.0)
        .child(
            row().center().width(38.0).height(38.0).flex_shrink(0.0).radius(9.0).bg(icon_bg)
                .child(ImageSvg::svg_tinted(icon_svg, 19.0, icon_fg)),
        )
        .child(
            col().flex_grow(1.0).min_width(0.0).align(Align::Start).gap(4.0)
                .child(Text::new(item.title.as_str()).size(15.0).semibold().color(s.text_primary).ellipsis())
                .child(pill_badge(source_label, s.text_secondary, s.tab_track_bg)),
        );

    let info = col()
        .flex_grow(1.0)
        .min_height(0.0)
        .padding_all(12.0)
        .gap(9.0)
        .radius(10.0)
        .bg(s.code_bg)
        .border(1.0, s.code_border)
        .clip()
        .child(Text::new("简介").size(11.0).semibold().color(s.text_muted))
        .child(Text::new(item.subtitle.as_str()).size(12.0).color(s.text_secondary).wrap())
        .child(divider(s.hairline, false))
        .child(Text::new("启动路径").size(11.0).semibold().color(s.text_muted))
        .child(Text::new(target).size(11.0).mono().color(s.code_inline_fg).wrap());

    let actions = row()
        .gap(8.0)
        .flex_shrink(0.0)
        .child(
            primary_button(ctx, theme, WidgetId::from_label("btn_exec_app"), ACT_PRIMARY_EXEC, "↵ 启动应用", None)
                .flex_grow(1.0),
        )
        .child(secondary_button(
            ctx, theme, WidgetId::from_label("btn_copy_path"), ACT_SECONDARY_COPY, "复制路径", false,
        ));

    card.child(top).child(info).child(actions)
}

fn build_cmd_preview(
    card: Div,
    state: &SpotlightState,
    item: &SpotlightItem,
    cmd: BuiltinCmd,
    ctx: &UiContext,
    theme: &DesignTheme,
) -> Div {
    let s = &theme.semantic;
    let status_tag = match (cmd, &state.quota_state) {
        (BuiltinCmd::Quota, QuotaState::Loading) => ("查询中...", s.accent),
        (BuiltinCmd::Quota, QuotaState::Ready(_)) => ("已刷新", s.status_success),
        (BuiltinCmd::Quota, QuotaState::Error(_)) => ("异常", s.status_danger),
        _ => ("内建指令", s.tool_fg),
    };

    let header = row()
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .gap(6.0)
        .child(Text::new(item.title.as_str()).size(14.0).semibold().color(s.text_primary).ellipsis())
        .child(pill_badge(status_tag.0, status_tag.1, s.tab_track_bg));

    let code_box = col()
        .flex_grow(1.0)
        .min_height(0.0)
        .padding_all(12.0)
        .radius(10.0)
        .bg(s.code_bg)
        .border(1.0, s.code_border)
        .clip()
        .child(Text::spans(state.command_preview_spans(cmd)).size(11.2).mono().color(s.code_fg).wrap());

    let (primary_lbl, secondary_lbl) = match cmd {
        BuiltinCmd::Quota => ("↵ 实时查询配额", "复制输出"),
        BuiltinCmd::Uuid => ("↵ 复制 UUID", "换一个"),
        BuiltinCmd::Timestamp => ("↵ 复制时间戳", "复制 ISO"),
        BuiltinCmd::OpenWorkspace => ("↵ 打开工作区", "复制路径"),
    };

    let actions = row()
        .gap(8.0)
        .flex_shrink(0.0)
        .child(
            primary_button(ctx, theme, WidgetId::from_label("btn_exec_cmd"), ACT_PRIMARY_EXEC, primary_lbl, None)
                .flex_grow(1.0),
        )
        .child(secondary_button(
            ctx, theme, WidgetId::from_label("btn_sec_cmd"), ACT_SECONDARY_COPY, secondary_lbl, false,
        ));

    card.child(header).child(code_box).child(actions)
}

fn pill_badge(label: &str, fg: Color, bg: Color) -> Div {
    row()
        .height(20.0)
        .padding_xy(7.0, 0.0)
        .radius(999.0)
        .flex_shrink(0.0)
        .align(Align::Center)
        .bg(bg)
        .child(Text::new(label).size(10.5).mono().color(fg))
}

fn kv_line(theme: &DesignTheme, k: &str, v: &str, val_color: Color) -> Div {
    let s = &theme.semantic;
    row()
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .gap(8.0)
        .child(Text::new(k).size(10.5).mono().semibold().color(s.text_muted))
        .child(Text::new(v).size(11.5).mono().color(val_color).ellipsis())
}
