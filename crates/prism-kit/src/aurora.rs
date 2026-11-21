//! 极光流彩（Aurora Curtain）实时 GPU 氛围与交互组件库
//!
//! 搭配 `SceneBackdrop { aurora_mesh: 1.0, .. }` 实时冰岛丝绸极光帷幕 + 星尘散景 Shader 使用，
//! 所有前端卡片与控件 100% 由 L2 六大冻结原语拼装，零额外 DrawCall 负担：
//! - `AuroraMood`：午夜北极光 / 深海荧光 / 鎏金晚霞三套高动态邻近色盘与实时场景配置；
//! - `aurora_card`：清透深色磨砂浮卡（实时透出背后丝绸光幕 + 随色微彩发光边 + 顶部高光）；
//! - `aurora_pill_button` / `aurora_icon_circle`：二阶弹簧交互 + 轻液态光追（`liquid_lens`）发光钮；
//! - `aurora_wave_progress`：`ShaderCanvas` 双层发光极光声波 + 对称渐变频谱柱 + 发光拖把；
//! - `aurora_mood_switcher`：三套色盘直观色卡切换器。

use crate::icons::{kit_icon, KitIcon};
use prism_core::{
    col, row, Align, Div, Justify, SceneBackdrop, ShaderCanvas, Text, UiContext, WidgetFxMode,
    WidgetId,
};
use prism_math::{Color, LogicalPx, Point, Rect, SpringConfig};

