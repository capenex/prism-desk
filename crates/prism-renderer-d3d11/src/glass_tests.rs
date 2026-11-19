//! 纯 GPU 磨砂毛玻璃（Liuli Glassmorphism）WARP 离屏像素验证与稳态 DrawCall 门禁测试

use crate::*;
use prism_math::{Color, Corners, LogicalPx, PhysicalPx, Point, Rect, ScaleFactor};

fn sample_luma(rgba: &[u8], w: u32, x: u32, y: u32) -> f32 {
    let idx = ((y * w + x) * 4) as usize;
    0.2126 * (rgba[idx] as f32) + 0.7152 * (rgba[idx + 1] as f32) + 0.0722 * (rgba[idx + 2] as f32)
}

fn region_gradient_energy(rgba: &[u8], w: u32, x0: u32, y0: u32, x1: u32, y1: u32) -> f32 {
    let mut acc = 0.0f32;
    let mut count = 0u32;
    for y in y0..y1.saturating_sub(1) {
        for x in x0..x1.saturating_sub(1) {
            let c = sample_luma(rgba, w, x, y);
            let rx = sample_luma(rgba, w, x + 1, y);
            let dy = sample_luma(rgba, w, x, y + 1);
            acc += (c - rx).abs() + (c - dy).abs();
            count += 1;
        }
    }
    if count == 0 {
        0.0
    } else {
        acc / (count as f32)
    }
}

#[test]
fn glass_backdrop_blur_and_specular_rim_warp_pixel_verification() {
    let w = 480u32;
    let h = 320u32;
    let scale = ScaleFactor::new(1.0);
    let clip = Rect::<PhysicalPx>::from_xywh(0.0, 0.0, w as f32, h as f32);

    let backdrop = SceneBackdrop {
        base_top: Color::from_rgba8(12, 18, 36, 255),
        base_bottom: Color::from_rgba8(8, 12, 24, 255),
        orb_a: Color::from_rgba8(56, 189, 248, 230),
        orb_b: Color::from_rgba8(244, 114, 182, 220),
        orb_c: Color::from_rgba8(52, 211, 153, 210),
        blur_radius_px: 26.0,
        grain_strength: 0.0, // 零颗粒以精确度量高斯平滑度
        window_opacity: 1.0,
        ..Default::default()
    };

    // 1. 仅渲染清晰氛围底图（含 12px 窗口圆角裁剪）
    let sharp_scene = ScenePrimitiveList {
        clear_color: Color::TRANSPARENT,
        backdrop: Some(backdrop),
        window_corner_clip_px: 12.0,
        ..Default::default()
    };
    let sharp_px =
        render_headless_rgba8(&sharp_scene, w, h, scale, true).expect("render sharp backdrop");

    // 窗口外圆角 (0, 0) 必须完全透明无白边，中心必须饱满不透明
    assert_eq!(sharp_px[3], 0, "Window outer rounded corner must stay transparent");
    let mid_idx = (((h / 2) * w + (w / 2)) * 4) as usize;
    assert_eq!(sharp_px[mid_idx + 3], 255, "Backdrop interior must be opaque");

    // 2. 叠加纯毛玻璃卡片（透明染色 + 0 高光），验证背景确实经历了高斯模糊平滑
    let card_rect = Rect::<PhysicalPx>::from_xywh(80.0, 64.0, 220.0, 140.0);
    let mut pure_blur_scene = sharp_scene.clone();
    pure_blur_scene.sdf_rects.push(SdfRectPrimitive {
        layer: PaintLayer::Base,
        rect: card_rect,
        clip,
        radii: Corners::all(LogicalPx(14.0)).to_physical_clamped(scale, card_rect),
        fill_top: Color::TRANSPARENT,
        fill_bottom: Color::TRANSPARENT,
        glass_strength: 1.0,
        specular_rim: 0.0,
        ..Default::default()
    });
    let blurred_card_px = render_headless_rgba8(&pure_blur_scene, w, h, scale, true)
        .expect("render pure frosted glass card");

    // 统计卡片内部（远离边界 10px）的高频梯度能量：模糊后必须严格低于清晰底图且像素有真实变化
    let sharp_energy = region_gradient_energy(&sharp_px, w, 92, 76, 288, 192);
    let blur_energy = region_gradient_energy(&blurred_card_px, w, 92, 76, 288, 192);
    assert!(
        blur_energy < sharp_energy * 0.92,
        "Frosted glass must visibly smooth backdrop bokeh (sharp_energy={sharp_energy:.4}, blur_energy={blur_energy:.4})"
    );

    let mut max_blur_delta = 0u8;
    for y in 76..192u32 {
        for x in 92..288u32 {
            let i = ((y * w + x) * 4) as usize;
            let d = (0..3)
                .map(|c| sharp_px[i + c].abs_diff(blurred_card_px[i + c]))
                .max()
                .unwrap_or(0);
            max_blur_delta = max_blur_delta.max(d);
        }
    }
    assert!(
        max_blur_delta >= 4,
        "Frosted glass interior must differ from sharp backdrop due to Gaussian blur (max_delta={max_blur_delta})"
    );

    // 3. 开启方向性高光玻璃描边（specular_rim = 0.9）与轻薄半透白霜染色
    let mut rim_scene = sharp_scene;
    rim_scene.sdf_rects.push(SdfRectPrimitive {
        layer: PaintLayer::Base,
        rect: card_rect,
        clip,
        radii: Corners::all(LogicalPx(14.0)).to_physical_clamped(scale, card_rect),
        fill_top: Color::from_rgba8(255, 255, 255, 26),
        fill_bottom: Color::from_rgba8(255, 255, 255, 14),
        glass_strength: 0.92,
        specular_rim: 0.90,
        ..Default::default()
    });
    let rim_px =
        render_headless_rgba8(&rim_scene, w, h, scale, true).expect("render specular rim card");

    // 卡片上缘 1px 高光必须明显亮于卡片内部，且明显亮于底缘柔隐反光
    let top_rim_luma = sample_luma(&rim_px, w, 190, 64);
    let inner_luma = sample_luma(&rim_px, w, 190, 96);
    let bottom_rim_luma = sample_luma(&rim_px, w, 190, 203);
    assert!(
        top_rim_luma > inner_luma + 22.0,
        "Top specular glass rim must shine brighter than card interior (top={top_rim_luma:.1}, inner={inner_luma:.1})"
    );
    assert!(
        top_rim_luma > bottom_rim_luma + 18.0,
        "Directional specular rim must be brighter at top edge than bottom edge (top={top_rim_luma:.1}, bottom={bottom_rim_luma:.1})"
    );
}

