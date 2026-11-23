//! Production pure-Rust Typst typesetting engine for Prism-Desk.
//!
//! Compiles rich Typst markup (CJK + Latin typography, OpenType Math equations,
//! styled tables, code blocks) into transparent Straight-Alpha RGBA8 bitmaps,
//! automatically slices tall documents into GPU-atlas-safe vertical tiles, and
//! extracts exact logical-pt `Frame` text geometry for pointer drag-selection.

pub mod selection;
pub mod tiles;
pub mod world;

pub use selection::{extract_text_spans, TypstGlyphBox, TypstSelectionState, TypstTextSpan};
pub use tiles::{
    slice_rgba_vertical, TypstTile, TypstTiledDocument, DEFAULT_MAX_TILE_HEIGHT_PX,
    MAX_GPU_ATLAS_TILE_SIDE_PX,
};

use std::time::Instant;
use typst::layout::Abs;
use typst::utils::Scalar;
use typst_layout::PagedDocument;
use typst_render::{render, render_merged, RenderOptions};
use world::PrismTypstWorld;

const MULTI_PAGE_GAP_PT: f64 = 12.0;

/// Output of compiling and rasterizing a Typst document fragment into a single bitmap.
#[derive(Debug, Clone)]
pub struct TypstRenderedPage {
    pub width_px: u32,
    pub height_px: u32,
    /// Straight-alpha sRGB RGBA8 pixel buffer (`width_px * height_px * 4` bytes).
    pub rgba_straight: Vec<u8>,
    pub layout_ms: f64,
    pub raster_ms: f64,
    pub page_count: usize,
}

/// Reusable Typst typesetting engine with cached Windows system fonts.
pub struct TypstEngine {
    world: PrismTypstWorld,
    init_ms: f64,
}

impl TypstEngine {
    /// Creates a new `TypstEngine`, scanning and caching native Windows system fonts.
    pub fn new() -> Result<Self, String> {
        let t0 = Instant::now();
        let world = PrismTypstWorld::new()?;
        Ok(Self { world, init_ms: t0.elapsed().as_secs_f64() * 1000.0 })
    }

    pub fn init_ms(&self) -> f64 { self.init_ms }
    pub fn font_face_count(&self) -> usize { self.world.font_face_count() }
    pub fn loaded_families(&self) -> &[String] { self.world.loaded_families() }

    /// Compiles and rasterizes Typst `source` at the specified logical point width
    /// and HiDPI `pixel_per_pt` scale factor into a single transparent RGBA8 bitmap.
    pub fn render_rgba(&mut self, source: &str, width_pt: f32, pixel_per_pt: f32) -> Result<TypstRenderedPage, String> {
        validate_render_params(width_pt, pixel_per_pt)?;
        let (doc, layout_ms) = self.compile_document(source, width_pt)?;
        let page_count = doc.pages().len();
        let (width_px, height_px, rgba_straight, raster_ms) = rasterize_document(&doc, pixel_per_pt)?;
        Ok(TypstRenderedPage { width_px, height_px, rgba_straight, layout_ms, raster_ms, page_count })
    }

    /// Compiles, extracts `Frame` text geometry, rasterizes, and vertically slices a
    /// potentially tall Typst document into GPU-atlas-safe tiles (`<= max_tile_height_px`,
    /// hard-capped at `2044 px` per side for Prism's `2048×2048` atlas).
    pub fn render_tiled(
        &mut self,
        source: &str,
        width_pt: f32,
        pixel_per_pt: f32,
        max_tile_height_px: u32,
    ) -> Result<TypstTiledDocument, String> {
        validate_render_params(width_pt, pixel_per_pt)?;
        if max_tile_height_px == 0 {
            return Err("max_tile_height_px must be >= 1".to_owned());
        }
        let (doc, layout_ms) = self.compile_document(source, width_pt)?;
        let page_count = doc.pages().len();
        let text_spans = extract_text_spans(&doc, pixel_per_pt, Abs::pt(MULTI_PAGE_GAP_PT));
        let t_raster = Instant::now();
        let (total_width_px, total_height_px, rgba_straight, _) = rasterize_document(&doc, pixel_per_pt)?;
        let (tiles, tile_max_height_px) =
            slice_rgba_vertical(total_width_px, total_height_px, &rgba_straight, max_tile_height_px)?;
        let raster_ms = t_raster.elapsed().as_secs_f64() * 1000.0;
        Ok(TypstTiledDocument {
            total_width_px, total_height_px, pixel_per_pt, tile_max_height_px,
            tiles, text_spans, layout_ms, raster_ms, page_count,
        })
    }

