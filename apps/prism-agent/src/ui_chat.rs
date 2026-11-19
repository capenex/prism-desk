//! 中央开放清透对话画布（外部弱化元数据 + 非对称圆角磨砂气泡 + 语法高亮嵌套代码卡 + 悬浮输入胶囊）

use crate::agent_worker::ChatTurn;
use crate::glass_themes::GlassThemeTokens;
use crate::state::{
    AgentAppState, ACT_CLEAR_ATTACHED, ACT_CLEAR_CHAT, ACT_COPY_CODE_BASE, ACT_SEND_PROMPT,
    ID_CHAT_VLIST, ID_COMPOSER_INPUT,
};
use crate::syntax_hl::highlight_code_block;
use prism_core::{
    col, row, Align, Div, Element, ImageSvg, Justify, Text, TextInput, UiContext, VirtualList,
    WidgetId,
};
use prism_kit::{parse_inline_markdown, InlineMdStyle};
use prism_math::{Color, Corners, LogicalPx};

const ARROW_RIGHT_SVG: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><line x1="5" y1="12" x2="19" y2="12"/><polyline points="12 5 19 12 12 19"/></svg>"#;

pub fn build_center_stage(state: &AgentAppState, ctx: &mut UiContext, tk: &GlassThemeTokens) -> Div {
    let clear_id = WidgetId::from_label("btn_clear_chat");
    let clear_hov = ctx.is_hovered(clear_id);
    let micro_header = row()
        .flex_shrink(0.0)
        .padding_ltrb(24.0, 12.0, 24.0, 4.0)
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .child(
            row()
                .align(Align::Center)
                .gap(8.0)
                .child(
                    Text::new(format!("会话 · {}", state.mode_label_zh()))
                        .size(12.0)
                        .semibold()
                        .color(tk.text_secondary),
                )
                .child(Text::new("·").size(12.0).color(tk.text_muted))
                .child(
                    Text::new(format!("{} 轮", state.turns.len()))
                        .size(12.0)
                        .mono()
                        .color(tk.text_muted),
                ),
        )
        .child(
            row()
                .height(28.0)
                .padding_xy(8.0, 0.0)
                .radius(6.0)
                .align(Align::Center)
                .bg(if clear_hov { tk.hover_fill } else { Color::TRANSPARENT })
                .on_click(clear_id, ACT_CLEAR_CHAT)
                .child(
                    Text::new("清空会话")
                        .size(11.0)
                        .color(if clear_hov { tk.text_primary } else { tk.text_muted }),
                ),
        );

    let hovered_id = ctx.hovered_widget;
    let stream_area: Element = if state.turns.is_empty() {
        col()
            .flex_grow(1.0)
            .padding_xy(24.0, 16.0)
            .child(
                col()
                    .padding_xy(18.0, 14.0)
                    .gap(6.0)
                    .corners(agent_bubble_corners())
                    .bg(tk.agent_bubble_bg)
                    .backdrop_glass(tk.agent_bubble_glass)
                    .specular_rim(tk.agent_bubble_rim)
                    .hover_sheen(tk.card_hover_sheen)
                    .border(1.0, tk.agent_bubble_border)
                    .shadow(24.0, 9.0, tk.bubble_shadow)
                    .child(Text::new("会话已清空").size(13.5).semibold().color(tk.text_primary))
                    .child(
                        Text::new("输入编程指令、@引用工作区文件，或点击左侧快捷指令立即开始。")
                            .size(13.0)
                            .color(tk.text_secondary)
                            .wrap(),
                    ),
            )
            .into()
    } else {
        let turns_snapshot = state.turns.clone();
        let total_turns = turns_snapshot.len();
        let newest_offset = state.animator.newest_msg_offset_px();
        let tk_v = *tk;
        VirtualList::new_variable(
            WidgetId::from_label(ID_CHAT_VLIST),
            total_turns,
            260.0,
            move |idx| {
                let Some(turn) = turns_snapshot.get(idx) else {
                    return Div::new().height(20.0).into();
                };
                let extra_top = if idx + 1 == total_turns { newest_offset } else { 0.0 };
                col()
                    .min_width(0.0)
                    .padding_ltrb(24.0, 8.0 + extra_top, 24.0, 8.0)
                    .child(build_turn_pair(turn, idx, hovered_id, &tk_v))
                    .into()
            },
        )
        .flex_grow(1.0)
        .chrome(
            Color::TRANSPARENT,
            Color::TRANSPARENT,
            0.0,
            Color::TRANSPARENT,
            tk.scrollbar_thumb,
        )
        .into()
    };

    col()
        .flex_grow(1.0)
        .min_width(0.0)
        .min_height(0.0)
        .bg(tk.canvas_wash)
        .child(micro_header)
        .child(stream_area)
        .child(build_composer(state, ctx, tk))
}

