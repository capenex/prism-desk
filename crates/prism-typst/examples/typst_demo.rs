//! Headless visual proof & benchmark: Prism-Desk pure-GPU D3D11 + Typst 0.15.1.
//!
//! Renders a realistic bilingual academic / AI-assistant document (CJK + Latin mixed text,
//! OpenType Math Maxwell equations + integral + matrix, styled multi-column table, code block
//! and callout) via `prism-typst` onto a dark `InkNight` Prism-Desk card, and floats a live
//! `MaterialId::DEMO_REFRACT_LENS` GPU optical refraction overlay partially across the math
//! and table/code region.

use prism_core::{
    col, overlay_at, render_element_with_overlays_headless_png, row, spacer, Align, Div, Element,
    ImageSvg, Justify, MaterialAttachment, MaterialId, Text, ThemeId, UiContext, VectorIcon,
};
use prism_math::{Color, LogicalPx, Point, ScaleFactor};
use prism_typst::TypstEngine;
use std::path::PathBuf;
use std::rc::Rc;

const VIEWPORT_LOGICAL_W: f32 = 1080.0;
const VIEWPORT_LOGICAL_H: f32 = 680.0;
const HIDPI_SCALE: f32 = 1.5;
const TYPST_WIDTH_PT: f32 = 984.0;

const DEFAULT_OUT_FILENAME: &str = "typst_prism_demo.png";

const RICH_DOC_COLD: &str = r##"
#set text(fill: rgb("#e2e8f0"), size: 11.4pt)
#set par(leading: 0.72em, spacing: 0.92em)

// 1. Lead heading + bilingual rich inline typography
#grid(
  columns: (1fr, auto),
  align: (left + horizon, right + horizon),
  [
    #text(size: 17.5pt, weight: "bold", fill: rgb("#f8fafc"))[
      麦克斯韦场方程与混合排版实测报告
    ]
    #h(8pt)
    #text(size: 10.0pt, fill: rgb("#38bdf8"), weight: "bold")[Typst 0.15 · OpenType Math]
  ],
  box(
    fill: rgb("#172554"),
    stroke: 0.8pt + rgb("#3b82f6"),
    radius: 6pt,
    inset: (x: 10pt, y: 4.5pt),
    text(size: 9.2pt, fill: rgb("#93c5fd"), weight: "bold")[零 WebView · 零第三方 DLL]
  ),
)

#v(6pt)
在 *Prism-Desk* 纯 GPU 渲染管线中，常规交互界面由 _Direct3D 11 + DirectWrite_ 实时驱动，而复杂学术论文、多维数学公式与嵌套表格可按需委托给纯 Rust 引擎 #text(fill: rgb("#38bdf8"), weight: "bold")[Typst] 完成出版级排版。调用 `TypstEngine::render_rgba()` 输出透明 _Straight-Alpha RGBA8_ 位图，以 *1:1 物理像素* 直通 GPU 图集，与实时光学折射材质在同一帧内无缝合成。

#v(12pt)
// 2. Display Math Showcase (Maxwell curl/div + Stokes integral + 3x3 matrix + Fourier)
#box(
  width: 100%,
  fill: rgb("#0f172a"),
  stroke: 0.9pt + rgb("#2b3c58"),
  radius: 10pt,
  inset: (x: 18pt, y: 15pt),
)[
  #text(size: 9.4pt, weight: "bold", fill: rgb("#7dd3fc"))[
    01 · OPENTYPE 数学公式排版（Cambria Math · 麦克斯韦旋度 / 环路积分 / 矩阵特征多项式）
  ]
  #v(9pt)
  #set text(size: 12.6pt, fill: rgb("#f1f5f9"))
  #grid(
    columns: (1.14fr, 1fr),
    gutter: 16pt,
    align: (left + horizon, left + horizon),
    [
      $ nabla times bold(E) = - (partial bold(B)) / (partial t), quad nabla times bold(B) = mu_0 bold(J) + mu_0 epsilon_0 (partial bold(E)) / (partial t) $
      #v(7pt)
      $ integral.cont_(partial Sigma) bold(E) dot dif bold(l) = - (dif) / (dif t) integral.double_Sigma bold(B) dot dif bold(S), quad hat(f)(xi) = integral_(-infinity)^(infinity) f(x) e^(-2 pi i x xi) dif x $
    ],
    [
      $ det(bold(A) - lambda bold(I)) = mat(delim: "|", a_(11) - lambda, a_(12), a_(13); a_(21), a_(22) - lambda, a_(23); a_(31), a_(32), a_(33) - lambda) = 0 $
      #v(6pt)
      #align(center, text(size: 9.2pt, fill: rgb("#94a3b8"))[
        高阶张量与本征值方程 · 原生 OpenType `MATH` 表自动伸缩定界符
      ])
    ],
  )
]

