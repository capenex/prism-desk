use super::*;
use prism_math::{Color, Point};
use prism_renderer_d3d11::{render_headless_rgba8, PaintLayer};

#[test]
fn passthrough_hole_punches_exact_zero_rgba_over_opaque_ancestors() {
    let mut ctx = UiContext::new(ThemeId::NordicFrost);
    let pal = ctx.palette();
    let scale = ScaleFactor::new(1.5);
    let width = 600u32;
    let height = 450u32;

    // Opaque Root Canvas -> Opaque White Surface Card -> Transparent Passthrough Hole
    let root: Element = Div::col()
        .width_full()
        .height_full()
        .padding_all(24.0)
        .bg(pal.bg_canvas)
        .child(
            Div::col()
                .flex_grow(1.0)
                .padding_all(20.0)
                .radius(12.0)
                .bg(pal.bg_card)
                .border(1.0, pal.border_subtle)
                .shadow(14.0, 4.0, pal.shadow_card)
                .child(Text::new("Card Header").size(14.0).color(pal.text_primary))
                .child(
                    Div::col()
                        .flex_grow(1.0)
                        .radius(10.0)
                        .border(1.5, pal.accent_primary)
                        .passthrough_hole(true),
                ),
        )
        .into();

    let mut pipe = LayoutPipeline::new();
    let mut interaction = InteractionSystem::default();
    let mut scene = ScenePrimitiveList {
        clear_color: pal.bg_canvas,
        ..Default::default()
    };
    let mut text_engine = prism_renderer_d3d11::DirectWriteTextEngine::new().expect("dwrite");
    let vp = Size::new(PhysicalPx(width as f32), PhysicalPx(height as f32));

    let artifacts = pipe.evaluate_and_emit(
        &root,
        vp,
        scale,
        &mut ctx,
        &mut interaction,
        &mut text_engine,
        &mut scene,
    );

    assert_eq!(
        artifacts.hit_regions.passthrough_rects.len(),
        1,
        "Passthrough hit-test region must be emitted"
    );
    assert!(
        scene.punch_out_hole.is_some(),
        "ScenePrimitiveList must carry punch_out_hole"
    );

    let buf =
        render_headless_rgba8(&scene, width, height, scale, true).expect("render headless");

    let pixel_at = |x: u32, y: u32| -> [u8; 4] {
        let idx = ((y * width + x) * 4) as usize;
        [buf[idx], buf[idx + 1], buf[idx + 2], buf[idx + 3]]
    };

    assert_eq!(pixel_at(10, 10)[3], 255, "Root canvas outside hole must be opaque");
    assert_eq!(pixel_at(80, 60)[3], 255, "Card header outside hole must be opaque");
    assert_eq!(
        pixel_at(width / 2, height / 2 + 40),
        [0, 0, 0, 0],
        "Passthrough hole interior must erase opaque root & card backgrounds to exact RGBA=(0,0,0,0)"
    );
}

