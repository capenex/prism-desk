//! 极光流彩（Aurora Mesh）实时 GPU 氛围与交互组件库
//!
//! 搭配 `SceneBackdrop { aurora_mesh: 1.0, .. }` 实时弥散极光 Shader 使用，
//! 所有前端卡片与控件 100% 由 L2 六大冻结原语拼装，零额外 DrawCall 负担：
//! - `AuroraMood`：午夜极光 / 深海潮汐 / 琥珀日落三套色盘与实时场景配置；
//! - `aurora_card`：暗调通透磨砂浮卡（实时透出背后流动光斑 + 顶部 1px 高光边）；
//! - `aurora_pill_button` / `aurora_icon_circle`：二阶弹簧交互微动效按钮；
//! - `aurora_wave_progress`：`ShaderCanvas` 三色渐变流动音频波形进度条 + 实时拖拽；
//! - `aurora_mood_switcher`：三套色盘直观色卡切换器。

use crate::icons::{kit_icon, KitIcon};
use prism_core::{
    col, row, Align, Div, Justify, SceneBackdrop, ShaderCanvas, Text, UiContext, WidgetId,
};
use prism_math::{Color, LogicalPx, Point, Rect, SpringConfig};

/// 极光流彩三套氛围色盘
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AuroraMood {
    /// 午夜极光：天蓝 + 星紫 + 珊瑚粉 + 青绿
    #[default]
    MidnightAurora,
    /// 深海潮汐：青碧 + 钴蓝 + 深靛
    DeepOcean,
    /// 琥珀日落：暖橙 + 玫粉 + 暮紫
    SunsetGlow,
}

impl AuroraMood {
    pub const ALL: [Self; 3] = [Self::MidnightAurora, Self::DeepOcean, Self::SunsetGlow];

    /// 对应 `SceneBackdrop::aurora_mood` 的 GPU 编号（0 / 1 / 2）
    #[inline]
    pub const fn id(self) -> u8 {
        match self {
            Self::MidnightAurora => 0,
            Self::DeepOcean => 1,
            Self::SunsetGlow => 2,
        }
    }

    #[inline]
    pub const fn from_id(id: u8) -> Self {
        match id {
            1 => Self::DeepOcean,
            2 => Self::SunsetGlow,
            _ => Self::MidnightAurora,
        }
    }

