//! 无缝左右琉璃侧栏（左 228px 工作区文件树 + 3 条快捷指令；右 296px 语法高亮预览与执行遥测）

use crate::glass_themes::GlassThemeTokens;
use crate::state::{
    AgentAppState, RightTab, ACT_ATTACH_SELECTED, ACT_COPY_PREVIEW, ACT_FILE_ROW_BASE,
    ACT_PRESET_CHECK, ACT_PRESET_PE, ACT_PRESET_SCAN, ACT_REFRESH_FILES, ACT_RIGHT_TAB_PREVIEW,
    ACT_RIGHT_TAB_STEPS, ID_FILE_VLIST, ID_FILTER_INPUT,
};
use crate::syntax_hl::highlight_numbered_preview;
use prism_core::{
    col, divider, row, Align, Div, ImageSvg, Justify, Text, TextInput, UiContext, VirtualList,
    WidgetId,
};
use prism_math::Color;

const SEARCH_ICON_SVG: &str = r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="7"/><line x1="20" y1="20" x2="16.5" y2="16.5"/></svg>"#;

pub fn build_left_sidebar(state: &AgentAppState, ctx: &mut UiContext, tk: &GlassThemeTokens) -> Div {
    let files = state.filtered_files(ctx);
    let total = files.len();
    let selected_rel = state.selected_file.clone();
    let hovered_id = ctx.hovered_widget;
    let tk_row = *tk;

    let refresh_id = WidgetId::from_label("btn_refresh_files");
    let refresh_hov = ctx.is_hovered(refresh_id);
    let header = row()
        .flex_shrink(0.0)
        .padding_xy(6.0, 0.0)
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .child(
            Text::new(format!("工作区 · {total}"))
                .size(11.0)
                .semibold()
                .color(tk.text_muted),
        )
        .child(
            row()
                .height(28.0)
                .padding_xy(8.0, 0.0)
                .radius(6.0)
                .align(Align::Center)
                .bg(if refresh_hov { tk.hover_fill } else { Color::TRANSPARENT })
                .on_click(refresh_id, ACT_REFRESH_FILES)
                .child(
                    Text::new("刷新")
                        .size(11.0)
                        .color(if refresh_hov { tk.text_primary } else { tk.text_secondary }),
                ),
        );

    let filter_id = WidgetId::from_label(ID_FILTER_INPUT);
    let filter_focused = ctx.is_focused(filter_id);
    let search_box = row()
        .height(32.0)
        .flex_shrink(0.0)
        .padding_ltrb(10.0, 0.0, 6.0, 0.0)
        .gap(0.0)
        .radius(8.0)
        .align(Align::Center)
        .bg(tk.input_subtle)
        .border(
            1.0,
            if filter_focused {
                tk.accent_soft_border
            } else {
                tk.input_border
            },
        )
        .child(ImageSvg::svg_tinted(SEARCH_ICON_SVG, 13.0, tk.text_muted))
        .child(
            TextInput::new(filter_id)
                .height(30.0)
                .font_size(12.2)
                .placeholder("过滤文件...")
                .flex_grow(1.0)
                .style_colors(
                    Color::TRANSPARENT,
                    Color::TRANSPARENT,
                    Color::TRANSPARENT,
                    tk.text_primary,
                    tk.text_muted,
                    tk.accent,
                )
                .borderless(),
        );

    let vlist = VirtualList::new(WidgetId::from_label(ID_FILE_VLIST), total, 34.0, move |idx| {
        let Some(f) = files.get(idx) else {
            return Div::new().height(32.0).into();
        };
        let row_id = WidgetId::from_label(&format!("file_row_{idx}"));
        let is_sel = selected_rel.as_deref() == Some(f.rel_path.as_str());
        let is_hov = hovered_id == Some(row_id);
        let display_name = compact_rel_label(&f.rel_path);
        let name_txt = if is_sel {
            Text::new(display_name)
                .size(12.5)
                .semibold()
                .color(tk_row.text_primary)
                .ellipsis()
        } else {
            Text::new(display_name)
                .size(12.5)
                .color(if is_hov { tk_row.text_primary } else { tk_row.text_secondary })
                .ellipsis()
        };

        // 严格防撞车 + 防切底双栏：左名 height(26.0) 保下伸部 100% 完整，右行数留足右侧间距不挤贴滚动条
        row()
            .height(32.0)
            .padding_ltrb(8.0, 0.0, 10.0, 0.0)
            .gap(8.0)
            .radius(6.0)
            .align(Align::Center)
            .bg(if is_sel {
                tk_row.active_fill
            } else if is_hov {
                tk_row.hover_fill
            } else {
                Color::TRANSPARENT
            })
            .on_click(row_id, ACT_FILE_ROW_BASE + idx as u32)
            .child(
                row()
                    .flex_grow(1.0)
                    .min_width(0.0)
                    .height(26.0)
                    .align(Align::Center)
                    .clip()
                    .child(name_txt),
            )
            .child(
                row()
                    .flex_shrink(0.0)
                    .align(Align::Center)
                    .child(Text::new(format!("{}L", f.lines)).size(11.0).mono().color(tk_row.text_muted)),
            )
            .into()
    })
    .flex_grow(1.0)
    .chrome(
        Color::TRANSPARENT,
        Color::TRANSPARENT,
        0.0,
        Color::TRANSPARENT,
        tk.scrollbar_thumb,
    );

    let quick_cmds = col()
        .flex_shrink(0.0)
        .padding_ltrb(0.0, 2.0, 0.0, 0.0)
        .gap(2.0)
        .child(
            row()
                .padding_ltrb(8.0, 0.0, 8.0, 4.0)
                .child(Text::new("快捷指令").size(11.0).color(tk.text_muted)),
        )
        .child(quick_cmd_row(ctx, tk, "preset_scan", ACT_PRESET_SCAN, "扫描项目结构"))
        .child(quick_cmd_row(ctx, tk, "preset_check", ACT_PRESET_CHECK, "运行 Cargo Check"))
        .child(quick_cmd_row(ctx, tk, "preset_pe", ACT_PRESET_PE, "检查 PE 导入表"));

    col()
        .width(228.0)
        .flex_shrink(0.0)
        .min_height(0.0)
        .padding_xy(10.0, 12.0)
        .gap(10.0)
        .bg(tk.sidebar_bg)
        .backdrop_glass(tk.surface_glass)
        .child(header)
        .child(search_box)
        .child(vlist)
        .child(divider(tk.hairline, false))
        .child(quick_cmds)
}

