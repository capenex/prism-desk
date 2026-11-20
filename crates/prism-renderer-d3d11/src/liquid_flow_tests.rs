//! 跨层实时场景折射（Cross-Layer Live Scene Capture）与活体液态流体着色器 WARP 离屏像素验证单测

use crate::*;
use prism_math::{Color, Corners, LogicalPx, PhysicalPx, Point, Rect, ScaleFactor};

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

fn max_rgb_diff_in_rect(a: &[u8], b: &[u8], w: u32, x0: u32, y0: u32, x1: u32, y1: u32) -> (u8, usize) {
    let mut max_d = 0u8;
    let mut changed = 0usize;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = ((y * w + x) * 4) as usize;
            let d = a[i]
                .abs_diff(b[i])
                .max(a[i + 1].abs_diff(b[i + 1]))
                .max(a[i + 2].abs_diff(b[i + 2]));
            if d >= 6 {
                changed += 1;
            }
            max_d = max_d.max(d);
        }
    }
    (max_d, changed)
}

#[test]
fn cross_layer_live_scene_refraction_captures_base_ui_and_zero_overhead_when_idle_warp() {
    let (w, h) = (480u32, 320u32);
    let scale = ScaleFactor::new(1.0);
    let clip = Rect::<PhysicalPx>::from_xywh(0.0, 0.0, w as f32, h as f32);

    // 1. 懒加载与零显存门禁：无 Overlay 液态玻璃时，0 拷贝、0 捕获显存、稳态严格 3 DrawCalls
    let mut gpu = GpuDeviceContext::create(true).expect("WARP GPU");
    let mut atlas = GlyphTextureAtlas::create(&gpu.device).expect("Atlas");
    let mut backdrop_cache = GlassBackdropCache::new(&gpu.device).expect("backdrop cache");
    let mut text_engine = DirectWriteTextEngine::new().expect("DirectWrite");
    let mut batches = CompiledFrameBatches::default();
    let rtv = make_test_rtv(&gpu.device, w, h);

    let mut base_only_scene = ScenePrimitiveList {
        clear_color: Color::from_rgba8(14, 20, 36, 255),
        backdrop: Some(SceneBackdrop::default()),
        ..Default::default()
    };
    let bar_rect = Rect::<PhysicalPx>::from_xywh(180.0, 80.0, 120.0, 160.0);
    base_only_scene.sdf_rects.push(SdfRectPrimitive {
        layer: PaintLayer::Base,
        rect: bar_rect,
        clip,
        fill_top: Color::from_rgba8(245, 72, 128, 255),
        fill_bottom: Color::from_rgba8(56, 189, 248, 255),
        ..Default::default()
    });
    base_only_scene.texts.push(TextRunPrimitive {
        layer: PaintLayer::Base,
        origin: Point::new(PhysicalPx(148.0), PhysicalPx(142.0)),
        clip,
        text: "LIVE REFRACT 折射文字".to_string(),
        font_role: FontRole::UiSemibold,
        logical_font_size: LogicalPx(20.0),
        color: Color::WHITE,
        max_logical_width: None,
        ellipsis: false,
    });

    batches.compile(&base_only_scene, scale, 1, &gpu, &mut atlas, &mut text_engine);
    assert!(!batches.overlay_has_liquid_glass);
    let _cold = execute_passes_on_rtv(&mut gpu, &rtv, &atlas, &mut backdrop_cache, &base_only_scene, &batches, w, h)
        .expect("cold base");
    let steady_dc = execute_passes_on_rtv(&mut gpu, &rtv, &atlas, &mut backdrop_cache, &base_only_scene, &batches, w, h)
        .expect("steady base");
    assert_eq!(steady_dc, 3, "Without overlay liquid glass, steady frame must stay 3 DrawCalls");
    assert!(!backdrop_cache.has_live_scene_capture(), "Zero VRAM when no overlay liquid glass");
    assert_eq!(backdrop_cache.live_capture_count(), 0, "Zero CopyResource when no overlay liquid glass");

    // 2. 在 Base 文字与彩条正上方叠加 Overlay 液态水滴透镜 -> 触发纯 GPU CopyResource 实时捕获并折射真实文字与彩条！
    let droplet_rect = Rect::<PhysicalPx>::from_xywh(136.0, 114.0, 196.0, 76.0);
    let mut overlay_scene = base_only_scene.clone();
    overlay_scene.sdf_rects.push(SdfRectPrimitive {
        layer: PaintLayer::Overlay,
        rect: droplet_rect,
        clip,
        radii: Corners::all(LogicalPx(38.0)).to_physical_clamped(scale, droplet_rect),
        fill_top: Color::from_rgba8(255, 255, 255, 18),
        fill_bottom: Color::from_rgba8(220, 238, 255, 8),
        border_color: Color::from_rgba8(255, 255, 255, 72),
        border_width: PhysicalPx(1.0),
        glass_strength: 0.99,
        specular_rim: 0.96,
        liquid_lens: 1.0,
        ..Default::default()
    });
    batches.compile(&overlay_scene, scale, 2, &gpu, &mut atlas, &mut text_engine);
    assert!(batches.overlay_has_liquid_glass);
    let overlay_dc = execute_passes_on_rtv(&mut gpu, &rtv, &atlas, &mut backdrop_cache, &overlay_scene, &batches, w, h)
        .expect("overlay liquid");
    assert_eq!(overlay_dc, 4, "With overlay liquid glass (no overlay text), steady frame is 4 DrawCalls");
    assert!(backdrop_cache.has_live_scene_capture());
    assert_eq!(backdrop_cache.live_capture_count(), 1);

    // 对比有无 Base 彩条/文字时水滴内部像素：必须真实折射穿透 Base 层内容，而非仅采样孤立底图！
    let mut bare_overlay_scene = ScenePrimitiveList {
        clear_color: base_only_scene.clear_color,
        backdrop: base_only_scene.backdrop.clone(),
        ..Default::default()
    };
    bare_overlay_scene.sdf_rects.push(overlay_scene.sdf_rects[1]);

    let with_base_px = render_headless_rgba8(&overlay_scene, w, h, scale, true).expect("overlay over base");
    let bare_px = render_headless_rgba8(&bare_overlay_scene, w, h, scale, true).expect("overlay over bare");
    let (max_diff, changed) = max_rgb_diff_in_rect(&with_base_px, &bare_px, w, 150, 124, 318, 180);
    assert!(
        max_diff > 100 && changed > 2000,
        "Overlay liquid droplet must live-refract Base UI & text (max_diff={max_diff}, changed={changed})"
    );

    // 切回无 Overlay 场景后自动释放 scene_capture 显存
    batches.compile(&base_only_scene, scale, 3, &gpu, &mut atlas, &mut text_engine);
    let _back = execute_passes_on_rtv(&mut gpu, &rtv, &atlas, &mut backdrop_cache, &base_only_scene, &batches, w, h)
        .expect("back to base");
    assert!(!backdrop_cache.has_live_scene_capture());
}

