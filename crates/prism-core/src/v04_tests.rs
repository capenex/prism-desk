use super::*;
use prism_math::Color;
use prism_renderer_d3d11::render_headless_rgba8;

#[test]
fn text_spans_emits_rich_text_primitive_and_renders_alongside_plain_text_on_warp() {
    let mut ctx = UiContext::new(ThemeId::NordicFrost);
    let pal = ctx.palette();
    let scale = ScaleFactor::new(1.25);
    let width = 560u32;
    let height = 240u32;
    let vp = Size::new(PhysicalPx(width as f32), PhysicalPx(height as f32));

    let code_color = pal.accent_primary;
    let root: Element = Div::col()
        .width_full()
        .height_full()
        .padding_all(18.0)
        .gap(12.0)
        .bg(Color::WHITE)
        .child(
            Text::new("Plain Text Run · 兼容旧通路")
                .size(14.0)
                .semibold()
                .color(pal.text_primary),
        )
        .child(
            Text::spans(vec![
                TextSpan::plain("支持 "),
                TextSpan::styled("加粗强调", SpanStyle::new().bold()),
                TextSpan::plain("、"),
                TextSpan::styled("斜体注释", SpanStyle::new().italic()),
                TextSpan::plain(" 与 "),
                TextSpan::styled("cargo test --workspace", SpanStyle::new().mono().color(code_color)),
                TextSpan::plain(" 混排换行 🚀✨"),
            ])
            .size(14.0)
            .color(pal.text_primary)
            .wrap(),
        )
        .into();

    let mut pipe = LayoutPipeline::new();
    let mut interaction = InteractionSystem::default();
    let mut scene = ScenePrimitiveList {
        clear_color: Color::WHITE,
        ..Default::default()
    };
    let mut text_engine = prism_renderer_d3d11::DirectWriteTextEngine::new().expect("dwrite");

    let _ = pipe.evaluate_and_emit(
        &root,
        vp,
        scale,
        &mut ctx,
        &mut interaction,
        &mut text_engine,
        &mut scene,
    );

    assert_eq!(scene.texts.len(), 1, "Plain Text must stay on scene.texts");
    assert_eq!(
        scene.rich_texts.len(),
        1,
        "Text::spans must emit into scene.rich_texts"
    );
    let rt = &scene.rich_texts[0];
    assert_eq!(rt.spans.len(), 7);
    assert!(rt.spans[1].style.bold && !rt.spans[1].style.italic);
    assert!(rt.spans[3].style.italic);
    assert!(rt.spans[5].style.mono && rt.spans[5].style.color == Some(code_color));
    assert!(rt.max_logical_width.is_some());

    let rgba =
        render_headless_rgba8(&scene, width, height, scale, true).expect("WARP headless render");
    let non_white = rgba
        .chunks_exact(4)
        .filter(|px| px[0] < 245 || px[1] < 245 || px[2] < 245)
        .count();
    assert!(
        non_white > 120,
        "Both plain and rich text runs must rasterize visible ink on WARP (got {non_white} px)"
    );
}

#[test]
fn system_theme_query_and_event_bridge_work_end_to_end() {
    let live = query_system_theme();
    let translated = HostIoRuntime::translate_platform_event(
        &PlatformEvent::SystemThemeChanged(live),
        false,
    );
    assert_eq!(translated, Some(AppEvent::SystemThemeChanged(live)));
}

#[test]
fn v07_borderless_text_input_zero_inner_box_focus_query_and_hover_sheen_emit() {
    let mut ctx = UiContext::new(ThemeId::NordicFrost);
    let scale = ScaleFactor::new(1.25);
    let vp = Size::new(PhysicalPx(640.0), PhysicalPx(240.0));
    let id_explicit = WidgetId::from_label("v07_borderless_explicit");
    let id_alpha_zero = WidgetId::from_label("v07_borderless_alpha_zero");

    let ti_explicit = TextInput::new(id_explicit)
        .borderless()
        .placeholder("无边框胶囊输入框")
        .flex_grow(1.0)
        .height(36.0);
    let ti_alpha_zero = TextInput::new(id_alpha_zero)
        .style_colors(
            Color::TRANSPARENT,
            Color::TRANSPARENT,
            Color::TRANSPARENT,
            Color::from_rgba8(17, 37, 52, 255),
            Color::from_rgba8(100, 116, 139, 255),
            Color::from_rgba8(2, 132, 199, 255),
        )
        .placeholder("零透明描边输入框")
        .flex_grow(1.0)
        .height(36.0);

    assert!(!ctx.is_focused(id_explicit));
    assert!(!ti_explicit.is_focused(&ctx));
    ctx.focused_widget = Some(id_explicit);
    assert!(ctx.is_focused(id_explicit));
    assert!(ti_explicit.is_focused(&ctx));

    // 外层悬浮胶囊（开启 hover_sheen）包裹两个无边框 TextInput：只应产出 1 个外层胶囊 SDF + 1 个窄光标条，0 框中框！
    let capsule_style = BoxStyle::new()
        .bg(Color::from_rgba8(255, 255, 255, 210))
        .radius(18.0)
        .border(1.0, Color::from_rgba8(2, 132, 199, 180))
        .backdrop_glass(0.92)
        .specular_rim(0.28)
        .hover_sheen(0.75);

    let root: Element = Div::row()
        .width_full()
        .height(48.0)
        .padding_xy(10.0, 6.0)
        .gap(8.0)
        .apply(&capsule_style)
        .child(ti_explicit)
        .child(ti_alpha_zero)
        .into();

    let mut pipe = LayoutPipeline::new();
    let mut interaction = InteractionSystem::default();
    let mut scene = ScenePrimitiveList::default();
    let mut text_engine = prism_renderer_d3d11::DirectWriteTextEngine::new().expect("dwrite");

    let _ = pipe.evaluate_and_emit(
        &root,
        vp,
        scale,
        &mut ctx,
        &mut interaction,
        &mut text_engine,
        &mut scene,
    );

    // 1. 外层胶囊成功下发 hover_sheen
    assert!(
        (scene.sdf_rects[0].hover_sheen - 0.75).abs() < 1e-5,
        "BoxStyle::hover_sheen must propagate to SdfRectPrimitive"
    );

    // 2. 聚焦状态下除最外层胶囊和窄竖光标条（width <= 4px）外，严禁出现任何输入框内框/焦点内阴影 SDF！
    let inner_boxes: Vec<_> = scene
        .sdf_rects
        .iter()
        .skip(1)
        .filter(|r| r.rect.width.0 > 4.0)
        .collect();
    assert!(
        inner_boxes.is_empty(),
        "Borderless TextInput must emit ZERO inner box/border/shadow SDF instances, found: {:?}",
        inner_boxes
    );
    assert_eq!(
        scene.sdf_rects.len(),
        2,
        "Expected only outer capsule + focused caret bar, got {} SDF rects",
        scene.sdf_rects.len()
    );
}
