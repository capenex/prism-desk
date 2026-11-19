//! L3 设计系统全量单元测试（几何护栏 / 4 大预设家族 / ThemeEngine 动效 / 语法高亮 / 6 大 Recipes）

use crate::motion::{
    ClickPulseState, SpringValue, TabSlideState, ThemeEngine, ThemeRippleState,
    CLICK_PULSE_DURATION_SECS,
};
use crate::recipes::{
    agent_bubble, agent_markdown_body, appearance_popover, appearance_popover_tabbed, ghost_button,
    ghost_icon_button, primary_button, prompt_composer, search_input, secondary_button,
    segmented_tabs, segmented_tabs_sliding, sidebar_file_row, syntax_code_block, user_bubble,
    AppearanceActions, AppearanceEvent, AppearanceTab, CodeBlockProps, ComposerProps, TabItem,
};
use std::sync::Arc;
use crate::syntax::{
    highlight_code_block, highlight_code_block_by_hint, highlight_code_line,
    highlight_numbered_preview, CodeLang,
};
use crate::theme::{
    apply_visual_tuning, ContrastProfile, GlassTier, LiuliPalette, MetricsTokens, StylePreset,
    VisualTuning, BLUR_PRESETS_PX, CONTRAST_RANGE, EDGE_REFRACTION_RANGE, MAX_BLUR_RADIUS_PX,
    MIN_BLUR_RADIUS_PX, PANEL_OPACITY_RANGE, SATURATION_RANGE, TEXT_CONTRAST_RANGE,
};
use prism_core::{ImageSvg, ThemeId, UiContext, VectorIcon, WidgetId};
use prism_math::{Color, PhysicalPx, Point};

#[test]
fn metrics_concentric_radii_and_descender_safe_row_height() {
    let m = MetricsTokens::SHADCN;
    assert_eq!(m.radius_sm, 6.0);
    assert_eq!(m.radius_md, 8.0);
    assert_eq!(m.radius_lg, 12.0);
    assert_eq!(m.radius_xl, 14.0);
    assert_eq!(m.control_sm, 28.0);
    assert_eq!(m.control_md, 32.0);
    assert_eq!(m.tab_thumb_radius(), 7.0);
    assert_eq!(m.composer_btn_radius(), 8.0);
    assert_eq!(MetricsTokens::concentric(10.0, 3.0), 7.0);
    assert_eq!(MetricsTokens::concentric(4.0, 6.0), 0.0);

    // 防止 DirectWrite 下伸部裁剪
    assert!(MetricsTokens::min_text_row_height(10.0) >= 22.0);
    assert!(MetricsTokens::min_text_row_height(12.5) >= 24.0);
    assert!(MetricsTokens::min_text_row_height(16.0) >= 29.0);
}

#[test]
fn all_fifteen_liuli_combinations_lock_mode_a_and_zero_chalk_border() {
    for pal in LiuliPalette::ALL {
        for tier in GlassTier::ALL {
            let preset = StylePreset::Liuli {
                palette: pal,
                tier,
            };
            assert!(preset.is_glass());
            let theme = preset.resolve(None);
            assert!(theme.is_glass);
            assert_eq!(theme.surface.window_opacity, 1.0);
            let bd = theme.backdrop().expect("liuli preset must have backdrop");
            assert_eq!(bd.window_opacity, 1.0);
            assert_eq!(bd.blur_radius_px, tier.blur_radius_px());
            assert_eq!(theme.surface.blur_radius_px, tier.blur_radius_px());

            if theme.is_light {
                assert_eq!(theme.surface.user_rim, 0.0, "light liuli user bubble must have 0 chalk rim");
                assert!(theme.semantic.user_bubble_border.a <= 0.125);
                assert!(theme.semantic.agent_bubble_border.a <= 0.045);
                assert!(theme.semantic.hairline.a <= 0.03);
                assert!(theme.semantic.bubble_shadow.a <= 0.09);
                assert_eq!(theme.semantic.status_success, Color::from_rgba8(15, 138, 95, 255));
            } else {
                assert!(theme.surface.user_rim <= 0.12);
                assert!(theme.surface.specular_rim <= 0.20);
                assert!(theme.semantic.hairline.a <= 0.05);
                assert_eq!(theme.semantic.user_bubble_fg, Color::from_rgba8(238, 246, 255, 255));
                assert_eq!(theme.semantic.status_success, Color::from_rgba8(52, 211, 153, 255));
            }
            assert!(theme.surface.hover_sheen >= 0.45 && theme.surface.hover_sheen <= 0.60);
        }
    }

    // blur_override 严格钳制在 10..=36px
    let clamped_low = StylePreset::default().resolve(Some(2.0));
    let clamped_high = StylePreset::default().resolve(Some(99.0));
    assert_eq!(clamped_low.surface.blur_radius_px, MIN_BLUR_RADIUS_PX);
    assert_eq!(clamped_high.surface.blur_radius_px, MAX_BLUR_RADIUS_PX);
}

