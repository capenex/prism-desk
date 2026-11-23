//! Typst `Frame` text layout extraction, hit-testing, and drag-to-select state.

use typst::layout::{Abs, Frame, FrameItem, Transform};
use typst::text::TextItem;
use typst_layout::PagedDocument;

/// Character-cluster bounding box within a [`TypstTextSpan`].
#[derive(Debug, Clone, PartialEq)]
pub struct TypstGlyphBox {
    pub byte_start: usize, pub byte_end: usize, pub x_left_pt: f32, pub x_right_pt: f32,
}

/// Positioned shaped text run extracted from a Typst `Frame` in logical pt coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct TypstTextSpan {
    pub text: String,
    pub x_pt: f32, pub y_top_pt: f32, pub width_pt: f32, pub height_pt: f32, pub baseline_y_pt: f32,
    /// Monotonic character-boundary X positions (`len == char_count + 1`) in document pt.
    pub glyph_x_edges_pt: Vec<f32>,
    /// Per-cluster glyph boxes derived from Typst's shaped `Glyph` advances.
    pub glyphs: Vec<TypstGlyphBox>,
}

impl TypstTextSpan {
    pub fn char_count(&self) -> usize { self.text.chars().count() }
    pub fn x_right_pt(&self) -> f32 { self.x_pt + self.width_pt }
    pub fn y_bottom_pt(&self) -> f32 { self.y_top_pt + self.height_pt }
    pub fn edge_x_pt(&self, char_idx: usize) -> f32 {
        self.glyph_x_edges_pt.get(char_idx.min(self.glyph_x_edges_pt.len().saturating_sub(1))).copied().unwrap_or(self.x_pt)
    }
    pub fn slice_chars(&self, char_start: usize, char_end: usize) -> &str {
        if char_start >= char_end { return ""; }
        self.text.get(char_to_byte(&self.text, char_start)..char_to_byte(&self.text, char_end)).unwrap_or("")
    }
}

/// Pure deterministic pointer drag-selection state over a tiled Typst document.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TypstSelectionState {
    pub anchor_pt: Option<[f32; 2]>, pub focus_pt: Option<[f32; 2]>, pub dragging: bool, all_selected: bool,
}

impl TypstSelectionState {
    pub const fn new() -> Self { Self { anchor_pt: None, focus_pt: None, dragging: false, all_selected: false } }
    pub fn begin_drag(&mut self, pt: [f32; 2]) { *self = Self { anchor_pt: Some(pt), focus_pt: Some(pt), dragging: true, all_selected: false }; }
    pub fn update_drag(&mut self, pt: [f32; 2]) {
        if self.dragging { if self.anchor_pt.is_none() { self.anchor_pt = Some(pt); } self.focus_pt = Some(pt); }
    }
    pub fn end_drag(&mut self) { self.dragging = false; }
    pub fn clear(&mut self) { *self = Self::new(); }
    pub fn select_all(&mut self) { *self = Self { anchor_pt: None, focus_pt: None, dragging: false, all_selected: true }; }

    /// Plain text covered by the selection, inserting `\n` across distinct visual lines.
    pub fn selected_text(&self, spans: &[TypstTextSpan]) -> String {
        let Some((start, end)) = self.resolved_range(spans) else { return String::new(); };
        let line_ids = assign_line_ids(spans);
        let mut out = String::new();
        let mut prev_span: Option<usize> = None;
        for (i, span) in spans.iter().enumerate().take(end.span_idx + 1).skip(start.span_idx) {
            let c0 = if i == start.span_idx { start.char_idx } else { 0 };
            let c1 = if i == end.span_idx { end.char_idx } else { span.char_count() };
            let piece = span.slice_chars(c0, c1);
            if piece.is_empty() { continue; }
            if let Some(pi) = prev_span {
                if line_ids[pi] != line_ids[i] {
                    out.push('\n');
                } else {
                    let gap = span.edge_x_pt(c0) - spans[pi].x_right_pt();
                    let thresh = (spans[pi].height_pt.min(span.height_pt) * 0.22).max(2.0);
                    if gap > thresh && !out.chars().last().is_some_and(char::is_whitespace) && !piece.chars().next().is_some_and(char::is_whitespace) {
                        out.push(' ');
                    }
                }
            }
            out.push_str(piece);
            prev_span = Some(i);
        }
        out
    }

