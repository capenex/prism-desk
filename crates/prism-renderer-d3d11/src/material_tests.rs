//! Stage 1 可插拔材质卡带槽（Material Cartridge Slot）自动化离屏验证测试

use crate::batcher::{PaintLayer, ScenePrimitiveList, SdfRectPrimitive, TextRunPrimitive};
use crate::headless::HeadlessSession;
use crate::material_slot::{MaterialId, MaterialPrimitive};
use crate::theme_transition::ThemeTransitionSpec;
use crate::FontRole;
use prism_math::{Color, Corners, LogicalPx, PhysicalPx, Point, Rect, ScaleFactor};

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
        ..Default::default()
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
            ..Default::default()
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

fn assert_zero_line_displacement(material_id: Option<MaterialId>, label: &str) {
    let (w, h) = (320u32, 200u32);
    let mut session = HeadlessSession::new(w, h, true).expect("WARP session");
    let clip = Rect::<PhysicalPx>::from_xywh(0.0, 0.0, w as f32, h as f32);
    let line_rect = Rect::<PhysicalPx>::from_xywh(180.0, 12.0, 2.0, 176.0);

    let make_scene = |bg: Color, with_line: bool, trans: Option<ThemeTransitionSpec>| {
        let mut s = ScenePrimitiveList {
            clear_color: bg,
            fluid_time: 1.4,
            theme_transition: trans,
            ..Default::default()
        };
        if with_line {
            s.sdf_rects.push(SdfRectPrimitive {
                layer: PaintLayer::Base,
                rect: line_rect,
                clip,
                fill_top: rgb8(255, 255, 255),
                fill_bottom: rgb8(255, 255, 255),
                ..Default::default()
            });
        }
        s
    };

    // Wavefront from (40, 100) at progress = 0.253 crosses x = 180 dead-center
    let origin = Point::new(PhysicalPx(40.0), PhysicalPx(100.0));
    let mut spec = ThemeTransitionSpec::new(origin, 0.253, Color::from_rgba8(56, 189, 248, 220), true);
    spec.material_id = material_id;

    // 1. Baseline without line (isolates frontier light-blade/rim glow)
    let _ = session.render_frame_rgba8(&make_scene(rgb8(14, 20, 34), false, None), ScaleFactor(1.0)).expect("bg prev");
    let bg_only = session.render_frame_rgba8(&make_scene(rgb8(24, 34, 54), false, Some(spec)), ScaleFactor(1.0)).expect("bg curr");

    // 2. Identical transition WITH crisp 2px white vertical line at x = 180..=181
    let _ = session.render_frame_rgba8(&make_scene(rgb8(14, 20, 34), true, None), ScaleFactor(1.0)).expect("line prev");
    let with_line = session.render_frame_rgba8(&make_scene(rgb8(24, 34, 54), true, Some(spec)), ScaleFactor(1.0)).expect("line curr");

    let luma_diff = |x: u32, y: u32| -> f32 {
        let a = px_rgba(&with_line, w, x, y);
        let b = px_rgba(&bg_only, w, x, y);
        let la = 0.2126 * a[0] as f32 + 0.7152 * a[1] as f32 + 0.0722 * a[2] as f32;
        let lb = 0.2126 * b[0] as f32 + 0.7152 * b[1] as f32 + 0.0722 * b[2] as f32;
        (la - lb).abs()
    };

    for &y in &[70u32, 100, 130] {
        // The 2px white line must stay locked on exact columns x=180, 181
        assert!(
            luma_diff(180, y) > 25.0 && luma_diff(181, y) > 25.0,
            "{label}: line must remain present at exact x=180..=181, y={y} (d180={:.1}, d181={:.1})",
            luma_diff(180, y), luma_diff(181, y)
        );
        // Zero sideways leakage at neighboring columns (old 4.5px UV warp would leak >150 luma at x=184..186!)
        for x in [174u32, 175, 176, 177, 178, 179, 182, 183, 184, 185, 186, 187] {
            let d = luma_diff(x, y);
            assert!(
                d <= 3.0,
                "{label}: detected UV displacement at x={x}, y={y} (delta={d:.1} > 3.0)"
            );
        }
    }
}

