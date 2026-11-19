//! `text_engine` 与离线 DXBC / RichTextSpan / 字体回退链单元测试

use super::color_glyph::{decode_png_to_premul_rgba8, scale_and_crop_premul_glyph};
use super::font_fallback::{
    enumerate_first_system_font, resolve_font_with_safe_fallback, UNIVERSAL_LATIN_FALLBACKS,
};
use super::*;
use crate::batcher::{
    CompiledFrameBatches, PaintLayer, RichTextRunPrimitive, ScenePrimitiveList,
};
use crate::device::{
    GlyphInstanceGpu, GpuDeviceContext, SceneGlobalsCpu, GLYPH_PS_DXBC, GLYPH_VS_DXBC,
    SDF_PS_DXBC, SDF_VS_DXBC,
};
use crate::execute_passes_on_rtv;
use crate::stage1_contract::{AtlasSamplingMode, GLYPH_ATLAS_NAMESPACE_BIT};
use prism_math::{Color, LogicalPx, PhysicalPx, Point, Rect, ScaleFactor};
use windows::Win32::Graphics::Direct3D::D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteFontCollection, DWRITE_FACTORY_TYPE_SHARED,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

#[test]
fn per_glyph_10k_mixed_cjk_latin_emoji_atlas_occupancy_under_5_percent() {
    let gpu = GpuDeviceContext::create(true).expect("WARP GPU context");
    let mut atlas = GlyphTextureAtlas::create(&gpu.device).expect("2048x2048 Atlas");
    let mut engine = DirectWriteTextEngine::new().expect("DirectWriteTextEngine");
    let scale = ScaleFactor::new(1.25);

    let cjk_corpus = [
        "Prism-Desk 零妥协原生 Direct3D 11 渲染内核：逐字形紧凑纹理图集缓存与亚毫秒级合批架构。",
        "彻底告别整行空白像素浪费，十万行长日志滚动与高频遥测面板刷新保持恒定低显存占用。",
        "支持中日英字体栈自动择优回退、线性光强空间预乘混合、圆角裁剪遮罩与设备丢失百毫秒自愈。",
        "春江潮水连海平，海上明月共潮生。滟滟随波千万里，何处春江无月明。江流宛转绕芳甸，月照花林皆似霰。",
        "空里流霜不觉飞，汀上白沙看不见。江天一色无纤尘，皎皎空中孤月轮。江畔何人初见月，江月何年初照人。",
        "编译管线状态正常：顶点布局对齐、常量缓冲映射、离屏纹理回读与着色器三态采样全部验证通过。",
    ];
    let emoji_samples = [
        "Status 🚀 Ready ✨ | Palette 🎨 | Hot 🔥 | Pass ✅ | Alert ⚡ | Build 🛠️ | Metrics 📊 | Celebrate 🎉😀💡",
        "Emoji Mix: 🌟 💎 🎯 🔔 🚀 ✨ 🔥 ✅ ⚡ 🎉",
    ];

    let mut total_chars = 0usize;
    let mut total_glyphs = 0usize;
    let mut color_layer_glyphs = 0usize;

    let mut line_idx = 0usize;
    while total_chars < 11_500 {
        let line = match line_idx % 3 {
            0 => format!(
                "[INFO 2026-11-18T22:45:{:02}.{:03}Z] worker={} batch={} :: {}",
                line_idx % 60,
                (line_idx * 37) % 1000,
                line_idx % 16,
                line_idx,
                cjk_corpus[line_idx % cjk_corpus.len()]
            ),
            1 => format!(
                "[TRACE #{line_idx:05}] D3D11 DrawInstanced=2 | Frame={:.2}ms | VRAM={:.1}MB | {}",
                0.18 + ((line_idx % 83) as f32) * 0.013,
                12.4 + ((line_idx % 40) as f32) * 0.2,
                emoji_samples[line_idx % emoji_samples.len()]
            ),
            _ => format!(
                "Section {:03} · {} // Reference Key 0x{:08X}",
                line_idx,
                cjk_corpus[(line_idx + 2) % cjk_corpus.len()],
                (line_idx as u32).wrapping_mul(0x9E37_79B9)
            ),
        };

        let role = match line_idx % 3 {
            0 => FontRole::UiRegular,
            1 => FontRole::Mono,
            _ => FontRole::UiSemibold,
        };

        total_chars += line.chars().count();
        let glyphs = engine
            .shape_and_cache_glyphs(
                &gpu.context,
                &mut atlas,
                (line_idx as u64) + 1,
                &line,
                role,
                LogicalPx(13.0),
                scale,
                Point::new(PhysicalPx(16.0), PhysicalPx(20.0 + (line_idx as f32) * 22.0)),
                Some(LogicalPx(1400.0)),
                false,
            )
            .expect("shape_and_cache_glyphs");

        for g in &glyphs {
            assert_ne!(g.cache_key.to_atlas_key() & GLYPH_ATLAS_NAMESPACE_BIT, 0);
            assert!(g.dst_ltrb[2] > g.dst_ltrb[0] && g.dst_ltrb[3] > g.dst_ltrb[1]);
            assert!(
                g.uv_ltrb[0] >= 0.0
                    && g.uv_ltrb[1] >= 0.0
                    && g.uv_ltrb[2] <= 1.0
                    && g.uv_ltrb[3] <= 1.0
            );
            if g.color_override_pm.is_some()
                || g.sampling_mode == AtlasSamplingMode::PremultipliedRgba
            {
                color_layer_glyphs += 1;
            }
        }

        total_glyphs += glyphs.len();
        line_idx += 1;
    }

    let occ = atlas.occupancy_ratio();
    assert!(total_chars >= 10_000, "Must test >= 10,000 characters");
    assert!(total_glyphs > 9_000, "Must emit positioned glyphs for 10k+ text");
    if !engine.emoji_family.is_empty() {
        assert!(
            color_layer_glyphs > 0,
            "Segoe UI Emoji is installed ({}), must emit multi-layer color glyphs!",
            engine.emoji_family
        );
    }
    assert!(
        occ < 0.05,
        "10k+ characters Atlas occupancy must be < 5.0%, got {:.3}% (entries={})",
        occ * 100.0,
        atlas.entry_count()
    );
}

