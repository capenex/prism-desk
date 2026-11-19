//! DirectWrite 多行命中测试、光标坐标与跨行选区矩形（严格处理软折行、硬换行 `\n` 与 UTF-16 代理对）

use super::layout::LayoutCache;
use super::types::{FontRole, RichTextSpan};
use prism_math::{LogicalPx, PhysicalPx, Rect, ScaleFactor};
use windows::core::BOOL;
use windows::Win32::Graphics::DirectWrite::{IDWriteTextLayout, DWRITE_HIT_TEST_METRICS};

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

    let min_newline_w = (logical_font_size.0 * 0.34).max(4.0);
    let mut merged: Vec<Rect<LogicalPx>> = Vec::with_capacity(raw.len());

    for m in &raw {
        let x = PhysicalPx(m.left).to_logical(scale).0;
        let y = PhysicalPx(m.top).to_logical(scale).0;
        let mut w = PhysicalPx(m.width).to_logical(scale).0;
        let h = PhysicalPx(m.height).to_logical(scale).0.max(logical_font_size.0);

        if w < 0.5 {
            if is_newline_at_utf16(text, m.textPosition) {
                w = min_newline_w;
            } else {
                continue;
            }
        }

        let rect = Rect::<LogicalPx>::from_xywh(x, y, w, h);
        // 合并同一视觉行内因中英/Emoji 字体切换拆出的相邻片段，消除行内选区拼缝
        if let Some(prev) = merged.last_mut() {
            let prev_bottom = prev.y.0 + prev.height.0;
            let cur_bottom = rect.y.0 + rect.height.0;
            let overlap = prev_bottom.min(cur_bottom) - prev.y.0.max(rect.y.0);
            let min_h = prev.height.0.min(rect.height.0).max(1.0);
            if overlap >= min_h * 0.55 {
                let left = prev.x.0.min(rect.x.0);
                let right = (prev.x.0 + prev.width.0).max(rect.x.0 + rect.width.0);
                let top = prev.y.0.min(rect.y.0);
                let bottom = prev_bottom.max(cur_bottom);
                *prev = Rect::<LogicalPx>::from_xywh(left, top, (right - left).max(1.0), bottom - top);
                continue;
            }
        }
        merged.push(rect);
    }

    merged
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
        let fallback_line_h = (logical_font_size.0 * 1.35).ceil();
        let tenths = phys_font_tenths(logical_font_size, scale);
        let max_phys_w = resolve_max_phys_w(max_width, scale);

        if text.is_empty() {
            let line_h = self
                .build_layout("Ag中", role, tenths, max_phys_w, false)
                .ok()
                .and_then(|layout| {
                    let mut px = 0.0f32;
                    let mut py = 0.0f32;
                    let mut hit = DWRITE_HIT_TEST_METRICS::default();
                    unsafe {
                        layout
                            .HitTestTextPosition(0, false, &mut px, &mut py, &mut hit)
                            .ok()
                            .map(|()| PhysicalPx(hit.height).to_logical(scale).0)
                    }
                })
                .unwrap_or(fallback_line_h)
                .max(logical_font_size.0);
            return (0.0, 0.0, line_h);
        }

        let Ok(layout) = self.build_layout(text, role, tenths, max_phys_w, false) else {
            return (0.0, 0.0, fallback_line_h);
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
            let ly = PhysicalPx(py).to_logical(scale).0;
            let lh = PhysicalPx(hit.height)
                .to_logical(scale)
                .0
                .max(logical_font_size.0);
            (lx, ly, lh)
        } else {
            (0.0, 0.0, fallback_line_h)
        }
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

#[cfg(test)]
mod tests {
    use super::super::DirectWriteTextEngine;
    use super::*;

    #[test]
    fn single_line_cjk_latin_emoji_caret_and_hit_test_roundtrip() {
        let mut engine = DirectWriteTextEngine::new().expect("DirectWriteTextEngine");
        let scale = ScaleFactor::new(1.25);
        let text = "Hello 双子星 🚀✨ World";
        let font_sz = LogicalPx(15.0);
        let total_chars = text.chars().count();

        let mut prev_x = -1.0f32;
        for idx in 0..=total_chars {
            let (cx, cy, lh) = engine.caret_rect_wrapped(
                text,
                idx,
                FontRole::UiRegular,
                font_sz,
                None,
                scale,
            );
            assert!(lh >= font_sz.0, "line height {lh} must be >= font size");
            assert!(
                cy >= -0.5 && cy < lh * 0.35,
                "single line caret y={cy} should remain on line 0 (lh={lh})"
            );
            assert!(
                cx >= prev_x - 0.5,
                "caret x must be monotonic at char {idx}: prev={prev_x}, cur={cx}"
            );
            prev_x = cx;
        }

        // 在每个字符中点命中，必须精确映射到该字符或紧邻边界，且绝不因 Emoji UTF-16 代理对偏移
        for idx in 0..total_chars {
            let (x0, y0, lh) = engine.caret_rect_wrapped(
                text,
                idx,
                FontRole::UiRegular,
                font_sz,
                None,
                scale,
            );
            let (x1, _, _) = engine.caret_rect_wrapped(
                text,
                idx + 1,
                FontRole::UiRegular,
                font_sz,
                None,
                scale,
            );
            let probe_lead = x0 + (x1 - x0) * 0.2;
            let probe_trail = x0 + (x1 - x0) * 0.8;
            let hit_lead = engine.hit_test_point_wrapped(
                text,
                LogicalPx(probe_lead),
                LogicalPx(y0 + lh * 0.5),
                FontRole::UiRegular,
                font_sz,
                None,
                scale,
            );
            let hit_trail = engine.hit_test_point_wrapped(
                text,
                LogicalPx(probe_trail),
                LogicalPx(y0 + lh * 0.5),
                FontRole::UiRegular,
                font_sz,
                None,
                scale,
            );
            assert_eq!(hit_lead, idx, "leading hit mismatch for char {idx}");
            assert_eq!(hit_trail, idx + 1, "trailing hit mismatch for char {idx}");
        }
    }

