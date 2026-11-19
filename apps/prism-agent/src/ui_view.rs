//! 声明式纯 GPU 界面构建（严格遵循 ui-aesthetic-baseline 与自适应多行折行原则）

use crate::agent_worker::{mask_key_preview, ChatTurn};
use crate::state::{
    AgentAppState, RightTab, ACT_ATTACH_SELECTED, ACT_CLEAR_ATTACHED, ACT_CLEAR_CHAT,
    ACT_COPY_CODE_BASE, ACT_COPY_PREVIEW, ACT_DISMISS_TOAST, ACT_FILE_ROW_BASE,
    ACT_OPEN_RICH_REPORT, ACT_OPEN_SETTINGS, ACT_PAGE_NEXT, ACT_PAGE_PREV, ACT_PRESET_CHECK,
    ACT_PRESET_GIT, ACT_PRESET_LOC, ACT_PRESET_SCAN, ACT_REFRESH_FILES, ACT_RIGHT_TAB_PREVIEW,
    ACT_RIGHT_TAB_STEPS, ACT_SELECT_TURN_BASE, ACT_SEND_PROMPT, ACT_SETTINGS_BACKDROP,
    ACT_SETTINGS_CLEAR_KEY, ACT_SETTINGS_CLOSE, ACT_SETTINGS_PROVIDER_CYCLE, ACT_SETTINGS_SAVE,
    ACT_TOGGLE_RIGHT_PANEL, ACT_TOGGLE_THEME, ACT_WIN_CLOSE, ACT_WIN_MAX, ACT_WIN_MIN,
    ID_CFG_API_KEY, ID_CFG_BASE_URL, ID_CFG_MODEL, ID_CHAT_VLIST, ID_COMPOSER_INPUT,
    ID_FILE_VLIST, ID_FILTER_INPUT, ID_SETTINGS_BACKDROP, ID_TOAST_BASE,
};
use prism_core::{
    col, divider, row, Align, BoxStyle, Div, Element, EngineFrameMetrics, ImageSvg, Justify, Text,
    TextInput, ThemePalette, UiContext, VectorIcon, VirtualList, WidgetId,
};
use prism_kit::modal::modal_view;
use prism_kit::toast::toast_stack_view;
use prism_kit::{
    button, inline_markdown_text, status_badge, theme_capsule_toggle, window_control_button,
    ButtonVariant, ToastAnchor,
};

pub fn build_main_view(state: &AgentAppState, ctx: &mut UiContext, metrics: &EngineFrameMetrics) -> Element {
    let pal = ctx.palette();
    let mut body = row()
        .flex_grow(1.0)
        .min_height(0.0)
        .padding_xy(14.0, 12.0)
        .gap(12.0)
        .child(build_left_sidebar(state, ctx, &pal))
        .child(build_center_stream(state, ctx, &pal));

    if state.right_panel_open {
        body = body.child(build_right_panel(state, ctx, &pal));
    }

    col()
        .width_full()
        .height_full()
        .bg(pal.bg_canvas)
        .border(1.0, pal.border_default)
        .child(build_titlebar(state, ctx, &pal))
        .child(body)
        .child(build_status_bar(state, &pal, metrics))
        .into()
}