#[test]
fn all_three_solid_presets_have_no_backdrop_and_zero_glass_overhead() {
    let solids = StylePreset::all_solid_presets();
    assert_eq!(solids.len(), 3);
    assert_eq!(solids[0], StylePreset::NordicClean);
    assert_eq!(solids[1], StylePreset::InkMinimal);
    assert_eq!(solids[2], StylePreset::KyotoPaper);

    for preset in solids {
        assert!(!preset.is_glass());
        assert_eq!(preset.default_blur_px(), 0.0);
        let theme = preset.resolve(Some(24.0));
        assert!(!theme.is_glass);
        assert!(theme.backdrop().is_none(), "solid preset must keep backdrop=None (2 DrawCalls)");
        assert_eq!(theme.surface.window_opacity, 1.0);
        assert_eq!(theme.surface.glass_strength, 0.0);
        assert_eq!(theme.surface.hover_sheen, 0.0);
        assert_eq!(theme.surface.specular_rim, 0.0);
        assert_eq!(theme.surface.user_rim, 0.0);
        let md = theme.inline_md_style();
        assert_eq!(md.base_color, theme.semantic.text_primary);
        assert_eq!(md.code_color, theme.semantic.code_inline_fg);
    }

    assert!(StylePreset::NordicClean.is_light());
    assert!(!StylePreset::InkMinimal.is_light());
    assert!(StylePreset::KyotoPaper.is_light());
}

#[test]
fn style_preset_cli_parser_covers_all_four_families_and_aliases() {
    assert_eq!(StylePreset::from_cli_name("nordic-clean"), Some(StylePreset::NordicClean));
    assert_eq!(StylePreset::from_cli_name("ink-minimal"), Some(StylePreset::InkMinimal));
    assert_eq!(StylePreset::from_cli_name("linear"), Some(StylePreset::InkMinimal));
    assert_eq!(StylePreset::from_cli_name("kyoto-paper"), Some(StylePreset::KyotoPaper));
    assert_eq!(StylePreset::from_cli_name("washi"), Some(StylePreset::KyotoPaper));
    assert_eq!(
        StylePreset::from_cli_name("liuli:ice-sky:airy"),
        Some(StylePreset::Liuli {
            palette: LiuliPalette::IceSky,
            tier: GlassTier::Airy,
        })
    );
    assert_eq!(
        StylePreset::from_cli_name("sakura-day"),
        Some(StylePreset::Liuli {
            palette: LiuliPalette::SakuraDay,
            tier: GlassTier::Balanced,
        })
    );
    assert_eq!(StylePreset::from_cli_name("non-existent-theme"), None);
}

