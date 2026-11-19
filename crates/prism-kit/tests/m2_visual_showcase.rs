//! Milestone 2 综合视觉验收测试：图片圆角裁切 & ImageFit + 24 个 KitIcon 网格 + 3 大图表组件
//!
//! 常规 `cargo test` 仅验证渲染管线成功并将产物写入系统临时目录后立即清理（仓库根目录零残留）；
//! 指定 `PRISM_M2_SHOWCASE_OUT=<path>` 时将 1100×720 TwilightInk 琉璃暗色验收图保存至目标路径。

use prism_core::{
    render_element_with_backdrop_headless_png, Align, Div, Element, ImageFit, ImageSvg, Justify,
    Text, ThemeId, UiContext,
};
use prism_kit::{
    bar_chart, kit_icon, line_chart, ring_gauge, status_badge, BarChartProps, BarDatum,
    DesignTheme, GlassTier, KitIcon, LineChartProps, LiuliPalette, RingGaugeProps, StylePreset,
};
use prism_math::{Color, ScaleFactor};
use std::path::PathBuf;
use std::rc::Rc;

/// 构造 240×120（2:1 非正方形）程序化风景测试图（极光天际 + 居中正圆太阳 + 左右参考色块 + 网格刻度）。
/// 用途：正圆太阳与对称色带可让肉眼一眼验证 `Cover` 居中裁切零拉伸与 `Contain` 完整展示不裁切。
fn build_non_square_landscape_rgba(w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.44;
    let sun_r = h as f32 * 0.23;

    for y in 0..h {
        let ny = y as f32 / h as f32;
        for x in 0..w {
            let nx = x as f32 / w as f32;

            // 深邃暮色天空渐变
            let mut r = 18.0 + 34.0 * ny + 48.0 * (1.0 - (nx - 0.5).abs() * 1.4).max(0.0) * ny;
            let mut g = 34.0 + 58.0 * ny + 38.0 * (1.0 - ny);
            let mut b = 82.0 + 88.0 * (1.0 - ny * 0.65);

            // 左右边缘亮色参考色带（x < 0.14 珊瑚橙，x > 0.86 翡翠青）用于验证 Contain 完整保留 vs Cover 裁切
            if nx < 0.13 {
                let k = (1.0 - nx / 0.13).clamp(0.0, 1.0) * 0.85;
                r = r * (1.0 - k) + 244.0 * k;
                g = g * (1.0 - k) + 114.0 * k;
                b = b * (1.0 - k) + 132.0 * k;
            } else if nx > 0.87 {
                let k = ((nx - 0.87) / 0.13).clamp(0.0, 1.0) * 0.85;
                r = r * (1.0 - k) + 52.0 * k;
                g = g * (1.0 - k) + 211.0 * k;
                b = b * (1.0 - k) + 153.0 * k;
            }

            // 居中柔和光晕 + 锐利正圆太阳（严格等比圆形，任何拉伸都会立刻暴露成椭圆）
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            let glow = (1.0 - (dist / (sun_r * 2.4)).min(1.0)).powf(2.0);
            r += glow * 130.0;
            g += glow * 95.0;
            b += glow * 35.0;

            if dist < sun_r {
                let edge = ((sun_r - dist) / 1.5).clamp(0.0, 1.0);
                let sr = 255.0;
                let sg = 216.0 - 42.0 * ((y as f32 - (cy - sun_r)) / (sun_r * 2.0)).clamp(0.0, 1.0);
                let sb = 118.0;
                r = r * (1.0 - edge) + sr * edge;
                g = g * (1.0 - edge) + sg * edge;
                b = b * (1.0 - edge) + sb * edge;
            }

            // 远山与近山波浪剪影
            let ridge_far = 0.64 + 0.08 * (nx * 9.0).sin() + 0.04 * (nx * 19.0).cos();
            let ridge_near = 0.76 + 0.06 * (nx * 6.5 + 1.2).sin() + 0.03 * (nx * 15.0).cos();
            if ny > ridge_far {
                r = r * 0.35 + 24.0;
                g = g * 0.42 + 42.0;
                b = b * 0.52 + 68.0;
            }
            if ny > ridge_near {
                r = 14.0 + 18.0 * nx;
                g = 22.0 + 20.0 * (1.0 - ny);
                b = 42.0 + 30.0 * (1.0 - nx);
            }

            // 细微边框线帮助确认图像外缘位置
            if x < 2 || x + 2 >= w || y < 2 || y + 2 >= h {
                r = 226.0;
                g = 240.0;
                b = 255.0;
            }

            out.push(r.clamp(0.0, 255.0) as u8);
            out.push(g.clamp(0.0, 255.0) as u8);
            out.push(b.clamp(0.0, 255.0) as u8);
            out.push(255u8);
        }
    }
    out
}

