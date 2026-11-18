//! 铁律 7：sRGB <-> Linear RGB <-> Oklab 转换与预乘 Alpha (Premultiplied Alpha)

/// 标准 sRGB 空间颜色（[0.0, 1.0]，Alpha 为直通不透明度）
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

/// 线性光强空间颜色（未预乘 Alpha）
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LinearColor {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

/// 线性光强空间 + 预乘 Alpha（直接送入 GPU 顶点/实例缓冲，彻底消灭暗底灰脏黑边）
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[repr(C)]
pub struct PremultipliedLinearColor {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

#[inline]
pub fn srgb_channel_to_linear(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
pub fn linear_channel_to_srgb(l: f32) -> f32 {
    let l = l.clamp(0.0, 1.0);
    if l <= 0.0031308 {
        l * 12.92
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    }
}

impl Color {
    pub const TRANSPARENT: Self = Self::rgba(0.0, 0.0, 0.0, 0.0);
    pub const WHITE: Self = Self::rgba(1.0, 1.0, 1.0, 1.0);
    pub const BLACK: Self = Self::rgba(0.0, 0.0, 0.0, 1.0);

    #[inline]
    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    #[inline]
    pub const fn from_rgba8(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: a as f32 / 255.0,
        }
    }

    #[inline]
    pub const fn with_alpha(self, a: f32) -> Self {
        Self { a, ..self }
    }

    /// 解析 `#RRGGBB` 或 `#RRGGBBAA` 十六进制颜色令牌
    pub fn from_hex(hex: &str) -> Option<Self> {
        let s = hex.trim().strip_prefix('#').unwrap_or(hex.trim());
        if !s.is_ascii() {
            return None;
        }
        match s.len() {
            6 => {
                let r = u8::from_str_radix(&s[0..2], 16).ok()?;
                let g = u8::from_str_radix(&s[2..4], 16).ok()?;
                let b = u8::from_str_radix(&s[4..6], 16).ok()?;
                Some(Self::from_rgba8(r, g, b, 255))
            }
            8 => {
                let r = u8::from_str_radix(&s[0..2], 16).ok()?;
                let g = u8::from_str_radix(&s[2..4], 16).ok()?;
                let b = u8::from_str_radix(&s[4..6], 16).ok()?;
                let a = u8::from_str_radix(&s[6..8], 16).ok()?;
                Some(Self::from_rgba8(r, g, b, a))
            }
            _ => None,
        }
    }

    #[inline]
    pub fn to_linear(self) -> LinearColor {
        LinearColor {
            r: srgb_channel_to_linear(self.r),
            g: srgb_channel_to_linear(self.g),
            b: srgb_channel_to_linear(self.b),
            a: self.a.clamp(0.0, 1.0),
        }
    }

    #[inline]
    pub fn to_premultiplied_linear(self) -> PremultipliedLinearColor {
        self.to_linear().premultiply()
    }

    #[inline]
    pub fn to_premultiplied_linear_array(self) -> [f32; 4] {
        self.to_premultiplied_linear().to_array()
    }

    /// 在线性光强空间平滑插值（用于弹簧主题切换与悬停渐变）
    #[inline]
    pub fn lerp_linear(self, other: Self, t: f32) -> Self {
        let a = self.to_linear();
        let b = other.to_linear();
        LinearColor {
            r: a.r + (b.r - a.r) * t,
            g: a.g + (b.g - a.g) * t,
            b: a.b + (b.b - a.b) * t,
            a: (a.a + (b.a - a.a) * t).clamp(0.0, 1.0),
        }
        .to_srgb()
    }

    /// Oklab 感知均匀色彩插值
    pub fn lerp_oklab(self, other: Self, t: f32) -> Self {
        let (l1, a1, b1) = self.to_linear().to_oklab();
        let (l2, a2, b2) = other.to_linear().to_oklab();
        let alpha = (self.a + (other.a - self.a) * t).clamp(0.0, 1.0);
        LinearColor::from_oklab(
            l1 + (l2 - l1) * t,
            a1 + (a2 - a1) * t,
            b1 + (b2 - b1) * t,
            alpha,
        )
        .to_srgb()
    }
}

impl LinearColor {
    #[inline]
    pub fn to_srgb(self) -> Color {
        Color {
            r: linear_channel_to_srgb(self.r),
            g: linear_channel_to_srgb(self.g),
            b: linear_channel_to_srgb(self.b),
            a: self.a.clamp(0.0, 1.0),
        }
    }

    #[inline]
    pub fn premultiply(self) -> PremultipliedLinearColor {
        let a = self.a.clamp(0.0, 1.0);
        PremultipliedLinearColor {
            r: self.r * a,
            g: self.g * a,
            b: self.b * a,
            a,
        }
    }

    pub fn to_oklab(self) -> (f32, f32, f32) {
        let l = 0.41222146 * self.r + 0.53633255 * self.g + 0.051445995 * self.b;
        let m = 0.2119035 * self.r + 0.6806995 * self.g + 0.10739696 * self.b;
        let s = 0.08830246 * self.r + 0.28171885 * self.g + 0.6299787 * self.b;
        let l_ = l.max(0.0).cbrt();
        let m_ = m.max(0.0).cbrt();
        let s_ = s.max(0.0).cbrt();
        (
            0.21045426 * l_ + 0.7936178 * m_ - 0.004072047 * s_,
            1.9779985 * l_ - 2.4285922 * m_ + 0.4505937 * s_,
            0.025904037 * l_ + 0.78277177 * m_ - 0.80867577 * s_,
        )
    }

    pub fn from_oklab(l: f32, a: f32, b: f32, alpha: f32) -> Self {
        let l_ = l + 0.39633778 * a + 0.21580376 * b;
        let m_ = l - 0.105561346 * a - 0.06385417 * b;
        let s_ = l - 0.08948418 * a - 1.2914855 * b;
        let lc = l_ * l_ * l_;
        let mc = m_ * m_ * m_;
        let sc = s_ * s_ * s_;
        Self {
            r: (4.0767417 * lc - 3.3077116 * mc + 0.23096994 * sc).clamp(0.0, 1.0),
            g: (-1.268438 * lc + 2.6097574 * mc - 0.34131938 * sc).clamp(0.0, 1.0),
            b: (-0.0041960863 * lc - 0.7034186 * mc + 1.7076147 * sc).clamp(0.0, 1.0),
            a: alpha.clamp(0.0, 1.0),
        }
    }
}

impl PremultipliedLinearColor {
    #[inline]
    pub const fn to_array(self) -> [f32; 4] {
        [self.r, self.g, self.b, self.a]
    }

    #[inline]
    pub fn to_srgb_premultiplied_array(self) -> [f32; 4] {
        if self.a <= 0.00001 {
            [0.0, 0.0, 0.0, 0.0]
        } else {
            let inv_a = 1.0 / self.a;
            let sr = linear_channel_to_srgb(self.r * inv_a) * self.a;
            let sg = linear_channel_to_srgb(self.g * inv_a) * self.a;
            let sb = linear_channel_to_srgb(self.b * inv_a) * self.a;
            [sr, sg, sb, self.a]
        }
    }
}
