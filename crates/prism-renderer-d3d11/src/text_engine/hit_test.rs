//! DirectWrite 多行命中测试、光学基线光标度量与无缝跨行选区矩形（严格处理软折行、硬换行 `\n` 与 UTF-16 代理对）

use super::layout::LayoutCache;
use super::types::{FontRole, RichTextSpan};
use prism_math::{LogicalPx, PhysicalPx, Rect, ScaleFactor};
use windows::core::BOOL;
use windows::Win32::Graphics::DirectWrite::{
    IDWriteTextLayout, DWRITE_HIT_TEST_METRICS, DWRITE_LINE_METRICS,
};

#[derive(Debug, Clone, Copy)]
struct VisualLineInfo {
    top: f32,
    height: f32,
    baseline: f32,
}

#[inline]
fn phys_font_tenths(logical_font_size: LogicalPx, scale: ScaleFactor) -> u32 {
    ((logical_font_size.0 * scale.0 * 10.0).round() as u32).clamp(60, u16::MAX as u32)
}

#[inline]
fn resolve_max_phys_w(max_width: Option<LogicalPx>, scale: ScaleFactor) -> f32 {
    max_width
        .map(|w| (w.0 * scale.0).round().clamp(4.0, 7999.0))
        .unwrap_or(16384.0)
}

#[inline]
pub(crate) fn char_idx_to_utf16(text: &str, char_idx: usize) -> u32 {
    text.chars()
        .take(char_idx)
        .map(|c| c.len_utf16() as u32)
        .sum()
}

#[inline]
pub(crate) fn utf16_to_char_idx(text: &str, target_u16: u32) -> usize {
    let mut acc_u16 = 0u32;
    for (char_idx, ch) in text.chars().enumerate() {
        if acc_u16 >= target_u16 {
            return char_idx;
        }
        acc_u16 = acc_u16.saturating_add(ch.len_utf16() as u32);
    }
    text.chars().count()
}

fn is_newline_at_utf16(text: &str, target_u16: u32) -> bool {
    let mut acc_u16 = 0u32;
    for ch in text.chars() {
        if acc_u16 == target_u16 {
            return matches!(ch, '\n' | '\r');
        }
        if acc_u16 > target_u16 {
            return false;
        }
        acc_u16 = acc_u16.saturating_add(ch.len_utf16() as u32);
    }
    false
}

/// 读取 DirectWrite 排版后每一视觉行的真实 `(top, height, baseline)` 逻辑坐标
fn collect_visual_lines(layout: &IDWriteTextLayout, scale: ScaleFactor) -> Vec<VisualLineInfo> {
    let mut line_count = 0u32;
    unsafe {
        let _ = layout.GetLineMetrics(None, &mut line_count);
    }
    if line_count == 0 {
        return Vec::new();
    }
    let mut raw = vec![DWRITE_LINE_METRICS::default(); line_count as usize];
    let ok = unsafe { layout.GetLineMetrics(Some(&mut raw), &mut line_count).is_ok() };
    if !ok || line_count == 0 {
        return Vec::new();
    }
    raw.truncate(line_count as usize);

    let inv_scale = 1.0 / scale.0.max(0.0001);
    let mut lines = Vec::with_capacity(raw.len());
    let mut acc_phys_y = 0.0f32;
    for lm in &raw {
        let top = acc_phys_y * inv_scale;
        let height = lm.height * inv_scale;
        let baseline = (acc_phys_y + lm.baseline) * inv_scale;
        lines.push(VisualLineInfo {
            top,
            height,
            baseline,
        });
        acc_phys_y += lm.height;
    }
    lines
}

fn find_line_index(lines: &[VisualLineInfo], mid_y: f32) -> Option<usize> {
    if lines.is_empty() {
        return None;
    }
    for (idx, line) in lines.iter().enumerate() {
        if mid_y >= line.top - 0.25 && mid_y <= line.top + line.height + 0.25 {
            return Some(idx);
        }
    }
    lines
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            let da = (mid_y - (a.top + a.height * 0.5)).abs();
            let db = (mid_y - (b.top + b.height * 0.5)).abs();
            da.total_cmp(&db)
        })
        .map(|(i, _)| i)
}

