//! Isolated pure-Rust Typst typesetting prototype for Prism-Desk.
//!
//! Compiles rich Typst markup (CJK + Latin typography, OpenType Math equations,
//! styled tables, code blocks) into transparent Straight-Alpha RGBA8 bitmaps
//! ready for direct zero-modification display via Prism-Desk's `ImageSvg::rgba`.

pub mod world;

use std::time::Instant;
use typst::layout::Abs;
use typst::utils::Scalar;
use typst_layout::PagedDocument;
use typst_render::{render, render_merged, RenderOptions};
use world::PrismTypstWorld;

/// Output of compiling and rasterizing a Typst document fragment.
#[derive(Debug, Clone)]
pub struct TypstRenderedPage {
    /// Physical pixel width of the rasterized bitmap.
    pub width_px: u32,
    /// Physical pixel height of the rasterized bitmap.
    pub height_px: u32,
    /// Straight-alpha sRGB RGBA8 pixel buffer (`width_px * height_px * 4` bytes),
    /// matching Prism-Desk's `ImageSvg::rgba` (`AtlasSamplingMode::StraightRgba`).
    pub rgba_straight: Vec<u8>,
    /// Typst parse + evaluate + layout time in milliseconds.
    pub layout_ms: f64,
    /// `tiny-skia` vector rasterization + un-premultiplication time in milliseconds.
    pub raster_ms: f64,
    /// Number of rendered pages in the compiled document.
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
        let init_ms = t0.elapsed().as_secs_f64() * 1000.0;
        Ok(Self { world, init_ms })
    }

    /// Time taken to initialize the Typst standard library and load system fonts (ms).
    pub fn init_ms(&self) -> f64 {
        self.init_ms
    }

    /// Number of loaded OpenType font faces in the engine's font book.
    pub fn font_face_count(&self) -> usize {
        self.world.font_face_count()
    }

    /// Distinct font family names registered in the engine.
    pub fn loaded_families(&self) -> &[String] {
        self.world.loaded_families()
    }

    /// Compiles and rasterizes Typst `source` at the specified logical point width
    /// and HiDPI `pixel_per_pt` scale factor into a transparent Straight-Alpha RGBA8 bitmap.
    ///
    /// A lightweight preamble sets transparent background (`fill: none`), `height: auto`,
    /// and Windows font defaults (`Segoe UI`, `Microsoft YaHei`, `Cambria Math`, `Consolas`).
    /// Any `#set` / `#show` rules inside `source` override these defaults naturally.
    pub fn render_rgba(
        &mut self,
        source: &str,
        width_pt: f32,
        pixel_per_pt: f32,
    ) -> Result<TypstRenderedPage, String> {
        if !width_pt.is_finite() || width_pt <= 1.0 {
            return Err(format!("invalid width_pt: {width_pt}"));
        }
        if !pixel_per_pt.is_finite() || pixel_per_pt <= 0.1 {
            return Err(format!("invalid pixel_per_pt: {pixel_per_pt}"));
        }

        let full_source = build_document_source(source, width_pt);
        let t_layout = Instant::now();
        self.world.set_main_source(&full_source);

        let warned = typst::compile::<PagedDocument>(&self.world);
        let doc = warned.output.map_err(|errors| {
            let messages: Vec<String> = errors
                .iter()
                .map(|diag| diag.message.to_string())
                .collect();
            format!("Typst compile error: {}", messages.join(" | "))
        })?;
        let layout_ms = t_layout.elapsed().as_secs_f64() * 1000.0;

        // Bound comemo's incremental cache while keeping warm entries hot.
        typst::comemo::evict(10);

        let page_count = doc.pages().len();
        if page_count == 0 {
            return Err("Typst compiled zero pages".to_owned());
        }

        let opts = RenderOptions {
            pixel_per_pt: Scalar::new(f64::from(pixel_per_pt)),
            render_bleed: false,
        };

        let t_raster = Instant::now();
        let pixmap = if page_count == 1 {
            match doc.pages().first() {
                Some(page) => render(page, &opts),
                None => return Err("Typst document had no first page".to_owned()),
            }
        } else {
            render_merged(&doc, &opts, Abs::pt(12.0), None)
        };

        let width_px = pixmap.width();
        let height_px = pixmap.height();
        let rgba_straight = demultiply_rgba_premul(pixmap.data());
        let raster_ms = t_raster.elapsed().as_secs_f64() * 1000.0;

        Ok(TypstRenderedPage {
            width_px,
            height_px,
            rgba_straight,
            layout_ms,
            raster_ms,
            page_count,
        })
    }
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
///
/// Prism-Desk's `ImageSvg::rgba` uploads with `AtlasSamplingMode::StraightRgba`, where the
/// fragment shader converts sRGB to linear and multiplies by alpha. Un-premultiplying here
/// avoids double-premultiplication dark fringes around anti-aliased light text on dark UI.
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

    #[test]
    fn demultiply_preserves_transparent_opaque_and_recovers_half_alpha() {
        let input = [
            0, 0, 0, 0, // fully transparent
            200, 100, 50, 255, // opaque
            128, 64, 0, 128, // ~50% premultiplied (255, 128, 0)
        ];
        let out = demultiply_rgba_premul(&input);
        assert_eq!(&out[0..4], &[0, 0, 0, 0]);
        assert_eq!(&out[4..8], &[200, 100, 50, 255]);
        assert_eq!(out[8], 255);
        assert!((i16::from(out[9]) - 128).abs() <= 1);
        assert_eq!(out[10], 0);
        assert_eq!(out[11], 128);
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
        let first = engine
            .render_rgba(doc_a, 420.0, 1.5)
            .expect("cold compile");
        assert!(first.width_px > 400);
        assert!(first.height_px > 40);
        assert_eq!(
            first.rgba_straight.len(),
            (first.width_px as usize) * (first.height_px as usize) * 4
        );
        // Verify transparent background at corner (0, 0) and non-empty painted glyphs.
        assert_eq!(first.rgba_straight[3], 0, "corner pixel must be transparent");
        let opaque_pixels = first
            .rgba_straight
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[3] > 20)
            .count();
        assert!(opaque_pixels > 500, "expected rendered glyph pixels");

        let doc_b = r##"
#set text(fill: rgb("#e2e8f0"), size: 11pt)
= 麦克斯韦方程组测试 (增量更新)
$ nabla dot bold(B) = 0, quad mat(1, 0; 0, -1) vec(x, y) = vec(x, -y) $
"##;
        let second = engine
            .render_rgba(doc_b, 420.0, 1.5)
            .expect("warm recompile");
        assert!(second.width_px > 400);
        assert!(second.height_px > 40);
    }
}
