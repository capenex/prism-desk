//! Milestone 3 单元测试：多行文本框 `TextArea` + 只读正文/代码块划词选中 `SelectableText`

use super::*;
use prism_math::{Color, Point};
use prism_renderer_d3d11::DirectWriteTextEngine;

#[test]
fn text_input_state_multiline_vs_singleline_newline_handling() {
    let mut single = TextInputState::new("hello");
    single.insert_str("a\r\nb\rc\nd");
    assert_eq!(single.text, "helloabcd");

    let mut multi = TextInputState::new("L1");
    multi.multiline = true;
    multi.insert_str("\r\nL2\rL3\nL4");
    assert_eq!(multi.text, "L1\nL2\nL3\nL4");
}

#[test]
fn multiline_textarea_keyboard_drag_selection_and_wheel_scroll() {
    let mut ctx = UiContext::new(ThemeId::InkNight);
    let pal = ctx.palette();
    let scale = ScaleFactor::new(1.0);
    let vp = Size::new(PhysicalPx(600.0), PhysicalPx(400.0));
    let mut pipe = LayoutPipeline::new();
    let mut interaction = InteractionSystem::default();
    let mut scene = ScenePrimitiveList::default();
    let mut text_engine = DirectWriteTextEngine::new().expect("DirectWriteTextEngine");

    let ta_id = WidgetId::from_label("m3_textarea_test");
    let initial = "第一行 Prism GPU 渲染\n短\n第三行较长文本验证跨行 Up/Down 列记忆与滚动\n第四行\n第五行\n第六行\n第七行";

    let build_root = || -> Element {
        Div::col()
            .width_full()
            .height_full()
            .padding_all(16.0)
            .bg(pal.bg_canvas)
            .child(
                TextInput::new(ta_id)
                    .multiline(true)
                    .default_value(initial)
                    .font_size(14.0)
                    .width(360.0)
                    .height(92.0),
            )
            .into()
    };

    let root = build_root();
    let artifacts = pipe.evaluate_and_emit(
        &root,
        vp,
        scale,
        &mut ctx,
        &mut interaction,
        &mut text_engine,
        &mut scene,
    );
    assert!(artifacts.active_ime_caret.is_none());

    let ta_rect = interaction
        .hit_targets
        .iter()
        .find(|h| h.id == ta_id)
        .expect("textarea hit target")
        .rect;

    // 1. 鼠标按下第一行中段并向下拖动到第三行 -> 形成真实跨行选区
    let drag_start = Point::new(LogicalPx(ta_rect.x.0 + 48.0), LogicalPx(ta_rect.y.0 + 18.0));
    let drag_end = Point::new(LogicalPx(ta_rect.x.0 + 110.0), LogicalPx(ta_rect.y.0 + 58.0));
    interaction.process_events(
        &[
            PlatformEvent::PointerDown {
                position: drag_start,
                button: MouseButton::Left,
                modifiers: Modifiers::empty(),
            },
            PlatformEvent::PointerMoved {
                position: drag_end,
                modifiers: Modifiers::empty(),
            },
            PlatformEvent::PointerUp {
                position: drag_end,
                button: MouseButton::Left,
                modifiers: Modifiers::empty(),
            },
        ],
        &mut ctx,
        &mut text_engine,
        scale,
    );

    assert_eq!(ctx.focused_widget, Some(ta_id));
    let selected = ctx
        .text_inputs
        .get(&ta_id)
        .and_then(|s| s.selected_text())
        .expect("drag must select multiline text");
    assert!(
        selected.contains('\n'),
        "multiline drag selection should span across newline, got: {selected:?}"
    );

    // 重新发射场景应产出多条选区 SDF 矩形与激活 IME 光标坐标
    scene.clear();
    let base_sdf_before = scene.sdf_rects.len();
    let artifacts = pipe.evaluate_and_emit(
        &root,
        vp,
        scale,
        &mut ctx,
        &mut interaction,
        &mut text_engine,
        &mut scene,
    );
    assert!(artifacts.active_ime_caret.is_some());
    assert!(
        scene.sdf_rects.len() >= base_sdf_before + 4,
        "expected outer box + >=2 selection rects + caret bar, got {}",
        scene.sdf_rects.len()
    );

    // 2. Ctrl+Home -> 行首，End -> 当前逻辑行尾，Enter -> 插入新行
    interaction.process_events(
        &[
            PlatformEvent::KeyDown {
                key: KeyCode::Home,
                modifiers: Modifiers::CTRL,
            },
            PlatformEvent::KeyDown {
                key: KeyCode::End,
                modifiers: Modifiers::empty(),
            },
            PlatformEvent::KeyDown {
                key: KeyCode::Enter,
                modifiers: Modifiers::empty(),
            },
            PlatformEvent::CharInput('X'),
        ],
        &mut ctx,
        &mut text_engine,
        scale,
    );
    let text_after_enter = ctx.text_inputs.get(&ta_id).expect("state").text.clone();
    assert!(
        text_after_enter.starts_with("第一行 Prism GPU 渲染\nX\n短"),
        "unexpected text after End + Enter + 'X': {text_after_enter:?}"
    );

    // 3. Up / Down 跨短行保留 preferred_caret_x，Shift+Down 扩选
    interaction.process_events(
        &[
            PlatformEvent::KeyDown {
                key: KeyCode::Home,
                modifiers: Modifiers::CTRL,
            },
            PlatformEvent::KeyDown {
                key: KeyCode::End,
                modifiers: Modifiers::empty(),
            },
            PlatformEvent::KeyDown {
                key: KeyCode::Down,
                modifiers: Modifiers::empty(),
            },
            PlatformEvent::KeyDown {
                key: KeyCode::Down,
                modifiers: Modifiers::SHIFT,
            },
        ],
        &mut ctx,
        &mut text_engine,
        scale,
    );
    let st = ctx.text_inputs.get(&ta_id).expect("state");
    assert!(st.preferred_caret_x.is_some());
    assert!(
        st.selected_range().is_some(),
        "Shift+Down must extend selection"
    );

    // 4. MouseWheel 垂直滚动且在下次布局重绘时不会被光标强行拉回
    let center = Point::new(
        LogicalPx(ta_rect.x.0 + ta_rect.width.0 * 0.5),
        LogicalPx(ta_rect.y.0 + ta_rect.height.0 * 0.5),
    );
    interaction.process_events(
        &[PlatformEvent::MouseWheel {
            position: center,
            delta_x: 0.0,
            delta_y: -1.0,
            modifiers: Modifiers::empty(),
        }],
        &mut ctx,
        &mut text_engine,
        scale,
    );
    let scrolled_y = ctx.text_inputs.get(&ta_id).expect("state").scroll_y;
    assert!(scrolled_y > 0.0, "MouseWheel must increase scroll_y");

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
    let scrolled_y_after_layout = ctx.text_inputs.get(&ta_id).expect("state").scroll_y;
    assert!(
        (scrolled_y_after_layout - scrolled_y).abs() < 0.1,
        "layout must preserve wheel scroll_y when caret did not move: before={scrolled_y}, after={scrolled_y_after_layout}"
    );
}