#[test]
fn dynamic_telemetry_1000_frames_zero_new_atlas_allocations_after_warmup() {
    let gpu = GpuDeviceContext::create(true).expect("WARP GPU context");
    let mut atlas = GlyphTextureAtlas::create(&gpu.device).expect("2048x2048 Atlas");
    let mut engine = DirectWriteTextEngine::new().expect("DirectWriteTextEngine");
    let scale = ScaleFactor::new(1.5);
    let mut scratch = Vec::with_capacity(128);

    let warmup_line = "Frame: 0.12 ms | FPS: 144 | P99: 3.56 ms | Calls: 789";
    engine
        .shape_and_cache_glyphs_into(
            &gpu.context,
            &mut atlas,
            1,
            warmup_line,
            FontRole::Mono,
            LogicalPx(12.0),
            scale,
            Point::new(PhysicalPx(24.0), PhysicalPx(24.0)),
            None,
            false,
            &mut scratch,
        )
        .expect("Warmup telemetry frame");

    let warmup_entries = atlas.entry_count();
    let warmup_occ = atlas.occupancy_ratio();
    assert!(warmup_entries > 0);

    for step in 1..1000u32 {
        scratch.clear();
        let ms = ((step % 999) + 1) as f32 * 0.01;
        let fps = 60 + (step * 7) % 181;
        let p99 = ms * 1.37;
        let calls = (step * 13) % 10_000;
        let dynamic_line =
            format!("Frame: {ms:.2} ms | FPS: {fps} | P99: {p99:.2} ms | Calls: {calls}");

        engine
            .shape_and_cache_glyphs_into(
                &gpu.context,
                &mut atlas,
                (step as u64) + 1,
                &dynamic_line,
                FontRole::Mono,
                LogicalPx(12.0),
                scale,
                Point::new(PhysicalPx(24.0), PhysicalPx(24.0)),
                None,
                false,
                &mut scratch,
            )
            .expect("Dynamic telemetry frame");

        assert!(!scratch.is_empty());
    }

    assert_eq!(atlas.entry_count().saturating_sub(warmup_entries), 0);
    assert!((atlas.occupancy_ratio() - warmup_occ).abs() < f32::EPSILON);
}

