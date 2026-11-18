//! 几何图元与物理像素整数对齐算法 (Pixel Snapping)

use crate::units::{LogicalPx, PhysicalPx, ScaleFactor};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point<U> {
    pub x: U,
    pub y: U,
}

impl<U: Copy> Point<U> {
    #[inline]
    pub const fn new(x: U, y: U) -> Self {
        Self { x, y }
    }
}

impl Point<LogicalPx> {
    pub const ZERO: Self = Self::new(LogicalPx(0.0), LogicalPx(0.0));

    #[inline]
    pub fn to_physical(self, scale: ScaleFactor) -> Point<PhysicalPx> {
        Point {
            x: self.x.to_physical(scale),
            y: self.y.to_physical(scale),
        }
    }

    #[inline]
    pub fn snap_to_pixel(self, scale: ScaleFactor) -> Point<PhysicalPx> {
        Point {
            x: self.x.snap_to_pixel(scale),
            y: self.y.snap_to_pixel(scale),
        }
    }
}

impl Point<PhysicalPx> {
    pub const ZERO: Self = Self::new(PhysicalPx(0.0), PhysicalPx(0.0));

    #[inline]
    pub fn to_logical(self, scale: ScaleFactor) -> Point<LogicalPx> {
        Point {
            x: self.x.to_logical(scale),
            y: self.y.to_logical(scale),
        }
    }