    fn compile_document(&mut self, source: &str, width_pt: f32) -> Result<(PagedDocument, f64), String> {
        let full_source = build_document_source(source, width_pt);
        let t_layout = Instant::now();
        self.world.set_main_source(&full_source);
        let doc = typst::compile::<PagedDocument>(&self.world).output.map_err(|errors| {
            let messages: Vec<String> = errors.iter().map(|d| d.message.to_string()).collect();
            format!("Typst compile error: {}", messages.join(" | "))
        })?;
        let layout_ms = t_layout.elapsed().as_secs_f64() * 1000.0;
        typst::comemo::evict(10);
        if doc.pages().is_empty() {
            return Err("Typst compiled zero pages".to_owned());
        }
        Ok((doc, layout_ms))
    }
}

fn validate_render_params(width_pt: f32, pixel_per_pt: f32) -> Result<(), String> {
    if !width_pt.is_finite() || width_pt <= 1.0 {
        return Err(format!("invalid width_pt: {width_pt}"));
    }
    if !pixel_per_pt.is_finite() || pixel_per_pt <= 0.1 {
        return Err(format!("invalid pixel_per_pt: {pixel_per_pt}"));
    }
    Ok(())
}

fn rasterize_document(
    doc: &PagedDocument,
    pixel_per_pt: f32,
) -> Result<(u32, u32, Vec<u8>, f64), String> {
    let opts = RenderOptions {
        pixel_per_pt: Scalar::new(f64::from(pixel_per_pt)),
        render_bleed: false,
    };
    let t_raster = Instant::now();
    let pixmap = if doc.pages().len() == 1 {
        match doc.pages().first() {
            Some(page) => render(page, &opts),
            None => return Err("Typst document had no first page".to_owned()),
        }
    } else {
        render_merged(doc, &opts, Abs::pt(MULTI_PAGE_GAP_PT), None)
    };
    let width_px = pixmap.width();
    let height_px = pixmap.height();
    let rgba_straight = demultiply_rgba_premul(pixmap.data());
    let raster_ms = t_raster.elapsed().as_secs_f64() * 1000.0;
    Ok((width_px, height_px, rgba_straight, raster_ms))
}

fn build_document_source(body: &str, width_pt: f32) -> String {
    let mut out = String::with_capacity(body.len() + 280);
    out.push_str(&format!(
        "#set page(width: {width_pt:.2}pt, height: auto, margin: 0pt, fill: none)\n"
    ));
    out.push_str("#set text(font: (\"Segoe UI\", \"Microsoft YaHei\"), lang: \"zh\")\n");
    out.push_str("#show math.equation: set text(font: \"Cambria Math\")\n");
    out.push_str("#show raw: set text(font: (\"Consolas\", \"Microsoft YaHei\"))\n");
    out.push_str(body);
    out
}

/// Converts `tiny-skia`'s premultiplied sRGB RGBA8 buffer into straight-alpha sRGB RGBA8.
pub fn demultiply_rgba_premul(premul: &[u8]) -> Vec<u8> {
    let mut straight = vec![0u8; premul.len()];
    let (src_px, _) = premul.as_chunks::<4>();
    let (dst_px, _) = straight.as_chunks_mut::<4>();
    for (src, dst) in src_px.iter().zip(dst_px.iter_mut()) {
        let a = src[3];
        if a == 0 {
            *dst = [0, 0, 0, 0];
        } else if a == 255 {
            *dst = *src;
        } else {
            let a_u32 = u32::from(a);
            let half = a_u32 / 2;
            dst[0] = ((u32::from(src[0]) * 255 + half) / a_u32).min(255) as u8;
            dst[1] = ((u32::from(src[1]) * 255 + half) / a_u32).min(255) as u8;
            dst[2] = ((u32::from(src[2]) * 255 + half) / a_u32).min(255) as u8;
            dst[3] = a;
        }
    }
    straight
}

