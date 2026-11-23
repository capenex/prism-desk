//! v0.7 底层渲染、字形锐利度与 GPU 动效管线 WARP 离屏像素验证单测
//!
//! 覆盖：
//! 1. 暗字亮底锐度对比度提升 + `measure_text`/`measure_rich_text` 下伸部（descender）防切底验证；
//! 2. `hover_sheen` 鼠标追光玻璃微反光径向衰减与 0 额外 DrawCall 门禁；
//! 3. `ThemeTransitionSpec` 径向波纹切主题（`progress = 0.5` 中心新主题、外围旧主题、波前环带柔光）+ 离线 DXBC + 稳态 3 DrawCalls 回归。

use crate::theme_transition::{execute_scene_with_transition, THEME_RIPPLE_PS_DXBC};
use crate::*;
use prism_math::{Color, Corners, LogicalPx, PhysicalPx, Point, Rect, ScaleFactor};

fn sample_luma(rgba: &[u8], w: u32, x: u32, y: u32) -> f32 {
    let idx = ((y * w + x) * 4) as usize;
    0.2126 * (rgba[idx] as f32) + 0.7152 * (rgba[idx + 1] as f32) + 0.0722 * (rgba[idx + 2] as f32)
}

fn make_rtv(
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
fn v07_dark_ink_crisp_contrast_and_descender_safe_measurement_warp() {
    let scale = ScaleFactor::new(1.5);
    let gpu = GpuDeviceContext::create(true).expect("WARP GPU");
    let mut atlas = GlyphTextureAtlas::create(&gpu.device).expect("Atlas");
    let mut engine = DirectWriteTextEngine::new().expect("DirectWrite");

    let sample = "gypqj_ 晴空冰璃底部笔画不切底";
    let font_sz = LogicalPx(14.0);
    let measured = engine.measure_text(sample, FontRole::UiRegular, font_sz, scale, None);
    let rich_spans = vec![RichTextSpan {
        text: sample.to_string(),
        style: TextSpanStyle::default(),
    }];
    let measured_rich =
        engine.measure_rich_text(&rich_spans, FontRole::UiRegular, font_sz, scale, None);

    // 测量高度必须包含 +2.0 逻辑像素下伸部留白（14px 字号下高度至少 >= 18.0 逻辑像素）
    assert!(
        measured.height.0 >= font_sz.0 + 4.0,
        "measure_text height must include descender breathing room, got {:.2}",
        measured.height.0
    );
    assert!(
        (measured.height.0 - measured_rich.height.0).abs() < 0.01,
        "measure_text and measure_rich_text must return consistent descender-safe height"
    );

    // 将文本摆放在 (16, 20) 并用与 measured.height 等高的紧贴物理裁剪框验证所有字形底部绝不越界切底
    let origin = Point::new(PhysicalPx(16.0), PhysicalPx(20.0));
    let tight_clip_bottom = origin.y.0 + (measured.height.0 * scale.0).round();
    let glyphs = engine
        .shape_and_cache_glyphs(
            &gpu.context,
            &mut atlas,
            1,
            sample,
            FontRole::UiRegular,
            font_sz,
            scale,
            origin,
            None,
            false,
        )
        .expect("shape descender sample");
    assert!(glyphs.len() >= 12);
    for g in &glyphs {
        // 即使含 1px 抗锯齿外扩留白，真实墨迹底边（dst_ltrb[3] - 1.0）也必须严格落在 tight_clip_bottom 之内
        assert!(
            g.dst_ltrb[3] - 1.0 <= tight_clip_bottom + 0.5,
            "Glyph bottom {:.1} clipped by tight measured clip bottom {:.1}!",
            g.dst_ltrb[3] - 1.0,
            tight_clip_bottom
        );
    }

    // 在纯净亮白底上渲染深色文字，验证降低暗字 gamma 后笔画饱满黑亮（最深像素 luma < 45 且具备充足高对比深色像素）
    let (w, h) = (480u32, 96u32);
    let clip = Rect::<PhysicalPx>::from_xywh(
        0.0,
        origin.y.0,
        w as f32,
        (measured.height.0 * scale.0).round(),
    );
    let mut scene = ScenePrimitiveList {
        clear_color: Color::WHITE,
        ..Default::default()
    };
    scene.texts.push(TextRunPrimitive {
        layer: PaintLayer::Base,
        origin,
        clip,
        text: sample.to_string(),
        font_role: FontRole::UiRegular,
        logical_font_size: font_sz,
        color: Color::from_rgba8(17, 37, 52, 255),
        max_logical_width: None,
        ellipsis: false,
    });

    let rgba = render_headless_rgba8(&scene, w, h, scale, true).expect("WARP dark-on-light text");
    let mut min_luma = 255.0f32;
    let mut crisp_dark_px = 0usize;
    for y in (origin.y.0 as u32)..(tight_clip_bottom as u32).min(h) {
        for x in 12..440u32 {
            let l = sample_luma(&rgba, w, x, y);
            if l < min_luma {
                min_luma = l;
            }
            if l < 90.0 {
                crisp_dark_px += 1;
            }
        }
    }
    assert!(
        min_luma < 45.0,
        "Dark ink on light background must remain deep & crisp (min_luma={min_luma:.1})"
    );
    assert!(
        crisp_dark_px >= 140,
        "Dark ink strokes must have rich solid pixel weight (crisp_dark_px={crisp_dark_px})"
    );
}

#[test]
fn v07_cursor_hover_sheen_radial_luminance_and_zero_extra_drawcalls() {
    let (w, h) = (520u32, 320u32);
    let scale = ScaleFactor::new(1.0);
    let clip = Rect::<PhysicalPx>::from_xywh(0.0, 0.0, w as f32, h as f32);
    let card_rect = Rect::<PhysicalPx>::from_xywh(40.0, 60.0, 440.0, 200.0);

    let backdrop = SceneBackdrop {
        base_top: Color::from_rgba8(24, 38, 60, 255),
        base_bottom: Color::from_rgba8(16, 26, 44, 255),
        orb_a: Color::from_rgba8(56, 189, 248, 190),
        orb_b: Color::from_rgba8(168, 85, 247, 170),
        orb_c: Color::from_rgba8(45, 212, 191, 160),
        blur_radius_px: 20.0,
        grain_strength: 0.0,
        window_opacity: 1.0,
        ..Default::default()
    };

    let mut base_scene = ScenePrimitiveList {
        clear_color: Color::TRANSPARENT,
        backdrop: Some(backdrop),
        window_corner_clip_px: 12.0,
        cursor_pos: None,
        ..Default::default()
    };
    base_scene.sdf_rects.push(SdfRectPrimitive {
        layer: PaintLayer::Base,
        rect: card_rect,
        clip,
        radii: Corners::all(LogicalPx(14.0)).to_physical_clamped(scale, card_rect),
        fill_top: Color::from_rgba8(28, 40, 56, 188),
        fill_bottom: Color::from_rgba8(24, 35, 50, 196),
        border_color: Color::from_rgba8(226, 242, 255, 32),
        border_width: PhysicalPx(1.0),
        glass_strength: 0.90,
        specular_rim: 0.25,
        hover_sheen: 0.90,
        ..Default::default()
    });

    let no_cursor_px =
        render_headless_rgba8(&base_scene, w, h, scale, true).expect("render without cursor");

    let mut cursor_scene = base_scene.clone();
    cursor_scene.cursor_pos = Some(Point::new(PhysicalPx(140.0), PhysicalPx(150.0)));
    let with_cursor_px =
        render_headless_rgba8(&cursor_scene, w, h, scale, true).expect("render with cursor");

    let near_delta =
        sample_luma(&with_cursor_px, w, 140, 150) - sample_luma(&no_cursor_px, w, 140, 150);
    let mid_delta =
        sample_luma(&with_cursor_px, w, 260, 150) - sample_luma(&no_cursor_px, w, 260, 150);
    let far_delta =
        sample_luma(&with_cursor_px, w, 440, 150) - sample_luma(&no_cursor_px, w, 440, 150);

    assert!(
        near_delta > 8.0 && near_delta < 85.0,
        "hover_sheen must add restrained luminous boost near cursor (near_delta={near_delta:.2})"
    );
    assert!(
        near_delta > mid_delta && mid_delta > far_delta,
        "hover_sheen must decay smoothly with radial distance (near={near_delta:.2}, mid={mid_delta:.2}, far={far_delta:.2})"
    );

    // 验证开启 hover_sheen 与 cursor_pos 后稳态 DrawCalls 依然严格为 0 额外开销（Blit + SDF = 2, 含字形 = 3）
    let mut gpu = GpuDeviceContext::create(true).expect("WARP GPU");
    let mut atlas = GlyphTextureAtlas::create(&gpu.device).expect("Atlas");
    let mut backdrop_cache = GlassBackdropCache::new(&gpu.device).expect("backdrop cache");
    let mut transition_cache = ThemeTransitionCache::new(&gpu.device).expect("transition cache");
    let mut materials = MaterialRegistry::new(&gpu.device).expect("materials");
    let mut text_engine = DirectWriteTextEngine::new().expect("DirectWrite");
    let mut batches = CompiledFrameBatches::default();

    cursor_scene.texts.push(TextRunPrimitive {
        layer: PaintLayer::Base,
        origin: Point::new(PhysicalPx(60.0), PhysicalPx(90.0)),
        clip,
        text: "Cursor Sheen SLA".to_string(),
        font_role: FontRole::UiSemibold,
        logical_font_size: LogicalPx(14.0),
        color: Color::WHITE,
        max_logical_width: None,
        ellipsis: false,
    });
    let rtv = make_rtv(&gpu.device, w, h);
    batches.compile(&cursor_scene, scale, 1, &gpu, &mut atlas, &mut text_engine);
    let _cold = execute_scene_with_transition(
        &mut gpu, &rtv, &atlas, &mut backdrop_cache, &mut transition_cache, &mut materials,
        &cursor_scene, &batches, w, h,
    ).expect("cold sheen frame");
    let dc_steady = execute_scene_with_transition(
        &mut gpu, &rtv, &atlas, &mut backdrop_cache, &mut transition_cache, &mut materials,
        &cursor_scene, &batches, w, h,
    ).expect("steady sheen frame");
    assert_eq!(dc_steady, 3, "hover_sheen must add ZERO extra DrawCalls");
}

#[test]
fn v07_radial_ripple_theme_transition_center_new_outer_old_ring_glow_and_steady_fallback() {
    // 校验离线预编译 DXBC 字节码完整有效（0 d3dcompiler_47.dll 运行期依赖）
    assert!(THEME_RIPPLE_PS_DXBC.len() >= 32);
    assert_eq!(&THEME_RIPPLE_PS_DXBC[..4], b"DXBC");
    assert!(THEME_RIPPLE_PS_DXBC.len().is_multiple_of(4));

    let (w, h) = (480u32, 320u32);
    let scale = ScaleFactor::new(1.0);
    let origin = Point::new(PhysicalPx(240.0), PhysicalPx(160.0));

    // 旧主题：深邃夜蓝纯色底；新主题：明亮浅霜纯色底
    let prev_scene = ScenePrimitiveList {
        clear_color: Color::from_rgba8(16, 26, 48, 255),
        ..Default::default()
    };
    let mut curr_scene = ScenePrimitiveList {
        clear_color: Color::from_rgba8(232, 244, 252, 255),
        theme_transition: Some(ThemeTransitionSpec::new(
            origin,
            0.5,
            Color::from_rgba8(56, 189, 248, 235),
            true,
        )),
        ..Default::default()
    };

    let ripple_px =
        render_headless_transition_rgba8(&prev_scene, &curr_scene, w, h, scale, true)
            .expect("render radial ripple transition");

    // 1. 圆心像素 (240, 160) 必须呈现新主题亮色
    let center_luma = sample_luma(&ripple_px, w, 240, 160);
    assert!(
        center_luma > 225.0,
        "Ripple center at progress=0.5 must show new light theme (center_luma={center_luma:.1})"
    );

    // 2. 远离波前的四角像素 (6, 6) 必须保留旧主题深色
    let outer_luma = sample_luma(&ripple_px, w, 6, 6);
    assert!(
        outer_luma < 45.0,
        "Outer corner outside wavefront must preserve previous dark theme (outer_luma={outer_luma:.1})"
    );

    // 3. 波前环带附近存在连续过渡与天蓝色 ring_color 玻璃微光环
    // origin=(240,160), max_r=hypot(240,160)=288.44, t=0.5 -> ease=0.75 -> radius = -28 + 0.75*(288.44+56) = 230.33
    // 沿对角线方向采样 (240 - dx, 160 - dy) 覆盖 dist ≈ 230px 的波前环带
    let mut found_ring_tint = false;
    let mut found_mid_transition = false;
    for step in 180..=265u32 {
        let dist = step as f32;
        let sx = (240.0 - dist * (240.0 / 288.44)).round().clamp(0.0, (w - 1) as f32) as u32;
        let sy = (160.0 - dist * (160.0 / 288.44)).round().clamp(0.0, (h - 1) as f32) as u32;
        let idx = ((sy * w + sx) * 4) as usize;
        let (r, g, b) = (ripple_px[idx], ripple_px[idx + 1], ripple_px[idx + 2]);
        let luma = sample_luma(&ripple_px, w, sx, sy);
        if luma > 70.0 && luma < 200.0 {
            found_mid_transition = true;
        }
        // 天蓝色微光环在波前使 B 通道显著高于 R 通道
        if b > r.saturating_add(32) && g > r.saturating_add(14) {
            found_ring_tint = true;
        }
    }
    assert!(
        found_mid_transition,
        "Wavefront band must exhibit smooth feathered luminance transition"
    );
    assert!(
        found_ring_tint,
        "Wavefront band must overlay cyan ring_color glass refraction highlight"
    );

    // 4. 转场结束（theme_transition = None）自动回落直绘主 RTV，稳态 DrawCalls 回归 3（0 额外 Pass）
    let mut gpu = GpuDeviceContext::create(true).expect("WARP GPU");
    let mut atlas = GlyphTextureAtlas::create(&gpu.device).expect("Atlas");
    let mut backdrop_cache = GlassBackdropCache::new(&gpu.device).expect("backdrop cache");
    let mut transition_cache = ThemeTransitionCache::new(&gpu.device).expect("transition cache");
    let mut materials = MaterialRegistry::new(&gpu.device).expect("materials");
    let mut text_engine = DirectWriteTextEngine::new().expect("DirectWrite");
    let mut batches = CompiledFrameBatches::default();

    let clip = Rect::<PhysicalPx>::from_xywh(0.0, 0.0, w as f32, h as f32);
    curr_scene.backdrop = Some(SceneBackdrop::default());
    curr_scene.sdf_rects.push(SdfRectPrimitive {
        layer: PaintLayer::Base,
        rect: Rect::<PhysicalPx>::from_xywh(40.0, 40.0, 200.0, 100.0),
        clip,
        fill_top: Color::from_rgba8(255, 255, 255, 40),
        fill_bottom: Color::from_rgba8(255, 255, 255, 20),
        glass_strength: 0.9,
        ..Default::default()
    });
    curr_scene.texts.push(TextRunPrimitive {
        layer: PaintLayer::Base,
        origin: Point::new(PhysicalPx(56.0), PhysicalPx(64.0)),
        clip,
        text: "Steady 3 DC".to_string(),
        font_role: FontRole::UiRegular,
        logical_font_size: LogicalPx(14.0),
        color: Color::WHITE,
        max_logical_width: None,
        ellipsis: false,
    });
    let rtv = make_rtv(&gpu.device, w, h);
    batches.compile(&curr_scene, scale, 1, &gpu, &mut atlas, &mut text_engine);
    let _ = execute_scene_with_transition(
        &mut gpu, &rtv, &atlas, &mut backdrop_cache, &mut transition_cache, &mut materials,
        &curr_scene, &batches, w, h,
    ).expect("transition frame");

    curr_scene.theme_transition = None;
    let dc_after = execute_scene_with_transition(
        &mut gpu, &rtv, &atlas, &mut backdrop_cache, &mut transition_cache, &mut materials,
        &curr_scene, &batches, w, h,
    ).expect("steady after transition");
    assert_eq!(
        dc_after, 3,
        "After theme transition ends, steady-state frosted glass must drop back to 3 DrawCalls"
    );
}

#[test]
fn v09_click_pulse_gain_strict_clip_fluent_reveal_and_steady_3dc() {
    assert_eq!(core::mem::size_of::<crate::device::SceneGlobalsCpu>(), 144);

    let (w, h) = (480u32, 320u32);
    let scale = ScaleFactor::new(1.0);
    let clip = Rect::<PhysicalPx>::from_xywh(0.0, 0.0, w as f32, h as f32);
    let card_rect = Rect::<PhysicalPx>::from_xywh(100.0, 70.0, 240.0, 160.0);

    let mut base_scene = ScenePrimitiveList {
        clear_color: Color::from_rgba8(14, 22, 36, 255),
        backdrop: Some(SceneBackdrop {
            grain_strength: 0.0,
            window_opacity: 1.0,
            ..Default::default()
        }),
        ..Default::default()
    };
    base_scene.sdf_rects.push(SdfRectPrimitive {
        layer: PaintLayer::Base,
        rect: card_rect,
        clip,
        radii: Corners::all(LogicalPx(14.0)).to_physical_clamped(scale, card_rect),
        fill_top: Color::from_rgba8(28, 42, 62, 210),
        fill_bottom: Color::from_rgba8(22, 34, 52, 218),
        border_color: Color::from_rgba8(210, 234, 255, 36),
        border_width: PhysicalPx(1.0),
        glass_strength: 0.85,
        specular_rim: 0.30,
        hover_sheen: 0.90,
        ..Default::default()
    });

    let no_pulse_px = render_headless_rgba8(&base_scene, w, h, scale, true).expect("no pulse");

    // 1. 点击脉冲落在卡片偏左内侧 (120, 150)，progress=0.25：
    //    ring_r = lerp(6, 120*1.45=174, 1-0.75^3=0.578) ≈ 103px；验证卡片内有显著增亮，卡片外严格 0 溢出！
    let mut pulse_scene = base_scene.clone();
    pulse_scene.click_pulse = Some(ClickPulseSpec {
        origin: Point::new(PhysicalPx(120.0), PhysicalPx(150.0)),
        progress: 0.25,
        color: Color::from_rgba8(120, 224, 255, 255),
        strength: 0.55,
    });
    let pulse_px = render_headless_rgba8(&pulse_scene, w, h, scale, true).expect("with pulse");

    // 卡片内部光环波前附近 (222, 150) 必须显著增亮且呈青蓝高光
    let inner_delta = sample_luma(&pulse_px, w, 222, 150) - sample_luma(&no_pulse_px, w, 222, 150);
    assert!(
        inner_delta > 12.0,
        "Click pulse must visibly illuminate inside clicked widget (inner_delta={inner_delta:.2})"
    );
    // 卡片左缘外仅 8px 处 (92, 150) 距点击点仅 28px，但必须在 shape_cov 外严格 0 像素溢出
    let outside_idx = ((150 * w + 92) * 4) as usize;
    assert_eq!(
        &pulse_px[outside_idx..outside_idx + 4],
        &no_pulse_px[outside_idx..outside_idx + 4],
        "Click pulse must NEVER bleed outside widget shape_cov"
    );

    // progress=1.0 时完整消退回原色
    let mut done_pulse_scene = base_scene.clone();
    done_pulse_scene.click_pulse = Some(ClickPulseSpec {
        origin: Point::new(PhysicalPx(120.0), PhysicalPx(150.0)),
        progress: 1.0,
        color: Color::from_rgba8(120, 224, 255, 255),
        strength: 0.55,
    });
    let done_px = render_headless_rgba8(&done_pulse_scene, w, h, scale, true).expect("done pulse");
    assert_eq!(done_px, no_pulse_px, "Completed click pulse (progress=1.0) must cleanly vanish");

    // 2. Fluent Reveal 流动光边：鼠标贴近卡片左缘 (102, 150) 时，2px 边带增亮强于同距内部且沿边衰减
    let mut edge_hover_scene = base_scene.clone();
    edge_hover_scene.cursor_pos = Some(Point::new(PhysicalPx(102.0), PhysicalPx(150.0)));
    let edge_hover_px =
        render_headless_rgba8(&edge_hover_scene, w, h, scale, true).expect("fluent edge hover");
    let near_edge_delta =
        sample_luma(&edge_hover_px, w, 100, 150) - sample_luma(&no_pulse_px, w, 100, 150);
    let inner_same_x_delta =
        sample_luma(&edge_hover_px, w, 118, 150) - sample_luma(&no_pulse_px, w, 118, 150);
    let far_edge_delta =
        sample_luma(&edge_hover_px, w, 339, 150) - sample_luma(&no_pulse_px, w, 339, 150);
    assert!(
        near_edge_delta > inner_same_x_delta + 10.0,
        "Fluent Reveal edge ribbon must shine brighter on 2px border than interior (edge={near_edge_delta:.2}, inner={inner_same_x_delta:.2})"
    );
    assert!(
        near_edge_delta > far_edge_delta + 20.0,
        "Fluent Reveal edge ribbon must focus near cursor and fade away (near={near_edge_delta:.2}, far={far_edge_delta:.2})"
    );

    // 3. 稳态 DrawCalls == 3 门禁（同时开启 click_pulse + cursor_pos + glass + text）
    let mut gpu = GpuDeviceContext::create(true).expect("WARP GPU");
    let mut atlas = GlyphTextureAtlas::create(&gpu.device).expect("Atlas");
    let mut backdrop_cache = GlassBackdropCache::new(&gpu.device).expect("backdrop cache");
    let mut transition_cache = ThemeTransitionCache::new(&gpu.device).expect("transition cache");
    let mut materials = MaterialRegistry::new(&gpu.device).expect("materials");
    let mut text_engine = DirectWriteTextEngine::new().expect("DirectWrite");
    let mut batches = CompiledFrameBatches::default();

    pulse_scene.cursor_pos = Some(Point::new(PhysicalPx(120.0), PhysicalPx(150.0)));
    pulse_scene.texts.push(TextRunPrimitive {
        layer: PaintLayer::Base,
        origin: Point::new(PhysicalPx(120.0), PhysicalPx(100.0)),
        clip,
        text: "v0.9 Liquid Pulse 3DC".to_string(),
        font_role: FontRole::UiSemibold,
        logical_font_size: LogicalPx(14.0),
        color: Color::WHITE,
        max_logical_width: None,
        ellipsis: false,
    });
    let rtv = make_rtv(&gpu.device, w, h);
    batches.compile(&pulse_scene, scale, 1, &gpu, &mut atlas, &mut text_engine);
    let _cold = execute_scene_with_transition(
        &mut gpu, &rtv, &atlas, &mut backdrop_cache, &mut transition_cache, &mut materials,
        &pulse_scene, &batches, w, h,
    ).expect("cold");
    let dc_steady = execute_scene_with_transition(
        &mut gpu, &rtv, &atlas, &mut backdrop_cache, &mut transition_cache, &mut materials,
        &pulse_scene, &batches, w, h,
    ).expect("steady");
    assert_eq!(dc_steady, 3, "v0.9 Liquid Optics + Reveal + ClickPulse must stay strictly 3 DrawCalls");
}

#[test]
fn v092_optical_params_contrast_saturation_refraction_zero_reblur_warp() {
    let (w, h) = (360u32, 240u32);
    let scale = ScaleFactor::new(1.0);
    let clip = Rect::<PhysicalPx>::from_xywh(0.0, 0.0, w as f32, h as f32);
    let card_rect = Rect::<PhysicalPx>::from_xywh(60.0, 40.0, 240.0, 160.0);

    let mut neutral = SceneBackdrop {
        base_top: Color::from_rgba8(70, 110, 150, 255),
        base_bottom: Color::from_rgba8(48, 80, 118, 255),
        orb_a: Color::from_rgba8(90, 195, 245, 210),
        orb_b: Color::from_rgba8(180, 145, 240, 190),
        orb_c: Color::from_rgba8(42, 74, 112, 240),
        blur_radius_px: 18.0,
        grain_strength: 0.0,
        window_opacity: 1.0,
        saturation_boost: 1.0,
        refraction_scale: 0.0,
        contrast_boost: 1.0,
        ..Default::default()
    };
    let mut boosted = neutral.clone();
    boosted.saturation_boost = 1.55;
    boosted.refraction_scale = 1.60;
    boosted.contrast_boost = 1.45;

    let mut s_neutral = ScenePrimitiveList {
        clear_color: Color::TRANSPARENT,
        backdrop: Some(neutral.clone()),
        ..Default::default()
    };
    s_neutral.sdf_rects.push(SdfRectPrimitive {
        layer: PaintLayer::Base,
        rect: card_rect,
        clip,
        radii: Corners::all(LogicalPx(12.0)).to_physical_clamped(scale, card_rect),
        fill_top: Color::from_rgba8(24, 34, 48, 120),
        fill_bottom: Color::from_rgba8(20, 30, 44, 128),
        glass_strength: 0.92,
        specular_rim: 0.30,
        ..Default::default()
    });
    let mut s_boosted = s_neutral.clone();
    s_boosted.backdrop = Some(boosted);

    let px_neutral = render_headless_rgba8(&s_neutral, w, h, scale, true).expect("neutral");
    let px_boosted = render_headless_rgba8(&s_boosted, w, h, scale, true).expect("boosted");
    assert_ne!(px_neutral, px_boosted, "optical_params must visibly alter rendered pixels");

    // Top specular rim at y=40 scales with refraction_scale (0.0 -> off, 1.60 -> crisp highlight)
    let rim_neutral = sample_luma(&px_neutral, w, 180, 40);
    let rim_boosted = sample_luma(&px_boosted, w, 180, 40);
    assert!(
        rim_boosted > rim_neutral + 15.0,
        "refraction_scale must scale top glass specular rim (neutral={rim_neutral:.1}, boosted={rim_boosted:.1})"
    );

    // Changing saturation/contrast/refraction must hit blur cache (0 recomputes, strictly 2 DC without text)
    let mut gpu = GpuDeviceContext::create(true).expect("WARP GPU");
    let mut atlas = GlyphTextureAtlas::create(&gpu.device).expect("Atlas");
    let mut backdrop_cache = GlassBackdropCache::new(&gpu.device).expect("backdrop cache");
    let mut text_engine = DirectWriteTextEngine::new().expect("DirectWrite");
    let mut batches = CompiledFrameBatches::default();
    let rtv = make_rtv(&gpu.device, w, h);
    batches.compile(&s_neutral, scale, 1, &gpu, &mut atlas, &mut text_engine);
    let _ = execute_passes_on_rtv(&mut gpu, &rtv, &atlas, &mut backdrop_cache, &s_neutral, &batches, w, h)
        .expect("cold");
    assert_eq!(backdrop_cache.recompute_count(), 1);
    neutral.saturation_boost = 1.65;
    neutral.contrast_boost = 1.40;
    neutral.refraction_scale = 1.80;
    s_neutral.backdrop = Some(neutral);
    let dc = execute_passes_on_rtv(&mut gpu, &rtv, &atlas, &mut backdrop_cache, &s_neutral, &batches, w, h)
        .expect("tuned optical");
    assert_eq!(backdrop_cache.recompute_count(), 1, "Live optical tuning must NOT trigger reblur");
    assert_eq!(dc, 2);
}

#[test]
fn liquid_lens_refraction_dual_fresnel_rim_and_steady_3dc_warp() {
    let (w, h) = (360u32, 200u32);
    let scale = ScaleFactor::new(1.0);
    let clip = Rect::<PhysicalPx>::from_xywh(0.0, 0.0, w as f32, h as f32);
    let pill = Rect::<PhysicalPx>::from_xywh(80.0, 68.0, 200.0, 64.0);
    let backdrop = SceneBackdrop {
        blur_radius_px: 16.0,
        grain_strength: 0.0,
        window_opacity: 1.0,
        refraction_scale: 1.4,
        ..Default::default()
    };
    let mut base = ScenePrimitiveList { clear_color: Color::TRANSPARENT, backdrop: Some(backdrop), ..Default::default() };
    base.sdf_rects.push(SdfRectPrimitive {
        layer: PaintLayer::Base, rect: pill, clip,
        radii: Corners::all(LogicalPx(999.0)).to_physical_clamped(scale, pill),
        fill_top: Color::from_rgba8(255, 255, 255, 28),
        fill_bottom: Color::from_rgba8(220, 236, 255, 12),
        glass_strength: 0.98, specular_rim: 0.94, hover_sheen: 0.90, liquid_lens: 1.0,
        ..Default::default()
    });
    let mut no_lens = base.clone();
    no_lens.sdf_rects[0].liquid_lens = 0.0;

    let px_liquid = render_headless_rgba8(&base, w, h, scale, true).expect("liquid");
    let px_frosted = render_headless_rgba8(&no_lens, w, h, scale, true).expect("frosted");
    assert_ne!(px_liquid, px_frosted, "liquid_lens must produce distinct optical lens rendering");

    // Dual-angle Fresnel specular rim: top-left shoulder & bottom-right shoulder shine brighter than interior
    let tl_rim = sample_luma(&px_liquid, w, 140, 69);
    let br_rim = sample_luma(&px_liquid, w, 220, 130);
    let center_l = sample_luma(&px_liquid, w, 180, 100);
    assert!(tl_rim > center_l + 24.0, "Top-left Fresnel arc must shine (tl={tl_rim:.1}, center={center_l:.1})");
    assert!(br_rim > center_l + 10.0, "Bottom-right Fresnel bounce must shine (br={br_rim:.1}, center={center_l:.1})");

    // Verify steady-state strictly 3 DrawCalls with liquid_lens + sharp_srv bound on t1
    base.texts.push(TextRunPrimitive {
        layer: PaintLayer::Base, origin: Point::new(PhysicalPx(120.0), PhysicalPx(90.0)), clip,
        text: "Liquid Glass".to_string(), font_role: FontRole::UiMedium,
        logical_font_size: LogicalPx(14.0), color: Color::WHITE, max_logical_width: None, ellipsis: false,
    });
    let mut gpu = GpuDeviceContext::create(true).expect("WARP");
    let mut atlas = GlyphTextureAtlas::create(&gpu.device).expect("Atlas");
    let mut bd_cache = GlassBackdropCache::new(&gpu.device).expect("bd");
    let mut tr_cache = ThemeTransitionCache::new(&gpu.device).expect("tr");
    let mut materials = MaterialRegistry::new(&gpu.device).expect("mat");
    let mut te = DirectWriteTextEngine::new().expect("DW");
    let mut batches = CompiledFrameBatches::default();
    let rtv = make_rtv(&gpu.device, w, h);
    batches.compile(&base, scale, 1, &gpu, &mut atlas, &mut te);
    let _ = execute_scene_with_transition(&mut gpu, &rtv, &atlas, &mut bd_cache, &mut tr_cache, &mut materials, &base, &batches, w, h).expect("cold");
    let dc = execute_scene_with_transition(&mut gpu, &rtv, &atlas, &mut bd_cache, &mut tr_cache, &mut materials, &base, &batches, w, h).expect("steady");
    assert_eq!(dc, 3, "Liquid lens + sharp_srv (t1) must add ZERO extra DrawCalls");
}
