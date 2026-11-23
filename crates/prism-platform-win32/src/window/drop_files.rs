//! 开箱即用 `WM_DROPFILES` 原生文件拖放解码（RAII `DragFinish` 守卫 + DPI 坐标归一化）
//!
//! 仅单向依赖 `crate::drop_target`、`super::dpi` 与 `prism_math`，零 UI 概念泄漏（铁律 L1）。

use crate::drop_target::extract_paths_from_hdrop;
use crate::stage2_contract::DropFilesEvent;
use prism_math::{LogicalPx, PhysicalPx, Point, ScaleFactor};
use std::path::PathBuf;
use windows::Win32::Foundation::{HWND, POINT, WPARAM};
use windows::Win32::UI::Shell::{DragFinish, DragQueryPoint, HDROP};

/// RAII 句柄守卫：无论提取成功、空路径列表或早退，均保证精确调用一次 `DragFinish(hdrop)` 释放 Shell 内存。
struct HdropGuard(HDROP);

impl Drop for HdropGuard {
    fn drop(&mut self) {
        if !self.0 .0.is_null() {
            unsafe {
                DragFinish(self.0);
            }
        }
    }
}

/// 将物理客户区拖放落点按当前窗口缩放比转换为逻辑坐标（纯函数，含非法缩放兜底）。
#[inline]
pub(crate) fn drop_point_to_logical(pt_x: i32, pt_y: i32, scale: ScaleFactor) -> Point<LogicalPx> {
    let safe_scale = if scale.0.is_finite() && scale.0 > 0.0 {
        scale
    } else {
        ScaleFactor::new(1.0)
    };
    Point::new(PhysicalPx(pt_x as f32), PhysicalPx(pt_y as f32)).to_logical(safe_scale)
}

/// 过滤空白路径项并保持拖入顺序（纯函数，便于离线单测）。
pub(crate) fn normalize_dropped_paths(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    paths
        .into_iter()
        .filter(|p| !p.as_os_str().is_empty())
        .collect()
}

/// 处理 `WM_DROPFILES`：提取客户区逻辑落点与全部 UTF-16 文件路径，并由 RAII 守卫确保释放 `HDROP`。
pub(crate) fn handle_wm_dropfiles(hwnd: HWND, wparam: WPARAM) -> Option<DropFilesEvent> {
    let hdrop = HDROP(wparam.0 as *mut core::ffi::c_void);
    let _guard = HdropGuard(hdrop);
    if hdrop.0.is_null() {
        return None;
    }

    let mut pt = POINT::default();
    let _ = unsafe { DragQueryPoint(hdrop, &mut pt) };
    let dpi = super::dpi::get_dpi_for_window(hwnd);
    let scale = ScaleFactor::from_dpi(if dpi >= 48 { dpi } else { 96 });
    let position = drop_point_to_logical(pt.x, pt.y, scale);
    let paths = normalize_dropped_paths(extract_paths_from_hdrop(hdrop));
    if paths.is_empty() {
        return None;
    }

    Some(DropFilesEvent { position, paths })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drop_point_scales_accurately_across_dpis() {
        let p1 = drop_point_to_logical(150, 300, ScaleFactor::new(1.5));
        assert!((p1.x.0 - 100.0).abs() < 1e-4);
        assert!((p1.y.0 - 200.0).abs() < 1e-4);

        let p2 = drop_point_to_logical(240, 120, ScaleFactor::new(2.0));
        assert!((p2.x.0 - 120.0).abs() < 1e-4);
        assert!((p2.y.0 - 60.0).abs() < 1e-4);

        // 非法或零缩放自动回退 1.0x，避免 NaN/Inf
        let p_bad = drop_point_to_logical(42, 84, ScaleFactor::new(0.0));
        assert!((p_bad.x.0 - 42.0).abs() < 1e-4);
        assert!((p_bad.y.0 - 84.0).abs() < 1e-4);
    }

    #[test]
    fn normalize_dropped_paths_filters_empty_and_preserves_order() {
        let raw = vec![
            PathBuf::from(r"C:\docs\alpha.md"),
            PathBuf::new(),
            PathBuf::from(r"D:\中文路径\测试.png"),
        ];
        let clean = normalize_dropped_paths(raw);
        assert_eq!(clean.len(), 2);
        assert_eq!(clean[0], PathBuf::from(r"C:\docs\alpha.md"));
        assert_eq!(clean[1], PathBuf::from(r"D:\中文路径\测试.png"));
    }

    #[test]
    fn null_hdrop_returns_none_safely() {
        let res = handle_wm_dropfiles(HWND::default(), WPARAM(0));
        assert!(res.is_none());
    }
}
