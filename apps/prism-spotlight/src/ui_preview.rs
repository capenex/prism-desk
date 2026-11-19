//! 右侧去套娃单层玻璃详情预览区（统一无衬线大字与等宽进制/路径分隔表 + 克制 shadcn 亮底主按钮）

use crate::math_eval::MathResult;
use crate::providers::{BuiltinCmd, ItemKind, SpotlightItem};
use crate::state::{QuotaState, SpotlightState, ACT_PRIMARY_EXEC, ACT_SECONDARY_COPY};
use crate::ui_view::item_badge_visual;
use prism_core::{col, divider, row, Align, Div, ImageSvg, Justify, Text, UiContext, WidgetId};
use prism_kit::theme::DesignTheme;
use prism_math::Color;

pub fn build_preview_pane(state: &SpotlightState, ctx: &UiContext, theme: &DesignTheme) -> Div {
    let s = &theme.semantic;
    let card = col()
        .flex_grow(1.0)
        .min_width(0.0)
        .min_height(0.0)
        .padding_all(16.0)
        .gap(14.0)
        .radius(12.0)
        .bg(s.inspector_bg)
        .backdrop_glass(theme.surface.bubble_glass)
        .specular_rim(theme.surface.specular_rim * 0.85)
        .border(1.0, Color::from_rgba8(255, 255, 255, 22))
        .shadow(14.0, 4.0, s.bubble_shadow.with_alpha(0.36));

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
        .child(Text::new("即时计算器").size(11.5).medium().color(s.text_muted));

    let num_size = if res.formatted.len() > 12 { 25.0 } else { 36.0 };
    let mut body = col()
        .flex_grow(1.0)
        .min_height(0.0)
        .justify(Justify::Center)
        .gap(10.0)
        .child(Text::new(res.expr.as_str()).size(12.5).color(s.text_muted).wrap())
        .child(
            Text::new(res.formatted.as_str())
                .size(num_size)
                .bold()
                .color(s.text_primary)
                .wrap(),
        );

    if let (Some(hex), Some(bin)) = (&res.hex, &res.bin) {
        let kv_table = col()
            .padding_ltrb(0.0, 12.0, 0.0, 0.0)
            .gap(8.0)
            .child(kv_line(theme, "HEX", hex, s.code_inline_fg))
            .child(kv_line(theme, "BIN", bin, s.tool_fg));
        body = body.child(divider(s.hairline, false)).child(kv_table);
    }

    let mut actions = row().gap(8.0).flex_shrink(0.0).child(
        shadcn_primary_btn(ctx, theme, WidgetId::from_label("btn_exec_calc"), ACT_PRIMARY_EXEC, "↵ 复制结果"),
    );
    if res.hex.is_some() {
        actions = actions.child(shadcn_secondary_btn(
            ctx,
            theme,
            WidgetId::from_label("btn_copy_hex"),
            ACT_SECONDARY_COPY,
            "HEX",
        ));
    }
    card.child(header).child(body).child(actions)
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
    let (icon_svg, icon_fg, _icon_bg) = item_badge_visual(&item.kind, theme);

    let top = row()
        .align(Align::Center)
        .gap(12.0)
        .child(
            row()
                .center()
                .width(34.0)
                .height(34.0)
                .flex_shrink(0.0)
                .radius(8.0)
                .bg(Color::from_rgba8(255, 255, 255, 14))
                .border(1.0, Color::from_rgba8(255, 255, 255, 22))
                .child(ImageSvg::svg_tinted(icon_svg, 17.0, icon_fg)),
        )
        .child(
            col()
                .flex_grow(1.0)
                .min_width(0.0)
                .gap(2.0)
                .child(
                    row().height(21.0).min_width(0.0).align(Align::Center).clip().child(
                        Text::new(item.title.as_str())
                            .size(15.0)
                            .semibold()
                            .color(s.text_primary)
                            .ellipsis(),
                    ),
                )
                .child(Text::new(source_label).size(11.5).color(s.text_muted)),
        );

    let info = col()
        .flex_grow(1.0)
        .min_height(0.0)
        .gap(10.0)
        .clip()
        .child(
            col()
                .gap(4.0)
                .child(Text::new("简介").size(11.0).medium().color(s.text_muted))
                .child(Text::new(item.subtitle.as_str()).size(12.5).color(s.text_secondary).wrap()),
        )
        .child(divider(s.hairline, false))
        .child(
            col()
                .gap(4.0)
                .child(Text::new("启动路径").size(11.0).medium().color(s.text_muted))
                .child(Text::new(target).size(11.5).mono().color(s.code_inline_fg).wrap()),
        );

    let actions = row()
        .gap(8.0)
        .flex_shrink(0.0)
        .child(shadcn_primary_btn(
            ctx,
            theme,
            WidgetId::from_label("btn_exec_app"),
            ACT_PRIMARY_EXEC,
            "↵ 启动应用",
        ))
        .child(shadcn_secondary_btn(
            ctx,
            theme,
            WidgetId::from_label("btn_copy_path"),
            ACT_SECONDARY_COPY,
            "复制路径",
        ));

    card.child(top).child(divider(s.hairline, false)).child(info).child(actions)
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
        .gap(8.0)
        .child(
            row().height(20.0).flex_grow(1.0).min_width(0.0).align(Align::Center).clip().child(
                Text::new(item.title.as_str())
                    .size(14.5)
                    .semibold()
                    .color(s.text_primary)
                    .ellipsis(),
            ),
        )
        .child(
            row()
                .align(Align::Center)
                .gap(5.0)
                .flex_shrink(0.0)
                .child(Div::new().width(6.0).height(6.0).radius(3.0).bg(status_tag.1))
                .child(Text::new(status_tag.0).size(11.0).color(s.text_muted)),
        );

    let code_box = col()
        .flex_grow(1.0)
        .min_height(0.0)
        .padding_all(12.0)
        .radius(8.0)
        .bg(Color::from_rgba8(7, 14, 24, 96))
        .border(1.0, Color::from_rgba8(255, 255, 255, 16))
        .clip()
        .child(
            Text::spans(state.command_preview_spans(cmd))
                .size(11.2)
                .mono()
                .color(s.code_fg)
                .wrap(),
        );

    let (primary_lbl, secondary_lbl) = match cmd {
        BuiltinCmd::Quota => ("↵ 实时查询配额", "复制输出"),
        BuiltinCmd::Uuid => ("↵ 复制 UUID", "换一个"),
        BuiltinCmd::Timestamp => ("↵ 复制时间戳", "复制 ISO"),
        BuiltinCmd::OpenWorkspace => ("↵ 打开工作区", "复制路径"),
    };

    let actions = row()
        .gap(8.0)
        .flex_shrink(0.0)
        .child(shadcn_primary_btn(
            ctx,
            theme,
            WidgetId::from_label("btn_exec_cmd"),
            ACT_PRIMARY_EXEC,
            primary_lbl,
        ))
        .child(shadcn_secondary_btn(
            ctx,
            theme,
            WidgetId::from_label("btn_sec_cmd"),
            ACT_SECONDARY_COPY,
            secondary_lbl,
        ));

    card.child(header).child(divider(s.hairline, false)).child(code_box).child(actions)
}

