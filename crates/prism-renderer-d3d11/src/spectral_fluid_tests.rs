//! WARP 离线物理验证单测：
//! 1. GPU 128×128 2D 阻尼波动方程步进、外扩传播与冷凝水雾沉积/边缘热蒸发 + 禁用时 0 显存/0 DrawCall
//! 2. 7 波段确定性光谱柯西色散（白光竖条经凸液滴产生真实 R/G/B 棱镜色散分离）
//! 3. Smooth-Min 双水滴隐式液桥像素真实存在性（中点缝隙非空且折射底层色彩）

use crate::fluid_sim::{FluidFieldSim, FLUID_GRID_SIZE};
use crate::*;
use prism_math::{Color, Corners, LogicalPx, PhysicalPx, Rect, ScaleFactor};

#[test]
fn fluid_field_2d_wave_propagation_and_condensation_evaporation_warp() {
    let gpu = GpuDeviceContext::create(true).expect("WARP GPU");
    let mut sim = FluidFieldSim::new(&gpu.device).expect("FluidFieldSim");

    // 1. 默认禁用态：零显存分配、零 DrawCall
    assert!(!sim.has_allocated_field());
    let (dc_off, active_off) = sim
        .prepare_and_step(&gpu, None, None, 960, 600, 0.0)
        .expect("idle step");
    assert_eq!(dc_off, 0);
    assert!(!active_off);
    assert!(!sim.has_allocated_field());

    // 2. 中心注入高斯波动冲量 + 冷凝水雾
    let mut inp = FluidFieldInput {
        enabled: true,
        dt_secs: 1.0 / 60.0,
        pointer_uv: Some([0.5, 0.5]),
        pointer_speed: 0.8,
        impulse_uv: Some([0.5, 0.5]),
        impulse_strength: 1.8,
        impulse_radius_uv: 0.04,
        fog_strength: 1.4,
        clear: false,
        ..Default::default()
    };
    let (dc_1, active_1) = sim
        .prepare_and_step(&gpu, Some(&inp), None, 960, 600, 0.016)
        .expect("impulse step");
    assert_eq!(dc_1, 1);
    assert!(active_1);
    assert!(sim.has_allocated_field());

    let f1 = sim.readback_field_f32(&gpu).expect("readback f1");
    let idx = |x: usize, y: usize| y * (FLUID_GRID_SIZE as usize) + x;
    let center_h1 = f1[idx(64, 64)][0].abs();
    let ring_h1 = f1[idx(82, 64)][0].abs();
    let center_fog1 = f1[idx(64, 64)][2];
    assert!(center_h1 > 0.25, "Center impulse must displace wave_h (got {center_h1})");
    assert!(ring_h1 < 0.02, "Outer ring must start calm before wave arrives (got {ring_h1})");
    assert!(center_fog1 > 0.05, "Pointer must deposit condensation fog (got {center_fog1})");

    // 3. 持续多帧沉积雾气后移开鼠标，观察波前外扩至外环 + 冷凝水雾随时间蒸发衰减
    inp.impulse_uv = None;
    inp.impulse_strength = 0.0;
    for step in 1..18 {
        let _ = sim
            .prepare_and_step(&gpu, Some(&inp), None, 960, 600, step as f32 / 60.0)
            .expect("deposit step");
    }
    let f_peak = sim.readback_field_f32(&gpu).expect("readback peak");
    let fog_peak = f_peak[idx(64, 64)][2];
    let ring_h_wave = f_peak[idx(76, 64)][0].abs().max(f_peak[idx(78, 64)][0].abs());
    assert!(
        ring_h_wave > 0.015,
        "2D wave front must propagate outward to ring (got {ring_h_wave})"
    );
    assert!(fog_peak > 0.45, "Fog should accumulate to visible density (got {fog_peak})");

    // 移开指针步进 140 帧（~2.33s）：边缘应显著优先蒸发，中心浓度亦明显下降
    inp.pointer_uv = None;
    inp.fog_strength = 0.0;
    for step in 0..140 {
        let _ = sim
            .prepare_and_step(&gpu, Some(&inp), None, 960, 600, 0.3 + step as f32 / 60.0)
            .expect("evap step");
    }
    let f_evap = sim.readback_field_f32(&gpu).expect("readback evap");
    let fog_after = f_evap[idx(64, 64)][2];
    let fog_edge = f_evap[idx(72, 64)][2];
    assert!(
        fog_after < fog_peak * 0.72,
        "Condensation fog must evaporate over time (peak={fog_peak}, after={fog_after})"
    );
    assert!(
        fog_edge <= fog_after,
        "Edge fog must evaporate at least as fast as core (edge={fog_edge}, core={fog_after})"
    );

    // 4. 关闭物理场后立即自动释放 256 KB 乒乓显存
    let (dc_rel, active_rel) = sim
        .prepare_and_step(&gpu, None, None, 960, 600, 3.0)
        .expect("release step");
    assert_eq!(dc_rel, 0);
    assert!(!active_rel);
    assert!(!sim.has_allocated_field());
}

