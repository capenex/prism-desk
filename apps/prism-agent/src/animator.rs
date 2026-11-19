//! 纯 GPU 120Hz 按需动效控制器（二阶临界阻尼弹簧 + HLSL 径向波纹切主题，静止 0.000% CPU）

use prism_core::ThemeTransitionSpec;
use prism_math::{Color, PhysicalPx, Point};

pub const INSPECTOR_EXPANDED_WIDTH: f32 = 296.0;
pub const RIPPLE_DURATION_SECS: f32 = 0.46;

/// 二阶临界阻尼弹簧（支持中途变目标继承速度，收敛后精确锁定零开销）
#[derive(Debug, Clone, Copy)]
pub struct SpringValue {
    position: f32,
    velocity: f32,
    target: f32,
    stiffness: f32,
    damping: f32,
    rest_eps: f32,
    rest_vel: f32,
    settled: bool,
}

impl SpringValue {
    pub const fn new(initial: f32, stiffness: f32, damping: f32, rest_eps: f32, rest_vel: f32) -> Self {
        Self { position: initial, velocity: 0.0, target: initial, stiffness, damping, rest_eps, rest_vel, settled: true }
    }

    #[inline] pub const fn value(&self) -> f32 { self.position }
    #[inline] pub const fn is_active(&self) -> bool { !self.settled }

    pub fn set_target(&mut self, next: f32) {
        if (self.target - next).abs() > 1e-5 || (self.position - next).abs() > self.rest_eps {
            self.target = next;
            self.settled = false;
        }
    }

    pub fn snap_to(&mut self, value: f32) {
        self.position = value;
        self.target = value;
        self.velocity = 0.0;
        self.settled = true;
    }

    /// 瞬移至 `start` 并以临界阻尼滑向 `target`（用于新消息气泡上浮入场）
    pub fn pulse_from(&mut self, start: f32, target: f32) {
        self.position = start;
        self.target = target;
        self.velocity = 0.0;
        self.settled = (start - target).abs() <= self.rest_eps;
    }

