//! `style_showcase` 共享常量、WidgetId、ActionTag、DragTag 与展示模式定义

use prism_core::WidgetId;

pub const WIN_W: f32 = 1200.0;
pub const WIN_H: f32 = 700.0;

pub const ID_MODE_BENTO: WidgetId = WidgetId(0x9001);
pub const ID_MODE_AURORA: WidgetId = WidgetId(0x9002);
pub const ID_BENTO_THEME_TOGGLE: WidgetId = WidgetId(0x9003);
pub const ID_MODE_XUAN: WidgetId = WidgetId(0x9004);
pub const ID_MODE_FERRO: WidgetId = WidgetId(0x9005);
pub const ID_WIN_MIN: WidgetId = WidgetId(0x9006);
pub const ID_WIN_MAX: WidgetId = WidgetId(0x9007);
pub const ID_WIN_CLOSE: WidgetId = WidgetId(0x9008);
pub const ID_PLAY_TOGGLE: WidgetId = WidgetId(0x9010);
pub const ID_PREV_TRACK: WidgetId = WidgetId(0x9011);
pub const ID_NEXT_TRACK: WidgetId = WidgetId(0x9012);
pub const ID_LIKE_TOGGLE: WidgetId = WidgetId(0x9013);
pub const ID_WAVE_PROGRESS: WidgetId = WidgetId(0x9014);
pub const ID_FOCUS_TOGGLE: WidgetId = WidgetId(0x9020);
pub const ID_FOCUS_RESET: WidgetId = WidgetId(0x9021);
pub const ID_FLOW_TOGGLE: WidgetId = WidgetId(0x9022);
pub const ID_AURORA_SPATIAL_SW: WidgetId = WidgetId(0x9023);
pub const ID_AURORA_SOLAR_SW: WidgetId = WidgetId(0x9024);
pub const ID_AURORA_KP_SLIDER: WidgetId = WidgetId(0x9025);
pub const ID_AURORA_AUDIO_SW: WidgetId = WidgetId(0x9026);
pub const ID_MOOD_BASE: u64 = 0x9030;
pub const ID_XUAN_CANVAS: WidgetId = WidgetId(0x9100);
pub const ID_XUAN_DROP_BLACK: WidgetId = WidgetId(0x9101);
pub const ID_XUAN_DROP_RED: WidgetId = WidgetId(0x9102);
pub const ID_XUAN_INK_BLACK: WidgetId = WidgetId(0x9103);
pub const ID_XUAN_INK_RED: WidgetId = WidgetId(0x9104);
pub const ID_XUAN_WET_HIGH: WidgetId = WidgetId(0x9105);
pub const ID_XUAN_WET_MID: WidgetId = WidgetId(0x9106);
pub const ID_XUAN_CLEAR: WidgetId = WidgetId(0x9107);
pub const ID_FERRO_STAGE: WidgetId = WidgetId(0x9200);
pub const ID_FERRO_FIELD_LOW: WidgetId = WidgetId(0x9201);
pub const ID_FERRO_FIELD_MID: WidgetId = WidgetId(0x9202);
pub const ID_FERRO_FIELD_HIGH: WidgetId = WidgetId(0x9203);
pub const ID_FERRO_FIELD_SLIDER: WidgetId = WidgetId(0x9204);
pub const ID_FERRO_SPIKE_SLIDER: WidgetId = WidgetId(0x9205);
pub const ID_FERRO_FOLLOW_SW: WidgetId = WidgetId(0x9206);
pub const ID_FERRO_PULSE_SW: WidgetId = WidgetId(0x9207);
pub const ID_FERRO_PULSE: WidgetId = WidgetId(0x9208);
pub const ID_FERRO_RESET: WidgetId = WidgetId(0x9209);
pub const ID_FERRO_WAVE_BTN: WidgetId = WidgetId(0x920A);

pub const ACT_MODE_BENTO: u32 = 100;
pub const ACT_MODE_AURORA: u32 = 101;
pub const ACT_BENTO_THEME_TOGGLE: u32 = 102;
pub const ACT_MODE_XUAN: u32 = 103;
pub const ACT_MODE_FERRO: u32 = 104;
pub const ACT_WIN_MIN: u32 = 105;
pub const ACT_WIN_MAX: u32 = 106;
pub const ACT_WIN_CLOSE: u32 = 107;
pub const ACT_PLAY_TOGGLE: u32 = 110;
pub const ACT_PREV_TRACK: u32 = 111;
pub const ACT_NEXT_TRACK: u32 = 112;
pub const ACT_LIKE_TOGGLE: u32 = 113;
pub const ACT_FOCUS_TOGGLE: u32 = 120;
pub const ACT_FOCUS_RESET: u32 = 121;
pub const ACT_FLOW_TOGGLE: u32 = 122;
pub const ACT_AURORA_SPATIAL_SW: u32 = 123;
pub const ACT_AURORA_SOLAR_SW: u32 = 124;
pub const ACT_AURORA_AUDIO_SW: u32 = 125;
pub const ACT_MOOD_BASE: u32 = 130;
pub const ACT_XUAN_DROP_BLACK: u32 = 140;
pub const ACT_XUAN_DROP_RED: u32 = 141;
pub const ACT_XUAN_INK_BLACK: u32 = 142;
pub const ACT_XUAN_INK_RED: u32 = 143;
pub const ACT_XUAN_WET_HIGH: u32 = 144;
pub const ACT_XUAN_WET_MID: u32 = 145;
pub const ACT_XUAN_CLEAR: u32 = 146;
pub const ACT_FERRO_STAGE_CLICK: u32 = 150;
pub const ACT_FERRO_FIELD_LOW: u32 = 151;
pub const ACT_FERRO_FIELD_MID: u32 = 152;
pub const ACT_FERRO_FIELD_HIGH: u32 = 153;
pub const ACT_FERRO_FOLLOW_SW: u32 = 154;
pub const ACT_FERRO_PULSE_SW: u32 = 155;
pub const ACT_FERRO_PULSE: u32 = 157;
pub const ACT_FERRO_RESET: u32 = 158;

pub const DRAG_WAVE_PROGRESS: u32 = 200;
pub const DRAG_XUAN_BRUSH: u32 = 201;
pub const DRAG_AURORA_KP: u32 = 202;
pub const DRAG_FERRO_FIELD: u32 = 203;
pub const DRAG_FERRO_SPIKE: u32 = 204;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShowcaseMode {
    Bento,
    Aurora,
    Xuan,
    Ferro,
}
