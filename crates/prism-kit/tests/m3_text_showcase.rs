//! Milestone 3 综合视觉验收测试：多行文本框 `TextArea` + 只读正文/代码块划词选中 `SelectableText`
//!
//! 常规 `cargo test` 仅验证渲染管线成功并将产物写入系统临时目录后立即清理（仓库根目录零残留）；
//! 指定 `PRISM_M3_SHOWCASE_OUT=<path>` 时将 1040×640 TwilightInk 琉璃暗色验收图保存至目标路径。

use prism_core::{
    render_element_with_backdrop_headless_png, Align, Div, Element, Justify, Text, TextInput,
    ThemeId, UiContext, WidgetId,
};
use prism_kit::{
    highlight_code_block, kit_icon, status_badge, CodeLang, DesignTheme, GlassTier, KitIcon,
    LiuliPalette, StylePreset,
};
use prism_math::{Color, ScaleFactor};
use std::path::PathBuf;

fn glass_card(theme: &DesignTheme) -> Div {
    Div::col()
        .padding_xy(16.0, 14.0)
        .gap(10.0)
        .radius(14.0)
        .bg(theme.semantic.agent_bubble_bg)
        .border(1.0, theme.semantic.agent_bubble_border)
        .backdrop_glass(theme.surface.glass_strength)
        .specular_rim(theme.surface.specular_rim)
        .shadow(14.0, 4.0, theme.semantic.bubble_shadow)
}

fn shortcut_pill(label: &str, theme: &DesignTheme) -> Element {
    Div::row()
        .align(Align::Center)
        .height(22.0)
        .padding_xy(8.0, 0.0)
        .radius(6.0)
        .bg(Color::rgba(0.06, 0.09, 0.16, 0.52))
        .border(1.0, theme.semantic.hairline)
        .child(Text::new(label).size(11.0).mono().color(theme.semantic.text_secondary))
        .into()
}

