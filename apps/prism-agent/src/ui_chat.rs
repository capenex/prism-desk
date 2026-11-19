//! 「琉璃 Liuli」中央毛玻璃聊天气泡流与底部悬浮输入条（左右分侧气泡 + 富文本 + 嵌套代码卡）

use crate::agent_worker::ChatTurn;
use crate::glass_themes::GlassThemeTokens;
use crate::state::{
    AgentAppState, ACT_CLEAR_ATTACHED, ACT_CLEAR_CHAT, ACT_COPY_CODE_BASE, ACT_PAGE_NEXT,
    ACT_PAGE_PREV, ACT_SELECT_TURN_BASE, ACT_SEND_PROMPT, ID_CHAT_VLIST, ID_COMPOSER_INPUT,
};
use prism_core::{
    col, row, Align, Div, Element, ImageSvg, Justify, Text, TextInput, UiContext, VectorIcon,
    VirtualList, WidgetId,
};
use prism_kit::{parse_inline_markdown, InlineMdStyle};
use prism_math::{Color, Edges, LogicalPx};

pub fn build_center_stream(state: &AgentAppState, ctx: &mut UiContext, tk: &GlassThemeTokens) -> Div {
    let total_pages = state.turns.len().max(1);
    let cur_idx = state.visible_turn_index();
    let cur_page = cur_idx.map(|i| i + 1).unwrap_or(1);

    let header = row()
        .height(34.0).flex_shrink(0.0).padding_xy(12.0, 0.0).radius(11.0)
        .bg_gradient(tk.panel_bg_top, tk.panel_bg_bottom)
        .backdrop_glass(tk.panel_glass * 0.92).specular_rim(tk.panel_rim * 0.72)
        .border(1.0, tk.panel_border).align(Align::Center).justify(Justify::SpaceBetween)
        .child(
            row().align(Align::Center).gap(8.0)
                .child(Text::new("琉璃对话流").size(12.8).semibold().color(tk.ai_text_primary))
                .child(glass_badge(format!("Turn {cur_page}/{total_pages}"), tk.ai_text_secondary, tk.sub_surface, tk.panel_border))
                .child(glass_badge(state.config.effective_mode_label(), tk.ai_badge_text, tk.ai_badge_bg, tk.ai_badge_border)),
        )
        .child(
            row().align(Align::Center).gap(5.0)
                .child(glass_mini_pill(ctx, tk, "btn_prev_turn", ACT_PAGE_PREV, "‹ 上一轮"))
                .child(glass_mini_pill(ctx, tk, "btn_next_turn", ACT_PAGE_NEXT, "下一轮 ›"))
                .child(glass_mini_pill(ctx, tk, "btn_clear_chat", ACT_CLEAR_CHAT, "清空")),
        );

    let mut stream_col = col().flex_grow(1.0).min_width(0.0).min_height(0.0).gap(8.0).clip();
    if state.turns.len() > 2 {
        stream_col = stream_col.child(build_rounds_overview(&state.turns, cur_idx, tk));
    }

    let turn_area: Element = if state.turns.is_empty() {
        col().padding_all(18.0).gap(8.0).radius(14.0)
            .bg_gradient(tk.ai_bubble_top, tk.ai_bubble_bottom)
            .backdrop_glass(tk.ai_bubble_glass).specular_rim(tk.ai_bubble_rim)
            .border(1.0, tk.ai_bubble_border).shadow(16.0, 6.0, tk.panel_shadow)
            .child(Text::new("会话已清空").size(14.5).semibold().color(tk.ai_text_primary))
            .child(Text::new("输入编程问题、文件路径，或点击左侧快捷指令立即开始。").size(13.2).color(tk.ai_text_secondary).wrap())
            .into()
    } else {
        let turns_snapshot = state.turns.clone();
        let tk_v = *tk;
        VirtualList::new_variable(WidgetId::from_label(ID_CHAT_VLIST), turns_snapshot.len(), 230.0, move |idx| {
            let Some(turn) = turns_snapshot.get(idx) else { return Div::new().height(20.0).into(); };
            col().min_width(0.0).padding_xy(4.0, 5.0).child(build_turn_bubbles(turn, idx, &tk_v)).into()
        })
        .flex_grow(1.0)
        .chrome(Color::TRANSPARENT, Color::TRANSPARENT, 0.0, tk.panel_border.with_alpha(0.28), tk.panel_border_strong)
        .into()
    };

    col().flex_grow(1.0).min_width(0.0).min_height(0.0).gap(9.0)
        .child(header)
        .child(stream_col.child(turn_area))
        .child(build_composer(state, ctx, tk))
}