#[test]
fn theme_engine_ripple_converges_to_zero_and_handles_blur_tier_switches() {
    let mut engine = ThemeEngine::new(StylePreset::NordicClean);
    assert!(!engine.needs_animation_frame());
    assert!(engine.backdrop().is_none());
    assert!(engine.theme_transition().is_none());

    let origin = Point::new(PhysicalPx(960.0), PhysicalPx(32.0));
    engine.switch_preset(
        StylePreset::Liuli {
            palette: LiuliPalette::IceSky,
            tier: GlassTier::Balanced,
        },
        Some(origin),
    );
    assert!(engine.needs_animation_frame());
    assert!(engine.backdrop().is_some());

    // 首帧 capture_prev == true，推进后进入 running，460ms 后归零停泵
    assert!(engine.tick(0.008));
    let spec0 = engine.theme_transition().expect("capture frame spec");
    assert!(spec0.capture_prev && spec0.progress == 0.0 && spec0.origin == origin);

    assert!(engine.tick(0.016));
    let spec1 = engine.theme_transition().expect("running spec");
    assert!(!spec1.capture_prev && spec1.progress > 0.0 && spec1.progress < 0.1);

    for _ in 0..40 {
        engine.tick(0.016);
    }
    assert!(!engine.needs_animation_frame());
    assert!(engine.theme_transition().is_none());

    // 切到纯色再调节模糊半径，自动恢复上次琉璃色阶并钳制范围
    engine.switch_preset(StylePreset::KyotoPaper, None);
    assert!(!engine.preset().is_glass());
    engine.set_blur(28.0);
    assert!(engine.preset().is_glass());
    assert_eq!(engine.effective_blur_px(), 28.0);
    engine.set_tier(GlassTier::Airy);
    assert_eq!(engine.effective_blur_px(), 12.0);
    assert_eq!(engine.blur_override(), None);

    // 弹簧收敛测试
    let mut spring = SpringValue::panel(0.0);
    spring.set_target(296.0);
    assert!(spring.is_active());
    for _ in 0..180 {
        spring.advance(0.008);
    }
    assert!(!spring.is_active());
    assert_eq!(spring.value(), 296.0);

    let mut ripple = ThemeRippleState::default();
    assert!(!ripple.is_active());
    ripple.trigger(origin, Color::WHITE);
    assert!(ripple.is_active());
}

#[test]
fn syntax_highlighter_covers_all_languages_and_edge_cases() {
    let theme = StylePreset::InkMinimal.resolve(None);
    let syn = &theme.syntax;

    // Rust + UTF-8 注释
    let rs = "pub fn render_ui(w: f32) -> u32 { // 中文渲染🚀\n    let x = 42;\n    \"ok\".len() as u32\n}";
    let rs_spans = highlight_code_block(rs, CodeLang::Rust, syn);
    let joined: String = rs_spans.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(joined, rs);
    assert!(rs_spans.iter().any(|s| s.text == "fn" && s.style.color == Some(syn.keyword)));
    assert!(rs_spans.iter().any(|s| s.text == "render_ui" && s.style.color == Some(syn.function)));
    assert!(rs_spans.iter().any(|s| s.text == "42" && s.style.color == Some(syn.number)));
    assert!(rs_spans.iter().any(|s| s.text == "\"ok\"" && s.style.color == Some(syn.string)));
    assert!(rs_spans.iter().any(|s| s.text.contains("中文渲染🚀") && s.style.color == Some(syn.comment)));

    // JSON 键名 keyword vs 值 string / number
    let json = r#"{"name": "prism", "version": 8, "glass": true}"#;
    let json_spans = highlight_code_line(json, CodeLang::Json, syn);
    let json_joined: String = json_spans.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(json_joined, json);
    assert!(json_spans.iter().any(|s| s.text == "\"name\"" && s.style.color == Some(syn.keyword)));
    assert!(json_spans.iter().any(|s| s.text == "\"prism\"" && s.style.color == Some(syn.string)));
    assert!(json_spans.iter().any(|s| s.text == "8" && s.style.color == Some(syn.number)));
    assert!(json_spans.iter().any(|s| s.text == "true" && s.style.color == Some(syn.keyword)));

    // JS/TS 模板字符串与块注释
    let ts = "export const greet = (n: string) => `hi ${n}`; /* note */";
    let ts_spans = highlight_code_block_by_hint(ts, "app.ts", syn);
    let ts_joined: String = ts_spans.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(ts_joined, ts);
    assert!(ts_spans.iter().any(|s| s.text == "export" && s.style.color == Some(syn.keyword)));
    assert!(ts_spans.iter().any(|s| s.text == "/* note */" && s.style.color == Some(syn.comment)));

    // TOML 带行号预览 + 边界未闭合引号不 panic
    let prev = " 1 | [package]\n 2 | name = \"prism-kit\"\n... (more)";
    let prev_spans = highlight_numbered_preview(prev, Some("Cargo.toml"), syn, theme.semantic.text_muted);
    assert!(prev_spans.iter().any(|s| s.text == "[package]" && s.style.color == Some(syn.keyword)));

    for edge in ["", "\"unterminated\\", "'x", "/** unclosed", "中文标识符_123"] {
        let spans = highlight_code_line(edge, CodeLang::Plain, syn);
        let back: String = spans.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(back, edge);
    }
}

