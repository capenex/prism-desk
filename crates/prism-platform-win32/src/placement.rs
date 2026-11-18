//! Stage 2 窗口位置、最大化状态与多显示器 Per-Monitor DPI 安全持久化及越界夹紧恢复模块。
//!
//! 严守铁律 8：仅单向下探引用 `stage2_contract`、`prism_math` 与 `windows`，零兄弟叶模块耦合，零第三方依赖。

use crate::stage2_contract::WindowPlacementState;
use core::fmt;
use prism_math::{LogicalPx, Size};
use std::path::Path;
use windows::Win32::Foundation::{ HWND, LPARAM, RECT };
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowPlacement, GetWindowRect, IsIconic, IsZoomed, SetWindowPos, ShowWindow, SW_MAXIMIZE,
    SW_SHOWMAXIMIZED, SWP_NOACTIVATE, SWP_NOZORDER, WINDOWPLACEMENT,
};
use windows_core::BOOL;

const PLACEMENT_FORMAT_VERSION: u32 = 1;
const DEFAULT_DPI: u32 = 96;
const MIN_VALID_DPI: u32 = 48;
const MAX_VALID_DPI: u32 = 960;
const MONITORINFOF_PRIMARY_FLAG: u32 = 1;
/// 至少保留在目标屏幕工作区内的可见交集像素阈值（宽或高不足 64px 视为丢失在屏幕外）
const MIN_VISIBLE_SPAN_PX: i32 = 64;

/// 窗口位置编解码与原生查询错误
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlacementError {
    MissingField(&'static str),
    InvalidValue { key: String, raw: String },
    InvalidDimensions { width: i32, height: i32 },
    UnsupportedVersion(u32),
    InvalidWindowHandle,
    IoError(String),
    Win32Error(String),
}

impl fmt::Display for PlacementError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingField(k) => write!(f, "missing required placement key: {k}"),
            Self::InvalidValue { key, raw } => {
                write!(f, "invalid placement value for '{key}': '{raw}'")
            }
            Self::InvalidDimensions { width, height } => {
                write!(f, "invalid window dimensions: {width}x{height}")
            }
            Self::UnsupportedVersion(v) => write!(f, "unsupported placement format version: {v}"),
            Self::InvalidWindowHandle => write!(f, "window handle is null or invalid"),
            Self::IoError(msg) => write!(f, "placement file I/O error: {msg}"),
            Self::Win32Error(msg) => write!(f, "Win32 placement API error: {msg}"),
        }
    }
}

impl std::error::Error for PlacementError {}

/// 单个显示器的可用工作区物理像素矩形（已扣除任务栏）与有效 DPI
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonitorWorkArea {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub dpi: u32,
    pub is_primary: bool,
}

impl MonitorWorkArea {
    #[inline]
    pub const fn width(&self) -> i32 {
        self.right - self.left
    }

    #[inline]
    pub const fn height(&self) -> i32 {
        self.bottom - self.top
    }

    #[inline]
    pub fn sanitized_dpi(&self) -> u32 {
        sanitize_dpi(self.dpi)
    }
}

#[inline]
fn sanitize_dpi(dpi: u32) -> u32 {
    if dpi == 0 {
        DEFAULT_DPI
    } else {
        dpi.clamp(MIN_VALID_DPI, MAX_VALID_DPI)
    }
}

/// 将 `WindowPlacementState` 编码为轻量零依赖键值文本格式
pub fn encode_placement(state: &WindowPlacementState) -> String {
    let max_flag = if state.is_maximized { 1 } else { 0 };
    let dpi = sanitize_dpi(state.dpi);
    format!(
        "# prism-desk window placement\n\
         version={PLACEMENT_FORMAT_VERSION}\n\
         normal_x={}\n\
         normal_y={}\n\
         normal_width={}\n\
         normal_height={}\n\
         is_maximized={max_flag}\n\
         dpi={dpi}\n",
        state.normal_x, state.normal_y, state.normal_width, state.normal_height,
    )
}