fn quick_cmd_row(ctx: &mut UiContext, tk: &GlassThemeTokens, id: &str, tag: u32, title: &str) -> Div {
    let wid = WidgetId::from_label(id);
    let hov = ctx.is_hovered(wid);
    row()
        .height(32.0)
        .padding_xy(8.0, 0.0)
        .radius(6.0)
        .align(Align::Center)
        .bg(if hov { tk.hover_fill } else { Color::TRANSPARENT })
        .on_click(wid, tag)
        .child(
            Text::new(title)
                .size(12.5)
                .color(if hov { tk.text_primary } else { tk.text_secondary }),
        )
}

pub fn build_right_inspector(
    state: &AgentAppState,
    ctx: &mut UiContext,
    tk: &GlassThemeTokens,
    panel_width: f32,
) -> Div {
    let seg_tabs = row()
        .flex_shrink(0.0)
        .padding_all(3.0)
        .gap(3.0)
        .radius(10.0)
        .bg(tk.tab_track_bg)
        .child(seg_tab_btn(ctx, tk, "tab_preview", ACT_RIGHT_TAB_PREVIEW, "文件预览", state.right_tab == RightTab::Preview))
        .child(seg_tab_btn(ctx, tk, "tab_steps", ACT_RIGHT_TAB_STEPS, "执行遥测", state.right_tab == RightTab::Steps));

    let content = match state.right_tab {
        RightTab::Preview => build_preview_tab(state, ctx, tk),
        RightTab::Steps => build_steps_tab(state, tk),
    };

    col()
        .width(panel_width)
        .flex_shrink(0.0)
        .min_height(0.0)
        .padding_all(12.0)
        .gap(10.0)
        .bg(tk.inspector_bg)
        .backdrop_glass(tk.surface_glass)
        .clip()
        .child(seg_tabs)
        .child(content)
}