#[test]
fn embedded_dxbc_shaders_magic_alignment_and_premul_no_dark_halo() {
    for (name, bytes) in [
        ("sdf_vs.cso", SDF_VS_DXBC),
        ("sdf_ps.cso", SDF_PS_DXBC),
        ("glyph_vs.cso", GLYPH_VS_DXBC),
        ("glyph_ps.cso", GLYPH_PS_DXBC),
    ] {
        assert!(
            bytes.len() >= 32,
            "Embedded DXBC {name} too short: {} bytes",
            bytes.len()
        );
        assert_eq!(
            &bytes[..4],
            b"DXBC",
            "Embedded shader {name} missing DXBC magic header"
        );
        assert!(
            bytes.len().is_multiple_of(4),
            "Embedded DXBC {name} length {} must be 4-byte aligned",
            bytes.len()
        );
    }

    // 离屏 WARP 实测离线 DXBC 管线加载 + Mode 2 PremultipliedRgba 半透明白叠白底绝不发黑
    let mut gpu = GpuDeviceContext::create(true).expect("WARP GPU context");
    let mut atlas = GlyphTextureAtlas::create(&gpu.device).expect("Atlas");

    let premul_half_white = [128u8; 4 * 4 * 4];
    let entry_pm = atlas
        .insert_rgba8(&gpu.context, 0x1234, 4, 4, &premul_half_white, true, 1)
        .expect("Insert premul quad");

    let mid_u = (entry_pm.uv_ltrb[0] + entry_pm.uv_ltrb[2]) * 0.5;
    let mid_v = (entry_pm.uv_ltrb[1] + entry_pm.uv_ltrb[3]) * 0.5;

    let (rt_w, rt_h) = (16u32, 16u32);
    let rt_desc = D3D11_TEXTURE2D_DESC {
        Width: rt_w,
        Height: rt_h,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let st_desc = D3D11_TEXTURE2D_DESC {
        Usage: D3D11_USAGE_STAGING,
        BindFlags: 0,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        ..rt_desc
    };

    let (rt, rtv, staging) = unsafe {
        let mut rt = None;
        gpu.device.CreateTexture2D(&rt_desc, None, Some(&mut rt)).unwrap();
        let rt = rt.unwrap();
        let mut rtv = None;
        gpu.device.CreateRenderTargetView(&rt, None, Some(&mut rtv)).unwrap();
        let mut st = None;
        gpu.device.CreateTexture2D(&st_desc, None, Some(&mut st)).unwrap();
        (rt, rtv.unwrap(), st.unwrap())
    };

    let globals = SceneGlobalsCpu {
        viewport_size: [rt_w as f32, rt_h as f32],
        window_corner_radius: 0.0,
        enable_srgb_manual_encode: 1.0,
        punch_hole_ltrb: [0.0; 4],
        punch_hole_params: [0.0; 4],
        cursor_params: [0.0; 4],
    };
    gpu.upload_globals(&globals).unwrap();

    let inst = GlyphInstanceGpu {
        dst_ltrb: [0.0, 0.0, 16.0, 16.0],
        uv_ltrb: [mid_u, mid_v, mid_u, mid_v],
        clip_ltrb: [0.0, 0.0, 16.0, 16.0],
        color_pm: [1.0, 1.0, 1.0, 1.0],
        params: [AtlasSamplingMode::PremultipliedRgba.as_shader_param(), 0.0, 0.0, 0.0],
    };
    gpu.upload_glyph_instances(&[inst]).unwrap();

    unsafe {
        let ctx = &gpu.context;
        ctx.ClearRenderTargetView(&rtv, &[1.0, 1.0, 1.0, 1.0]);
        ctx.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
        ctx.OMSetBlendState(&gpu.blend_premul, None, 0xFFFF_FFFF);
        ctx.RSSetState(&gpu.rasterizer_state);
        ctx.RSSetViewports(Some(&[D3D11_VIEWPORT {
            TopLeftX: 0.0,
            TopLeftY: 0.0,
            Width: rt_w as f32,
            Height: rt_h as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        }]));
        ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
        ctx.VSSetConstantBuffers(0, Some(&[Some(gpu.globals_cb.clone())]));
        ctx.PSSetConstantBuffers(0, Some(&[Some(gpu.globals_cb.clone())]));
        ctx.IASetInputLayout(&gpu.glyph_layout);
        let buffers = [Some(gpu.quad_vb.clone()), Some(gpu.glyph_instance_vb.clone())];
        let strides = [
            core::mem::size_of::<[f32; 2]>() as u32,
            core::mem::size_of::<GlyphInstanceGpu>() as u32,
        ];
        let offsets = [0u32, 0u32];
        ctx.IASetVertexBuffers(0, 2, Some(buffers.as_ptr()), Some(strides.as_ptr()), Some(offsets.as_ptr()));
        ctx.VSSetShader(&gpu.glyph_vs, None);
        ctx.PSSetShader(&gpu.glyph_ps, None);
        ctx.PSSetShaderResources(0, Some(&[Some(atlas.srv.clone())]));
        ctx.PSSetSamplers(0, Some(&[Some(gpu.linear_sampler.clone())]));
        ctx.DrawInstanced(4, 1, 0, 0);

        let null_srvs: [Option<ID3D11ShaderResourceView>; 1] = [None];
        ctx.PSSetShaderResources(0, Some(&null_srvs));
        ctx.OMSetRenderTargets(None, None);

        ctx.CopyResource(&staging, &rt);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        ctx.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).unwrap();
        let px = core::slice::from_raw_parts(mapped.pData as *const u8, 4);
        let (b, g, r, a) = (px[0], px[1], px[2], px[3]);
        ctx.Unmap(&staging, 0);

        assert!(
            r >= 254 && g >= 254 && b >= 254 && a == 255,
            "PremultipliedRgba 50% white over white RT darkened to RGBA=({r},{g},{b},{a})!"
        );
    }
}