/// 从轻量键值文本解码 `WindowPlacementState`（忽略空行、`#` 注释及未知扩展字段）
pub fn decode_placement(input: &str) -> Result<WindowPlacementState, PlacementError> {
    let mut normal_x: Option<i32> = None;
    let mut normal_y: Option<i32> = None;
    let mut normal_width: Option<i32> = None;
    let mut normal_height: Option<i32> = None;
    let mut is_maximized = false;
    let mut dpi = DEFAULT_DPI;

    for raw_line in input.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            return Err(PlacementError::InvalidValue {
                key: "<line>".to_string(),
                raw: line.to_string(),
            });
        };
        let key = k.trim();
        let val = v.trim();

        match key {
            "version" => {
                let ver = parse_u32(key, val)?;
                if ver != PLACEMENT_FORMAT_VERSION {
                    return Err(PlacementError::UnsupportedVersion(ver));
                }
            }
            "normal_x" => normal_x = Some(parse_i32(key, val)?),
            "normal_y" => normal_y = Some(parse_i32(key, val)?),
            "normal_width" => normal_width = Some(parse_i32(key, val)?),
            "normal_height" => normal_height = Some(parse_i32(key, val)?),
            "is_maximized" => is_maximized = parse_bool(key, val)?,
            "dpi" => dpi = sanitize_dpi(parse_u32(key, val)?),
            _ => {}
        }
    }

    let x = normal_x.ok_or(PlacementError::MissingField("normal_x"))?;
    let y = normal_y.ok_or(PlacementError::MissingField("normal_y"))?;
    let w = normal_width.ok_or(PlacementError::MissingField("normal_width"))?;
    let h = normal_height.ok_or(PlacementError::MissingField("normal_height"))?;

    if w <= 0 || h <= 0 {
        return Err(PlacementError::InvalidDimensions {
            width: w,
            height: h,
        });
    }

    Ok(WindowPlacementState {
        normal_x: x,
        normal_y: y,
        normal_width: w,
        normal_height: h,
        is_maximized,
        dpi,
    })
}

fn parse_i32(key: &str, val: &str) -> Result<i32, PlacementError> {
    val.parse::<i32>().map_err(|_| PlacementError::InvalidValue {
        key: key.to_string(),
        raw: val.to_string(),
    })
}

fn parse_u32(key: &str, val: &str) -> Result<u32, PlacementError> {
    val.parse::<u32>().map_err(|_| PlacementError::InvalidValue {
        key: key.to_string(),
        raw: val.to_string(),
    })
}

fn parse_bool(key: &str, val: &str) -> Result<bool, PlacementError> {
    match val {
        "1" | "true" | "TRUE" => Ok(true),
        "0" | "false" | "FALSE" => Ok(false),
        _ => Err(PlacementError::InvalidValue {
            key: key.to_string(),
            raw: val.to_string(),
        }),
    }
}

/// 保存窗口布局状态至本地文件
pub fn save_placement_file(
    path: &Path,
    state: &WindowPlacementState,
) -> Result<(), PlacementError> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| PlacementError::IoError(e.to_string()))?;
        }
    }
    let encoded = encode_placement(state);
    std::fs::write(path, encoded.as_bytes()).map_err(|e| PlacementError::IoError(e.to_string()))
}

/// 从本地文件加载窗口布局状态
pub fn load_placement_file(path: &Path) -> Result<WindowPlacementState, PlacementError> {
    let content =
        std::fs::read_to_string(path).map_err(|e| PlacementError::IoError(e.to_string()))?;
    decode_placement(&content)
}