#[test]
fn fluid_flow_time_and_capillary_ripple_shockwave_warp() {
    let (w, h) = (360u32, 220u32);
    let scale = ScaleFactor::new(1.0);
    let clip = Rect::<PhysicalPx>::from_xywh(0.0, 0.0, w as f32, h as f32);
    let btn_rect = Rect::<PhysicalPx>::from_xywh(70.0, 60.0, 220.0, 96.0);

    let mut scene = ScenePrimitiveList {
        clear_color: Color::from_rgba8(10, 16, 30, 255),
        backdrop: Some(SceneBackdrop {
            orb_a: Color::from_rgba8(56, 189, 248, 235),
            orb_b: Color::from_rgba8(244, 114, 182, 230),
            orb_c: Color::from_rgba8(52, 211, 153, 220),
            refraction_scale: 1.5,
            ..Default::default()
        }),
        ..Default::default()
    };
    scene.sdf_rects.push(SdfRectPrimitive {
        layer: PaintLayer::Base,
        rect: btn_rect,
        clip,
        radii: Corners::all(LogicalPx(48.0)).to_physical_clamped(scale, btn_rect),
        fill_top: Color::from_rgba8(255, 255, 255, 22),
        fill_bottom: Color::from_rgba8(220, 238, 255, 10),
        glass_strength: 0.98,
        specular_rim: 0.95,
        liquid_lens: 1.0,
        ..Default::default()
    });

    // 1. fluid_intensity == 0.0 时完全退化为静态液态玻璃（不同 fluid_time 像素逐比特一致）
    let mut static_t0 = scene.clone();
    static_t0.fluid_time = 0.0;
    static_t0.fluid_intensity = 0.0;
    let mut static_t2 = scene.clone();
    static_t2.fluid_time = 2.4;
    static_t2.fluid_intensity = 0.0;
    let px_s0 = render_headless_rgba8(&static_t0, w, h, scale, true).expect("static t0");
    let px_s2 = render_headless_rgba8(&static_t2, w, h, scale, true).expect("static t2");
    assert_eq!(px_s0, px_s2, "fluid_intensity=0 must stay 100% static across fluid_time");

    // 2. fluid_intensity > 0 时，不同时间步呈现真实流体行波变化
    let mut flow_t0 = scene.clone();
    flow_t0.fluid_time = 0.2;
    flow_t0.fluid_intensity = 1.4;
    let mut flow_t1 = scene.clone();
    flow_t1.fluid_time = 1.7;
    flow_t1.fluid_intensity = 1.4;
    let px_f0 = render_headless_rgba8(&flow_t0, w, h, scale, true).expect("flow t0");
    let px_f1 = render_headless_rgba8(&flow_t1, w, h, scale, true).expect("flow t1");
    let (flow_diff, flow_changed) = max_rgb_diff_in_rect(&px_f0, &px_f1, w, 72, 62, 288, 154);
    assert!(
        flow_diff >= 10 && flow_changed >= 200,
        "Active fluid_intensity must visibly animate liquid glass surface (max_diff={flow_diff}, changed={flow_changed})"
    );

    // 3. ClickPulseSpec 毛细折射冲击波在波峰环带产生显著折射/虹彩变化
    let mut ripple_scene = flow_t0;
    ripple_scene.click_pulse = Some(ClickPulseSpec {
        origin: Point::new(PhysicalPx(180.0), PhysicalPx(108.0)),
        progress: 0.34,
        color: Color::from_rgba8(140, 228, 255, 240),
        strength: 0.85,
    });
    let px_rip = render_headless_rgba8(&ripple_scene, w, h, scale, true).expect("ripple");
    let (rip_diff, rip_changed) = max_rgb_diff_in_rect(&px_f0, &px_rip, w, 75, 65, 285, 151);
    assert!(
        rip_diff >= 35 && rip_changed >= 1000,
        "ClickPulse capillary shockwave must visibly refract & illuminate droplet (max_diff={rip_diff}, changed={rip_changed})"
    );
}