#[test]
fn utf8_cjk_emoji_text_input_click_ime_and_edit_never_panic() {
    let mut ctx = UiContext::new(ThemeId::NordicFrost);
    let pal = ctx.palette();
    let scale = ScaleFactor::new(1.5);
    let vp = Size::new(PhysicalPx(900.0), PhysicalPx(300.0));
    let mut pipe = LayoutPipeline::new();
    let mut interaction = InteractionSystem::default();
    let mut scene = ScenePrimitiveList::default();
    let mut text_engine = prism_renderer_d3d11::DirectWriteTextEngine::new().expect("dwrite");

    let input_id = WidgetId::from_label("cjk_stress_input");
    let sample = "双子星轻量引擎 · 点击体验中文输入法候选框紧贴光标🚀✨";

    for iter in 0..120usize {
        let root: Element = Div::col()
            .width_full()
            .height_full()
            .padding_all(20.0)
            .bg(pal.bg_canvas)
            .child(TextInput::new(input_id).default_value(sample).height(38.0))
            .into();

        scene.clear();
        let _ = pipe.evaluate_and_emit(
            &root,
            vp,
            scale,
            &mut ctx,
            &mut interaction,
            &mut text_engine,
            &mut scene,
        );

        let click_x = 10.0 + (iter as f32) * 4.3;
        let evs = [
            PlatformEvent::PointerDown {
                position: Point::new(LogicalPx(click_x), LogicalPx(38.0)),
                button: MouseButton::Left,
                modifiers: if iter % 3 == 0 {
                    Modifiers::SHIFT
                } else {
                    Modifiers::empty()
                },
            },
            PlatformEvent::PointerUp {
                position: Point::new(LogicalPx(click_x), LogicalPx(38.0)),
                button: MouseButton::Left,
                modifiers: Modifiers::empty(),
            },
            PlatformEvent::ImePreedit {
                text: "shuangzixing双子星🎯".to_string(),
                cursor_utf16: iter % 25,
            },
            PlatformEvent::ImeCommit("星辰".to_string()),
            PlatformEvent::KeyDown {
                key: KeyCode::Backspace,
                modifiers: Modifiers::empty(),
            },
            PlatformEvent::KeyDown {
                key: KeyCode::Left,
                modifiers: Modifiers::SHIFT,
            },
            PlatformEvent::KeyDown {
                key: KeyCode::Delete,
                modifiers: Modifiers::empty(),
            },
        ];
        let _ = interaction.process_events(&evs, &mut ctx, &mut text_engine, scale);
    }

    let _ = interaction.process_events(
        &[
            PlatformEvent::PointerDown {
                position: Point::new(LogicalPx(40.0), LogicalPx(38.0)),
                button: MouseButton::Left,
                modifiers: Modifiers::empty(),
            },
            PlatformEvent::PointerUp {
                position: Point::new(LogicalPx(40.0), LogicalPx(38.0)),
                button: MouseButton::Left,
                modifiers: Modifiers::empty(),
            },
            PlatformEvent::ImeCommit("双子星稳如泰山✨".to_string()),
        ],
        &mut ctx,
        &mut text_engine,
        scale,
    );
    let st = ctx.text_input(input_id, sample);
    assert!(st.text.contains("双子星稳如泰山✨"));
    assert!(st.cursor_chars <= st.char_len());
}

#[test]
fn stage1_image_svg_and_emoji_text_render_without_dark_fringes() {
    let mut ctx = UiContext::new(ThemeId::NordicFrost);
    let pal = ctx.palette();
    let scale = ScaleFactor::new(1.5);
    let width = 480u32;
    let height = 220u32;

    let mut white_bmp = Vec::with_capacity(70);
    white_bmp.extend_from_slice(b"BM");
    white_bmp.extend_from_slice(&(70u32).to_le_bytes());
    white_bmp.extend_from_slice(&0u32.to_le_bytes());
    white_bmp.extend_from_slice(&(54u32).to_le_bytes());
    white_bmp.extend_from_slice(&(40u32).to_le_bytes());
    white_bmp.extend_from_slice(&(2i32).to_le_bytes());
    white_bmp.extend_from_slice(&(-2i32).to_le_bytes());
    white_bmp.extend_from_slice(&(1u16).to_le_bytes());
    white_bmp.extend_from_slice(&(32u16).to_le_bytes());
    white_bmp.extend_from_slice(&0u32.to_le_bytes());
    white_bmp.extend_from_slice(&(16u32).to_le_bytes());
    white_bmp.extend_from_slice(&2835i32.to_le_bytes());
    white_bmp.extend_from_slice(&2835i32.to_le_bytes());
    white_bmp.extend_from_slice(&0u32.to_le_bytes());
    white_bmp.extend_from_slice(&0u32.to_le_bytes());
    for _ in 0..4 {
        white_bmp.extend_from_slice(&[255, 255, 255, 128]);
    }

    let white_svg = r##"<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="10" fill="#FFFFFF" fill-opacity="0.5"/></svg>"##;

    let root: Element = Div::col()
        .width_full()
        .height_full()
        .padding_all(16.0)
        .bg(Color::WHITE)
        .gap(10.0)
        .child(
            Text::new("Stage 1 彩色混排 🚀 ✨ 🎨 ⚡")
                .size(15.0)
                .semibold()
                .color(pal.text_primary),
        )
        .child(
            Div::row()
                .gap(12.0)
                .child(ImageSvg::image_bytes(white_bmp, 32.0, 32.0))
                .child(ImageSvg::svg(white_svg, 32.0))
                .child(ImageSvg::svg_tinted(white_svg, 24.0, pal.accent_primary)),
        )
        .into();

    let mut pipe = LayoutPipeline::new();
    let mut interaction = InteractionSystem::default();
    let mut scene = ScenePrimitiveList {
        clear_color: Color::WHITE,
        ..Default::default()
    };
    let mut text_engine = prism_renderer_d3d11::DirectWriteTextEngine::new().expect("dwrite");
    let vp = Size::new(PhysicalPx(width as f32), PhysicalPx(height as f32));

    let _ = pipe.evaluate_and_emit(
        &root,
        vp,
        scale,
        &mut ctx,
        &mut interaction,
        &mut text_engine,
        &mut scene,
    );
    assert_eq!(scene.bitmaps.len(), 3);

    let buf = render_headless_rgba8(&scene, width, height, scale, true).expect("render");
    for sample_x in [40u32, 110u32] {
        let sample_y = 95u32;
        let idx = ((sample_y * width + sample_x) * 4) as usize;
        let px = &buf[idx..idx + 4];
        assert!(
            px[0] >= 253 && px[1] >= 253 && px[2] >= 253 && px[3] == 255,
            "50% white premul bitmap/SVG over white card darkened at ({sample_x},{sample_y}): {px:?}"
        );
    }
}

