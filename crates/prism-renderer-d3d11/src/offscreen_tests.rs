//! Stage 2 通用离屏乒乓像素着色器（`ps_4_0`）与通用计算着色器（`cs_5_0`）自动化验证测试

use crate::batcher::{PaintLayer, ScenePrimitiveList, SdfRectPrimitive, TextRunPrimitive};
use crate::headless::HeadlessSession;
use crate::material_slot::{MaterialId, MaterialPrimitive};
use crate::offscreen_slot::{
    ComputeBufferSpec, ComputePassSpec, OffscreenPassSpec, OffscreenSurfaceId, PingPongPassSpec,
};
use crate::FontRole;
use prism_math::{Color, Corners, LogicalPx, PhysicalPx, Point, Rect, ScaleFactor};

fn rgb8(r: u8, g: u8, b: u8) -> Color { Color::from_rgba8(r, g, b, 255) }
fn phys_corners(r: f32) -> Corners<PhysicalPx> {
    let p = PhysicalPx(r);
    Corners { top_left: p, top_right: p, bottom_right: p, bottom_left: p }
}
fn px_rgba(buf: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * w + x) * 4) as usize;
    [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
}

fn region_mean_abs_diff(a: &[u8], b: &[u8], w: u32, x0: u32, y0: u32, x1: u32, y1: u32) -> f64 {
    let (mut sum, mut count) = (0u64, 0u64);
    for y in (y0..y1).step_by(2) {
        for x in (x0..x1).step_by(2) {
            let (pa, pb) = (px_rgba(a, w, x, y), px_rgba(b, w, x, y));
            sum += (pa[0] as i32 - pb[0] as i32).unsigned_abs() as u64
                + (pa[1] as i32 - pb[1] as i32).unsigned_abs() as u64
                + (pa[2] as i32 - pb[2] as i32).unsigned_abs() as u64;
            count += 1;
        }
    }
    if count == 0 { 0.0 } else { sum as f64 / (count as f64 * 3.0) }
}

fn region_luma_stats(rgba: &[u8], w: u32, x0: u32, y0: u32, x1: u32, y1: u32) -> (f64, u32) {
    let (mut sum, mut sum_sq, mut bright, mut count) = (0.0f64, 0.0f64, 0u32, 0u64);
    for y in (y0..y1).step_by(2) {
        for x in (x0..x1).step_by(2) {
            let p = px_rgba(rgba, w, x, y);
            let lum = 0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64;
            sum += lum;
            sum_sq += lum * lum;
            if lum > 80.0 { bright += 1; }
            count += 1;
        }
    }
    let mean = sum / count.max(1) as f64;
    ((sum_sq / count.max(1) as f64 - mean * mean).max(0.0).sqrt(), bright)
}

#[test]
fn empty_offscreen_passes_zero_dc_and_auto_releases_surfaces() {
    let mut session = HeadlessSession::new(256, 256, true).expect("WARP session");
    let mut idle_scene = ScenePrimitiveList { clear_color: rgb8(12, 16, 24), ..Default::default() };
    idle_scene.sdf_rects.push(SdfRectPrimitive {
        layer: PaintLayer::Base,
        rect: Rect::<PhysicalPx>::from_xywh(16.0, 16.0, 120.0, 80.0),
        clip: Rect::<PhysicalPx>::from_xywh(0.0, 0.0, 256.0, 256.0),
        radii: phys_corners(10.0),
        fill_top: rgb8(35, 65, 120),
        fill_bottom: rgb8(35, 65, 120),
        ..Default::default()
    });
    let mut bgra = Vec::new();
    let dc_idle = session.render_frame_bgra_into(&idle_scene, ScaleFactor(1.0), &mut bgra).expect("idle");
    assert_eq!(dc_idle, 1, "Empty offscreen_passes must add 0 extra draw calls");
    assert_eq!(session.materials().offscreen().allocated_surface_count(), 0);

    let mut active_scene = idle_scene.clone();
    active_scene.offscreen_passes.push(OffscreenPassSpec::PingPongPs(
        PingPongPassSpec::new(OffscreenSurfaceId::DEMO_REACTION_DIFFUSION, 64, 64),
    ));
    let dc_active = session.render_frame_bgra_into(&active_scene, ScaleFactor(1.0), &mut bgra).expect("active");
    assert_eq!(dc_active, 2, "1 ping-pong step + 1 SDF rect = 2 draw calls");
    assert_eq!(session.materials().offscreen().allocated_surface_count(), 1);

    let dc_released = session.render_frame_bgra_into(&idle_scene, ScaleFactor(1.0), &mut bgra).expect("released");
    assert_eq!(dc_released, 1, "Returning to empty offscreen_passes must restore 1 DC");
    assert_eq!(session.materials().offscreen().allocated_surface_count(), 0);
}