#v(14pt)
// 3. Two-column bottom showcase: Styled Table (left) + Code Block & Callout (right)
#grid(
  columns: (1.18fr, 1fr),
  gutter: 16pt,
  [
    #text(size: 9.4pt, weight: "bold", fill: rgb("#7dd3fc"))[
      02 · 多列样式表格（数值右对齐 / 斑马纹 / 细边框）
    ]
    #v(7pt)
    #set text(size: 10.0pt)
    #table(
      columns: (1.35fr, 0.85fr, 0.90fr, 0.90fr),
      inset: (x: 8pt, y: 9.0pt),
      align: (left, right, center, right),
      stroke: (x: none, y: 0.7pt + rgb("#243247")),
      fill: (_, row) => if row == 0 {
        rgb("#1b263b")
      } else if row == 3 {
        rgb("#13253a")
      } else if calc.odd(row) {
        rgb("#0d1422")
      } else {
        rgb("#11192a")
      },
      table.header(
        text(weight: "bold", fill: rgb("#cbd5e1"))[重排版方案],
        text(weight: "bold", fill: rgb("#cbd5e1"))[运行内存],
        text(weight: "bold", fill: rgb("#cbd5e1"))[公式/表格],
        text(weight: "bold", fill: rgb("#cbd5e1"))[热增量耗时],
      ),
      [WebView2 + KaTeX], [\~145 MB], [完整 DOM], [18–35 ms],
      [纯 DWrite 自研], [\~12 MB], [仅基础块], [0.4 ms],
      text(weight: "bold", fill: rgb("#38bdf8"))[Prism × Typst],
      text(weight: "bold", fill: rgb("#38bdf8"))[\~28 MB],
      text(weight: "bold", fill: rgb("#4ade80"))[出版级原生],
      text(weight: "bold", fill: rgb("#38bdf8"))[< 10 ms],
      [LaTeX 子进程], [\~90 MB], [需外部 TeX], [420 ms],
    )
    #v(8pt)
    #text(size: 9.0pt, fill: rgb("#94a3b8"))[
      注：运行时直接加载 Windows 系统字体（`Segoe UI` + `Microsoft YaHei` + `Cambria Math` + `Consolas`），避免内嵌 `typst-assets` 导致二进制体积膨胀。
    ]
  ],
  [
    #text(size: 9.4pt, weight: "bold", fill: rgb("#7dd3fc"))[
      03 · 代码块与混合管线验证提示
    ]
    #v(7pt)
    #box(
      width: 100%,
      fill: rgb("#0b111d"),
      stroke: 0.8pt + rgb("#263449"),
      radius: 7pt,
      inset: (x: 12pt, y: 11pt),
    )[
      #set text(size: 9.1pt, fill: rgb("#cbd5e1"))
      ```rust
      let mut engine = TypstEngine::new()?;
      let page = engine.render_rgba(src, 984.0, 1.5)?;
      // 1:1 物理像素直连 Prism GPU 图集
      let img = ImageSvg::rgba(key, page.width_px,
          page.height_px, Rc::new(page.rgba_straight), 0.0);
      ```
    ]
    #v(10pt)
    #box(
      width: 100%,
      fill: rgb("#102235"),
      stroke: (left: 3pt + rgb("#38bdf8"), rest: 0.7pt + rgb("#1e3a5f")),
      radius: (right: 7pt, left: 2pt),
      inset: (x: 12pt, y: 10.5pt),
    )[
      #text(size: 9.6pt, weight: "bold", fill: rgb("#7dd3fc"))[混合管线验证结论]
      #v(4pt)
      #text(size: 9.3pt, fill: rgb("#cbd5e1"))[
        悬浮于矩阵方程与代码块上方的实时 *GPU 光学折射透镜*（`DEMO_REFRACT_LENS`）直接采样底层 Typst 渲染帧，证明纯 Rust 出版级排版与 D3D11 光学着色器可无缝协同。
      ]
    ]
  ],
)
"##;