fn make_test_rtv(
    device: &windows::Win32::Graphics::Direct3D11::ID3D11Device,
    w: u32,
    h: u32,
) -> windows::Win32::Graphics::Direct3D11::ID3D11RenderTargetView {
    let rt_desc = windows::Win32::Graphics::Direct3D11::D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: 1,
        ArraySize: 1,
        Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: windows::Win32::Graphics::Direct3D11::D3D11_USAGE_DEFAULT,
        BindFlags: windows::Win32::Graphics::Direct3D11::D3D11_BIND_RENDER_TARGET.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    unsafe {
        let mut rt = None;
        device.CreateTexture2D(&rt_desc, None, Some(&mut rt)).expect("rt");
        let mut rtv = None;
        device.CreateRenderTargetView(&rt.expect("rt"), None, Some(&mut rtv)).expect("rtv");
        rtv.expect("rtv")
    }
}

#[test]
fn glass_backdrop_cache_hit_zero_reblur_and_steady_draw_calls_sla() {
    let mut gpu = GpuDeviceContext::create(true).expect("Create WARP GPU");
    let mut atlas = GlyphTextureAtlas::create(&gpu.device).expect("Create Atlas");
    let mut backdrop_cache = GlassBackdropCache::new(&gpu.device).expect("Create backdrop cache");
    let mut text_engine = DirectWriteTextEngine::new().expect("Create DirectWrite");
    let mut batches = CompiledFrameBatches::default();

    let w = 480u32;
    let h = 320u32;
    let scale = ScaleFactor::new(1.0);
    let clip = Rect::<PhysicalPx>::from_xywh(0.0, 0.0, w as f32, h as f32);
    let rtv = make_test_rtv(&gpu.device, w, h);

    let mut backdrop = SceneBackdrop::default();
    let mut scene = ScenePrimitiveList {
        clear_color: Color::TRANSPARENT,
        backdrop: Some(backdrop.clone()),
        window_corner_clip_px: 10.0,
        ..Default::default()
    };
    let card_rect = Rect::<PhysicalPx>::from_xywh(32.0, 32.0, 260.0, 140.0);
    scene.sdf_rects.push(SdfRectPrimitive {
        layer: PaintLayer::Base,
        rect: card_rect,
        clip,
        radii: Corners::all(LogicalPx(14.0)).to_physical_clamped(scale, card_rect),
        fill_top: Color::from_rgba8(255, 255, 255, 36),
        fill_bottom: Color::from_rgba8(255, 255, 255, 18),
        border_color: Color::from_rgba8(255, 255, 255, 64),
        border_width: PhysicalPx(1.0),
        glass_strength: 0.90,
        specular_rim: 0.85,
        ..Default::default()
    });
    scene.texts.push(TextRunPrimitive {
        layer: PaintLayer::Base,
        origin: Point::new(PhysicalPx(52.0), PhysicalPx(54.0)),
        clip,
        text: "Liuli Glassmorphism · 纯 GPU 毛玻璃".to_string(),
        font_role: FontRole::UiSemibold,
        logical_font_size: LogicalPx(15.0),
        color: Color::WHITE,
        max_logical_width: Some(LogicalPx(220.0)),
        ellipsis: false,
    });

    batches.compile(&scene, scale, 1, &gpu, &mut atlas, &mut text_engine);

    // Frame 1: 冷启动重算底图与双程高斯模糊缓存
    let dc_cold = execute_passes_on_rtv(
        &mut gpu,
        &rtv,
        &atlas,
        &mut backdrop_cache,
        &scene,
        &batches,
        w,
        h,
    )
    .expect("cold frame");
    assert_eq!(backdrop_cache.recompute_count(), 1);
    assert!(dc_cold > 3, "Cold frame must execute offscreen gen + blur passes");

    // Frames 2..=8: 稳态帧必须命中缓存（0 重复模糊）且 DrawCalls 严格 == 3 (<= 4)
    for _ in 2..=8u32 {
        let dc_steady = execute_passes_on_rtv(
            &mut gpu,
            &rtv,
            &atlas,
            &mut backdrop_cache,
            &scene,
            &batches,
            w,
            h,
        )
        .expect("steady frame");
        assert_eq!(
            backdrop_cache.recompute_count(),
            1,
            "Cache hit must trigger ZERO redundant blur recomputations"
        );
        assert_eq!(
            dc_steady, 3,
            "Steady frosted glass frame must be exactly 3 DrawCalls (1 Blit + 1 SDF/Glass + 1 Glyph <= 4)"
        );
    }

    // 仅调整整体窗口透明度（不改底图色彩与模糊半径）：依然命中缓存，0 重复模糊
    backdrop.window_opacity = 0.85;
    scene.backdrop = Some(backdrop.clone());
    let dc_opacity = execute_passes_on_rtv(
        &mut gpu,
        &rtv,
        &atlas,
        &mut backdrop_cache,
        &scene,
        &batches,
        w,
        h,
    )
    .expect("opacity change frame");
    assert_eq!(backdrop_cache.recompute_count(), 1);
    assert_eq!(dc_opacity, 3);

    // 变更模糊半径：脏键失效，重算 1 次后下帧重新回到 3 DrawCalls 稳态
    backdrop.blur_radius_px = 10.0;
    scene.backdrop = Some(backdrop);
    let _dc_reblur = execute_passes_on_rtv(
        &mut gpu,
        &rtv,
        &atlas,
        &mut backdrop_cache,
        &scene,
        &batches,
        w,
        h,
    )
    .expect("reblur frame");
    assert_eq!(backdrop_cache.recompute_count(), 2);

    let dc_steady_after = execute_passes_on_rtv(
        &mut gpu,
        &rtv,
        &atlas,
        &mut backdrop_cache,
        &scene,
        &batches,
        w,
        h,
    )
    .expect("steady after reblur");
    assert_eq!(backdrop_cache.recompute_count(), 2);
    assert_eq!(dc_steady_after, 3);
}