#[test]
fn all_six_recipes_and_appearance_actions_build_cleanly_across_presets() {
    let mut ctx = UiContext::new(ThemeId::InkNight);
    let actions = AppearanceActions::from_base(9000);

    for preset in [
        StylePreset::default(),
        StylePreset::NordicClean,
        StylePreset::InkMinimal,
        StylePreset::KyotoPaper,
    ] {
        let engine = ThemeEngine::new(preset);
        engine.sync_ui_context(&mut ctx);
        let theme = engine.theme().clone();

        let _tabs = segmented_tabs(
            &ctx,
            &theme,
            &[
                TabItem {
                    id: WidgetId::from_label("t1"),
                    action_tag: 1,
                    label: "预览",
                    active: true,
                },
                TabItem {
                    id: WidgetId::from_label("t2"),
                    action_tag: 2,
                    label: "遥测",
                    active: false,
                },
            ],
        );
        let _ghost = ghost_button(&ctx, &theme, WidgetId::from_label("g1"), 3, "外观", true);
        let _ghost_ic = ghost_icon_button(
            &ctx,
            &theme,
            WidgetId::from_label("g2"),
            4,
            ImageSvg::icon(VectorIcon::Sun, 14.0, theme.semantic.text_primary),
            "日间",
            false,
        );
        let _sec = secondary_button(&ctx, &theme, WidgetId::from_label("s1"), 5, "复制", false);
        let _pri = primary_button(&ctx, &theme, WidgetId::from_label("p1"), 6, "保存", None);
        let _search = search_input(&ctx, &theme, WidgetId::from_label("q1"), "过滤文件...");
        let _row = sidebar_file_row(
            &ctx,
            &theme,
            WidgetId::from_label("r1"),
            7,
            "crates/prism-kit/src/lib.rs",
            Some("312L"),
            true,
        );
        let _composer = prompt_composer(
            &ctx,
            &theme,
            &ComposerProps {
                input_id: WidgetId::from_label("c_in"),
                send_btn_id: WidgetId::from_label("c_send"),
                send_action_tag: 8,
                placeholder: "输入指令...",
                send_label: "发送",
                attachment_label: Some("已附加 @lib.rs"),
                clear_attachment_id: Some(WidgetId::from_label("c_rm")),
                clear_attachment_tag: Some(9),
            },
        );
        let _ub = user_bubble(&theme, "请帮我检查 `Cargo.toml`", Some("@Cargo.toml · 刚刚"));
        let code_card = syntax_code_block(
            &ctx,
            &theme,
            &CodeBlockProps {
                lang: "rust",
                title: "demo.rs",
                code: "pub fn main() { println!(\"ok\"); }",
                copy_btn_id: WidgetId::from_label("cp1"),
                copy_action_tag: 10,
                copy_label: "复制",
            },
        );
        let _ab = agent_bubble(
            &theme,
            Some("Prism Coder"),
            Some("120ms · ~64 tok"),
            vec![agent_markdown_body(&theme, "已完成 **检查**。"), code_card.into()],
        );
        let _pop = appearance_popover(&ctx, &engine, 1.0, &actions);
    }

    // 验证 AppearanceActions 全路径分发
    let mut engine = ThemeEngine::default();
    assert_eq!(
        actions.handle_action(actions.solid_kyoto_paper, &mut engine, None),
        Some(AppearanceEvent::PresetChanged(StylePreset::KyotoPaper))
    );
    assert_eq!(engine.preset(), StylePreset::KyotoPaper);
    assert_eq!(
        actions.handle_action(actions.tier_frosted, &mut engine, None),
        Some(AppearanceEvent::TierChanged(GlassTier::Frosted))
    );
    assert!(engine.preset().is_glass());
    assert_eq!(
        actions.handle_action(actions.blur_preset_base + BLUR_PRESETS_PX[1], &mut engine, None),
        Some(AppearanceEvent::BlurChanged(18.0))
    );
    assert_eq!(
        actions.handle_action(actions.close_popover, &mut engine, None),
        Some(AppearanceEvent::ClosePopover)
    );
    assert_eq!(actions.handle_action(123456, &mut engine, None), None);
}

