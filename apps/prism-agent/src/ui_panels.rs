//! 左右磨砂毛玻璃侧栏（左侧沙箱源码与快捷指令 + 右侧文件预览与执行遥测）

use crate::glass_themes::GlassThemeTokens;
use crate::state::{
    AgentAppState, RightTab, ACT_ATTACH_SELECTED, ACT_COPY_PREVIEW, ACT_FILE_ROW_BASE,
    ACT_PRESET_CHECK, ACT_PRESET_GIT, ACT_PRESET_LOC, ACT_PRESET_SCAN, ACT_REFRESH_FILES,
    ACT_RIGHT_TAB_PREVIEW, ACT_RIGHT_TAB_STEPS, ID_FILE_VLIST, ID_FILTER_INPUT,
};
use crate::ui_chat::glass_mini_pill;
use prism_core::{
    col, divider, row, Align, Div, Justify, Text, TextInput, UiContext, VirtualList, WidgetId,
};
use prism_math::Color;

pub fn build_left_sidebar(state: &AgentAppState, ctx: &mut UiContext, tk: &GlassThemeTokens) -> Div {
    let files = state.filtered_files(ctx);
    let total = files.len();
    let selected_rel = state.selected_file.clone();
    let tk_row = *tk;

    let vlist = VirtualList::new(WidgetId::from_label(ID_FILE_VLIST), total, 28.0, move |idx| {
        let Some(f) = files.get(idx) else { return Div::new().height(26.0).into(); };
        let is_sel = selected_rel.as_deref() == Some(f.rel_path.as_str());
        let display_name = compact_rel_label(&f.rel_path);
        row()
            .height(26.0).padding_xy(8.0, 0.0).radius(7.0).align(Align::Center).justify(Justify::SpaceBetween)
            .bg(if is_sel { tk_row.sub_surface_active } else { Color::TRANSPARENT })
            .border(1.0, if is_sel { tk_row.ai_badge_border } else { Color::TRANSPARENT })
            .on_click(WidgetId::from_label(&format!("file_row_{idx}")), ACT_FILE_ROW_BASE + idx as u32)
            .child(Text::new(display_name).size(11.8).color(if is_sel { tk_row.ai_badge_text } else { tk_row.ai_text_primary }).ellipsis())
            .child(Text::new(format!("{}L", f.lines)).size(10.5).mono().color(tk_row.ai_text_muted))
            .into()
    })
    .flex_grow(1.0)
    .chrome(tk.sub_surface, tk.panel_border, 10.0, tk.panel_border.with_alpha(0.30), tk.panel_border_strong);

    let filter_input = TextInput::new(WidgetId::from_label(ID_FILTER_INPUT))
        .height(31.0).font_size(12.0).placeholder("过滤文件...")
        .style_colors(tk.input_bg, tk.input_border, tk.input_focus, tk.input_text, tk.input_placeholder, tk.ai_inline_code);

    let presets = col().flex_shrink(0.0).gap(5.0)
        .child(Text::new("快捷工程指令").size(11.4).semibold().color(tk.ai_text_muted))
        .child(preset_row(ctx, tk, "preset_scan", ACT_PRESET_SCAN, "扫描项目结构", tk.ai_inline_code))
        .child(preset_row(ctx, tk, "preset_check", ACT_PRESET_CHECK, "运行 Cargo Check", tk.tool_pill_dot))
        .child(preset_row(ctx, tk, "preset_git", ACT_PRESET_GIT, "Git 变更摘要", tk.ui_palette.status_warning))
        .child(preset_row(ctx, tk, "preset_loc", ACT_PRESET_LOC, "代码行数体检", tk.palette.swatch_color()));

    col()
        .width(226.0).flex_shrink(0.0).min_height(0.0).padding_all(12.0).gap(9.0).radius(14.0)
        .bg_gradient(tk.panel_bg_top, tk.panel_bg_bottom)
        .backdrop_glass(tk.panel_glass).specular_rim(tk.panel_rim)
        .border(1.0, tk.panel_border).shadow(18.0, 6.0, tk.panel_shadow)
        .child(
            row().flex_shrink(0.0).align(Align::Center).justify(Justify::SpaceBetween)
                .child(Text::new(format!("沙箱源码 ({total})")).size(12.4).semibold().color(tk.ai_text_primary))
                .child(glass_mini_pill(ctx, tk, "btn_refresh_files", ACT_REFRESH_FILES, "刷新")),
        )
        .child(filter_input)
        .child(vlist)
        .child(divider(tk.panel_border, false))
        .child(presets)
}

