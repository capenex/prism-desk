//! 液态水银磁流体页（中央活体 3D 磁流体舞台 + 右侧与底栏全套液态金属磁流体交互控件）

use crate::{
    StyleShowcaseApp, ACT_FERRO_FIELD_HIGH, ACT_FERRO_FIELD_LOW, ACT_FERRO_FIELD_MID,
    ACT_FERRO_FOLLOW_SW, ACT_FERRO_PULSE, ACT_FERRO_PULSE_SW, ACT_FERRO_RESET,
    ACT_FERRO_STAGE_CLICK, DRAG_FERRO_FIELD, DRAG_FERRO_SPIKE, ID_FERRO_FIELD_HIGH,
    ID_FERRO_FIELD_LOW, ID_FERRO_FIELD_MID, ID_FERRO_FIELD_SLIDER, ID_FERRO_FOLLOW_SW,
    ID_FERRO_PULSE, ID_FERRO_PULSE_SW, ID_FERRO_RESET, ID_FERRO_SPIKE_SLIDER, ID_FERRO_STAGE,
    ID_FERRO_WAVE_BTN,
};
use prism_core::{col, row, spacer, Align, Div, Justify, Text, UiContext};
use prism_kit::{
    ferro_liquid_button, ferro_liquid_slider, ferro_liquid_switch, ferro_liquid_tabs, ferro_panel,
    ferro_stage, KitIcon,
};
use prism_math::Color;