#[test]
fn curved_reflective_glass_backdrop_zero_regression_and_cursor_glint_warp() {
    let (w, h) = (360u32, 220u32);
    let scale = ScaleFactor::new(1.0);

    // 1. 默认 curved_glass == 0.0 零退化：不同鼠标位置渲染结果逐比特一致，且零额外 DrawCall / 重算
    let base_bd = SceneBackdrop {
        blur_radius_px: 16.0,
        grain_strength: 0.0,
        window_opacity: 1.0,
        curved_glass: 0.0,
        ..Default::default()
    };
    let mut flat_a = ScenePrimitiveList {
        clear_color: Color::TRANSPARENT,
        backdrop: Some(base_bd.clone()),
        cursor_pos: Some(Point::new(PhysicalPx(72.0), PhysicalPx(54.0))),
        ..Default::default()
    };
    let mut flat_b = flat_a.clone();
    flat_b.cursor_pos = Some(Point::new(PhysicalPx(288.0), PhysicalPx(168.0)));
    let px_flat_a = render_headless_rgba8(&flat_a, w, h, scale, true).expect("flat a");
    let px_flat_b = render_headless_rgba8(&flat_b, w, h, scale, true).expect("flat b");
    assert_eq!(
        px_flat_a, px_flat_b,
        "curved_glass == 0.0 must stay 100% bit-identical across cursor moves"
    );

    // 2. 开启 curved_glass == 1.0 后产生可见曲面折射/反光变化，且移动鼠标驱动曲面镜面追光变化
    let mut curved_bd = base_bd;
    curved_bd.curved_glass = 1.0;
    flat_a.backdrop = Some(curved_bd.clone());
    flat_b.backdrop = Some(curved_bd.clone());
    let px_curved_a = render_headless_rgba8(&flat_a, w, h, scale, true).expect("curved a");
    let px_curved_b = render_headless_rgba8(&flat_b, w, h, scale, true).expect("curved b");

    let (curve_diff, curve_changed) = max_rgb_diff_in_rect(&px_flat_a, &px_curved_a, w, 0, 0, w, h);
    assert!(
        curve_diff >= 12 && curve_changed >= 2000,
        "curved_glass == 1.0 must visibly apply curved glass optics (max_diff={curve_diff}, changed={curve_changed})"
    );

    let (cur_diff, cur_changed) = max_rgb_diff_in_rect(&px_curved_a, &px_curved_b, w, 16, 16, w - 16, h - 16);
    assert!(
        cur_diff >= 4 && cur_changed >= 400,
        "Cursor movement must shift curved glass specular glint (max_diff={cur_diff}, changed={cur_changed})"
    );

    // 3. 稳态门禁：开启曲面玻璃屏 + 移动鼠标严格 0 重复模糊、0 额外 DrawCall（仅 1 Blit DrawCall）
    let mut gpu = GpuDeviceContext::create(true).expect("WARP GPU");
    let mut atlas = GlyphTextureAtlas::create(&gpu.device).expect("Atlas");
    let mut backdrop_cache = GlassBackdropCache::new(&gpu.device).expect("backdrop cache");
    let mut text_engine = DirectWriteTextEngine::new().expect("DirectWrite");
    let mut batches = CompiledFrameBatches::default();
    let rtv = make_test_rtv(&gpu.device, w, h);

    batches.compile(&flat_a, scale, 1, &gpu, &mut atlas, &mut text_engine);
    let _cold = execute_passes_on_rtv(&mut gpu, &rtv, &atlas, &mut backdrop_cache, &flat_a, &batches, w, h)
        .expect("cold curved");
    assert_eq!(backdrop_cache.recompute_count(), 1);
    let dc_moved = execute_passes_on_rtv(&mut gpu, &rtv, &atlas, &mut backdrop_cache, &flat_b, &batches, w, h)
        .expect("steady curved");
    assert_eq!(
        backdrop_cache.recompute_count(),
        1,
        "Curved glass cursor updates must trigger ZERO blur cache recomputations"
    );
    assert_eq!(dc_moved, 1, "Curved glass backdrop blit must stay strictly 1 DrawCall");
}

