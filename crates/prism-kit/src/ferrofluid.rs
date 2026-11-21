//! 液态水银磁流体（Ferrofluid）3D 物理交互与组件库
//!
//! 搭配引擎 `Div::ferrofluid_stage(true)` 与 `ferrofluid.hlsli`（3D Rosensweig 磁尖刺 + 液态铬银水银高镜面着色）：
//! - `FerrofluidState`：磁铁光标吸引动力学、卫星水银珠拉丝液桥、脉冲磁场驻波震荡；
//! - `ferro_backdrop`：深邃哑光工业黑灰棚拍背景；
//! - `ferro_panel` / `ferro_button` / `ferro_stage`：工业极简金属控件与交互舞台。

use crate::icons::{kit_icon, KitIcon};
use prism_core::{
    row, Align, ClickPulseSpec, Div, Justify, MetaballFieldSpec, MetaballOrb, SceneBackdrop, Text,
    UiContext, WidgetFxMode, WidgetId, MAX_METABALLS,
};
use prism_math::{Color, LogicalPx, PhysicalPx, Point, Rect, ScaleFactor, SpringConfig};

const SATELLITE_COUNT: usize = 4;

/// 磁流体多水银珠磁力吸引与脉冲震荡物理状态器
#[derive(Debug, Clone)]
pub struct FerrofluidState {
    /// 磁场强度（`0.4..=1.8`，影响拉丝吸引幅度与液桥柔度）
    pub field_strength: f32,
    /// 3D Rosensweig 磁尖刺锐度（`0.3..=1.8`）
    pub spike_sharpness: f32,
    pub time_secs: f32,
    pointer_rel: Option<[f32; 2]>,
    magnet_pull: f32,
    pulse_energy: f32,
    pulse_progress: f32,
    pulse_origin_phys: Option<[f32; 2]>,
    sat_pos: [[f32; 2]; SATELLITE_COUNT],
    sat_vel: [[f32; 2]; SATELLITE_COUNT],
}

impl Default for FerrofluidState {
    fn default() -> Self {
        Self::new()
    }
}

impl FerrofluidState {
    pub fn new() -> Self {
        Self {
            field_strength: 1.10,
            spike_sharpness: 1.15,
            time_secs: 0.8,
            pointer_rel: None,
            magnet_pull: 0.0,
            pulse_energy: 0.0,
            pulse_progress: 1.0,
            pulse_origin_phys: None,
            sat_pos: [
                [84.0, -34.0],
                [-88.0, -28.0],
                [68.0, 62.0],
                [-72.0, 56.0],
            ],
            sat_vel: [[0.0; 2]; SATELLITE_COUNT],
        }
    }

    /// 更新光标在磁流体舞台上的逻辑坐标（相对于舞台中心）
    pub fn set_pointer_logical(
        &mut self,
        pointer: Option<Point<LogicalPx>>,
        stage_rect: Rect<LogicalPx>,
    ) {
        let cx = stage_rect.x.0 + stage_rect.width.0 * 0.5;
        let cy = stage_rect.y.0 + stage_rect.height.0 * 0.5;
        self.pointer_rel = pointer.map(|p| {
            let rx = (p.x.0 - cx).clamp(-stage_rect.width.0 * 0.55, stage_rect.width.0 * 0.55);
            let ry = (p.y.0 - cy).clamp(-stage_rect.height.0 * 0.55, stage_rect.height.0 * 0.55);
            [rx, ry]
        });
    }

    /// 触发一次脉冲磁场（在点击处或舞台中心激起液态金属高能驻波与尖刺爆发）
    pub fn trigger_pulse(
        &mut self,
        origin_logical: Option<Point<LogicalPx>>,
        stage_rect: Rect<LogicalPx>,
        scale: ScaleFactor,
    ) {
        let pt = origin_logical.unwrap_or_else(|| {
            Point::new(
                LogicalPx(stage_rect.x.0 + stage_rect.width.0 * 0.5),
                LogicalPx(stage_rect.y.0 + stage_rect.height.0 * 0.5),
            )
        });
        self.pulse_origin_phys = Some([pt.x.0 * scale.0, pt.y.0 * scale.0]);
        self.pulse_progress = 0.0;
        self.pulse_energy = 1.0;

        // 给周围卫星水银珠一个向外的磁冲击初速度，随后由表面张力回拉
        for (i, vel) in self.sat_vel.iter_mut().enumerate() {
            let ang = (i as f32) * core::f32::consts::FRAC_PI_2 + self.time_secs * 0.5;
            vel[0] += ang.cos() * 210.0 * self.field_strength;
            vel[1] += ang.sin() * 210.0 * self.field_strength;
        }
    }