fn build_titlebar(state: &AgentAppState, ctx: &mut UiContext, pal: &ThemePalette) -> Div {
    let left = row()
        .align(Align::Center)
        .gap(10.0)
        .child(
            row().center().width(26.0).height(26.0).radius(7.0)
                .bg(pal.accent_subtle).border(1.0, pal.accent_muted)
                .child(ImageSvg::icon(VectorIcon::PrismMark, 15.0, pal.accent_primary)),
        )
        .child(Text::new("Prism Coder").size(14.0).semibold().color(pal.text_primary))
        .child(Text::new("沙箱安全编程助手").size(12.0).color(pal.text_muted))
        .child(status_badge(format!("WS: {}", state.workspace_name), pal.accent_primary, pal.accent_subtle, pal.accent_muted));

    let right = row()
        .align(Align::Center)
        .gap(7.0)
        .child(theme_capsule_toggle(ctx, WidgetId::from_label("btn_theme"), ACT_TOGGLE_THEME))
        .child(button(ctx, WidgetId::from_label("btn_api_cfg"), ACT_OPEN_SETTINGS, "API 配置", Some(VectorIcon::Bolt), ButtonVariant::Subtle, true))
        .child(button(ctx, WidgetId::from_label("btn_rich_report"), ACT_OPEN_RICH_REPORT, "Diff/报告窗", Some(VectorIcon::ExternalWindow), ButtonVariant::Secondary, true))
        .child(button(ctx, WidgetId::from_label("btn_toggle_right"), ACT_TOGGLE_RIGHT_PANEL, if state.right_panel_open { "收起检视" } else { "展开检视" }, None, ButtonVariant::Subtle, true))
        .child(Div::new().width(1.0).height(18.0).bg(pal.border_subtle))
        .child(window_control_button(ctx, WidgetId::from_label("win_min"), ACT_WIN_MIN, VectorIcon::Minimize, false))
        .child(window_control_button(ctx, WidgetId::from_label("win_max"), ACT_WIN_MAX, VectorIcon::Maximize, false))
        .child(window_control_button(ctx, WidgetId::from_label("win_close"), ACT_WIN_CLOSE, VectorIcon::Close, true));

    row().height(46.0).flex_shrink(0.0).align(Align::Center).justify(Justify::SpaceBetween)
        .padding_xy(14.0, 0.0).bg(pal.bg_card).border(1.0, pal.border_subtle).child(left).child(right)
}

fn build_left_sidebar(state: &AgentAppState, ctx: &mut UiContext, pal: &ThemePalette) -> Div {
    let files = state.filtered_files(ctx);
    let total = files.len();
    let selected_rel = state.selected_file.clone();
    let pal_row = *pal;

    let vlist = VirtualList::new(WidgetId::from_label(ID_FILE_VLIST), total, 28.0, move |idx| {
        let Some(f) = files.get(idx) else { return Div::new().height(26.0).into(); };
        let is_sel = selected_rel.as_deref() == Some(f.rel_path.as_str());
        let display_name = compact_rel_label(&f.rel_path);
        row().height(26.0).padding_xy(8.0, 0.0).radius(6.0)
            .bg(if is_sel { pal_row.accent_subtle } else { pal_row.bg_card })
            .border(1.0, if is_sel { pal_row.accent_muted } else { pal_row.bg_card })
            .align(Align::Center).justify(Justify::SpaceBetween)
            .on_click(WidgetId::from_label(&format!("file_row_{idx}")), ACT_FILE_ROW_BASE + idx as u32)
            .child(Text::new(display_name).size(11.8).color(if is_sel { pal_row.accent_primary } else { pal_row.text_primary }).ellipsis())
            .child(Text::new(format!("{}L", f.lines)).size(10.5).mono().color(pal_row.text_muted))
            .into()
    }).flex_grow(1.0).chrome(pal.bg_code_block, pal.border_subtle, 8.0, pal.border_subtle.with_alpha(0.35), pal.border_strong);

    let filter_input = styled_input(pal, ID_FILTER_INPUT, 32.0, 12.2, "过滤文件...");
    let presets = col().gap(5.0)
        .child(Text::new("快捷工程指令").size(11.5).semibold().color(pal.text_muted))
        .child(preset_row(ctx, pal, "preset_scan", ACT_PRESET_SCAN, "扫描项目结构", pal.accent_primary))
        .child(preset_row(ctx, pal, "preset_check", ACT_PRESET_CHECK, "运行 Cargo Check", pal.status_success))
        .child(preset_row(ctx, pal, "preset_git", ACT_PRESET_GIT, "Git 变更摘要", pal.status_warning))
        .child(preset_row(ctx, pal, "preset_loc", ACT_PRESET_LOC, "代码行数体检", pal.accent_hover));

    col().width(232.0).flex_shrink(0.0).apply(&BoxStyle::card(pal).padding_all(12.0).gap(10.0).radius(10.0))
        .child(
            row().align(Align::Center).justify(Justify::SpaceBetween)
                .child(Text::new(format!("沙箱源码 ({total})")).size(12.5).semibold().color(pal.text_primary))
                .child(mini_pill(ctx, pal, "btn_refresh_files", ACT_REFRESH_FILES, "刷新")),
        )
        .child(filter_input)
        .child(vlist)
        .child(divider(pal.border_subtle, false))
        .child(presets)
}