#[test]
fn ping_pong_reaction_diffusion_evolves_and_resets_cleanly() {
    let (w, h) = (256u32, 256u32);
    let mut session = HeadlessSession::new(w, h, true).expect("WARP session");
    assert!(session.materials().contains(MaterialId::DEMO_OFFSCREEN_VIEW));
    assert!(session.materials().offscreen().contains_ps(OffscreenSurfaceId::DEMO_REACTION_DIFFUSION));

    let make_scene = |steps: u32, reset: bool, t: f32| {
        let mut s = ScenePrimitiveList { clear_color: rgb8(8, 12, 20), fluid_time: t, ..Default::default() };
        let mut pass = PingPongPassSpec::new(OffscreenSurfaceId::DEMO_REACTION_DIFFUSION, 160, 160);
        pass.steps_per_frame = steps;
        pass.reset = reset;
        s.offscreen_passes.push(OffscreenPassSpec::PingPongPs(pass));
        s.materials.push(MaterialPrimitive {
            layer: PaintLayer::Base, rect: [16.0, 16.0, 240.0, 240.0], clip: [0.0, 0.0, w as f32, h as f32],
            radii: [12.0; 4], material_id: MaterialId::DEMO_OFFSCREEN_VIEW,
            uniforms: [[0.0, 0.0, 1.15, 0.0], [0.0; 4], [0.0; 4], [0.0; 4]],
            opacity: 1.0, offscreen_t3: Some(OffscreenSurfaceId::DEMO_REACTION_DIFFUSION), ..Default::default()
        });
        s
    };

    let frame1 = session.render_frame_rgba8(&make_scene(1, true, 0.0), ScaleFactor(1.0)).expect("rd f1");
    let mut frame_n = Vec::new();
    for i in 1..=10 {
        frame_n = session.render_frame_rgba8(&make_scene(24, false, i as f32 * 0.05), ScaleFactor(1.0)).expect("rd evolve");
    }
    let diff_evolve = region_mean_abs_diff(&frame1, &frame_n, w, 24, 24, 232, 232);
    assert!(diff_evolve > 8.0, "Gray-Scott PDE must evolve visibly, diff={diff_evolve:.2}");
    let (std_dev, bright) = region_luma_stats(&frame_n, w, 24, 24, 232, 232);
    assert!(std_dev > 16.0 && bright > 80, "Turing pattern needs rich contrast: std={std_dev:.2}, bright={bright}");

    let frame_reset = session.render_frame_rgba8(&make_scene(1, true, 1.0), ScaleFactor(1.0)).expect("rd reset");
    let diff_reset = region_mean_abs_diff(&frame1, &frame_reset, w, 24, 24, 232, 232);
    assert!(diff_reset < 1.5, "reset=true must cleanly re-seed state, diff={diff_reset:.2}");
}

