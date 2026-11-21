//! WARP 离线 GPU 像素与物理场单测：
//! 1. `InkCapillary` 宣纸纤维各向异性毛细扩散、清水水晕外扩、干墨沉淀、朱砂分色与 `clear` 清纸归零；
//! 2. `ps_backdrop_blit` 宣纸底纹 + 徽墨 / 朱砂红实时着色验证；
//! 3. `ferrofluid_stage` 3D Rosensweig 磁尖刺 + 液态铬银水银金属桥像素高反差实测 + 旧模式零回归。

use crate::fluid_sim::{FluidFieldSim, FLUID_GRID_SIZE};
use crate::*;
use prism_math::{Color, Corners, PhysicalPx, Rect, ScaleFactor};

#[test]
fn ink_capillary_spread_deposit_tint_and_clear_warp() {
    let gpu = GpuDeviceContext::create(true).expect("WARP GPU");
    let mut sim = FluidFieldSim::new(&gpu.device).expect("FluidFieldSim");
    let idx = |x: usize, y: usize| y * (FLUID_GRID_SIZE as usize) + x;

    // 1. 中心落一滴徽墨（黑）
    let mut inp = FluidFieldInput {
        enabled: true,
        dt_secs: 1.0 / 60.0,
        impulse_uv: Some([0.50, 0.50]),
        impulse_strength: 1.45,
        impulse_radius_uv: 0.042,
        fog_strength: 0.0,
        sim_mode: FluidSimMode::InkCapillary,
        ink_wetness: 1.15,
        ink_dry_rate: 0.55,
        ink_tint: 0.0,
        ..Default::default()
    };
    let (dc, active) = sim
        .prepare_and_step(&gpu, Some(&inp), None, 1200, 700, 0.016)
        .expect("ink drop 1");
    assert_eq!(dc, 1);
    assert!(active);

    let f1 = sim.readback_field_f32(&gpu).expect("readback f1");
    let wet_c1 = f1[idx(64, 64)][0];
    let dry_c1 = f1[idx(64, 64)][2];
    assert!(wet_c1 > 0.5, "Initial ink drop must inject wet ink (got {wet_c1})");
    assert!(f1[idx(76, 64)][0] < 0.02, "Outer paper must start clean before diffusion");

    // 2. 左侧落一滴朱砂红印泥（ink_tint = 1.0）
    inp.impulse_uv = Some([0.22, 0.50]);
    inp.impulse_strength = 1.25;
    inp.impulse_radius_uv = 0.032;
    inp.ink_tint = 1.0;
    let _ = sim
        .prepare_and_step(&gpu, Some(&inp), None, 1200, 700, 0.032)
        .expect("cinnabar drop");

    // 3. 步进 70 帧：验证湿墨外渗、水晕外圈、干墨沉淀增长，且黑墨与朱砂不串色
    inp.impulse_uv = None;
    inp.impulse_strength = 0.0;
    inp.ink_tint = 0.0;
    for step in 0..70u32 {
        let _ = sim
            .prepare_and_step(&gpu, Some(&inp), None, 1200, 700, 0.05 + step as f32 / 60.0)
            .expect("capillary step");
    }
    let f2 = sim.readback_field_f32(&gpu).expect("readback f2");
    let dry_c2 = f2[idx(64, 64)][2];
    let wet_ring = (f2[idx(64, 72)][0] + f2[idx(64, 72)][2])
        .max(f2[idx(69, 64)][0] + f2[idx(69, 64)][2]);
    let water_outer = f2[idx(64, 76)][1].max(f2[idx(71, 64)][1]);
    let black_tint = f2[idx(64, 64)][3];
    let red_tint = f2[idx(28, 64)][3];

    assert!(
        dry_c2 > dry_c1 + 0.15,
        "Wet ink must deposit into permanent dry_pigment ({dry_c1} -> {dry_c2})"
    );
    assert!(
        wet_ring > 0.05,
        "Capillary diffusion must spread ink into outer fiber ring (got {wet_ring})"
    );
    assert!(
        water_outer > 0.03,
        "Water halo must wick outward ahead of pigment (got {water_outer})"
    );
    assert!(
        black_tint < 0.08 && red_tint > 0.65,
        "Cinnabar tint must stay isolated from Huizhou black blot (black={black_tint}, red={red_tint})"
    );

    // 4. clear=true 一键换新宣纸归零
    inp.clear = true;
    let _ = sim
        .prepare_and_step(&gpu, Some(&inp), None, 1200, 700, 1.5)
        .expect("clear paper");
    let f_clr = sim.readback_field_f32(&gpu).expect("readback cleared");
    let max_val = f_clr
        .iter()
        .flat_map(|px| px.iter().copied())
        .fold(0.0f32, f32::max);
    assert!(max_val < 0.001, "clear=true must wipe entire Xuan paper field (max={max_val})");
}