fn preset_row(ctx: &mut UiContext, pal: &ThemePalette, id: &str, tag: u32, title: &str, dot: prism_math::Color) -> Div {
    let wid = WidgetId::from_label(id);
    let hov = ctx.hovered_widget == Some(wid);
    row().height(28.0).padding_xy(9.0, 0.0).gap(8.0).radius(7.0).align(Align::Center)
        .bg(if hov { pal.bg_hover } else { pal.bg_subtle })
        .border(1.0, if hov { pal.border_default } else { pal.border_subtle })
        .on_click(wid, tag)
        .child(Div::new().width(6.0).height(6.0).radius(999.0).bg(dot))
        .child(Text::new(title).size(12.2).color(pal.text_primary))
}

fn build_center_stream(state: &AgentAppState, ctx: &mut UiContext, pal: &ThemePalette) -> Div {
    let total_pages = state.turns.len().max(1);
    let cur_idx = state.visible_turn_index();
    let cur_page = cur_idx.map(|i| i + 1).unwrap_or(1);

    let header = row().height(32.0).align(Align::Center).justify(Justify::SpaceBetween)
        .child(
            row().align(Align::Center).gap(8.0)
                .child(Text::new("Agent 对话与执行流").size(13.0).semibold().color(pal.text_primary))
                .child(status_badge(format!("Turn {cur_page}/{total_pages}"), pal.text_secondary, pal.bg_subtle, pal.border_subtle))
                .child(status_badge(state.config.effective_mode_label(), pal.accent_primary, pal.accent_subtle, pal.accent_muted)),
        )
        .child(
            row().align(Align::Center).gap(6.0)
                .child(mini_pill(ctx, pal, "btn_prev_turn", ACT_PAGE_PREV, "‹ 上一轮"))
                .child(mini_pill(ctx, pal, "btn_next_turn", ACT_PAGE_NEXT, "下一轮 ›"))
                .child(mini_pill(ctx, pal, "btn_clear_chat", ACT_CLEAR_CHAT, "清空")),
        );

    let mut stream_col = col().flex_grow(1.0).min_width(0.0).min_height(0.0).gap(8.0).clip();
    if state.turns.len() > 1 {
        stream_col = stream_col.child(build_rounds_overview(&state.turns, cur_idx, pal));
    }
    let turn_area: Element = if state.turns.is_empty() {
        col().apply(&BoxStyle::card(pal).padding_all(18.0).gap(8.0).radius(10.0))
            .child(Text::new("会话已清空").size(14.5).semibold().color(pal.text_primary))
            .child(Text::new("输入编程问题、文件路径，或点击左侧快捷指令立即开始。").size(13.5).color(pal.text_secondary).wrap())
            .into()
    } else {
        let turns_snapshot = state.turns.clone();
        let pal_v = *pal;
        VirtualList::new_variable(WidgetId::from_label(ID_CHAT_VLIST), turns_snapshot.len(), 240.0, move |idx| {
            let Some(turn) = turns_snapshot.get(idx) else {
                return Div::new().height(20.0).into();
            };
            col().min_width(0.0).padding_xy(2.0, 5.0)
                .child(build_turn_cards(turn, idx, &pal_v))
                .into()
        })
        .flex_grow(1.0)
        .chrome(
            prism_math::Color::TRANSPARENT,
            prism_math::Color::TRANSPARENT,
            0.0,
            pal.border_subtle.with_alpha(0.35),
            pal.border_strong,
        )
        .into()
    };

    col().flex_grow(1.0).min_width(0.0).gap(10.0)
        .child(header)
        .child(stream_col.child(turn_area))
        .child(build_composer(state, ctx, pal))
}