fn preset_row(ctx: &mut UiContext, tk: &GlassThemeTokens, id: &str, tag: u32, title: &str, dot: Color) -> Div {
    let wid = WidgetId::from_label(id);
    let hov = ctx.hovered_widget == Some(wid);
    row()
        .height(28.0).padding_xy(9.0, 0.0).gap(8.0).radius(8.0).align(Align::Center)
        .bg(if hov { tk.sub_surface_hover } else { tk.sub_surface })
        .border(1.0, if hov { tk.panel_border_strong } else { tk.panel_border })
        .on_click(wid, tag)
        .child(Div::new().width(6.0).height(6.0).radius(999.0).bg(dot))
        .child(Text::new(title).size(12.0).color(tk.ai_text_primary))
}

pub fn build_right_panel(state: &AgentAppState, ctx: &mut UiContext, tk: &GlassThemeTokens) -> Div {
    let tabs = row().flex_shrink(0.0).gap(6.0)
        .child(glass_tab_btn(ctx, tk, "tab_preview", ACT_RIGHT_TAB_PREVIEW, "文件预览", state.right_tab == RightTab::Preview))
        .child(glass_tab_btn(ctx, tk, "tab_steps", ACT_RIGHT_TAB_STEPS, "执行遥测", state.right_tab == RightTab::Steps));

    let content = match state.right_tab {
        RightTab::Preview => {
            // 修复右侧文件预览大空白 Bug：固定高度 `row` 包裹 `.ellipsis()` 标题，杜绝纵向 `flex_grow: 1.0`
            let file_header = row()
                .height(26.0).flex_shrink(0.0).min_width(0.0).padding_xy(9.0, 0.0).radius(7.0)
                .align(Align::Center).bg(tk.sub_surface).border(1.0, tk.panel_border)
                .child(
                    Text::new(state.selected_file.as_deref().unwrap_or("未选择文件"))
                        .size(11.6).mono().semibold().color(tk.ai_inline_code).ellipsis(),
                );
            col().flex_grow(1.0).min_width(0.0).min_height(0.0).gap(8.0)
                .child(file_header)
                .child(
                    col().flex_grow(1.0).min_width(0.0).min_height(0.0).padding_all(10.0).radius(10.0)
                        .bg(tk.code_card_bg).border(1.0, tk.code_card_border).clip()
                        .child(Text::new(state.selected_preview.as_str()).size(11.2).mono().color(tk.ai_text_secondary).wrap()),
                )
                .child(
                    row().flex_shrink(0.0).gap(6.0)
                        .child(glass_panel_btn(ctx, tk, "btn_attach_sel", ACT_ATTACH_SELECTED, "加入上下文", true))
                        .child(glass_panel_btn(ctx, tk, "btn_copy_prev", ACT_COPY_PREVIEW, "复制", false)),
                )
        }
        RightTab::Steps => {
            let all_tools: Vec<(usize, &crate::agent_worker::ToolCallLog)> = state.turns.iter().enumerate()
                .flat_map(|(idx, t)| t.tools.iter().map(move |tl| (idx + 1, tl))).collect();
            let blocked_cnt = all_tools.iter().filter(|(_, tl)| !tl.ok).count();
            let mut steps_col = col().flex_grow(1.0).gap(5.0).min_height(0.0).clip();
            for (r, t) in all_tools.iter().rev().take(6).rev() {
                let tc = if t.ok { tk.ai_inline_code } else { tk.tool_err_text };
                steps_col = steps_col.child(
                    col().flex_shrink(0.0).padding_xy(9.0, 6.0).gap(2.0).radius(8.0)
                        .bg(tk.sub_surface).border(1.0, if t.ok { tk.panel_border } else { tk.tool_err_border })
                        .child(Text::new(format!("[R{r}] {} ({}ms)", t.tool, t.duration_ms)).size(11.1).mono().color(tc))
                        .child(row().min_width(0.0).child(Text::new(t.detail.as_str()).size(10.9).color(tk.ai_text_secondary).ellipsis())),
                );
            }
            col().flex_grow(1.0).min_height(0.0).gap(7.0)
                .child(stat_row(tk, "对话轮次", format!("{}", state.turns.len())))
                .child(stat_row(tk, "工具调用 / 拦截", format!("{} / {}", all_tools.len(), blocked_cnt)))
                .child(stat_row(tk, "最近耗时", format!("{} ms", state.last_duration_ms)))
                .child(stat_row(tk, "累计 Tokens", format!("~{}", state.total_tokens)))
                .child(divider(tk.panel_border, false))
                .child(Text::new("工具调用轨迹").size(11.6).semibold().color(tk.ai_text_primary))
                .child(steps_col)
        }
    };

    col()
        .width(274.0).flex_shrink(0.0).min_height(0.0).padding_all(12.0).gap(9.0).radius(14.0)
        .bg_gradient(tk.panel_bg_top, tk.panel_bg_bottom)
        .backdrop_glass(tk.panel_glass).specular_rim(tk.panel_rim)
        .border(1.0, tk.panel_border).shadow(18.0, 6.0, tk.panel_shadow)
        .child(tabs)
        .child(content)
}