fn build_rounds_overview(turns: &[ChatTurn], cur_idx: Option<usize>, tk: &GlassThemeTokens) -> Div {
    let mut list = col().flex_shrink(0.0).gap(4.0).padding_xy(10.0, 7.0).radius(12.0)
        .bg_gradient(tk.panel_bg_top, tk.panel_bg_bottom)
        .backdrop_glass(tk.panel_glass * 0.9).specular_rim(tk.panel_rim * 0.6).border(1.0, tk.panel_border)
        .child(Text::new(format!("多轮执行总览 ({} Rounds)", turns.len())).size(11.2).semibold().color(tk.ai_text_muted));
    let start = turns.len().saturating_sub(4);
    for (idx, t) in turns.iter().enumerate().skip(start) {
        let is_cur = cur_idx == Some(idx);
        let has_block = t.tools.iter().any(|tl| !tl.ok);
        let dot_c = if has_block { tk.tool_err_dot } else { tk.tool_pill_dot };
        let tool_names = if t.tools.is_empty() {
            "no-tool".to_string()
        } else {
            t.tools.iter().map(|tl| format!("{}{}", tl.tool, if tl.ok { "✓" } else { "✕" })).collect::<Vec<_>>().join(" → ")
        };
        list = list.child(
            row().min_height(24.0).padding_xy(8.0, 3.0).gap(8.0).radius(7.0).align(Align::Center).justify(Justify::SpaceBetween)
                .bg(if is_cur { tk.sub_surface_active } else { tk.sub_surface })
                .border(1.0, if is_cur { tk.ai_badge_border } else { tk.panel_border })
                .on_click(WidgetId::from_label(&format!("round_sel_{idx}")), ACT_SELECT_TURN_BASE + idx as u32)
                .child(
                    row().flex_grow(1.0).min_width(0.0).align(Align::Center).gap(6.0)
                        .child(Div::new().width(6.0).height(6.0).radius(999.0).bg(dot_c))
                        .child(Text::new(format!("R{}", idx + 1)).size(11.0).mono().semibold().color(if is_cur { tk.ai_inline_code } else { tk.ai_text_secondary }))
                        .child(Text::new(t.prompt.as_str()).size(11.3).color(tk.ai_text_primary).ellipsis()),
                )
                .child(Text::new(format!("{tool_names} · {}ms", t.duration_ms)).size(10.6).mono().color(if has_block { tk.tool_err_text } else { tk.ai_text_muted })),
        );
    }
    list
}