/// 极光流彩三套高动态邻近氛围色盘
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AuroraMood {
    /// 午夜北极光：极夜黑蓝底 + 翡翠青绿 -> 电光极光青 -> 冰川星紫
    #[default]
    MidnightAurora,
    /// 深海荧光：深海黑靛底 + 生物荧光青 -> 湛海钴蓝 -> 星海靛蓝
    DeepOcean,
    /// 鎏金晚霞：深邃暮夜紫黑底 + 丝绸玫粉 -> 炽暖琥珀金 -> 梦幻紫罗兰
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

    /// 面向普通用户的中文色盘名
    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::MidnightAurora => "午夜北极光",
            Self::DeepOcean => "深海荧光",
            Self::SunsetGlow => "鎏金晚霞",
        }
    }

    /// 一句话氛围描述
    #[inline]
    pub const fn subtitle(self) -> &'static str {
        match self {
            Self::MidnightAurora => "翡翠青绿与星紫光幕",
            Self::DeepOcean => "生物荧光青与湛海靛",
            Self::SunsetGlow => "丝绸玫粉与炽暖琥珀",
        }
    }

    /// 色盘 3 主色（用于波形渐变、发光描边、液态按钮与切换色卡）
    #[inline]
    pub const fn swatches(self) -> [Color; 3] {
        match self {
            Self::MidnightAurora => [
                Color::from_rgba8(16, 245, 168, 255), // #10F5A8 翡翠青绿
                Color::from_rgba8(0, 216, 255, 255),  // #00D8FF 电光极光青
                Color::from_rgba8(139, 92, 246, 255), // #8B5CF6 冰川星紫
            ],
            Self::DeepOcean => [
                Color::from_rgba8(20, 241, 217, 255), // #14F1D9 生物荧光青
                Color::from_rgba8(37, 99, 235, 255),  // #2563EB 湛海钴蓝
                Color::from_rgba8(99, 102, 241, 255), // #6366F1 星海靛蓝
            ],
            Self::SunsetGlow => [
                Color::from_rgba8(255, 77, 141, 255), // #FF4D8D 丝绸玫粉
                Color::from_rgba8(255, 159, 28, 255), // #FF9F1C 炽暖琥珀金
                Color::from_rgba8(168, 85, 247, 255), // #A855F7 梦幻紫罗兰
            ],
        }
    }

    /// 生成驱动 `aurora_curtain.hlsli` 实时丝绸极光帷幕的 `SceneBackdrop`
    pub fn scene_backdrop(self, speed: f32) -> SceneBackdrop {
        let [c0, c1, c2] = self.swatches();
        let (base_top, base_bottom) = match self {
            Self::MidnightAurora => (
                Color::from_rgba8(4, 7, 18, 255),   // #040712
                Color::from_rgba8(7, 16, 34, 255),  // #071022
            ),
            Self::DeepOcean => (
                Color::from_rgba8(3, 8, 20, 255),   // #030814
                Color::from_rgba8(6, 20, 40, 255),  // #061428
            ),
            Self::SunsetGlow => (
                Color::from_rgba8(13, 7, 22, 255),  // #0D0716
                Color::from_rgba8(23, 11, 34, 255), // #170B22
            ),
        };
        SceneBackdrop {
            base_top,
            base_bottom,
            orb_a: c0.with_alpha(0.82),
            orb_b: c1.with_alpha(0.76),
            orb_c: c2.with_alpha(0.70),
            blur_radius_px: 18.0,
            grain_strength: 0.14,
            window_opacity: 1.0,
            saturation_boost: 1.18,
            refraction_scale: 1.12,
            contrast_boost: 1.08,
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
    fn card_glass_tint(self) -> (Color, Color) {
        // 清透深邃暗玻璃（alpha ~0.38..0.46），让背后翡翠/电光青/鎏金丝绸光幕立体透出且文字锐利
        match self {
            Self::MidnightAurora => (
                Color::from_rgba8(7, 13, 28, 96),
                Color::from_rgba8(4, 9, 22, 120),
            ),
            Self::DeepOcean => (
                Color::from_rgba8(5, 14, 30, 96),
                Color::from_rgba8(3, 9, 22, 120),
            ),
            Self::SunsetGlow => (
                Color::from_rgba8(18, 9, 30, 98),
                Color::from_rgba8(11, 6, 20, 122),
            ),
        }
    }

    #[inline]
    fn active_pill_fill(self) -> (Color, Color) {
        // 高饱和宝石霓虹渐进填充（保持与纯白字体的高对比清晰度 + 外发光璀璨）
        match self {
            Self::MidnightAurora => (
                Color::from_rgba8(10, 152, 134, 232),
                Color::from_rgba8(28, 104, 214, 236),
            ),
            Self::DeepOcean => (
                Color::from_rgba8(12, 146, 158, 232),
                Color::from_rgba8(44, 86, 224, 236),
            ),
            Self::SunsetGlow => (
                Color::from_rgba8(224, 52, 120, 236),
                Color::from_rgba8(212, 112, 24, 236),
            ),
        }
    }
}

/// 极光清透磨砂浮卡（`alpha ~0.35..0.44` 透出背后丝绸光幕 + 旋转多色极光流光绕边 + 光标聚光）
pub fn aurora_card(mood: AuroraMood, radius: f32) -> Div {
    let (top, bot) = mood.card_glass_tint();
    let [c0, c1, _] = mood.swatches();
    let rim_col = c0.lerp_linear(c1, 0.28).with_alpha(0.52);

    col()
        .padding_xy(22.0, 20.0)
        .gap(12.0)
        .radius(radius.clamp(12.0, 32.0))
        .bg_gradient(top, bot)
        .border(1.25, rim_col)
        .shadow(28.0, 12.0, Color::from_rgba8(2, 4, 14, 136))
        .backdrop_glass(0.86)
        .specular_rim(0.95)
        .hover_sheen(0.36)
        .widget_fx(WidgetFxMode::AuroraBeam(0.84))
        .clip()
}

#[inline]
const fn spring_subkey(id: WidgetId, channel: u64) -> WidgetId {
    let mixed = id.0.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    WidgetId::raw(mixed ^ (channel << 48))
}

/// 液态光追霓虹胶囊按钮（激活态叠加 `liquid_lens(0.42)` + 霓虹色盘渐变外柔光 + 二阶弹簧微动效）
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
    let target_scale = if pressed { 0.955 } else if hovered { 1.036 } else { 1.0 };
    let scale = ctx.spring_value(spring_subkey(id, 91), target_scale, SpringConfig::MICRO_HOVER);
    let [c0, c1, _] = mood.swatches();
    let (act_top, act_bot) = mood.active_pill_fill();

    let (bg_top, bg_bot, border, shadow, fg) = if active {
        (
            act_top,
            act_bot,
            c0.lerp_linear(Color::WHITE, 0.42).with_alpha(0.76),
            c0.lerp_linear(c1, 0.35).with_alpha(0.50),
            Color::WHITE,
        )
    } else if hovered {
        (
            Color::from_rgba8(16, 28, 52, 168),
            Color::from_rgba8(10, 18, 36, 184),
            c0.lerp_linear(Color::WHITE, 0.45).with_alpha(0.68),
            c0.with_alpha(0.28),
            Color::WHITE,
        )
    } else {
        (
            Color::from_rgba8(8, 14, 30, 134),
            Color::from_rgba8(5, 10, 22, 158),
            Color::from_rgba8(255, 255, 255, 68),
            Color::from_rgba8(2, 5, 16, 68),
            Color::from_rgba8(240, 246, 255, 248),
        )
    };

    let mut btn = row()
        .align(Align::Center)
        .justify(Justify::Center)
        .gap(6.0)
        .padding_xy(14.0, 8.0)
        .radius(999.0)
        .bg_gradient(bg_top, bg_bot)
        .border(if active { 1.25 } else { 1.0 }, border)
        .shadow(if active { 20.0 } else { 14.0 }, 6.0, shadow)
        .backdrop_glass(if active { 0.38 } else { 0.72 })
        .specular_rim(if active { 0.96 } else { 0.62 })
        .hover_sheen(0.40)
        .visual_scale(scale)
        .on_click(id, action_tag);

    if active {
        btn = btn
            .liquid_lens(0.42)
            .widget_fx(WidgetFxMode::AuroraBeam(0.94));
    } else if hovered {
        btn = btn.widget_fx(WidgetFxMode::AuroraBeam(0.58));
    }
    if let Some(ic) = icon {
        btn = btn.child(kit_icon(ic, 14.0, fg));
    }
    btn.child(Text::new(label).size(13.0).semibold().color(fg))
}