#[test]
fn all_transitions_preserve_exact_zero_pixel_displacement() {
    assert_zero_line_displacement(None, "fallback_theme_transition");
    assert_zero_line_displacement(Some(MaterialId::TRANSITION_PRISM_BLADE), "transition_prism_blade");
    assert_zero_line_displacement(Some(MaterialId::TRANSITION_INK_BLOOM), "transition_ink_bloom");
    assert_zero_line_displacement(Some(MaterialId::TRANSITION_AURORA_CURTAIN), "transition_aurora_curtain");
}

#[test]
fn transition_ink_bloom_and_aurora_curtain_render_distinct_frontiers() {
    let (w, h) = (320u32, 200u32);
    let mut session = HeadlessSession::new(w, h, true).expect("WARP session");
    assert!(session.materials().contains(MaterialId::TRANSITION_PRISM_BLADE));
    assert!(session.materials().contains(MaterialId::TRANSITION_INK_BLOOM));
    assert!(session.materials().contains(MaterialId::TRANSITION_AURORA_CURTAIN));

    let origin = Point::new(PhysicalPx(160.0), PhysicalPx(100.0));
    let prev = ScenePrimitiveList {
        clear_color: rgb8(14, 18, 30),
        fluid_time: 1.5,
        ..Default::default()
    };

    // 1. Ink Bloom: origin is curr (warm Xuan), far corner is prev (dark), boundary is organically perturbed
    // At progress = 0.28, mean radius ≈ 86px, fitting 360 degrees inside 320x200
    let curr_ink = ScenePrimitiveList {
        clear_color: rgb8(244, 239, 226),
        fluid_time: 1.5,
        theme_transition: Some(
            ThemeTransitionSpec::new(origin, 0.28, Color::from_rgba8(178, 56, 40, 225), true)
                .with_material(MaterialId::TRANSITION_INK_BLOOM),
        ),
        ..Default::default()
    };
    let _ = session.render_frame_rgba8(&prev, ScaleFactor(1.0)).expect("ink prev");
    let ink_rgba = session.render_frame_rgba8(&curr_ink, ScaleFactor(1.0)).expect("ink curr");

    let ink_center = px_rgba(&ink_rgba, w, 160, 100);
    let ink_corner = px_rgba(&ink_rgba, w, 6, 6);
    assert!(ink_center[0] > 230 && ink_center[1] > 225, "Ink center should be Xuan paper: {ink_center:?}");
    assert!(ink_corner[0] < 30 && ink_corner[2] < 45, "Ink far corner should remain prev: {ink_corner:?}");

    // Sample around fixed ring r=86px across 24 angles to verify organic non-circular modulation
    let (mut min_l, mut max_l) = (255.0_f32, 0.0_f32);
    for i in 0..24 {
        let ang = (i as f32) * std::f32::consts::TAU / 24.0;
        let sx = (160.0 + ang.cos() * 86.0).round().clamp(0.0, (w - 1) as f32) as u32;
        let sy = (100.0 + ang.sin() * 86.0).round().clamp(0.0, (h - 1) as f32) as u32;
        let p = px_rgba(&ink_rgba, w, sx, sy);
        let l = 0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32;
        min_l = min_l.min(l);
        max_l = max_l.max(l);
    }
    assert!(
        max_l - min_l > 45.0,
        "Ink bloom frontier must exhibit organic fiber perturbation (min_l={min_l:.1}, max_l={max_l:.1})"
    );

    // 2. Aurora Curtain: origin is curr, far corner is prev, frontier paints luminous emerald/cyan/violet ribbon
    let curr_aurora = ScenePrimitiveList {
        clear_color: rgb8(22, 34, 58),
        fluid_time: 2.2,
        theme_transition: Some(
            ThemeTransitionSpec::new(origin, 0.28, Color::from_rgba8(32, 224, 168, 230), true)
                .with_material(MaterialId::TRANSITION_AURORA_CURTAIN),
        ),
        ..Default::default()
    };
    let _ = session.render_frame_rgba8(&prev, ScaleFactor(1.0)).expect("aurora prev");
    let au_rgba = session.render_frame_rgba8(&curr_aurora, ScaleFactor(1.0)).expect("aurora curr");

    let au_center = px_rgba(&au_rgba, w, 160, 100);
    let au_corner = px_rgba(&au_rgba, w, 6, 6);
    assert!(au_center[2] > au_corner[2] + 15, "Aurora center should show curr: center={au_center:?} corner={au_corner:?}");

    let mut found_aurora_ribbon = false;
    for x in 160..w {
        let p = px_rgba(&au_rgba, w, x, 100);
        if p[1] > 120 || p[2] > 140 {
            found_aurora_ribbon = true;
            break;
        }
    }
    assert!(found_aurora_ribbon, "Aurora curtain frontier must paint luminous boreal ribbon");
}