#[test]
fn ellipsis_inline_object_atlas_reset_and_png_premul_invariants() {
    let gpu = GpuDeviceContext::create(true).expect("WARP GPU context");
    let mut atlas = GlyphTextureAtlas::create(&gpu.device).expect("Atlas");
    let mut engine = DirectWriteTextEngine::new().expect("DirectWriteTextEngine");
    let scale = ScaleFactor::new(1.5);
    let origin = Point::new(PhysicalPx(12.0), PhysicalPx(16.0));
    let sample = "Prism Ellipsis Trimming & Atlas Recovery Verification — 超长文本截断与图集重装恢复测试 🚀";

    let full_glyphs = engine
        .shape_and_cache_glyphs(
            &gpu.context,
            &mut atlas,
            1,
            sample,
            FontRole::UiRegular,
            LogicalPx(13.5),
            scale,
            origin,
            None,
            false,
        )
        .expect("Full glyphs");

    let trimmed_glyphs = engine
        .shape_and_cache_glyphs(
            &gpu.context,
            &mut atlas,
            2,
            sample,
            FontRole::UiRegular,
            LogicalPx(13.5),
            scale,
            origin,
            Some(LogicalPx(96.0)),
            true,
        )
        .expect("Trimmed glyphs with ellipsis");

    assert!(!trimmed_glyphs.is_empty() && trimmed_glyphs.len() < full_glyphs.len());

    atlas.clear_all_gpu(&gpu.context);
    assert_eq!(atlas.entry_count(), 0);
    let recovered_glyphs = engine
        .shape_and_cache_glyphs(
            &gpu.context,
            &mut atlas,
            3,
            sample,
            FontRole::UiRegular,
            LogicalPx(13.5),
            scale,
            origin,
            None,
            false,
        )
        .expect("Recovered glyphs after clear_all_gpu");

    assert_eq!(recovered_glyphs.len(), full_glyphs.len());
    for (a, b) in full_glyphs.iter().zip(recovered_glyphs.iter()) {
        assert_eq!(a.dst_ltrb, b.dst_ltrb);
        assert_eq!(a.sampling_mode, b.sampling_mode);
    }

    let mut raw_png = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut raw_png, 4, 4);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().unwrap();
        let mut straight_px = [0u8; 4 * 4 * 4];
        for i in 0..16 {
            straight_px[i * 4] = 240;
            straight_px[i * 4 + 1] = 120;
            straight_px[i * 4 + 2] = 60;
            straight_px[i * 4 + 3] = if i % 4 == 0 { 0 } else { 128 };
        }
        writer.write_image_data(&straight_px).unwrap();
    }
    let (pw, ph, pm_rgba) = decode_png_to_premul_rgba8(&raw_png).expect("Decode PNG");
    let (_ox, _oy, cw, ch, cropped) = scale_and_crop_premul_glyph(&pm_rgba, pw, ph, -2.0, -4.0, 1.5);
    assert!(cw > 0 && ch > 0);
    for px in cropped.as_chunks::<4>().0 {
        assert!(px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3]);
    }
}

