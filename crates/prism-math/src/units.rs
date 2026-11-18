//! L0 编译期强类型坐标单位：杜绝逻辑坐标与物理光栅像素混用导致的跨屏发虚。

use core::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default)]
#[repr(transparent)]
pub struct LogicalPx(pub f32);

#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default)]
#[repr(transparent)]
pub struct PhysicalPx(pub f32);

#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
#[repr(transparent)]
pub struct ScaleFactor(pub f32);

impl Default for ScaleFactor {
    fn default() -> Self {
        Self(1.0)
    }
}

impl ScaleFactor {
    #[inline]
    pub const fn new(factor: f32) -> Self {
        Self(if factor > 0.1 { factor } else { 1.0 })
    }

    #[inline]
    pub fn from_dpi(dpi: u32) -> Self {
        Self::new(dpi as f32 / 96.0)
    }

    #[inline]
    pub fn dpi(self) -> u32 {
        (self.0 * 96.0).round() as u32
    }
}

impl LogicalPx {
    pub const ZERO: Self = Self(0.0);

    #[inline]
    pub const fn new(v: f32) -> Self {
        Self(v)
    }

    #[inline]
    pub fn to_physical(self, scale: ScaleFactor) -> PhysicalPx {
        PhysicalPx(self.0 * scale.0)
    }

    /// 转换至物理像素并对齐到最近整数像素网格
    #[inline]
    pub fn snap_to_pixel(self, scale: ScaleFactor) -> PhysicalPx {
        PhysicalPx((self.0 * scale.0).round())
    }

    #[inline]
    pub fn max(self, other: Self) -> Self {
        Self(self.0.max(other.0))
    }

    #[inline]
    pub fn min(self, other: Self) -> Self {
        Self(self.0.min(other.0))
    }

    #[inline]
    pub fn clamp(self, min: Self, max: Self) -> Self {
        Self(self.0.clamp(min.0, max.0))
    }

    #[inline]
    pub fn abs(self) -> Self {
        Self(self.0.abs())
    }
}

impl PhysicalPx {
    pub const ZERO: Self = Self(0.0);

    #[inline]
    pub const fn new(v: f32) -> Self {
        Self(v)
    }

    #[inline]
    pub fn to_logical(self, scale: ScaleFactor) -> LogicalPx {
        LogicalPx(self.0 / scale.0.max(0.0001))
    }

    /// 物理像素自身整数网格对齐
    #[inline]
    pub fn snap(self) -> Self {
        Self(self.0.round())
    }

    /// 1px 等描边宽度物理对齐：非零描边至少保持 1 个整数物理像素
    #[inline]
    pub fn snap_stroke_width(logical_width: LogicalPx, scale: ScaleFactor) -> Self {
        if logical_width.0 <= 0.0 {
            Self(0.0)
        } else {
            Self((logical_width.0 * scale.0).round().max(1.0))
        }
    }

    #[inline]
    pub fn max(self, other: Self) -> Self {
        Self(self.0.max(other.0))
    }

    #[inline]
    pub fn min(self, other: Self) -> Self {
        Self(self.0.min(other.0))
    }

    #[inline]
    pub fn clamp(self, min: Self, max: Self) -> Self {
        Self(self.0.clamp(min.0, max.0))
    }
}

/// 便捷函数：逻辑像素按缩放比对齐到整数物理像素网格
#[inline]
pub fn snap_to_pixel(logical: LogicalPx, scale: ScaleFactor) -> PhysicalPx {
    logical.snap_to_pixel(scale)
}

macro_rules! impl_unit_ops {
    ($t:ident) => {
        impl Add for $t {
            type Output = Self;
            #[inline]
            fn add(self, rhs: Self) -> Self {
                Self(self.0 + rhs.0)
            }
        }
        impl AddAssign for $t {
            #[inline]
            fn add_assign(&mut self, rhs: Self) {
                self.0 += rhs.0;
            }
        }
        impl Sub for $t {
            type Output = Self;
            #[inline]
            fn sub(self, rhs: Self) -> Self {
                Self(self.0 - rhs.0)
            }
        }
        impl SubAssign for $t {
            #[inline]
            fn sub_assign(&mut self, rhs: Self) {
                self.0 -= rhs.0;
            }
        }
        impl Mul<f32> for $t {
            type Output = Self;
            #[inline]
            fn mul(self, rhs: f32) -> Self {
                Self(self.0 * rhs)
            }
        }
        impl Div<f32> for $t {
            type Output = Self;
            #[inline]
            fn div(self, rhs: f32) -> Self {
                Self(self.0 / rhs)
            }
        }
        impl Neg for $t {
            type Output = Self;
            #[inline]
            fn neg(self) -> Self {
                Self(-self.0)
            }
        }
    };
}

impl_unit_ops!(LogicalPx);
impl_unit_ops!(PhysicalPx);