fn build_turn_bubbles(turn: &ChatTurn, turn_idx: usize, tk: &GlassThemeTokens) -> Div {
    let mut u_head = row().align(Align::Center).gap(6.0)
        .child(glass_badge(format!("YOU · R{}", turn_idx + 1), tk.user_pill_text, tk.user_pill_bg, tk.user_pill_border));
    if let Some(att) = &turn.attached_file {
        u_head = u_head.child(glass_badge(format!("@{att}"), tk.user_pill_text, tk.user_pill_bg.with_alpha(0.62), tk.user_pill_border));
    }

    let user_md = InlineMdStyle {
        base_color: tk.user_text, bold_color: Some(tk.user_text), italic_color: Some(tk.user_text), code_color: tk.user_text,
    };
    let user_bubble = col().min_width(0.0).padding_xy(13.0, 9.0).gap(5.0).radius(14.0)
        .bg_gradient(tk.user_bubble_top, tk.user_bubble_bottom)
        .backdrop_glass(tk.user_bubble_glass).specular_rim(tk.user_bubble_rim)
        .border(1.0, tk.user_bubble_border).shadow(14.0, 5.0, tk.panel_shadow)
        .child(u_head)
        .child(Text::spans(parse_inline_markdown(turn.prompt.as_str(), &user_md)).size(12.8).color(tk.user_text).wrap());

    let user_row = row().width_full().justify(Justify::End)
        .padding(Edges { left: LogicalPx(74.0), right: LogicalPx(2.0), top: LogicalPx(0.0), bottom: LogicalPx(0.0) })
        .child(user_bubble);

    let meta = if turn.duration_ms > 0 {
        format!("{} · {}ms · ~{} tok", turn.mode_label, turn.duration_ms, turn.est_tokens)
    } else {
        format!("{} · running", turn.mode_label)
    };
    let ai_md = InlineMdStyle {
        base_color: tk.ai_text_primary, bold_color: Some(tk.ai_bold_color),
        italic_color: Some(tk.ai_italic_color), code_color: tk.ai_inline_code,
    };

    let mut ai_bubble = col().flex_grow(1.0).min_width(0.0).padding_xy(14.0, 10.0).gap(7.0).radius(14.0)
        .bg_gradient(tk.ai_bubble_top, tk.ai_bubble_bottom)
        .backdrop_glass(tk.ai_bubble_glass).specular_rim(tk.ai_bubble_rim)
        .border(1.0, tk.ai_bubble_border).shadow(16.0, 6.0, tk.panel_shadow)
        .child(
            row().align(Align::Center).gap(7.0)
                .child(glass_badge("PRISM CODER", tk.ai_badge_text, tk.ai_badge_bg, tk.ai_badge_border))
                .child(glass_badge(&meta, tk.ai_text_muted, tk.sub_surface, tk.panel_border)),
        );

    if !turn.tools.is_empty() {
        let mut pills_col = col().gap(4.0);
        for chunk in turn.tools.chunks(2) {
            let mut trow = row().gap(6.0).align(Align::Center);
            for tl in chunk {
                let (dot_c, border_c, text_c) = if tl.ok {
                    (tk.tool_pill_dot, tk.tool_pill_border, tk.tool_pill_text)
                } else {
                    (tk.tool_err_dot, tk.tool_err_border, tk.tool_err_text)
                };
                trow = trow.child(
                    row().align(Align::Center).gap(6.0).padding_xy(9.0, 3.0).radius(999.0)
                        .bg(tk.tool_pill_bg).backdrop_glass(tk.ai_bubble_glass * 0.72)
                        .specular_rim(tk.ai_bubble_rim * 0.45).border(1.0, border_c)
                        .child(Div::new().width(6.0).height(6.0).radius(999.0).bg(dot_c))
                        .child(Text::new(format!("{} · {} · {}ms", tl.tool, tl.detail, tl.duration_ms)).size(10.8).mono().color(text_c)),
                );
            }
            pills_col = pills_col.child(trow);
        }
        ai_bubble = ai_bubble.child(pills_col);
    }

    ai_bubble = ai_bubble.child(
        Text::spans(parse_inline_markdown(turn.reply.as_str(), &ai_md)).size(12.8).color(tk.ai_text_primary).wrap(),
    );

    if let Some(code) = &turn.code {
        ai_bubble = ai_bubble.child(
            col().min_width(0.0).radius(10.0).bg(tk.code_card_bg).border(1.0, tk.code_card_border)
                .child(
                    row().height(26.0).padding_xy(10.0, 0.0).bg(tk.code_card_header).align(Align::Center).justify(Justify::SpaceBetween)
                        .child(Text::new(format!("{} · {}", code.lang, code.title)).size(11.0).mono().color(tk.ai_text_secondary))
                        .child(
                            row().padding_xy(8.0, 2.0).radius(6.0).bg(tk.sub_surface).border(1.0, tk.panel_border)
                                .on_click(WidgetId::from_label(&format!("copy_code_{turn_idx}")), ACT_COPY_CODE_BASE + turn_idx as u32)
                                .child(Text::new("复制").size(10.8).color(tk.ai_text_primary)),
                        ),
                )
                .child(
                    col().min_width(0.0).padding_xy(10.0, 7.0)
                        .child(Text::new(code.content.as_str()).size(11.2).mono().color(tk.code_text).wrap()),
                ),
        );
    }

    let ai_row = row().width_full().justify(Justify::Start)
        .padding(Edges { left: LogicalPx(2.0), right: LogicalPx(34.0), top: LogicalPx(0.0), bottom: LogicalPx(0.0) })
        .child(ai_bubble);

    col().min_width(0.0).gap(8.0).child(user_row).child(ai_row)
}