fn hit_test_layout_point(
    layout: &IDWriteTextLayout,
    text: &str,
    local_x: LogicalPx,
    local_y: LogicalPx,
    scale: ScaleFactor,
) -> usize {
    if text.is_empty() {
        return 0;
    }
    let phys_x = (local_x.0 * scale.0).max(0.0);
    let phys_y = (local_y.0 * scale.0).max(0.0);
    let mut is_trailing = BOOL(0);
    let mut is_inside = BOOL(0);
    let mut hit = DWRITE_HIT_TEST_METRICS::default();

    let ok = unsafe {
        layout
            .HitTestPoint(phys_x, phys_y, &mut is_trailing, &mut is_inside, &mut hit)
            .is_ok()
    };
    if !ok {
        return text.chars().count();
    }

    // 命中行尾换行符时不越过 `\n`，确保点击某行右侧空白时光标落在该行末尾而非下一行行首
    let target_u16 = if is_newline_at_utf16(text, hit.textPosition) {
        hit.textPosition
    } else if is_trailing.as_bool() {
        hit.textPosition.saturating_add(hit.length)
    } else {
        hit.textPosition
    };
    utf16_to_char_idx(text, target_u16)
}

struct LineSelectionSpan {
    line_idx: Option<usize>,
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
}

fn hit_test_layout_range(
    layout: &IDWriteTextLayout,
    text: &str,
    start_char: usize,
    end_char: usize,
    logical_font_size: LogicalPx,
    scale: ScaleFactor,
) -> Vec<Rect<LogicalPx>> {
    if text.is_empty() {
        return Vec::new();
    }
    let total_chars = text.chars().count();
    let (s, e) = if start_char <= end_char {
        (start_char.min(total_chars), end_char.min(total_chars))
    } else {
        (end_char.min(total_chars), start_char.min(total_chars))
    };
    if s >= e {
        return Vec::new();
    }

    let start_u16 = char_idx_to_utf16(text, s);
    let end_u16 = char_idx_to_utf16(text, e);
    let len_u16 = end_u16.saturating_sub(start_u16);
    if len_u16 == 0 {
        return Vec::new();
    }

    let mut actual_count = 0u32;
    unsafe {
        let _ = layout.HitTestTextRange(start_u16, len_u16, 0.0, 0.0, None, &mut actual_count);
    }
    if actual_count == 0 {
        return Vec::new();
    }

    let mut raw = vec![DWRITE_HIT_TEST_METRICS::default(); actual_count as usize];
    let ok = unsafe {
        layout
            .HitTestTextRange(start_u16, len_u16, 0.0, 0.0, Some(&mut raw), &mut actual_count)
            .is_ok()
    };
    if !ok {
        return Vec::new();
    }
    raw.truncate(actual_count as usize);

    let lines = collect_visual_lines(layout, scale);
    let fs = logical_font_size.0;
    let min_newline_w = (fs * 0.34).max(4.0);
    let mut spans: Vec<LineSelectionSpan> = Vec::with_capacity(raw.len());

    for m in &raw {
        let x = PhysicalPx(m.left).to_logical(scale).0;
        let y = PhysicalPx(m.top).to_logical(scale).0;
        let mut w = PhysicalPx(m.width).to_logical(scale).0;
        let h = PhysicalPx(m.height).to_logical(scale).0.max(fs);

        if w < 0.5 {
            if is_newline_at_utf16(text, m.textPosition) {
                w = min_newline_w;
            } else {
                continue;
            }
        }

        let line_idx = find_line_index(&lines, y + h * 0.5);
        let (opt_top, opt_bottom) = match line_idx.and_then(|i| lines.get(i)) {
            Some(line) => {
                // 基于真实排版基线收束单行选区上下边界：
                // 避免 DirectWrite 顶部过大内行距造成上方虚胖，同时完整包住英文下伸部/逗号
                let t = (line.baseline - fs * 0.94)
                    .max(line.top)
                    .min(line.top + line.height - fs * 0.90);
                let b = (line.baseline + fs * 0.30).max(t + fs * 1.15);
                (t.max(0.0), b)
            }
            None => (y.max(0.0), y + h),
        };

        // 合并同一视觉行内因中英/Emoji/代码着色切出的相邻片段，杜绝行内拼接缝
        let merged_into_prev = if let Some(prev) = spans.last_mut() {
            let same_line = match (prev.line_idx, line_idx) {
                (Some(a), Some(b)) => a == b,
                _ => {
                    let overlap = prev.bottom.min(opt_bottom) - prev.top.max(opt_top);
                    let min_h = (prev.bottom - prev.top).min(opt_bottom - opt_top).max(1.0);
                    overlap >= min_h * 0.55
                }
            };
            if same_line {
                prev.left = prev.left.min(x);
                prev.right = prev.right.max(x + w);
                prev.top = prev.top.min(opt_top);
                prev.bottom = prev.bottom.max(opt_bottom);
                true
            } else {
                false
            }
        } else {
            false
        };

        if !merged_into_prev {
            spans.push(LineSelectionSpan {
                line_idx,
                left: x,
                right: x + w,
                top: opt_top,
                bottom: opt_bottom,
            });
        }
    }

    // 相邻视觉行之间执行无缝垂直拼接：
    // 以「上一行下伸部」与「下一行上伸部」的光学中点为分界线，保证 prev.bottom == next.top（0 缝隙、0 重叠亮带）
    for i in 1..spans.len() {
        let (prev_idx, cur_idx) = (spans[i - 1].line_idx, spans[i].line_idx);
        let is_adjacent = match (prev_idx, cur_idx) {
            (Some(a), Some(b)) => b == a + 1,
            _ => (spans[i].top - spans[i - 1].bottom).abs() <= fs * 0.6,
        };
        if !is_adjacent {
            continue;
        }
        let raw_seam = match (
            prev_idx.and_then(|idx| lines.get(idx)),
            cur_idx.and_then(|idx| lines.get(idx)),
        ) {
            (Some(la), Some(lb)) => ((la.baseline + fs * 0.22) + (lb.baseline - fs * 0.80)) * 0.5,
            _ => (spans[i - 1].bottom + spans[i].top) * 0.5,
        };
        let min_seam = spans[i - 1].top + fs * 0.90;
        let max_seam = spans[i].bottom - fs * 0.90;
        let seam = if min_seam <= max_seam {
            raw_seam.clamp(min_seam, max_seam)
        } else {
            (spans[i - 1].bottom + spans[i].top) * 0.5
        };
        spans[i - 1].bottom = seam;
        spans[i].top = seam;
    }

    spans
        .into_iter()
        .map(|sp| {
            Rect::<LogicalPx>::from_xywh(
                sp.left,
                sp.top,
                (sp.right - sp.left).max(1.0),
                (sp.bottom - sp.top).max(fs * 0.90),
            )
        })
        .collect()
}