#[test]
fn top_only_specular_rim_zero_side_bottom_glow_and_light_scenic_glass_purity() {
    let (w, h) = (960u32, 600u32);
    let scale = ScaleFactor::new(1.5);
    let clip = Rect::<PhysicalPx>::from_xywh(0.0, 0.0, w as f32, h as f32);

    // 1. 验证深色「微光夜璃」下 specular_rim=0.30 顶缘亮唇 + 底缘 ~25% 柔和环境反光，左右侧边零白框发白
    let dark_backdrop = SceneBackdrop {
        base_top: Color::from_rgba8(42, 63, 89, 255),
        base_bottom: Color::from_rgba8(36, 53, 74, 255),
        orb_a: Color::from_rgba8(125, 211, 252, 215),
        orb_b: Color::from_rgba8(196, 181, 253, 195),
        orb_c: Color::from_rgba8(53, 79, 110, 210),
        blur_radius_px: 22.0,
        grain_strength: 0.25,
        window_opacity: 1.0,
        ..Default::default()
    };
    let card_rect = Rect::<PhysicalPx>::from_xywh(140.0, 120.0, 320.0, 200.0);
    let base_card = SdfRectPrimitive {
        layer: PaintLayer::Base,
        rect: card_rect,
        clip,
        radii: Corners::all(LogicalPx(14.0)).to_physical_clamped(scale, card_rect),
        fill_top: Color::from_rgba8(28, 40, 56, 174),
        fill_bottom: Color::from_rgba8(24, 35, 50, 182),
        border_color: Color::from_rgba8(226, 242, 255, 28),
        border_width: PhysicalPx(1.0),
        glass_strength: 0.92,
        specular_rim: 0.0,
        ..Default::default()
    };

    let mut no_rim_scene = ScenePrimitiveList {
        clear_color: Color::TRANSPARENT,
        backdrop: Some(dark_backdrop),
        window_corner_clip_px: 14.0,
        ..Default::default()
    };
    no_rim_scene.sdf_rects.push(base_card);
    let no_rim_px = render_headless_rgba8(&no_rim_scene, w, h, scale, true).expect("no-rim dark");

    let mut with_rim_scene = no_rim_scene;
    with_rim_scene.sdf_rects[0].specular_rim = 0.30;
    let with_rim_px =
        render_headless_rgba8(&with_rim_scene, w, h, scale, true).expect("with-rim dark");

    let top_delta = sample_luma(&with_rim_px, w, 300, 120) - sample_luma(&no_rim_px, w, 300, 120);
    let left_delta =
        (sample_luma(&with_rim_px, w, 140, 220) - sample_luma(&no_rim_px, w, 140, 220)).abs();
    let right_delta =
        (sample_luma(&with_rim_px, w, 459, 220) - sample_luma(&no_rim_px, w, 459, 220)).abs();
    let bottom_delta =
        (sample_luma(&with_rim_px, w, 300, 319) - sample_luma(&no_rim_px, w, 300, 319)).abs();

    assert!(
        top_delta > 12.0 && top_delta < 95.0,
        "Dark glass specular_rim=0.30 must yield restrained crisp top glint (delta={top_delta:.1})"
    );
    assert!(
        left_delta <= 1.0 && right_delta <= 1.0,
        "Side edges must NOT glow white (left={left_delta:.2}, right={right_delta:.2})"
    );
    assert!(
        bottom_delta > 2.0 && bottom_delta < top_delta * 0.6,
        "Bottom edge must yield subtle dual-surface ambient bounce softer than top lip (bottom={bottom_delta:.2}, top={top_delta:.2})"
    );

    // 2. 验证浅色「晴空冰璃」山脊层次分明 + 高亮透白毛玻璃卡片纯净不发灰
    let light_backdrop = SceneBackdrop {
        base_top: Color::from_rgba8(183, 228, 248, 255),
        base_bottom: Color::from_rgba8(199, 232, 247, 255),
        orb_a: Color::from_rgba8(56, 189, 248, 210),
        orb_b: Color::from_rgba8(125, 211, 252, 190),
        orb_c: Color::from_rgba8(104, 174, 212, 220),
        blur_radius_px: 22.0,
        grain_strength: 0.22,
        window_opacity: 1.0,
        ..Default::default()
    };
    let light_sharp = render_headless_rgba8(
        &ScenePrimitiveList {
            clear_color: Color::TRANSPARENT,
            backdrop: Some(light_backdrop.clone()),
            window_corner_clip_px: 14.0,
            ..Default::default()
        },
        w,
        h,
        scale,
        true,
    )
    .expect("light sharp backdrop");

    // 对比中空天际线 (y=36%) 与近景山脊区 (y=90%)，确认远近山峦层次分明而非糊成一团
    let sky_luma = sample_luma(&light_sharp, w, w / 2, (h as f32 * 0.34) as u32);
    let near_ridge_luma = sample_luma(&light_sharp, w, w / 2, (h as f32 * 0.90) as u32);
    assert!(
        sky_luma > near_ridge_luma + 22.0,
        "Scenic light backdrop must show clear ridge depth contrast (sky={sky_luma:.1}, near_ridge={near_ridge_luma:.1})"
    );

    let mut light_glass_scene = ScenePrimitiveList {
        clear_color: Color::TRANSPARENT,
        backdrop: Some(light_backdrop),
        window_corner_clip_px: 14.0,
        ..Default::default()
    };
    light_glass_scene.sdf_rects.push(SdfRectPrimitive {
        layer: PaintLayer::Base,
        rect: card_rect,
        clip,
        radii: Corners::all(LogicalPx(16.0)).to_physical_clamped(scale, card_rect),
        fill_top: Color::from_rgba8(251, 254, 255, 199),
        fill_bottom: Color::from_rgba8(248, 253, 255, 204),
        border_color: Color::from_rgba8(255, 255, 255, 140),
        border_width: PhysicalPx(1.0),
        shadow_color: Color::from_rgba8(14, 58, 92, 24),
        shadow_blur: PhysicalPx(18.0),
        shadow_offset_y: PhysicalPx(6.0),
        glass_strength: 0.94,
        specular_rim: 0.30,
        ..Default::default()
    });
    light_glass_scene.texts.push(TextRunPrimitive {
        layer: PaintLayer::Base,
        origin: Point::new(PhysicalPx(168.0), PhysicalPx(148.0)),
        clip,
        text: "晴空冰璃 · 高质量中文字形与山脊毛玻璃验证".to_string(),
        font_role: FontRole::UiSemibold,
        logical_font_size: LogicalPx(14.0),
        color: Color::from_rgba8(17, 37, 52, 255),
        max_logical_width: Some(LogicalPx(260.0)),
        ellipsis: false,
    });
    light_glass_scene.texts.push(TextRunPrimitive {
        layer: PaintLayer::Base,
        origin: Point::new(PhysicalPx(168.0), PhysicalPx(188.0)),
        clip,
        text: "while left <= right: mid = (left + right) // 2".to_string(),
        font_role: FontRole::Mono,
        logical_font_size: LogicalPx(12.5),
        color: Color::from_rgba8(22, 48, 66, 255),
        max_logical_width: Some(LogicalPx(260.0)),
        ellipsis: false,
    });

    let light_glass_px =
        render_headless_rgba8(&light_glass_scene, w, h, scale, true).expect("light glass card");
    let card_clean_luma = sample_luma(&light_glass_px, w, 300, 260);
    assert!(
        card_clean_luma > 218.0,
        "Light frosted white glass (alpha=0.78) must stay pure & luminous, got luma={card_clean_luma:.1}"
    );

    // 3. 验证中文与等宽字形严格整数像素对齐且含平滑灰度抗锯齿（无半像素发虚/裁顶）
    let gpu = GpuDeviceContext::create(true).expect("WARP GPU");
    let mut atlas = GlyphTextureAtlas::create(&gpu.device).expect("Atlas");
    let mut engine = DirectWriteTextEngine::new().expect("DirectWrite");
    let glyphs = engine
        .shape_and_cache_glyphs(
            &gpu.context,
            &mut atlas,
            1,
            "晴空冰璃微光夜璃工作区高显示编译管线 while <= 2",
            FontRole::UiRegular,
            LogicalPx(13.5),
            scale,
            Point::new(PhysicalPx(16.3), PhysicalPx(24.7)),
            None,
            false,
        )
        .expect("shape CJK + mono glyphs");
    assert!(glyphs.len() >= 20);
    for g in &glyphs {
        for coord in g.dst_ltrb {
            assert!(
                coord.fract().abs() < 1e-5,
                "Glyph dst_ltrb must be exact integer pixels to prevent bilinear blur: {:?}",
                g.dst_ltrb
            );
        }
        assert!(
            g.dst_ltrb[3] - g.dst_ltrb[1] >= 3.0,
            "Padded glyph height must include 1px top/bottom guard band: {:?}",
            g.dst_ltrb
        );
    }
}