#[test]
fn rich_text_span_styles_color_override_emoji_and_warp_zero_extra_drawcall() {
    let mut gpu = GpuDeviceContext::create(true).expect("WARP GPU context");
    let mut atlas = GlyphTextureAtlas::create(&gpu.device).expect("Atlas");
    let mut engine = DirectWriteTextEngine::new().expect("DirectWriteTextEngine");
    let scale = ScaleFactor::new(1.5);

    let accent_red = Color::from_rgba8(220, 38, 38, 255);
    let code_blue = Color::from_rgba8(2, 132, 199, 255);
    let base_ink = Color::from_rgba8(15, 23, 42, 255);

    let spans = vec![
        RichTextSpan {
            text: "Plain ".to_string(),
            style: TextSpanStyle::default(),
        },
        RichTextSpan {
            text: "BoldRed ".to_string(),
            style: TextSpanStyle {
                bold: true,
                italic: false,
                mono: false,
                color: Some(accent_red),
            },
        },
        RichTextSpan {
            text: "Italic ".to_string(),
            style: TextSpanStyle {
                bold: false,
                italic: true,
                mono: false,
                color: None,
            },
        },
        RichTextSpan {
            text: "code_fn()".to_string(),
            style: TextSpanStyle {
                bold: false,
                italic: false,
                mono: true,
                color: Some(code_blue),
            },
        },
        RichTextSpan {
            text: " 中文混排 🚀".to_string(),
            style: TextSpanStyle::default(),
        },
    ];

    let measured = engine.measure_rich_text(
        &spans,
        FontRole::UiRegular,
        LogicalPx(15.0),
        scale,
        Some(LogicalPx(600.0)),
    );
    assert!(measured.width.0 > 120.0 && measured.height.0 > 14.0);

    let mut glyphs = Vec::new();
    engine
        .shape_and_cache_rich_glyphs_into(
            &gpu.context,
            &mut atlas,
            1,
            &spans,
            FontRole::UiRegular,
            LogicalPx(15.0),
            base_ink,
            scale,
            Point::new(PhysicalPx(16.0), PhysicalPx(24.0)),
            Some(LogicalPx(600.0)),
            false,
            &mut glyphs,
        )
        .expect("shape_and_cache_rich_glyphs_into");

    assert!(glyphs.len() >= 25, "RichTextSpan must emit glyphs for all runs");

    let red_pm = accent_red.to_premultiplied_linear_array();
    let blue_pm = code_blue.to_premultiplied_linear_array();
    let has_red = glyphs.iter().any(|g| {
        g.sampling_mode == AtlasSamplingMode::GrayscaleMask
            && g.color_override_pm
                .map(|c| (c[0] - red_pm[0]).abs() < 1e-3 && (c[2] - red_pm[2]).abs() < 1e-3)
                .unwrap_or(false)
    });
    let has_blue = glyphs.iter().any(|g| {
        g.sampling_mode == AtlasSamplingMode::GrayscaleMask
            && g.color_override_pm
                .map(|c| (c[0] - blue_pm[0]).abs() < 1e-3 && (c[2] - blue_pm[2]).abs() < 1e-3)
                .unwrap_or(false)
    });
    let has_base_none = glyphs
        .iter()
        .any(|g| g.sampling_mode == AtlasSamplingMode::GrayscaleMask && g.color_override_pm.is_none());
    assert!(has_red, "BoldRed span must propagate red color_override_pm");
    assert!(has_blue, "Mono code span must propagate blue color_override_pm");
    assert!(has_base_none, "Uncolored spans must preserve base color path");

    // 通过 ScenePrimitiveList.rich_texts + CompiledFrameBatches 在 WARP 上渲染，验证 0 额外 DrawCall + 真实着色彩色像素
    let (rt_w, rt_h) = (640u32, 96u32);
    let mut scene = ScenePrimitiveList {
        clear_color: Color::WHITE,
        ..Default::default()
    };
    scene.rich_texts.push(RichTextRunPrimitive {
        layer: PaintLayer::Base,
        origin: Point::new(PhysicalPx(16.0), PhysicalPx(20.0)),
        clip: Rect::<PhysicalPx>::from_xywh(0.0, 0.0, rt_w as f32, rt_h as f32),
        spans,
        base_font_role: FontRole::UiRegular,
        logical_font_size: LogicalPx(18.0),
        base_color: base_ink,
        max_logical_width: Some(LogicalPx(560.0)),
        ellipsis: false,
    });

    let mut batches = CompiledFrameBatches::default();
    batches.compile(&scene, scale, 2, &gpu, &mut atlas, &mut engine);
    assert!(batches.base_glyph_count >= 25);

    let rt_desc = D3D11_TEXTURE2D_DESC {
        Width: rt_w,
        Height: rt_h,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let st_desc = D3D11_TEXTURE2D_DESC {
        Usage: D3D11_USAGE_STAGING,
        BindFlags: 0,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        ..rt_desc
    };
    let (rt, rtv, staging) = unsafe {
        let mut rt = None;
        gpu.device.CreateTexture2D(&rt_desc, None, Some(&mut rt)).unwrap();
        let rt = rt.unwrap();
        let mut rtv = None;
        gpu.device.CreateRenderTargetView(&rt, None, Some(&mut rtv)).unwrap();
        let mut st = None;
        gpu.device.CreateTexture2D(&st_desc, None, Some(&mut st)).unwrap();
        (rt, rtv.unwrap(), st.unwrap())
    };

    let mut backdrop_cache = crate::GlassBackdropCache::new(&gpu.device).expect("backdrop cache");
    let dc = execute_passes_on_rtv(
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
    assert_eq!(dc, 1, "RichTextRunPrimitive must share the single Base Glyph Pass (0 extra DrawCall)");

    let mut red_dominant_px = 0usize;
    let mut blue_dominant_px = 0usize;
    unsafe {
        gpu.context.CopyResource(&staging, &rt);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        gpu.context
            .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
            .unwrap();
        let base = mapped.pData as *const u8;
        let pitch = mapped.RowPitch as usize;
        for y in 0..(rt_h as usize) {
            let row = core::slice::from_raw_parts(base.add(y * pitch), (rt_w as usize) * 4);
            for px in row.as_chunks::<4>().0 {
                let (b, g, r) = (px[0], px[1], px[2]);
                if r > g.saturating_add(40) && r > b.saturating_add(40) {
                    red_dominant_px += 1;
                }
                if b > r.saturating_add(40) {
                    blue_dominant_px += 1;
                }
            }
        }
        gpu.context.Unmap(&staging, 0);
    }
    assert!(red_dominant_px > 10, "Expected red-tinted pixels from BoldRed span, got {red_dominant_px}");
    assert!(blue_dominant_px > 10, "Expected blue-tinted pixels from Mono code span, got {blue_dominant_px}");

    scene.clear();
    assert!(scene.rich_texts.is_empty());
}

#[test]
fn font_fallback_chain_survives_missing_hardcoded_fonts() {
    let factory: IDWriteFactory = unsafe {
        DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).expect("DWriteCreateFactory")
    };

    // 模拟精简系统完全缺失首选字体：必须安全回退到通用链（Segoe UI -> Tahoma -> Arial -> MS Shell Dlg 2）
    let resolved = resolve_font_with_safe_fallback(
        &factory,
        &["NonExistent_YaHei_9999", "Missing_Segoe_Custom_Fake"],
        UNIVERSAL_LATIN_FALLBACKS,
        "LastResortFallback",
    );
    assert!(
        UNIVERSAL_LATIN_FALLBACKS.contains(&resolved.as_str()),
        "Expected universal fallback font, got '{resolved}'"
    );

    // 模拟首选与通用链均缺失：必须枚举系统字体集合首个有效族名，绝不返回未安装的 last_resort
    let enum_resolved = resolve_font_with_safe_fallback(
        &factory,
        &["NonExistent_Font_A"],
        &["NonExistent_Font_B"],
        "__UNREACHABLE_SENTINEL__",
    );
    assert_ne!(enum_resolved, "__UNREACHABLE_SENTINEL__");
    assert!(!enum_resolved.trim().is_empty());

    let mut coll: Option<IDWriteFontCollection> = None;
    unsafe {
        factory
            .GetSystemFontCollection(&mut coll, false)
            .expect("GetSystemFontCollection");
    }
    let first_sys = enumerate_first_system_font(coll.as_ref().unwrap()).expect("first system font");
    assert_eq!(enum_resolved, first_sys);
}