    /// Highlight boxes `[x_pt, y_pt, width_pt, height_pt]` in document logical pt coordinates.
    pub fn selection_rects_pt(&self, spans: &[TypstTextSpan]) -> Vec<[f32; 4]> {
        let Some((start, end)) = self.resolved_range(spans) else { return Vec::new(); };
        let line_ids = assign_line_ids(spans);
        let mut merged: Vec<(usize, f32, f32, f32, f32)> = Vec::new();
        for (i, span) in spans.iter().enumerate().take(end.span_idx + 1).skip(start.span_idx) {
            let c0 = if i == start.span_idx { start.char_idx } else { 0 };
            let c1 = if i == end.span_idx { end.char_idx } else { span.char_count() };
            if c0 >= c1 { continue; }
            let (x0, x1) = (span.edge_x_pt(c0), span.edge_x_pt(c1));
            if x1 <= x0 + 0.05 { continue; }
            let (y0, y1, lid) = (span.y_top_pt, span.y_bottom_pt(), line_ids[i]);
            let mut joined = false;
            if let Some(last) = merged.last_mut() {
                if last.0 == lid && (x0 - last.2) <= (span.height_pt * 1.4).max(16.0) {
                    last.1 = last.1.min(x0); last.2 = last.2.max(x1);
                    last.3 = last.3.min(y0); last.4 = last.4.max(y1);
                    joined = true;
                }
            }
            if !joined { merged.push((lid, x0, x1, y0, y1)); }
        }
        merged.into_iter().map(|(_, x0, x1, y0, y1)| [x0, y0, x1 - x0, y1 - y0]).collect()
    }

    fn resolved_range(&self, spans: &[TypstTextSpan]) -> Option<(CursorPos, CursorPos)> {
        if spans.is_empty() { return None; }
        if self.all_selected {
            let last = spans.len() - 1;
            return Some((CursorPos { span_idx: 0, char_idx: 0 }, CursorPos { span_idx: last, char_idx: spans[last].char_count() }));
        }
        let (ca, cf) = (hit_test_cursor(spans, self.anchor_pt?)?, hit_test_cursor(spans, self.focus_pt?)?);
        if ca == cf { None } else { Some(if ca <= cf { (ca, cf) } else { (cf, ca) }) }
    }
}