fn build_composer(state: &AgentAppState, ctx: &mut UiContext, tk: &GlassThemeTokens) -> Div {
    let input = TextInput::new(WidgetId::from_label(ID_COMPOSER_INPUT))
        .height(36.0).font_size(12.8).placeholder("输入编程指令或沙箱任务（Enter 发送）")
        .style_colors(tk.input_bg, tk.input_border, tk.input_focus, tk.input_text, tk.input_placeholder, tk.ai_inline_code)
        .flex_grow(1.0);

    let send_id = WidgetId::from_label("btn_send");
    let send_hov = ctx.hovered_widget == Some(send_id);
    let send_btn = row()
        .height(36.0).padding_xy(14.0, 0.0).gap(6.0).radius(10.0).align(Align::Center).justify(Justify::Center)
        .bg(if send_hov { tk.send_btn_hover } else { tk.send_btn_bg })
        .specular_rim(if tk.glass_enabled { 0.55 } else { 0.0 })
        .border(1.0, tk.send_btn_border).on_click(send_id, ACT_SEND_PROMPT)
        .child(ImageSvg::icon(VectorIcon::Bolt, 14.0, tk.send_btn_text))
        .child(Text::new(if state.is_running { "执行中" } else { "发送指令" }).size(12.8).semibold().color(tk.send_btn_text));

    let (dot_c, st_txt) = if state.is_running {
        (tk.ui_palette.status_warning, "后台工具链执行中...")
    } else {
        (tk.tool_pill_dot, "空闲休眠 · 0.0% CPU · Canonical Path Jail 已启用")
    };

    let mut box_col = col().flex_shrink(0.0).padding_xy(12.0, 9.0).gap(6.0).radius(14.0)
        .bg_gradient(tk.composer_bg_top, tk.composer_bg_bottom)
        .backdrop_glass(tk.panel_glass).specular_rim(tk.panel_rim)
        .border(1.0, tk.panel_border_strong).shadow(18.0, 6.0, tk.panel_shadow);

    if let Some(att) = &state.attached_file {
        box_col = box_col.child(
            row().align(Align::Center).gap(7.0)
                .child(glass_badge(format!("上下文 @{att}"), tk.ai_badge_text, tk.ai_badge_bg, tk.ai_badge_border))
                .child(glass_mini_pill(ctx, tk, "btn_clear_att", ACT_CLEAR_ATTACHED, "移除")),
        );
    }

    box_col
        .child(row().align(Align::Center).gap(8.0).child(input).child(send_btn))
        .child(
            row().align(Align::Center).justify(Justify::SpaceBetween)
                .child(row().align(Align::Center).gap(6.0).child(Div::new().width(6.0).height(6.0).radius(999.0).bg(dot_c)).child(Text::new(st_txt).size(10.8).color(tk.ai_text_muted)))
                .child(Text::new("Enter 发送 · Key 已脱敏 · F12 透视镜").size(10.6).color(tk.ai_text_muted)),
        )
}

pub fn glass_badge(label: impl Into<String>, text: Color, bg: Color, border: Color) -> Div {
    row().align(Align::Center).padding_xy(8.0, 2.0).radius(999.0).bg(bg).border(1.0, border)
        .child(Text::new(label).size(11.0).semibold().color(text))
}

pub fn glass_mini_pill(ctx: &mut UiContext, tk: &GlassThemeTokens, id: &str, tag: u32, lbl: &str) -> Div {
    let wid = WidgetId::from_label(id);
    let hov = ctx.hovered_widget == Some(wid);
    row().height(23.0).padding_xy(8.0, 0.0).radius(7.0).align(Align::Center)
        .bg(if hov { tk.sub_surface_hover } else { tk.sub_surface }).border(1.0, tk.panel_border)
        .on_click(wid, tag).child(Text::new(lbl).size(11.2).color(tk.ai_text_secondary))
}