#[test]
fn spring_presets_converge_decisively_without_long_tail() {
    let dt_120hz = 1.0 / 120.0;

    let mut panel = SpringValue::panel(0.0);
    panel.set_target(296.0);
    let mut panel_frames = 0u32;
    while panel.advance(dt_120hz) && panel_frames < 200 {
        panel_frames += 1;
    }
    assert!(!panel.is_active());
    assert_eq!(panel.value(), 296.0);
    assert!(
        panel_frames <= 75,
        "panel spring should settle decisively <= 75 frames @120Hz, got {panel_frames}"
    );

    let mut pop = SpringValue::popover(0.0);
    pop.set_target(1.0);
    let mut pop_frames = 0u32;
    while pop.advance(dt_120hz) && pop_frames < 200 {
        pop_frames += 1;
    }
    assert!(!pop.is_active());
    assert_eq!(pop.value(), 1.0);
    assert!(
        pop_frames <= 55,
        "popover spring should settle decisively <= 55 frames @120Hz, got {pop_frames}"
    );

    let mut ent = SpringValue::entrance(18.0);
    ent.set_target(0.0);
    let mut ent_frames = 0u32;
    while ent.advance(dt_120hz) && ent_frames < 200 {
        ent_frames += 1;
    }
    assert!(!ent.is_active());
    assert_eq!(ent.value(), 0.0);
    assert!(
        ent_frames <= 60,
        "entrance spring should settle decisively <= 60 frames @120Hz, got {ent_frames}"
    );
}

#[test]
fn click_pulse_state_lifecycle_and_retrigger() {
    let mut pulse = ClickPulseState::default();
    assert!(!pulse.is_active());
    assert!(pulse.current_params().is_none());
    assert!(!pulse.advance(0.016));

    // 极弱强度不激活
    let pt = Point::new(PhysicalPx(120.0), PhysicalPx(80.0));
    pulse.trigger(pt, Color::WHITE, 0.0);
    assert!(!pulse.is_active());

    // 正常触发并在 280ms 内平滑推进至结束
    pulse.trigger(pt, Color::from_rgba8(56, 189, 248, 255), 0.85);
    assert!(pulse.is_active());
    let (o0, p0, _, s0) = pulse.current_params().expect("initial pulse params");
    assert_eq!(o0, pt);
    assert_eq!(p0, 0.0);
    assert!((s0 - 0.85).abs() < 1e-5);

    assert!(pulse.advance(0.05));
    let (_, p1, _, _) = pulse.current_params().expect("mid pulse params");
    assert!((p1 - 0.05 / CLICK_PULSE_DURATION_SECS).abs() < 1e-4);

    // 中途再次触发重置 progress
    let pt2 = Point::new(PhysicalPx(300.0), PhysicalPx(200.0));
    pulse.trigger(pt2, Color::WHITE, 0.6);
    let (o2, p2, _, _) = pulse.current_params().expect("retriggered pulse params");
    assert_eq!(o2, pt2);
    assert_eq!(p2, 0.0);

    for _ in 0..10 {
        pulse.advance(0.04);
    }
    assert!(!pulse.is_active());
    assert!(pulse.current_params().is_none());
}