    #[test]
    fn hard_newlines_and_soft_wrap_caret_hit_test_and_selection_rects() {
        let mut engine = DirectWriteTextEngine::new().expect("DirectWriteTextEngine");
        let scale = ScaleFactor::new(1.5);
        let font_sz = LogicalPx(14.0);
        let max_w = Some(LogicalPx(180.0));
        let text = "第一行 Prism GPU\n第二行包含很长的中英文混排句子用来触发自动软折行 🚀✨\n第三行末尾";

        let total_h = engine.measure_text_height_wrapped(
            text,
            FontRole::UiRegular,
            font_sz,
            max_w,
            scale,
        );
        assert!(
            total_h.0 >= font_sz.0 * 3.5,
            "wrapped multiline text height {} should span >= 4 visual lines",
            total_h.0
        );

        let line2_start = text.chars().position(|c| c == '\n').expect("newline") + 1;
        let (x0, y0, lh0) = engine.caret_rect_wrapped(
            text,
            0,
            FontRole::UiRegular,
            font_sz,
            max_w,
            scale,
        );
        let (x2, y2, lh2) = engine.caret_rect_wrapped(
            text,
            line2_start,
            FontRole::UiRegular,
            font_sz,
            max_w,
            scale,
        );
        assert!(x0.abs() < 1.0 && x2.abs() < 1.0);
        assert!(y2 > y0 + lh0 * 0.7, "line 2 y={y2} must be below line 1 y={y0}");

        // 点击第一行右侧空白处必须停在第一行末尾（换行符之前），绝不跳到第二行行首
        let hit_line1_end = engine.hit_test_point_wrapped(
            text,
            LogicalPx(175.0),
            LogicalPx(y0 + lh0 * 0.5),
            FontRole::UiRegular,
            font_sz,
            max_w,
            scale,
        );
        assert_eq!(hit_line1_end, line2_start - 1);

        // 点击第二行起始区域必须命中第二行
        let hit_line2 = engine.hit_test_point_wrapped(
            text,
            LogicalPx(2.0),
            LogicalPx(y2 + lh2 * 0.5),
            FontRole::UiRegular,
            font_sz,
            max_w,
            scale,
        );
        assert_eq!(hit_line2, line2_start);

        // 跨越硬换行与软折行的选区必须产出 >= 3 个逐行连续且 y 递增的选区矩形
        let total_chars = text.chars().count();
        let rects = engine.selection_rects_wrapped(
            text,
            3,
            total_chars - 2,
            FontRole::UiRegular,
            font_sz,
            max_w,
            scale,
        );
        assert!(
            rects.len() >= 3,
            "expected >= 3 wrapped selection lines, got {}",
            rects.len()
        );
        for pair in rects.windows(2) {
            assert!(
                pair[1].y.0 > pair[0].y.0 + pair[0].height.0 * 0.5,
                "selection rects must advance monotonically across visual lines: {:?} vs {:?}",
                pair[0],
                pair[1]
            );
        }
        for r in &rects {
            assert!(r.width.0 > 1.0 && r.height.0 >= font_sz.0 * 0.9);
        }

        // 反向选区（start > end）必须与正向选区结果一致
        let rev_rects = engine.selection_rects_wrapped(
            text,
            total_chars - 2,
            3,
            FontRole::UiRegular,
            font_sz,
            max_w,
            scale,
        );
        assert_eq!(rects.len(), rev_rects.len());
    }

    #[test]
    fn trailing_newline_places_caret_on_new_empty_line() {
        let mut engine = DirectWriteTextEngine::new().expect("DirectWriteTextEngine");
        let scale = ScaleFactor::new(1.0);
        let text = "Line1\n";
        let (_, y0, lh0) = engine.caret_rect_wrapped(
            text,
            0,
            FontRole::Mono,
            LogicalPx(14.0),
            Some(LogicalPx(240.0)),
            scale,
        );
        let (x1, y1, _) = engine.caret_rect_wrapped(
            text,
            text.chars().count(),
            FontRole::Mono,
            LogicalPx(14.0),
            Some(LogicalPx(240.0)),
            scale,
        );
        assert!(x1.abs() < 1.0, "caret after trailing newline should be at x=0, got {x1}");
        assert!(
            y1 > y0 + lh0 * 0.7,
            "caret after trailing newline should advance to next line: y0={y0}, y1={y1}"
        );
    }
}