/// Extracts all shaped text runs from a compiled [`PagedDocument`] in reading order.
pub fn extract_text_spans(doc: &PagedDocument, pixel_per_pt: f32, page_gap: Abs) -> Vec<TypstTextSpan> {
    let pages = doc.pages();
    let gap_px = (pixel_per_pt * (page_gap.to_pt() as f32)).round() as u32;
    let (mut page_y_px, mut spans) = (0u32, Vec::new());
    for page in pages {
        let page_y_pt = if pages.len() <= 1 { 0.0 } else { (page_y_px as f32) / pixel_per_pt };
        walk_frame(&page.frame, Transform::translate(Abs::zero(), Abs::pt(f64::from(page_y_pt))), &mut spans);
        let page_h_px = (pixel_per_pt * (page.frame.size().y.to_pt() as f32)).round().max(1.0) as u32;
        page_y_px = page_y_px.saturating_add(page_h_px).saturating_add(gap_px);
    }
    sort_spans_reading_order(spans)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct CursorPos { span_idx: usize, char_idx: usize }
#[derive(Debug, Clone, Copy)]
struct VisualLine { start_span: usize, end_span: usize, y_top: f32, y_bottom: f32 }

fn walk_frame(frame: &Frame, ts: Transform, out: &mut Vec<TypstTextSpan>) {
    for (pos, item) in frame.items() {
        match item {
            FrameItem::Group(g) => walk_frame(&g.frame, ts.pre_concat(Transform::translate(pos.x, pos.y)).pre_concat(g.transform), out),
            FrameItem::Text(t) => if let Some(s) = extract_text_item(t, ts.pre_concat(Transform::translate(pos.x, pos.y))) { out.push(s); },
            _ => {}
        }
    }
}

fn extract_text_item(text: &TextItem, ts: Transform) -> Option<TypstTextSpan> {
    let size_pt = text.size.to_pt() as f32;
    if text.text.is_empty() || !size_pt.is_finite() || size_pt <= 0.0 { return None; }
    let m = text.font.metrics();
    let asc_pt = (m.ascender.get() as f32).clamp(0.65, 1.20) * size_pt;
    let desc_pt = (-m.descender.get() as f32).clamp(0.15, 0.42) * size_pt;
    let [ox, baseline_y_pt] = apply_tf(ts, 0.0, 0.0);
    let ([_, top_y], [_, bot_y]) = (apply_tf(ts, 0.0, -asc_pt), apply_tf(ts, 0.0, desc_pt));
    let scale_x = (ts.sx.get() as f32).abs().max(0.01);

    let mut char_bytes: Vec<usize> = text.text.char_indices().map(|(i, _)| i).collect();
    let char_count = char_bytes.len();
    char_bytes.push(text.text.len());

    let mut glyphs: Vec<TypstGlyphBox> = Vec::with_capacity(text.glyphs.len());
    let mut cx = 0.0f32;
    for g in &text.glyphs {
        let adv = (g.x_advance.at(text.size).to_pt() as f32) * scale_x;
        let (x0, x1, r) = (ox + cx, ox + cx + adv, g.range());
        cx += adv;
        let mut merged = false;
        if let Some(last) = glyphs.last_mut() {
            if last.byte_start == r.start && last.byte_end == r.end {
                last.x_left_pt = last.x_left_pt.min(x0); last.x_right_pt = last.x_right_pt.max(x1);
                merged = true;
            }
        }
        if !merged { glyphs.push(TypstGlyphBox { byte_start: r.start, byte_end: r.end, x_left_pt: x0.min(x1), x_right_pt: x0.max(x1) }); }
    }
    let width_pt = cx.max(0.0);
    let glyph_x_edges_pt = build_char_edges(ox, width_pt, char_count, &char_bytes, &glyphs);
    Some(TypstTextSpan {
        text: text.text.to_string(), x_pt: ox, y_top_pt: top_y.min(bot_y), width_pt,
        height_pt: (bot_y - top_y).abs().max(1.0), baseline_y_pt, glyph_x_edges_pt, glyphs,
    })
}

fn build_char_edges(ox: f32, w: f32, n: usize, char_bytes: &[usize], glyphs: &[TypstGlyphBox]) -> Vec<f32> {
    let mut edges = vec![f32::NAN; n + 1];
    edges[0] = ox;
    edges[n] = ox + w;
    for gb in glyphs {
        let (c0, c1) = (byte_to_char(char_bytes, gb.byte_start), byte_to_char(char_bytes, gb.byte_end));
        if c1 > c0 && c1 <= n {
            for k in 0..=(c1 - c0) {
                let x = gb.x_left_pt + (gb.x_right_pt - gb.x_left_pt) * ((k as f32) / ((c1 - c0) as f32));
                if edges[c0 + k].is_nan() || k == c1 - c0 { edges[c0 + k] = x; }
            }
        }
    }
    let mut prev = 0usize;
    for i in 1..=n {
        if !edges[i].is_nan() {
            for m in (prev + 1)..i {
                edges[m] = edges[prev] + (edges[i] - edges[prev]) * (((m - prev) as f32) / ((i - prev) as f32));
            }
            prev = i;
        }
    }
    for i in 1..=n {
        if edges[i].is_nan() || edges[i] < edges[i - 1] { edges[i] = edges[i - 1]; }
    }
    edges
}

fn sort_spans_reading_order(mut spans: Vec<TypstTextSpan>) -> Vec<TypstTextSpan> {
    spans.sort_by(|a, b| (a.y_top_pt + 0.5 * a.height_pt).total_cmp(&(b.y_top_pt + 0.5 * b.height_pt)).then_with(|| a.x_pt.total_cmp(&b.x_pt)));
    let mut lines = build_visual_lines(&spans);
    lines.sort_by(|a, b| a.y_top.total_cmp(&b.y_top));
    let mut ordered = Vec::with_capacity(spans.len());
    for line in lines {
        let mut slice: Vec<TypstTextSpan> = spans[line.start_span..line.end_span].to_vec();
        slice.sort_by(|a, b| a.x_pt.total_cmp(&b.x_pt));
        ordered.extend(slice);
    }
    ordered
}

fn build_visual_lines(spans: &[TypstTextSpan]) -> Vec<VisualLine> {
    let (mut lines, mut base): (Vec<VisualLine>, f32) = (Vec::new(), 0.0);
    for (i, span) in spans.iter().enumerate() {
        let mut joined = false;
        if let Some(last) = lines.last_mut() {
            if same_line(last.y_top, last.y_bottom, base, span) {
                last.end_span = i + 1;
                last.y_top = last.y_top.min(span.y_top_pt);
                last.y_bottom = last.y_bottom.max(span.y_bottom_pt());
                joined = true;
            }
        }
        if !joined {
            base = span.baseline_y_pt;
            lines.push(VisualLine { start_span: i, end_span: i + 1, y_top: span.y_top_pt, y_bottom: span.y_bottom_pt() });
        }
    }
    lines
}

fn assign_line_ids(spans: &[TypstTextSpan]) -> Vec<usize> {
    let mut ids = vec![0usize; spans.len()];
    for (lid, line) in build_visual_lines(spans).iter().enumerate() {
        for slot in ids.iter_mut().take(line.end_span).skip(line.start_span) { *slot = lid; }
    }
    ids
}

fn same_line(y0: f32, y1: f32, base: f32, s: &TypstTextSpan) -> bool {
    let lh = (y1 - y0).max(1.0);
    let overlap = y1.min(s.y_bottom_pt()) - y0.max(s.y_top_pt);
    overlap >= 0.35 * lh.min(s.height_pt).max(1.0) || (s.baseline_y_pt - base).abs() <= 0.35 * lh.max(s.height_pt).max(1.0)
}

fn hit_test_cursor(spans: &[TypstTextSpan], [px, py]: [f32; 2]) -> Option<CursorPos> {
    let lines = build_visual_lines(spans);
    let line = lines.iter().min_by(|a, b| {
        let da = (a.y_top - py).max(py - a.y_bottom).max(0.0);
        let db = (b.y_top - py).max(py - b.y_bottom).max(0.0);
        da.total_cmp(&db).then_with(|| (py - 0.5 * (a.y_top + a.y_bottom)).abs().total_cmp(&(py - 0.5 * (b.y_top + b.y_bottom)).abs()))
    })?;
    if px <= spans[line.start_span].x_pt { return Some(CursorPos { span_idx: line.start_span, char_idx: 0 }); }
    let last = line.end_span - 1;
    if px >= spans[last].x_right_pt() { return Some(CursorPos { span_idx: last, char_idx: spans[last].char_count() }); }
    let (mut best, mut best_d) = (line.start_span, f32::INFINITY);
    for (idx, s) in spans.iter().enumerate().take(line.end_span).skip(line.start_span) {
        let d = (s.x_pt - px).max(px - s.x_right_pt()).max(0.0);
        if d < best_d { best_d = d; best = idx; }
    }
    let span = &spans[best];
    let n = span.char_count();
    let best_char = (0..n).find(|&c| px < 0.5 * (span.edge_x_pt(c) + span.edge_x_pt(c + 1))).unwrap_or(n);
    Some(CursorPos { span_idx: best, char_idx: best_char })
}

fn apply_tf(ts: Transform, x: f32, y: f32) -> [f32; 2] {
    [(ts.sx.get() as f32) * x + (ts.kx.get() as f32) * y + (ts.tx.to_pt() as f32), (ts.ky.get() as f32) * x + (ts.sy.get() as f32) * y + (ts.ty.to_pt() as f32)]
}
fn byte_to_char(cb: &[usize], b: usize) -> usize { cb.binary_search(&b).unwrap_or_else(|i| i.min(cb.len().saturating_sub(1))) }
fn char_to_byte(s: &str, ci: usize) -> usize { s.char_indices().nth(ci).map_or(s.len(), |(b, _)| b) }

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_span(text: &str, x: f32, y: f32, cw: f32, h: f32) -> TypstTextSpan {
        let n = text.chars().count();
        TypstTextSpan {
            text: text.to_owned(), x_pt: x, y_top_pt: y, width_pt: (n as f32) * cw, height_pt: h,
            baseline_y_pt: y + h * 0.8, glyph_x_edges_pt: (0..=n).map(|i| x + (i as f32) * cw).collect(), glyphs: Vec::new(),
        }
    }

    #[test]
    fn forward_and_reverse_multiline_drag_match_and_select_all_works() {
        let spans = vec![mk_span("Hello", 10.0, 10.0, 8.0, 12.0), mk_span("世界", 58.0, 10.0, 12.0, 12.0), mk_span("Typst引擎", 10.0, 30.0, 10.0, 12.0)];
        let (mut fwd, mut rev) = (TypstSelectionState::new(), TypstSelectionState::new());
        fwd.begin_drag([26.0, 15.0]); fwd.update_drag([60.0, 35.0]); fwd.end_drag();
        rev.begin_drag([60.0, 35.0]); rev.update_drag([26.0, 15.0]); rev.end_drag();
        assert_eq!(fwd.selected_text(&spans), "llo 世界\nTypst");
        assert_eq!(rev.selected_text(&spans), fwd.selected_text(&spans));
        assert_eq!(fwd.selection_rects_pt(&spans).len(), 2);
        let mut all = TypstSelectionState::new();
        all.select_all();
        assert_eq!(all.selected_text(&spans), "Hello 世界\nTypst引擎");
        all.clear();
        assert_eq!(all.selected_text(&spans), "");
    }
}