#[test]
fn tab_slide_state_tracks_retarget_and_snap() {
    let mut tab = TabSlideState::new(0);
    assert!(!tab.is_active());
    assert_eq!(tab.value(), 0.0);
    assert_eq!(tab.target_index(), 0);

    tab.set_index(2);
    assert!(tab.is_active());
    assert_eq!(tab.target_index(), 2);
    assert!(tab.advance(0.016));
    assert!(tab.value() > 0.0 && tab.value() < 2.0);

    let mut frames = 0u32;
    while tab.advance(1.0 / 120.0) && frames < 200 {
        frames += 1;
    }
    assert!(!tab.is_active());
    assert_eq!(tab.value(), 2.0);
    assert!(frames <= 65, "tab slide should settle quickly, got {frames}");

    tab.snap_index(1);
    assert!(!tab.is_active());
    assert_eq!(tab.value(), 1.0);
    assert_eq!(tab.target_index(), 1);
}

#[test]
fn theme_engine_wallpaper_slot_and_appearance_wallpaper_actions() {
    let mut engine = ThemeEngine::default();
    assert!(!engine.has_custom_wallpaper());
    assert_eq!(engine.custom_wallpaper_key(), 0);
    assert!(engine.custom_wallpaper_bytes().is_none());

    let bytes: Arc<[u8]> = Arc::from([1u8, 2, 3, 4]);
    engine.set_custom_wallpaper(42, Some(bytes.clone()));
    assert!(engine.has_custom_wallpaper());
    assert_eq!(engine.custom_wallpaper_key(), 42);
    assert_eq!(engine.custom_wallpaper_bytes().as_deref(), Some(&[1u8, 2, 3, 4][..]));

    // 传入 None 自动清空槽位
    engine.set_custom_wallpaper(99, None);
    assert!(!engine.has_custom_wallpaper());
    assert_eq!(engine.custom_wallpaper_key(), 0);

    // 验证 AppearanceActions 壁纸 tag 分配与分发无冲突
    let actions = AppearanceActions::from_base(9000);
    assert_eq!(actions.clear_wallpaper, 9015);
    assert_eq!(actions.pick_wallpaper, 9050);
    for px in BLUR_PRESETS_PX {
        assert_ne!(actions.blur_preset_base + px, actions.clear_wallpaper);
        assert_ne!(actions.blur_preset_base + px, actions.pick_wallpaper);
    }

    assert_eq!(
        actions.handle_action(actions.pick_wallpaper, &mut engine, None),
        Some(AppearanceEvent::PickWallpaperRequested)
    );

    engine.set_custom_wallpaper(77, Some(bytes));
    assert!(engine.has_custom_wallpaper());
    assert_eq!(
        actions.handle_action(actions.clear_wallpaper, &mut engine, None),
        Some(AppearanceEvent::WallpaperCleared)
    );
    assert!(!engine.has_custom_wallpaper());
    assert_eq!(engine.custom_wallpaper_key(), 0);

    // 验证 segmented_tabs_sliding（固定宽度物理滑块 + 动态宽度交叉渐变 + 空项边界）
    let ctx = UiContext::new(ThemeId::InkNight);
    let theme = engine.theme().clone();
    let items = [
        TabItem { id: WidgetId::from_label("st0"), action_tag: 1, label: "清透", active: true },
        TabItem { id: WidgetId::from_label("st1"), action_tag: 2, label: "平衡", active: false },
        TabItem { id: WidgetId::from_label("st2"), action_tag: 3, label: "浓霜", active: false },
    ];
    let _fixed = segmented_tabs_sliding(&ctx, &theme, &items, 0.65, Some(268.0));
    let _fluid = segmented_tabs_sliding(&ctx, &theme, &items, 1.35, None);
    let _empty = segmented_tabs_sliding(&ctx, &theme, &[], 0.0, Some(200.0));
    let _pop_with_wp = appearance_popover(&ctx, &engine, 1.0, &actions);
}

