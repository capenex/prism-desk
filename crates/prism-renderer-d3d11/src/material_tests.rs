//! Stage 1 可插拔材质卡带槽（Material Cartridge Slot）自动化离屏验证测试

use crate::batcher::{PaintLayer, ScenePrimitiveList, SdfRectPrimitive};
use crate::headless::HeadlessSession;
use crate::material_slot::{MaterialId, MaterialPrimitive};
use prism_math::{Color, Corners, PhysicalPx, Point, Rect, ScaleFactor};

fn rgb8(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgba8(r, g, b, 255)
}

fn phys_corners(r: f32) -> Corners<PhysicalPx> {
    let p = PhysicalPx(r);
    Corners {
        top_left: p,
        top_right: p,
        bottom_right: p,
        bottom_left: p,
    }
}

fn px_rgba(buf: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
    let idx = ((y * w + x) * 4) as usize;
    [buf[idx], buf[idx + 1], buf[idx + 2], buf[idx + 3]]
}

#[test]
fn empty_materials_adds_zero_draw_calls() {
    let mut session = HeadlessSession::new(256, 256, true).expect("WARP session");
    let mut scene = ScenePrimitiveList {
        clear_color: rgb8(16, 20, 28),
        ..Default::default()
    };
    scene.sdf_rects.push(SdfRectPrimitive {
        layer: PaintLayer::Base,
        rect: Rect::<PhysicalPx>::from_xywh(20.0, 20.0, 120.0, 80.0),
        clip: Rect::<PhysicalPx>::from_xywh(0.0, 0.0, 256.0, 256.0),
        radii: phys_corners(12.0),
        fill_top: rgb8(40, 80, 140),
        fill_bottom: rgb8(40, 80, 140),
        ..Default::default()
    });
    let mut bgra = Vec::new();
    let dc = session
        .render_frame_bgra_into(&scene, ScaleFactor(1.0), &mut bgra)
        .expect("render frame");
    assert_eq!(dc, 1, "Empty materials must add 0 extra draw calls");
}

#[test]
fn demo_holo_renders_non_uniform_rounded_pixels_and_clips_corners() {
    let (w, h) = (320u32, 240u32);
    let mut session = HeadlessSession::new(w, h, true).expect("WARP session");
    assert!(session.materials().contains(MaterialId::DEMO_HOLO));

    let bg = rgb8(10, 12, 18);
    let mut scene = ScenePrimitiveList {
        clear_color: bg,
        fluid_time: 1.25,
        cursor_pos: Some(Point::new(PhysicalPx(140.0), PhysicalPx(95.0))),
        ..Default::default()
    };
    scene.materials.push(MaterialPrimitive {
        layer: PaintLayer::Base,
        rect: [40.0, 30.0, 280.0, 210.0],
        clip: [0.0, 0.0, w as f32, h as f32],
        radii: [28.0, 28.0, 28.0, 28.0],
        material_id: MaterialId::DEMO_HOLO,
        uniforms: [
            [0.035, 0.055, 0.11, 0.96],
            [1.0, 0.90, 0.45, 1.8],
            [0.0; 4],
            [0.0; 4],
        ],
        opacity: 1.0,
        needs_live_backdrop: false,
        padding_px: 0.0,
    });

    let rgba = session
        .render_frame_rgba8(&scene, ScaleFactor(1.0))
        .expect("render demo_holo");

    // Outer corner of bounding box (41, 31) is outside r=28 rounded corner -> must equal clear color
    let outside_corner = px_rgba(&rgba, w, 41, 31);
    assert!(
        (outside_corner[0] as i32 - 10).abs() <= 2
            && (outside_corner[1] as i32 - 12).abs() <= 2
            && (outside_corner[2] as i32 - 18).abs() <= 2,
        "Pixel outside rounded corner should remain clear color, got {outside_corner:?}"
    );

    // Interior pixels should be non-uniform iridescent colors
    let p_a = px_rgba(&rgba, w, 90, 75);
    let p_b = px_rgba(&rgba, w, 165, 115);
    let p_c = px_rgba(&rgba, w, 235, 165);
    let p_rim = px_rgba(&rgba, w, 160, 31);

    let diff_from_bg = |p: [u8; 4]| {
        (p[0] as i32 - 10).abs() + (p[1] as i32 - 12).abs() + (p[2] as i32 - 18).abs()
    };
    assert!(diff_from_bg(p_a) > 30, "p_a too close to bg: {p_a:?}");
    assert!(diff_from_bg(p_b) > 30, "p_b too close to bg: {p_b:?}");
    assert!(diff_from_bg(p_rim) > 60, "rim should glow: {p_rim:?}");

    let spread = (p_a[0] as i32 - p_c[0] as i32).abs()
        + (p_a[1] as i32 - p_c[1] as i32).abs()
        + (p_a[2] as i32 - p_c[2] as i32).abs()
        + (p_b[0] as i32 - p_c[0] as i32).abs()
        + (p_b[1] as i32 - p_c[1] as i32).abs()
        + (p_b[2] as i32 - p_c[2] as i32).abs();
    assert!(
        spread > 25,
        "demo_holo should produce rich spatial color variation: a={p_a:?} b={p_b:?} c={p_c:?}"
    );
}

