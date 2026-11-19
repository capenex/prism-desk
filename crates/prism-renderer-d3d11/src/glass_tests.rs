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

    let rt_desc = windows::Win32::Graphics::Direct3D11::D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: 1,
        ArraySize: 1,
        Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: windows::Win32::Graphics::Direct3D11::D3D11_USAGE_DEFAULT,
        BindFlags: windows::Win32::Graphics::Direct3D11::D3D11_BIND_RENDER_TARGET.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let rtv = unsafe {
        let mut rt = None;
        gpu.device
            .CreateTexture2D(&rt_desc, None, Some(&mut rt))
            .unwrap();
        let mut rtv = None;
        gpu.device
            .CreateRenderTargetView(&rt.unwrap(), None, Some(&mut rtv))
            .unwrap();
        rtv.unwrap()
    };

    let mut backdrop = SceneBackdrop::default();
    let mut scene = ScenePrimitiveList {
        clear_color: Color::TRANSPARENT,
        backdrop: Some(backdrop),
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
    scene.backdrop = Some(backdrop);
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