/// shadcn 暗色主题主操作按钮：克制高对比亮面 `#EEF4FA` 底 + `#0B1722` 墨字，摒弃刺眼高饱和霓虹蓝
fn shadcn_primary_btn(
    ctx: &UiContext,
    theme: &DesignTheme,
    id: WidgetId,
    action_tag: u32,
    label: &str,
) -> Div {
    let hov = ctx.is_hovered(id);
    let bg = if hov {
        Color::from_rgba8(255, 255, 255, 255)
    } else {
        Color::from_rgba8(236, 243, 250, 242)
    };
    let ink = Color::from_rgba8(11, 23, 34, 255);
    row()
        .height(32.0)
        .flex_grow(1.0)
        .padding_xy(12.0, 0.0)
        .radius(8.0)
        .center()
        .bg(bg)
        .border(1.0, Color::from_rgba8(255, 255, 255, 110))
        .hover_sheen(theme.surface.hover_sheen * 0.45)
        .on_click(id, action_tag)
        .child(Text::new(label).size(12.5).medium().color(ink))
}

fn shadcn_secondary_btn(
    ctx: &UiContext,
    theme: &DesignTheme,
    id: WidgetId,
    action_tag: u32,
    label: &str,
) -> Div {
    let s = &theme.semantic;
    let hov = ctx.is_hovered(id);
    row()
        .height(32.0)
        .padding_xy(12.0, 0.0)
        .radius(8.0)
        .flex_shrink(0.0)
        .center()
        .bg(if hov {
            Color::from_rgba8(255, 255, 255, 26)
        } else {
            Color::from_rgba8(255, 255, 255, 13)
        })
        .border(1.0, Color::from_rgba8(255, 255, 255, 28))
        .hover_sheen(theme.surface.hover_sheen * 0.6)
        .on_click(id, action_tag)
        .child(Text::new(label).size(12.0).medium().color(s.text_primary))
}

/// 左标签 / 右值对齐表行（值不开启 `.ellipsis()` 避免抢占 flex_grow，保证严格靠右对齐）
fn kv_line(theme: &DesignTheme, k: &str, v: &str, val_color: Color) -> Div {
    let s = &theme.semantic;
    row()
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .gap(12.0)
        .child(Text::new(k).size(11.0).medium().color(s.text_muted))
        .child(Text::new(v).size(12.0).mono().color(val_color))
}
