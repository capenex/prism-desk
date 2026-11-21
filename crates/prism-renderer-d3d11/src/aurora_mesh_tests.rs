//! GPU 实时弥散极光网格（Aurora Mesh）Shader 与动态磨砂透传 WARP 离屏像素验收单测

use crate::*;
use prism_math::{Color, Corners, LogicalPx, PhysicalPx, Point, Rect, ScaleFactor};

fn rgb_diff_stats(a: &[u8], b: &[u8]) -> (u8, usize) {
    let mut max_d = 0u8;
    let mut changed = 0usize;
    for (ca, cb) in a.chunks_exact(4).zip(b.chunks_exact(4)) {
        let d = ca[0]
            .abs_diff(cb[0])
            .max(ca[1].abs_diff(cb[1]))
            .max(ca[2].abs_diff(cb[2]));
        if d >= 5 {
            changed += 1;
        }
        max_d = max_d.max(d);
    }
    (max_d, changed)
}

fn aurora_scene(mood: u8, fluid_time: f32, cursor: Option<[f32; 2]>, w: u32, h: u32) -> ScenePrimitiveList {
    let clip = Rect::<PhysicalPx>::from_xywh(0.0, 0.0, w as f32, h as f32);
    let mut scene = ScenePrimitiveList {
        clear_color: Color::from_rgba8(8, 12, 24, 255),
        backdrop: Some(SceneBackdrop {
            aurora_mesh: 1.0,
            aurora_mood: mood,
            aurora_speed: 1.0,
            blur_radius_px: 20.0,
            window_opacity: 1.0,
            ..SceneBackdrop::default()
        }),
        fluid_time,
        cursor_pos: cursor.map(|[x, y]| Point::new(PhysicalPx(x), PhysicalPx(y))),
        ..Default::default()
    };
    let card_rect = Rect::<PhysicalPx>::from_xywh(90.0, 60.0, 180.0, 110.0);
    scene.sdf_rects.push(SdfRectPrimitive {
        layer: PaintLayer::Base,
        rect: card_rect,
        clip,
        radii: Corners::all(LogicalPx(20.0)).to_physical_clamped(ScaleFactor::new(1.0), card_rect),
        fill_top: Color::from_rgba8(24, 30, 56, 122),
        fill_bottom: Color::from_rgba8(14, 18, 36, 152),
        border_color: Color::from_rgba8(255, 255, 255, 42),
        border_width: PhysicalPx(1.0),
        glass_strength: 0.92,
        specular_rim: 0.72,
        ..Default::default()
    });
    scene
}

#[test]
fn aurora_mesh_moods_motion_and_cursor_attract_warp() {
    let (w, h) = (360u32, 240u32);
    let scale = ScaleFactor::new(1.0);
    let mut session = HeadlessSession::new(w, h, true).expect("WARP session");

    let s_aurora_t0 = aurora_scene(0, 0.0, None, w, h);
    let s_aurora_t1 = aurora_scene(0, 2.8, None, w, h);
    let s_aurora_cur = aurora_scene(0, 2.8, Some([280.0, 72.0]), w, h);
    let s_ocean = aurora_scene(1, 0.0, None, w, h);
    let s_sunset = aurora_scene(2, 0.0, None, w, h);

    let px_t0 = session.render_frame_rgba8(&s_aurora_t0, scale).expect("aurora t0");
    let px_t1 = session.render_frame_rgba8(&s_aurora_t1, scale).expect("aurora t1");
    let px_cur = session.render_frame_rgba8(&s_aurora_cur, scale).expect("aurora cur");
    let px_ocean = session.render_frame_rgba8(&s_ocean, scale).expect("ocean");
    let px_sunset = session.render_frame_rgba8(&s_sunset, scale).expect("sunset");

    let (motion_max, motion_changed) = rgb_diff_stats(&px_t0, &px_t1);
    assert!(
        motion_max >= 12 && motion_changed > 2000,
        "Aurora mesh must visibly drift over fluid_time (max={motion_max}, changed={motion_changed})"
    );

    let (cur_max, cur_changed) = rgb_diff_stats(&px_t1, &px_cur);
    assert!(
        cur_max >= 6 && cur_changed > 500,
        "Cursor attract must gently warp aurora blobs (max={cur_max}, changed={cur_changed})"
    );

    let (ocean_max, ocean_changed) = rgb_diff_stats(&px_t0, &px_ocean);
    assert!(
        ocean_max >= 16 && ocean_changed > 4000,
        "DeepOcean mood must differ from MidnightAurora (max={ocean_max}, changed={ocean_changed})"
    );

    let (sunset_max, sunset_changed) = rgb_diff_stats(&px_t0, &px_sunset);
    assert!(
        sunset_max >= 24 && sunset_changed > 8000,
        "SunsetGlow mood must differ from MidnightAurora (max={sunset_max}, changed={sunset_changed})"
    );
}

#[test]
fn aurora_disabled_preserves_zero_overhead_static_cache_warp() {
    let (w, h) = (320u32, 200u32);
    let gpu = GpuDeviceContext::create(true).expect("WARP GPU");
    let mut cache = GlassBackdropCache::new(&gpu.device).expect("cache");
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
    let rtv = unsafe {
        let mut tex = None;
        gpu.device.CreateTexture2D(&rt_desc, None, Some(&mut tex)).expect("tex");
        let mut rtv = None;
        gpu.device.CreateRenderTargetView(&tex.expect("tex"), None, Some(&mut rtv)).expect("rtv");
        rtv.expect("rtv")
    };
    let static_backdrop = SceneBackdrop::default();
    assert_eq!(static_backdrop.aurora_mesh, 0.0);

    let _cold = cache
        .prepare_and_blit(&gpu, &rtv, &static_backdrop, w, h, None, 0.0)
        .expect("cold");
    let steady = cache
        .prepare_and_blit(&gpu, &rtv, &static_backdrop, w, h, Some([100.0, 80.0]), 3.5)
        .expect("steady");
    assert_eq!(steady, 1, "Static backdrop must stay 1 DrawCall even when time/cursor move");
    assert_eq!(cache.recompute_count(), 1, "Static backdrop must not recompute cache");

    // 极光模式：时间静止且光标未动时同样命中缓存（1 DrawCall）；时间推进时 1 轮模糊刷新（4 DrawCalls = gen + h + v + blit）
    let aurora_backdrop = SceneBackdrop {
        aurora_mesh: 1.0,
        aurora_mood: 0,
        aurora_speed: 1.0,
        ..SceneBackdrop::default()
    };
    let a_cold = cache
        .prepare_and_blit(&gpu, &rtv, &aurora_backdrop, w, h, None, 1.0)
        .expect("aurora cold");
    assert_eq!(a_cold, 4, "Aurora cold pass = gen + 1-round blur (H+V) + blit = 4 DrawCalls");
    let a_paused = cache
        .prepare_and_blit(&gpu, &rtv, &aurora_backdrop, w, h, None, 1.0)
        .expect("aurora paused");
    assert_eq!(a_paused, 1, "Paused aurora must hit cache at 1 DrawCall");
    let a_next = cache
        .prepare_and_blit(&gpu, &rtv, &aurora_backdrop, w, h, None, 1.5)
        .expect("aurora next");
    assert_eq!(a_next, 4, "Advancing fluid_time refreshes aurora sharp+1-round blur");
}