#[test]
fn raytrace_3d_snell_tir_caustic_shadow_brightens_lower_drop_shadow_warp() {
    let (w, h) = (360u32, 240u32);
    let scale = ScaleFactor::new(1.0);
    let clip = Rect::<PhysicalPx>::from_xywh(0.0, 0.0, w as f32, h as f32);
    let btn_rect = Rect::<PhysicalPx>::from_xywh(80.0, 68.0, 200.0, 64.0);

    let make_scene = |refract_scale: f32| {
        let mut s = ScenePrimitiveList {
            clear_color: Color::from_rgba8(226, 236, 248, 255),
            backdrop: Some(SceneBackdrop {
                base_top: Color::from_rgba8(232, 240, 252, 255),
                base_bottom: Color::from_rgba8(220, 232, 246, 255),
                orb_a: Color::from_rgba8(220, 234, 250, 40),
                orb_b: Color::from_rgba8(220, 234, 250, 40),
                orb_c: Color::from_rgba8(210, 226, 244, 40),
                blur_radius_px: 12.0,
                grain_strength: 0.0,
                window_opacity: 1.0,
                saturation_boost: 1.0,
                refraction_scale: refract_scale,
                contrast_boost: 1.0,
                curved_glass: 0.0,
                ..Default::default()
            }),
            ..Default::default()
        };
        s.sdf_rects.push(SdfRectPrimitive {
            layer: PaintLayer::Base,
            rect: btn_rect,
            clip,
            radii: Corners::all(LogicalPx(32.0)).to_physical_clamped(scale, btn_rect),
            fill_top: Color::from_rgba8(242, 58, 92, 178),
            fill_bottom: Color::from_rgba8(198, 24, 62, 152),
            border_color: Color::from_rgba8(255, 224, 230, 110),
            border_width: PhysicalPx(1.0),
            shadow_color: Color::from_rgba8(82, 14, 30, 128),
            shadow_blur: PhysicalPx(18.0),
            shadow_offset_y: PhysicalPx(6.0),
            glass_strength: 0.94,
            specular_rim: 0.92,
            liquid_lens: 1.0,
            ..Default::default()
        });
        s
    };

    let px_no_refract = render_headless_rgba8(&make_scene(0.0), w, h, scale, true).expect("no refract");
    let px_raytrace = render_headless_rgba8(&make_scene(1.55), w, h, scale, true).expect("3d raytrace");

    // 1. 下方投影核心区（y in 134..148, x in 120..240）：开启 3D 光追焦散后红宝石透光提亮显著
    let mut sum_r_no = 0u64;
    let mut sum_r_rt = 0u64;
    let mut count = 0u64;
    for y in 134..148u32 {
        for x in 120..240u32 {
            let idx = ((y * w + x) * 4) as usize;
            sum_r_no += px_no_refract[idx] as u64;
            sum_r_rt += px_raytrace[idx] as u64;
            count += 1;
        }
    }
    let avg_r_no = sum_r_no as f32 / count as f32;
    let avg_r_rt = sum_r_rt as f32 / count as f32;
    assert!(
        avg_r_rt > avg_r_no + 8.0,
        "Optical caustic in lower drop shadow must measurably brighten transmitted red channel (no={avg_r_no:.2}, rt={avg_r_rt:.2})"
    );

    // 2. 按钮上方外区（y in 56..64, x in 120..240）严禁出现发白外发光外溢
    let (top_diff, _) = max_rgb_diff_in_rect(&px_no_refract, &px_raytrace, w, 120, 56, 240, 64);
    assert!(
        top_diff <= 4,
        "Caustic must stay confined to lower shadow footprint without creating a top white halo (top_diff={top_diff})"
    );

    // 3. 弧壁与内部存在真实双面 Snell + TIR + Fresnel 光学差异
    let (body_diff, body_changed) = max_rgb_diff_in_rect(&px_no_refract, &px_raytrace, w, 82, 70, 278, 130);
    assert!(
        body_diff >= 20 && body_changed >= 800,
        "3D Snell + TIR + Fresnel must visibly transform glass optics (diff={body_diff}, changed={body_changed})"
    );
}