#[test]
fn spectral_7band_cauchy_dispersion_and_smooth_min_metaball_bridge_warp() {
    let (w, h) = (440u32, 260u32);
    let scale = ScaleFactor::new(1.0);
    let clip = Rect::<PhysicalPx>::from_xywh(0.0, 0.0, w as f32, h as f32);

    // 高对比白光条纹穿过两滴水滴的中间缝隙，用于同时检验 7 波段彩虹色散 + Smooth-Min 液桥存在性！
    let mut base_scene = ScenePrimitiveList {
        clear_color: Color::from_rgba8(11, 15, 23, 255),
        backdrop: Some(SceneBackdrop {
            base_top: Color::from_rgba8(11, 15, 23, 255),
            base_bottom: Color::from_rgba8(18, 24, 36, 255),
            refraction_scale: 1.65,
            saturation_boost: 1.12,
            contrast_boost: 1.04,
            curved_glass: 0.0,
            ..Default::default()
        }),
        fluid_time: 0.5,
        fluid_intensity: 0.8,
        ..Default::default()
    };
    // 底层高亮纯白竖条（x = 212..228，正好横穿双水滴液桥中点 x = 220）
    base_scene.sdf_rects.push(SdfRectPrimitive {
        layer: PaintLayer::Base,
        rect: Rect::<PhysicalPx>::from_xywh(212.0, 40.0, 16.0, 180.0),
        clip,
        fill_top: Color::WHITE,
        fill_bottom: Color::WHITE,
        ..Default::default()
    });
    // 另一条高亮纯白竖条位于左水滴弧面边缘（x = 138..146），用于检验 7 波段色散 R/B 通道分离
    base_scene.sdf_rects.push(SdfRectPrimitive {
        layer: PaintLayer::Base,
        rect: Rect::<PhysicalPx>::from_xywh(138.0, 40.0, 8.0, 180.0),
        clip,
        fill_top: Color::WHITE,
        fill_bottom: Color::WHITE,
        ..Default::default()
    });

    // 构造两颗物理间距 24px 的独立球体：A=(156,130,r=52), B=(284,130,r=52)
    // 中点 (220,130) 距 A 边缘 12px、距 B 边缘 12px，严格不在任何单球内部！
    // 当 smooth_k = 144px 时：smin(12, 12, 144) = 12 - 144/6 = -12px < 0 -> 形成 24px 宽实心液桥！
    let mut orbs = [MetaballOrb::default(); MAX_METABALLS];
    orbs[0] = MetaballOrb {
        center_px: [156.0, 130.0],
        radius_px: [52.0, 42.0],
    };
    orbs[1] = MetaballOrb {
        center_px: [284.0, 130.0],
        radius_px: [52.0, 42.0],
    };

    let mut bridged_scene = base_scene.clone();
    bridged_scene.metaball_field = Some(MetaballFieldSpec {
        count: 2,
        smooth_k_px: 144.0,
        tension: 0.35,
        ferrofluid_spike_amp: 0.0,
        orbs,
    });
    bridged_scene.sdf_rects.push(SdfRectPrimitive {
        layer: PaintLayer::Overlay,
        rect: clip,
        clip,
        radii: Corners::all(LogicalPx(0.0)).to_physical_clamped(scale, clip),
        fill_top: Color::from_rgba8(236, 248, 255, 16),
        fill_bottom: Color::from_rgba8(192, 224, 240, 8),
        shadow_color: Color::from_rgba8(0, 4, 12, 160),
        shadow_blur: PhysicalPx(18.0),
        shadow_offset_y: PhysicalPx(7.0),
        glass_strength: 0.99,
        specular_rim: 0.96,
        hover_sheen: 0.85,
        liquid_lens: 1.0,
        liquid_metaball_stage: true,
        ..Default::default()
    });

    // 无融合对照组（smooth_k = 2.0 -> 中点缝隙无液桥）
    let mut split_scene = bridged_scene.clone();
    if let Some(mb) = split_scene.metaball_field.as_mut() {
        mb.smooth_k_px = 2.0;
    }

    let bridged_px = render_headless_rgba8(&bridged_scene, w, h, scale, true).expect("bridged");
    let split_px = render_headless_rgba8(&split_scene, w, h, scale, true).expect("split");

    // 验证 1：液桥中点区 (x=206..234, y=118..142) 相比分离态有显著折射与光学玻璃变化
    let mut bridge_changed = 0usize;
    let mut max_bridge_diff = 0u8;
    for y in 118..142 {
        for x in 206..234 {
            let i = ((y * w + x) * 4) as usize;
            let d = bridged_px[i]
                .abs_diff(split_px[i])
                .max(bridged_px[i + 1].abs_diff(split_px[i + 1]))
                .max(bridged_px[i + 2].abs_diff(split_px[i + 2]));
            if d >= 10 {
                bridge_changed += 1;
            }
            max_bridge_diff = max_bridge_diff.max(d);
        }
    }
    assert!(
        bridge_changed > 120 && max_bridge_diff > 35,
        "Smooth-Min liquid bridge must render refracted glass across gap (changed={bridge_changed}, max_diff={max_bridge_diff})"
    );

    // 验证 2：7 波段柯西色散——白光条纹在弯曲玻璃边缘处产生真实非零 R-B 棱镜色差
    let mut max_chroma_spread = 0u8;
    for y in 92..168 {
        for x in 108..236 {
            let i = ((y * w + x) * 4) as usize;
            let spread = bridged_px[i].abs_diff(bridged_px[i + 2]);
            max_chroma_spread = max_chroma_spread.max(spread);
        }
    }
    assert!(
        max_chroma_spread >= 18,
        "7-band Cauchy dispersion must separate R/B spectrum across white edge (max |R-B|={max_chroma_spread})"
    );
}
