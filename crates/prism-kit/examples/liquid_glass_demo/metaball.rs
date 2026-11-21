//! Smooth-Min 双水滴液桥融合、拉丝张力与 Rayleigh-Plateau 断裂微珠动力学（逻辑像素空间）
//!
//! - 水滴 A（主水滴）与水滴 B（伴生水滴）各自拥有独立弹簧位置、果冻弹性缩放与拖拽捕获；
//! - 靠近至液桥阈值时，Smooth-Min 隐式场在两滴之间瞬间拉出光滑抗锯齿液桥（Catenoid Bridge）；
//! - 缓慢拉远越过断裂阈值瞬间触发 Rayleigh-Plateau 不稳定性断裂：
//!   主副水滴弹性回弹震荡，同时在断裂颈部生成 3 颗高亮微珠弹跳两下后被表面张力吸回主水滴！

use prism_core::{MetaballFieldSpec, MetaballOrb, MAX_METABALLS};
use prism_math::{ScaleFactor, Spring, SpringConfig};

pub const DROP_A_RX: f32 = 70.0;
pub const DROP_A_RY: f32 = 42.0;
pub const DROP_B_RX: f32 = 56.0;
pub const DROP_B_RY: f32 = 38.0;

const DROP_SPRING: SpringConfig = SpringConfig {
    mass: 1.0,
    stiffness: 245.0,
    damping: 16.5,
    rest_displacement: 0.08,
    rest_velocity: 0.35,
};

const JELLY_SPRING: SpringConfig = SpringConfig {
    mass: 0.85,
    stiffness: 290.0,
    damping: 12.0,
    rest_displacement: 0.002,
    rest_velocity: 0.01,
};

const K_SPRING: SpringConfig = SpringConfig {
    mass: 0.9,
    stiffness: 260.0,
    damping: 18.0,
    rest_displacement: 0.1,
    rest_velocity: 0.5,
};

/// 液桥融合与 Rayleigh-Plateau 断裂阈值（基于边缘间距 gap = dist - (rxA + rxB)）
const BRIDGE_CONNECT_GAP: f32 = 28.0;
const BRIDGE_SNAP_GAP: f32 = 43.5;
const BRIDGE_K_FUSED: f32 = 134.0;
const BRIDGE_K_SEPARATED: f32 = 34.0;

#[derive(Debug, Clone, Copy)]
struct SatelliteBead {
    active: bool,
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    base_r: f32,
    radius: f32,
    age: f32,
    lifetime: f32,
    owner_b: bool,
    bounce_phase: f32,
}