/// 多显示器 DPI 安全恢复与工作区越界夹紧纯函数：
/// 1. 在当前在线显示器集合中寻找与保存矩形交集面积最大的屏幕；
/// 2. 若交集过小（例如副屏已拔掉、窗口彻底飘在虚空区域），自动回退并居中到主显示器；
/// 3. 若目标屏幕 DPI 与保存时 DPI 不同，按比例换算物理宽高以维持逻辑尺寸恒定；
/// 4. 将窗口尺寸夹紧至 `[min_physical_size, work_area_size]`，并将坐标严格夹紧在工作区内（确保无边框顶栏永远可点击拖拽）。
pub fn sanitize_and_clamp_placement(
    saved: &WindowPlacementState,
    monitors: &[MonitorWorkArea],
    min_logical_size: Size<LogicalPx>,
) -> WindowPlacementState {
    let fallback_primary = MonitorWorkArea {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
        dpi: DEFAULT_DPI,
        is_primary: true,
    };

    let valid_monitors: Vec<MonitorWorkArea> = monitors
        .iter()
        .copied()
        .filter(|m| m.width() >= 320 && m.height() >= 240)
        .collect();

    let primary_mon = valid_monitors
        .iter()
        .copied()
        .find(|m| m.is_primary)
        .or_else(|| valid_monitors.first().copied())
        .unwrap_or(fallback_primary);

    let raw_w = saved.normal_width.max(1);
    let raw_h = saved.normal_height.max(1);
    let saved_right = saved.normal_x.saturating_add(raw_w);
    let saved_bottom = saved.normal_y.saturating_add(raw_h);

    let mut best_mon: Option<(MonitorWorkArea, i64)> = None;
    for mon in &valid_monitors {
        let ix0 = saved.normal_x.max(mon.left);
        let iy0 = saved.normal_y.max(mon.top);
        let ix1 = saved_right.min(mon.right);
        let iy1 = saved_bottom.min(mon.bottom);
        let iw = (ix1 - ix0).max(0);
        let ih = (iy1 - iy0).max(0);
        if iw >= MIN_VISIBLE_SPAN_PX && ih >= MIN_VISIBLE_SPAN_PX {
            let area = i64::from(iw) * i64::from(ih);
            if best_mon.map_or(true, |(_, prev_area)| area > prev_area) {
                best_mon = Some((*mon, area));
            }
        }
    }

    let (target_mon, offscreen_fallback) = match best_mon {
        Some((mon, _)) => (mon, false),
        None => (primary_mon, true),
    };

    let saved_dpi = sanitize_dpi(saved.dpi);
    let target_dpi = target_mon.sanitized_dpi();
    let dpi_ratio = f64::from(target_dpi) / f64::from(saved_dpi);

    let scaled_w = ((f64::from(raw_w) * dpi_ratio).round() as i32).max(1);
    let scaled_h = ((f64::from(raw_h) * dpi_ratio).round() as i32).max(1);

    let scale_from_96 = f64::from(target_dpi) / f64::from(DEFAULT_DPI);
    let min_phys_w = ((f64::from(min_logical_size.width.0.max(120.0)) * scale_from_96).round()
        as i32)
        .min(target_mon.width());
    let min_phys_h = ((f64::from(min_logical_size.height.0.max(80.0)) * scale_from_96).round()
        as i32)
        .min(target_mon.height());

    let clamped_w = scaled_w.clamp(min_phys_w, target_mon.width());
    let clamped_h = scaled_h.clamp(min_phys_h, target_mon.height());

    let (clamped_x, clamped_y) = if offscreen_fallback {
        let cx = target_mon.left + (target_mon.width() - clamped_w) / 2;
        let cy = target_mon.top + (target_mon.height() - clamped_h) / 2;
        (cx, cy)
    } else {
        let max_x = (target_mon.right - clamped_w).max(target_mon.left);
        let max_y = (target_mon.bottom - clamped_h).max(target_mon.top);
        (
            saved.normal_x.clamp(target_mon.left, max_x),
            saved.normal_y.clamp(target_mon.top, max_y),
        )
    };

    WindowPlacementState {
        normal_x: clamped_x,
        normal_y: clamped_y,
        normal_width: clamped_w,
        normal_height: clamped_h,
        is_maximized: saved.is_maximized,
        dpi: target_dpi,
    }
}