/// 通透玻璃圆形按钮（支持 `primary = true` 液态晶透高光播放主钮变体）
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
    let target_scale = if pressed { 0.92 } else if hovered { 1.065 } else { 1.0 };
    let scale = ctx.spring_value(spring_subkey(id, 92), target_scale, SpringConfig::MICRO_HOVER);
    let dim = size_px.clamp(32.0, 68.0);
    let icon_sz = (dim * 0.42).clamp(14.0, 26.0);
    let [c0, c1, _] = mood.swatches();

    let (bg_top, bg_bot, border, shadow, fg, glass) = if primary {
        (
            Color::WHITE,
            c0.lerp_linear(Color::WHITE, 0.78),
            c0.lerp_linear(Color::WHITE, 0.50).with_alpha(0.92),
            c0.lerp_linear(c1, 0.35).with_alpha(0.56),
            Color::from_rgba8(8, 14, 28, 255),
            0.0,
        )
    } else if hovered {
        (
            c0.with_alpha(0.22),
            Color::from_rgba8(255, 255, 255, 28),
            c0.lerp_linear(Color::WHITE, 0.45).with_alpha(0.66),
            c0.with_alpha(0.28),
            Color::WHITE,
            0.78,
        )
    } else {
        (
            Color::from_rgba8(255, 255, 255, 28),
            Color::from_rgba8(255, 255, 255, 12),
            Color::from_rgba8(255, 255, 255, 58),
            Color::from_rgba8(3, 6, 18, 56),
            Color::from_rgba8(242, 246, 255, 245),
            0.78,
        )
    };

    let mut btn = row()
        .width(dim)
        .height(dim)
        .align(Align::Center)
        .justify(Justify::Center)
        .radius(dim * 0.5)
        .bg_gradient(bg_top, bg_bot)
        .border(if primary { 1.5 } else { 1.0 }, border)
        .shadow(if primary { 22.0 } else { 16.0 }, 6.0, shadow)
        .backdrop_glass(glass)
        .specular_rim(if primary { 0.55 } else { 0.78 })
        .hover_sheen(0.38)
        .visual_scale(scale)
        .on_click(id, action_tag)
        .child(kit_icon(icon, icon_sz, fg));

    if primary {
        btn = btn
            .liquid_lens(0.30)
            .widget_fx(WidgetFxMode::AuroraBeam(0.90));
    }
    btn
}