impl Default for SatelliteBead {
    fn default() -> Self {
        Self {
            active: false,
            x: 0.0,
            y: 0.0,
            vx: 0.0,
            vy: 0.0,
            base_r: 0.0,
            radius: 0.0,
            age: 0.0,
            lifetime: 1.0,
            owner_b: false,
            bounce_phase: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChoreoPhase {
    Idle,
    PullingApart,
    HoldingSnap,
    Reuniting,
}

pub struct DualDropletPhysics {
    pub ax: Spring,
    pub ay: Spring,
    pub a_scale: Spring,
    pub a_dragging: bool,
    pub a_grab: (f32, f32),

    pub bx: Spring,
    pub by: Spring,
    pub b_scale: Spring,
    pub b_dragging: bool,
    pub b_grab: (f32, f32),

    pub smooth_k: Spring,
    pub is_bridged: bool,
    pub tension: f32,
    beads: [SatelliteBead; 3],

    choreo: ChoreoPhase,
    choreo_t: f32,
    /// 最近一次断裂或融合事件产生的物理场冲量点（逻辑像素）
    pub pending_wave_impulse: Option<(f32, f32, f32)>,
}

impl DualDropletPhysics {
    pub fn new() -> Self {
        // 初始位置精准落于上方排版大字与代码行交界处，呈半融合液桥态（gap ≈ 20px -> 清晰饱满液桥！）
        Self {
            ax: Spring::with_config(398.0, DROP_SPRING),
            ay: Spring::with_config(196.0, DROP_SPRING),
            a_scale: Spring::with_config(1.0, JELLY_SPRING),
            a_dragging: false,
            a_grab: (0.0, 0.0),

            bx: Spring::with_config(544.0, DROP_SPRING),
            by: Spring::with_config(204.0, DROP_SPRING),
            b_scale: Spring::with_config(1.0, JELLY_SPRING),
            b_dragging: false,
            b_grab: (0.0, 0.0),

            smooth_k: Spring::with_config(BRIDGE_K_FUSED, K_SPRING),
            is_bridged: true,
            tension: 0.32,
            beads: [SatelliteBead::default(); 3],
            choreo: ChoreoPhase::Idle,
            choreo_t: 0.0,
            pending_wave_impulse: None,
        }
    }

    pub fn is_choreo_running(&self) -> bool {
        self.choreo != ChoreoPhase::Idle
    }

    /// 设定初始分离双水滴位置（供电影级演示分镜从分离态慢速拖近吸合液桥）
    pub fn set_separated_start(&mut self, ax: f32, ay: f32, bx: f32, by: f32) {
        self.ax = Spring::with_config(ax, DROP_SPRING);
        self.ay = Spring::with_config(ay, DROP_SPRING);
        self.bx = Spring::with_config(bx, DROP_SPRING);
        self.by = Spring::with_config(by, DROP_SPRING);
        self.a_scale = Spring::with_config(1.0, JELLY_SPRING);
        self.b_scale = Spring::with_config(1.0, JELLY_SPRING);
        self.smooth_k = Spring::with_config(BRIDGE_K_SEPARATED, K_SPRING);
        self.is_bridged = false;
        self.tension = 0.0;
        self.beads = [SatelliteBead::default(); 3];
        self.choreo = ChoreoPhase::Idle;
        self.choreo_t = 0.0;
        self.pending_wave_impulse = None;
    }

    /// 触发一键「融合 ↔ 拉丝断裂 ↔ 弹微珠 ↔ 吸回重融」演示编排
    pub fn trigger_choreography(&mut self) {
        self.a_dragging = false;
        self.b_dragging = false;
        self.choreo = ChoreoPhase::PullingApart;
        self.choreo_t = 0.0;
        self.ax.set_target(378.0);
        self.ay.set_target(194.0);
        self.bx.set_target(516.0);
        self.by.set_target(202.0);
    }

    pub fn start_drag_a(&mut self, px: f32, py: f32) {
        self.choreo = ChoreoPhase::Idle;
        self.a_dragging = true;
        self.a_grab = (
            (px - self.ax.position).clamp(-DROP_A_RX * 0.8, DROP_A_RX * 0.8),
            (py - self.ay.position).clamp(-DROP_A_RY * 0.8, DROP_A_RY * 0.8),
        );
        self.a_scale.set_target(1.055);
        self.a_scale.add_impulse(-0.65);
    }

    pub fn move_drag_a(&mut self, px: f32, py: f32, vp_w: f32, vp_h: f32) {
        let tx = (px - self.a_grab.0).clamp(DROP_A_RX + 24.0, (vp_w - DROP_A_RX - 24.0).max(120.0));
        let ty = (py - self.a_grab.1).clamp(DROP_A_RY + 68.0, (vp_h - DROP_A_RY - 28.0).max(140.0));
        self.ax.set_target(tx);
        self.ay.set_target(ty);
    }

    pub fn end_drag_a(&mut self) {
        self.a_dragging = false;
        self.a_scale.set_target(1.0);
        self.a_scale.add_impulse(1.25);
    }

    pub fn start_drag_b(&mut self, px: f32, py: f32) {
        self.choreo = ChoreoPhase::Idle;
        self.b_dragging = true;
        self.b_grab = (
            (px - self.bx.position).clamp(-DROP_B_RX * 0.8, DROP_B_RX * 0.8),
            (py - self.by.position).clamp(-DROP_B_RY * 0.8, DROP_B_RY * 0.8),
        );
        self.b_scale.set_target(1.06);
        self.b_scale.add_impulse(-0.70);
    }

    pub fn move_drag_b(&mut self, px: f32, py: f32, vp_w: f32, vp_h: f32) {
        let tx = (px - self.b_grab.0).clamp(DROP_B_RX + 24.0, (vp_w - DROP_B_RX - 24.0).max(120.0));
        let ty = (py - self.b_grab.1).clamp(DROP_B_RY + 68.0, (vp_h - DROP_B_RY - 28.0).max(140.0));
        self.bx.set_target(tx);
        self.by.set_target(ty);
    }

    pub fn end_drag_b(&mut self) {
        self.b_dragging = false;
        self.b_scale.set_target(1.0);
        self.b_scale.add_impulse(1.30);
    }

    pub fn has_active_beads(&self) -> bool {
        self.beads.iter().any(|b| b.active)
    }

    pub fn is_animating(&self) -> bool {
        self.choreo != ChoreoPhase::Idle
            || self.has_active_beads()
            || !self.ax.is_settled()
            || !self.ay.is_settled()
            || !self.a_scale.is_settled()
            || !self.bx.is_settled()
            || !self.by.is_settled()
            || !self.b_scale.is_settled()
            || !self.smooth_k.is_settled()
    }

    pub fn tick(&mut self, dt_secs: f32) {
        let dt = dt_secs.clamp(0.0005, 0.04);
        self.advance_choreography(dt);

        let _ = self.ax.advance(dt);
        let _ = self.ay.advance(dt);
        let _ = self.bx.advance(dt);
        let _ = self.by.advance(dt);

        if self.a_dragging {
            let sp = (self.ax.velocity.hypot(self.ay.velocity) / 900.0).min(1.0);
            self.a_scale.set_target(1.03 + sp * 0.05);
        }
        if self.b_dragging {
            let sp = (self.bx.velocity.hypot(self.by.velocity) / 900.0).min(1.0);
            self.b_scale.set_target(1.035 + sp * 0.055);
        }
        let _ = self.a_scale.advance(dt);
        let _ = self.b_scale.advance(dt);

        // 计算双水滴中心距与边缘缝隙（按连线方向椭球有效半径估算）
        let dx = self.bx.position - self.ax.position;
        let dy = self.by.position - self.ay.position;
        let dist = dx.hypot(dy).max(0.001);
        let nx = dx / dist;
        let ny = dy / dist;
        let eff_ra = (DROP_A_RX * nx).hypot(DROP_A_RY * ny) * self.a_scale.position;
        let eff_rb = (DROP_B_RX * nx).hypot(DROP_B_RY * ny) * self.b_scale.position;
        let gap = dist - (eff_ra + eff_rb);

        if self.is_bridged {
            if gap >= BRIDGE_SNAP_GAP {
                // 越过 Rayleigh-Plateau 临界拉丝长度：瞬时断裂 + 弹性回弹 + 颈部弹出 3 颗微珠！
                self.is_bridged = false;
                self.tension = 0.0;
                self.smooth_k.set_target(BRIDGE_K_SEPARATED);
                self.smooth_k.position = BRIDGE_K_SEPARATED + 14.0;

                // 双向表面张力弹性回弹震荡
                self.ax.velocity -= nx * 165.0;
                self.ay.velocity -= ny * 165.0;
                self.bx.velocity += nx * 185.0;
                self.by.velocity += ny * 185.0;
                self.a_scale.add_impulse(-1.45);
                self.b_scale.add_impulse(-1.65);

                // 在断裂颈部（A 右缘与 B 左缘之间）生成 3 颗高亮 Rayleigh-Plateau 微珠
                let p_lip_a = (self.ax.position + nx * eff_ra, self.ay.position + ny * eff_ra);
                let p_lip_b = (self.bx.position - nx * eff_rb, self.by.position - ny * eff_rb);
                let neck_mid_x = 0.5 * (p_lip_a.0 + p_lip_b.0);
                let neck_mid_y = 0.5 * (p_lip_a.1 + p_lip_b.1);
                self.pending_wave_impulse = Some((neck_mid_x, neck_mid_y, 1.55));

                let perp_x = -ny;
                let perp_y = nx;
                // 3 颗沿断裂玻璃丝均匀分离的高亮 Rayleigh-Plateau 卫星微珠
                let specs = [
                    (0.20f32, 8.8f32, -1.0f32, false, 1.08f32, 0.0f32),
                    (0.50f32, 13.0f32, 0.85f32, true, 1.32f32, 1.4f32),
                    (0.80f32, 8.2f32, -0.70f32, true, 1.02f32, 2.7f32),
                ];
                for (slot, &(frac, r, side, owner_b, life, ph)) in self.beads.iter_mut().zip(specs.iter()) {
                    let bx = p_lip_a.0 + (p_lip_b.0 - p_lip_a.0) * frac;
                    let by = p_lip_a.1 + (p_lip_b.1 - p_lip_a.1) * frac;
                    *slot = SatelliteBead {
                        active: true,
                        x: bx,
                        y: by,
                        vx: perp_x * (side * 38.0) + nx * ((frac - 0.5) * 95.0),
                        vy: perp_y * (side * 38.0) + ny * ((frac - 0.5) * 95.0),
                        base_r: r,
                        radius: r,
                        age: 0.0,
                        lifetime: life,
                        owner_b,
                        bounce_phase: ph,
                    };
                }
            } else {
                // 液桥拉丝张力：随间距增大丝滑收紧颈部，提升薄膜镀膜与色散张力
                self.tension = ((gap + 6.0) / (BRIDGE_SNAP_GAP + 6.0)).clamp(0.0, 1.0);
                let target_k = BRIDGE_K_FUSED - self.tension * 18.0;
                self.smooth_k.set_target(target_k);
            }
        } else {
            self.tension = 0.0;
            if gap <= BRIDGE_CONNECT_GAP {
                // 两滴再度靠近至融合阈值：表面张力瞬间合拢拉出液桥！
                self.is_bridged = true;
                self.smooth_k.set_target(BRIDGE_K_FUSED);
                self.a_scale.add_impulse(0.95);
                self.b_scale.add_impulse(1.05);
                let mid_x = 0.5 * (self.ax.position + self.bx.position);
                let mid_y = 0.5 * (self.ay.position + self.by.position);
                self.pending_wave_impulse = Some((mid_x, mid_y, 0.95));
            } else {
                self.smooth_k.set_target(BRIDGE_K_SEPARATED);
            }
        }

        let _ = self.smooth_k.advance(dt);
        self.tick_satellite_beads(dt, nx, ny);
    }

    fn advance_choreography(&mut self, dt: f32) {
        if self.choreo == ChoreoPhase::Idle {
            return;
        }
        self.choreo_t += dt;
        match self.choreo {
            ChoreoPhase::Idle => {}
            ChoreoPhase::PullingApart => {
                // 0.0..1.05s: 从融合态缓慢拉伸至拉丝断裂
                let t = (self.choreo_t / 1.05).clamp(0.0, 1.0);
                let s = t * t * (3.0 - 2.0 * t);
                self.ax.set_target(384.0 - s * 42.0);
                self.ay.set_target(194.0 - s * 6.0);
                self.bx.set_target(524.0 + s * 98.0);
                self.by.set_target(202.0 + s * 8.0);
                if self.choreo_t >= 1.15 {
                    self.choreo = ChoreoPhase::HoldingSnap;
                    self.choreo_t = 0.0;
                }
            }
            ChoreoPhase::HoldingSnap => {
                // 保持观察微珠弹跳并被表面张力吸回
                if self.choreo_t >= 1.10 {
                    self.choreo = ChoreoPhase::Reuniting;
                    self.choreo_t = 0.0;
                }
            }
            ChoreoPhase::Reuniting => {
                // 重新靠近融合形成饱满液桥
                let t = (self.choreo_t / 0.85).clamp(0.0, 1.0);
                let s = t * t * (3.0 - 2.0 * t);
                self.ax.set_target(342.0 + s * 56.0);
                self.ay.set_target(188.0 + s * 8.0);
                self.bx.set_target(622.0 - s * 78.0);
                self.by.set_target(210.0 - s * 6.0);
                if self.choreo_t >= 0.95 {
                    self.choreo = ChoreoPhase::Idle;
                    self.choreo_t = 0.0;
                }
            }
        }
    }

    fn tick_satellite_beads(&mut self, dt: f32, nx: f32, ny: f32) {
        let perp_x = -ny;
        let perp_y = nx;
        for bead in &mut self.beads {
            if !bead.active {
                continue;
            }
            bead.age += dt;
            let u = (bead.age / bead.lifetime).clamp(0.0, 1.0);

            let (tx, ty) = if bead.owner_b {
                (self.bx.position, self.by.position)
            } else {
                (self.ax.position, self.ay.position)
            };

            if u < 0.48 {
                // 前半段：颈部自由弹跳两下（表面张力纵横谐振）
                let osc = (bead.age * 16.5 + bead.bounce_phase).cos() * 160.0 * (1.0 - u);
                bead.vx += perp_x * osc * dt;
                bead.vy += perp_y * osc * dt;
                bead.vx *= (-2.8 * dt).exp();
                bead.vy *= (-2.8 * dt).exp();
                bead.radius = bead.base_r * (1.0 + 0.14 * (bead.age * 22.0 + bead.bounce_phase).sin());
            } else {
                // 后半段：被最近主水滴表面张力加速吸回融合
                let pull = ((u - 0.48) / 0.52).powi(2);
                let to_x = tx - bead.x;
                let to_y = ty - bead.y;
                bead.vx += to_x * (14.0 + 48.0 * pull) * dt;
                bead.vy += to_y * (14.0 + 48.0 * pull) * dt;
                bead.vx *= (-4.5 * dt).exp();
                bead.vy *= (-4.5 * dt).exp();
                bead.radius = bead.base_r * (1.0 - pull * 0.72).max(1.5);

                if to_x.hypot(to_y) < 34.0 || u >= 0.99 {
                    bead.active = false;
                    if bead.owner_b {
                        self.b_scale.add_impulse(0.32);
                    } else {
                        self.a_scale.add_impulse(0.32);
                    }
                    continue;
                }
            }

            bead.x += bead.vx * dt;
            bead.y += bead.vy * dt;
        }
    }

    /// 导出给 `cbuffer MetaballFieldCb : register(b2)` 的物理像素水滴拓扑场
    pub fn build_metaball_spec(&self, scale: ScaleFactor) -> MetaballFieldSpec {
        let s = scale.0;
        let stretch_x = 1.0 + self.tension * 0.11;
        let squash_y = 1.0 - self.tension * 0.05;

        let mut orbs = [MetaballOrb::default(); MAX_METABALLS];
        orbs[0] = MetaballOrb {
            center_px: [self.ax.position * s, self.ay.position * s],
            radius_px: [
                DROP_A_RX * self.a_scale.position * stretch_x * s,
                DROP_A_RY * self.a_scale.position * squash_y * s,
            ],
        };
        orbs[1] = MetaballOrb {
            center_px: [self.bx.position * s, self.by.position * s],
            radius_px: [
                DROP_B_RX * self.b_scale.position * stretch_x * s,
                DROP_B_RY * self.b_scale.position * squash_y * s,
            ],
        };

        let mut count = 2u32;
        for bead in &self.beads {
            if bead.active && (count as usize) < MAX_METABALLS {
                let r = (bead.radius * s).max(2.0);
                orbs[count as usize] = MetaballOrb {
                    center_px: [bead.x * s, bead.y * s],
                    radius_px: [r, r],
                };
                count += 1;
            }
        }

        MetaballFieldSpec {
            count,
            smooth_k_px: self.smooth_k.position * s,
            tension: self.tension,
            ferrofluid_spike_amp: 0.0,
            orbs,
        }
    }
}