#[test]
fn visual_tuning_clamp_apply_and_dual_tab_appearance_actions() {
    let clamped = VisualTuning {
        contrast: 9.9,
        saturation: -2.0,
        panel_opacity: f32::NAN,
        text_contrast: 0.1,
        edge_refraction: 5.0,
    }
    .clamped();
    assert_eq!(clamped.contrast, CONTRAST_RANGE.1);
    assert_eq!(clamped.saturation, SATURATION_RANGE.0);
    assert_eq!(clamped.panel_opacity, VisualTuning::default().panel_opacity);
    assert!(clamped.panel_opacity >= PANEL_OPACITY_RANGE.0 && clamped.panel_opacity <= PANEL_OPACITY_RANGE.1);
    assert_eq!(clamped.text_contrast, TEXT_CONTRAST_RANGE.0);
    assert_eq!(clamped.edge_refraction, EDGE_REFRACTION_RANGE.1);

    // 验证浅色/深色主题下文字对比锐度、面板浓度钳制与底图光学参数同步
    let mut light_t = StylePreset::Liuli { palette: LiuliPalette::IceSky, tier: GlassTier::Balanced }.resolve(None);
    let orig_text_r = light_t.semantic.text_primary.r;
    apply_visual_tuning(&mut light_t, VisualTuning {
        contrast: 1.40,
        saturation: 1.60,
        panel_opacity: 0.40,
        text_contrast: 1.45,
        edge_refraction: 1.80,
    });
    assert!(light_t.semantic.text_primary.r <= orig_text_r, "Light text_contrast must deepen ink");
    assert!(light_t.semantic.agent_bubble_bg.a >= 0.18 && light_t.semantic.agent_bubble_bg.a <= 0.98);
    let bd = light_t.backdrop().expect("liuli backdrop");
    assert_eq!(bd.saturation_boost, 1.60);
    assert_eq!(bd.refraction_scale, 1.80);
    assert_eq!(bd.contrast_boost, 1.40);

    // 验证纯色预设不引入玻璃开销且保持 root_bg 不透明
    let mut solid_t = StylePreset::InkMinimal.resolve(None);
    apply_visual_tuning(&mut solid_t, VisualTuning::default());
    assert!(solid_t.backdrop().is_none());
    assert_eq!(solid_t.semantic.root_bg.a, 1.0);
    assert_eq!(solid_t.surface.hover_sheen, 0.0);

    // 验证 ThemeEngine + AppearanceActions 全调参路径与复制文本
    let mut engine = ThemeEngine::default();
    let actions = AppearanceActions::from_base(9000);
    assert_eq!(actions.handle_action(actions.tab_tuning, &mut engine, None), Some(AppearanceEvent::TabChanged(AppearanceTab::Tuning)));
    assert_eq!(actions.handle_action(actions.tab_presets, &mut engine, None), Some(AppearanceEvent::TabChanged(AppearanceTab::Presets)));
    let c0 = engine.tuning().contrast;
    assert!(matches!(actions.handle_action(actions.contrast_inc, &mut engine, None), Some(AppearanceEvent::TuningChanged(_))));
    assert!(engine.tuning().contrast > c0);
    assert!(matches!(actions.handle_action(actions.sat_inc, &mut engine, None), Some(AppearanceEvent::TuningChanged(_))));
    assert!(matches!(actions.handle_action(actions.opacity_dec, &mut engine, None), Some(AppearanceEvent::TuningChanged(_))));
    assert!(matches!(actions.handle_action(actions.text_inc, &mut engine, None), Some(AppearanceEvent::TuningChanged(_))));
    assert!(matches!(actions.handle_action(actions.refract_inc, &mut engine, None), Some(AppearanceEvent::TuningChanged(_))));
    let copy_ev = actions.handle_action(actions.copy_tuning, &mut engine, None);
    let Some(AppearanceEvent::CopyTuningRequested(summary)) = copy_ev else {
        panic!("expected CopyTuningRequested");
    };
    assert!(summary.contains("contrast=") && summary.contains("saturation=") && summary.contains("edge_refraction="));
    assert_eq!(actions.handle_action(actions.reset_tuning, &mut engine, None), Some(AppearanceEvent::TuningChanged(VisualTuning::default())));
    assert_eq!(engine.tuning(), VisualTuning::default());

    let ctx = UiContext::new(ThemeId::InkNight);
    let _tabbed_presets = appearance_popover_tabbed(&ctx, &engine, 1.0, AppearanceTab::Presets, 0.0, 1.0, &actions);
    let _tabbed_tuning = appearance_popover_tabbed(&ctx, &engine, 1.0, AppearanceTab::Tuning, 1.0, 1.0, &actions);
    engine.switch_preset(StylePreset::NordicClean, None);
    let _solid_presets = appearance_popover_tabbed(&ctx, &engine, 1.0, AppearanceTab::Presets, 0.0, 1.0, &actions);
    let _solid_tuning = appearance_popover_tabbed(&ctx, &engine, 1.0, AppearanceTab::Tuning, 1.0, 1.0, &actions);
}