fn build_rounds_overview(turns: &[ChatTurn], cur_idx: Option<usize>, pal: &ThemePalette) -> Div {
    let mut list = col().gap(5.0).padding_xy(10.0, 8.0).radius(10.0).bg(pal.bg_card).border(1.0, pal.border_subtle)
        .child(Text::new(format!("多轮执行总览 ({} Rounds)", turns.len())).size(11.5).semibold().color(pal.text_muted));
    let start = turns.len().saturating_sub(4);
    for (idx, t) in turns.iter().enumerate().skip(start) {
        let is_cur = cur_idx == Some(idx);
        let has_block = t.tools.iter().any(|tl| !tl.ok);
        let dot_c = if has_block { pal.status_danger } else { pal.status_success };
        let tool_names = if t.tools.is_empty() {
            "no-tool".to_string()
        } else {
            t.tools.iter().map(|tl| format!("{}{}", tl.tool, if tl.ok { "✓" } else { "✕" })).collect::<Vec<_>>().join(" → ")
        };
        list = list.child(
            row().min_height(26.0).padding_xy(8.0, 4.0).gap(8.0).radius(7.0).align(Align::Center).justify(Justify::SpaceBetween)
                .bg(if is_cur { pal.accent_subtle } else { pal.bg_subtle })
                .border(1.0, if is_cur { pal.accent_muted } else { pal.border_subtle })
                .on_click(WidgetId::from_label(&format!("round_sel_{idx}")), ACT_SELECT_TURN_BASE + idx as u32)
                .child(
                    row().flex_grow(1.0).min_width(0.0).align(Align::Center).gap(7.0)
                        .child(Div::new().width(6.0).height(6.0).radius(999.0).bg(dot_c))
                        .child(Text::new(format!("R{}", idx + 1)).size(11.2).mono().semibold().color(if is_cur { pal.accent_primary } else { pal.text_secondary }))
                        .child(Text::new(t.prompt.as_str()).size(11.5).color(pal.text_primary).ellipsis()),
                )
                .child(Text::new(format!("{tool_names} · {}ms", t.duration_ms)).size(10.8).mono().color(if has_block { pal.status_danger } else { pal.text_muted })),
        );
    }
    list
}

fn build_turn_cards(turn: &ChatTurn, turn_idx: usize, pal: &ThemePalette) -> Div {
    let mut u_head = row().align(Align::Center).gap(8.0)
        .child(status_badge(format!("YOU · R{}", turn_idx + 1), pal.accent_primary, pal.accent_subtle, pal.accent_muted));
    if let Some(att) = &turn.attached_file {
        u_head = u_head.child(status_badge(format!("@{att}"), pal.text_secondary, pal.bg_subtle, pal.border_subtle));
    }
    let user_card = col().min_width(0.0).padding_xy(14.0, 10.0).gap(6.0).radius(10.0)
        .bg(pal.bg_elevated).border(1.0, pal.border_subtle)
        .child(u_head)
        .child(Text::new(turn.prompt.as_str()).size(13.2).color(pal.text_primary).wrap());

    let mut container = col().min_width(0.0).gap(8.0).child(user_card);
    if !turn.tools.is_empty() {
        let mut pills_col = col().gap(5.0);
        for chunk in turn.tools.chunks(3) {
            let mut trow = row().gap(6.0).align(Align::Center);
            for tl in chunk {
                let dc = if tl.ok { pal.status_success } else { pal.status_danger };
                trow = trow.child(
                    row().align(Align::Center).gap(6.0).padding_xy(9.0, 4.0).radius(999.0)
                        .bg(pal.bg_card).border(1.0, if tl.ok { pal.border_subtle } else { pal.status_danger })
                        .child(Div::new().width(6.0).height(6.0).radius(999.0).bg(dc))
                        .child(Text::new(format!("{} · {} · {}ms", tl.tool, tl.detail, tl.duration_ms)).size(11.0).mono().color(if tl.ok { pal.text_secondary } else { pal.status_danger })),
                );
            }
            pills_col = pills_col.child(trow);
        }
        container = container.child(pills_col);
    }

    let meta = if turn.duration_ms > 0 { format!("{} · {}ms · ~{} tok", turn.mode_label, turn.duration_ms, turn.est_tokens) } else { format!("{} · running", turn.mode_label) };
    let mut reply_card = col().min_width(0.0).padding_xy(14.0, 12.0).gap(8.0).radius(10.0)
        .bg(pal.bg_card).border(1.0, pal.border_subtle)
        .child(
            row().align(Align::Center).gap(8.0)
                .child(Text::new("PRISM CODER").size(12.0).semibold().color(pal.accent_primary))
                .child(status_badge(&meta, pal.text_muted, pal.bg_subtle, pal.border_subtle)),
        )
        .child(inline_markdown_text(turn.reply.as_str(), 13.2, pal).wrap());

    if let Some(code) = &turn.code {
        reply_card = reply_card.child(
            col().min_width(0.0).radius(8.0).bg(pal.bg_code_block).border(1.0, pal.border_default)
                .child(
                    row().height(28.0).padding_xy(10.0, 0.0).bg(pal.bg_subtle).align(Align::Center).justify(Justify::SpaceBetween)
                        .child(Text::new(format!("{} · {}", code.lang, code.title)).size(11.2).mono().color(pal.text_secondary))
                        .child(
                            row().padding_xy(8.0, 2.0).radius(5.0).bg(pal.bg_elevated).border(1.0, pal.border_default)
                                .on_click(WidgetId::from_label(&format!("copy_code_{turn_idx}")), ACT_COPY_CODE_BASE + turn_idx as u32)
                                .child(Text::new("复制").size(11.0).color(pal.text_primary)),
                        ),
                )
                .child(col().min_width(0.0).padding_xy(10.0, 8.0).child(Text::new(code.content.as_str()).size(11.5).mono().color(pal.text_primary).wrap())),
        );
    }
    container.child(reply_card)
}