#[cfg(test)]
mod tests {
    use super::*;
    use prism_core::{
        col, overlay_at, render_element_with_overlays_headless_png, row, spacer, Align, Div,
        Element, ImageSvg, Text, ThemeId, UiContext, VectorIcon,
    };
    use prism_math::{Color, LogicalPx, Point, ScaleFactor};
    use std::path::PathBuf;
    use std::rc::Rc;

    #[test]
    fn demultiply_preserves_transparent_opaque_and_recovers_half_alpha() {
        let input = [0, 0, 0, 0, 200, 100, 50, 255, 128, 64, 0, 128];
        let out = demultiply_rgba_premul(&input);
        assert_eq!(&out[0..4], &[0, 0, 0, 0]);
        assert_eq!(&out[4..8], &[200, 100, 50, 255]);
        assert_eq!(out[8], 255);
        assert!((i16::from(out[9]) - 128).abs() <= 1);
        assert_eq!(&out[10..12], &[0, 128]);
    }

    #[test]
    fn engine_renders_cjk_math_table_and_warm_recompiles() {
        let mut engine = TypstEngine::new().expect("init TypstEngine");
        assert!(engine.font_face_count() >= 4, "expected Windows fonts");
        let doc_a = r##"
#set text(fill: rgb("#e2e8f0"), size: 11pt)
= 麦克斯韦方程组测试
$ nabla times bold(E) = - (partial bold(B)) / (partial t), quad integral_Omega f(x) dif x = sum_(k=1)^n alpha_k $
"##;
        let first = engine.render_rgba(doc_a, 420.0, 1.5).expect("cold compile");
        assert!(first.width_px > 400 && first.height_px > 40);
        assert_eq!(first.rgba_straight[3], 0, "corner pixel must be transparent");
        let opaque = first.rgba_straight.as_chunks::<4>().0.iter().filter(|p| p[3] > 20).count();
        assert!(opaque > 500, "expected rendered glyph pixels");

        let doc_b = r##"
#set text(fill: rgb("#e2e8f0"), size: 11pt)
= 麦克斯韦方程组测试 (增量更新)
$ nabla dot bold(B) = 0, quad mat(1, 0; 0, -1) vec(x, y) = vec(x, -y) $
"##;
        let second = engine.render_rgba(doc_b, 420.0, 1.5).expect("warm recompile");
        assert!(second.width_px > 400 && second.height_px > 40);
    }

