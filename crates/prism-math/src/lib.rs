pub mod color;
pub mod geom;
pub mod spring;
pub mod units;

pub use color::{Color, LinearColor, PremultipliedLinearColor};
pub use geom::{Corners, Edges, Point, Rect, Size, Transform2D};
pub use spring::{Spring, SpringConfig};
pub use units::{snap_to_pixel, LogicalPx, PhysicalPx, ScaleFactor};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixel_snapping_non_integer_dpi() {
        // 150% DPI (1.5x): 10.3 logical -> 15.45 -> 15.0 physical
        let scale = ScaleFactor::new(1.5);
        assert_eq!(snap_to_pixel(LogicalPx(10.3), scale), PhysicalPx(15.0));

        // 相邻两个块在 125% (1.25x) 下双边对齐不留亚像素裂缝
        let scale_125 = ScaleFactor::new(1.25);
        let r1 = Rect::<LogicalPx>::from_xywh(0.0, 0.0, 33.0, 20.0).snap_to_pixel(scale_125);
        let r2 = Rect::<LogicalPx>::from_xywh(33.0, 0.0, 33.0, 20.0).snap_to_pixel(scale_125);
        assert_eq!(r1.right(), r2.x);
    }

    #[test]
    fn srgb_linear_roundtrip_and_premultiply() {
        let frost_blue = Color::from_hex("#0284C7").unwrap().with_alpha(0.5);
        let back = frost_blue.to_linear().to_srgb();
        assert!((frost_blue.r - back.r).abs() < 1e-5);
        assert!((frost_blue.g - back.g).abs() < 1e-5);
        assert!((frost_blue.b - back.b).abs() < 1e-5);

        let pm = frost_blue.to_premultiplied_linear();
        assert!((pm.a - 0.5).abs() < 1e-6);
        assert!(pm.b < 0.5);
    }

    #[test]
    fn spring_velocity_inheritance_and_settle() {
        let mut s = Spring::new(0.0);
        assert!(s.is_settled());

        s.set_target(100.0);
        assert!(!s.is_settled());

        // 推进 40ms，此时弹簧正处于高速运动中途
        s.advance(0.040);
        let mid_pos = s.position;
        let mid_vel = s.velocity;
        assert!(mid_pos > 1.0 && mid_pos < 100.0);
        assert!(mid_vel > 50.0);

        // 中途反向打断！验证坐标不闪现、正向动量平滑保留继承
        s.set_target(0.0);
        assert_eq!(s.position, mid_pos);
        assert_eq!(s.velocity, mid_vel);

        // 完整推进至收敛静止（驱动 0% CPU WaitMessage 休眠）
        for _ in 0..200 {
            if !s.advance(1.0 / 120.0) {
                break;
            }
        }
        assert!(s.is_settled());
        assert_eq!(s.position, 0.0);
        assert_eq!(s.velocity, 0.0);
    }
}