#[test]
fn demo_refract_lens_samples_live_base_layer_content() {
    let (w, h) = (320u32, 200u32);
    let mut session = HeadlessSession::new(w, h, true).expect("WARP session");
    assert!(session.materials().contains(MaterialId::DEMO_REFRACT_LENS));

    let make_scene = |under_color: Color| {
        let mut scene = ScenePrimitiveList {
            clear_color: rgb8(14, 18, 26),
            ..Default::default()
        };
        scene.sdf_rects.push(SdfRectPrimitive {
            layer: PaintLayer::Base,
            rect: Rect::<PhysicalPx>::from_xywh(40.0, 40.0, 240.0, 120.0),
            clip: Rect::<PhysicalPx>::from_xywh(0.0, 0.0, w as f32, h as f32),
            radii: phys_corners(10.0),
            fill_top: under_color,
            fill_bottom: under_color,
            ..Default::default()
        });
        scene.materials.push(MaterialPrimitive {
            layer: PaintLayer::Overlay,
            rect: [80.0, 50.0, 240.0, 150.0],
            clip: [0.0, 0.0, w as f32, h as f32],
            radii: [26.0, 26.0, 26.0, 26.0],
            material_id: MaterialId::DEMO_REFRACT_LENS,
            uniforms: [
                [1.1, 3.0, 0.12, 0.14],
                [0.75, 0.9, 1.0, 0.0],
                [0.0; 4],
                [0.0; 4],
            ],
            opacity: 1.0,
            needs_live_backdrop: true,
            padding_px: 0.0,
        });
        scene
    };

    let rgba_red = session
        .render_frame_rgba8(&make_scene(rgb8(230, 35, 35)), ScaleFactor(1.0))
        .expect("render lens over red");
    let rgba_green = session
        .render_frame_rgba8(&make_scene(rgb8(35, 225, 65)), ScaleFactor(1.0))
        .expect("render lens over green");

    let center_red = px_rgba(&rgba_red, w, 160, 100);
    let center_green = px_rgba(&rgba_green, w, 160, 100);

    assert!(
        center_red[0] > center_red[1] + 70,
        "Lens over red Base rect must transmit red channel via live backdrop, got {center_red:?}"
    );
    assert!(
        center_green[1] > center_green[0] + 70,
        "Lens over green Base rect must transmit green channel via live backdrop, got {center_green:?}"
    );
}

#[cfg(debug_assertions)]
#[test]
fn debug_hot_reload_roundtrip_and_broken_syntax_recovery() {
    use crate::material_hot_reload::compile_material_hlsl_debug;

    let prelude = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("shaders")
        .join("material_prelude.hlsli");
    let prelude_escaped = prelude.to_string_lossy().replace('\\', "/");

    let temp_hlsl = std::env::temp_dir().join(format!(
        "prism_hot_reload_test_{}.hlsl",
        std::process::id()
    ));

    let write_hlsl = |body: &str| {
        let src = format!("#include \"{prelude_escaped}\"\n{body}\n");
        std::fs::write(&temp_hlsl, src).expect("write temp hlsl");
    };

    // 1. Initial shader: solid red
    write_hlsl(
        "float4 ps_material(MaterialPSInput inp) : SV_TARGET {\n\
             return prism_finalize(float4(1.0, 0.0, 0.0, 1.0), inp.aa_mask);\n\
         }",
    );
    let init_dxbc = compile_material_hlsl_debug(&temp_hlsl).expect("compile initial red hlsl");

    let (w, h) = (128u32, 128u32);
    let mut session = HeadlessSession::new(w, h, true).expect("WARP session");
    let mat_id = MaterialId::from_name("test_hot_reload_mat");
    session
        .register_material_dxbc(mat_id, &init_dxbc, Some(temp_hlsl.clone()))
        .expect("register custom material");
    session.enable_material_hot_reload(true);

    let mut scene = ScenePrimitiveList {
        clear_color: rgb8(0, 0, 0),
        ..Default::default()
    };
    scene.materials.push(MaterialPrimitive {
        layer: PaintLayer::Base,
        rect: [16.0, 16.0, 112.0, 112.0],
        clip: [0.0, 0.0, w as f32, h as f32],
        radii: [8.0; 4],
        material_id: mat_id,
        opacity: 1.0,
        ..Default::default()
    });

    let frame1 = session
        .render_frame_rgba8(&scene, ScaleFactor(1.0))
        .expect("render red");
    let p1 = px_rgba(&frame1, w, 64, 64);
    assert!(p1[0] > 230 && p1[2] < 20, "Expected red, got {p1:?}");

    // 2. Overwrite shader to solid blue -> poll -> assert blue
    write_hlsl(
        "float4 ps_material(MaterialPSInput inp) : SV_TARGET {\n\
             return prism_finalize(float4(0.0, 0.0, 1.0, 1.0), inp.aa_mask);\n\
         }",
    );
    let rep2 = session.poll_material_hot_reload();
    assert!(
        rep2.reloaded.contains(&mat_id) && rep2.errors.is_empty(),
        "Expected clean hot-reload to blue, got {rep2:?}"
    );
    let frame2 = session
        .render_frame_rgba8(&scene, ScaleFactor(1.0))
        .expect("render blue");
    let p2 = px_rgba(&frame2, w, 64, 64);
    assert!(p2[2] > 230 && p2[0] < 20, "Expected blue after hot-reload, got {p2:?}");

    // 3. Overwrite with broken HLSL syntax -> assert graceful error & keeps last known good (blue!)
    write_hlsl("float4 ps_material(MaterialPSInput inp) : SV_TARGET { BROKEN_SYNTAX @@@ }");
    let rep3 = session.poll_material_hot_reload();
    assert!(
        rep3.reloaded.is_empty() && rep3.errors.len() == 1,
        "Expected syntax error report, got {rep3:?}"
    );
    let frame3 = session
        .render_frame_rgba8(&scene, ScaleFactor(1.0))
        .expect("render fallback blue");
    let p3 = px_rgba(&frame3, w, 64, 64);
    assert!(
        p3[2] > 230 && p3[0] < 20,
        "Must keep last known good blue shader on syntax error, got {p3:?}"
    );

    let _ = std::fs::remove_file(&temp_hlsl);
}