unsafe extern "system" fn enum_monitors_proc(
    hmonitor: HMONITOR,
    _hdc: HDC,
    _lprc: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    if lparam.0 == 0 {
        return BOOL(0);
    }
    let out = unsafe { &mut *(lparam.0 as *mut Vec<MonitorWorkArea>) };
    let mut mi = MONITORINFO {
        cbSize: core::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetMonitorInfoW(hmonitor, &mut mi) }.as_bool() {
        let mut dpi_x = DEFAULT_DPI;
        let mut dpi_y = DEFAULT_DPI;
        let _ = unsafe { GetDpiForMonitor(hmonitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };
        out.push(MonitorWorkArea {
            left: mi.rcWork.left,
            top: mi.rcWork.top,
            right: mi.rcWork.right,
            bottom: mi.rcWork.bottom,
            dpi: sanitize_dpi(dpi_x),
            is_primary: (mi.dwFlags & MONITORINFOF_PRIMARY_FLAG) != 0,
        });
    }
    BOOL(1)
}

/// 枚举当前系统所有在线显示器的工作区几何与 Per-Monitor 有效 DPI
pub fn enumerate_monitor_work_areas() -> Vec<MonitorWorkArea> {
    let mut monitors = Vec::with_capacity(4);
    let ptr = (&mut monitors as *mut Vec<MonitorWorkArea>) as isize;
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(enum_monitors_proc), LPARAM(ptr));
    }
    monitors
}

/// 捕获指定窗口当前的持久化位置、还原尺寸、最大化标记与所在屏幕 DPI
pub fn capture_window_placement(hwnd_raw: isize) -> Result<WindowPlacementState, PlacementError> {
    if hwnd_raw == 0 {
        return Err(PlacementError::InvalidWindowHandle);
    }
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    let mut wp = WINDOWPLACEMENT {
        length: core::mem::size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    unsafe {
        GetWindowPlacement(hwnd, &mut wp)
            .map_err(|e| PlacementError::Win32Error(format!("GetWindowPlacement failed: {e}")))?;
    }

    let is_maximized = unsafe { IsZoomed(hwnd).as_bool() }
        || wp.showCmd == SW_SHOWMAXIMIZED.0 as u32;
    let is_minimized = unsafe { IsIconic(hwnd).as_bool() };

    // 非最大化且非最小化时直接取屏幕真实坐标 GetWindowRect（规避左侧/顶部任务栏工作区偏移）
    let mut rc = wp.rcNormalPosition;
    if !is_maximized && !is_minimized {
        let mut live_rc = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut live_rc) }.is_ok() {
            rc = live_rc;
        }
    }

    let raw_dpi = unsafe { GetDpiForWindow(hwnd) };
    let dpi = sanitize_dpi(raw_dpi);
    let width = (rc.right - rc.left).max(1);
    let height = (rc.bottom - rc.top).max(1);

    Ok(WindowPlacementState {
        normal_x: rc.left,
        normal_y: rc.top,
        normal_width: width,
        normal_height: height,
        is_maximized,
        dpi,
    })
}