fn glass_card(theme: &DesignTheme) -> Div {
    Div::col()
        .padding_xy(14.0, 11.0)
        .gap(8.0)
        .radius(14.0)
        .bg(theme.semantic.agent_bubble_bg)
        .border(1.0, theme.semantic.agent_bubble_border)
        .backdrop_glass(theme.surface.glass_strength)
        .specular_rim(theme.surface.specular_rim)
        .shadow(14.0, 4.0, theme.semantic.bubble_shadow)
}

fn build_showcase_tree(theme: &DesignTheme) -> Element {
    let img_w = 240u32;
    let img_h = 120u32;
    let landscape = Rc::new(build_non_square_landscape_rgba(img_w, img_h));
    let img_key = 0x4D32_2026_0001u64;

    // 顶部标题栏
    let header = Div::row()
        .width_full()
        .justify(Justify::SpaceBetween)
        .align(Align::Center)
        .child(
            Div::row()
                .align(Align::Center)
                .gap(8.0)
                .child(kit_icon(KitIcon::Sparkles, 18.0, theme.semantic.accent))
                .child(
                    Text::new("Prism-Desk Milestone 2 · Rounded Media, KitIcon & Charts")
                        .size(15.0)
                        .semibold()
                        .color(theme.semantic.text_primary),
                ),
        )
        .child(status_badge(
            "TwilightInk · 0 Extra DrawCall",
            theme.semantic.accent,
            theme.semantic.accent_soft,
            theme.semantic.accent_border,
        ));

    // 上区：同一张 240×120 非正方形测试图的三种展示模式
    let avatar_cover = ImageSvg::rgba(img_key, img_w, img_h, landscape.clone(), 100.0)
        .fit(ImageFit::Cover)
        .circle();
    let card_cover = ImageSvg::rgba(img_key, img_w, img_h, landscape.clone(), 100.0)
        .dimensions(164.0, 100.0)
        .fit(ImageFit::Cover)
        .radius(16.0);
    let box_contain = ImageSvg::rgba(img_key, img_w, img_h, landscape, 100.0)
        .dimensions(164.0, 100.0)
        .fit(ImageFit::Contain)
        .radius(12.0);

    let media_item = |preview: Element, title: &str, desc: &str| -> Element {
        Div::col()
            .flex_grow(1.0)
            .align(Align::Center)
            .gap(6.0)
            .padding_xy(10.0, 8.0)
            .radius(10.0)
            .bg(Color::rgba(0.04, 0.06, 0.11, 0.34))
            .border(1.0, theme.semantic.hairline)
            .child(preview)
            .child(Text::new(title).size(12.0).semibold().color(theme.semantic.text_primary))
            .child(Text::new(desc).size(10.5).mono().color(theme.semantic.text_muted))
            .into()
    };

    let media_section = glass_card(theme)
        .width_full()
        .child(
            Div::row()
                .justify(Justify::SpaceBetween)
                .align(Align::Center)
                .child(
                    Text::new("1. Image Corner Radius SDF & ImageFit (240×120 2:1 Non-Square Source)")
                        .size(12.5)
                        .semibold()
                        .color(theme.semantic.text_primary),
                )
                .child(
                    Text::new("Shared GPU Atlas Entry · 0 Stretch")
                        .size(11.0)
                        .mono()
                        .color(theme.semantic.text_muted),
                ),
        )
        .child(
            Div::row()
                .width_full()
                .gap(12.0)
                .child(media_item(
                    avatar_cover.into(),
                    "Cover + circle()",
                    "100×100 · center crop · round sun",
                ))
                .child(media_item(
                    card_cover.into(),
                    "Cover + radius(16.0)",
                    "164×100 · 16px SDF AA corners",
                ))
                .child(media_item(
                    Div::row()
                        .width(164.0)
                        .height(100.0)
                        .align(Align::Center)
                        .justify(Justify::Center)
                        .radius(12.0)
                        .bg(Color::rgba(0.02, 0.04, 0.08, 0.55))
                        .border(1.0, Color::rgba(0.88, 0.94, 1.0, 0.10))
                        .child(box_contain)
                        .into(),
                    "Contain + radius(12.0)",
                    "164×100 · 2:1 letterbox preserved",
                )),
        );

    // 中区：24 个 KitIcon 线性图标（3 行 × 8 列）
    let showcase_icons: [KitIcon; 24] = [
        KitIcon::Search,
        KitIcon::Folder,
        KitIcon::FileCode,
        KitIcon::Terminal,
        KitIcon::Copy,
        KitIcon::Check,
        KitIcon::Settings,
        KitIcon::Sliders,
        KitIcon::Sparkles,
        KitIcon::Sun,
        KitIcon::Moon,
        KitIcon::Play,
        KitIcon::RefreshCw,
        KitIcon::Trash2,
        KitIcon::Download,
        KitIcon::ExternalLink,
        KitIcon::Home,
        KitIcon::Clock,
        KitIcon::Cpu,
        KitIcon::Activity,
        KitIcon::Layers,
        KitIcon::Star,
        KitIcon::Lock,
        KitIcon::AlertTriangle,
    ];

    let mut icon_grid = Div::col().width_full().gap(6.0);
    for row_chunk in showcase_icons.chunks(8) {
        let mut r = Div::row().width_full().gap(6.0);
        for &ic in row_chunk {
            let tint = match ic {
                KitIcon::Sparkles | KitIcon::Sun | KitIcon::Star => {
                    Color::from_rgba8(251, 191, 36, 255)
                }
                KitIcon::Check | KitIcon::Activity => theme.semantic.status_success,
                KitIcon::AlertTriangle | KitIcon::Trash2 => theme.semantic.status_danger,
                _ => theme.semantic.text_primary,
            };
            r = r.child(
                Div::col()
                    .flex_grow(1.0)
                    .align(Align::Center)
                    .justify(Justify::Center)
                    .height(48.0)
                    .gap(4.0)
                    .radius(8.0)
                    .bg(Color::rgba(0.06, 0.09, 0.15, 0.34))
                    .border(1.0, theme.semantic.hairline)
                    .child(kit_icon(ic, 20.0, tint))
                    .child(Text::new(ic.name()).size(10.0).mono().color(theme.semantic.text_muted)),
            );
        }
        icon_grid = icon_grid.child(r);
    }

    let icons_section = glass_card(theme)
        .width_full()
        .child(
            Div::row()
                .justify(Justify::SpaceBetween)
                .align(Align::Center)
                .child(
                    Text::new("2. Built-in Standard Linear Icons · prism-kit::icons (24 / 48 KitIcon)")
                        .size(12.5)
                        .semibold()
                        .color(theme.semantic.text_primary),
                )
                .child(
                    Text::new("24×24 Analytic AA SVG · Theme-Tinted")
                        .size(11.0)
                        .mono()
                        .color(theme.semantic.text_muted),
                ),
        )
        .child(icon_grid);

    // 下区：并排展示 line_chart / bar_chart / ring_gauge
    let line_card = glass_card(theme)
        .flex_grow(1.0)
        .child(line_chart(
            theme,
            &LineChartProps {
                title: Some("Frame Pacing · line_chart"),
                unit: Some("ms"),
                values: &[6.2, 7.4, 6.9, 8.8, 7.6, 9.4, 8.1, 6.7, 7.2, 5.9, 5.6, 6.1],
                height_px: 136.0,
                accent: Some(Color::from_rgba8(56, 189, 248, 255)),
            },
        ));

    let bar_card = glass_card(theme)
        .flex_grow(1.0)
        .child(bar_chart(
            theme,
            &BarChartProps {
                title: Some("Atlas Budget · bar_chart"),
                unit: Some("K"),
                bars: &[
                    BarDatum { label: "Glyph", value: 44.0 },
                    BarDatum { label: "Icon", value: 28.0 },
                    BarDatum { label: "Emoji", value: 68.0 },
                    BarDatum { label: "Media", value: 94.0 },
                    BarDatum { label: "SVG", value: 52.0 },
                    BarDatum { label: "UI", value: 36.0 },
                ],
                height_px: 114.0,
                accent: Some(Color::from_rgba8(129, 140, 248, 255)),
            },
        ));

    let gauge_card = glass_card(theme)
        .width(268.0)
        .child(ring_gauge(
            theme,
            &RingGaugeProps {
                title: Some("GPU Load · ring_gauge"),
                subtitle: "D3D11 OK",
                ratio: 0.76,
                size_px: 136.0,
                thickness_px: 11.0,
                accent: Some(Color::from_rgba8(52, 211, 153, 255)),
            },
        ));

    let charts_section = Div::row()
        .width_full()
        .gap(12.0)
        .child(line_card)
        .child(bar_card)
        .child(gauge_card);

    Div::col()
        .width_full()
        .height_full()
        .padding_xy(16.0, 12.0)
        .gap(10.0)
        .bg(theme.semantic.canvas_wash)
        .child(header)
        .child(media_section)
        .child(icons_section)
        .child(charts_section)
        .into()
}

#[test]
fn render_m2_media_icons_charts_showcase() {
    let theme = StylePreset::Liuli {
        palette: LiuliPalette::TwilightInk,
        tier: GlassTier::Balanced,
    }
    .resolve(None);

    let mut ctx = UiContext::new(ThemeId::InkNight);
    let root = build_showcase_tree(&theme);

    let custom_out = std::env::var_os("PRISM_M2_SHOWCASE_OUT").map(PathBuf::from);
    let (out_path, cleanup) = match custom_out {
        Some(p) => (p, false),
        None => (
            std::env::temp_dir().join(format!("prism_m2_showcase_{}.png", std::process::id())),
            true,
        ),
    };

    render_element_with_backdrop_headless_png(
        &root,
        &[],
        theme.backdrop(),
        &mut ctx,
        1100,
        720,
        ScaleFactor::new(1.0),
        true,
        &out_path,
    )
    .expect("render M2 showcase PNG");

    let meta = std::fs::metadata(&out_path).expect("showcase PNG must exist");
    assert!(meta.len() > 20_000, "showcase PNG too small: {} bytes", meta.len());
    if cleanup {
        let _ = std::fs::remove_file(&out_path);
    }
}