pub fn build_ferro_view(app: &StyleShowcaseApp, ctx: &mut UiContext) -> Div {
    let title_col = Color::from_rgba8(240, 246, 255, 255);
    let sub_col = Color::from_rgba8(156, 170, 194, 232);
    let label_col = Color::from_rgba8(204, 216, 236, 240);
    let accent_col = Color::from_rgba8(124, 210, 255, 255);
    let divider_col = Color::from_rgba8(190, 212, 240, 26);

    // 左侧大舞台：无遮挡活体 3D 磁流体交互区
    let stage = ferro_stage().on_click(ID_FERRO_STAGE, ACT_FERRO_STAGE_CLICK);

    let f_val = app.ferro.field_strength;
    let s_val = app.ferro.spike_sharpness;
    let f_norm = ((f_val - 0.40) / 1.40).clamp(0.0, 1.0);
    let s_norm = ((s_val - 0.30) / 1.50).clamp(0.0, 1.0);
    let tab_idx = if f_val < 0.85 {
        0
    } else if f_val < 1.35 {
        1
    } else {
        2
    };

    let mode_tabs = ferro_liquid_tabs(
        ctx,
        &[
            (ID_FERRO_FIELD_LOW, ACT_FERRO_FIELD_LOW, "柔和"),
            (ID_FERRO_FIELD_MID, ACT_FERRO_FIELD_MID, "标准"),
            (ID_FERRO_FIELD_HIGH, ACT_FERRO_FIELD_HIGH, "强磁"),
        ],
        tab_idx,
    );

    let field_slider_block = col()
        .gap(6.0)
        .child(
            row()
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .child(Text::new("磁场拉力").size(12.0).semibold().color(label_col))
                .child(
                    Text::new(format!("{}%", (f_norm * 100.0).round() as u32))
                        .mono()
                        .size(12.0)
                        .semibold()
                        .color(accent_col),
                ),
        )
        .child(ferro_liquid_slider(
            ctx,
            ID_FERRO_FIELD_SLIDER,
            DRAG_FERRO_FIELD,
            f_norm,
            252.0,
        ));

    let spike_slider_block = col()
        .gap(6.0)
        .child(
            row()
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .child(Text::new("尖刺锐度").size(12.0).semibold().color(label_col))
                .child(
                    Text::new(format!("{}%", (s_norm * 100.0).round() as u32))
                        .mono()
                        .size(12.0)
                        .semibold()
                        .color(accent_col),
                ),
        )
        .child(ferro_liquid_slider(
            ctx,
            ID_FERRO_SPIKE_SLIDER,
            DRAG_FERRO_SPIKE,
            s_norm,
            252.0,
        ));

    let switches_block = col()
        .gap(10.0)
        .child(
            row()
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .child(
                    col()
                        .gap(1.0)
                        .child(Text::new("磁铁光标跟随").size(12.5).semibold().color(title_col))
                        .child(Text::new("靠近控件边缘自动立起磁刺").size(11.0).color(sub_col)),
                )
                .child(ferro_liquid_switch(
                    ctx,
                    ID_FERRO_FOLLOW_SW,
                    ACT_FERRO_FOLLOW_SW,
                    app.ferro_magnet_follow,
                )),
        )
        .child(
            row()
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .child(
                    col()
                        .gap(1.0)
                        .child(Text::new("脉冲驻波增强").size(12.5).semibold().color(title_col))
                        .child(Text::new("点击时沿液面激起高光波环").size(11.0).color(sub_col)),
                )
                .child(ferro_liquid_switch(
                    ctx,
                    ID_FERRO_PULSE_SW,
                    ACT_FERRO_PULSE_SW,
                    app.ferro_auto_pulse,
                )),
        );

    let action_row = row()
        .gap(10.0)
        .child(
            ferro_liquid_button(
                ctx,
                ID_FERRO_PULSE,
                ACT_FERRO_PULSE,
                "释放脉冲",
                Some(KitIcon::Activity),
                true,
            )
            .width(0.0)
            .min_width(0.0)
            .flex_grow(1.15),
        )
        .child(
            ferro_liquid_button(
                ctx,
                ID_FERRO_RESET,
                ACT_FERRO_RESET,
                "恢复默认",
                Some(KitIcon::RefreshCw),
                false,
            )
            .width(0.0)
            .min_width(0.0)
            .flex_grow(0.85),
        );

    // 右侧独立液态金属操控面板
    let right_deck = col()
        .width(292.0)
        .padding_xy(20.0, 18.0)
        .gap(14.0)
        .radius(16.0)
        .bg(Color::from_rgba8(18, 22, 31, 232))
        .border(1.0, Color::from_rgba8(190, 212, 240, 42))
        .shadow(22.0, 8.0, Color::from_rgba8(0, 0, 0, 130))
        .child(
            col()
                .gap(3.0)
                .child(Text::new("液态金属控件台").size(15.0).semibold().color(title_col))
                .child(
                    Text::new("按钮、开关、滑块与分段栏均为实时水银材质")
                        .size(11.5)
                        .color(sub_col),
                ),
        )
        .child(
            col()
                .gap(6.0)
                .child(Text::new("磁场档位").size(12.0).semibold().color(label_col))
                .child(mode_tabs),
        )
        .child(col().height(1.0).width_full().bg(divider_col))
        .child(field_slider_block)
        .child(spike_slider_block)
        .child(col().height(1.0).width_full().bg(divider_col))
        .child(switches_block)
        .child(spacer())
        .child(action_row);

    let main_row = row()
        .flex_grow(1.0)
        .width_full()
        .gap(14.0)
        .align(Align::Stretch)
        .child(stage)
        .child(right_deck);

    // 底部极简提示与一键脉冲条
    let bottom_bar = ferro_panel()
        .width_full()
        .justify(Justify::SpaceBetween)
        .child(
            row()
                .align(Align::Center)
                .gap(10.0)
                .child(Text::new("液态水银磁流体").size(13.5).semibold().color(title_col))
                .child(
                    Text::new("鼠标划过舞台拉出银亮液桥，滑过右侧按钮与滑块珠可见实时磁尖刺跟随立起")
                        .size(11.5)
                        .color(sub_col),
                ),
        )
        .child(
            row()
                .align(Align::Center)
                .gap(10.0)
                .child(
                    Text::new(format!("磁力 {:.2}x · 尖刺 {:.2}x", f_val, s_val))
                        .mono()
                        .size(11.5)
                        .color(accent_col),
                )
                .child(ferro_liquid_button(
                    ctx,
                    ID_FERRO_WAVE_BTN,
                    ACT_FERRO_PULSE,
                    "激发磁波",
                    Some(KitIcon::Sparkles),
                    true,
                )),
        );

    col()
        .flex_grow(1.0)
        .width_full()
        .height_full()
        .gap(12.0)
        .child(main_row)
        .child(bottom_bar)
}
