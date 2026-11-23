//! 宣纸滴墨晕染页（纯 GPU 宣纸纤维毛细扩散 + 东方极简留白排版）

use crate::{
    StyleShowcaseApp, ACT_XUAN_CLEAR, ACT_XUAN_DROP_BLACK, ACT_XUAN_DROP_RED, ACT_XUAN_INK_BLACK,
    ACT_XUAN_INK_RED, ACT_XUAN_WET_HIGH, ACT_XUAN_WET_MID, DRAG_XUAN_BRUSH, ID_XUAN_CANVAS,
    ID_XUAN_CLEAR, ID_XUAN_DROP_BLACK, ID_XUAN_DROP_RED, ID_XUAN_INK_BLACK, ID_XUAN_INK_RED,
    ID_XUAN_WET_HIGH, ID_XUAN_WET_MID,
};
use prism_core::{col, row, spacer, Align, Div, Justify, Text, UiContext, WidgetFxMode};
use prism_kit::{xuan_card, xuan_ink_button, xuan_seal_button, InkColor, KitIcon};
use prism_math::Color;

pub fn build_xuan_view(app: &StyleShowcaseApp, ctx: &mut UiContext) -> Div {
    let ink_dark = Color::from_rgba8(30, 29, 26, 255);
    let ink_muted = Color::from_rgba8(102, 96, 86, 235);
    let ink_faint = Color::from_rgba8(136, 128, 114, 210);
    let seal_red = Color::from_rgba8(178, 44, 34, 255);
    let divider_col = Color::from_rgba8(44, 41, 36, 28);

    // 左侧大片透气宣纸挥毫区（留白高达 75%，绝不遮挡水墨晕染主角）
    let canvas_area = col()
        .width(0.0)
        .min_width(0.0)
        .flex_grow(1.0)
        .height_full()
        .justify(Justify::End)
        .padding_xy(6.0, 4.0)
        .on_drag(ID_XUAN_CANVAS, DRAG_XUAN_BRUSH)
        .child(
            row()
                .align(Align::Center)
                .gap(10.0)
                .child(
                    row()
                        .padding_xy(9.0, 4.0)
                        .radius(999.0)
                        .bg(Color::from_rgba8(250, 246, 238, 185))
                        .border(1.0, Color::from_rgba8(44, 41, 36, 32))
                        .child(
                            Text::new("按住鼠标在宣纸上拖动挥毫 · 墨汁顺纤维自然晕染沉淀")
                                .size(11.5)
                                .color(ink_muted),
                        ),
                ),
        );

    // 右侧精简书卷控制栏
    let is_black = app.xuan_brush.ink_color == InkColor::HuizhouBlack;
    let is_high_wet = app.xuan_brush.wetness >= 0.90;

    let seal_mark = row()
        .width(28.0)
        .height(28.0)
        .align(Align::Center)
        .justify(Justify::Center)
        .radius(5.0)
        .bg(seal_red)
        .widget_fx(WidgetFxMode::XuanSeal(0.92))
        .child(
            Text::new("墨")
                .size(13.5)
                .semibold()
                .color(Color::from_rgba8(252, 247, 238, 255)),
        );

    let drop_row = row()
        .gap(8.0)
        .child(
            xuan_ink_button(
                ctx,
                ID_XUAN_DROP_BLACK,
                ACT_XUAN_DROP_BLACK,
                "滴浓墨",
                Some(KitIcon::Plus),
                true,
            )
            .width(0.0)
            .min_width(0.0)
            .flex_grow(1.0),
        )
        .child(
            xuan_seal_button(
                ctx,
                ID_XUAN_DROP_RED,
                ACT_XUAN_DROP_RED,
                "落朱砂",
                Some(KitIcon::Sparkles),
                true,
            )
            .width(0.0)
            .min_width(0.0)
            .flex_grow(1.0),
        );

    let brush_color_row = row()
        .gap(8.0)
        .child(
            xuan_ink_button(
                ctx,
                ID_XUAN_INK_BLACK,
                ACT_XUAN_INK_BLACK,
                "徽墨",
                None,
                is_black,
            )
            .width(0.0)
            .min_width(0.0)
            .flex_grow(1.0),
        )
        .child(
            xuan_seal_button(
                ctx,
                ID_XUAN_INK_RED,
                ACT_XUAN_INK_RED,
                "朱砂",
                None,
                !is_black,
            )
            .width(0.0)
            .min_width(0.0)
            .flex_grow(1.0),
        );

    let wet_row = row()
        .gap(8.0)
        .child(
            xuan_ink_button(
                ctx,
                ID_XUAN_WET_HIGH,
                ACT_XUAN_WET_HIGH,
                "生宣 · 润晕",
                None,
                is_high_wet,
            )
            .width(0.0)
            .min_width(0.0)
            .flex_grow(1.0),
        )
        .child(
            xuan_ink_button(
                ctx,
                ID_XUAN_WET_MID,
                ACT_XUAN_WET_MID,
                "半熟 · 适中",
                None,
                !is_high_wet,
            )
            .width(0.0)
            .min_width(0.0)
            .flex_grow(1.0),
        );

    let status_line = row()
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .padding_xy(2.0, 2.0)
        .child(
            Text::new(format!("已落墨 {} 次", app.xuan_brush.drop_count()))
                .size(12.0)
                .color(ink_muted),
        )
        .child(
            Text::new(format!("当前画笔 · {}", app.xuan_brush.ink_color.label_zh()))
                .size(12.0)
                .semibold()
                .color(if is_black { ink_dark } else { seal_red }),
        );

    let control_card = xuan_card()
        .width(276.0)
        .child(
            row()
                .align(Align::Center)
                .gap(10.0)
                .child(seal_mark)
                .child(
                    col()
                        .gap(2.0)
                        .child(Text::new("宣纸滴墨晕染").size(15.5).semibold().color(ink_dark))
                        .child(Text::new("手工暖白宣纸 · 毛细渗墨").size(11.5).color(ink_faint)),
                ),
        )
        .child(
            Text::new("墨汁落纸后会顺着纤维丝丝缕缕渗开，外圈泛起淡灰水痕，再慢慢沉淀成干墨。")
                .size(12.5)
                .wrap()
                .color(ink_muted),
        )
        .child(drop_row)
        .child(col().height(1.0).width_full().bg(divider_col))
        .child(
            col()
                .gap(7.0)
                .child(Text::new("画笔墨色").size(12.0).semibold().color(ink_dark))
                .child(brush_color_row),
        )
        .child(
            col()
                .gap(7.0)
                .child(Text::new("纸面润度").size(12.0).semibold().color(ink_dark))
                .child(wet_row),
        )
        .child(col().height(1.0).width_full().bg(divider_col))
        .child(status_line)
        .child(
            xuan_ink_button(
                ctx,
                ID_XUAN_CLEAR,
                ACT_XUAN_CLEAR,
                "换一张新宣纸",
                Some(KitIcon::RefreshCw),
                false,
            )
            .width_full(),
        );

    let right_col = col()
        .width(276.0)
        .height_full()
        .justify(Justify::Center)
        .child(control_card)
        .child(spacer().height(24.0));

    row()
        .flex_grow(1.0)
        .width_full()
        .height_full()
        .gap(18.0)
        .child(canvas_area)
        .child(right_col)
}