impl LayoutCache {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn hit_test_point_wrapped(
        &mut self,
        text: &str,
        local_x: LogicalPx,
        local_y: LogicalPx,
        role: FontRole,
        logical_font_size: LogicalPx,
        max_width: Option<LogicalPx>,
        scale: ScaleFactor,
    ) -> usize {
        if text.is_empty() {
            return 0;
        }
        let tenths = phys_font_tenths(logical_font_size, scale);
        let max_phys_w = resolve_max_phys_w(max_width, scale);
        let Ok(layout) = self.build_layout(text, role, tenths, max_phys_w, false) else {
            return text.chars().count();
        };
        hit_test_layout_point(&layout, text, local_x, local_y, scale)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn hit_test_point_rich_wrapped(
        &mut self,
        spans: &[RichTextSpan],
        plain_text: &str,
        local_x: LogicalPx,
        local_y: LogicalPx,
        base_role: FontRole,
        logical_font_size: LogicalPx,
        max_width: Option<LogicalPx>,
        scale: ScaleFactor,
    ) -> usize {
        if plain_text.is_empty() || spans.is_empty() {
            return 0;
        }
        let tenths = phys_font_tenths(logical_font_size, scale);
        let max_phys_w = resolve_max_phys_w(max_width, scale);
        let Ok(layout) = self.build_rich_layout(spans, base_role, tenths, max_phys_w, false) else {
            return plain_text.chars().count();
        };
        hit_test_layout_point(&layout, plain_text, local_x, local_y, scale)
    }

    /// 返回 `(caret_x, line_top, line_height, baseline_y)` 逻辑像素坐标（基于 DirectWrite 真实行基线）
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn caret_visual_metrics_wrapped(
        &mut self,
        text: &str,
        char_idx: usize,
        role: FontRole,
        logical_font_size: LogicalPx,
        max_width: Option<LogicalPx>,
        scale: ScaleFactor,
    ) -> (f32, f32, f32, f32) {
        let fs = logical_font_size.0;
        let fallback_line_h = (fs * 1.35).ceil();
        let fallback_base = fs * 1.08;
        let tenths = phys_font_tenths(logical_font_size, scale);
        let max_phys_w = resolve_max_phys_w(max_width, scale);

        if text.is_empty() {
            if let Ok(layout) = self.build_layout("Ag中", role, tenths, max_phys_w, false) {
                let lines = collect_visual_lines(&layout, scale);
                if let Some(first) = lines.first() {
                    return (0.0, 0.0, first.height.max(fs), first.baseline);
                }
            }
            return (0.0, 0.0, fallback_line_h, fallback_base);
        }

        let Ok(layout) = self.build_layout(text, role, tenths, max_phys_w, false) else {
            return (0.0, 0.0, fallback_line_h, fallback_base);
        };

        let clamped = char_idx.min(text.chars().count());
        let utf16_pos = char_idx_to_utf16(text, clamped);
        let mut px = 0.0f32;
        let mut py = 0.0f32;
        let mut hit = DWRITE_HIT_TEST_METRICS::default();
        if unsafe {
            layout
                .HitTestTextPosition(utf16_pos, false, &mut px, &mut py, &mut hit)
                .is_ok()
        } {
            let lx = PhysicalPx(px).to_logical(scale).0;
            let raw_top = PhysicalPx(py).to_logical(scale).0;
            let raw_h = PhysicalPx(hit.height).to_logical(scale).0.max(fs);
            let lines = collect_visual_lines(&layout, scale);
            if let Some(line) =
                find_line_index(&lines, raw_top + raw_h * 0.5).and_then(|i| lines.get(i))
            {
                return (lx, line.top, line.height.max(fs), line.baseline);
            }
            (lx, raw_top, raw_h, raw_top + raw_h * 0.78)
        } else {
            (0.0, 0.0, fallback_line_h, fallback_base)
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn caret_rect_wrapped(
        &mut self,
        text: &str,
        char_idx: usize,
        role: FontRole,
        logical_font_size: LogicalPx,
        max_width: Option<LogicalPx>,
        scale: ScaleFactor,
    ) -> (f32, f32, f32) {
        let (x, line_top, line_h, _) = self.caret_visual_metrics_wrapped(
            text,
            char_idx,
            role,
            logical_font_size,
            max_width,
            scale,
        );
        (x, line_top, line_h)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn selection_rects_wrapped(
        &mut self,
        text: &str,
        start_char: usize,
        end_char: usize,
        role: FontRole,
        logical_font_size: LogicalPx,
        max_width: Option<LogicalPx>,
        scale: ScaleFactor,
    ) -> Vec<Rect<LogicalPx>> {
        if text.is_empty() || start_char == end_char {
            return Vec::new();
        }
        let tenths = phys_font_tenths(logical_font_size, scale);
        let max_phys_w = resolve_max_phys_w(max_width, scale);
        let Ok(layout) = self.build_layout(text, role, tenths, max_phys_w, false) else {
            return Vec::new();
        };
        hit_test_layout_range(&layout, text, start_char, end_char, logical_font_size, scale)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn selection_rects_rich_wrapped(
        &mut self,
        spans: &[RichTextSpan],
        plain_text: &str,
        start_char: usize,
        end_char: usize,
        base_role: FontRole,
        logical_font_size: LogicalPx,
        max_width: Option<LogicalPx>,
        scale: ScaleFactor,
    ) -> Vec<Rect<LogicalPx>> {
        if plain_text.is_empty() || spans.is_empty() || start_char == end_char {
            return Vec::new();
        }
        let tenths = phys_font_tenths(logical_font_size, scale);
        let max_phys_w = resolve_max_phys_w(max_width, scale);
        let Ok(layout) = self.build_rich_layout(spans, base_role, tenths, max_phys_w, false) else {
            return Vec::new();
        };
        hit_test_layout_range(
            &layout,
            plain_text,
            start_char,
            end_char,
            logical_font_size,
            scale,
        )
    }

    pub(crate) fn measure_text_height_wrapped(
        &mut self,
        text: &str,
        role: FontRole,
        logical_font_size: LogicalPx,
        max_width: Option<LogicalPx>,
        scale: ScaleFactor,
    ) -> LogicalPx {
        self.measure_text(text, role, logical_font_size, scale, max_width)
            .height
    }
}