    /// 面向普通用户的中文大白话色盘名
    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::MidnightAurora => "午夜极光",
            Self::DeepOcean => "深海潮汐",
            Self::SunsetGlow => "琥珀日落",
        }
    }

    /// 一句话氛围描述
    #[inline]
    pub const fn subtitle(self) -> &'static str {
        match self {
            Self::MidnightAurora => "天蓝与星紫慢流",
            Self::DeepOcean => "静谧海蓝与青碧",
            Self::SunsetGlow => "暖橙与晚霞暮紫",
        }
    }

    /// 色盘 3 主色（用于波形渐变、发光按钮与切换色卡）
    #[inline]
    pub const fn swatches(self) -> [Color; 3] {
        match self {
            Self::MidnightAurora => [
                Color::from_rgba8(56, 189, 248, 255),  // #38BDF8 天蓝
                Color::from_rgba8(168, 85, 247, 255),  // #A855F7 星紫
                Color::from_rgba8(251, 113, 133, 255), // #FB7185 珊瑚粉
            ],
            Self::DeepOcean => [
                Color::from_rgba8(45, 212, 191, 255), // #2DD4BF 青碧
                Color::from_rgba8(59, 130, 246, 255), // #3B82F6 钴蓝
                Color::from_rgba8(99, 102, 241, 255), // #6366F1 深靛
            ],
            Self::SunsetGlow => [
                Color::from_rgba8(249, 115, 22, 255), // #F97316 暖橙
                Color::from_rgba8(236, 72, 153, 255), // #EC4899 玫粉
                Color::from_rgba8(139, 92, 246, 255), // #8B5CF6 暮紫
            ],
        }
    }

    /// 生成驱动 `glass_backdrop.hlsl` 实时弥散极光的 `SceneBackdrop`
    pub fn scene_backdrop(self, speed: f32) -> SceneBackdrop {
        let [c0, c1, c2] = self.swatches();
        let (base_top, base_bottom) = match self {
            Self::MidnightAurora => (
                Color::from_rgba8(8, 12, 28, 255),
                Color::from_rgba8(14, 18, 40, 255),
            ),
            Self::DeepOcean => (
                Color::from_rgba8(5, 14, 28, 255),
                Color::from_rgba8(9, 24, 44, 255),
            ),
            Self::SunsetGlow => (
                Color::from_rgba8(22, 9, 20, 255),
                Color::from_rgba8(32, 12, 26, 255),
            ),
        };
        SceneBackdrop {
            base_top,
            base_bottom,
            orb_a: c0.with_alpha(0.75),
            orb_b: c1.with_alpha(0.70),
            orb_c: c2.with_alpha(0.65),
            blur_radius_px: 24.0,
            grain_strength: 0.20,
            window_opacity: 1.0,
            saturation_boost: 1.14,
            refraction_scale: 1.08,
            contrast_boost: 1.06,
            curved_glass: 0.0,
            aurora_mesh: 1.0,
            aurora_mood: self.id(),
            aurora_speed: if speed.is_finite() {
                speed.clamp(0.0, 4.0)
            } else {
                1.0
            },
            wallpaper_bytes: None,
            wallpaper_key: 0,
        }
    }

    #[inline]
    fn card_tint(self) -> (Color, Color) {
        match self {
            Self::MidnightAurora => (
                Color::from_rgba8(18, 23, 44, 146),
                Color::from_rgba8(11, 15, 31, 174),
            ),
            Self::DeepOcean => (
                Color::from_rgba8(10, 24, 42, 148),
                Color::from_rgba8(7, 16, 30, 176),
            ),
            Self::SunsetGlow => (
                Color::from_rgba8(34, 15, 28, 148),
                Color::from_rgba8(22, 10, 20, 178),
            ),
        }
    }
}

/// 极光暗调磨砂浮卡（实时透出背后流动极光，压稳底色保白字清晰，顶部 1px 高光边）
pub fn aurora_card(mood: AuroraMood, radius: f32) -> Div {
    let (top, bot) = mood.card_tint();
    col()
        .padding_xy(22.0, 20.0)
        .gap(12.0)
        .radius(radius.clamp(12.0, 32.0))
        .bg_gradient(top, bot)
        .border(1.0, Color::from_rgba8(255, 255, 255, 44))
        .shadow(26.0, 12.0, Color::from_rgba8(4, 6, 16, 118))
        .backdrop_glass(0.88)
        .specular_rim(0.74)
        .hover_sheen(0.28)
        .clip()
}

#[inline]
const fn spring_subkey(id: WidgetId, channel: u64) -> WidgetId {
    let mixed = id.0.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    WidgetId::raw(mixed ^ (channel << 48))
}

/// 发光渐变胶囊按钮（二阶弹簧悬停浮起 + 按压缩放，零重排合成）
pub fn aurora_pill_button(
    ctx: &mut UiContext,
    id: WidgetId,
    action_tag: u32,
    label: &str,
    icon: Option<KitIcon>,
    mood: AuroraMood,
    active: bool,
) -> Div {
    let hovered = ctx.is_hovered(id);
    let pressed = ctx.is_captured(id);
    let target_scale = if pressed {
        0.955
    } else if hovered {
        1.032
    } else {
        1.0
    };
    let scale = ctx.spring_value(spring_subkey(id, 91), target_scale, SpringConfig::MICRO_HOVER);
    let [c0, c1, _] = mood.swatches();

    let (bg_top, bg_bot, border, shadow, fg) = if active {
        (
            c0.with_alpha(0.92),
            c1.with_alpha(0.90),
            Color::from_rgba8(255, 255, 255, 118),
            c0.with_alpha(0.38),
            Color::WHITE,
        )
    } else if hovered {
        (
            Color::from_rgba8(255, 255, 255, 42),
            Color::from_rgba8(255, 255, 255, 24),
            Color::from_rgba8(255, 255, 255, 76),
            Color::from_rgba8(4, 6, 18, 64),
            Color::WHITE,
        )
    } else {
        (
            Color::from_rgba8(255, 255, 255, 26),
            Color::from_rgba8(255, 255, 255, 14),
            Color::from_rgba8(255, 255, 255, 46),
            Color::from_rgba8(4, 6, 18, 48),
            Color::from_rgba8(236, 242, 255, 242),
        )
    };

    let mut btn = row()
        .align(Align::Center)
        .justify(Justify::Center)
        .gap(6.0)
        .padding_xy(14.0, 8.0)
        .radius(999.0)
        .bg_gradient(bg_top, bg_bot)
        .border(1.0, border)
        .shadow(16.0, 6.0, shadow)
        .backdrop_glass(if active { 0.25 } else { 0.72 })
        .specular_rim(if active { 0.85 } else { 0.55 })
        .hover_sheen(0.36)
        .visual_scale(scale)
        .on_click(id, action_tag);

    if let Some(ic) = icon {
        btn = btn.child(kit_icon(ic, 14.0, fg));
    }
    btn.child(Text::new(label).size(13.0).semibold().color(fg))
}