fn build_composer(state: &AgentAppState, ctx: &mut UiContext, pal: &ThemePalette) -> Div {
    let input = styled_input(pal, ID_COMPOSER_INPUT, 36.0, 13.2, "输入编程指令或沙箱任务（Enter 发送）").flex_grow(1.0);
    let (dot_c, st_txt) = if state.is_running { (pal.status_warning, "后台工具链执行中...") } else { (pal.status_success, "空闲休眠 · 0.0% CPU · Canonical Path Jail 已启用") };
    let mut box_col = col().padding_xy(12.0, 9.0).gap(7.0).radius(12.0).bg(pal.bg_card).border(1.0, pal.border_default);

    if let Some(att) = &state.attached_file {
        box_col = box_col.child(
            row().align(Align::Center).gap(8.0)
                .child(status_badge(format!("上下文 @{att}"), pal.accent_primary, pal.accent_subtle, pal.accent_muted))
                .child(mini_pill(ctx, pal, "btn_clear_att", ACT_CLEAR_ATTACHED, "移除")),
        );
    }
    box_col
        .child(
            row().align(Align::Center).gap(8.0).child(input)
                .child(button(ctx, WidgetId::from_label("btn_send"), ACT_SEND_PROMPT, if state.is_running { "执行中" } else { "发送指令" }, Some(VectorIcon::Bolt), ButtonVariant::Primary, false)),
        )
        .child(
            row().align(Align::Center).justify(Justify::SpaceBetween)
                .child(row().align(Align::Center).gap(6.0).child(Div::new().width(6.0).height(6.0).radius(999.0).bg(dot_c)).child(Text::new(st_txt).size(11.0).color(pal.text_muted)))
                .child(Text::new("Enter 发送 · Key 已脱敏 · F12 透视镜").size(10.8).color(pal.text_muted)),
        )
}