/// 对保存的布局执行多屏越界夹紧后应用到原生窗口
pub fn apply_window_placement(
    hwnd_raw: isize,
    saved: &WindowPlacementState,
    min_logical_size: Size<LogicalPx>,
) -> Result<WindowPlacementState, PlacementError> {
    if hwnd_raw == 0 {
        return Err(PlacementError::InvalidWindowHandle);
    }
    let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
    let monitors = enumerate_monitor_work_areas();
    let safe = sanitize_and_clamp_placement(saved, &monitors, min_logical_size);

    unsafe {
        SetWindowPos(
            hwnd,
            None,
            safe.normal_x,
            safe.normal_y,
            safe.normal_width,
            safe.normal_height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
        .map_err(|e| PlacementError::Win32Error(format!("SetWindowPos failed: {e}")))?;

        if safe.is_maximized {
            let _ = ShowWindow(hwnd, SW_MAXIMIZE);
        }
    }

    Ok(safe)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_primary_1080p() -> MonitorWorkArea {
        MonitorWorkArea {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040, // 40px taskbar
            dpi: 96,
            is_primary: true,
        }
    }

    fn sample_left_4k_150dpi() -> MonitorWorkArea {
        MonitorWorkArea {
            left: -2560,
            top: 0,
            right: 0,
            bottom: 1400,
            dpi: 144, // 150% DPI
            is_primary: false,
        }
    }

    #[test]
    fn placement_kv_roundtrip_and_comment_tolerance() {
        let orig = WindowPlacementState {
            normal_x: -1800,
            normal_y: 120,
            normal_width: 1500,
            normal_height: 960,
            is_maximized: true,
            dpi: 144,
        };
        let encoded = encode_placement(&orig);
        let with_extra = format!("{encoded}\n# user note\nfuture_extension_key=hello\n");
        let decoded = decode_placement(&with_extra).unwrap();
        assert_eq!(decoded, orig);
    }

    #[test]
    fn placement_decode_rejects_corrupt_or_non_positive_size() {
        assert!(matches!(
            decode_placement("version=99\nnormal_x=0\n"),
            Err(PlacementError::UnsupportedVersion(99))
        ));
        assert!(matches!(
            decode_placement("version=1\nnormal_x=10\nnormal_y=20\nnormal_width=0\nnormal_height=500\n"),
            Err(PlacementError::InvalidDimensions { width: 0, height: 500 })
        ));
        assert!(matches!(
            decode_placement("not_a_kv_line"),
            Err(PlacementError::InvalidValue { .. })
        ));
        assert_eq!(
            capture_window_placement(0),
            Err(PlacementError::InvalidWindowHandle)
        );
    }

    #[test]
    fn unplugged_secondary_monitor_recovers_and_rescales_dpi_to_primary() {
        // Saved on unplugged left 150% (144 DPI) monitor: 1800x1170 physical == 1200x780 logical
        let saved = WindowPlacementState {
            normal_x: -2200,
            normal_y: 100,
            normal_width: 1800,
            normal_height: 1170,
            is_maximized: false,
            dpi: 144,
        };
        let min_size = Size::new(LogicalPx(860.0), LogicalPx(560.0));
        // Only primary 1080p @ 96 DPI remains connected
        let restored = sanitize_and_clamp_placement(&saved, &[sample_primary_1080p()], min_size);

        assert_eq!(restored.dpi, 96);
        assert_eq!(restored.normal_width, 1200);
        assert_eq!(restored.normal_height, 780);
        // Centered inside (0, 0, 1920, 1040)
        assert_eq!(restored.normal_x, (1920 - 1200) / 2);
        assert_eq!(restored.normal_y, (1040 - 780) / 2);
    }

    #[test]
    fn connected_negative_coord_monitor_preserved_and_edge_clamped() {
        let saved = WindowPlacementState {
            normal_x: -2500,
            normal_y: -45, // dragged slightly above top work area!
            normal_width: 1800,
            normal_height: 1170,
            is_maximized: true,
            dpi: 144,
        };
        let monitors = [sample_primary_1080p(), sample_left_4k_150dpi()];
        let min_size = Size::new(LogicalPx(860.0), LogicalPx(560.0));
        let restored = sanitize_and_clamp_placement(&saved, &monitors, min_size);

        assert_eq!(restored.dpi, 144);
        assert_eq!(restored.normal_x, -2500);
        // Top caption bar clamped back into work area >= 0
        assert_eq!(restored.normal_y, 0);
        assert!(restored.is_maximized);
    }

    #[test]
    fn oversized_window_clamped_to_small_work_area_and_live_monitors_non_empty() {
        let saved = WindowPlacementState {
            normal_x: 100,
            normal_y: 100,
            normal_width: 3200,
            normal_height: 2000,
            is_maximized: false,
            dpi: 96,
        };
        let min_size = Size::new(LogicalPx(860.0), LogicalPx(560.0));
        let restored = sanitize_and_clamp_placement(&saved, &[sample_primary_1080p()], min_size);
        assert_eq!(restored.normal_width, 1920);
        assert_eq!(restored.normal_height, 1040);
        assert_eq!(restored.normal_x, 0);
        assert_eq!(restored.normal_y, 0);

        let live = enumerate_monitor_work_areas();
        assert!(!live.is_empty());
    }
}
