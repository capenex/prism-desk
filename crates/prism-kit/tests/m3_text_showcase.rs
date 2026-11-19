//! Milestone 3 综合视觉验收测试：光标与框选文字精修版
//!
//! 常规 `cargo test` 仅验证渲染管线成功并将产物写入系统临时目录后立即清理（仓库根目录零残留）：
//! - 指定 `PRISM_M3_SHOWCASE_OUT=<path>` 时输出主验收图（1040×640 @ 1.5x HiDPI）：
//!   左卡「聚焦单行输入框细光标 + 多行 TextArea 无缝连通选区」，右卡「只读正文 + 语法高亮代码块无缝连通选区」；
//! - 指定 `PRISM_M3_DETAIL_OUT=<path>` 时输出双主题细节核验图（1040×640 @ 1.5x HiDPI）：
//!   左卡「深色多行 TextArea 聚焦细光标」，右卡「浅色 NordicFrost 聚焦细光标 + 跨行连通选区」。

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
        .child(
            Text::new(label)
                .size(11.0)
                .mono()
                .color(theme.semantic.text_secondary),
        )
        .into()
}

#[allow(clippy::too_many_arguments)]
fn build_showcase_tree(
    theme: &DesignTheme,
    single_id: WidgetId,
    ta_id: WidgetId,
    prose_id: WidgetId,
    code_id: WidgetId,
    single_text: &str,
    ta_text: &str,
    prose_text: &str,
    code_src: &str,
) -> Element {
    let accent_blue = Color::rgba(0.32, 0.64, 1.0, 1.0);
    let sel_cobalt = Color::rgba(0.28, 0.58, 1.0, 0.28);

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
            "TwilightInk · Connected Selection · Optical Caret",
            theme.semantic.accent,
            theme.semantic.accent_soft,
            theme.semantic.accent_border,
        ));

    // 左卡上半：聚焦单行输入框（独立展示光学居中 1.5px 细光标与极轻柔光）
    let single_input = TextInput::new(single_id)
        .default_value(single_text)
        .placeholder("输入检索词或命令...")
        .font_size(14.0)
        .height(38.0)
        .radius(9.0)
        .style_colors(
            Color::rgba(0.035, 0.055, 0.105, 0.78),
            theme.semantic.hairline,
            accent_blue.with_alpha(0.82),
            theme.semantic.text_primary,
            theme.semantic.text_muted,
            accent_blue,
        )
        .selection_bg(sel_cobalt);

    let single_section = Div::col()
        .width_full()
        .gap(5.0)
        .child(
            Div::row()
                .width_full()
                .justify(Justify::SpaceBetween)
                .align(Align::Center)
                .child(
                    Text::new("单行聚焦输入框 · 1.5px 光学居中细光标")
                        .size(11.5)
                        .semibold()
                        .color(theme.semantic.text_secondary),
                )
                .child(
                    Text::new("1.10× 字高 · 选区互斥")
                        .size(10.5)
                        .mono()
                        .color(theme.semantic.text_muted),
                ),
        )
        .child(single_input);

    // 左卡下半：多行 TextArea（独立展示跨行无缝连通选区，无光标叠在选区边缘）
    let textarea = TextInput::new(ta_id)
        .multiline(true)
        .default_value(ta_text)
        .placeholder("在此输入多行中文/英文内容，支持 Enter 换行与鼠标拖选...")
        .font_size(13.8)
        .height(366.0)
        .radius(10.0)
        .style_colors(
            Color::rgba(0.035, 0.055, 0.105, 0.72),
            theme.semantic.hairline,
            accent_blue.with_alpha(0.78),
            theme.semantic.text_primary,
            theme.semantic.text_muted,
            accent_blue,
        )
        .selection_bg(sel_cobalt);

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
                        .child(kit_icon(KitIcon::FileCode, 15.0, accent_blue))
                        .child(
                            Text::new("输入与多行文本 · TextInput")
                                .size(13.5)
                                .semibold()
                                .color(theme.semantic.text_primary),
                        ),
                )
                .child(status_badge(
                    "Caret · Connected Selection",
                    accent_blue,
                    accent_blue.with_alpha(0.14),
                    accent_blue.with_alpha(0.36),
                )),
        )
        .child(single_section)
        .child(
            Div::col()
                .width_full()
                .gap(5.0)
                .child(
                    Div::row()
                        .width_full()
                        .justify(Justify::SpaceBetween)
                        .align(Align::Center)
                        .child(
                            Text::new("多行文本域 · 跨软折行一体化连通选区")
                                .size(11.5)
                                .semibold()
                                .color(theme.semantic.text_secondary),
                        )
                        .child(
                            Text::new("0 缝隙 · 0 重叠亮带")
                                .size(10.5)
                                .mono()
                                .color(theme.semantic.text_muted),
                        ),
                )
                .child(textarea),
        )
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

    // 右卡：只读正文划词 + 语法高亮代码块划词 SelectableText（使用默认高级清透钴蓝选区）
    let copy_hint_badge = Div::row()
        .align(Align::Center)
        .gap(5.0)
        .height(22.0)
        .padding_xy(8.5, 0.0)
        .radius(999.0)
        .bg(Color::rgba(0.10, 0.16, 0.28, 0.72))
        .border(1.0, accent_blue.with_alpha(0.36))
        .child(kit_icon(KitIcon::Copy, 12.0, accent_blue))
        .child(Text::new("Ctrl+C 复制").size(11.0).mono().color(accent_blue));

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
                    Text::new("中英混排跨行连通选区")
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
                .selectable(prose_id),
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
                .selectable(code_id),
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

    let single_id = WidgetId::from_label("m3_showcase_single_input");
    let ta_id = WidgetId::from_label("m3_showcase_textarea");
    let prose_id = WidgetId::from_label("m3_showcase_prose");
    let code_id = WidgetId::from_label("m3_showcase_code");

    let single_text = "Prism-Desk 光学居中细光标 · Optical Caret 1.5px";
    let ta_text = "Prism-Desk 多行编辑器（TextArea）实机渲染演示：\n\
直接复用 DirectWrite 的 HitTestPoint / HitTestTextRange 管线，零额外 DrawCall 即可在中英混排段落与长行自动软折行中实现无缝一体化连通选区高亮。\n\n\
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

    // 1. 预置左卡上方单行输入框焦点与干净细光标（无选区，落于中英混排字形间）
    let single_caret = char_offset_of(single_text, " · Optical");
    {
        let st = ctx.text_input(single_id, single_text);
        st.multiline = false;
        st.selection_anchor = None;
        st.cursor_chars = single_caret;
        st.blink_visible = true;
    }
    ctx.focused_widget = Some(single_id);

    // 2. 预置左卡下方多行 TextArea 跨三行无缝连通选区（选区激活时严格隐藏竖线光标）
    let ta_sel_start = char_offset_of(ta_text, "HitTestPoint");
    let ta_sel_end = char_offset_of(ta_text, "连通选区高亮") + "连通选区高亮".chars().count();
    {
        let st = ctx.text_input(ta_id, ta_text);
        st.multiline = true;
        st.selection_anchor = Some(ta_sel_start);
        st.cursor_chars = ta_sel_end;
        st.blink_visible = true;
    }

    // 3. 预置右卡只读正文跨行划词选区
    let prose_sel_start = char_offset_of(prose_text, "按住鼠标左键");
    let prose_sel_end = char_offset_of(prose_text, "主 SDF Pass") + "主 SDF Pass".chars().count();
    {
        let sel = ctx.text_selection(prose_id);
        sel.text_snapshot = prose_text.to_string();
        sel.anchor_chars = prose_sel_start;
        sel.focus_chars = prose_sel_end;
    }

    // 4. 预置右卡语法高亮 Rust 代码块跨多行划词选区
    let code_sel_start = char_offset_of(code_src, "// 跨软折行");
    let code_sel_end = char_offset_of(code_src, "max_w, scale,") + "max_w, scale,".chars().count();
    {
        let sel = ctx.text_selection(code_id);
        sel.text_snapshot = code_src.to_string();
        sel.anchor_chars = code_sel_start;
        sel.focus_chars = code_sel_end;
    }

    let root = build_showcase_tree(
        &theme,
        single_id,
        ta_id,
        prose_id,
        code_id,
        single_text,
        ta_text,
        prose_text,
        code_src,
    );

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
        1560,
        960,
        ScaleFactor::new(1.5),
        true,
        &out_path,
    )
    .expect("render M3 showcase PNG");

    let meta = std::fs::metadata(&out_path).expect("showcase PNG must exist");
    assert!(
        meta.len() > 25_000,
        "showcase PNG too small: {} bytes",
        meta.len()
    );
    if cleanup {
        let _ = std::fs::remove_file(&out_path);
    }
}