#[test]
fn xuan_paper_and_ferrofluid_render_warp() {
    let (w, h) = (360u32, 220u32);
    let mut session = HeadlessSession::new(w, h, true).expect("WARP HeadlessSession");

    // A. 宣纸底纹 + 中心黑墨 + 右侧朱砂红像素着色验证
    let xuan_bg = SceneBackdrop {
        base_top: Color::from_rgba8(246, 242, 232, 255),
        base_bottom: Color::from_rgba8(239, 232, 216, 255),
        orb_a: Color::TRANSPARENT,
        orb_b: Color::TRANSPARENT,
        orb_c: Color::TRANSPARENT,
        blur_radius_px: 12.0,
        grain_strength: 0.0,
        window_opacity: 1.0,
        ..Default::default()
    };

    let mut scene = ScenePrimitiveList::default();
    scene.backdrop = Some(xuan_bg);
    scene.fluid_field = Some(FluidFieldInput {
        enabled: true,
        dt_secs: 1.0 / 60.0,
        impulse_uv: Some([0.35, 0.50]),
        impulse_strength: 1.7,
        impulse_radius_uv: 0.065,
        sim_mode: FluidSimMode::InkCapillary,
        ink_wetness: 1.0,
        ink_dry_rate: 0.5,
        ink_tint: 0.0,
        ..Default::default()
    });
    let _ = session.render_frame_bgra(&scene, ScaleFactor::new(1.0)).expect("drop black");

    if let Some(ref mut f) = scene.fluid_field {
        f.impulse_uv = Some([0.70, 0.50]);
        f.impulse_strength = 1.7;
        f.impulse_radius_uv = 0.060;
        f.ink_tint = 1.0;
    }
    let _ = session.render_frame_bgra(&scene, ScaleFactor::new(1.0)).expect("drop red");

    if let Some(ref mut f) = scene.fluid_field {
        f.impulse_uv = None;
        f.impulse_strength = 0.0;
        f.ink_tint = 0.0;
    }
    for _ in 0..18 {
        let _ = session.render_frame_bgra(&scene, ScaleFactor::new(1.0)).expect("step xuan");
    }
    let bgra = session.render_frame_bgra(&scene, ScaleFactor::new(1.0)).expect("final xuan");
    let px = |x: u32, y: u32| -> (u8, u8, u8) {
        let o = ((y * w + x) * 4) as usize;
        (bgra[o + 2], bgra[o + 1], bgra[o])
    };

    let (pr, pg, pb) = px(20, 20);
    assert!(
        pr > 215 && pg > 205 && pb > 185 && pr >= pb + 8,
        "Clean Xuan paper must be warm ivory (got rgb=({pr},{pg},{pb}))"
    );
    let (br, bg, bb) = px((w as f32 * 0.35) as u32, h / 2);
    assert!(
        br < 110 && bg < 110 && bb < 110,
        "Huizhou ink blot must stain paper dark (got rgb=({br},{bg},{bb}))"
    );
    let (rr, rg, rb) = px((w as f32 * 0.70) as u32, h / 2);
    assert!(
        rr > rb.saturating_add(45) && rr > rg.saturating_add(40),
        "Cinnabar drop must render mineral vermilion red (got rgb=({rr},{rg},{rb}))"
    );

    // B. 液态水银磁流体舞台（主磁流体团 + 磁力卫星珠 + 3D Rosensweig 尖刺）
    let mut f_scene = ScenePrimitiveList::default();
    f_scene.clear_color = Color::from_rgba8(14, 17, 23, 255);
    f_scene.fluid_time = 1.6;
    f_scene.fluid_intensity = 1.0;
    f_scene.cursor_pos = Some(prism_math::Point::new(PhysicalPx(235.0), PhysicalPx(95.0)));
    let mut mb = MetaballFieldSpec {
        count: 3,
        smooth_k_px: 44.0,
        tension: 0.72,
        ferrofluid_spike_amp: 1.45,
        orbs: [MetaballOrb::default(); MAX_METABALLS],
    };
    mb.orbs[0] = MetaballOrb {
        center_px: [155.0, 112.0],
        radius_px: [52.0, 48.0],
    };
    mb.orbs[1] = MetaballOrb {
        center_px: [222.0, 102.0],
        radius_px: [22.0, 20.0],
    };
    mb.orbs[2] = MetaballOrb {
        center_px: [112.0, 134.0],
        radius_px: [18.0, 17.0],
    };
    f_scene.metaball_field = Some(mb);
    f_scene.sdf_rects.push(SdfRectPrimitive {
        layer: PaintLayer::Base,
        rect: Rect::new(PhysicalPx(0.0), PhysicalPx(0.0), PhysicalPx(w as f32), PhysicalPx(h as f32)),
        clip: Rect::new(PhysicalPx(0.0), PhysicalPx(0.0), PhysicalPx(w as f32), PhysicalPx(h as f32)),
        radii: Corners::default(),
        fill_top: Color::TRANSPARENT,
        fill_bottom: Color::TRANSPARENT,
        border_color: Color::TRANSPARENT,
        border_width: PhysicalPx(0.0),
        shadow_color: Color::from_rgba8(0, 0, 0, 150),
        shadow_blur: PhysicalPx(22.0),
        shadow_offset_y: PhysicalPx(10.0),
        immune_to_punch_hole: true,
        glass_strength: 1.0,
        specular_rim: 1.0,
        hover_sheen: 0.9,
        liquid_lens: 1.0,
        liquid_metaball_stage: false,
        ferrofluid_stage: true,
        widget_fx: WidgetFxMode::None,
    });

    let f_bgra = session
        .render_frame_bgra(&f_scene, ScaleFactor::new(1.0))
        .expect("render ferrofluid");

    // 校验磁流体内部存在高反差镜面高光与暗黑曜石谷底（立体 Rosensweig 尖刺质感）+ 液桥中点非背景色
    let mut min_lum = 255u32;
    let mut max_lum = 0u32;
    for y in 74..150 {
        for x in 115..195 {
            let o = ((y * w + x) * 4) as usize;
            let lum = (f_bgra[o + 2] as u32 * 3 + f_bgra[o + 1] as u32 * 6 + f_bgra[o] as u32) / 10;
            min_lum = min_lum.min(lum);
            max_lum = max_lum.max(lum);
        }
    }
    assert!(
        max_lum > 140 && max_lum.saturating_sub(min_lum) > 95,
        "Ferrofluid must exhibit high-contrast liquid-chrome highlights & obsidian valleys (min={min_lum}, max={max_lum})"
    );
    // 液桥中点 (194, 108) 必须被融合水银像素覆盖（显著区别于纯暗底色 rgb(14,17,23)）
    let mid_o = ((108 * w + 194) * 4) as usize;
    let mid_diff = (f_bgra[mid_o + 2] as i32 - 14).abs()
        + (f_bgra[mid_o + 1] as i32 - 17).abs()
        + (f_bgra[mid_o] as i32 - 23).abs();
    assert!(
        mid_diff > 20,
        "Ferrofluid smooth-min magnetic bridge midpoint must be shaded (diff={mid_diff})"
    );
}