#[allow(clippy::too_many_arguments)]
fn build_demo_ui_scene(
    w: u32, h: u32, bg: Color, card_bg: Color, card_border: Color,
    accent: Color, ink: Color, muted: Color, title: &str, badge: &str,
) -> ScenePrimitiveList {
    let clip = Rect::<PhysicalPx>::from_xywh(0.0, 0.0, w as f32, h as f32);
    let mut s = ScenePrimitiveList {
        clear_color: Color::TRANSPARENT,
        window_corner_clip_px: 16.0,
        fluid_time: 2.4,
        ..Default::default()
    };
    let push_text = |s: &mut ScenePrimitiveList, x: f32, y: f32, text: &str, role: FontRole, sz: f32, color: Color| {
        s.texts.push(TextRunPrimitive {
            layer: PaintLayer::Base, origin: Point::new(PhysicalPx(x), PhysicalPx(y)),
            clip, text: text.to_string(), font_role: role, logical_font_size: LogicalPx(sz),
            color, max_logical_width: None, ellipsis: false,
        });
    };
    let push_box = |s: &mut ScenePrimitiveList, rect: Rect<PhysicalPx>, r: f32, fill: Color, border: Color, bw: f32| {
        s.sdf_rects.push(SdfRectPrimitive {
            layer: PaintLayer::Base, rect, clip, radii: phys_corners(r),
            fill_top: fill, fill_bottom: fill, border_color: border, border_width: PhysicalPx(bw),
            ..Default::default()
        });
    };

    push_box(&mut s, clip, 16.0, bg, card_border, 1.0);
    push_box(&mut s, Rect::<PhysicalPx>::from_xywh(28.0, 24.0, w as f32 - 56.0, 56.0), 14.0, card_bg, card_border, 1.0);
    push_text(&mut s, 48.0, 41.0, title, FontRole::UiSemibold, 18.0, ink);
    push_box(&mut s, Rect::<PhysicalPx>::from_xywh(w as f32 - 210.0, 36.0, 162.0, 32.0), 16.0, accent, Color::TRANSPARENT, 0.0);
    push_text(&mut s, w as f32 - 190.0, 44.0, badge, FontRole::UiSemibold, 13.0, Color::WHITE);

    let labels = [
        ("GPU Frame Time", "0.42 ms", "Zero-copy CopyResource"),
        ("Material Cartridge", "SM 4.0", "Hot-reload ready"),
        ("Pixel Displacement", "0.00 px", "1:1 crisp controls"),
        ("Text Clarity", "DirectWrite", "Subpixel aligned"),
        ("Draw Calls", "3 steady", "+1 transition pass"),
        ("Window Corners", "Alpha Safe", "Zero outer bleed"),
    ];
    for (idx, (k, v, sub)) in labels.iter().enumerate() {
        let x = 28.0 + (idx % 3) as f32 * 308.0;
        let y = 102.0 + (idx / 3) as f32 * 206.0;
        push_box(&mut s, Rect::<PhysicalPx>::from_xywh(x, y, 288.0, 186.0), 16.0, card_bg, card_border, 1.0);
        push_box(&mut s, Rect::<PhysicalPx>::from_xywh(x + 20.0, y + 132.0, 118.0, 32.0), 8.0, accent, Color::TRANSPARENT, 0.0);
        push_text(&mut s, x + 20.0, y + 20.0, k, FontRole::UiRegular, 13.0, muted);
        push_text(&mut s, x + 20.0, y + 52.0, v, FontRole::UiSemibold, 26.0, ink);
        push_text(&mut s, x + 20.0, y + 96.0, sub, FontRole::UiRegular, 13.0, muted);
        push_text(&mut s, x + 36.0, y + 140.0, "Inspect", FontRole::UiSemibold, 13.0, Color::WHITE);
    }
    s
}

