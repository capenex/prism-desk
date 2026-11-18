//! 二阶阻尼谐振子弹簧求解器：m * x'' + c * x' + k * (x - target) = 0
//! 支持中途修改目标值并平滑继承瞬时速度，收敛后精确锁定以驱动 0.0% CPU 休眠。

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringConfig {
    pub mass: f32,
    pub stiffness: f32,
    pub damping: f32,
    pub rest_displacement: f32,
    pub rest_velocity: f32,
}

impl Default for SpringConfig {
    fn default() -> Self {
        // 对齐 assets/themes/*.toml 默认物理参数（zeta ≈ 0.96 准临界阻尼）
        Self {
            mass: 1.0,
            stiffness: 340.0,
            damping: 35.5,
            rest_displacement: 0.002,
            rest_velocity: 0.01,
        }
    }
}

impl SpringConfig {
    pub const MICRO_HOVER: Self = Self {
        mass: 1.0,
        stiffness: 480.0,
        damping: 42.0,
        rest_displacement: 0.002,
        rest_velocity: 0.01,
    };

    pub const PANEL_TRANSITION: Self = Self {
        mass: 1.0,
        stiffness: 280.0,
        damping: 32.0,
        rest_displacement: 0.002,
        rest_velocity: 0.01,
    };

    /// 带弹性过冲的演示弹簧（用于验收台物理连点速度继承直观观测）
    pub const BOUNCY_DEMO: Self = Self {
        mass: 1.0,
        stiffness: 320.0,
        damping: 16.5,
        rest_displacement: 0.002,
        rest_velocity: 0.01,
    };
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spring {
    pub position: f32,
    pub velocity: f32,
    pub target: f32,
    pub config: SpringConfig,
    settled: bool,
}

impl Spring {
    #[inline]
    pub fn new(initial: f32) -> Self {
        Self::with_config(initial, SpringConfig::default())
    }

    #[inline]
    pub const fn with_config(initial: f32, config: SpringConfig) -> Self {
        Self {
            position: initial,
            velocity: 0.0,
            target: initial,
            config,
            settled: true,
        }
    }

    /// 中途修改目标值：平滑保留当前 position 与瞬时 velocity，绝不跳变！
    #[inline]
    pub fn set_target(&mut self, new_target: f32) {
        if (self.target - new_target).abs() > 1e-6 {
            self.target = new_target;
            self.settled = false;
        }
    }

    /// 注入瞬时冲量（用于高频连点物理速度叠加演示）
    #[inline]
    pub fn add_impulse(&mut self, delta_velocity: f32) {
        if delta_velocity.abs() > 1e-6 {
            self.velocity += delta_velocity;
            self.settled = false;
        }
    }

    /// 强制瞬移复位并进入静止态
    #[inline]
    pub fn snap_to(&mut self, value: f32) {
        self.position = value;
        self.target = value;
        self.velocity = 0.0;
        self.settled = true;
    }

    #[inline]
    pub const fn is_settled(&self) -> bool {
        self.settled
    }

    /// 推进 dt 秒，返回动画是否仍在运动（未收敛返回 true）
    pub fn advance(&mut self, dt_secs: f32) -> bool {
        if self.settled {
            return false;
        }

        // 限制极端卡顿帧的 dt，并采用 2ms 固定最大子步半隐式欧拉积分保证无条件数值稳定
        let clamped_dt = dt_secs.clamp(0.0, 0.1);
        if clamped_dt <= 0.0 {
            return !self.settled;
        }

        let inv_mass = 1.0 / self.config.mass.max(0.001);
        let steps = ((clamped_dt / 0.002).ceil() as u32).max(1);
        let h = clamped_dt / (steps as f32);

        for _ in 0..steps {
            let displacement = self.position - self.target;
            let force = -self.config.stiffness * displacement - self.config.damping * self.velocity;
            let accel = force * inv_mass;
            self.velocity += accel * h;
            self.position += self.velocity * h;
        }

        if (self.position - self.target).abs() <= self.config.rest_displacement
            && self.velocity.abs() <= self.config.rest_velocity
        {
            self.position = self.target;
            self.velocity = 0.0;
            self.settled = true;
            false
        } else {
            true
        }
    }
}