fn build_preview_tab(state: &AgentAppState, ctx: &mut UiContext, tk: &GlassThemeTokens) -> Div {
    let title = state.selected_file.as_deref().unwrap_or("Cargo.toml");
    let header = row()
        .flex_shrink(0.0)
        .padding_xy(4.0, 0.0)
        .gap(8.0)
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .child(
            row()
                .flex_grow(1.0)
                .min_width(0.0)
                .height(24.0)
                .align(Align::Center)
                .clip()
                .child(Text::new(title).size(12.0).mono().semibold().color(tk.text_primary).ellipsis()),
        )
        .child(
            row()
                .flex_shrink(0.0)
                .child(Text::new("UTF-8").size(11.0).mono().color(tk.text_muted)),
        );

    let spans = highlight_numbered_preview(
        state.selected_preview.as_str(),
        state.selected_file.as_deref(),
        &tk.syntax,
        tk.text_muted,
    );
    let code_box = col()
        .flex_grow(1.0)
        .min_width(0.0)
        .min_height(0.0)
        .padding_xy(12.0, 12.0)
        .radius(10.0)
        .bg(tk.code_block_bg)
        .hover_sheen(tk.card_hover_sheen)
        .border(1.0, tk.code_block_border)
        .shadow(18.0, 6.0, tk.bubble_shadow)
        .clip()
        .child(Text::spans(spans).size(11.0).mono().color(tk.syntax.code_fg).wrap());

    let actions = row()
        .flex_shrink(0.0)
        .gap(8.0)
        .child(soft_action_btn(ctx, tk, "btn_attach_sel", ACT_ATTACH_SELECTED, "加入上下文", true))
        .child(soft_action_btn(ctx, tk, "btn_copy_prev", ACT_COPY_PREVIEW, "复制", false));

    col()
        .flex_grow(1.0)
        .min_width(0.0)
        .min_height(0.0)
        .gap(10.0)
        .child(header)
        .child(code_box)
        .child(actions)
}

fn build_steps_tab(state: &AgentAppState, tk: &GlassThemeTokens) -> Div {
    let all_tools: Vec<(usize, &crate::agent_worker::ToolCallLog)> = state
        .turns
        .iter()
        .enumerate()
        .flat_map(|(idx, t)| t.tools.iter().map(move |tl| (idx + 1, tl)))
        .collect();
    let blocked_cnt = all_tools.iter().filter(|(_, tl)| !tl.ok).count();

    let mut steps_col = col().flex_grow(1.0).gap(8.0).min_height(0.0).clip();
    for (r, t) in all_tools.iter().rev().take(8).rev() {
        let dot_c = if t.ok { tk.status_green } else { tk.status_err };
        let fg = if t.ok { tk.tool_fg } else { tk.status_err };
        steps_col = steps_col.child(
            col()
                .flex_shrink(0.0)
                .padding_xy(10.0, 9.0)
                .gap(5.0)
                .radius(8.0)
                .bg(tk.code_block_bg)
                .hover_sheen(tk.card_hover_sheen * 0.75)
                .border(1.0, tk.code_block_border)
                .shadow(14.0, 4.0, tk.bubble_shadow)
                .child(
                    row()
                        .align(Align::Center)
                        .gap(6.0)
                        .child(Div::new().width(6.0).height(6.0).radius(999.0).bg(dot_c))
                        .child(Text::new(format!("R{r} · {} · {}ms", t.tool, t.duration_ms)).size(11.5).mono().color(fg)),
                )
                .child(
                    row()
                        .min_width(0.0)
                        .height(22.0)
                        .align(Align::Center)
                        .clip()
                        .child(Text::new(t.detail.as_str()).size(11.5).color(tk.text_secondary).ellipsis()),
                ),
        );
    }

    col()
        .flex_grow(1.0)
        .min_width(0.0)
        .min_height(0.0)
        .gap(8.0)
        .child(stat_row(tk, "对话轮次", format!("{}", state.turns.len())))
        .child(stat_row(tk, "工具调用 / 拦截", format!("{} / {}", all_tools.len(), blocked_cnt)))
        .child(stat_row(tk, "最近耗时", format!("{} ms", state.last_duration_ms)))
        .child(stat_row(tk, "累计 Tokens", format!("~{}", state.total_tokens)))
        .child(divider(tk.hairline, false))
        .child(Text::new("工具调用轨迹").size(11.5).semibold().color(tk.text_muted))
        .child(steps_col)
}