#[test]
fn curved_glass_top_left_corner_has_no_90deg_inner_seam_artifact_warp() {
    let (w, h) = (480u32, 300u32);
    let scale = ScaleFactor::new(1.5);
    let mut scene = ScenePrimitiveList {
        clear_color: Color::from_rgba8(6, 10, 22, 255),
        window_corner_clip_px: 12.0,
        backdrop: Some(SceneBackdrop {
            base_top: Color::from_rgba8(8, 12, 26, 255),
            base_bottom: Color::from_rgba8(10, 16, 32, 255),
            orb_a: Color::from_rgba8(20, 40, 80, 30),
            orb_b: Color::from_rgba8(20, 40, 80, 30),
            orb_c: Color::from_rgba8(16, 32, 64, 30),
            blur_radius_px: 12.0,
            grain_strength: 0.0,
            window_opacity: 1.0,
            saturation_boost: 1.0,
            refraction_scale: 1.0,
            contrast_boost: 1.0,
            curved_glass: 1.0,
            ..Default::default()
        }),
        ..Default::default()
    };

    let px_curved = render_headless_rgba8(&scene, w, h, scale, true).expect("curved dark");
    if let Some(ref mut bd) = scene.backdrop {
        bd.curved_glass = 0.0;
    }
    let px_flat = render_headless_rgba8(&scene, w, h, scale, true).expect("flat dark");

    // 扫描原 13px 内缩塌缩 90° 硬直角爆发区 [6..22] x [6..22]：严禁出现任何相对平底图的突兀灰白亮斑/硬线
    let mut max_brighten = 0i32;
    for y in 6..22u32 {
        for x in 6..22u32 {
            let i = ((y * w + x) * 4) as usize;
            let lum_c = (px_curved[i] as i32 + px_curved[i + 1] as i32 + px_curved[i + 2] as i32) / 3;
            let lum_f = (px_flat[i] as i32 + px_flat[i + 1] as i32 + px_flat[i + 2] as i32) / 3;
            max_brighten = max_brighten.max(lum_c - lum_f);
        }
    }
    assert!(
        max_brighten <= 10,
        "Top-left curved corner must remain smooth without bright 90-deg inner seam line (max_brighten={max_brighten})"
    );
}