fn write_rgba_png(path: &std::path::Path, rgba: &[u8], w: u32, h: u32) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut bytes = Vec::with_capacity(rgba.len() / 3);
    {
        let mut enc = png::Encoder::new(&mut bytes, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().expect("png header");
        writer.write_image_data(rgba).expect("png data");
    }
    std::fs::write(path, bytes).expect("write transition demo png");
}

#[test]
fn transition_visual_proof_exports_when_env_set() {
    let Ok(out_dir) = std::env::var("PRISM_TRANSITION_DEMO_DIR") else {
        return;
    };
    let out_dir = std::path::PathBuf::from(out_dir);
    let (w, h) = (960u32, 540u32);
    let mut session = HeadlessSession::new(w, h, true).expect("WARP session");
    let origin = Point::new(PhysicalPx(880.0), PhysicalPx(52.0));

    let dark_prev = build_demo_ui_scene(
        w, h,
        rgb8(13, 17, 26), rgb8(22, 28, 42), rgb8(48, 58, 82),
        rgb8(59, 130, 246), rgb8(236, 242, 250), rgb8(142, 156, 180),
        "Prism-Desk  |  Dark Bento Workspace", "Ink Night",
    );
    let light_curr = build_demo_ui_scene(
        w, h,
        rgb8(242, 245, 250), rgb8(255, 255, 255), rgb8(216, 224, 236),
        rgb8(37, 99, 235), rgb8(18, 24, 38), rgb8(96, 108, 128),
        "Prism-Desk  |  Nordic Frost Bento", "Prism Blade",
    );
    let xuan_curr = build_demo_ui_scene(
        w, h,
        rgb8(244, 239, 226), rgb8(251, 248, 238), rgb8(214, 204, 184),
        rgb8(178, 56, 40), rgb8(32, 30, 28), rgb8(116, 108, 96),
        "Prism-Desk  |  Xuan Paper Ink Studio", "Ink Bloom",
    );
    let aurora_curr = build_demo_ui_scene(
        w, h,
        rgb8(10, 26, 40), rgb8(18, 44, 62), rgb8(42, 124, 138),
        rgb8(16, 185, 129), rgb8(232, 252, 248), rgb8(132, 194, 198),
        "Prism-Desk  |  Boreal Aurora Console", "Aurora Curtain",
    );

    let cases = [
        ("transition_prism_blade.png", MaterialId::TRANSITION_PRISM_BLADE, Color::from_rgba8(56, 189, 248, 235), light_curr),
        ("transition_ink_bloom.png", MaterialId::TRANSITION_INK_BLOOM, Color::from_rgba8(178, 56, 40, 225), xuan_curr),
        ("transition_aurora_curtain.png", MaterialId::TRANSITION_AURORA_CURTAIN, Color::from_rgba8(32, 224, 168, 235), aurora_curr),
    ];

    for (name, mat_id, ring_col, mut curr) in cases {
        curr.theme_transition = Some(
            ThemeTransitionSpec::new(origin, 0.44, ring_col, true).with_material(mat_id),
        );
        let _ = session.render_frame_rgba8(&dark_prev, ScaleFactor(1.0)).expect("demo prev");
        let rgba = session.render_frame_rgba8(&curr, ScaleFactor(1.0)).expect("demo curr");
        write_rgba_png(&out_dir.join(name), &rgba, w, h);
    }
}