#[test]
fn compute_particle_swarm_evolves_persistent_buffer_and_samples_on_t4() {
    let (w, h) = (256u32, 256u32);
    let mut session = HeadlessSession::new(w, h, true).expect("WARP session");
    assert!(session.materials().offscreen().contains_cs(OffscreenSurfaceId::DEMO_PARTICLE_SWARM));

    let make_scene = |t: f32, reset: bool| {
        let mut s = ScenePrimitiveList { clear_color: rgb8(6, 10, 18), fluid_time: t, ..Default::default() };
        let mut cs = ComputePassSpec::new(OffscreenSurfaceId::DEMO_PARTICLE_SWARM, 256, 192);
        cs.clear_each_frame = true;
        cs.steps_per_frame = 2;
        cs.dt_secs = 1.0 / 60.0;
        cs.reset = reset;
        cs.dispatch_groups = Some([64, 1, 1]);
        cs.buffer = Some(ComputeBufferSpec::new(4096, 32));
        cs.uniforms[0] = [1.15, 1.2, 1.25, 1.1];
        s.offscreen_passes.push(OffscreenPassSpec::Compute(cs));
        s.materials.push(MaterialPrimitive {
            layer: PaintLayer::Base, rect: [16.0, 16.0, 240.0, 240.0], clip: [0.0, 0.0, w as f32, h as f32],
            radii: [12.0; 4], material_id: MaterialId::DEMO_OFFSCREEN_VIEW,
            uniforms: [[1.0, 1.0, 1.2, 0.0], [0.0; 4], [0.0; 4], [0.0; 4]],
            opacity: 1.0, offscreen_t4: Some(OffscreenSurfaceId::DEMO_PARTICLE_SWARM), ..Default::default()
        });
        s
    };

    let frame1 = session.render_frame_rgba8(&make_scene(0.0, true), ScaleFactor(1.0)).expect("cs f1");
    let mut frame_n = Vec::new();
    for i in 1..=20 {
        frame_n = session.render_frame_rgba8(&make_scene(i as f32 * 0.04, false), ScaleFactor(1.0)).expect("cs fn");
    }
    let (std_dev, bright) = region_luma_stats(&frame_n, w, 24, 24, 232, 232);
    assert!(std_dev > 14.0 && bright > 40, "Compute shader must splat particles to u0/t4: std={std_dev:.2}, bright={bright}");
    let diff = region_mean_abs_diff(&frame1, &frame_n, w, 24, 24, 232, 232);
    assert!(diff > 4.0, "Persistent RWStructuredBuffer particles must advect across frames: diff={diff:.2}");
}

#[cfg(debug_assertions)]
#[test]
fn debug_hot_reload_offscreen_ping_pong_ps_and_broken_syntax_recovery() {
    use crate::material_hot_reload::compile_hlsl_debug;

    let prelude = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("shaders").join("offscreen_prelude.hlsli");
    let prelude_escaped = prelude.to_string_lossy().replace('\\', "/");
    let temp_hlsl = std::env::temp_dir().join(format!("prism_offscreen_hot_reload_{}.hlsl", std::process::id()));
    let write_pass = |body: &str| {
        std::fs::write(&temp_hlsl, format!("#include \"{prelude_escaped}\"\n{body}\n")).expect("write temp pass hlsl");
    };

    write_pass("float4 ps_offscreen_pass(PSPassInput inp) : SV_TARGET { return float4(2.5, 0.0, 0.0, 1.0); }");
    let init_dxbc = compile_hlsl_debug(&temp_hlsl, "prism_pass_entry", "ps_4_0").expect("compile red pass");

    let (w, h) = (128u32, 128u32);
    let mut session = HeadlessSession::new(w, h, true).expect("WARP session");
    let pass_id = OffscreenSurfaceId::from_name("test_hot_reload_pass");
    session.materials_mut().register_offscreen_ps_dxbc(pass_id, &init_dxbc, Some(temp_hlsl.clone())).expect("register");
    session.enable_material_hot_reload(true);

    let mut scene = ScenePrimitiveList { clear_color: rgb8(0, 0, 0), ..Default::default() };
    scene.offscreen_passes.push(OffscreenPassSpec::PingPongPs(PingPongPassSpec::new(pass_id, 32, 32)));
    scene.materials.push(MaterialPrimitive {
        layer: PaintLayer::Base, rect: [16.0, 16.0, 112.0, 112.0], clip: [0.0, 0.0, w as f32, h as f32],
        radii: [8.0; 4], material_id: MaterialId::DEMO_OFFSCREEN_VIEW,
        uniforms: [[0.0, 1.0, 1.0, 0.0], [0.0; 4], [0.0; 4], [0.0; 4]],
        opacity: 1.0, offscreen_t3: Some(pass_id), ..Default::default()
    });

    let f1 = session.render_frame_rgba8(&scene, ScaleFactor(1.0)).expect("render red");
    let p1 = px_rgba(&f1, w, 64, 64);
    assert!(p1[0] > p1[1] + 100, "Expected red offscreen pass, got {p1:?}");

    write_pass("float4 ps_offscreen_pass(PSPassInput inp) : SV_TARGET { return float4(0.0, 2.5, 0.0, 1.0); }");
    let rep2 = session.poll_material_hot_reload();
    assert!(rep2.offscreen_reloaded.contains(&pass_id) && rep2.offscreen_errors.is_empty(), "Got {rep2:?}");
    let f2 = session.render_frame_rgba8(&scene, ScaleFactor(1.0)).expect("render green");
    let p2 = px_rgba(&f2, w, 64, 64);
    assert!(p2[1] > p2[0] + 100, "Expected green after hot-reload, got {p2:?}");

    write_pass("float4 ps_offscreen_pass(PSPassInput inp) : SV_TARGET { BROKEN_TOKEN(;; }");
    let rep3 = session.poll_material_hot_reload();
    assert!(!rep3.offscreen_errors.is_empty(), "Expected compile error report");
    let f3 = session.render_frame_rgba8(&scene, ScaleFactor(1.0)).expect("render fallback");
    let p3 = px_rgba(&f3, w, 64, 64);
    assert!(p3[1] > p3[0] + 100, "Broken syntax must preserve previous green shader, got {p3:?}");
    let _ = std::fs::remove_file(&temp_hlsl);
}