fn build_right_panel(state: &AgentAppState, ctx: &mut UiContext, pal: &ThemePalette) -> Div {
    let tabs = row().gap(6.0)
        .child(button(ctx, WidgetId::from_label("tab_preview"), ACT_RIGHT_TAB_PREVIEW, "文件预览", None, if state.right_tab == RightTab::Preview { ButtonVariant::Primary } else { ButtonVariant::Subtle }, false))
        .child(button(ctx, WidgetId::from_label("tab_steps"), ACT_RIGHT_TAB_STEPS, "执行遥测", None, if state.right_tab == RightTab::Steps { ButtonVariant::Primary } else { ButtonVariant::Subtle }, false));

    let content = match state.right_tab {
        RightTab::Preview => col().flex_grow(1.0).min_width(0.0).min_height(0.0).gap(8.0)
            .child(Text::new(state.selected_file.as_deref().unwrap_or("未选择文件")).size(11.8).mono().color(pal.accent_primary).ellipsis())
            .child(
                col().flex_grow(1.0).min_width(0.0).min_height(0.0).padding_all(10.0).radius(8.0).bg(pal.bg_code_block).border(1.0, pal.border_subtle).clip()
                    .child(Text::new(state.selected_preview.as_str()).size(11.2).mono().color(pal.text_secondary).wrap()),
            )
            .child(
                row().flex_shrink(0.0).gap(6.0)
                    .child(button(ctx, WidgetId::from_label("btn_attach_sel"), ACT_ATTACH_SELECTED, "加入上下文", None, ButtonVariant::Secondary, false))
                    .child(button(ctx, WidgetId::from_label("btn_copy_prev"), ACT_COPY_PREVIEW, "复制", None, ButtonVariant::Subtle, false)),
            ),
        RightTab::Steps => {
            let all_tools: Vec<(usize, &crate::agent_worker::ToolCallLog)> = state.turns.iter().enumerate()
                .flat_map(|(idx, t)| t.tools.iter().map(move |tl| (idx + 1, tl)))
                .collect();
            let blocked_cnt = all_tools.iter().filter(|(_, tl)| !tl.ok).count();
            let mut steps_col = col().gap(5.0).min_height(0.0).clip();
            for (r, t) in all_tools.iter().rev().take(6).rev() {
                let tc = if t.ok { pal.accent_primary } else { pal.status_danger };
                steps_col = steps_col.child(
                    col().padding_xy(9.0, 6.0).gap(2.0).radius(7.0).bg(pal.bg_subtle).border(1.0, if t.ok { pal.border_subtle } else { pal.status_danger })
                        .child(Text::new(format!("[R{r}] {} ({}ms)", t.tool, t.duration_ms)).size(11.2).mono().color(tc))
                        .child(Text::new(t.detail.as_str()).size(11.0).color(pal.text_secondary).ellipsis()),
                );
            }
            col().flex_grow(1.0).min_height(0.0).gap(7.0)
                .child(stat_row(pal, "对话轮次", format!("{}", state.turns.len())))
                .child(stat_row(pal, "工具调用 / 拦截", format!("{} / {}", all_tools.len(), blocked_cnt)))
                .child(stat_row(pal, "最近耗时", format!("{} ms", state.last_duration_ms)))
                .child(stat_row(pal, "累计 Tokens", format!("~{}", state.total_tokens)))
                .child(divider(pal.border_subtle, false))
                .child(Text::new("工具调用轨迹").size(11.8).semibold().color(pal.text_primary))
                .child(steps_col)
        }
    };

    col().width(270.0).flex_shrink(0.0).min_height(0.0).apply(&BoxStyle::card(pal).padding_all(12.0).gap(10.0).radius(10.0))
        .child(tabs.flex_shrink(0.0)).child(content)
}

fn compact_rel_label(rel: &str) -> String {
    let trimmed = rel.trim_start_matches("apps/").trim_start_matches("crates/").replace("/src/", "/");
    let parts: Vec<&str> = trimmed.split('/').collect();
    if parts.len() >= 2 { format!("{}/{}", parts[0], parts[parts.len() - 1]) } else { trimmed }
}

fn stat_row(pal: &ThemePalette, lbl: &str, val: String) -> Div {
    row().padding_xy(10.0, 5.0).radius(7.0).bg(pal.bg_subtle).align(Align::Center).justify(Justify::SpaceBetween)
        .child(Text::new(lbl).size(11.5).color(pal.text_secondary))
        .child(Text::new(val).size(11.8).mono().semibold().color(pal.text_primary))
}

fn mini_pill(ctx: &mut UiContext, pal: &ThemePalette, id: &str, tag: u32, lbl: &str) -> Div {
    let wid = WidgetId::from_label(id);
    let hov = ctx.hovered_widget == Some(wid);
    row().height(24.0).padding_xy(9.0, 0.0).radius(6.0).align(Align::Center)
        .bg(if hov { pal.bg_hover } else { pal.bg_subtle }).border(1.0, pal.border_subtle)
        .on_click(wid, tag).child(Text::new(lbl).size(11.5).color(pal.text_secondary))
}