    /// 推进磁流体动力学步进（卫星珠磁吸引 + 弹簧阻尼 + 脉冲衰减）
    pub fn tick(&mut self, dt_secs: f32) {
        let dt = dt_secs.clamp(0.0005, 0.035);
        self.time_secs += dt;
        if self.time_secs > 600.0 {
            self.time_secs -= 600.0;
        }

        if self.pulse_progress < 1.0 {
            self.pulse_progress = (self.pulse_progress + dt * 1.18).min(1.0);
        }
        self.pulse_energy *= (-dt * 2.6).exp();
        if self.pulse_energy < 0.004 {
            self.pulse_energy = 0.0;
        }

        let target_pull = match self.pointer_rel {
            Some([px, py]) => {
                let d = (px * px + py * py).sqrt();
                (1.0 - (d / 340.0).clamp(0.0, 1.0)).powf(0.85)
            }
            None => 0.0,
        };
        let pull_alpha = 1.0 - (-dt * 8.5).exp();
        self.magnet_pull += (target_pull - self.magnet_pull) * pull_alpha;

        let base_angles = [-0.42f32, 2.72, 0.84, -2.35];
        let base_radii = [94.0f32, 102.0, 90.0, 96.0];
        let strength = self.field_strength.clamp(0.35, 1.85);

        for i in 0..SATELLITE_COUNT {
            let orbit_ang = base_angles[i] + self.time_secs * (0.48 + (i as f32) * 0.11);
            let breath = 1.0 + 0.08 * (self.time_secs * 1.9 + i as f32 * 1.4).sin();
            let mut tx = orbit_ang.cos() * base_radii[i] * breath;
            let mut ty = orbit_ang.sin() * (base_radii[i] * 0.78) * breath;

            if let Some([px, py]) = self.pointer_rel {
                let p_dist = (px * px + py * py).sqrt().max(1.0);
                let dir_x = px / p_dist;
                let dir_y = py / p_dist;

                if i == 0 {
                    // 主导磁力拉丝水银珠：直奔光标方向，与主磁流体团拉出丝滑液桥！
                    let reach = (p_dist * 0.78).clamp(86.0, 168.0) * (0.72 + 0.28 * strength);
                    let w = (0.35 + 0.65 * self.magnet_pull).clamp(0.0, 1.0);
                    tx = tx * (1.0 - w) + (dir_x * reach) * w;
                    ty = ty * (1.0 - w) + (dir_y * reach) * w;
                } else if i == 1 {
                    // 伴生侧翼磁珠：偏置 26° 协同形成双尖刺磁力触角
                    let side_ang = dir_y.atan2(dir_x) + 0.46;
                    let reach = (p_dist * 0.64).clamp(78.0, 146.0) * (0.75 + 0.25 * strength);
                    let w = (0.28 + 0.60 * self.magnet_pull).clamp(0.0, 1.0);
                    tx = tx * (1.0 - w) + side_ang.cos() * reach * w;
                    ty = ty * (1.0 - w) + side_ang.sin() * reach * w;
                } else {
                    // 其余卫星珠向磁场方向轻微倾身呼应
                    tx += dir_x * (36.0 * self.magnet_pull * strength);
                    ty += dir_y * (36.0 * self.magnet_pull * strength);
                }
            }

            // 二阶弹簧阻尼更新，保证液态金属厚重丝滑惯性
            let stiffness = if i == 0 { 68.0 } else { 44.0 };
            let damping = if i == 0 { 11.5 } else { 9.5 };
            let ax = (tx - self.sat_pos[i][0]) * stiffness - self.sat_vel[i][0] * damping;
            let ay = (ty - self.sat_pos[i][1]) * stiffness - self.sat_vel[i][1] * damping;
            self.sat_vel[i][0] += ax * dt;
            self.sat_vel[i][1] += ay * dt;
            self.sat_pos[i][0] += self.sat_vel[i][0] * dt;
            self.sat_pos[i][1] += self.sat_vel[i][1] * dt;
        }
    }

    #[inline]
    pub fn magnet_pull(&self) -> f32 {
        self.magnet_pull
    }