fn user_bubble_corners() -> Corners<LogicalPx> {
    Corners {
        top_left: LogicalPx(14.0),
        top_right: LogicalPx(14.0),
        bottom_right: LogicalPx(5.0),
        bottom_left: LogicalPx(14.0),
    }
}

fn agent_bubble_corners() -> Corners<LogicalPx> {
    Corners {
        top_left: LogicalPx(14.0),
        top_right: LogicalPx(14.0),
        bottom_right: LogicalPx(14.0),
        bottom_left: LogicalPx(5.0),
    }
}

fn build_turn_pair(
    turn: &ChatTurn,
    turn_idx: usize,
    hovered_id: Option<WidgetId>,
    tk: &GlassThemeTokens,
) -> Div {
    // 1. 用户气泡（元数据移至气泡外上方，右对齐，max ~72%，非对称圆角 + 鼠标追光玻璃反光）
    let mut user_meta = row().padding_xy(4.0, 2.0).align(Align::Center).gap(6.0);
    if let Some(att) = &turn.attached_file {
        user_meta = user_meta.child(
            Text::new(format!("@{att}"))
                .size(11.0)
                .mono()
                .color(tk.text_muted),
        );
    }
    if turn_idx == 0 {
        if turn.attached_file.is_some() {
            user_meta = user_meta.child(Text::new("·").size(11.0).color(tk.text_muted));
        }
        user_meta = user_meta.child(Text::new("刚刚").size(11.0).color(tk.text_muted));
    }

    let user_md = InlineMdStyle {
        base_color: tk.user_bubble_fg,
        bold_color: Some(tk.user_bubble_fg),
        italic_color: Some(tk.user_bubble_fg),
        code_color: tk.user_bubble_fg,
    };
    let user_border_w = if tk.user_bubble_border.a > 0.001 { 1.0 } else { 0.0 };
    let user_bubble = col()
        .min_width(0.0)
        .padding_xy(16.0, 12.0)
        .corners(user_bubble_corners())
        .bg(tk.user_bubble_bg)
        .backdrop_glass(tk.user_bubble_glass)
        .specular_rim(tk.user_bubble_rim)
        .hover_sheen(tk.card_hover_sheen)
        .border(user_border_w, tk.user_bubble_border)
        .shadow(22.0, 8.0, tk.bubble_shadow)
        .child(
            Text::spans(parse_inline_markdown(turn.prompt.as_str(), &user_md))
                .size(13.5)
                .color(tk.user_bubble_fg)
                .wrap(),
        );

    let user_block = col()
        .width_full()
        .align(Align::End)
        .gap(4.0)
        .child(user_meta)
        .child(
            row()
                .width_full()
                .justify(Justify::End)
                .padding_ltrb(156.0, 0.0, 0.0, 0.0)
                .child(user_bubble),
        );

    // 2. Agent 气泡（元数据移至气泡外上方，左对齐，max ~86%，无边框工具行 + 富文本 + 语法高亮代码卡）
    let meta_str = if turn.duration_ms > 0 {
        format!("{}ms · ~{} tok", turn.duration_ms, turn.est_tokens)
    } else {
        "running...".into()
    };
    let agent_meta = row()
        .padding_xy(4.0, 2.0)
        .align(Align::Center)
        .gap(6.0)
        .child(Text::new("Prism Coder").size(11.0).semibold().color(tk.accent))
        .child(Text::new("·").size(11.0).color(tk.text_muted))
        .child(Text::new(meta_str).size(11.0).mono().color(tk.text_muted));

    let ai_md = InlineMdStyle {
        base_color: tk.text_primary,
        bold_color: Some(tk.text_primary),
        italic_color: Some(tk.text_secondary),
        code_color: tk.code_inline_fg,
    };

    let mut agent_bubble = col()
        .min_width(0.0)
        .padding_xy(18.0, 14.0)
        .gap(10.0)
        .corners(agent_bubble_corners())
        .bg(tk.agent_bubble_bg)
        .backdrop_glass(tk.agent_bubble_glass)
        .specular_rim(tk.agent_bubble_rim)
        .hover_sheen(tk.card_hover_sheen)
        .border(1.0, tk.agent_bubble_border)
        .shadow(24.0, 9.0, tk.bubble_shadow);

    if !turn.tools.is_empty() {
        let mut tool_rows = col().gap(4.0);
        for chunk in turn.tools.chunks(2) {
            let mut tr = row().align(Align::Center).gap(16.0);
            for tl in chunk {
                let dot_c = if tl.ok { tk.status_green } else { tk.status_err };
                let txt_c = if tl.ok { tk.tool_fg } else { tk.status_err };
                tr = tr.child(
                    row()
                        .align(Align::Center)
                        .gap(6.0)
                        .child(Div::new().width(6.0).height(6.0).radius(999.0).bg(dot_c))
                        .child(
                            Text::new(format!("{} · {} · {}ms", tl.tool, tl.detail, tl.duration_ms))
                                .size(11.5)
                                .mono()
                                .color(txt_c),
                        ),
                );
            }
            tool_rows = tool_rows.child(tr);
        }
        agent_bubble = agent_bubble.child(tool_rows);
    }

    agent_bubble = agent_bubble.child(
        Text::spans(parse_inline_markdown(turn.reply.as_str(), &ai_md))
            .size(13.5)
            .color(tk.text_primary)
            .wrap(),
    );

    if let Some(code) = &turn.code {
        let copy_id = WidgetId::from_label(&format!("copy_code_{turn_idx}"));
        let copy_hov = hovered_id == Some(copy_id);
        let code_spans = highlight_code_block(code.content.as_str(), code.lang.as_str(), &tk.syntax);

        let code_card = col()
            .min_width(0.0)
            .radius(8.0)
            .bg(tk.code_block_bg)
            .border(1.0, tk.code_block_border)
            .clip()
            .child(
                row()
                    .height(28.0)
                    .padding_xy(12.0, 0.0)
                    .bg(tk.code_header_bg)
                    .align(Align::Center)
                    .justify(Justify::SpaceBetween)
                    .child(
                        Text::new(format!("{} · {}", code.lang, code.title))
                            .size(11.0)
                            .mono()
                            .color(tk.text_muted),
                    )
                    .child(
                        row()
                            .height(24.0)
                            .padding_xy(8.0, 0.0)
                            .radius(5.0)
                            .align(Align::Center)
                            .bg(if copy_hov { tk.hover_fill } else { Color::TRANSPARENT })
                            .on_click(copy_id, ACT_COPY_CODE_BASE + turn_idx as u32)
                            .child(
                                Text::new("复制")
                                    .size(11.0)
                                    .color(if copy_hov { tk.text_primary } else { tk.text_secondary }),
                            ),
                    ),
            )
            .child(
                col()
                    .min_width(0.0)
                    .padding_xy(13.0, 11.0)
                    .child(Text::spans(code_spans).size(11.5).mono().color(tk.syntax.code_fg).wrap()),
            );
        agent_bubble = agent_bubble.child(code_card);
    }

    let agent_block = col()
        .width_full()
        .align(Align::Start)
        .gap(4.0)
        .child(agent_meta)
        .child(
            row()
                .width_full()
                .justify(Justify::Start)
                .padding_ltrb(0.0, 0.0, 48.0, 0.0)
                .child(agent_bubble),
        );

    col().min_width(0.0).gap(16.0).child(user_block).child(agent_block)
}