/// 通透玻璃圆形按钮（支持 `primary = true` 纯白高光播放主钮变体）
pub fn aurora_icon_circle(
    ctx: &mut UiContext,
    id: WidgetId,
    action_tag: u32,
    icon: KitIcon,
    size_px: f32,
    primary: bool,
    mood: AuroraMood,
) -> Div {
    let hovered = ctx.is_hovered(id);
    let pressed = ctx.is_captured(id);
    let target_scale = if pressed {
        0.92
    } else if hovered {
        1.06
    } else {
        1.0
    };
    let scale = ctx.spring_value(spring_subkey(id, 92), target_scale, SpringConfig::MICRO_HOVER);
    let dim = size_px.clamp(32.0, 68.0);
    let icon_sz = (dim * 0.42).clamp(14.0, 26.0);
    let [c0, _, _] = mood.swatches();

    let (bg_top, bg_bot, border, shadow, fg, glass) = if primary {
        (
            Color::WHITE,
            Color::from_rgba8(236, 244, 255, 255),
            Color::from_rgba8(255, 255, 255, 210),
            c0.with_alpha(0.45),
            Color::from_rgba8(14, 18, 34, 255),
            0.0,
        )
    } else if hovered {
        (
            Color::from_rgba8(255, 255, 255, 50),
            Color::from_rgba8(255, 255, 255, 26),
            Color::from_rgba8(255, 255, 255, 92),
            Color::from_rgba8(4, 8, 22, 68),
            Color::WHITE,
            0.78,
        )
    } else {
        (
            Color::from_rgba8(255, 255, 255, 30),
            Color::from_rgba8(255, 255, 255, 16),
            Color::from_rgba8(255, 255, 255, 56),
            Color::from_rgba8(4, 8, 22, 52),
            Color::from_rgba8(242, 246, 255, 245),
            0.78,
        )
    };

    row()
        .width(dim)
        .height(dim)
        .align(Align::Center)
        .justify(Justify::Center)
        .radius(dim * 0.5)
        .bg_gradient(bg_top, bg_bot)
        .border(1.0, border)
        .shadow(18.0, 6.0, shadow)
        .backdrop_glass(glass)
        .specular_rim(if primary { 0.35 } else { 0.72 })
        .hover_sheen(0.35)
        .visual_scale(scale)
        .on_click(id, action_tag)
        .child(kit_icon(icon, icon_sz, fg))
}

/// 三色渐变流动音频波形进度条配置
#[derive(Debug, Clone, Copy)]
pub struct AuroraWaveProps {
    /// 播放进度 `0.0..=1.0`
    pub progress: f32,
    /// 连续流动相位（秒）
    pub phase_secs: f32,
    /// 音频播放中为 `true`，暂停时振幅自动收平
    pub playing: bool,
    /// 视觉色盘
    pub mood: AuroraMood,
    /// 波形画布高度（默认 `46.0`）
    pub height_px: f32,
}

#[inline]
fn tri_gradient(swatches: [Color; 3], t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    if t <= 0.5 {
        swatches[0].lerp_linear(swatches[1], t * 2.0)
    } else {
        swatches[1].lerp_linear(swatches[2], (t - 0.5) * 2.0)
    }
}

