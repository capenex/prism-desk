//! 轻量交互动效状态机（点击高光脉冲 `ClickPulseState` + 分段标签滑块弹簧 `TabSlideState`）

use crate::motion::SpringValue;
use prism_math::{Color, PhysicalPx, Point};

/// 点击高光脉冲总时长（秒）
pub const CLICK_PULSE_DURATION_SECS: f32 = 0.28;

/// 纯 GPU 控件内点击高光脉冲状态机（280ms 扩散衰减，结束自动停泵零开销）
#[derive(Debug, Clone, Copy)]
pub struct ClickPulseState {
    active: bool,
    origin: Point<PhysicalPx>,
    color: Color,
    strength: f32,
    elapsed: f32,
}

impl Default for ClickPulseState {
    fn default() -> Self {
        Self {
            active: false,
            origin: Point::new(PhysicalPx(0.0), PhysicalPx(0.0)),
            color: Color::WHITE,
            strength: 0.0,
            elapsed: 0.0,
        }
    }
}

impl ClickPulseState {
    /// 触发一次新的点击脉冲（覆盖当前进行中的脉冲，从 `progress = 0.0` 重启）
    pub fn trigger(&mut self, origin: Point<PhysicalPx>, color: Color, strength: f32) {
        let clamped = strength.max(0.0);
        if clamped <= 0.005 {
            self.active = false;
            self.strength = 0.0;
            self.elapsed = 0.0;
            return;
        }
        self.active = true;
        self.origin = origin;
        self.color = color;
        self.strength = clamped;
        self.elapsed = 0.0;
    }

    #[inline]
    pub const fn is_active(&self) -> bool {
        self.active
    }

    /// 推进脉冲时间轴，返回是否仍需动画帧
    pub fn advance(&mut self, dt_secs: f32) -> bool {
        if !self.active {
            return false;
        }
        let dt = dt_secs.clamp(0.0, 0.05);
        self.elapsed += dt;
        if self.elapsed >= CLICK_PULSE_DURATION_SECS {
            self.active = false;
            self.elapsed = CLICK_PULSE_DURATION_SECS;
            false
        } else {
            true
        }
    }

    /// 返回当前脉冲参数 `(origin, progress, color, strength)`；空闲时返回 `None`
    pub fn current_params(&self) -> Option<(Point<PhysicalPx>, f32, Color, f32)> {
        if !self.active {
            return None;
        }
        let progress = (self.elapsed / CLICK_PULSE_DURATION_SECS).clamp(0.0, 1.0);
        (progress < 1.0).then_some((self.origin, progress, self.color, self.strength))
    }

    /// 返回可直接透传给 `PrismApplication::click_pulse` 的脉冲渲染规格
    pub fn current_spec(&self) -> Option<prism_core::ClickPulseSpec> {
        let (origin, progress, color, strength) = self.current_params()?;
        Some(prism_core::ClickPulseSpec {
            origin,
            progress,
            color,
            strength,
        })
    }
}

/// 分段药丸标签滑动状态机（快响应临界阻尼弹簧，支持中途连点平滑接管速度）
#[derive(Debug, Clone, Copy)]
pub struct TabSlideState {
    spring: SpringValue,
    target_idx: usize,
}

impl Default for TabSlideState {
    fn default() -> Self {
        Self::new(0)
    }
}

impl TabSlideState {
    /// 创建初始停在 `initial_index` 的分段滑动状态机
    pub const fn new(initial_index: usize) -> Self {
        Self {
            spring: SpringValue::new(initial_index as f32, 460.0, 42.8, 0.005, 0.03),
            target_idx: initial_index,
        }
    }

    /// 设定目标选项卡下标并启动临界阻尼滑动
    pub fn set_index(&mut self, index: usize) {
        self.target_idx = index;
        self.spring.set_target(index as f32);
    }

    /// 立即瞬移至指定选项卡下标（不触发动画）
    pub fn snap_index(&mut self, index: usize) {
        self.target_idx = index;
        self.spring.snap_to(index as f32);
    }

    /// 推进弹簧积分，返回是否仍在滑动
    #[inline]
    pub fn advance(&mut self, dt_secs: f32) -> bool {
        self.spring.advance(dt_secs)
    }

    /// 当前连续浮点位置（例如在 0 -> 2 滑动途中位于 `0.0..=2.0`）
    #[inline]
    pub const fn value(&self) -> f32 {
        self.spring.value()
    }

    /// 当前目标选项卡下标
    #[inline]
    pub const fn target_index(&self) -> usize {
        self.target_idx
    }

    /// 是否仍处于滑动中
    #[inline]
    pub const fn is_active(&self) -> bool {
        self.spring.is_active()
    }
}