#[test]
fn stage2_overlay_roots_occlude_base_text_prioritize_hit_test_and_support_hoverable() {
    let mut ctx = UiContext::new(ThemeId::NordicFrost);
    let scale = ScaleFactor::new(1.0);
    let width = 400u32;
    let height = 300u32;
    let vp = Size::new(PhysicalPx(width as f32), PhysicalPx(height as f32));

    let base_btn_id = WidgetId::from_label("base_btn");
    let hover_badge_id = WidgetId::from_label("hover_badge");
    let popup_btn_id = WidgetId::from_label("popup_btn");

    // Base tree: clickable button + hoverable badge + bright red text + passthrough hole
    let root: Element = col()
        .width_full()
        .height_full()
        .bg(Color::WHITE)
        .padding_all(12.0)
        .gap(8.0)
        .child(
            row()
                .width(200.0)
                .height(60.0)
                .bg(Color::from_rgba8(220, 38, 38, 255))
                .on_click(base_btn_id, 10)
                .child(label(
                    "BASE_TEXT_UNDER_OVERLAY_████████████",
                    22.0,
                    Color::from_rgba8(255, 0, 0, 255),
                )),
        )
        .child(
            row()
                .width(120.0)
                .height(30.0)
                .hoverable(hover_badge_id)
                .child(label("Hover Tip", 13.0, Color::BLACK)),
        )
        .child(
            Div::col()
                .width(200.0)
                .height(100.0)
                .passthrough_hole(true),
        )
        .into();

    // Overlay tree via `overlay_at` positioned at (10, 10) overlapping BOTH top caption zone AND base text/hole
    let popup_overlay: Element = overlay_at(
        Point::new(LogicalPx(10.0), LogicalPx(10.0)),
        col()
            .width(220.0)
            .height(220.0)
            .bg(Color::from_rgba8(16, 185, 129, 255))
            .on_click(popup_btn_id, 99)
            .child(label("POPUP", 14.0, Color::WHITE)),
    )
    .into();

    let mut pipe = LayoutPipeline::new();
    let mut interaction = InteractionSystem::default();
    let mut scene = ScenePrimitiveList {
        clear_color: Color::WHITE,
        ..Default::default()
    };
    let mut text_engine = prism_renderer_d3d11::DirectWriteTextEngine::new().expect("dwrite");

    let mut artifacts = pipe.evaluate_and_emit(
        &root,
        vp,
        scale,
        &mut ctx,
        &mut interaction,
        &mut text_engine,
        &mut scene,
    );
    pipe.evaluate_overlays_and_emit(
        &[popup_overlay],
        vp,
        scale,
        &mut ctx,
        &mut interaction,
        &mut text_engine,
        &mut scene,
        &mut artifacts,
    );

    // 1. Overlay primitives must emit onto PaintLayer::Overlay
    assert!(scene.sdf_rects.iter().any(|r| r.layer == PaintLayer::Overlay));
    assert!(scene.texts.iter().any(|t| t.layer == PaintLayer::Overlay));

    // 2. Overlay interactive rect at y=10 (< 46px caption height) must register as caption-interactive
    assert!(
        !artifacts.hit_regions.caption_interactive_rects.is_empty(),
        "Overlay button overlapping top 46px caption zone must not trigger HTCAPTION drag"
    );
    assert!(
        artifacts.hit_regions.passthrough_rects.is_empty(),
        "Opaque overlay covering Base passthrough hole must suppress OS click-through while open"
    );

    // 3. Hit-testing at (40, 30) hits popup_btn (tag 99), NOT base_btn (tag 10)!
    let res = interaction.process_events(
        &[
            PlatformEvent::PointerDown {
                position: Point::new(LogicalPx(40.0), LogicalPx(30.0)),
                button: MouseButton::Left,
                modifiers: Modifiers::empty(),
            },
            PlatformEvent::PointerUp {
                position: Point::new(LogicalPx(40.0), LogicalPx(30.0)),
                button: MouseButton::Left,
                modifiers: Modifiers::empty(),
            },
        ],
        &mut ctx,
        &mut text_engine,
        scale,
    );
    assert_eq!(res.actions.len(), 1);
    assert_eq!(res.actions[0].action_tag, 99);

    // 4. Hovering uncovered `hoverable` when no overlay blocks it sets `hovered_widget` without click action
    scene.clear();
    let _ = pipe.evaluate_and_emit(
        &root,
        vp,
        scale,
        &mut ctx,
        &mut interaction,
        &mut text_engine,
        &mut scene,
    );
    let hover_res = interaction.process_events(
        &[
            PlatformEvent::PointerMoved {
                position: Point::new(LogicalPx(30.0), LogicalPx(90.0)),
                modifiers: Modifiers::empty(),
            },
            PlatformEvent::PointerDown {
                position: Point::new(LogicalPx(30.0), LogicalPx(90.0)),
                button: MouseButton::Left,
                modifiers: Modifiers::empty(),
            },
            PlatformEvent::PointerUp {
                position: Point::new(LogicalPx(30.0), LogicalPx(90.0)),
                button: MouseButton::Left,
                modifiers: Modifiers::empty(),
            },
        ],
        &mut ctx,
        &mut text_engine,
        scale,
    );
    assert_eq!(ctx.hovered_widget, Some(hover_badge_id));
    assert!(hover_res.actions.is_empty());

    // 5. Pixel occlusion proof: re-emit Base + emerald Overlay and verify pixel at (60, 30) AND over hole (60, 150) is opaque emerald, NOT red Base text or transparent hole!
    scene.clear();
    let mut art2 = pipe.evaluate_and_emit(
        &root,
        vp,
        scale,
        &mut ctx,
        &mut interaction,
        &mut text_engine,
        &mut scene,
    );
    let solid_emerald = Color::from_rgba8(16, 185, 129, 255);
    let ov2: Element = overlay_at(
        Point::new(LogicalPx(10.0), LogicalPx(10.0)),
        col().width(220.0).height(220.0).bg(solid_emerald),
    )
    .into();
    pipe.evaluate_overlays_and_emit(
        &[ov2],
        vp,
        scale,
        &mut ctx,
        &mut interaction,
        &mut text_engine,
        &mut scene,
        &mut art2,
    );
    let buf = render_headless_rgba8(&scene, width, height, scale, true).expect("render overlay");
    for (sx, sy) in [(60u32, 28u32), (60u32, 150u32)] {
        let idx = ((sy * width + sx) * 4) as usize;
        let px = &buf[idx..idx + 4]; // RGBA8
        assert!(
            px[1] > 160 && px[0] < 50 && px[3] == 255,
            "Overlay emerald card must cleanly occlude Base red text and passthrough hole at ({sx},{sy}), got RGBA={px:?}"
        );
    }
}