#[test]
fn contrast_profiles_match_specs_cli_parser_and_appearance_actions() {
    assert_eq!(VisualTuning::default(), ContrastProfile::Medium.tuning());
    assert_eq!(VisualTuning::from_profile(ContrastProfile::Soft), VisualTuning {
        contrast: 0.96, saturation: 1.05, panel_opacity: 0.94, text_contrast: 1.00, edge_refraction: 0.95,
    });
    assert_eq!(VisualTuning::from_profile(ContrastProfile::Medium), VisualTuning {
        contrast: 1.06, saturation: 1.16, panel_opacity: 0.98, text_contrast: 1.08, edge_refraction: 1.10,
    });
    assert_eq!(VisualTuning::from_profile(ContrastProfile::High), VisualTuning {
        contrast: 1.18, saturation: 1.28, panel_opacity: 1.00, text_contrast: 1.15, edge_refraction: 1.20,
    });
    for p in ContrastProfile::ALL {
        assert_eq!(VisualTuning::from_profile(p).matching_profile(), Some(p));
        assert_eq!(ContrastProfile::from_cli_name(p.slug()), Some(p));
        assert_eq!(ContrastProfile::from_cli_name(p.label()), Some(p));
    }
    assert_eq!(ContrastProfile::from_cli_name("MEDIUM"), Some(ContrastProfile::Medium));
    assert_eq!(ContrastProfile::from_cli_name("invalid"), None);

    let mut engine = ThemeEngine::default();
    let actions = AppearanceActions::from_base(9000);
    assert!(actions.profile_high < 9096);
    assert_eq!(engine.contrast_profile(), Some(ContrastProfile::Medium));
    assert!(engine.tuning_copy_text().contains("profile=medium"));
    assert_eq!(
        actions.handle_action(actions.profile_high, &mut engine, None),
        Some(AppearanceEvent::TuningChanged(ContrastProfile::High.tuning()))
    );
    assert_eq!(engine.contrast_profile(), Some(ContrastProfile::High));
    assert!(engine.tuning_copy_text().contains("profile=high"));

    assert_eq!(
        actions.handle_action(actions.profile_soft, &mut engine, None),
        Some(AppearanceEvent::TuningChanged(ContrastProfile::Soft.tuning()))
    );
    assert_eq!(engine.contrast_profile(), Some(ContrastProfile::Soft));
    engine.step_contrast(0.05);
    assert_eq!(engine.contrast_profile(), None);
    assert!(engine.tuning_copy_text().contains("profile=custom"));
}
