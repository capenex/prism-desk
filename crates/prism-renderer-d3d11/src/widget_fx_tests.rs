//! WARP GPU 离线像素验收单测：验证组件级纯 GPU 特效 `WidgetFxMode`
//! 1. `Ferrofluid` / `AuroraBeam` / `XuanInk` / `XuanSeal` 均在单次 SDF DrawCall 内合批渲染（0 额外 DC）；
//! 2. 每种特效均产生真实非平凡光学与轮廓差异（磁尖刺外扩与液态铬银反差、极光旋转外溢光晕、宣纸毛边与悬停墨晕、朱砂石印斑驳微肌理）。

use crate::*;
use prism_math::{Color, Corners, PhysicalPx, Point, Rect, ScaleFactor};

fn avg_rgb_diff(a: &[u8], b: &[u8], w: u32, rx0: u32, ry0: u32, rx1: u32, ry1: u32) -> f32 {
    let mut sum = 0.0f64;
    let mut cnt = 0u64;
    for y in ry0..ry1 {
        for x in rx0..rx1 {
            let i = ((y * w + x) * 4) as usize;
            let dr = (a[i] as f64 - b[i] as f64).abs();
            let dg = (a[i + 1] as f64 - b[i + 1] as f64).abs();
            let db = (a[i + 2] as f64 - b[i + 2] as f64).abs();
            sum += (dr + dg + db) / 3.0;
            cnt += 1;
        }
    }
    if cnt == 0 {
        0.0
    } else {
        (sum / cnt as f64) as f32
    }
}

fn luma_std_dev(bgra: &[u8], w: u32, rx0: u32, ry0: u32, rx1: u32, ry1: u32) -> f32 {
    let mut vals = Vec::new();
    for y in ry0..ry1 {
        for x in rx0..rx1 {
            let i = ((y * w + x) * 4) as usize;
            let lum = 0.2126 * bgra[i + 2] as f32 + 0.7152 * bgra[i + 1] as f32 + 0.0722 * bgra[i] as f32;
            vals.push(lum);
        }
    }
    if vals.is_empty() {
        return 0.0;
    }
    let mean = vals.iter().sum::<f32>() / vals.len() as f32;
    let var = vals.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / vals.len() as f32;
    var.sqrt()
}

fn make_rect(rect: Rect<PhysicalPx>, fill: Color, border: Color, fx: WidgetFxMode) -> SdfRectPrimitive {
    SdfRectPrimitive {
        layer: PaintLayer::Base,
        rect,
        clip: Rect::new(PhysicalPx(0.0), PhysicalPx(0.0), PhysicalPx(320.0), PhysicalPx(200.0)),
        radii: Corners {
            top_left: PhysicalPx(14.0),
            top_right: PhysicalPx(14.0),
            bottom_right: PhysicalPx(14.0),
            bottom_left: PhysicalPx(14.0),
        },
        fill_top: fill,
        fill_bottom: fill,
        border_color: border,
        border_width: PhysicalPx(1.5),
        shadow_color: Color::TRANSPARENT,
        shadow_blur: PhysicalPx(0.0),
        shadow_offset_y: PhysicalPx(0.0),
        immune_to_punch_hole: false,
        glass_strength: 0.0,
        specular_rim: 0.0,
        hover_sheen: 0.0,
        liquid_lens: 0.0,
        liquid_metaball_stage: false,
        ferrofluid_stage: false,
        widget_fx: fx,
    }
}