fn seg_tab_btn(
    ctx: &mut UiContext,
    tk: &GlassThemeTokens,
    id: &str,
    tag: u32,
    lbl: &str,
    active: bool,
) -> Div {
    let wid = WidgetId::from_label(id);
    let hov = ctx.is_hovered(wid);
    let txt = if active {
        Text::new(lbl).size(12.0).semibold().color(tk.text_primary)
    } else {
        Text::new(lbl)
            .size(12.0)
            .color(if hov { tk.text_primary } else { tk.text_muted })
    };
    let mut tab = row()
        .flex_grow(1.0)
        .height(28.0)
        .radius(7.0)
        .center()
        .bg(if active {
            tk.tab_active_bg
        } else if hov {
            tk.hover_fill
        } else {
            Color::TRANSPARENT
        })
        .on_click(wid, tag)
        .child(txt);
    if active {
        tab = tab.shadow(4.0, 1.0, tk.tab_active_shadow);
    }
    tab
}

fn soft_action_btn(
    ctx: &mut UiContext,
    tk: &GlassThemeTokens,
    id: &str,
    tag: u32,
    lbl: &str,
    expand: bool,
) -> Div {
    let wid = WidgetId::from_label(id);
    let hov = ctx.is_hovered(wid);
    let mut btn = row()
        .height(32.0)
        .radius(8.0)
        .center()
        .bg(if hov { tk.secondary_btn_hover_bg } else { tk.secondary_btn_bg })
        .border(1.0, tk.secondary_btn_border)
        .shadow(6.0, 1.5, tk.secondary_btn_shadow)
        .on_click(wid, tag);
    btn = if expand { btn.flex_grow(1.0) } else { btn.padding_xy(14.0, 0.0) };
    let txt = if expand {
        Text::new(lbl).size(12.0).semibold().color(tk.text_primary)
    } else {
        Text::new(lbl)
            .size(12.0)
            .color(if hov { tk.text_primary } else { tk.text_secondary })
    };
    btn.child(txt)
}

fn stat_row(tk: &GlassThemeTokens, lbl: &str, val: String) -> Div {
    row()
        .flex_shrink(0.0)
        .padding_xy(10.0, 8.0)
        .radius(8.0)
        .bg(tk.tab_track_bg)
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .child(Text::new(lbl).size(12.0).color(tk.text_secondary))
        .child(Text::new(val).size(12.0).mono().semibold().color(tk.text_primary))
}

fn compact_rel_label(rel: &str) -> String {
    let trimmed = rel
        .trim_start_matches("apps/")
        .trim_start_matches("crates/")
        .replace("/src/", "/");
    let parts: Vec<&str> = trimmed.split('/').collect();
    if parts.len() >= 2 {
        format!("{}/{}", parts[0], parts[parts.len() - 1])
    } else {
        trimmed
    }
}