#[test]
fn render_m3_multiline_caret_and_light_theme_verification() {
    let dark_theme = StylePreset::Liuli {
        palette: LiuliPalette::TwilightInk,
        tier: GlassTier::Balanced,
    }
    .resolve(None);
    let light_theme = StylePreset::Liuli {
        palette: LiuliPalette::NordicFrost,
        tier: GlassTier::Balanced,
    }
    .resolve(None);

    let dark_ta_id = WidgetId::from_label("m3_detail_dark_ta_caret");
    let light_prose_id = WidgetId::from_label("m3_detail_light_prose_sel");
    let light_code_id = WidgetId::from_label("m3_detail_light_code_sel");

    let ta_text = "多行 TextArea 聚焦细光标核验：\n\
中英混排 DirectWrite GetLineMetrics 真实基线对齐，\n\
光标位于汉字「行」与「中」之间，高度严格 1.10×font_size，绝不探入下一行。\n\
Emoji 🚀✨ 与拉丁字母 g/p/q/y 下伸部完全光学居中。";

    let light_prose = "浅色主题（NordicFrost）划词选区核验：按住左键跨行拖动生成清澈淡蓝无缝连通选区，文字清晰通透不发灰。";
    let light_code = concat!(
        "fn compute_connected_corners(\n",
        "    rects: &[Rect<LogicalPx>],\n",
        "    radius: f32,\n",
        ") -> Vec<Corners<LogicalPx>> {\n",
        "    // 外露凸角 3px 圆角，贴合内角 0px\n",
        "    vec![]\n",
        "}"
    );

    let mut ctx = UiContext::new(ThemeId::InkNight);
    let caret_pos = char_offset_of(ta_text, "与「中」");
    {
        let st = ctx.text_input(dark_ta_id, ta_text);
        st.multiline = true;
        st.selection_anchor = None;
        st.cursor_chars = caret_pos;
        st.blink_visible = true;
    }
    ctx.focused_widget = Some(dark_ta_id);

    {
        let sel = ctx.text_selection(light_prose_id);
        sel.text_snapshot = light_prose.to_string();
        sel.anchor_chars = char_offset_of(light_prose, "按住左键");
        sel.focus_chars = char_offset_of(light_prose, "不发灰");
    }
    {
        let sel = ctx.text_selection(light_code_id);
        sel.text_snapshot = light_code.to_string();
        sel.anchor_chars = char_offset_of(light_code, "rects:");
        sel.focus_chars = char_offset_of(light_code, "vec![]") + "vec![]".chars().count();
    }

    let accent_blue = Color::rgba(0.32, 0.64, 1.0, 1.0);
    let dark_ta = TextInput::new(dark_ta_id)
        .multiline(true)
        .default_value(ta_text)
        .font_size(14.5)
        .height(260.0)
        .radius(10.0)
        .style_colors(
            Color::rgba(0.035, 0.055, 0.105, 0.78),
            dark_theme.semantic.hairline,
            accent_blue.with_alpha(0.82),
            dark_theme.semantic.text_primary,
            dark_theme.semantic.text_muted,
            accent_blue,
        );

    let light_code_spans = highlight_code_block(light_code, CodeLang::Rust, &light_theme.syntax);
    let light_panel = Div::col()
        .width(497.0)
        .height_full()
        .padding_xy(18.0, 16.0)
        .gap(14.0)
        .radius(14.0)
        .bg(Color::from_rgba8(248, 250, 252, 245))
        .border(1.0, Color::from_rgba8(203, 213, 225, 255))
        .child(
            Text::new("浅色主题跨行连通选区核验 · Light Mode Selection")
                .size(14.0)
                .semibold()
                .color(Color::from_rgba8(15, 23, 42, 255)),
        )
        .child(
            Text::new(light_prose)
                .size(13.8)
                .color(Color::from_rgba8(15, 23, 42, 255))
                .wrap()
                .selectable(light_prose_id)
                .selection_bg(Color::rgba(0.18, 0.48, 0.98, 0.20)),
        )
        .child(
            Div::col()
                .width_full()
                .padding_xy(12.0, 10.0)
                .radius(10.0)
                .bg(Color::from_rgba8(241, 245, 249, 255))
                .border(1.0, Color::from_rgba8(226, 232, 240, 255))
                .child(
                    Text::spans(light_code_spans)
                        .mono()
                        .size(12.6)
                        .color(Color::from_rgba8(30, 41, 59, 255))
                        .wrap()
                        .selectable(light_code_id)
                        .selection_bg(Color::rgba(0.18, 0.48, 0.98, 0.20)),
                ),
        );

    let root: Element = Div::row()
        .width_full()
        .height_full()
        .padding_xy(16.0, 16.0)
        .gap(14.0)
        .bg(dark_theme.semantic.canvas_wash)
        .child(
            glass_card(&dark_theme)
                .width(497.0)
                .height_full()
                .child(
                    Text::new("深色多行 TextArea 聚焦细光标核验 · Multiline Caret")
                        .size(14.0)
                        .semibold()
                        .color(dark_theme.semantic.text_primary),
                )
                .child(dark_ta),
        )
        .child(light_panel)
        .into();

    let custom_out = std::env::var_os("PRISM_M3_DETAIL_OUT").map(PathBuf::from);
    let (out_path, cleanup) = match custom_out {
        Some(p) => (p, false),
        None => (
            std::env::temp_dir().join(format!("prism_m3_detail_{}.png", std::process::id())),
            true,
        ),
    };

    render_element_with_backdrop_headless_png(
        &root,
        &[],
        dark_theme.backdrop(),
        &mut ctx,
        1560,
        630,
        ScaleFactor::new(1.5),
        true,
        &out_path,
    )
    .expect("render M3 detail PNG");

    let meta = std::fs::metadata(&out_path).expect("detail PNG must exist");
    assert!(meta.len() > 20_000, "detail PNG too small: {} bytes", meta.len());
    if cleanup {
        let _ = std::fs::remove_file(&out_path);
    }
}