#[test]
fn selectable_text_and_rich_code_drag_switch_select_all_and_emit() {
    let mut ctx = UiContext::new(ThemeId::InkNight);
    let pal = ctx.palette();
    let scale = ScaleFactor::new(1.0);
    let vp = Size::new(PhysicalPx(640.0), PhysicalPx(420.0));
    let mut pipe = LayoutPipeline::new();
    let mut interaction = InteractionSystem::default();
    let mut scene = ScenePrimitiveList::default();
    let mut text_engine = DirectWriteTextEngine::new().expect("DirectWriteTextEngine");

    let doc_id = WidgetId::from_label("sel_doc");
    let code_id = WidgetId::from_label("sel_code");

    let code_spans = vec![
        TextSpan::styled("fn ", SpanStyle::new().color(Color::from_rgba8(192, 132, 252, 255))),
        TextSpan::styled("render", SpanStyle::new().color(Color::from_rgba8(56, 189, 248, 255))),
        TextSpan::plain("() -> u32 {\n    let calls = 2;\n    calls\n}"),
    ];

    let root: Element = Div::col()
        .width_full()
        .height_full()
        .padding_all(16.0)
        .gap(16.0)
        .bg(pal.bg_canvas)
        .child(
            Text::new("第一段可读正文支持中英混排划词选中。\n第二行包含 Prism-Desk 与 Emoji 🚀。")
                .size(14.0)
                .color(pal.text_primary)
                .wrap()
                .selectable(doc_id),
        )
        .child(
            Text::spans(code_spans)
                .mono()
                .size(13.0)
                .color(pal.text_primary)
                .wrap()
                .selectable(code_id),
        )
        .into();

    let _ = pipe.evaluate_and_emit(
        &root,
        vp,
        scale,
        &mut ctx,
        &mut interaction,
        &mut text_engine,
        &mut scene,
    );

    let doc_hit = interaction
        .hit_targets
        .iter()
        .find(|h| h.id == doc_id)
        .expect("doc hit target")
        .clone();
    let code_hit = interaction
        .hit_targets
        .iter()
        .find(|h| h.id == code_id)
        .expect("code hit target")
        .clone();
    assert_eq!(doc_hit.cursor, CursorIcon::Text);
    assert_eq!(code_hit.cursor, CursorIcon::Text);

    // 1. 划选正文块跨行区域
    let p0 = Point::new(LogicalPx(doc_hit.rect.x.0 + 28.0), LogicalPx(doc_hit.rect.y.0 + 8.0));
    let p1 = Point::new(LogicalPx(doc_hit.rect.x.0 + 180.0), LogicalPx(doc_hit.rect.y.0 + 30.0));
    interaction.process_events(
        &[
            PlatformEvent::PointerDown {
                position: p0,
                button: MouseButton::Left,
                modifiers: Modifiers::empty(),
            },
            PlatformEvent::PointerMoved {
                position: p1,
                modifiers: Modifiers::empty(),
            },
            PlatformEvent::PointerUp {
                position: p1,
                button: MouseButton::Left,
                modifiers: Modifiers::empty(),
            },
        ],
        &mut ctx,
        &mut text_engine,
        scale,
    );
    let doc_sel = ctx
        .text_selections
        .get(&doc_id)
        .and_then(|s| s.selected_text())
        .expect("doc selection");
    assert!(doc_sel.contains('\n'), "doc selection should cross line: {doc_sel:?}");

    // 2. 点击第二个代码块 -> 自动清空第一个正文块旧选区，再按 Ctrl+A 全选代码块
    let cp = Point::new(LogicalPx(code_hit.rect.x.0 + 12.0), LogicalPx(code_hit.rect.y.0 + 8.0));
    interaction.process_events(
        &[
            PlatformEvent::PointerDown {
                position: cp,
                button: MouseButton::Left,
                modifiers: Modifiers::empty(),
            },
            PlatformEvent::PointerUp {
                position: cp,
                button: MouseButton::Left,
                modifiers: Modifiers::empty(),
            },
            PlatformEvent::KeyDown {
                key: KeyCode::CharA,
                modifiers: Modifiers::CTRL,
            },
        ],
        &mut ctx,
        &mut text_engine,
        scale,
    );
    assert!(
        ctx.text_selections
            .get(&doc_id)
            .and_then(|s| s.selected_range())
            .is_none(),
        "clicking code block must clear previous selectable text block"
    );
    let code_sel = ctx
        .text_selections
        .get(&code_id)
        .and_then(|s| s.selected_text())
        .expect("Ctrl+A must select full code block");
    assert!(code_sel.starts_with("fn render()"));
    assert!(code_sel.ends_with('}'));

    // 3. 重新发射场景：必须合批产出跨行选区 SDF 底色且零额外 DrawCall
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
    // 1 个根背景 + >= 4 行代码选区底色
    assert!(
        scene.sdf_rects.len() >= 5,
        "expected root bg + >=4 multiline selection rects, got {}",
        scene.sdf_rects.len()
    );

    // 4. Escape 清空当前选区
    interaction.process_events(
        &[PlatformEvent::KeyDown {
            key: KeyCode::Escape,
            modifiers: Modifiers::empty(),
        }],
        &mut ctx,
        &mut text_engine,
        scale,
    );
    assert!(ctx
        .text_selections
        .get(&code_id)
        .and_then(|s| s.selected_range())
        .is_none());
}
