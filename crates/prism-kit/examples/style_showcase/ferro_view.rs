//! 液态水银磁流体页（3D Rosensweig 磁尖刺 + 液态铬银水银高镜面 + 磁力液桥互动舞台）

use crate::{
    StyleShowcaseApp, ACT_FERRO_FIELD_HIGH, ACT_FERRO_FIELD_LOW, ACT_FERRO_FIELD_MID,
    ACT_FERRO_PULSE, ACT_FERRO_SPIKE_HIGH, ACT_FERRO_SPIKE_LOW, ACT_FERRO_SPIKE_MID,
    ACT_FERRO_STAGE_CLICK, ID_FERRO_FIELD_HIGH, ID_FERRO_FIELD_LOW, ID_FERRO_FIELD_MID,
    ID_FERRO_PULSE, ID_FERRO_SPIKE_HIGH, ID_FERRO_SPIKE_LOW, ID_FERRO_SPIKE_MID, ID_FERRO_STAGE,
};
use prism_core::{col, row, spacer, Align, Div, Justify, Text, UiContext, WidgetId};
use prism_kit::{ferro_button, ferro_panel, ferro_stage, KitIcon};
use prism_math::Color;

fn level_chip(
    id: WidgetId,
    action_tag: u32,
    label: &str,
    active: bool,
) -> Div {
    let (bg, border, fg) = if active {
        (
            Color::from_rgba8(130, 198, 255, 42),
            Color::from_rgba8(146, 212, 255, 138),
            Color::from_rgba8(236, 246, 255, 255),
        )
    } else {
        (
            Color::from_rgba8(255, 255, 255, 10),
            Color::from_rgba8(255, 255, 255, 24),
            Color::from_rgba8(168, 180, 202, 225),
        )
    };
    row()
        .align(Align::Center)
        .justify(Justify::Center)
        .height(28.0)
        .padding_xy(10.0, 0.0)
        .radius(7.0)
        .bg(bg)
        .border(1.0, border)
        .on_click(id, action_tag)
        .child(Text::new(label).size(12.0).semibold().color(fg))
}

pub fn build_ferro_view(app: &StyleShowcaseApp, ctx: &mut UiContext) -> Div {
    let title_col = Color::from_rgba8(236, 242, 252, 255);
    let sub_col = Color::from_rgba8(152, 166, 190, 230);
    let label_col = Color::from_rgba8(184, 196, 218, 235);

    // 主舞台：超大无遮挡活体磁流体交互区
    let stage = ferro_stage().on_click(ID_FERRO_STAGE, ACT_FERRO_STAGE_CLICK);

    let f_val = app.ferro.field_strength;
    let s_val = app.ferro.spike_sharpness;

    let field_group = row()
        .align(Align::Center)
        .gap(6.0)
        .child(Text::new("磁场强度").size(12.0).color(label_col))
        .child(level_chip(
            ID_FERRO_FIELD_LOW,
            ACT_FERRO_FIELD_LOW,
            "柔和",
            f_val < 0.85,
        ))
        .child(level_chip(
            ID_FERRO_FIELD_MID,
            ACT_FERRO_FIELD_MID,
            "标准",
            (0.85..1.35).contains(&f_val),
        ))
        .child(level_chip(
            ID_FERRO_FIELD_HIGH,
            ACT_FERRO_FIELD_HIGH,
            "强磁",
            f_val >= 1.35,
        ));

    let spike_group = row()
        .align(Align::Center)
        .gap(6.0)
        .child(Text::new("尖刺锐度").size(12.0).color(label_col))
        .child(level_chip(
            ID_FERRO_SPIKE_LOW,
            ACT_FERRO_SPIKE_LOW,
            "平缓",
            s_val < 0.85,
        ))
        .child(level_chip(
            ID_FERRO_SPIKE_MID,
            ACT_FERRO_SPIKE_MID,
            "立体",
            (0.85..1.35).contains(&s_val),
        ))
        .child(level_chip(
            ID_FERRO_SPIKE_HIGH,
            ACT_FERRO_SPIKE_HIGH,
            "锋利",
            s_val >= 1.35,
        ));

    let bottom_bar = ferro_panel()
        .width_full()
        .justify(Justify::SpaceBetween)
        .child(
            col()
                .gap(2.0)
                .child(Text::new("液态水银磁流体").size(14.0).semibold().color(title_col))
                .child(
                    Text::new("鼠标靠近自动拉出磁力液桥并长出立体尖刺，点击画面激起金属驻波")
                        .size(11.5)
                        .color(sub_col),
                ),
        )
        .child(spacer())
        .child(field_group)
        .child(spike_group)
        .child(ferro_button(
            ctx,
            ID_FERRO_PULSE,
            ACT_FERRO_PULSE,
            "释放脉冲磁场",
            Some(KitIcon::Activity),
            true,
        ));

    col()
        .flex_grow(1.0)
        .width_full()
        .height_full()
        .gap(12.0)
        .child(stage)
        .child(bottom_bar)
}
