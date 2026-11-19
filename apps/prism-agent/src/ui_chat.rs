//! 中央开放清透对话画布（全面复用 `prism_kit::recipes` 气泡、语法高亮代码卡与悬浮输入胶囊）

use crate::agent_worker::{ChatTurn, ToolCallLog};
use crate::state::{
    AgentAppState, ACT_CLEAR_ATTACHED, ACT_CLEAR_CHAT, ACT_COPY_CODE_BASE, ACT_OPEN_SETTINGS,
    ACT_PRESET_CHECK, ACT_PRESET_SCAN, ACT_SEND_PROMPT, ID_CHAT_VLIST, ID_COMPOSER_INPUT,
};
use prism_core::{
    col, row, Align, Div, Element, ImageSvg, Justify, Text, UiContext, VirtualList, WidgetId,
};
use prism_kit::recipes::{
    agent_bubble, agent_markdown_body, ghost_button, prompt_composer, secondary_button,
    syntax_code_block_with_hover, user_bubble, CodeBlockProps, ComposerProps,
};
use prism_kit::theme::DesignTheme;
use prism_math::Color;

const EMPTY_PRISM_SVG: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.0" stroke-linecap="round" stroke-linejoin="round"><polygon points="12 3 21 19 3 19"/></svg>"#;

pub fn build_center_stage(state: &AgentAppState, ctx: &UiContext, theme: &DesignTheme) -> Div {
    let s = &theme.semantic;
    let mut micro_header = row()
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
                        .color(s.text_secondary),
                )
                .child(Text::new("·").size(12.0).color(s.text_muted))
                .child(
                    Text::new(format!("{} 轮", state.turns.len()))
                        .size(12.0)
                        .mono()
                        .color(s.text_muted),
                ),
        );
    if !state.turns.is_empty() {
        micro_header = micro_header.child(ghost_button(
            ctx,
            theme,
            WidgetId::from_label("btn_clear_chat"),
            ACT_CLEAR_CHAT,
            "清空会话",
            false,
        ));
    }

    let hovered_id = ctx.hovered_widget;
    let stream_area: Element = if state.turns.is_empty() {
        build_empty_state(ctx, theme).into()
    } else {
        let turns_snapshot = state.turns.clone();
        let total_turns = turns_snapshot.len();
        let newest_offset = state.animator.newest_msg_offset_px();
        let theme_v = theme.clone();
        VirtualList::new_variable(
            WidgetId::from_label(ID_CHAT_VLIST),
            total_turns,
            260.0,
            move |idx| {
                let Some(turn) = turns_snapshot.get(idx) else {
                    return Div::new().height(20.0).into();
                };
                let mut turn_wrap = col()
                    .min_width(0.0)
                    .padding_ltrb(24.0, 10.0, 24.0, 14.0)
                    .child(build_turn_pair(turn, idx, hovered_id, &theme_v));
                if idx + 1 == total_turns && newest_offset > 0.01 {
                    let alpha = 1.0 - (newest_offset / 26.0).clamp(0.0, 1.0);
                    turn_wrap = turn_wrap.visual_offset(0.0, newest_offset).opacity(alpha);
                }
                turn_wrap.into()
            },
        )
        .flex_grow(1.0)
        .chrome(
            Color::TRANSPARENT,
            Color::TRANSPARENT,
            0.0,
            Color::TRANSPARENT,
            s.scrollbar_thumb,
        )
        .into()
    };

    col()
        .flex_grow(1.0)
        .min_width(0.0)
        .min_height(0.0)
        .bg(s.canvas_wash)
        .child(micro_header)
        .child(stream_area)
        .child(build_composer(state, ctx, theme))
}