    #[inline]
    pub fn snap(self) -> Self {
        Self {
            x: self.x.snap(),
            y: self.y.snap(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Size<U> {
    pub width: U,
    pub height: U,
}

impl<U: Copy> Size<U> {
    #[inline]
    pub const fn new(width: U, height: U) -> Self {
        Self { width, height }
    }
}

impl Size<LogicalPx> {
    pub const ZERO: Self = Self::new(LogicalPx(0.0), LogicalPx(0.0));

    #[inline]
    pub fn to_physical(self, scale: ScaleFactor) -> Size<PhysicalPx> {
        Size {
            width: self.width.to_physical(scale),
            height: self.height.to_physical(scale),
        }
    }
}

impl Size<PhysicalPx> {
    pub const ZERO: Self = Self::new(PhysicalPx(0.0), PhysicalPx(0.0));

    #[inline]
    pub fn to_logical(self, scale: ScaleFactor) -> Size<LogicalPx> {
        Size {
            width: self.width.to_logical(scale),
            height: self.height.to_logical(scale),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect<U> {
    pub x: U,
    pub y: U,
    pub width: U,
    pub height: U,
}

impl<U: Copy> Rect<U> {
    #[inline]
    pub const fn new(x: U, y: U, width: U, height: U) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
}

impl Rect<LogicalPx> {
    pub const ZERO: Self = Self::new(
        LogicalPx(0.0),
        LogicalPx(0.0),
        LogicalPx(0.0),
        LogicalPx(0.0),
    );

    #[inline]
    pub fn logical_xywh(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self::new(LogicalPx(x), LogicalPx(y), LogicalPx(w), LogicalPx(h))
    }

    #[inline]
    pub fn from_xywh(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self::new(LogicalPx(x), LogicalPx(y), LogicalPx(w), LogicalPx(h))
    }

    #[inline]
    pub fn right(self) -> LogicalPx {
        LogicalPx(self.x.0 + self.width.0)
    }

    #[inline]
    pub fn bottom(self) -> LogicalPx {
        LogicalPx(self.y.0 + self.height.0)
    }

    #[inline]
    pub fn contains(self, pt: Point<LogicalPx>) -> bool {
        pt.x.0 >= self.x.0
            && pt.x.0 < self.x.0 + self.width.0
            && pt.y.0 >= self.y.0
            && pt.y.0 < self.y.0 + self.height.0
    }

    #[inline]
    pub fn intersect(self, other: Self) -> Self {
        let x0 = self.x.0.max(other.x.0);
        let y0 = self.y.0.max(other.y.0);
        let x1 = self.right().0.min(other.right().0);
        let y1 = self.bottom().0.min(other.bottom().0);
        Self::from_xywh(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
    }

    #[inline]
    pub fn inset(self, amount: LogicalPx) -> Self {
        Self::from_xywh(
            self.x.0 + amount.0,
            self.y.0 + amount.0,
            (self.width.0 - 2.0 * amount.0).max(0.0),
            (self.height.0 - 2.0 * amount.0).max(0.0),
        )
    }

    /// 铁律 4 核心实现：双边分别对齐至整数物理像素网格，消灭相邻块缝隙与非整数缩放发虚
    #[inline]
    pub fn snap_to_pixel(self, scale: ScaleFactor) -> Rect<PhysicalPx> {
        let left = (self.x.0 * scale.0).round();
        let top = (self.y.0 * scale.0).round();
        let right = ((self.x.0 + self.width.0) * scale.0).round();
        let bottom = ((self.y.0 + self.height.0) * scale.0).round();
        Rect {
            x: PhysicalPx(left),
            y: PhysicalPx(top),
            width: PhysicalPx((right - left).max(0.0)),
            height: PhysicalPx((bottom - top).max(0.0)),
        }
    }

    #[inline]
    pub fn to_physical_unaligned(self, scale: ScaleFactor) -> Rect<PhysicalPx> {
        Rect {
            x: self.x.to_physical(scale),
            y: self.y.to_physical(scale),
            width: self.width.to_physical(scale),
            height: self.height.to_physical(scale),
        }
    }
}

impl Rect<PhysicalPx> {
    pub const ZERO: Self = Self::new(
        PhysicalPx(0.0),
        PhysicalPx(0.0),
        PhysicalPx(0.0),
        PhysicalPx(0.0),
    );

    #[inline]
    pub fn from_xywh(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self::new(PhysicalPx(x), PhysicalPx(y), PhysicalPx(w), PhysicalPx(h))
    }

    #[inline]
    pub fn right(self) -> PhysicalPx {
        PhysicalPx(self.x.0 + self.width.0)
    }

    #[inline]
    pub fn bottom(self) -> PhysicalPx {
        PhysicalPx(self.y.0 + self.height.0)
    }

    #[inline]
    pub fn contains(self, pt: Point<PhysicalPx>) -> bool {
        pt.x.0 >= self.x.0
            && pt.x.0 < self.x.0 + self.width.0
            && pt.y.0 >= self.y.0
            && pt.y.0 < self.y.0 + self.height.0
    }

    #[inline]
    pub fn intersect(self, other: Self) -> Self {
        let x0 = self.x.0.max(other.x.0);
        let y0 = self.y.0.max(other.y.0);
        let x1 = self.right().0.min(other.right().0);
        let y1 = self.bottom().0.min(other.bottom().0);
        Self::from_xywh(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
    }

    #[inline]
    pub fn to_logical(self, scale: ScaleFactor) -> Rect<LogicalPx> {
        Rect {
            x: self.x.to_logical(scale),
            y: self.y.to_logical(scale),
            width: self.width.to_logical(scale),
            height: self.height.to_logical(scale),
        }
    }

    #[inline]
    pub fn to_ltrb_array(self) -> [f32; 4] {
        [self.x.0, self.y.0, self.right().0, self.bottom().0]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Corners<U> {
    pub top_left: U,
    pub top_right: U,
    pub bottom_right: U,
    pub bottom_left: U,
}

impl Corners<LogicalPx> {
    pub const ZERO: Self = Self::all(LogicalPx(0.0));

    #[inline]
    pub const fn all(r: LogicalPx) -> Self {
        Self {
            top_left: r,
            top_right: r,
            bottom_right: r,
            bottom_left: r,
        }
    }

    #[inline]
    pub fn all_px(r: f32) -> Self {
        Self::all(LogicalPx(r))
    }

    #[inline]
    pub fn to_physical_clamped(self, scale: ScaleFactor, rect: Rect<PhysicalPx>) -> Corners<PhysicalPx> {
        let max_r = 0.5 * rect.width.0.min(rect.height.0);
        Corners {
            top_left: PhysicalPx((self.top_left.0 * scale.0).round().clamp(0.0, max_r)),
            top_right: PhysicalPx((self.top_right.0 * scale.0).round().clamp(0.0, max_r)),
            bottom_right: PhysicalPx((self.bottom_right.0 * scale.0).round().clamp(0.0, max_r)),
            bottom_left: PhysicalPx((self.bottom_left.0 * scale.0).round().clamp(0.0, max_r)),
        }
    }
}

impl Corners<PhysicalPx> {
    pub const ZERO: Self = Self {
        top_left: PhysicalPx(0.0),
        top_right: PhysicalPx(0.0),
        bottom_right: PhysicalPx(0.0),
        bottom_left: PhysicalPx(0.0),
    };

    #[inline]
    pub fn to_array(self) -> [f32; 4] {
        [
            self.top_left.0,
            self.top_right.0,
            self.bottom_right.0,
            self.bottom_left.0,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Edges<U> {
    pub top: U,
    pub right: U,
    pub bottom: U,
    pub left: U,
}

impl Edges<LogicalPx> {
    pub const ZERO: Self = Self::all(LogicalPx(0.0));

    #[inline]
    pub const fn all(v: LogicalPx) -> Self {
        Self {
            top: v,
            right: v,
            bottom: v,
            left: v,
        }
    }

    #[inline]
    pub const fn xy(x: LogicalPx, y: LogicalPx) -> Self {
        Self {
            top: y,
            right: x,
            bottom: y,
            left: x,
        }
    }

    #[inline]
    pub fn xy_px(x: f32, y: f32) -> Self {
        Self::xy(LogicalPx(x), LogicalPx(y))
    }

    #[inline]
    pub fn all_px(v: f32) -> Self {
        Self::all(LogicalPx(v))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform2D {
    pub m11: f32,
    pub m12: f32,
    pub m21: f32,
    pub m22: f32,
    pub tx: f32,
    pub ty: f32,
}

impl Default for Transform2D {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Transform2D {
    pub const IDENTITY: Self = Self {
        m11: 1.0,
        m12: 0.0,
        m21: 0.0,
        m22: 1.0,
        tx: 0.0,
        ty: 0.0,
    };

    #[inline]
    pub const fn translate(tx: f32, ty: f32) -> Self {
        Self {
            m11: 1.0,
            m12: 0.0,
            m21: 0.0,
            m22: 1.0,
            tx,
            ty,
        }
    }

    #[inline]
    pub fn apply_point(self, x: f32, y: f32) -> (f32, f32) {
        (
            self.m11 * x + self.m21 * y + self.tx,
            self.m12 * x + self.m22 * y + self.ty,
        )
    }
}