#[test]
fn widget_fx_modes_render_distinct_optics_with_zero_extra_draw_calls_warp() {
    let (w, h) = (320u32, 200u32);
    let mut session = HeadlessSession::new(w, h, true).expect("WARP HeadlessSession");
    let box_r = Rect::new(PhysicalPx(80.0), PhysicalPx(62.0), PhysicalPx(160.0), PhysicalPx(76.0));
    let bg_dark = Color::from_rgba8(14, 18, 28, 255);
    let bg_paper = Color::from_rgba8(246, 242, 232, 255);

    let render_one = |sess: &mut HeadlessSession,
                      clear: Color,
                      r: SdfRectPrimitive,
                      cursor: Option<Point<PhysicalPx>>,
                      fluid_t: f32|
     -> (Vec<u8>, u32) {
        let mut scene = ScenePrimitiveList::default();
        scene.clear_color = clear;
        scene.sdf_rects.push(r);
        scene.cursor_pos = cursor;
        scene.fluid_time = fluid_t;
        scene.fluid_intensity = 1.0;
        let bgra = sess
            .render_frame_bgra(&scene, ScaleFactor::new(1.0))
            .expect("render scene")
            .to_vec();
        (bgra, sess.telemetry().draw_calls_last_frame)
    };

    // 1. Ferrofluid widget: liquid-chrome high contrast + protruding spikes outside base box
    let base_f = make_rect(
        box_r,
        Color::from_rgba8(44, 54, 72, 255),
        Color::from_rgba8(140, 206, 255, 220),
        WidgetFxMode::None,
    );
    let mut fx_f = base_f;
    fx_f.widget_fx = WidgetFxMode::Ferrofluid(0.95);
    let (img_base_f, dc_base) = render_one(
        &mut session,
        bg_dark,
        base_f,
        Some(Point::new(PhysicalPx(160.0), PhysicalPx(54.0))),
        1.2,
    );
    let (img_fx_f, dc_fx_f) = render_one(
        &mut session,
        bg_dark,
        fx_f,
        Some(Point::new(PhysicalPx(160.0), PhysicalPx(54.0))),
        1.2,
    );
    assert_eq!(dc_fx_f, dc_base, "Ferrofluid widget must add 0 extra draw calls");
    let ferro_diff = avg_rgb_diff(&img_base_f, &img_fx_f, w, 72, 54, 248, 146);
    let ferro_std = luma_std_dev(&img_fx_f, w, 82, 64, 238, 136);
    assert!(
        ferro_diff > 10.0,
        "Ferrofluid widget must produce strong optical difference (got {ferro_diff})"
    );
    assert!(
        ferro_std > 12.0,
        "Ferrofluid chrome surface must have bold specular relief (std={ferro_std})"
    );

    // 2. AuroraBeam widget: glowing neon rim + outer halo + time-animated rotation
    let base_a = make_rect(
        box_r,
        Color::from_rgba8(10, 18, 36, 220),
        Color::from_rgba8(16, 245, 168, 180),
        WidgetFxMode::None,
    );
    let mut fx_a = base_a;
    fx_a.widget_fx = WidgetFxMode::AuroraBeam(0.92);
    let (img_base_a, _) = render_one(
        &mut session,
        bg_dark,
        base_a,
        Some(Point::new(PhysicalPx(160.0), PhysicalPx(62.0))),
        0.8,
    );
    let (img_fx_a1, dc_fx_a) = render_one(
        &mut session,
        bg_dark,
        fx_a,
        Some(Point::new(PhysicalPx(160.0), PhysicalPx(62.0))),
        0.8,
    );
    let (img_fx_a2, _) = render_one(&mut session, bg_dark, fx_a, None, 3.1);
    assert_eq!(dc_fx_a, dc_base, "AuroraBeam widget must add 0 extra draw calls");
    let aurora_halo_diff = avg_rgb_diff(&img_base_a, &img_fx_a1, w, 84, 54, 236, 62);
    let aurora_anim_diff = avg_rgb_diff(&img_fx_a1, &img_fx_a2, w, 74, 56, 246, 144);
    assert!(
        aurora_halo_diff > 8.0,
        "AuroraBeam must project bright outer neon halo (got {aurora_halo_diff})"
    );
    assert!(
        aurora_anim_diff > 4.0,
        "AuroraBeam must visibly rotate over fluid_t (got {aurora_anim_diff})"
    );

    // 3. XuanInk widget: paper-fiber edge + hover ink-wash outer halo
    let base_i = make_rect(
        box_r,
        Color::from_rgba8(32, 31, 29, 255),
        Color::from_rgba8(32, 31, 29, 255),
        WidgetFxMode::None,
    );
    let mut fx_i = base_i;
    fx_i.widget_fx = WidgetFxMode::XuanInk(0.90);
    let (img_base_i, _) = render_one(
        &mut session,
        bg_paper,
        base_i,
        Some(Point::new(PhysicalPx(160.0), PhysicalPx(100.0))),
        0.0,
    );
    let (img_fx_i, dc_fx_i) = render_one(
        &mut session,
        bg_paper,
        fx_i,
        Some(Point::new(PhysicalPx(160.0), PhysicalPx(100.0))),
        0.0,
    );
    assert_eq!(dc_fx_i, dc_base, "XuanInk widget must add 0 extra draw calls");
    let ink_halo_diff = avg_rgb_diff(&img_base_i, &img_fx_i, w, 86, 55, 234, 62);
    assert!(
        ink_halo_diff > 4.0,
        "XuanInk hover must radiate visible ink-wash halo (got {ink_halo_diff})"
    );

    // 4. XuanSeal widget: mottled cinnabar stamp texture + hand-carved stone edge
    let base_s = make_rect(
        box_r,
        Color::from_rgba8(180, 46, 36, 255),
        Color::from_rgba8(152, 34, 26, 255),
        WidgetFxMode::None,
    );
    let mut fx_s = base_s;
    fx_s.widget_fx = WidgetFxMode::XuanSeal(0.92);
    let (img_base_s, _) = render_one(&mut session, bg_paper, base_s, None, 0.0);
    let (img_fx_s, dc_fx_s) = render_one(&mut session, bg_paper, fx_s, None, 0.0);
    assert_eq!(dc_fx_s, dc_base, "XuanSeal widget must add 0 extra draw calls");
    let seal_diff = avg_rgb_diff(&img_base_s, &img_fx_s, w, 82, 64, 238, 136);
    let seal_std = luma_std_dev(&img_fx_s, w, 88, 70, 232, 130);
    assert!(
        seal_diff > 5.0,
        "XuanSeal must apply mottled cinnabar stamp texture (got {seal_diff})"
    );
    assert!(
        seal_std > 4.0,
        "XuanSeal interior must carry tactile mottled variance (std={seal_std})"
    );

    // 5. Batch all 4 modes together in one ScenePrimitiveList -> still 1 SDF DrawCall!
    let mut batch_scene = ScenePrimitiveList::default();
    batch_scene.clear_color = bg_dark;
    batch_scene.sdf_rects.push(fx_f);
    batch_scene.sdf_rects.push(fx_a);
    batch_scene.sdf_rects.push(fx_i);
    batch_scene.sdf_rects.push(fx_s);
    let _ = session
        .render_frame_bgra(&batch_scene, ScaleFactor::new(1.0))
        .expect("batch 4 fx");
    assert_eq!(
        session.telemetry().draw_calls_last_frame,
        dc_base,
        "All 4 WidgetFxMode variants must batch into a single SDF draw call"
    );
}