fn build_showcase_tree(
    theme: &DesignTheme,
    ta_id: WidgetId,
    prose_id: WidgetId,
    code_id: WidgetId,
    ta_text: &str,
    prose_text: &str,
    code_src: &str,
) -> Element {
    let sel_highlight = Color::from_rgba8(56, 189, 248, 74);
    let caret_sky = Color::from_rgba8(56, 189, 248, 255);
    let prose_sel_bg = Color::from_rgba8(129, 140, 248, 76);
    let code_sel_bg = Color::from_rgba8(56, 189, 248, 70);

    // 顶部标题栏
    let header = Div::row()
        .width_full()
        .justify(Justify::SpaceBetween)
        .align(Align::Center)
        .child(
            Div::row()
                .align(Align::Center)
                .gap(8.0)
                .child(kit_icon(KitIcon::Sparkles, 18.0, theme.semantic.accent))
                .child(
                    Text::new("Prism-Desk Milestone 3 · Multiline TextArea & SelectableText")
                        .size(15.5)
                        .semibold()
                        .color(theme.semantic.text_primary),
                ),
        )
        .child(status_badge(
            "TwilightInk · DirectWrite HitTest · 0 Extra DrawCall",
            theme.semantic.accent,
            theme.semantic.accent_soft,
            theme.semantic.accent_border,
        ));

    // 左卡：多行可编辑文本框 TextArea
    let mut textarea = TextInput::new(ta_id)
        .multiline(true)
        .default_value(ta_text)
        .placeholder("在此输入多行中文/英文内容，支持 Enter 换行与鼠标拖选...")
        .font_size(13.8)
        .height(412.0)
        .radius(10.0)
        .style_colors(
            Color::rgba(0.035, 0.055, 0.105, 0.72),
            theme.semantic.hairline,
            caret_sky.with_alpha(0.78),
            theme.semantic.text_primary,
            theme.semantic.text_muted,
            caret_sky,
        );
    textarea.selection_bg = sel_highlight;

    let left_card = glass_card(theme)
        .width(497.0)
        .height_full()
        .child(
            Div::row()
                .width_full()
                .justify(Justify::SpaceBetween)
                .align(Align::Center)
                .child(
                    Div::row()
                        .align(Align::Center)
                        .gap(7.0)
                        .child(kit_icon(KitIcon::FileCode, 15.0, caret_sky))
                        .child(
                            Text::new("多行文本框 · TextInput::multiline(true)")
                                .size(13.5)
                                .semibold()
                                .color(theme.semantic.text_primary),
                        ),
                )
                .child(status_badge(
                    "Focused · 跨行选区 + 光标",
                    caret_sky,
                    caret_sky.with_alpha(0.14),
                    caret_sky.with_alpha(0.35),
                )),
        )
        .child(
            Text::new("支持硬换行 \\n、自动软折行、鼠标跨行实时拖选、列记忆 Up/Down 导航与滚轮平滑滚动。")
                .size(12.0)
                .color(theme.semantic.text_secondary)
                .wrap(),
        )
        .child(textarea)
        .child(
            Div::row()
                .width_full()
                .justify(Justify::SpaceBetween)
                .align(Align::Center)
                .child(
                    Div::row()
                        .gap(6.0)
                        .child(shortcut_pill("Enter 换行", theme))
                        .child(shortcut_pill("Shift+↑↓ 扩选", theme))
                        .child(shortcut_pill("Ctrl+A/C/V/Z", theme)),
                )
                .child(
                    Text::new("UTF-16 代理对无损对齐")
                        .size(11.0)
                        .mono()
                        .color(theme.semantic.text_muted),
                ),
        );

    // 右卡：只读正文划词 + 语法高亮代码块划词 SelectableText
    let copy_hint_badge = Div::row()
        .align(Align::Center)
        .gap(5.0)
        .height(22.0)
        .padding_xy(8.5, 0.0)
        .radius(999.0)
        .bg(Color::rgba(0.10, 0.16, 0.28, 0.72))
        .border(1.0, caret_sky.with_alpha(0.34))
        .child(kit_icon(KitIcon::Copy, 12.0, caret_sky))
        .child(Text::new("Ctrl+C 复制").size(11.0).mono().color(caret_sky));

    let prose_box = Div::col()
        .width_full()
        .min_width(0.0)
        .gap(6.0)
        .padding_xy(13.0, 11.0)
        .radius(10.0)
        .bg(Color::rgba(0.04, 0.06, 0.12, 0.56))
        .border(1.0, theme.semantic.hairline)
        .child(
            Div::row()
                .width_full()
                .justify(Justify::SpaceBetween)
                .align(Align::Center)
                .child(
                    Text::new("只读正文 · Text::new().selectable(id)")
                        .size(11.5)
                        .semibold()
                        .color(theme.semantic.text_secondary),
                )
                .child(
                    Text::new("中英混排跨行拖选")
                        .size(10.5)
                        .mono()
                        .color(theme.semantic.text_muted),
                ),
        )
        .child(
            Text::new(prose_text)
                .size(13.2)
                .color(theme.semantic.text_primary)
                .wrap()
                .selectable(prose_id)
                .selection_bg(prose_sel_bg),
        );

    let code_spans = highlight_code_block(code_src, CodeLang::Rust, &theme.syntax);
    let code_box = Div::col()
        .width_full()
        .min_width(0.0)
        .flex_grow(1.0)
        .gap(8.0)
        .padding_xy(13.0, 11.0)
        .radius(10.0)
        .bg(Color::rgba(0.025, 0.04, 0.085, 0.80))
        .border(1.0, theme.semantic.hairline)
        .child(
            Div::row()
                .width_full()
                .justify(Justify::SpaceBetween)
                .align(Align::Center)
                .child(
                    Div::row()
                        .align(Align::Center)
                        .gap(6.0)
                        .child(kit_icon(KitIcon::Terminal, 13.0, theme.semantic.status_success))
                        .child(
                            Text::new("syntax_highlight.rs")
                                .size(11.5)
                                .mono()
                                .color(theme.semantic.text_secondary),
                        ),
                )
                .child(copy_hint_badge),
        )
        .child(
            Text::spans(code_spans)
                .mono()
                .size(12.4)
                .color(theme.syntax.code_fg)
                .wrap()
                .selectable(code_id)
                .selection_bg(code_sel_bg),
        );

    let right_card = glass_card(theme)
        .width(497.0)
        .height_full()
        .child(
            Div::row()
                .width_full()
                .justify(Justify::SpaceBetween)
                .align(Align::Center)
                .child(
                    Div::row()
                        .align(Align::Center)
                        .gap(7.0)
                        .child(kit_icon(KitIcon::Copy, 15.0, theme.semantic.accent))
                        .child(
                            Text::new("只读划词与代码块 · SelectableText")
                                .size(13.5)
                                .semibold()
                                .color(theme.semantic.text_primary),
                        ),
                )
                .child(status_badge(
                    "Ctrl+A 全选 · Ctrl+C 复制",
                    theme.semantic.status_success,
                    theme.semantic.status_success.with_alpha(0.14),
                    theme.semantic.status_success.with_alpha(0.32),
                )),
        )
        .child(prose_box)
        .child(code_box);

    Div::col()
        .width_full()
        .height_full()
        .padding_xy(16.0, 14.0)
        .gap(12.0)
        .bg(theme.semantic.canvas_wash)
        .child(header)
        .child(
            Div::row()
                .width_full()
                .flex_grow(1.0)
                .gap(14.0)
                .child(left_card)
                .child(right_card),
        )
        .into()
}

fn char_offset_of(haystack: &str, needle: &str) -> usize {
    haystack
        .find(needle)
        .map(|b| haystack[..b].chars().count())
        .unwrap_or(0)
}

