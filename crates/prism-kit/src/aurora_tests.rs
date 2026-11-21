//! `prism_kit::aurora` 组件库单元测试

use super::*;
use prism_core::ThemeId;

#[test]
fn aurora_mood_roundtrip_and_backdrop_params() {
    for (i, mood) in AuroraMood::ALL.iter().copied().enumerate() {
        assert_eq!(mood.id(), i as u8);
        assert_eq!(AuroraMood::from_id(i as u8), mood);
        assert!(!mood.label().is_empty());

        let bd = mood.scene_backdrop(1.25);
        assert_eq!(bd.aurora_mesh, 1.0);
        assert_eq!(bd.aurora_mood, mood.id());
        assert!((bd.aurora_speed - 1.25).abs() < 1e-5);
        assert_eq!(bd.window_opacity, 1.0);
        assert!(bd.saturation_boost >= 1.15);
    }

    // 校验三套高动态色盘主色已切换为翡翠青绿 / 生物荧光青 / 丝绸玫粉
    assert_eq!(
        AuroraMood::MidnightAurora.swatches()[0],
        Color::from_rgba8(16, 245, 168, 255)
    );
    assert_eq!(
        AuroraMood::DeepOcean.swatches()[0],
        Color::from_rgba8(20, 241, 217, 255)
    );
    assert_eq!(
        AuroraMood::SunsetGlow.swatches()[0],
        Color::from_rgba8(255, 77, 141, 255)
    );

    // 非法速度与越界编号自动安全钳制
    assert_eq!(AuroraMood::from_id(99), AuroraMood::MidnightAurora);
    let clamped = AuroraMood::SunsetGlow.scene_backdrop(f32::NAN);
    assert_eq!(clamped.aurora_speed, 1.0);
    let hi = AuroraMood::DeepOcean.scene_backdrop(99.0);
    assert_eq!(hi.aurora_speed, 4.0);
}

#[test]
fn aurora_widgets_assemble_cleanly() {
    let mut ctx = UiContext::new(ThemeId::InkNight);
    let card = aurora_card(AuroraMood::MidnightAurora, 24.0);
    assert!(card.glass_strength > 0.8);
    assert!(card.specular_rim > 0.8);

    let pill = aurora_pill_button(
        &mut ctx,
        WidgetId(101),
        1,
        "流动中",
        Some(KitIcon::Sparkles),
        AuroraMood::MidnightAurora,
        true,
    );
    assert_eq!(pill.action_tag, Some(1));
    assert!((pill.liquid_lens - 0.42).abs() < 1e-4);

    let pill_idle = aurora_pill_button(
        &mut ctx,
        WidgetId(104),
        4,
        "重设",
        None,
        AuroraMood::MidnightAurora,
        false,
    );
    assert_eq!(pill_idle.liquid_lens, 0.0);

    let circle = aurora_icon_circle(
        &mut ctx,
        WidgetId(102),
        2,
        KitIcon::Play,
        52.0,
        true,
        AuroraMood::SunsetGlow,
    );
    assert_eq!(circle.action_tag, Some(2));
    assert!(circle.liquid_lens > 0.2);

    let wave = aurora_wave_progress(
        WidgetId(103),
        3,
        &AuroraWaveProps {
            progress: 0.42,
            phase_secs: 1.8,
            playing: true,
            mood: AuroraMood::MidnightAurora,
            height_px: 58.0,
        },
    );
    assert_eq!(wave.drag_tag, Some(3));
    assert_eq!(wave.children.len(), 1);

    let switcher = aurora_mood_switcher(&mut ctx, AuroraMood::DeepOcean, 200, 10);
    assert_eq!(switcher.children.len(), 3);
}
