use crate::*;
use prism_math::{Color, LogicalPx, Point, Rect};

#[test]
fn f12_high_frequency_churn_and_atlas_overflow_keep_glyphs_rock_solid() {
    let gpu = GpuDeviceContext::create(true).expect("Create WARP GPU");
    let mut atlas = GlyphTextureAtlas::create(&gpu.device).expect("Create 2048x2048 Atlas");
    let mut backdrop_cache = GlassBackdropCache::new(&gpu.device).expect("Create backdrop cache");
    let mut text_engine = DirectWriteTextEngine::new().expect("Create DirectWrite engine");
    let mut batches = CompiledFrameBatches::default();
    let scale = ScaleFactor::new(1.5);
    let clip = Rect::<PhysicalPx>::from_xywh(0.0, 0.0, 1860.0, 1200.0);

    let build_scene = |frame: u64| -> ScenePrimitiveList {
        let mut scene = ScenePrimitiveList {
            clear_color: Color::from_rgba8(241, 245, 249, 255),
            ..Default::default()
        };

        for i in 0..36usize {
            scene.texts.push(TextRunPrimitive {
                layer: PaintLayer::Base,
                origin: Point::new(PhysicalPx(24.0), PhysicalPx(20.0 + (i as f32) * 28.0)),
                clip,
                text: format!("Prism Static Label #{i:02} · 引擎静态基准文本锚点验证"),
                font_role: FontRole::UiRegular,
                logical_font_size: LogicalPx(13.5),
                color: Color::from_rgba8(15, 23, 42, 255),
                max_logical_width: Some(LogicalPx(520.0)),
                ellipsis: true,
            });
        }

        for h in 0..8usize {
            scene.texts.push(TextRunPrimitive {
                layer: PaintLayer::Overlay,
                origin: Point::new(PhysicalPx(1260.0), PhysicalPx(90.0 + (h as f32) * 30.0)),
                clip,
                text: format!(
                    "F12 HUD Dynamic Telemetry [Line {h}] :: Frame #{frame:06} | {:.3} ms | {:.2}%",
                    0.15 + ((frame % 97) as f32) * 0.007,
                    ((frame * 13 + h as u64) % 1000) as f32 * 0.1
                ),
                font_role: FontRole::Mono,
                logical_font_size: LogicalPx(12.0),
                color: Color::from_rgba8(226, 232, 240, 255),
                max_logical_width: Some(LogicalPx(360.0)),
                ellipsis: true,
            });
        }
        scene
    };

    let rt_w = 900u32;
    let rt_h = 320u32;
    let rt_desc = windows::Win32::Graphics::Direct3D11::D3D11_TEXTURE2D_DESC {
        Width: rt_w,
        Height: rt_h,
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
    let staging_desc = windows::Win32::Graphics::Direct3D11::D3D11_TEXTURE2D_DESC {
        Usage: windows::Win32::Graphics::Direct3D11::D3D11_USAGE_STAGING,
        BindFlags: 0,
        CPUAccessFlags: windows::Win32::Graphics::Direct3D11::D3D11_CPU_ACCESS_READ.0 as u32,
        ..rt_desc
    };
    let (rt_tex, rtv, staging_tex) = unsafe {
        let mut rt = None;
        gpu.device
            .CreateTexture2D(&rt_desc, None, Some(&mut rt))
            .unwrap();
        let rt = rt.unwrap();
        let mut rtv = None;
        gpu.device
            .CreateRenderTargetView(&rt, None, Some(&mut rtv))
            .unwrap();
        let mut st = None;
        gpu.device
            .CreateTexture2D(&staging_desc, None, Some(&mut st))
            .unwrap();
        (rt, rtv.unwrap(), st.unwrap())
    };

    let render_and_read = |gpu: &mut GpuDeviceContext,
                           atlas: &mut GlyphTextureAtlas,
                           backdrop_cache: &mut GlassBackdropCache,
                           text_engine: &mut DirectWriteTextEngine,
                           batches: &mut CompiledFrameBatches,
                           frame: u64|
     -> Vec<u8> {
        let sc = build_scene(frame);
        batches.compile(&sc, scale, frame, gpu, atlas, text_engine);
        execute_passes_on_rtv(gpu, &rtv, atlas, backdrop_cache, &sc, batches, rt_w, rt_h).unwrap();
        let mut out = vec![0u8; (rt_w * rt_h * 4) as usize];
        unsafe {
            gpu.context.CopyResource(&staging_tex, &rt_tex);
            let mut mapped =
                windows::Win32::Graphics::Direct3D11::D3D11_MAPPED_SUBRESOURCE::default();
            gpu.context
                .Map(
                    &staging_tex,
                    0,
                    windows::Win32::Graphics::Direct3D11::D3D11_MAP_READ,
                    0,
                    Some(&mut mapped),
                )
                .unwrap();
            let base = mapped.pData as *const u8;
            let pitch = mapped.RowPitch as usize;
            for y in 0..(rt_h as usize) {
                let s = core::slice::from_raw_parts(base.add(y * pitch), (rt_w as usize) * 4);
                out[y * (rt_w as usize) * 4..(y + 1) * (rt_w as usize) * 4].copy_from_slice(s);
            }
            gpu.context.Unmap(&staging_tex, 0);
        }
        out
    };

    let mut gpu = gpu;
    let pixels_f1 = render_and_read(
        &mut gpu,
        &mut atlas,
        &mut backdrop_cache,
        &mut text_engine,
        &mut batches,
        1,
    );
    let expected_base_glyphs = batches.base_glyph_count;
    assert!(expected_base_glyphs >= 500);
    assert!(batches.overlay_glyph_count >= 100);

    let occ_after_warmup = atlas.occupancy_ratio();
    for frame in 2..=1000u64 {
        let scene = build_scene(frame);
        batches.compile(&scene, scale, frame, &gpu, &mut atlas, &mut text_engine);
        assert_eq!(batches.base_glyph_count, expected_base_glyphs);
        assert!(batches.overlay_glyph_count >= 100);
        assert!(atlas.occupancy_ratio() < 0.05);
    }
    let settled_occ = atlas.occupancy_ratio();
    assert!(settled_occ >= occ_after_warmup && settled_occ < 0.05);

    let dummy_tile = std::sync::Arc::<[u8]>::from(vec![128u8; 256 * 256 * 4]);
    let mut reset_count = 0u32;
    let mut prev_occ = atlas.occupancy_ratio();
    for burst in 0..70u64 {
        let mut scene = build_scene(1000 + burst);
        scene.bitmaps.push(RasterBitmapPrimitive {
            layer: PaintLayer::Overlay,
            cache_key: sanitize_bitmap_atlas_key(0x5000_0000 + burst),
            dst_rect: Rect::<PhysicalPx>::from_xywh(1400.0, 600.0, 64.0, 64.0),
            clip,
            color_pm: [1.0; 4],
            corner_radius_px: 0.0,
            fit: ImageFit::Fill,
            source: BitmapSourceData::RawRgba8 {
                width_px: 256,
                height_px: 256,
                pixels: dummy_tile.clone(),
                sampling_mode: AtlasSamplingMode::PremultipliedRgba,
            },
        });
        batches.compile(
            &scene,
            scale,
            1000 + burst,
            &gpu,
            &mut atlas,
            &mut text_engine,
        );
        let occ = atlas.occupancy_ratio();
        if occ < prev_occ {
            reset_count += 1;
            execute_passes_on_rtv(
                &mut gpu,
                &rtv,
                &atlas,
                &mut backdrop_cache,
                &scene,
                &batches,
                rt_w,
                rt_h,
            )
            .unwrap();
        }
        prev_occ = occ;
    }

    assert!(reset_count >= 1);

    let pixels_after = render_and_read(
        &mut gpu,
        &mut atlas,
        &mut backdrop_cache,
        &mut text_engine,
        &mut batches,
        1100,
    );
    let mut major_diff_px = 0usize;
    let mut max_channel_delta = 0u8;
    let mut first_diff = None;
    for p in 0..((rt_w * rt_h) as usize) {
        let a = &pixels_f1[p * 4..p * 4 + 4];
        let b = &pixels_after[p * 4..p * 4 + 4];
        let d = (0..4).map(|c| a[c].abs_diff(b[c])).max().unwrap_or(0);
        if d > max_channel_delta {
            max_channel_delta = d;
        }
        if d > 2 {
            major_diff_px += 1;
            if first_diff.is_none() {
                first_diff = Some((
                    p as u32 % rt_w,
                    p as u32 / rt_w,
                    [a[0], a[1], a[2], a[3]],
                    [b[0], b[1], b[2], b[3]],
                ));
            }
        }
    }
    assert_eq!(
        major_diff_px, 0,
        "Static Base UI text corrupted at {major_diff_px} pixels (max_delta={max_channel_delta}) after {reset_count} atlas resets! First diff: {first_diff:?}"
    );
}

#[test]
fn stage1_end_to_end_batcher_draw_calls_and_atlas_sla() {
    let mut gpu = GpuDeviceContext::create(true).expect("Create WARP GPU");
    let mut atlas = GlyphTextureAtlas::create(&gpu.device).expect("Create Atlas");
    let mut backdrop_cache = GlassBackdropCache::new(&gpu.device).expect("Create backdrop cache");
    let mut text_engine = DirectWriteTextEngine::new().expect("Create DirectWrite");
    let mut batches = CompiledFrameBatches::default();
    let scale = ScaleFactor::new(1.25);
    let clip = Rect::<PhysicalPx>::from_xywh(0.0, 0.0, 800.0, 600.0);

    let mut bmp_bytes = Vec::with_capacity(70);
    bmp_bytes.extend_from_slice(b"BM");
    bmp_bytes.extend_from_slice(&(70u32).to_le_bytes());
    bmp_bytes.extend_from_slice(&0u32.to_le_bytes());
    bmp_bytes.extend_from_slice(&(54u32).to_le_bytes());
    bmp_bytes.extend_from_slice(&(40u32).to_le_bytes());
    bmp_bytes.extend_from_slice(&(2i32).to_le_bytes());
    bmp_bytes.extend_from_slice(&(-2i32).to_le_bytes());
    bmp_bytes.extend_from_slice(&(1u16).to_le_bytes());
    bmp_bytes.extend_from_slice(&(32u16).to_le_bytes());
    bmp_bytes.extend_from_slice(&0u32.to_le_bytes());
    bmp_bytes.extend_from_slice(&(16u32).to_le_bytes());
    bmp_bytes.extend_from_slice(&2835i32.to_le_bytes());
    bmp_bytes.extend_from_slice(&2835i32.to_le_bytes());
    bmp_bytes.extend_from_slice(&0u32.to_le_bytes());
    bmp_bytes.extend_from_slice(&0u32.to_le_bytes());
    for _ in 0..4 {
        bmp_bytes.extend_from_slice(&[199, 132, 2, 255]);
    }

    let svg_xml = r##"<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9" fill="#0284C7"/><path d="M8 12l3 3 5-6" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round"/></svg>"##;
    let svg_spec = SvgRasterSpec {
        target_width_px: 32,
        target_height_px: 32,
        tint_rgba: None,
    };

    let mut scene = ScenePrimitiveList {
        clear_color: Color::WHITE,
        ..Default::default()
    };
    scene.sdf_rects.push(SdfRectPrimitive {
        layer: PaintLayer::Base,
        rect: Rect::<PhysicalPx>::from_xywh(10.0, 10.0, 400.0, 200.0),
        clip,
        radii: prism_math::Corners::<PhysicalPx>::ZERO,
        fill_top: Color::WHITE,
        fill_bottom: Color::WHITE,
        border_color: Color::from_rgba8(203, 213, 225, 255),
        border_width: PhysicalPx(1.0),
        ..Default::default()
    });
    scene.texts.push(TextRunPrimitive {
        layer: PaintLayer::Base,
        origin: Point::new(PhysicalPx(24.0), PhysicalPx(28.0)),
        clip,
        text: "Prism Stage 1 彩色混排 🚀 ✨ 🎨 ⚡".to_string(),
        font_role: FontRole::UiSemibold,
        logical_font_size: LogicalPx(15.0),
        color: Color::from_rgba8(15, 23, 42, 255),
        max_logical_width: Some(LogicalPx(360.0)),
        ellipsis: false,
    });
    scene.bitmaps.push(RasterBitmapPrimitive {
        layer: PaintLayer::Base,
        cache_key: compute_image_atlas_key(&bmp_bytes, Some((24, 24))),
        dst_rect: Rect::<PhysicalPx>::from_xywh(24.0, 72.0, 24.0, 24.0),
        clip,
        color_pm: [1.0; 4],
        corner_radius_px: 0.0,
        fit: ImageFit::Fill,
        source: BitmapSourceData::EncodedBytes {
            bytes: bmp_bytes.into(),
            target_size_px: Some((24, 24)),
        },
    });
    scene.bitmaps.push(RasterBitmapPrimitive {
        layer: PaintLayer::Base,
        cache_key: compute_svg_atlas_key(svg_xml, &svg_spec),
        dst_rect: Rect::<PhysicalPx>::from_xywh(60.0, 68.0, 32.0, 32.0),
        clip,
        color_pm: [1.0; 4],
        corner_radius_px: 0.0,
        fit: ImageFit::Fill,
        source: BitmapSourceData::InlineSvg {
            svg_xml: svg_xml.into(),
            spec: svg_spec,
        },
    });

    let rt_desc = windows::Win32::Graphics::Direct3D11::D3D11_TEXTURE2D_DESC {
        Width: 800,
        Height: 600,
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

    batches.compile(&scene, scale, 1, &gpu, &mut atlas, &mut text_engine);
    let dc_base = execute_passes_on_rtv(
        &mut gpu,
        &rtv,
        &atlas,
        &mut backdrop_cache,
        &scene,
        &batches,
        800,
        600,
    )
    .unwrap();
    assert_eq!(dc_base, 2);
    assert!(atlas.occupancy_ratio() < 0.05);
    assert!(batches
        .all_glyphs
        .iter()
        .any(|g| (g.params[0] - 2.0).abs() < 0.01));

    scene.sdf_rects.push(SdfRectPrimitive {
        layer: PaintLayer::Overlay,
        ..scene.sdf_rects[0]
    });
    scene.texts.push(TextRunPrimitive {
        layer: PaintLayer::Overlay,
        origin: Point::new(PhysicalPx(420.0), PhysicalPx(28.0)),
        clip,
        text: "F12 HUD Overlay".to_string(),
        font_role: FontRole::Mono,
        logical_font_size: LogicalPx(12.0),
        color: Color::WHITE,
        max_logical_width: None,
        ellipsis: false,
    });
    batches.compile(&scene, scale, 2, &gpu, &mut atlas, &mut text_engine);
    let dc_overlay = execute_passes_on_rtv(
        &mut gpu,
        &rtv,
        &atlas,
        &mut backdrop_cache,
        &scene,
        &batches,
        800,
        600,
    )
    .unwrap();
    assert_eq!(dc_overlay, 4);
}

#[test]
fn dcomp_swapchain_resize_storm_and_warp_toggle_zero_spurious_device_rebuilds() {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassExW, WNDCLASSEXW,
        WS_EX_NOREDIRECTIONBITMAP, WS_POPUP,
    };

    unsafe extern "system" fn test_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wp: WPARAM,
        lp: LPARAM,
    ) -> LRESULT {
        DefWindowProcW(hwnd, msg, wp, lp)
    }

    unsafe {
        let hinst = GetModuleHandleW(None).expect("GetModuleHandleW");
        let cls: Vec<u16> = "PrismSwapChainResizeStormTest\0".encode_utf16().collect();
        let wc = WNDCLASSEXW {
            cbSize: core::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(test_wnd_proc),
            hInstance: hinst.into(),
            lpszClassName: PCWSTR(cls.as_ptr()),
            ..Default::default()
        };
        let _ = RegisterClassExW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP,
            PCWSTR(cls.as_ptr()),
            PCWSTR(cls.as_ptr()),
            WS_POPUP,
            50,
            50,
            1860,
            1200,
            None,
            None,
            Some(hinst.into()),
            None,
        )
        .expect("CreateWindowExW");

        let init_sz = Size::new(PhysicalPx(1860.0), PhysicalPx(1200.0));
        let mut renderer =
            D3d11Renderer::new(hwnd.0 as isize, init_sz).expect("D3d11Renderer::new");
        let scale = ScaleFactor::new(1.5);

        let mut scene = ScenePrimitiveList {
            clear_color: Color::from_rgba8(241, 245, 249, 255),
            ..Default::default()
        };
        scene.sdf_rects.push(SdfRectPrimitive {
            layer: PaintLayer::Base,
            rect: Rect::<PhysicalPx>::from_xywh(0.0, 0.0, 1860.0, 1200.0),
            clip: Rect::<PhysicalPx>::from_xywh(0.0, 0.0, 2400.0, 1600.0),
            fill_top: Color::WHITE,
            fill_bottom: Color::WHITE,
            border_color: Color::BLACK,
            border_width: PhysicalPx(1.0),
            ..Default::default()
        });

        renderer
            .render_scene(&scene, init_sz, scale, false)
            .expect("initial render");

        for step in 0..250u32 {
            let (w, h) = if step == 0 {
                (1933.0, 1405.0)
            } else if step % 25 == 0 {
                (0.0, 0.0)
            } else {
                (
                    960.0 + (step * 7 % 1100) as f32,
                    620.0 + (step * 5 % 820) as f32,
                )
            };
            let sz = Size::new(PhysicalPx(w), PhysicalPx(h));
            renderer.resize(sz).expect("resize must succeed cleanly");
            renderer
                .render_scene(&scene, sz, scale, false)
                .expect("render after resize");
        }

        assert_eq!(renderer.telemetry().device_recovery_count, 0);

        for _ in 0..6 {
            renderer.toggle_warp_backend().expect("toggle warp");
            renderer
                .render_scene(&scene, init_sz, scale, false)
                .expect("render after backend toggle");
            renderer.trigger_simulated_device_removed();
            renderer
                .render_scene(&scene, init_sz, scale, false)
                .expect("render after device loss recovery");
        }
        assert_eq!(renderer.telemetry().device_recovery_count, 6);

        let _ = DestroyWindow(hwnd);
    }
}