fn encode_test_png(w: u32, h: u32, pixel_fn: impl Fn(u32, u32) -> [u8; 4]) -> std::sync::Arc<[u8]> {
    let mut raw = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            raw.extend_from_slice(&pixel_fn(x, y));
        }
    }
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().expect("png header");
        writer.write_image_data(&raw).expect("png write");
    }
    std::sync::Arc::from(out)
}

#[test]
fn v09_liquid_glass_edge_refraction_and_wallpaper_cache_warp() {
    assert!(crate::backdrop_wallpaper::BACKDROP_WALLPAPER_PS_DXBC.len() >= 32);
    assert_eq!(&crate::backdrop_wallpaper::BACKDROP_WALLPAPER_PS_DXBC[..4], b"DXBC");
    assert!(crate::backdrop_wallpaper::BACKDROP_WALLPAPER_PS_DXBC.len().is_multiple_of(4));

    // 1. 边缘凸透镜折射验证：480x320 双色壁纸在 x=244 处由纯红突变为纯蓝，
    //    毛玻璃卡片左缘贴在 x=240（blur_radius=0 保留清晰色界），x=241 处法线向内折射 ~3.6px 采样到蓝色区！
    let (w, h) = (480u32, 320u32);
    let scale = ScaleFactor::new(1.0);
    let clip = Rect::<PhysicalPx>::from_xywh(0.0, 0.0, w as f32, h as f32);
    let split_png = encode_test_png(w, h, |x, _y| {
        if x < 244 {
            [240, 24, 24, 255]
        } else {
            [24, 72, 244, 255]
        }
    });

    let wp_backdrop = SceneBackdrop {
        blur_radius_px: 0.0,
        grain_strength: 0.0,
        window_opacity: 1.0,
        ..Default::default()
    }
    .with_wallpaper(101, Some(split_png.clone()));
    assert_eq!(
        wp_backdrop,
        SceneBackdrop {
            blur_radius_px: 0.0,
            grain_strength: 0.0,
            window_opacity: 1.0,
            ..Default::default()
        }
        .with_wallpaper(101, Some(std::sync::Arc::from(&b"diff-bytes-same-key"[..])))
    );
    assert_ne!(wp_backdrop, SceneBackdrop::default());

    let base_wp_scene = ScenePrimitiveList {
        clear_color: Color::TRANSPARENT,
        backdrop: Some(wp_backdrop.clone()),
        ..Default::default()
    };
    let raw_wp_px =
        render_headless_rgba8(&base_wp_scene, w, h, scale, true).expect("render wallpaper");
    let raw_edge_idx = ((160 * w + 241) * 4) as usize;
    assert!(
        raw_wp_px[raw_edge_idx] > 200 && raw_wp_px[raw_edge_idx + 2] < 60,
        "Raw split wallpaper at x=241 must be vivid red, got {:?}",
        &raw_wp_px[raw_edge_idx..raw_edge_idx + 4]
    );

    let mut glass_scene = base_wp_scene;
    let card_rect = Rect::<PhysicalPx>::from_xywh(240.0, 60.0, 180.0, 200.0);
    glass_scene.sdf_rects.push(SdfRectPrimitive {
        layer: PaintLayer::Base,
        rect: card_rect,
        clip,
        radii: Corners::all(LogicalPx(14.0)).to_physical_clamped(scale, card_rect),
        fill_top: Color::TRANSPARENT,
        fill_bottom: Color::TRANSPARENT,
        glass_strength: 1.0,
        specular_rim: 0.0,
        ..Default::default()
    });
    let refracted_px =
        render_headless_rgba8(&glass_scene, w, h, scale, true).expect("render refracted glass");
    let refr_r = refracted_px[raw_edge_idx];
    let refr_b = refracted_px[raw_edge_idx + 2];
    assert!(
        refr_b > refr_r.saturating_add(80),
        "Liquid glass bevel at x=241 must refract inward (~3.6px) into blue region (got R={refr_r}, B={refr_b})"
    );
    // 卡片内部远离倒角带 (x=330) 仍为纯净蓝色
    let inner_idx = ((160 * w + 330) * 4) as usize;
    assert!(refracted_px[inner_idx + 2] > 200 && refracted_px[inner_idx] < 60);

    // 2. 自定义 WIC 壁纸 GPU 缓存命中（改 blur 不重解码）、损坏字节静默回落三层山脊 + 稳态 3 DrawCalls
    let mut gpu = GpuDeviceContext::create(true).expect("WARP GPU");
    let mut atlas = GlyphTextureAtlas::create(&gpu.device).expect("Atlas");
    let mut backdrop_cache = GlassBackdropCache::new(&gpu.device).expect("backdrop cache");
    let mut text_engine = DirectWriteTextEngine::new().expect("DirectWrite");
    let mut batches = CompiledFrameBatches::default();

    let rtv = make_test_rtv(&gpu.device, w, h);

    glass_scene.texts.push(TextRunPrimitive {
        layer: PaintLayer::Base,
        origin: Point::new(PhysicalPx(260.0), PhysicalPx(90.0)),
        clip,
        text: "Wallpaper Cache SLA".to_string(),
        font_role: FontRole::UiSemibold,
        logical_font_size: LogicalPx(14.0),
        color: Color::WHITE,
        max_logical_width: None,
        ellipsis: false,
    });
    batches.compile(&glass_scene, scale, 1, &gpu, &mut atlas, &mut text_engine);
    assert!(batches.last_text_shape_ms.is_finite() && batches.last_text_shape_ms >= 0.0);

    let _cold = execute_passes_on_rtv(
        &mut gpu, &rtv, &atlas, &mut backdrop_cache, &glass_scene, &batches, w, h,
    )
    .expect("wp cold");
    assert_eq!(backdrop_cache.wallpaper_decode_count(), 1);
    assert_eq!(backdrop_cache.recompute_count(), 1);

    let dc_steady = execute_passes_on_rtv(
        &mut gpu, &rtv, &atlas, &mut backdrop_cache, &glass_scene, &batches, w, h,
    )
    .expect("wp steady");
    assert_eq!(dc_steady, 3, "Custom wallpaper steady frame must be strictly 3 DrawCalls");
    assert_eq!(backdrop_cache.wallpaper_decode_count(), 1);

    // 变更模糊半径但 wallpaper_key 不变：重模糊 1 次，WIC 解码次数保持 1（零重复解码）
    if let Some(ref mut b) = glass_scene.backdrop {
        b.blur_radius_px = 18.0;
    }
    let _reblur = execute_passes_on_rtv(
        &mut gpu, &rtv, &atlas, &mut backdrop_cache, &glass_scene, &batches, w, h,
    )
    .expect("wp reblur");
    assert_eq!(backdrop_cache.recompute_count(), 2);
    assert_eq!(backdrop_cache.wallpaper_decode_count(), 1);

    // 损坏壁纸字节静默回落三层山脊着色器（不报错，渲染像素与无壁纸默认场景一致）
    let default_scene = ScenePrimitiveList {
        clear_color: Color::TRANSPARENT,
        backdrop: Some(SceneBackdrop::default()),
        ..Default::default()
    };
    let corrupt_scene = ScenePrimitiveList {
        clear_color: Color::TRANSPARENT,
        backdrop: Some(
            SceneBackdrop::default()
                .with_wallpaper(999, Some(std::sync::Arc::from(&b"corrupt-img"[..]))),
        ),
        ..Default::default()
    };
    let default_px = render_headless_rgba8(&default_scene, 240, 160, scale, true).expect("default");
    let fallback_px =
        render_headless_rgba8(&corrupt_scene, 240, 160, scale, true).expect("corrupt fallback");
    assert_eq!(fallback_px, default_px, "Corrupt wallpaper must silently fall back to scenic ridge shader");
}