#[test]
fn text_spans_preserves_concatenated_content_and_style_builders() {
    let accent = Color::from_rgba8(2, 132, 199, 255);
    let txt = Text::spans(vec![
        TextSpan::plain("Hello "),
        TextSpan::styled("Bold", SpanStyle::new().bold()),
        TextSpan::styled("Code", SpanStyle::new().mono().color(accent)),
        TextSpan::styled("Italic", SpanStyle::new().italic()),
    ])
    .size(15.0)
    .wrap();

    assert_eq!(txt.content, "Hello BoldCodeItalic");
    assert_eq!(txt.size, LogicalPx(15.0));
    assert!(txt.wrap);
    let spans = txt.spans.expect("spans must be present");
    assert_eq!(spans.len(), 4);
    assert!(spans[1].style.bold && !spans[1].style.italic);
    assert!(spans[2].style.mono && spans[2].style.color == Some(accent));
    assert!(spans[3].style.italic);
}

#[test]
fn variable_height_virtual_list_measures_backfills_scrolls_and_invalidates_on_width_change() {
    let mut ctx = UiContext::new(ThemeId::NordicFrost);
    let mut pipe = LayoutPipeline::new();
    let mut interaction = InteractionSystem::default();
    let mut scene = ScenePrimitiveList::default();
    let mut text_engine = prism_renderer_d3d11::DirectWriteTextEngine::new().expect("dwrite");
    let scale = ScaleFactor::new(1.0);
    let list_id = WidgetId::from_label("var_height_list");

    // 20 行：偶数行高 24px（小于预估 60px），奇数行高 72px（大于预估 60px）
    let make_root = |expand_row0: bool| -> Element {
        Div::col()
            .width_full()
            .height_full()
            .child(
                VirtualList::new_variable(list_id, 20, 60.0, move |idx| {
                    let h = if idx == 0 && expand_row0 {
                        120.0
                    } else if idx % 2 == 0 {
                        24.0
                    } else {
                        72.0
                    };
                    Div::col()
                        .height(h)
                        .child(Text::new(format!("Row {idx}")).size(13.0))
                        .into()
                })
                .height(200.0),
            )
            .into()
    };

    // 1. 首次布局（宽 400）：应测量并回填可见行，且顺延补排至填满 200px 视口
    let root1 = make_root(false);
    let vp1 = Size::new(PhysicalPx(400.0), PhysicalPx(200.0));
    let _ = pipe.evaluate_and_emit(
        &root1,
        vp1,
        scale,
        &mut ctx,
        &mut interaction,
        &mut text_engine,
        &mut scene,
    );

    let (h0, h1, h2, h3, h4, total1) = {
        let st = ctx.virtual_list(list_id);
        (
            st.height_index.height_of(0),
            st.height_index.height_of(1),
            st.height_index.height_of(2),
            st.height_index.height_of(3),
            st.height_index.height_of(4),
            st.total_height_px(),
        )
    };
    assert!((h0 - 24.0).abs() < 0.5 && (h1 - 72.0).abs() < 0.5);
    assert!((h2 - 24.0).abs() < 0.5 && (h3 - 72.0).abs() < 0.5);
    assert!((h4 - 24.0).abs() < 0.5, "row 4 must be backfilled into 200px viewport");
    assert!(total1 > 200.0);

    // 2. 动态条目变高：第 0 行由 24px 展开至 120px，总高精确增加 96px
    let root2 = make_root(true);
    scene.clear();
    let _ = pipe.evaluate_and_emit(
        &root2,
        vp1,
        scale,
        &mut ctx,
        &mut interaction,
        &mut text_engine,
        &mut scene,
    );
    let total2 = ctx.virtual_list(list_id).total_height_px();
    assert!(
        (total2 - (total1 + 96.0)).abs() < 1.0,
        "expanding row 0 from 24 to 120 must grow total height by ~96px (was {total1}, now {total2})"
    );

    // 3. 滚轮与键盘 End 应基于精确总高度计算 max_scroll
    ctx.focused_widget = Some(list_id);
    let _ = interaction.process_events(
        &[PlatformEvent::KeyDown {
            key: KeyCode::End,
            modifiers: Modifiers::default(),
        }],
        &mut ctx,
        &mut text_engine,
        scale,
    );
    let expected_max = (total2 - 200.0).max(0.0);
    assert!(
        (ctx.virtual_list(list_id).scroll_spring.target - expected_max).abs() < 1.0,
        "End key must scroll to exact variable max_scroll={expected_max}"
    );

    // 4. 宽度变化（400 -> 300）：未在当前视口内的旧测量缓存应自动失效
    ctx.virtual_list(list_id).scroll_spring.snap_to(0.0);
    // 先把第 18 行手动标记为已测量，随后缩窄视口宽度验证它被自动失效
    ctx.virtual_list(list_id)
        .height_index
        .set_measured_height(18, 99.0);
    assert!(ctx.virtual_list(list_id).height_index.is_measured(18));

    scene.clear();
    let vp_narrow = Size::new(PhysicalPx(300.0), PhysicalPx(200.0));
    let _ = pipe.evaluate_and_emit(
        &root2,
        vp_narrow,
        scale,
        &mut ctx,
        &mut interaction,
        &mut text_engine,
        &mut scene,
    );
    assert!(
        !ctx.virtual_list(list_id).height_index.is_measured(18),
        "width change must invalidate previously measured off-screen rows"
    );
    assert!(
        ctx.virtual_list(list_id).height_index.is_measured(0),
        "visible row 0 must be re-measured at the new width"
    );
}