fn glass_tab_btn(ctx: &mut UiContext, tk: &GlassThemeTokens, id: &str, tag: u32, lbl: &str, active: bool) -> Div {
    let wid = WidgetId::from_label(id);
    let hov = ctx.hovered_widget == Some(wid);
    row()
        .flex_grow(1.0).height(30.0).radius(9.0).align(Align::Center).justify(Justify::Center)
        .bg(if active { tk.send_btn_bg } else if hov { tk.sub_surface_hover } else { tk.sub_surface })
        .specular_rim(if active && tk.glass_enabled { 0.45 } else { 0.0 })
        .border(1.0, if active { tk.send_btn_border } else { tk.panel_border })
        .on_click(wid, tag)
        .child(Text::new(lbl).size(12.2).semibold().color(if active { tk.send_btn_text } else { tk.ai_text_secondary }))
}

fn glass_panel_btn(ctx: &mut UiContext, tk: &GlassThemeTokens, id: &str, tag: u32, lbl: &str, primary: bool) -> Div {
    let wid = WidgetId::from_label(id);
    let hov = ctx.hovered_widget == Some(wid);
    row()
        .height(30.0).padding_xy(12.0, 0.0).radius(8.0).align(Align::Center)
        .bg(if primary {
            if hov { tk.ai_badge_bg.lerp_linear(Color::WHITE, 0.1) } else { tk.ai_badge_bg }
        } else if hov { tk.sub_surface_hover } else { tk.sub_surface })
        .border(1.0, if primary { tk.ai_badge_border } else { tk.panel_border })
        .on_click(wid, tag)
        .child(Text::new(lbl).size(12.0).semibold().color(if primary { tk.ai_badge_text } else { tk.ai_text_secondary }))
}

fn compact_rel_label(rel: &str) -> String {
    let trimmed = rel.trim_start_matches("apps/").trim_start_matches("crates/").replace("/src/", "/");
    let parts: Vec<&str> = trimmed.split('/').collect();
    if parts.len() >= 2 { format!("{}/{}", parts[0], parts[parts.len() - 1]) } else { trimmed }
}

fn stat_row(tk: &GlassThemeTokens, lbl: &str, val: String) -> Div {
    row()
        .flex_shrink(0.0).padding_xy(10.0, 5.0).radius(8.0).bg(tk.sub_surface).border(1.0, tk.panel_border)
        .align(Align::Center).justify(Justify::SpaceBetween)
        .child(Text::new(lbl).size(11.4).color(tk.ai_text_secondary))
        .child(Text::new(val).size(11.6).mono().semibold().color(tk.ai_text_primary))
}