    fn build_tall_multi_section_typst() -> String {
        let mut s = String::from(
            r##"
#set text(fill: rgb("#e2e8f0"), size: 11.5pt)
#set par(leading: 0.72em, spacing: 0.95em)
#text(size: 16.5pt, weight: "bold", fill: rgb("#f8fafc"))[Prism-Desk × Typst 长文档自动纵向切片报告]
#v(6pt)
本节展示超过 2048px GPU 图集上限的纯 Rust 长文档渲染流水线。系统会自动将完整 Straight-Alpha 位图按 1024px 切分为零接缝水平条带，并同步提取 Frame 文本几何以支持跨行拖选复制。
"##,
        );
        for idx in 1..=15 {
            s.push_str(&format!(
                r##"
#v(12pt)
#box(width: 100%, fill: rgb("#0f172a"), stroke: 0.8pt + rgb("#26354d"), radius: 8pt, inset: (x: 16pt, y: 12pt))[
  #text(size: 11pt, weight: "bold", fill: rgb("#7dd3fc"))[Section 0{idx} · 电磁场与傅里叶分析（Bilingual Mixed Passage {idx}）]
  #v(5pt)
  在 Prism-Desk 纯 GPU 架构中，第 {idx} 节验证中英混排与行内公式 $E = h nu$ 的精确字形坐标提取。跨切片边界滚动时，TypstEngine 自动保证 Tile 衔接像素连续、无任何缝隙或偏移。
  #v(6pt)
  $ nabla times bold(E)_{idx} = - (partial bold(B)_{idx}) / (partial t), quad hat(f)_{idx}(xi) = integral_(-infinity)^(infinity) f(x) e^(-2 pi i x xi) dif x $
]
"##
            ));
        }
        s
    }

    #[test]
    fn render_tiled_slices_tall_document_with_exact_seam_continuity() {
        let mut engine = TypstEngine::new().expect("init TypstEngine");
        let src = build_tall_multi_section_typst();
        let tiled = engine.render_tiled(&src, 944.0, 1.5, 1024).expect("render_tiled");
        let full = engine.render_rgba(&src, 944.0, 1.5).expect("render_rgba");

        assert!(tiled.total_height_px > 2600, "expected >2600 px tall doc, got {}", tiled.total_height_px);
        assert!(tiled.tiles.len() >= 3, "expected >=3 tiles, got {}", tiled.tiles.len());
        assert_eq!(tiled.total_width_px, full.width_px);
        assert_eq!(tiled.total_height_px, full.height_px);
        assert_eq!(tiled.tiles.iter().map(|t| t.height_px).sum::<u32>(), tiled.total_height_px);

        let mut stitched = Vec::with_capacity(full.rgba_straight.len());
        let mut expected_y = 0u32;
        for tile in &tiled.tiles {
            assert_eq!(tile.y_offset_px, expected_y);
            assert!(tile.height_px <= 1024);
            assert!(tile.width_px <= MAX_GPU_ATLAS_TILE_SIDE_PX);
            expected_y += tile.height_px;
            stitched.extend_from_slice(&tile.rgba_straight);
        }
        assert_eq!(stitched, full.rgba_straight, "stitched tiles must match full bitmap byte-for-byte");
    }

    #[test]
    fn frame_text_extraction_and_drag_selection_bilingual_math() {
        let mut engine = TypstEngine::new().expect("init TypstEngine");
        let doc_src = r##"
#set text(fill: rgb("#e2e8f0"), size: 12pt)
#set par(leading: 0.75em, spacing: 1.0em)
PrismAlpha 测试第一行 EnglishText

第二行包含 TypstFrame 与公式 $alpha + beta = gamma$
"##;
        let tiled = engine.render_tiled(doc_src, 520.0, 1.5, 1024).expect("render_tiled");
        assert!(!tiled.text_spans.is_empty());
        for span in &tiled.text_spans {
            assert!(span.width_pt > 0.0 && span.height_pt > 0.0);
        }
        let all_joined: String = tiled.text_spans.iter().map(|s| s.text.as_str()).collect();
        assert!(all_joined.contains("PrismAlpha") && all_joined.contains("测试第一行") && all_joined.contains("TypstFrame"));

        // 1. Single-line partial drag inside "PrismAlpha".
        let s0 = tiled.text_spans.iter().find(|s| s.text.contains("PrismAlpha")).expect("PrismAlpha span");
        let cy0 = s0.y_top_pt + 0.5 * s0.height_pt;
        let mut single = TypstSelectionState::new();
        single.begin_drag([s0.edge_x_pt(0) + 0.2, cy0]);
        single.update_drag([s0.edge_x_pt(5) + 0.2, cy0]);
        single.end_drag();
        assert_eq!(single.selected_text(&tiled.text_spans), "Prism");
        assert_eq!(single.selection_rects_pt(&tiled.text_spans).len(), 1);

        // 2. Multi-line forward vs reverse drag must yield identical multi-line text with '\n'.
        let s1 = tiled.text_spans.iter().find(|s| s.text.contains("TypstFrame")).expect("TypstFrame span");
        let cy1 = s1.y_top_pt + 0.5 * s1.height_pt;
        let p_start = [s0.edge_x_pt(5) + 0.2, cy0];
        let p_end = [s1.edge_x_pt(5) + 0.2, cy1];

        let (mut fwd, mut rev) = (TypstSelectionState::new(), TypstSelectionState::new());
        fwd.begin_drag(p_start); fwd.update_drag(p_end); fwd.end_drag();
        rev.begin_drag(p_end); rev.update_drag(p_start); rev.end_drag();
        let fwd_text = fwd.selected_text(&tiled.text_spans);
        assert_eq!(fwd_text, rev.selected_text(&tiled.text_spans));
        assert!(fwd_text.contains('\n') && fwd_text.contains("Alpha") && fwd_text.contains("Typst"));
        assert!(fwd.selection_rects_pt(&tiled.text_spans).len() >= 2);

        // 3. select_all returns full multi-line document text.
        let mut all = TypstSelectionState::new();
        all.select_all();
        let full_text = all.selected_text(&tiled.text_spans);
        assert!(full_text.contains("PrismAlpha") && full_text.contains("TypstFrame") && full_text.contains('\n'));
    }

    #[test]
    fn b3_visual_proof_tiled_document_with_selection_overlay() {
        let out_path = std::env::var_os("PRISM_B3_DEMO_OUT")
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir().join("prism_b3_typst_demo.png"));

        let mut engine = TypstEngine::new().expect("init TypstEngine");
        let scale = 1.5f32;
        let doc = engine
            .render_tiled(&build_tall_multi_section_typst(), 944.0, scale, DEFAULT_MAX_TILE_HEIGHT_PX)
            .expect("render_tiled visual proof");
        assert!(doc.total_height_px > 2200 && doc.tiles.len() >= 3);

        // Tile 0 | Tile 1 seam sits at y = 768 / 1.5 = 512.0 pt, centered in the 512 pt viewport.
        let seam_y_pt = doc.tiles[1].logical_y_offset_pt(scale);
        let scroll_y_pt = (seam_y_pt - 245.0).max(0.0);
        let viewport_h = 512.0f32;

        // Select a bilingual Chinese + English + Math passage spanning right across the tile seam.
        let start_span = doc
            .text_spans
            .iter()
            .find(|s| s.y_top_pt >= seam_y_pt - 95.0 && s.text.contains("Section"))
            .expect("section header near tile seam");
        let end_span = doc
            .text_spans
            .iter()
            .find(|s| s.y_top_pt >= seam_y_pt + 20.0 && s.text.contains("TypstEngine"))
            .unwrap_or_else(|| {
                doc.text_spans
                    .iter()
                    .find(|s| s.y_top_pt >= start_span.y_top_pt + 22.0)
                    .expect("second line across tile seam")
            });

        let mut sel = TypstSelectionState::new();
        sel.begin_drag([start_span.x_pt + 2.0, start_span.y_top_pt + 0.5 * start_span.height_pt]);
        sel.update_drag([end_span.x_right_pt() - 1.0, end_span.y_top_pt + 0.5 * end_span.height_pt]);
        sel.end_drag();

        let copied = sel.selected_text(&doc.text_spans);
        let rects = sel.selection_rects_pt(&doc.text_spans);
        assert!(!copied.is_empty() && rects.len() >= 2, "expected multi-line selection rects");

        // Mount only the visible tiles intersecting the viewport so two 768px tiles fit cleanly
        // inside Prism's 2048×2048 GPU atlas alongside DirectWrite UI text glyphs.
        let visible = doc.visible_tiles(scroll_y_pt, viewport_h);
        assert!(visible.len() >= 2, "expected viewport to straddle Tile 0 | Tile 1 seam");
        let stack_offset_y = visible[0].logical_y_offset_pt(scale) - scroll_y_pt;

        let mut tile_stack = col().width(944.0).gap(0.0).visual_offset(0.0, stack_offset_y);
        for tile in visible {
            let tile_id = 0x5459_5053_5403_0000u64 + (tile.index as u64);
            let img = ImageSvg::rgba(tile_id, tile.width_px, tile.height_px, Rc::new(tile.rgba_straight.clone()), 0.0)
                .dimensions(tile.logical_width_pt(scale), tile.logical_height_pt(scale));
            tile_stack = tile_stack.child(img);
        }

        let (bg_canvas, bg_bar, bg_card) = (
            Color::from_rgba8(10, 14, 23, 255),
            Color::from_rgba8(15, 21, 34, 255),
            Color::from_rgba8(17, 24, 39, 255),
        );
        let (border, cyan, text_hi, text_lo) = (
            Color::from_rgba8(38, 50, 72, 255),
            Color::from_rgba8(56, 189, 248, 255),
            Color::from_rgba8(241, 245, 249, 255),
            Color::from_rgba8(148, 163, 184, 255),
        );

        let header = row().width_full().height(48.0).padding_xy(24.0, 0.0).bg(bg_bar).border(1.0, border).align(Align::Center).gap(10.0)
            .child(ImageSvg::icon(VectorIcon::PrismMark, 18.0, cyan))
            .child(Text::new("Prism-Desk × Typst · B3 自动切片与 Frame 文本选区").bold().size(14.0).color(text_hi))
            .child(spacer())
            .child(Text::new(format!("Tile 0|1 Seam @ y={:.0}pt · {} visible/{} total", seam_y_pt, visible.len(), doc.tiles.len())).mono().size(10.5).color(cyan));

        let viewport = col().width(944.0).height(viewport_h).clip().child(tile_stack);
        let card = col().width_full().height(544.0).padding_xy(24.0, 16.0).radius(12.0).bg(bg_card).border(1.0, border).child(viewport);

        let preview: String = copied.replace('\n', " ↵ ").chars().take(66).collect();
        let status_left = format!(
            "{} tiles · max {} px · 0 seams · {}×{} px",
            doc.tiles.len(), doc.tile_max_height_px, doc.total_width_px, doc.total_height_px
        );
        let footer = row().width_full().height(44.0).padding_xy(24.0, 0.0).bg(bg_bar).border(1.0, border).align(Align::Center).gap(12.0)
            .child(Text::new(status_left).mono().size(10.5).color(cyan))
            .child(spacer())
            .child(Text::new(format!("Copied: \"{preview}…\"")).size(10.5).color(text_lo));

        let root: Element = col().width_full().height_full().bg(bg_canvas)
            .child(header)
            .child(col().width_full().flex_grow(1.0).padding_xy(24.0, 12.0).child(card))
            .child(footer)
            .into();

        let (origin_x, origin_y) = (48.0f32, 76.0f32);
        let overlays: Vec<Element> = rects
            .iter()
            .filter_map(|&[rx, ry, rw, rh]| {
                let vy = ry - scroll_y_pt;
                if vy + rh < 0.0 || vy > viewport_h { return None; }
                let highlight = Div::new().width(rw).height(rh).radius(3.0).bg(Color::from_rgba8(56, 189, 248, 72));
                Some(overlay_at(Point::new(LogicalPx(origin_x + rx), LogicalPx(origin_y + vy)), highlight).into())
            })
            .collect();
        assert!(!overlays.is_empty(), "expected visible selection overlays inside viewport");

        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent).expect("create visual proof dir");
        }
        let mut ctx = UiContext::new(ThemeId::InkNight);
        render_element_with_overlays_headless_png(
            &root, &overlays, &mut ctx, (1040.0 * scale).round() as u32, (660.0 * scale).round() as u32,
            ScaleFactor(scale), true, &out_path,
        ).expect("render B3 visual proof PNG");
        println!(
            "B3 Visual Proof : {} tiles ({} visible, {}x{} px, seam_y={:.1}pt, scroll_y={:.1}pt, rects={}, copied={:?})",
            doc.tiles.len(), visible.len(), doc.total_width_px, doc.total_height_px, seam_y_pt, scroll_y_pt, rects.len(), copied
        );
        assert!(std::fs::metadata(&out_path).expect("PNG metadata").len() > 10_000);
    }
}