#[test]
fn wakeup_first_frame_dt_is_clamped_to_prevent_spring_jump() {
    // 从静止休眠 5 秒后唤醒的首帧（was_animating = false），dt 必须夹紧到 <= 0.012s（精确 0.008s）
    let first_dt = compute_frame_dt_secs(5.0, false);
    assert!(first_dt <= 0.012 && (first_dt - 0.008).abs() < 1e-6);
    assert!((compute_frame_dt_secs(0.004, false) - 0.004).abs() < 1e-6);
    assert!((compute_frame_dt_secs(0.0, false) - 0.0005).abs() < 1e-6);

    // 连续动画帧（was_animating = true）正常透传 60Hz/120Hz 帧间隔并在 0.05s 封顶
    assert!((compute_frame_dt_secs(0.0166, true) - 0.0166).abs() < 1e-6);
    assert!((compute_frame_dt_secs(0.25, true) - 0.05).abs() < 1e-6);
}

#[test]
fn draggable_lifecycle_delta_focus_abort_and_click_compat() {
    let (mut ctx, mut pipe, mut inter, mut scene) = (UiContext::new(ThemeId::NordicFrost), LayoutPipeline::new(), InteractionSystem::default(), ScenePrimitiveList::default());
    let mut te = prism_renderer_d3d11::DirectWriteTextEngine::new().expect("dwrite");
    let (scale, vp, id) = (ScaleFactor::new(1.0), Size::new(PhysicalPx(300.0), PhysicalPx(120.0)), WidgetId::from_label("drag_box"));
    let root: Element = col().width_full().height_full().padding_all(10.0)
        .child(Div::new().width(100.0).height(40.0).on_drag(id, 77).on_click(id, 88).cursor(CursorIcon::ColResize)).into();
    let _ = pipe.evaluate_and_emit(&root, vp, scale, &mut ctx, &mut inter, &mut te, &mut scene);
    let pt = |x, y| Point::new(LogicalPx(x), LogicalPx(y));
    let down = |p| PlatformEvent::PointerDown { position: p, button: MouseButton::Left, modifiers: Modifiers::empty() };
    let mv = |p| PlatformEvent::PointerMoved { position: p, modifiers: Modifiers::empty() };
    let up = |p| PlatformEvent::PointerUp { position: p, button: MouseButton::Left, modifiers: Modifiers::empty() };
    // 1. 短按不动：触发 Start + End 且兼容 click_tag=88，光标 ColResize
    let r1 = inter.process_events(&[down(pt(30.0, 25.0))], &mut ctx, &mut te, scale);
    assert!(ctx.is_captured(id) && inter.current_cursor(&ctx) == CursorIcon::ColResize);
    assert_eq!(r1.drags.len(), 1);
    assert_eq!((r1.drags[0].phase, r1.drags[0].drag_tag, r1.drags[0].total_delta), (DragPhase::Start, 77, (0.0, 0.0)));
    let r2 = inter.process_events(&[up(pt(30.0, 25.0))], &mut ctx, &mut te, scale);
    assert!(!ctx.is_captured(id) && r2.drags[0].phase == DragPhase::End && r2.actions.len() == 1 && r2.actions[0].action_tag == 88);
    // 2. 拖拽超阈值：Start -> Move -> Move -> End，校验 delta/total_delta，不误触发 click
    let r3 = inter.process_events(&[down(pt(20.0, 20.0)), mv(pt(35.0, 25.0)), mv(pt(50.0, 30.0)), up(pt(50.0, 30.0))], &mut ctx, &mut te, scale);
    assert_eq!(r3.drags.len(), 4);
    assert_eq!((r3.drags[1].phase, r3.drags[1].delta, r3.drags[1].total_delta), (DragPhase::Move, (15.0, 5.0), (15.0, 5.0)));
    assert_eq!((r3.drags[2].delta, r3.drags[2].total_delta, r3.drags[3].phase), ((15.0, 5.0), (30.0, 10.0), DragPhase::End));
    assert!(r3.actions.is_empty() && (r3.drags[0].target_rect.width.0 - 100.0).abs() < 0.5);
    // 3. FocusChanged(false) 强行中断并释放捕获
    let r4 = inter.process_events(&[down(pt(25.0, 25.0)), mv(pt(40.0, 25.0)), PlatformEvent::FocusChanged(false)], &mut ctx, &mut te, scale);
    assert!(!ctx.is_captured(id) && r4.drags.last().map(|d| (d.phase, d.total_delta)) == Some((DragPhase::End, (15.0, 0.0))));
}