#[test]
fn render_m3_textarea_and_selectable_text_showcase() {
    let theme = StylePreset::Liuli {
        palette: LiuliPalette::TwilightInk,
        tier: GlassTier::Balanced,
    }
    .resolve(None);

    let ta_id = WidgetId::from_label("m3_showcase_textarea");
    let prose_id = WidgetId::from_label("m3_showcase_prose");
    let code_id = WidgetId::from_label("m3_showcase_code");

    let ta_text = "Prism-Desk 多行编辑器（TextArea）实机渲染演示：\n\
直接复用 DirectWrite 的 HitTestPoint / HitTestTextRange 管线，零额外 DrawCall 即可在中英混排段落与长行自动软折行中实现像素级精准选区高亮。\n\n\
工程特性清单：\n\
• Enter 插入硬换行 \\n，Backspace 跨行合并，Home/End 对齐当前逻辑行首尾\n\
• Up/Down 跨过短行与空行时自动记忆 preferred_caret_x 水平列位置\n\
• 完整支持中英文、Emoji 代理对 🚀✨ 与中文 IME 候选框紧贴光标锚点";

    let prose_text = "只读正文与富文本代码块现已支持原生划词选中复制：按住鼠标左键跨行拖动，DirectWrite 将按视觉行精确生成连续无拼缝的选区高亮底色，并合批进主 SDF Pass（0 额外 DrawCall）。\n按 Ctrl+A 可一键全选当前文本块，Ctrl+C 立即写入 Windows 系统剪贴板。";

    let code_src = concat!(
        "pub fn emit_selection_highlights(\n",
        "    engine: &mut DirectWriteTextEngine,\n",
        "    text: &str,\n",
        "    range: (usize, usize),\n",
        "    max_w: Option<LogicalPx>,\n",
        "    scale: ScaleFactor,\n",
        ") -> Vec<Rect<LogicalPx>> {\n",
        "    // 跨软折行与硬换行 \\n 逐行返回逻辑选区矩形\n",
        "    engine.selection_rects_wrapped(\n",
        "        text, range.0, range.1,\n",
        "        FontRole::Mono, LogicalPx(12.4),\n",
        "        max_w, scale,\n",
        "    )\n",
        "}"
    );

    let mut ctx = UiContext::new(ThemeId::InkNight);

    // 1. 预置左卡 TextArea 焦点、跨两行真实选区与可见竖线光标
    let ta_sel_start = char_offset_of(ta_text, "HitTestPoint");
    let ta_sel_end = char_offset_of(ta_text, "自动软折行") + "自动软折行".chars().count();
    {
        let st = ctx.text_input(ta_id, ta_text);
        st.multiline = true;
        st.selection_anchor = Some(ta_sel_start);
        st.cursor_chars = ta_sel_end;
        st.blink_visible = true;
    }
    ctx.focused_widget = Some(ta_id);

    // 2. 预置右卡只读正文跨行划词选区
    let prose_sel_start = char_offset_of(prose_text, "按住鼠标左键");
    let prose_sel_end = char_offset_of(prose_text, "主 SDF Pass") + "主 SDF Pass".chars().count();
    {
        let sel = ctx.text_selection(prose_id);
        sel.text_snapshot = prose_text.to_string();
        sel.anchor_chars = prose_sel_start;
        sel.focus_chars = prose_sel_end;
    }

    // 3. 预置右卡语法高亮 Rust 代码块跨多行划词选区
    let code_sel_start = char_offset_of(code_src, "// 跨软折行");
    let code_sel_end = char_offset_of(code_src, "max_w, scale,") + "max_w, scale,".chars().count();
    {
        let sel = ctx.text_selection(code_id);
        sel.text_snapshot = code_src.to_string();
        sel.anchor_chars = code_sel_start;
        sel.focus_chars = code_sel_end;
    }

    let root = build_showcase_tree(&theme, ta_id, prose_id, code_id, ta_text, prose_text, code_src);

    let custom_out = std::env::var_os("PRISM_M3_SHOWCASE_OUT").map(PathBuf::from);
    let (out_path, cleanup) = match custom_out {
        Some(p) => (p, false),
        None => (
            std::env::temp_dir().join(format!("prism_m3_showcase_{}.png", std::process::id())),
            true,
        ),
    };

    render_element_with_backdrop_headless_png(
        &root,
        &[],
        theme.backdrop(),
        &mut ctx,
        1040,
        640,
        ScaleFactor::new(1.0),
        true,
        &out_path,
    )
    .expect("render M3 showcase PNG");

    let meta = std::fs::metadata(&out_path).expect("showcase PNG must exist");
    assert!(
        meta.len() > 20_000,
        "showcase PNG too small: {} bytes",
        meta.len()
    );
    if cleanup {
        let _ = std::fs::remove_file(&out_path);
    }
}