#[test]
fn bitmap_corner_radius_sdf_clip_and_image_fit_gpu_pixels() {
    // 构造 90x30 (3:1) 左红 / 中绿 / 右蓝 纯色测试图
    let (src_w, src_h) = (90u32, 30u32);
    let mut raw = Vec::with_capacity((src_w * src_h * 4) as usize);
    for _y in 0..src_h {
        for x in 0..src_w {
            let px = if x < 30 {
                [240u8, 40, 40, 255]
            } else if x < 60 {
                [30u8, 210, 90, 255]
            } else {
                [40u8, 120, 245, 255]
            };
            raw.extend_from_slice(&px);
        }
    }
    let raw_arc: std::sync::Arc<[u8]> = raw.into();
    let clip = Rect::<PhysicalPx>::from_xywh(0.0, 0.0, 220.0, 100.0);

    let mut scene = ScenePrimitiveList {
        clear_color: Color::from_rgba8(10, 12, 18, 255),
        ..Default::default()
    };
    // 左侧 (10,10,80,80): Cover + 正圆裁切 (corner_radius = 40)
    scene.bitmaps.push(RasterBitmapPrimitive {
        layer: PaintLayer::Base,
        cache_key: sanitize_bitmap_atlas_key(0x7001_0001),
        dst_rect: Rect::<PhysicalPx>::from_xywh(10.0, 10.0, 80.0, 80.0),
        clip,
        color_pm: [1.0; 4],
        corner_radius_px: 40.0,
        fit: ImageFit::Cover,
        source: BitmapSourceData::RawRgba8 {
            width_px: src_w,
            height_px: src_h,
            pixels: raw_arc.clone(),
            sampling_mode: AtlasSamplingMode::StraightRgba,
        },
    });
    // 右侧 (110,10,90,80): Contain + 圆角 6px -> 90x30 居中于 y=35..65，上方 y=15 为底色
    scene.bitmaps.push(RasterBitmapPrimitive {
        layer: PaintLayer::Base,
        cache_key: sanitize_bitmap_atlas_key(0x7001_0001),
        dst_rect: Rect::<PhysicalPx>::from_xywh(110.0, 10.0, 90.0, 80.0),
        clip,
        color_pm: [1.0; 4],
        corner_radius_px: 6.0,
        fit: ImageFit::Contain,
        source: BitmapSourceData::RawRgba8 {
            width_px: src_w,
            height_px: src_h,
            pixels: raw_arc,
            sampling_mode: AtlasSamplingMode::StraightRgba,
        },
    });

    let rgba = render_headless_rgba8(&scene, 220, 100, ScaleFactor::new(1.0), true)
        .expect("render rounded & fitted bitmaps");
    let px = |x: u32, y: u32| -> [u8; 4] {
        let i = ((y * 220 + x) * 4) as usize;
        [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
    };

    // 1. 正圆 Cover：圆心 (50, 50) 必须是居中裁切后的绿色；左上角 (12, 12) 在圆外，必须是深色底色
    let circle_center = px(50, 50);
    let circle_corner = px(12, 12);
    assert!(
        circle_center[1] > 180 && circle_center[0] < 60,
        "Cover circle center must be green, got {circle_center:?}"
    );
    assert!(
        circle_corner[0] < 25 && circle_corner[1] < 25 && circle_corner[2] < 35,
        "Circle corner must be clipped to background, got {circle_corner:?}"
    );

    // 2. Contain：上方留白 (155, 18) 保持底色；居中条带左 (125, 50) 为红、中 (155, 50) 为绿、右 (185, 50) 为蓝
    let top_pad = px(155, 18);
    let con_left = px(125, 50);
    let con_mid = px(155, 50);
    let con_right = px(185, 50);
    assert!(top_pad[1] < 30, "Contain top letterbox must stay background, got {top_pad:?}");
    assert!(con_left[0] > 200 && con_left[1] < 70, "Contain left must be red, got {con_left:?}");
    assert!(con_mid[1] > 180 && con_mid[0] < 60, "Contain mid must be green, got {con_mid:?}");
    assert!(con_right[2] > 200 && con_right[0] < 70, "Contain right must be blue, got {con_right:?}");
}