    /// 固定最大 2ms 子步半隐式欧拉积分，返回是否仍在运动
    pub fn advance(&mut self, dt_secs: f32) -> bool {
        if self.settled { return false; }
        let mut rem = dt_secs.clamp(0.0, 0.05);
        while rem > 1e-6 {
            let step = rem.min(0.002);
            let accel = -self.stiffness * (self.position - self.target) - self.damping * self.velocity;
            self.velocity += accel * step;
            self.position += self.velocity * step;
            rem -= step;
        }
        if (self.position - self.target).abs() <= self.rest_eps && self.velocity.abs() <= self.rest_vel {
            self.position = self.target;
            self.velocity = 0.0;
            self.settled = true;
            return false;
        }
        true
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RipplePhase { Idle, JustTriggered, CaptureFrame, Running }

/// 纯 GPU HLSL 径向波纹切主题状态机（460ms 丝滑扩散，结束自动返回 `None` 零开销）
#[derive(Debug, Clone, Copy)]
pub struct ThemeRippleState {
    phase: RipplePhase,
    origin: Point<PhysicalPx>,
    ring_color: Color,
    elapsed: f32,
}

impl Default for ThemeRippleState {
    fn default() -> Self {
        Self {
            phase: RipplePhase::Idle,
            origin: Point::new(PhysicalPx(1060.0), PhysicalPx(28.0)),
            ring_color: Color::WHITE,
            elapsed: 0.0,
        }
    }
}

impl ThemeRippleState {
    pub fn trigger(&mut self, origin: Point<PhysicalPx>, ring_color: Color) {
        self.phase = RipplePhase::JustTriggered;
        self.origin = origin;
        self.ring_color = ring_color;
        self.elapsed = 0.0;
    }

    #[inline] pub const fn is_active(&self) -> bool { !matches!(self.phase, RipplePhase::Idle) }

    pub fn advance(&mut self, dt_secs: f32) -> bool {
        let dt = dt_secs.clamp(0.0, 0.05);
        match self.phase {
            RipplePhase::Idle => false,
            RipplePhase::JustTriggered => { self.phase = RipplePhase::CaptureFrame; true }
            RipplePhase::CaptureFrame => {
                self.phase = RipplePhase::Running;
                self.elapsed = dt;
                if self.elapsed >= RIPPLE_DURATION_SECS { self.phase = RipplePhase::Idle; false } else { true }
            }
            RipplePhase::Running => {
                self.elapsed += dt;
                if self.elapsed >= RIPPLE_DURATION_SECS {
                    self.phase = RipplePhase::Idle;
                    self.elapsed = RIPPLE_DURATION_SECS;
                    false
                } else { true }
            }
        }
    }

    pub fn current_spec(&self) -> Option<ThemeTransitionSpec> {
        match self.phase {
            RipplePhase::Idle => None,
            RipplePhase::JustTriggered | RipplePhase::CaptureFrame => Some(ThemeTransitionSpec {
                origin: self.origin, progress: 0.0, ring_color: self.ring_color, capture_prev: true,
            }),
            RipplePhase::Running => {
                let progress = (self.elapsed / RIPPLE_DURATION_SECS).clamp(0.0, 1.0);
                (progress < 1.0).then_some(ThemeTransitionSpec {
                    origin: self.origin, progress, ring_color: self.ring_color, capture_prev: false,
                })
            }
        }
    }
}

/// Prism Coder 统一动效调度器：右侧栏宽度弹簧 + 外观浮窗微位移 + 新消息上浮 + 径向波纹切主题
#[derive(Debug, Clone, Copy)]
pub struct AgentAnimator {
    pub inspector_width: SpringValue,
    pub popover_progress: SpringValue,
    pub newest_msg_offset: SpringValue,
    pub ripple: ThemeRippleState,
}

impl Default for AgentAnimator {
    fn default() -> Self {
        Self {
            inspector_width: SpringValue::new(INSPECTOR_EXPANDED_WIDTH, 320.0, 35.8, 0.35, 1.5),
            popover_progress: SpringValue::new(0.0, 420.0, 41.0, 0.003, 0.015),
            newest_msg_offset: SpringValue::new(0.0, 300.0, 34.6, 0.2, 1.0),
            ripple: ThemeRippleState::default(),
        }
    }
}

impl AgentAnimator {
    pub fn set_inspector_open(&mut self, open: bool) {
        self.inspector_width.set_target(if open { INSPECTOR_EXPANDED_WIDTH } else { 0.0 });
    }
    pub fn snap_inspector_open(&mut self, open: bool) {
        self.inspector_width.snap_to(if open { INSPECTOR_EXPANDED_WIDTH } else { 0.0 });
    }
    pub fn set_popover_open(&mut self, open: bool) {
        self.popover_progress.set_target(if open { 1.0 } else { 0.0 });
    }
    pub fn snap_popover_open(&mut self, open: bool) {
        self.popover_progress.snap_to(if open { 1.0 } else { 0.0 });
    }
    pub fn trigger_new_message_entrance(&mut self) { self.newest_msg_offset.pulse_from(26.0, 0.0); }
    pub fn trigger_theme_ripple(&mut self, origin: Point<PhysicalPx>, ring_color: Color) {
        self.ripple.trigger(origin, ring_color);
    }
    pub fn inspector_visible(&self) -> bool { self.inspector_width.value() >= 1.0 }
    pub fn inspector_width_px(&self) -> f32 { self.inspector_width.value().clamp(0.0, INSPECTOR_EXPANDED_WIDTH) }
    pub fn popover_visible(&self) -> bool { self.popover_progress.value() > 0.02 }
    pub fn popover_t(&self) -> f32 { self.popover_progress.value().clamp(0.0, 1.0) }
    pub fn newest_msg_offset_px(&self) -> f32 { self.newest_msg_offset.value().max(0.0) }
    pub fn theme_transition(&self) -> Option<ThemeTransitionSpec> { self.ripple.current_spec() }

    pub fn advance(&mut self, dt_secs: f32) -> bool {
        let a = self.inspector_width.advance(dt_secs);
        let b = self.popover_progress.advance(dt_secs);
        let c = self.newest_msg_offset.advance(dt_secs);
        let d = self.ripple.advance(dt_secs);
        a || b || c || d
    }

    pub fn is_active(&self) -> bool {
        self.inspector_width.is_active()
            || self.popover_progress.is_active()
            || self.newest_msg_offset.is_active()
            || self.ripple.is_active()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_ripple_captures_first_frame_then_completes_at_460ms() {
        let mut ripple = ThemeRippleState::default();
        assert!(!ripple.is_active() && ripple.current_spec().is_none());
        let origin = Point::new(PhysicalPx(900.0), PhysicalPx(40.0));
        ripple.trigger(origin, Color::from_rgba8(2, 132, 199, 255));
        assert!(ripple.advance(0.008));
        let s0 = ripple.current_spec().expect("capture frame spec");
        assert!(s0.capture_prev && s0.progress == 0.0 && s0.origin == origin);
        assert!(ripple.advance(0.016));
        let s1 = ripple.current_spec().expect("running frame spec");
        assert!(!s1.capture_prev && s1.progress > 0.0 && s1.progress < 0.1);
        for _ in 0..40 { ripple.advance(0.016); }
        assert!(!ripple.is_active() && ripple.current_spec().is_none());
    }

    #[test]
    fn critically_damped_springs_converge_and_stop_animation_pump() {
        let mut anim = AgentAnimator::default();
        assert!(!anim.is_active() && anim.inspector_visible());
        anim.set_inspector_open(false);
        anim.set_popover_open(true);
        anim.trigger_new_message_entrance();
        assert!(anim.is_active());
        for _ in 0..160 { anim.advance(0.008); }
        assert!(!anim.is_active() && !anim.inspector_visible());
        assert_eq!(anim.inspector_width_px(), 0.0);
        assert_eq!(anim.popover_t(), 1.0);
        assert_eq!(anim.newest_msg_offset_px(), 0.0);
    }
}