fn push_box(scene: &mut ScenePrimitiveList, rect: Rect<PhysicalPx>, r: f32, fill: Color, border: Color, bw: f32) {
    scene.sdf_rects.push(SdfRectPrimitive {
        layer: PaintLayer::Base, rect, clip: Rect::<PhysicalPx>::from_xywh(0.0, 0.0, 960.0, 540.0),
        radii: phys_corners(r), fill_top: fill, fill_bottom: fill, border_color: border, border_width: PhysicalPx(bw),
        ..Default::default()
    });
}

fn push_text(scene: &mut ScenePrimitiveList, x: f32, y: f32, text: &str, font: FontRole, size: f32, color: Color) {
    scene.texts.push(TextRunPrimitive {
        layer: PaintLayer::Base, origin: Point::new(PhysicalPx(x), PhysicalPx(y)),
        clip: Rect::<PhysicalPx>::from_xywh(0.0, 0.0, 960.0, 540.0),
        text: text.to_string(), font_role: font, logical_font_size: LogicalPx(size), color,
        max_logical_width: None, ellipsis: false,
    });
}

#[test]
fn export_offscreen_compute_showcase_png() {
    let out_path = match std::env::var("PRISM_OFFSCREEN_DEMO_OUT") {
        Ok(val) if !val.trim().is_empty() => std::path::PathBuf::from(val),
        _ => std::env::temp_dir().join("prism_offscreen_compute_demo.png"),
    };
    let (w, h) = (960u32, 540u32);
    let mut session = HeadlessSession::new(w, h, true).expect("WARP session");

    let build_scene = |t: f32, reset: bool| {
        let mut s = ScenePrimitiveList { clear_color: rgb8(9, 13, 24), fluid_time: t, ..Default::default() };
        let mut rd = PingPongPassSpec::new(OffscreenSurfaceId::DEMO_REACTION_DIFFUSION, 256, 256);
        rd.steps_per_frame = 32;
        rd.reset = reset;
        s.offscreen_passes.push(OffscreenPassSpec::PingPongPs(rd));

        let mut cs = ComputePassSpec::new(OffscreenSurfaceId::DEMO_PARTICLE_SWARM, 384, 300);
        cs.clear_each_frame = true;
        cs.steps_per_frame = 2;
        cs.dt_secs = 1.0 / 60.0;
        cs.reset = reset;
        cs.dispatch_groups = Some([64, 1, 1]);
        cs.buffer = Some(ComputeBufferSpec::new(4096, 32));
        cs.uniforms[0] = [1.15, 1.35, 1.05, 1.05];
        s.offscreen_passes.push(OffscreenPassSpec::Compute(cs));

        push_box(&mut s, Rect::<PhysicalPx>::from_xywh(24.0, 18.0, 912.0, 62.0), 14.0, rgb8(16, 23, 39), rgb8(35, 50, 82), 1.0);
        push_text(&mut s, 44.0, 31.0, "Prism-Desk v1.17.0  ·  Generic Offscreen Ping-Pong & Compute Slot", FontRole::UiSemibold, 16.5, rgb8(236, 244, 255));
        push_text(&mut s, 44.0, 54.0, "Zero-Copy t3 / t4 Binding  ·  Lazy RGBA16F Allocation  ·  FL11_0 Guard  ·  0-DLL Release", FontRole::UiRegular, 11.5, rgb8(134, 156, 188));
        push_box(&mut s, Rect::<PhysicalPx>::from_xywh(680.0, 34.0, 118.0, 28.0), 14.0, rgb8(14, 52, 68), rgb8(42, 168, 186), 1.0);
        push_text(&mut s, 694.0, 41.0, "ps_4_0  ·  t3", FontRole::Mono, 11.5, rgb8(148, 240, 248));
        push_box(&mut s, Rect::<PhysicalPx>::from_xywh(808.0, 34.0, 114.0, 28.0), 14.0, rgb8(36, 28, 72), rgb8(128, 112, 236), 1.0);
        push_text(&mut s, 822.0, 41.0, "cs_5_0  ·  t4", FontRole::Mono, 11.5, rgb8(196, 188, 255));

        push_box(&mut s, Rect::<PhysicalPx>::from_xywh(24.0, 96.0, 446.0, 422.0), 16.0, rgb8(15, 22, 37), rgb8(36, 54, 86), 1.0);
        push_text(&mut s, 42.0, 111.0, "Ping-Pong PS (ps_4_0 · t3)  —  Gray-Scott 反应扩散物理场", FontRole::UiSemibold, 13.5, rgb8(226, 242, 255));
        push_text(&mut s, 42.0, 132.0, "256×256 · 2×RGBA16F Ping-Pong  ·  896 PDE Steps  ·  3D Emboss Shading", FontRole::UiRegular, 11.0, rgb8(122, 152, 186));
        push_text(&mut s, 42.0, 492.0, "Surface: DEMO_REACTION_DIFFUSION  |  Auto-Release on Idle (0 VRAM)", FontRole::Mono, 10.5, rgb8(102, 134, 168));

        push_box(&mut s, Rect::<PhysicalPx>::from_xywh(490.0, 96.0, 446.0, 422.0), 16.0, rgb8(15, 22, 37), rgb8(48, 46, 94), 1.0);
        push_text(&mut s, 508.0, 111.0, "Compute Shader (cs_5_0 · t4 · u1)  —  4096 粒子漩涡星云", FontRole::UiSemibold, 13.5, rgb8(234, 232, 255));
        push_text(&mut s, 508.0, 132.0, "384×300 RWTexture2D(u0) + 4096×32B RWStructuredBuffer(u1)  ·  56 Steps", FontRole::UiRegular, 11.0, rgb8(146, 144, 196));
        push_text(&mut s, 508.0, 492.0, "Surface: DEMO_PARTICLE_SWARM  |  ACES Filmic HDR + Dual Attractors", FontRole::Mono, 10.5, rgb8(130, 128, 178));

        s.materials.push(MaterialPrimitive {
            layer: PaintLayer::Base, rect: [40.0, 156.0, 454.0, 480.0], clip: [0.0, 0.0, w as f32, h as f32],
            radii: [12.0; 4], material_id: MaterialId::DEMO_OFFSCREEN_VIEW,
            uniforms: [[0.0, 0.0, 1.18, 0.0], [0.0; 4], [0.0; 4], [0.0; 4]],
            opacity: 1.0, offscreen_t3: Some(OffscreenSurfaceId::DEMO_REACTION_DIFFUSION), ..Default::default()
        });
        s.materials.push(MaterialPrimitive {
            layer: PaintLayer::Base, rect: [506.0, 156.0, 920.0, 480.0], clip: [0.0, 0.0, w as f32, h as f32],
            radii: [12.0; 4], material_id: MaterialId::DEMO_OFFSCREEN_VIEW,
            uniforms: [[1.0, 1.0, 1.15, 0.0], [0.0; 4], [0.0; 4], [0.0; 4]],
            opacity: 1.0, offscreen_t4: Some(OffscreenSurfaceId::DEMO_PARTICLE_SWARM), ..Default::default()
        });
        s
    };

    let mut final_rgba = Vec::new();
    for frame in 0..28 {
        final_rgba = session
            .render_frame_rgba8(&build_scene(frame as f32 * 0.04, frame == 0), ScaleFactor(1.0))
            .expect("render showcase frame");
    }
    if let Some(parent) = out_path.parent() { let _ = std::fs::create_dir_all(parent); }
    let mut png_bytes = Vec::with_capacity(final_rgba.len() / 3);
    {
        let mut enc = png::Encoder::new(&mut png_bytes, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().expect("png header").write_image_data(&final_rgba).expect("png data");
    }
    std::fs::write(&out_path, png_bytes).expect("write showcase png");
}
