//! 对话气泡与语法高亮嵌套代码卡配方（非对称圆角 + 0 粉笔白边 + 5 色语法高亮 + 静默复制顶栏）

use crate::inline_md::parse_inline_markdown;
use crate::syntax::highlight_code_block_by_hint;
use crate::theme::DesignTheme;
use prism_core::{col, row, Align, Div, Element, Justify, Text, UiContext, WidgetId};
use prism_math::{Color, Corners, LogicalPx};

/// 用户气泡非对称圆角（右下 5px 微尖尾）
pub const fn user_bubble_corners(radius_xl: f32) -> Corners<LogicalPx> {
    Corners {
        top_left: LogicalPx(radius_xl),
        top_right: LogicalPx(radius_xl),
        bottom_right: LogicalPx(5.0),
        bottom_left: LogicalPx(radius_xl),
    }
}

/// Agent 气泡非对称圆角（左下 5px 微尖尾）
pub const fn agent_bubble_corners(radius_xl: f32) -> Corners<LogicalPx> {
    Corners {
        top_left: LogicalPx(radius_xl),
        top_right: LogicalPx(radius_xl),
        bottom_right: LogicalPx(radius_xl),
        bottom_left: LogicalPx(5.0),
    }
}

/// 右对齐用户对话气泡（外部弱化元信息 + 0 粉笔白边 + 内联 Markdown）
pub fn user_bubble(theme: &DesignTheme, content: &str, meta: Option<&str>) -> Div {
    let m = &theme.metrics;
    let s = &theme.semantic;
    let surf = &theme.surface;
    let user_md = theme.user_inline_md_style();
    let border_w = if s.user_bubble_border.a > 0.001 { 1.0 } else { 0.0 };

    let bubble = col()
        .min_width(0.0)
        .padding_xy(16.0, 12.0)
        .corners(user_bubble_corners(m.radius_xl))
        .bg(s.user_bubble_bg)
        .backdrop_glass(surf.bubble_glass)
        .specular_rim(surf.user_rim)
        .hover_sheen(surf.hover_sheen)
        .border(border_w, s.user_bubble_border)
        .shadow(10.0, 3.0, s.bubble_shadow)
        .child(
            Text::spans(parse_inline_markdown(content, &user_md))
                .size(14.0)
                .color(s.user_bubble_fg)
                .wrap(),
        );

    let mut block = col().width_full().align(Align::End).gap(4.0);
    if let Some(meta_text) = meta {
        block = block.child(
            row()
                .padding_xy(4.0, 2.0)
                .align(Align::Center)
                .child(Text::new(meta_text).size(12.0).mono().color(s.text_muted)),
        );
    }

    block.child(
        row()
            .width_full()
            .justify(Justify::End)
            .padding_ltrb(156.0, 0.0, 0.0, 0.0)
            .child(bubble),
    )
}

/// 便捷生成 Agent 气泡的 Markdown 正文元素
pub fn agent_markdown_body(theme: &DesignTheme, markdown: &str) -> Element {
    let md_style = theme.inline_md_style();
    Text::spans(parse_inline_markdown(markdown, &md_style))
        .size(14.0)
        .color(theme.semantic.text_primary)
        .wrap()
        .into()
}

/// 左对齐 Agent 回复气泡（外部弱化标题与耗时 + 非对称磨砂/浮卡容器 + 可组合内容列表）
pub fn agent_bubble(
    theme: &DesignTheme,
    meta_title: Option<&str>,
    meta_detail: Option<&str>,
    children: Vec<Element>,
) -> Div {
    let m = &theme.metrics;
    let s = &theme.semantic;
    let surf = &theme.surface;

    let mut bubble = col()
        .min_width(0.0)
        .padding_xy(18.0, 14.0)
        .gap(10.0)
        .corners(agent_bubble_corners(m.radius_xl))
        .bg(s.agent_bubble_bg)
        .backdrop_glass(surf.bubble_glass)
        .specular_rim(surf.specular_rim)
        .hover_sheen(surf.hover_sheen)
        .border(1.0, s.agent_bubble_border)
        .shadow(10.0, 3.0, s.bubble_shadow);

    for child in children {
        bubble = bubble.child(child);
    }

    let mut block = col().width_full().align(Align::Start).gap(4.0);
    if meta_title.is_some() || meta_detail.is_some() {
        let mut meta_row = row().padding_xy(4.0, 2.0).align(Align::Center).gap(6.0);
        if let Some(title) = meta_title {
            meta_row = meta_row.child(Text::new(title).size(12.0).semibold().color(s.accent));
        }
        if meta_title.is_some() && meta_detail.is_some() {
            meta_row = meta_row.child(Text::new("·").size(12.0).color(s.text_muted));
        }
        if let Some(detail) = meta_detail {
            meta_row = meta_row.child(Text::new(detail).size(12.0).mono().color(s.text_muted));
        }
        block = block.child(meta_row);
    }

    block.child(
        row()
            .width_full()
            .justify(Justify::Start)
            .padding_ltrb(0.0, 0.0, 48.0, 0.0)
            .child(bubble),
    )
}

/// `syntax_code_block` 参数描述
#[derive(Debug, Clone, Copy)]
pub struct CodeBlockProps<'a> {
    pub lang: &'a str,
    pub title: &'a str,
    pub code: &'a str,
    pub copy_btn_id: WidgetId,
    pub copy_action_tag: u32,
    pub copy_label: &'a str,
}

/// 嵌套语法高亮代码卡（`r=8` + `28px` 静默顶栏 + `24px/r=5` 复制键 + 5 色高亮）
pub fn syntax_code_block(ctx: &UiContext, theme: &DesignTheme, props: &CodeBlockProps<'_>) -> Div {
    syntax_code_block_with_hover(ctx.hovered_widget, theme, props)
}

/// 适用于 `VirtualList` 闭包的语法高亮代码卡（传入捕获的 `hovered_widget`）
pub fn syntax_code_block_with_hover(
    hovered_widget: Option<WidgetId>,
    theme: &DesignTheme,
    props: &CodeBlockProps<'_>,
) -> Div {
    let m = &theme.metrics;
    let s = &theme.semantic;
    let copy_hov = hovered_widget == Some(props.copy_btn_id);
    let spans = highlight_code_block_by_hint(props.code, props.lang, &theme.syntax);
    let header_title = if props.title.is_empty() {
        props.lang.to_string()
    } else if props.lang.is_empty() {
        props.title.to_string()
    } else {
        format!("{} · {}", props.lang, props.title)
    };

    col()
        .min_width(0.0)
        .radius(m.radius_md)
        .bg(s.code_bg)
        .border(1.0, s.code_border)
        .clip()
        .child(
            row()
                .height(m.control_sm)
                .padding_xy(12.0, 0.0)
                .bg(s.code_header_bg)
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .child(Text::new(header_title).size(12.0).mono().color(s.text_muted))
                .child(
                    row()
                        .height(24.0)
                        .padding_xy(8.0, 0.0)
                        .radius(5.0)
                        .align(Align::Center)
                        .bg(if copy_hov { s.hover_fill } else { Color::TRANSPARENT })
                        .on_click(props.copy_btn_id, props.copy_action_tag)
                        .child(
                            Text::new(props.copy_label)
                                .size(12.0)
                                .color(if copy_hov { s.text_primary } else { s.text_secondary }),
                        ),
                ),
        )
        .child(
            col()
                .min_width(0.0)
                .padding_xy(13.0, 11.0)
                .child(Text::spans(spans).size(12.0).mono().color(s.code_fg).wrap()),
        )
}
