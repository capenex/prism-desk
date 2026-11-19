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