    /// 导出给 GPU `MetaballFieldCb` 的实时磁流体水银珠与 3D 尖刺强度
    pub fn to_metaball_spec(
        &self,
        stage_rect: Rect<LogicalPx>,
        scale: ScaleFactor,
    ) -> MetaballFieldSpec {
        let s = scale.0.max(0.5);
        let cx = (stage_rect.x.0 + stage_rect.width.0 * 0.5) * s;
        let cy = (stage_rect.y.0 + stage_rect.height.0 * 0.5) * s;
        let min_dim = stage_rect.width.0.min(stage_rect.height.0).max(160.0);
        let size_k = (min_dim / 460.0).clamp(0.62, 1.25);

        let strength = self.field_strength.clamp(0.35, 1.85);
        let breath = 1.0 + 0.035 * (self.time_secs * 2.1).sin() + 0.07 * self.pulse_energy;

        let mut orbs = [MetaballOrb::default(); MAX_METABALLS];
        // Orb 0：中央厚重液态磁流体主团（向磁铁光标方向略微拉伸椭圆度）
        let (stretch_x, stretch_y) = match self.pointer_rel {
            Some([px, py]) => {
                let len = (px * px + py * py).sqrt().max(1.0);
                let bias = self.magnet_pull * 10.0 * strength;
                ((px.abs() / len) * bias, (py.abs() / len) * bias)
            }
            None => (0.0, 0.0),
        };
        orbs[0] = MetaballOrb {
            center_px: [cx, cy],
            radius_px: [
                (94.0 * size_k * breath + stretch_x) * s,
                (86.0 * size_k * breath + stretch_y) * s,
            ],
        };

        // Orbs 1..=4：受磁力拉扯的伴生水银珠
        let sat_r = [(40.0f32, 36.0f32), (31.0, 29.0), (26.0, 25.0), (23.0, 22.0)];
        for i in 0..SATELLITE_COUNT {
            let (rx, ry) = sat_r[i];
            orbs[i + 1] = MetaballOrb {
                center_px: [
                    cx + self.sat_pos[i][0] * size_k * s,
                    cy + self.sat_pos[i][1] * size_k * s,
                ],
                radius_px: [rx * size_k * s, ry * size_k * s],
            };
        }

        let spike_amp = ((0.62 + 0.68 * self.magnet_pull + 0.85 * self.pulse_energy)
            * self.spike_sharpness.clamp(0.25, 1.9)
            * (0.72 + 0.28 * strength))
            .clamp(0.20, 2.45);

        MetaballFieldSpec {
            count: (1 + SATELLITE_COUNT) as u32,
            smooth_k_px: (76.0 * size_k * (0.85 + 0.25 * strength)) * s,
            tension: (0.45 + 0.45 * self.magnet_pull + 0.25 * self.pulse_energy).clamp(0.0, 1.0),
            ferrofluid_spike_amp: spike_amp,
            orbs,
        }
    }

    /// 导出给 GPU 的脉冲磁场驻波参数（静止时为 `None`）
    pub fn click_pulse_spec(&self) -> Option<ClickPulseSpec> {
        let origin = self.pulse_origin_phys?;
        if self.pulse_progress >= 0.999 {
            return None;
        }
        Some(ClickPulseSpec {
            origin: Point::new(PhysicalPx(origin[0]), PhysicalPx(origin[1])),
            progress: self.pulse_progress,
            strength: (0.95 * (1.0 - self.pulse_progress * 0.25)).clamp(0.0, 1.2),
            color: Color::from_rgba8(130, 215, 255, 255),
        })
    }
}

/// 磁流体深邃哑光工业黑灰棚拍背景
pub fn ferro_backdrop() -> SceneBackdrop {
    SceneBackdrop {
        base_top: Color::from_rgba8(13, 16, 22, 255),
        base_bottom: Color::from_rgba8(20, 24, 33, 255),
        orb_a: Color::from_rgba8(56, 86, 128, 38),
        orb_b: Color::from_rgba8(34, 48, 72, 32),
        orb_c: Color::from_rgba8(74, 88, 124, 24),
        blur_radius_px: 20.0,
        grain_strength: 0.14,
        window_opacity: 1.0,
        saturation_boost: 1.04,
        refraction_scale: 1.0,
        contrast_boost: 1.06,
        curved_glass: 0.0,
        aurora_mesh: 0.0,
        aurora_mood: 0,
        aurora_speed: 0.0,
        wallpaper_key: 0,
        wallpaper_bytes: None,
    }
}

/// 哑光深炭工业金属控制面板容器
pub fn ferro_panel() -> Div {
    Div::row()
        .align(Align::Center)
        .padding_xy(16.0, 11.0)
        .gap(16.0)
        .radius(14.0)
        .bg(Color::from_rgba8(20, 24, 33, 228))
        .border(1.0, Color::from_rgba8(196, 214, 238, 38))
        .shadow(18.0, 6.0, Color::from_rgba8(0, 0, 0, 110))
}

