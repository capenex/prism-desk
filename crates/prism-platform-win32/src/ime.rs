//! IMM32 中文/日文输入法光标与候选词框实时精准跟随
//! 确保微软拼音、搜狗、微信输入法候选条紧贴单行输入框光标正下方，绝不飞向 (0, 0)。

use prism_math::{LogicalPx, Rect, ScaleFactor};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::Input::Ime::{
    ImmGetCompositionStringW, ImmGetContext, ImmReleaseContext, ImmSetCandidateWindow,
    ImmSetCompositionWindow, CANDIDATEFORM, CFS_CANDIDATEPOS, CFS_EXCLUDE, CFS_POINT,
    COMPOSITIONFORM, GCS_COMPSTR, GCS_CURSORPOS, GCS_RESULTSTR,
};

#[derive(Debug, Clone)]
pub struct ImeCompositionUpdate {
    pub committed: Option<String>,
    pub preedit: Option<(String, usize)>,
}

/// 将输入法组合窗与候选词窗精准锚定到当前输入框光标下方（逻辑坐标 -> 整数物理客户区坐标）
pub fn set_ime_cursor_area(hwnd: HWND, caret_logical: Rect<LogicalPx>, scale: ScaleFactor) {
    let phys = caret_logical.snap_to_pixel(scale);
    let x = phys.x.0 as i32;
    let y_bottom = (phys.y.0 + phys.height.0 + 2.0 * scale.0).round() as i32;
    let y_top = phys.y.0 as i32;

    unsafe {
        let himc = ImmGetContext(hwnd);
        if himc.is_invalid() {
            return;
        }

        let comp_form = COMPOSITIONFORM {
            dwStyle: CFS_POINT,
            ptCurrentPos: POINT { x, y: y_top },
            rcArea: RECT {
                left: x,
                top: y_top,
                right: x + (phys.width.0.max(2.0) as i32),
                bottom: y_bottom,
            },
        };
        let _ = ImmSetCompositionWindow(himc, &comp_form);

        // 同时设置 CANDIDATEFORM + CFS_EXCLUDE，兼容搜狗/微信/日文 IME 避让当前输入行
        let cand_pos = CANDIDATEFORM {
            dwIndex: 0,
            dwStyle: CFS_CANDIDATEPOS,
            ptCurrentPos: POINT { x, y: y_bottom },
            rcArea: RECT::default(),
        };
        let _ = ImmSetCandidateWindow(himc, &cand_pos);

        let cand_exclude = CANDIDATEFORM {
            dwIndex: 0,
            dwStyle: CFS_EXCLUDE,
            ptCurrentPos: POINT { x, y: y_top },
            rcArea: RECT {
                left: x,
                top: y_top,
                right: x + (phys.width.0.max(2.0) as i32),
                bottom: y_bottom,
            },
        };
        let _ = ImmSetCandidateWindow(himc, &cand_exclude);

        let _ = ImmReleaseContext(hwnd, himc);
    }
}

/// 处理 WM_IME_COMPOSITION，提取上屏结果串（GCS_RESULTSTR）与组字串（GCS_COMPSTR）
pub fn handle_ime_composition(hwnd: HWND, lparam_flags: u32) -> ImeCompositionUpdate {
    let mut update = ImeCompositionUpdate {
        committed: None,
        preedit: None,
    };

    unsafe {
        if lparam_flags == 0 {
            update.preedit = Some((String::new(), 0));
            return update;
        }

        let himc = ImmGetContext(hwnd);
        if himc.is_invalid() {
            return update;
        }

        if (lparam_flags & GCS_RESULTSTR.0) != 0 {
            if let Some(s) = read_ime_string(himc, GCS_RESULTSTR) {
                if !s.is_empty() {
                    update.committed = Some(s);
                }
            }
        }

        if (lparam_flags & GCS_COMPSTR.0) != 0 {
            let text = read_ime_string(himc, GCS_COMPSTR).unwrap_or_default();
            let cursor = ImmGetCompositionStringW(himc, GCS_CURSORPOS, None, 0).max(0) as usize;
            update.preedit = Some((text, cursor));
        }

        let _ = ImmReleaseContext(hwnd, himc);
    }

    update
}

unsafe fn read_ime_string(
    himc: windows::Win32::UI::Input::Ime::HIMC,
    kind: windows::Win32::UI::Input::Ime::IME_COMPOSITION_STRING,
) -> Option<String> {
    let byte_len = ImmGetCompositionStringW(himc, kind, None, 0);
    if byte_len <= 0 {
        return Some(String::new());
    }
    let u16_len = (byte_len as usize) / 2;
    let mut buf = vec![0u16; u16_len];
    let written = ImmGetCompositionStringW(
        himc,
        kind,
        Some(buf.as_mut_ptr() as *mut core::ffi::c_void),
        byte_len as u32,
    );
    if written <= 0 {
        return Some(String::new());
    }
    let actual_u16 = (written as usize) / 2;
    Some(String::from_utf16_lossy(&buf[..actual_u16]))
}