/// 双层发光极光声波与频谱进度条配置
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
    /// 波形画布高度（默认 `56.0`）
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

/// 可拖拽的双层发光极光声波 + 对称渐变律动频谱柱进度条（基于 `ShaderCanvas` + `Div::on_drag`）
pub fn aurora_wave_progress(id: WidgetId, drag_tag: u32, props: &AuroraWaveProps) -> Div {
    let progress = if props.progress.is_finite() { props.progress.clamp(0.0, 1.0) } else { 0.0 };
    let phase = if props.phase_secs.is_finite() { props.phase_secs } else { 0.0 };
    let playing = props.playing;
    let swatches = props.mood.swatches();
    let ghost_swatches = [swatches[2], swatches[0], swatches[1]];
    let height = if props.height_px.is_finite() { props.height_px.clamp(36.0, 96.0) } else { 56.0 };

    let canvas = ShaderCanvas::new(move |p| {
        let w = p.bounds_logical.width.0.max(40.0);
        let h = p.bounds_logical.height.0.max(24.0);
        let pad_x = 12.0;
        let track_w = (w - pad_x * 2.0).max(20.0);
        let mid_y = h * 0.5;
        let max_amp = (h * 0.44).min(24.0);
        let play_gain = if playing { 1.0 } else { 0.32 };

        // 1. 细微发光中心基线
        p.draw_line(
            Point::new(LogicalPx(pad_x), LogicalPx(mid_y)),
            Point::new(LogicalPx(pad_x + track_w), LogicalPx(mid_y)),
            1.0,
            Color::from_rgba8(255, 255, 255, 30),
        );

        // 2. 密集对称渐变音频频谱柱（随播放时间多频跳动 + 顶端荧光亮点）
        let bar_count = 48usize;
        for b in 0..bar_count {
            let bu = (b as f32 + 0.5) / bar_count as f32;
            let bx = pad_x + track_w * bu;
            let env = (bu * core::f32::consts::PI).sin().powf(0.48);
            let h1 = (bu * 19.0 - phase * 4.4).sin().abs();
            let h2 = (bu * 33.0 + phase * 3.1).cos().abs();
            let h3 = (bu * 9.0 - phase * 2.1).sin().abs();
            let beat = (0.28 + 0.42 * h1 + 0.22 * h2 + 0.18 * h3) * env * play_gain;
            let played_bar = bu <= progress;
            let half_h = (max_amp * 0.88 * beat * if played_bar { 1.0 } else { 0.52 }).max(2.2);

            if played_bar {
                let grad_t = bu / progress.max(0.06);
                let col = tri_gradient(swatches, grad_t);
                let tip_col = col.lerp_linear(Color::WHITE, 0.45).with_alpha(0.86);
                // 上半对称柱（柔光底 -> 亮尖）
                p.draw_gradient_line(
                    Point::new(LogicalPx(bx), LogicalPx(mid_y)),
                    Point::new(LogicalPx(bx), LogicalPx(mid_y - half_h)),
                    2.6,
                    col.with_alpha(0.26),
                    tip_col,
                );
                // 下半对称柱（柔光底 -> 亮尖）
                p.draw_gradient_line(
                    Point::new(LogicalPx(bx), LogicalPx(mid_y)),
                    Point::new(LogicalPx(bx), LogicalPx(mid_y + half_h)),
                    2.6,
                    col.with_alpha(0.26),
                    tip_col,
                );
            } else {
                p.draw_line(
                    Point::new(LogicalPx(bx), LogicalPx(mid_y - half_h)),
                    Point::new(LogicalPx(bx), LogicalPx(mid_y + half_h)),
                    2.0,
                    Color::from_rgba8(218, 230, 250, 34),
                );
            }
        }

        // 3. 副层：半透明柔光重影声波（立体双带交错，营造沉浸极光声场）
        let segs = 60usize;
        let mut prev_g = Point::new(LogicalPx(pad_x), LogicalPx(mid_y));
        let mut prev_gc = ghost_swatches[0];
        for i in 0..=segs {
            let u = i as f32 / segs as f32;
            let x = pad_x + track_w * u;
            let env = (u * core::f32::consts::PI).sin().powf(0.62);
            let gw = (u * 15.0 + phase * 2.9).sin() * 0.56
                + (u * 29.0 - phase * 2.2).cos() * 0.30;
            let played_here = u <= progress;
            let y = mid_y + gw * max_amp * 0.78 * env * if played_here { play_gain } else { play_gain * 0.36 };
            let cur_g = Point::new(LogicalPx(x), LogicalPx(y));
            let cur_gc = tri_gradient(ghost_swatches, u / progress.max(0.08));

            if i > 0 && played_here {
                p.draw_gradient_line(prev_g, cur_g, 7.2, prev_gc.with_alpha(0.16), cur_gc.with_alpha(0.16));
                p.draw_gradient_line(prev_g, cur_g, 2.0, prev_gc.with_alpha(0.54), cur_gc.with_alpha(0.54));
            }
            prev_g = cur_g;
            prev_gc = cur_gc;
        }

        // 4. 主层：高能发光极光粗光带（宽霓虹光晕 + 饱和主体带 + 电光白炽核心）
        let mut prev_pt = Point::new(LogicalPx(pad_x), LogicalPx(mid_y));
        let mut prev_col = swatches[0];
        for i in 0..=segs {
            let u = i as f32 / segs as f32;
            let x = pad_x + track_w * u;
            let env = (u * core::f32::consts::PI).sin().powf(0.58);
            let w1 = (u * 21.0 - phase * 4.2).sin() * 0.56;
            let w2 = (u * 36.0 + phase * 2.7).sin() * 0.28;
            let w3 = (u * 11.0 - phase * 2.0).cos() * 0.22;
            let played_here = u <= progress;
            let local_gain = if played_here { play_gain } else { play_gain * 0.38 };
            let y = mid_y + (w1 + w2 + w3) * max_amp * env * local_gain;
            let cur_pt = Point::new(LogicalPx(x), LogicalPx(y));
            let cur_col = if played_here {
                tri_gradient(swatches, u / progress.max(0.08))
            } else {
                Color::from_rgba8(226, 236, 252, 86)
            };

            if i > 0 {
                if played_here {
                    p.draw_gradient_line(prev_pt, cur_pt, 10.0, prev_col.with_alpha(0.22), cur_col.with_alpha(0.22));
                    p.draw_gradient_line(prev_pt, cur_pt, 4.6, prev_col.with_alpha(0.68), cur_col.with_alpha(0.68));
                    p.draw_gradient_line(
                        prev_pt,
                        cur_pt,
                        2.1,
                        prev_col.lerp_linear(Color::WHITE, 0.32),
                        cur_col.lerp_linear(Color::WHITE, 0.32),
                    );
                } else {
                    p.draw_line(prev_pt, cur_pt, 1.8, cur_col);
                }
            }
            prev_pt = cur_pt;
            prev_col = cur_col;
        }

        // 5. 发光圆点拖把（外层霓虹光晕 + 中层荧光环 + 亮白晶核 + 彩色微瞳）
        let thumb_x = pad_x + track_w * progress;
        let thumb_col = tri_gradient(swatches, progress);
        for &(r, ca, cb) in &[
            (14.0_f32, thumb_col.with_alpha(0.26), thumb_col.with_alpha(0.26)),
            (9.0, thumb_col.with_alpha(0.58), thumb_col.with_alpha(0.58)),
            (6.0, Color::WHITE, Color::from_rgba8(236, 246, 255, 255)),
            (2.4, thumb_col, thumb_col),
        ] {
            p.fill_rounded_rect(Rect::<LogicalPx>::from_xywh(thumb_x - r, mid_y - r, r * 2.0, r * 2.0), r, ca, cb);
        }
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

/// 三套高动态极光色盘渐变卡片切换器（午夜北极光 / 深海荧光 / 鎏金晚霞）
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
            1.032
        } else {
            1.0
        };
        let scale = ctx.spring_value(spring_subkey(wid, 93), target_scale, SpringConfig::MICRO_HOVER);
        let [c0, c1, c2] = mood.swatches();

        let (border_w, border_col, card_bg_top, card_bg_bot) = if is_active {
            (
                1.5,
                c0.lerp_linear(Color::WHITE, 0.45).with_alpha(0.88),
                c0.with_alpha(0.24),
                c1.with_alpha(0.18),
            )
        } else if hovered {
            (
                1.0,
                c0.lerp_linear(Color::WHITE, 0.50).with_alpha(0.55),
                Color::from_rgba8(255, 255, 255, 26),
                Color::from_rgba8(255, 255, 255, 12),
            )
        } else {
            (
                1.0,
                Color::from_rgba8(255, 255, 255, 44),
                Color::from_rgba8(255, 255, 255, 14),
                Color::from_rgba8(255, 255, 255, 6),
            )
        };

        // 顶部三色渐进发光色条
        let swatch_bar = row()
            .gap(4.0)
            .align(Align::Center)
            .child(Div::new().height(8.0).flex_grow(1.2).radius(4.0).bg_gradient(c0, c1))
            .child(Div::new().height(8.0).flex_grow(0.7).radius(4.0).bg_gradient(c1, c2));

        let mut head = row().align(Align::Center).justify(Justify::SpaceBetween).gap(6.0);
        head = head.child(Text::new(mood.label()).size(13.0).semibold().color(Color::WHITE));
        if is_active {
            head = head.child(kit_icon(KitIcon::Check, 13.0, c0.lerp_linear(Color::WHITE, 0.45)));
        }

        let mut item = col()
            .flex_grow(1.0)
            .padding_xy(12.0, 10.0)
            .gap(6.0)
            .radius(14.0)
            .bg_gradient(card_bg_top, card_bg_bot)
            .border(border_w, border_col)
            .shadow(
                if is_active { 18.0 } else { 12.0 },
                6.0,
                if is_active {
                    c0.with_alpha(0.40)
                } else {
                    Color::from_rgba8(0, 0, 0, 44)
                },
            )
            .backdrop_glass(0.75)
            .specular_rim(if is_active { 0.92 } else { 0.48 })
            .hover_sheen(0.32)
            .visual_scale(scale)
            .on_click(wid, base_action_tag + idx as u32)
            .child(swatch_bar)
            .child(head)
            .child(
                Text::new(mood.subtitle())
                    .size(11.0)
                    .color(Color::from_rgba8(220, 232, 250, 215))
                    .ellipsis(),
            );

        if is_active {
            item = item
                .liquid_lens(0.28)
                .widget_fx(WidgetFxMode::AuroraBeam(0.90));
        }

        strip = strip.child(item);
    }
    strip
}

#[cfg(test)]
#[path = "aurora_tests.rs"]
mod tests;