/// 可拖拽的三色渐变流动正弦音频波形进度条（基于 `ShaderCanvas` + `Div::on_drag`）
pub fn aurora_wave_progress(id: WidgetId, drag_tag: u32, props: &AuroraWaveProps) -> Div {
    let progress = if props.progress.is_finite() {
        props.progress.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let phase = if props.phase_secs.is_finite() {
        props.phase_secs
    } else {
        0.0
    };
    let playing = props.playing;
    let swatches = props.mood.swatches();
    let height = if props.height_px.is_finite() {
        props.height_px.clamp(32.0, 96.0)
    } else {
        46.0
    };

    let canvas = ShaderCanvas::new(move |p| {
        let w = p.bounds_logical.width.0.max(40.0);
        let h = p.bounds_logical.height.0.max(24.0);
        let pad_x = 10.0;
        let track_w = (w - pad_x * 2.0).max(20.0);
        let mid_y = h * 0.5;
        let max_amp = (h * 0.42).min(21.0);
        let play_gain = if playing { 1.0 } else { 0.34 };

        // 细微中心基线
        p.draw_line(
            Point::new(LogicalPx(pad_x), LogicalPx(mid_y)),
            Point::new(LogicalPx(pad_x + track_w), LogicalPx(mid_y)),
            1.0,
            Color::from_rgba8(255, 255, 255, 28),
        );

        // 柔和竖向音频微柱律动背景（增强音乐质感）
        let bar_count = 32usize;
        for b in 0..bar_count {
            let bu = (b as f32 + 0.5) / bar_count as f32;
            let bx = pad_x + track_w * bu;
            let env = (bu * core::f32::consts::PI).sin().powf(0.55);
            let pulse = (0.45 + 0.55 * (bu * 17.0 - phase * 3.1).sin().abs()) * env * play_gain;
            let half_h = (max_amp * 0.72 * pulse).max(2.0);
            let col = if bu <= progress {
                tri_gradient(swatches, bu / progress.max(0.08)).with_alpha(0.28)
            } else {
                Color::from_rgba8(226, 232, 240, 26)
            };
            p.draw_line(
                Point::new(LogicalPx(bx), LogicalPx(mid_y - half_h)),
                Point::new(LogicalPx(bx), LogicalPx(mid_y + half_h)),
                2.2,
                col,
            );
        }

        let segs = 56usize;
        let mut prev_pt = Point::new(LogicalPx(pad_x), LogicalPx(mid_y));
        let mut prev_col = swatches[0];

        for i in 0..=segs {
            let u = i as f32 / segs as f32;
            let x = pad_x + track_w * u;
            // 两端渐隐包络 + 多频正弦有机律动
            let env = (u * core::f32::consts::PI).sin().powf(0.65);
            let w1 = (u * 20.0 - phase * 3.8).sin() * 0.58;
            let w2 = (u * 35.0 + phase * 2.4).sin() * 0.28;
            let w3 = (u * 11.0 - phase * 1.9).cos() * 0.22;
            let played_here = u <= progress;
            let local_gain = if played_here {
                play_gain
            } else {
                play_gain * 0.42
            };
            let y = mid_y + (w1 + w2 + w3) * max_amp * env * local_gain;
            let cur_pt = Point::new(LogicalPx(x), LogicalPx(y));
            let cur_col = if played_here {
                tri_gradient(swatches, u / progress.max(0.08))
            } else {
                Color::from_rgba8(226, 232, 240, 82)
            };

            if i > 0 {
                if played_here {
                    // 霓虹外晕底层
                    p.draw_gradient_line(
                        prev_pt,
                        cur_pt,
                        6.0,
                        prev_col.with_alpha(0.24),
                        cur_col.with_alpha(0.24),
                    );
                    // 核心亮线
                    p.draw_gradient_line(prev_pt, cur_pt, 2.6, prev_col, cur_col);
                } else {
                    p.draw_line(prev_pt, cur_pt, 1.8, cur_col);
                }
            }
            prev_pt = cur_pt;
            prev_col = cur_col;
        }

        // 进度拖把圆点（柔光外环 + 亮白核心）
        let thumb_x = pad_x + track_w * progress;
        let thumb_glow = tri_gradient(swatches, progress).with_alpha(0.42);
        p.fill_rounded_rect(
            Rect::<LogicalPx>::from_xywh(thumb_x - 10.0, mid_y - 10.0, 20.0, 20.0),
            10.0,
            thumb_glow,
            thumb_glow,
        );
        p.fill_rounded_rect(
            Rect::<LogicalPx>::from_xywh(thumb_x - 6.0, mid_y - 6.0, 12.0, 12.0),
            6.0,
            Color::WHITE,
            Color::from_rgba8(232, 242, 255, 255),
        );
    })
    .height(height)
    .flex_grow(1.0);

    row()
        .width_full()
        .height(height)
        .align(Align::Center)
        .on_drag(id, drag_tag)
        .child(canvas)
}

/// 三套极光色盘渐变卡片切换器（午夜极光 / 深海潮汐 / 琥珀日落）
pub fn aurora_mood_switcher(
    ctx: &mut UiContext,
    active: AuroraMood,
    base_id: u64,
    base_action_tag: u32,
) -> Div {
    let mut strip = row().gap(10.0).align(Align::Stretch);
    for (idx, mood) in AuroraMood::ALL.iter().copied().enumerate() {
        let is_active = mood == active;
        let wid = WidgetId(base_id + idx as u64);
        let hovered = ctx.is_hovered(wid);
        let pressed = ctx.is_captured(wid);
        let target_scale = if pressed {
            0.96
        } else if hovered {
            1.028
        } else {
            1.0
        };
        let scale = ctx.spring_value(spring_subkey(wid, 93), target_scale, SpringConfig::MICRO_HOVER);
        let [c0, c1, c2] = mood.swatches();

        let (border_w, border_col, card_bg_top, card_bg_bot) = if is_active {
            (
                1.5,
                Color::from_rgba8(255, 255, 255, 210),
                c0.with_alpha(0.28),
                c1.with_alpha(0.22),
            )
        } else if hovered {
            (
                1.0,
                Color::from_rgba8(255, 255, 255, 92),
                Color::from_rgba8(255, 255, 255, 28),
                Color::from_rgba8(255, 255, 255, 14),
            )
        } else {
            (
                1.0,
                Color::from_rgba8(255, 255, 255, 42),
                Color::from_rgba8(255, 255, 255, 16),
                Color::from_rgba8(255, 255, 255, 8),
            )
        };

        // 顶部三色渐进色条
        let swatch_bar = row()
            .gap(4.0)
            .align(Align::Center)
            .child(Div::new().height(8.0).flex_grow(1.0).radius(4.0).bg_gradient(c0, c1))
            .child(Div::new().height(8.0).width(16.0).radius(4.0).bg(c2));

        let mut head = row().align(Align::Center).justify(Justify::SpaceBetween).gap(6.0);
        head = head.child(Text::new(mood.label()).size(13.0).semibold().color(Color::WHITE));
        if is_active {
            head = head.child(kit_icon(KitIcon::Check, 13.0, Color::WHITE));
        }

        let item = col()
            .flex_grow(1.0)
            .padding_xy(12.0, 10.0)
            .gap(6.0)
            .radius(14.0)
            .bg_gradient(card_bg_top, card_bg_bot)
            .border(border_w, border_col)
            .shadow(14.0, 6.0, if is_active { c0.with_alpha(0.32) } else { Color::from_rgba8(0, 0, 0, 42) })
            .backdrop_glass(0.75)
            .specular_rim(if is_active { 0.85 } else { 0.45 })
            .hover_sheen(0.30)
            .visual_scale(scale)
            .on_click(wid, base_action_tag + idx as u32)
            .child(swatch_bar)
            .child(head)
            .child(
                Text::new(mood.subtitle())
                    .size(11.0)
                    .color(Color::from_rgba8(216, 226, 245, 205))
                    .ellipsis(),
            );

        strip = strip.child(item);
    }
    strip
}

#[cfg(test)]
#[path = "aurora_tests.rs"]
mod tests;