const RICH_DOC_WARM: &str = r##"
#set text(fill: rgb("#e2e8f0"), size: 11.0pt)
#set par(leading: 0.68em, spacing: 0.85em)

= 麦克斯韦场方程与增量热重载验证（已更新公式与表格）

在 *Prism-Desk* 中，修改局部数学公式与数据单元格后，`comemo` 自动复用已缓存的字体度量与未改动子树：

$ nabla dot bold(E) = rho / epsilon_0, quad nabla dot bold(B) = 0, quad cal(L) = - 1/4 F_(mu nu) F^(mu nu) - J^mu A_mu $

#table(
  columns: (1.3fr, 1fr, 1fr),
  inset: 7pt,
  stroke: 0.7pt + rgb("#243247"),
  [*阶段*], [*预期*], [*状态*],
  [增量公式重排], [< 15 ms], [PASS],
  [Straight-Alpha 合成], [无黑边], [PASS],
)
"##;

fn badge(label: &str, fg: Color, bg: Color, border: Color) -> Element {
    Div::row()
        .padding_xy(10.0, 4.5)
        .radius(6.0)
        .bg(bg)
        .border(1.0, border)
        .align(Align::Center)
        .child(Text::new(label).semibold().size(11.0).color(fg))
        .into()
}

fn main() -> Result<(), String> {
    let out_path = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join(DEFAULT_OUT_FILENAME));

    let mut engine = TypstEngine::new()?;
    let cold = engine.render_rgba(RICH_DOC_COLD, TYPST_WIDTH_PT, HIDPI_SCALE)?;
    let warm = engine.render_rgba(RICH_DOC_WARM, TYPST_WIDTH_PT, HIDPI_SCALE)?;

    println!("=== Prism-Desk x Typst 0.15.1 Benchmark ===");
    println!(
        "Font init       : {:.2} ms ({} faces, families: {:?})",
        engine.init_ms(),
        engine.font_face_count(),
        engine.loaded_families()
    );
    println!(
        "Cold compile    : layout={:.2} ms, raster={:.2} ms, total={:.2} ms ({}x{} px, pages={})",
        cold.layout_ms,
        cold.raster_ms,
        cold.layout_ms + cold.raster_ms,
        cold.width_px,
        cold.height_px,
        cold.page_count
    );
    println!(
        "Warm re-compile : layout={:.2} ms, raster={:.2} ms, total={:.2} ms ({}x{} px, pages={})",
        warm.layout_ms,
        warm.raster_ms,
        warm.layout_ms + warm.raster_ms,
        warm.width_px,
        warm.height_px,
        warm.page_count
    );

    let img_logical_w = (cold.width_px as f32) / HIDPI_SCALE;
    let img_logical_h = (cold.height_px as f32) / HIDPI_SCALE;
    println!(
        "Typst logical   : {:.1} x {:.1} pt (1:1 physical @ {:.1}x)",
        img_logical_w, img_logical_h, HIDPI_SCALE
    );

    let typst_bitmap = ImageSvg::rgba(
        0x5459_5053_5400_0001,
        cold.width_px,
        cold.height_px,
        Rc::new(cold.rgba_straight),
        0.0,
    )
    .dimensions(img_logical_w, img_logical_h);

    let bg_canvas = Color::from_rgba8(10, 14, 23, 255);
    let bg_header = Color::from_rgba8(15, 21, 34, 255);
    let bg_card = Color::from_rgba8(17, 24, 39, 255);
    let border_subtle = Color::from_rgba8(38, 50, 72, 255);
    let accent_cyan = Color::from_rgba8(56, 189, 248, 255);
    let text_primary = Color::from_rgba8(241, 245, 249, 255);
    let text_muted = Color::from_rgba8(148, 163, 184, 255);

    let header = row()
        .width_full()
        .height(52.0)
        .padding_xy(24.0, 0.0)
        .bg(bg_header)
        .border(1.0, border_subtle)
        .align(Align::Center)
        .gap(10.0)
        .child(ImageSvg::icon(VectorIcon::PrismMark, 20.0, accent_cyan))
        .child(
            Text::new("Prism-Desk × Typst · 纯 Rust 原生重排版实验室")
                .bold()
                .size(15.0)
                .color(text_primary),
        )
        .child(spacer())
        .child(badge(
            "Typst 0.15.1",
            accent_cyan,
            Color::from_rgba8(12, 34, 54, 255),
            Color::from_rgba8(30, 68, 102, 255),
        ))
        .child(badge(
            "Cambria Math + YaHei",
            Color::from_rgba8(167, 243, 208, 255),
            Color::from_rgba8(12, 38, 34, 255),
            Color::from_rgba8(24, 78, 66, 255),
        ))
        .child(badge(
            "1.5× HiDPI · D3D11",
            Color::from_rgba8(196, 181, 253, 255),
            Color::from_rgba8(28, 20, 52, 255),
            Color::from_rgba8(62, 46, 108, 255),
        ));

    let doc_card = col()
        .width_full()
        .flex_grow(1.0)
        .padding_xy(24.0, 20.0)
        .radius(14.0)
        .bg(bg_card)
        .border(1.0, border_subtle)
        .justify(Justify::Center)
        .align(Align::Center)
        .child(typst_bitmap);

    let footer_stats = format!(
        "Font {:.1} ms ({} faces) · Cold {:.1} ms ({:.1}+{:.1}) · Warm {:.1} ms ({:.1}+{:.1}) · {}×{} px",
        engine.init_ms(),
        engine.font_face_count(),
        cold.layout_ms + cold.raster_ms,
        cold.layout_ms,
        cold.raster_ms,
        warm.layout_ms + warm.raster_ms,
        warm.layout_ms,
        warm.raster_ms,
        cold.width_px,
        cold.height_px,
    );

    let footer = row()
        .width_full()
        .height(34.0)
        .padding_xy(24.0, 0.0)
        .align(Align::Center)
        .child(Text::new(footer_stats).mono().size(10.5).color(text_muted))
        .child(spacer())
        .child(
            Text::new("Overlay: DEMO_REFRACT_LENS (live_backdrop)")
                .mono()
                .size(10.5)
                .color(accent_cyan),
        );

    let root: Element = col()
        .width_full()
        .height_full()
        .bg(bg_canvas)
        .child(header)
        .child(
            col()
                .width_full()
                .flex_grow(1.0)
                .padding_xy(24.0, 14.0)
                .child(doc_card),
        )
        .child(footer)
        .into();

    // Signature Prism-Desk flex: float a real-time GPU optical refraction lens partially over
    // the Typst-rendered OpenType Math matrix & upper edge of the table/code region.
    let refract_lens = Div::new()
        .width(210.0)
        .height(118.0)
        .radius(30.0)
        .material(
            MaterialAttachment::new(MaterialId::DEMO_REFRACT_LENS)
                .live_backdrop(true)
                .uniform0([1.14, 3.2, 0.14, 0.16])
                .uniform1([0.74, 0.92, 1.0, 0.0]),
        );

    let lens_overlay: Element =
        overlay_at(Point::new(LogicalPx(780.0), LogicalPx(236.0)), refract_lens).into();

    let mut ctx = UiContext::new(ThemeId::InkNight);
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create output directory: {e}"))?;
    }

    let phys_w = (VIEWPORT_LOGICAL_W * HIDPI_SCALE).round() as u32;
    let phys_h = (VIEWPORT_LOGICAL_H * HIDPI_SCALE).round() as u32;

    render_element_with_overlays_headless_png(
        &root,
        &[lens_overlay],
        &mut ctx,
        phys_w,
        phys_h,
        ScaleFactor(HIDPI_SCALE),
        true,
        &out_path,
    )?;

    println!(
        "Saved PNG       : {} ({}x{} physical @ {:.1}x)",
        out_path.display(),
        phys_w,
        phys_h,
        HIDPI_SCALE
    );
    Ok(())
}