/// 黑亮液态金属按钮
pub fn ferro_button(
    ctx: &mut UiContext,
    id: WidgetId,
    action_tag: u32,
    label: impl Into<String>,
    icon: Option<KitIcon>,
    primary: bool,
) -> Div {
    let hovered = ctx.hovered_widget == Some(id);
    let pressed = ctx.captured_widget == Some(id) && hovered;
    let t = ctx
        .spring_value(
            WidgetId::raw(id.0 ^ 0xFE88_0001),
            if pressed {
                1.25
            } else if hovered {
                1.0
            } else {
                0.0
            },
            SpringConfig::MICRO_HOVER,
        )
        .clamp(0.0, 1.0);

    let (bg_top, bg_bot, border, fg) = if primary {
        (
            Color::from_rgba8(64, 82, 108, 255).lerp_linear(Color::from_rgba8(90, 118, 152, 255), t),
            Color::from_rgba8(26, 33, 46, 255).lerp_linear(Color::from_rgba8(38, 50, 70, 255), t),
            Color::from_rgba8(152, 212, 255, 130),
            Color::from_rgba8(242, 248, 255, 255),
        )
    } else {
        (
            Color::from_rgba8(32, 37, 48, 230).lerp_linear(Color::from_rgba8(46, 54, 70, 240), t),
            Color::from_rgba8(22, 26, 35, 230).lerp_linear(Color::from_rgba8(32, 38, 52, 240), t),
            Color::from_rgba8(196, 214, 238, if hovered { 88 } else { 42 }),
            Color::from_rgba8(216, 226, 242, 240),
        )
    };

    let mut btn = row()
        .align(Align::Center)
        .justify(Justify::Center)
        .gap(6.0)
        .height(34.0)
        .padding_xy(14.0, 0.0)
        .radius(9.0)
        .bg_gradient(bg_top, bg_bot)
        .border(1.0, border)
        .specular_rim(if primary { 0.85 } else { 0.35 })
        .widget_fx(WidgetFxMode::Ferrofluid(if primary {
            (0.88 + 0.12 * t).clamp(0.01, 1.0)
        } else {
            (0.64 + 0.24 * t).clamp(0.01, 1.0)
        }))
        .on_click(id, action_tag);

    if let Some(ic) = icon {
        btn = btn.child(kit_icon(ic, 14.0, fg));
    }
    btn.child(Text::new(label).size(12.5).semibold().color(fg))
}

/// 液态水银磁流体交互舞台容器（开启 GPU `ferrofluid_stage` 与贴地重金属软影）
pub fn ferro_stage() -> Div {
    Div::new()
        .flex_grow(1.0)
        .width_full()
        .height_full()
        .ferrofluid_stage(true)
        .liquid_lens(1.0)
        .specular_rim(1.0)
        .hover_sheen(0.95)
        .shadow(30.0, 14.0, Color::from_rgba8(0, 0, 0, 165))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ferrofluid_state_attracts_toward_magnet_and_pulses() {
        let mut st = FerrofluidState::new();
        let stage = Rect::new(LogicalPx(0.0), LogicalPx(60.0), LogicalPx(1152.0), LogicalPx(520.0));

        // 鼠标移到舞台右上方，步进 40 帧：卫星珠 0 应明显向右上方拉出液桥且 spike_amp 升高
        let magnet = Point::new(LogicalPx(780.0), LogicalPx(220.0));
        st.set_pointer_logical(Some(magnet), stage);
        for _ in 0..40 {
            st.tick(1.0 / 60.0);
        }
        assert!(st.magnet_pull() > 0.25);
        let mb = st.to_metaball_spec(stage, ScaleFactor::new(1.5));
        assert_eq!(mb.count, 5);
        assert!(mb.ferrofluid_spike_amp > 0.8);
        assert!(mb.orbs[1].center_px[0] > mb.orbs[0].center_px[0] + 40.0);

        // 释放脉冲磁场：应产生有效 ClickPulseSpec 且尖刺爆发拉高
        st.trigger_pulse(Some(magnet), stage, ScaleFactor::new(1.5));
        let pulse = st.click_pulse_spec().expect("pulse spec active");
        assert!(pulse.strength > 0.5);
        let mb_pulse = st.to_metaball_spec(stage, ScaleFactor::new(1.5));
        assert!(mb_pulse.ferrofluid_spike_amp > mb.ferrofluid_spike_amp);
    }
}