fn build_composer(state: &AgentAppState, ctx: &mut UiContext, tk: &GlassThemeTokens) -> Div {
    let composer_id = WidgetId::from_label(ID_COMPOSER_INPUT);
    let composer_focused = ctx.is_focused(composer_id);
    let input = TextInput::new(composer_id)
        .height(32.0)
        .font_size(13.0)
        .placeholder("输入编程指令或 @引用文件（Enter 发送）...")
        .flex_grow(1.0)
        .style_colors(
            Color::TRANSPARENT,
            Color::TRANSPARENT,
            Color::TRANSPARENT,
            tk.text_primary,
            tk.text_muted,
            tk.accent,
        )
        .borderless();

    let send_id = WidgetId::from_label("btn_send");
    let send_hov = ctx.is_hovered(send_id);
    let send_btn = row()
        .height(32.0)
        .padding_xy(12.0, 0.0)
        .gap(5.0)
        .radius(8.0)
        .flex_shrink(0.0)
        .align(Align::Center)
        .justify(Justify::Center)
        .bg(if send_hov { tk.accent_hover } else { tk.accent })
        .on_click(send_id, ACT_SEND_PROMPT)
        .child(
            Text::new(if state.is_running { "执行中" } else { "发送" })
                .size(12.5)
                .semibold()
                .color(tk.accent_fg),
        )
        .child(ImageSvg::svg_tinted(ARROW_RIGHT_SVG, 12.0, tk.accent_fg));

    let (cap_border_w, cap_border_c, cap_shadow_y, cap_shadow_c) = if composer_focused {
        (1.5, tk.accent_soft_border, 8.0, tk.focus_shadow)
    } else {
        (1.0, tk.composer_border, 9.0, tk.bubble_shadow)
    };
    let capsule = row()
        .width_full()
        .padding_ltrb(12.0, 6.0, 6.0, 6.0)
        .gap(8.0)
        .radius(14.0)
        .align(Align::Center)
        .bg(tk.composer_bg)
        .backdrop_glass(tk.composer_glass)
        .specular_rim(tk.composer_rim)
        .hover_sheen(tk.card_hover_sheen)
        .border(cap_border_w, cap_border_c)
        .shadow(24.0, cap_shadow_y, cap_shadow_c)
        .child(input)
        .child(send_btn);

    let mut wrap = col().flex_shrink(0.0).padding_ltrb(22.0, 6.0, 22.0, 16.0).gap(6.0);
    if let Some(att) = &state.attached_file {
        let rm_id = WidgetId::from_label("btn_clear_att");
        let rm_hov = ctx.is_hovered(rm_id);
        wrap = wrap.child(
            row()
                .padding_xy(6.0, 0.0)
                .align(Align::Center)
                .gap(8.0)
                .child(Text::new(format!("已附加 @{att}")).size(11.0).mono().color(tk.accent))
                .child(
                    row()
                        .height(24.0)
                        .padding_xy(8.0, 0.0)
                        .radius(5.0)
                        .align(Align::Center)
                        .bg(if rm_hov { tk.hover_fill } else { Color::TRANSPARENT })
                        .on_click(rm_id, ACT_CLEAR_ATTACHED)
                        .child(
                            Text::new("移除")
                                .size(11.0)
                                .color(if rm_hov { tk.text_primary } else { tk.text_muted }),
                        ),
                ),
        );
    }
    wrap.child(capsule)
}