fn styled_input(pal: &ThemePalette, id: &str, h: f32, sz: f32, ph: &str) -> TextInput {
    TextInput::new(WidgetId::from_label(id)).height(h).font_size(sz).placeholder(ph)
        .style_colors(pal.bg_subtle, pal.border_default, pal.border_focus, pal.text_primary, pal.text_muted, pal.accent_primary)
}

fn build_status_bar(state: &AgentAppState, pal: &ThemePalette, metrics: &EngineFrameMetrics) -> Div {
    row().height(28.0).flex_shrink(0.0).align(Align::Center).justify(Justify::SpaceBetween)
        .padding_xy(16.0, 0.0).bg(pal.bg_card).border(1.0, pal.border_subtle)
        .child(
            row().gap(14.0).align(Align::Center)
                .child(Text::new(format!("DrawCalls: {}", metrics.draw_calls)).size(11.2).mono().color(pal.status_success))
                .child(Text::new(format!("Atlas: {:.2}% ({}) · Build: {:.2}ms", metrics.atlas_occupancy_pct, metrics.atlas_entries, metrics.frame_build_ms)).size(11.2).mono().color(pal.text_secondary)),
        )
        .child(
            row().gap(14.0).align(Align::Center)
                .child(Text::new(format!("Mode: {} · Key: {}", state.config.effective_mode_label(), mask_key_preview(&state.config.api_key))).size(11.2).mono().color(pal.accent_primary))
                .child(Text::new(format!("{} · 0 Resident WV2", metrics.backend_label)).size(11.2).mono().color(pal.text_muted)),
        )
}

pub fn build_overlays(state: &AgentAppState, ctx: &mut UiContext, _metrics: &EngineFrameMetrics) -> Vec<Element> {
    let pal = ctx.palette();
    let mut out = Vec::with_capacity(2);
    let motion = state.modal_motion(ctx.active_theme_id.is_dark());
    if state.settings_open || !motion.is_hidden() {
        let a = motion.content_alpha;
        let key_lbl = format!("API Key (当前: {}，留空保持不变)", mask_key_preview(&state.config.api_key));
        let body = col().gap(10.0)
            .child(
                row().align(Align::Center).justify(Justify::SpaceBetween)
                    .child(Text::new("服务提供商").size(12.5).color(pal.text_secondary.with_alpha(a)))
                    .child(button(ctx, WidgetId::from_label("cfg_provider"), ACT_SETTINGS_PROVIDER_CYCLE, state.draft_provider.label(), None, ButtonVariant::Secondary, false)),
            )
            .child(cfg_field(&pal, a, "Base URL", ID_CFG_BASE_URL, "https://generativelanguage.googleapis.com/v1beta"))
            .child(cfg_field(&pal, a, "Model", ID_CFG_MODEL, "gemini-4-neon / gemini-2.5-flash"))
            .child(cfg_field(&pal, a, &key_lbl, ID_CFG_API_KEY, "输入新 Key 以更新 (AIza**** / AQ.A****)"));
        let footer = row().gap(8.0)
            .child(button(ctx, WidgetId::from_label("cfg_clear"), ACT_SETTINGS_CLEAR_KEY, "清空 Key", None, ButtonVariant::Subtle, false))
            .child(button(ctx, WidgetId::from_label("cfg_cancel"), ACT_SETTINGS_CLOSE, "取消", None, ButtonVariant::Secondary, false))
            .child(button(ctx, WidgetId::from_label("cfg_save"), ACT_SETTINGS_SAVE, "保存配置", None, ButtonVariant::Primary, false));
        out.push(modal_view(&pal, &state.settings_modal_spec(), motion, WidgetId::from_label(ID_SETTINGS_BACKDROP), ACT_SETTINGS_BACKDROP, body.into(), Some(footer.into())).into());
    }
    if !state.toasts.is_empty() {
        out.push(toast_stack_view(&pal, &state.toasts, ToastAnchor::TopRight, WidgetId::from_label(ID_TOAST_BASE), ACT_DISMISS_TOAST).into());
    }
    out
}

fn cfg_field(pal: &ThemePalette, alpha: f32, title: &str, id: &str, ph: &str) -> Div {
    col().gap(4.0)
        .child(Text::new(title).size(12.0).color(pal.text_secondary.with_alpha(alpha)))
        .child(styled_input(pal, id, 34.0, 12.8, ph))
}