fn build_empty_state(ctx: &UiContext, theme: &DesignTheme) -> Div {
    let s = &theme.semantic;
    let badge = row()
        .center()
        .width(42.0)
        .height(42.0)
        .radius(theme.metrics.radius_md)
        .bg(s.accent_soft)
        .border(1.0, s.accent_border)
        .child(ImageSvg::svg_tinted(EMPTY_PRISM_SVG, 20.0, s.accent));

    let quick_actions = row()
        .align(Align::Center)
        .justify(Justify::Center)
        .gap(8.0)
        .padding_ltrb(0.0, 6.0, 0.0, 0.0)
        .child(secondary_button(
            ctx,
            theme,
            WidgetId::from_label("empty_preset_scan"),
            ACT_PRESET_SCAN,
            "扫描项目结构",
            false,
        ))
        .child(secondary_button(
            ctx,
            theme,
            WidgetId::from_label("empty_preset_check"),
            ACT_PRESET_CHECK,
            "运行 Cargo Check",
            false,
        ))
        .child(secondary_button(
            ctx,
            theme,
            WidgetId::from_label("empty_open_settings"),
            ACT_OPEN_SETTINGS,
            "配置模型 API",
            false,
        ));

    let card = col()
        .align(Align::Center)
        .gap(10.0)
        .padding_xy(28.0, 24.0)
        .child(badge)
        .child(Text::new("开始新的编程对话").size(16.0).semibold().color(s.text_primary))
        .child(
            Text::new("输入指令、@引用工作区文件，或选择下方快捷起点立即开始。")
                .size(12.5)
                .color(s.text_secondary),
        )
        .child(quick_actions);

    col()
        .flex_grow(1.0)
        .min_height(0.0)
        .center()
        .padding_xy(24.0, 20.0)
        .child(card)
}

fn build_turn_pair(
    turn: &ChatTurn,
    turn_idx: usize,
    hovered_id: Option<WidgetId>,
    theme: &DesignTheme,
) -> Div {
    let user_meta = match (&turn.attached_file, turn_idx == 0) {
        (Some(att), true) => Some(format!("@{att} · 刚刚")),
        (Some(att), false) => Some(format!("@{att}")),
        (None, true) => Some("刚刚".to_string()),
        (None, false) => None,
    };
    let user_block = user_bubble(theme, turn.prompt.as_str(), user_meta.as_deref());

    let meta_str = if turn.duration_ms > 0 {
        format!("{}ms · ~{} tok", turn.duration_ms, turn.est_tokens)
    } else {
        "running...".into()
    };
    let mut children: Vec<Element> = Vec::with_capacity(3);
    if !turn.tools.is_empty() {
        children.push(build_tool_rows(&turn.tools, theme).into());
    }
    children.push(agent_markdown_body(theme, turn.reply.as_str()));
    if let Some(code) = &turn.code {
        let copy_id = WidgetId::from_label(&format!("copy_code_{turn_idx}"));
        let props = CodeBlockProps {
            lang: code.lang.as_str(),
            title: code.title.as_str(),
            code: code.content.as_str(),
            copy_btn_id: copy_id,
            copy_action_tag: ACT_COPY_CODE_BASE + turn_idx as u32,
            copy_label: "复制",
        };
        children.push(syntax_code_block_with_hover(hovered_id, theme, &props).into());
    }

    let agent_block = agent_bubble(theme, Some("Prism Coder"), Some(meta_str.as_str()), children);
    col().min_width(0.0).gap(16.0).child(user_block).child(agent_block)
}

fn build_tool_rows(tools: &[ToolCallLog], theme: &DesignTheme) -> Div {
    let s = &theme.semantic;
    let mut tool_rows = col().gap(4.0);
    for chunk in tools.chunks(2) {
        let mut tr = row().align(Align::Center).gap(16.0);
        for tl in chunk {
            let dot_c = if tl.ok { s.status_success } else { s.status_danger };
            let txt_c = if tl.ok { s.tool_fg } else { s.status_danger };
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
    tool_rows
}

fn build_composer(state: &AgentAppState, ctx: &UiContext, theme: &DesignTheme) -> Div {
    let att_label = state.attached_file.as_deref().map(|att| format!("已附加 @{att}"));
    let props = ComposerProps {
        input_id: WidgetId::from_label(ID_COMPOSER_INPUT),
        send_btn_id: WidgetId::from_label("btn_send"),
        send_action_tag: ACT_SEND_PROMPT,
        placeholder: "输入编程指令或 @引用文件（Enter 发送）...",
        send_label: if state.is_running { "执行中" } else { "发送" },
        attachment_label: att_label.as_deref(),
        clear_attachment_id: Some(WidgetId::from_label("btn_clear_att")),
        clear_attachment_tag: Some(ACT_CLEAR_ATTACHED),
    };
    col()
        .flex_shrink(0.0)
        .padding_ltrb(22.0, 6.0, 22.0, 16.0)
        .child(prompt_composer(ctx, theme, &props))
}
