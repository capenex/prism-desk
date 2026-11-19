//! 无缝左右侧栏（全面复用 `prism_kit::recipes` 控件与 `prism_kit::syntax` 语法高亮）

use crate::state::{
    AgentAppState, RightTab, ACT_ATTACH_SELECTED, ACT_COPY_PREVIEW, ACT_FILE_ROW_BASE,
    ACT_PRESET_CHECK, ACT_PRESET_PE, ACT_PRESET_SCAN, ACT_REFRESH_FILES, ACT_RIGHT_TAB_PREVIEW,
    ACT_RIGHT_TAB_STEPS, ID_FILE_VLIST, ID_FILTER_INPUT,
};
use prism_core::{col, divider, row, Align, Div, Justify, Text, UiContext, VirtualList, WidgetId};
use prism_kit::recipes::{
    ghost_button, search_input, secondary_button, segmented_tabs_sliding,
    sidebar_file_row_with_hover, TabItem,
};
use prism_kit::theme::DesignTheme;
use prism_math::Color;

pub fn build_left_sidebar(state: &AgentAppState, ctx: &UiContext, theme: &DesignTheme) -> Div {
    let s = &theme.semantic;
    let files = state.filtered_files(ctx);
    let total = files.len();
    let selected_rel = state.selected_file.clone();
    let hovered_id = ctx.hovered_widget;
    let theme_row = theme.clone();
    let row_sheen = theme.surface.hover_sheen * 0.62;

    let header = row()
        .flex_shrink(0.0)
        .padding_xy(6.0, 0.0)
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .child(
            Text::new(format!("工作区 · {total}"))
                .size(11.0)
                .semibold()
                .color(s.text_muted),
        )
        .child(
            ghost_button(
                ctx,
                theme,
                WidgetId::from_label("btn_refresh_files"),
                ACT_REFRESH_FILES,
                "刷新",
                false,
            )
            .hover_sheen(row_sheen),
        );

    let search_box = search_input(ctx, theme, WidgetId::from_label(ID_FILTER_INPUT), "过滤文件...")
        .hover_sheen(row_sheen);

    let vlist = VirtualList::new(WidgetId::from_label(ID_FILE_VLIST), total, 34.0, move |idx| {
        let Some(f) = files.get(idx) else {
            return Div::new().height(32.0).into();
        };
        let row_id = WidgetId::from_label(&format!("file_row_{idx}"));
        let is_sel = selected_rel.as_deref() == Some(f.rel_path.as_str());
        let meta = format!("{}L", f.lines);
        sidebar_file_row_with_hover(
            hovered_id,
            &theme_row,
            row_id,
            ACT_FILE_ROW_BASE + idx as u32,
            compact_rel_label(&f.rel_path),
            Some(meta.as_str()),
            is_sel,
        )
        .hover_sheen(row_sheen)
        .into()
    })
    .flex_grow(1.0)
    .chrome(
        Color::TRANSPARENT,
        Color::TRANSPARENT,
        0.0,
        Color::TRANSPARENT,
        s.scrollbar_thumb,
    );

    let list_wrap = col()
        .flex_grow(1.0)
        .min_height(0.0)
        .padding_ltrb(0.0, 0.0, 0.0, 6.0)
        .clip()
        .child(vlist);

    let quick_cmds = col()
        .flex_shrink(0.0)
        .padding_ltrb(0.0, 6.0, 0.0, 0.0)
        .gap(2.0)
        .child(
            row()
                .padding_ltrb(8.0, 0.0, 8.0, 4.0)
                .child(Text::new("快捷指令").size(11.0).color(s.text_muted)),
        )
        .child(
            sidebar_file_row_with_hover(
                hovered_id,
                theme,
                WidgetId::from_label("preset_scan"),
                ACT_PRESET_SCAN,
                "扫描项目结构",
                None,
                false,
            )
            .hover_sheen(row_sheen),
        )
        .child(
            sidebar_file_row_with_hover(
                hovered_id,
                theme,
                WidgetId::from_label("preset_check"),
                ACT_PRESET_CHECK,
                "运行 Cargo Check",
                None,
                false,
            )
            .hover_sheen(row_sheen),
        )
        .child(
            sidebar_file_row_with_hover(
                hovered_id,
                theme,
                WidgetId::from_label("preset_pe"),
                ACT_PRESET_PE,
                "检查 PE 导入表",
                None,
                false,
            )
            .hover_sheen(row_sheen),
        );

    col()
        .width(state.left_splitter.size)
        .flex_shrink(0.0)
        .min_height(0.0)
        .padding_xy(10.0, 12.0)
        .gap(10.0)
        .bg(s.sidebar_bg)
        .backdrop_glass(theme.surface.glass_strength)
        .child(header)
        .child(search_box)
        .child(list_wrap)
        .child(divider(s.hairline, false))
        .child(quick_cmds)
}

pub fn build_right_inspector(
    state: &AgentAppState,
    ctx: &UiContext,
    theme: &DesignTheme,
    progress: f32,
) -> Div {
    let p = progress.clamp(0.0, 1.0);
    let drawer_w = state.right_splitter.size;
    let seg_tabs = segmented_tabs_sliding(
        ctx,
        theme,
        &[
            TabItem {
                id: WidgetId::from_label("tab_preview"),
                action_tag: ACT_RIGHT_TAB_PREVIEW,
                label: "文件预览",
                active: state.right_tab == RightTab::Preview,
            },
            TabItem {
                id: WidgetId::from_label("tab_steps"),
                action_tag: ACT_RIGHT_TAB_STEPS,
                label: "执行遥测",
                active: state.right_tab == RightTab::Steps,
            },
        ],
        state.animator.right_tab_slide.value(),
        Some((drawer_w - 24.0).max(120.0)),
    );

    let content = match state.right_tab {
        RightTab::Preview => build_preview_tab(state, ctx, theme),
        RightTab::Steps => build_steps_tab(state, theme),
    };

    // 引擎级零重排滑入滑出抽屉：开关期间宽度读取 right_splitter.size，纯靠 visual_offset + opacity 丝滑进出
    col()
        .width(drawer_w)
        .flex_shrink(0.0)
        .min_height(0.0)
        .padding_all(12.0)
        .gap(10.0)
        .bg(theme.semantic.inspector_bg)
        .backdrop_glass(theme.surface.glass_strength)
        .opacity(p)
        .visual_offset((1.0 - p) * drawer_w, 0.0)
        .clip()
        .child(seg_tabs)
        .child(content)
}

fn build_preview_tab(state: &AgentAppState, ctx: &UiContext, theme: &DesignTheme) -> Div {
    let s = &theme.semantic;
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
                .child(Text::new(title).size(12.0).mono().semibold().color(s.text_primary).ellipsis()),
        )
        .child(
            row()
                .flex_shrink(0.0)
                .child(Text::new("UTF-8").size(11.0).mono().color(s.text_muted)),
        );

    let code_box = col()
        .flex_grow(1.0)
        .min_width(0.0)
        .min_height(0.0)
        .padding_xy(12.0, 12.0)
        .radius(10.0)
        .bg(s.code_bg)
        .hover_sheen(theme.surface.hover_sheen)
        .border(1.0, s.code_border)
        .clip()
        .child(Text::spans(state.preview_spans().to_vec()).size(12.0).mono().color(s.code_fg).wrap());

    let actions = row()
        .flex_shrink(0.0)
        .gap(8.0)
        .child(secondary_button(
            ctx,
            theme,
            WidgetId::from_label("btn_attach_sel"),
            ACT_ATTACH_SELECTED,
            "加入上下文",
            true,
        ))
        .child(ghost_button(
            ctx,
            theme,
            WidgetId::from_label("btn_copy_prev"),
            ACT_COPY_PREVIEW,
            "复制",
            false,
        ));

    col()
        .flex_grow(1.0)
        .min_width(0.0)
        .min_height(0.0)
        .gap(10.0)
        .child(header)
        .child(code_box)
        .child(actions)
}

fn build_steps_tab(state: &AgentAppState, theme: &DesignTheme) -> Div {
    let s = &theme.semantic;
    let all_tools: Vec<(usize, &crate::agent_worker::ToolCallLog)> = state
        .turns
        .iter()
        .enumerate()
        .flat_map(|(idx, t)| t.tools.iter().map(move |tl| (idx + 1, tl)))
        .collect();
    let blocked_cnt = all_tools.iter().filter(|(_, tl)| !tl.ok).count();

    let mut steps_col = col().flex_grow(1.0).gap(8.0).min_height(0.0).clip();
    for (r, t) in all_tools.iter().rev().take(8).rev() {
        let dot_c = if t.ok { s.status_success } else { s.status_danger };
        let fg = if t.ok { s.tool_fg } else { s.status_danger };
        steps_col = steps_col.child(
            col()
                .flex_shrink(0.0)
                .padding_xy(10.0, 9.0)
                .gap(5.0)
                .radius(theme.metrics.radius_md)
                .bg(s.code_bg)
                .hover_sheen(theme.surface.hover_sheen * 0.75)
                .border(1.0, s.code_border)
                .child(
                    row()
                        .align(Align::Center)
                        .gap(6.0)
                        .child(Div::new().width(6.0).height(6.0).radius(999.0).bg(dot_c))
                        .child(
                            Text::new(format!("R{r} · {} · {}ms", t.tool, t.duration_ms))
                                .size(11.5)
                                .mono()
                                .color(fg),
                        ),
                )
                .child(
                    row()
                        .min_width(0.0)
                        .height(22.0)
                        .align(Align::Center)
                        .clip()
                        .child(Text::new(t.detail.as_str()).size(11.5).color(s.text_secondary).ellipsis()),
                ),
        );
    }

    let stats_group = col()
        .flex_shrink(0.0)
        .radius(theme.metrics.radius_md)
        .bg(s.tab_track_bg)
        .border(1.0, s.code_border)
        .clip()
        .child(stat_row(theme, "对话轮次", format!("{}", state.turns.len())))
        .child(divider(s.hairline, false))
        .child(stat_row(theme, "工具调用 / 拦截", format!("{} / {}", all_tools.len(), blocked_cnt)))
        .child(divider(s.hairline, false))
        .child(stat_row(theme, "最近耗时", format!("{} ms", state.last_duration_ms)))
        .child(divider(s.hairline, false))
        .child(stat_row(theme, "累计 Tokens", format!("~{}", state.total_tokens)));

    col()
        .flex_grow(1.0)
        .min_width(0.0)
        .min_height(0.0)
        .gap(10.0)
        .child(stats_group)
        .child(Text::new("工具调用轨迹").size(11.5).semibold().color(s.text_muted))
        .child(steps_col)
}

fn stat_row(theme: &DesignTheme, lbl: &str, val: String) -> Div {
    let s = &theme.semantic;
    row()
        .flex_shrink(0.0)
        .padding_xy(12.0, 8.0)
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .child(Text::new(lbl).size(12.0).color(s.text_secondary))
        .child(Text::new(val).size(12.0).mono().semibold().color(s.text_primary))
}

fn compact_rel_label(rel: &str) -> String {
    let trimmed = rel
        .trim_start_matches("apps/")
        .trim_start_matches("crates/")
        .replace("/src/", "/");
    let parts: Vec<&str> = trimmed.split('/').collect();
    if parts.len() >= 2 {
        let dir = match parts[0] {
            "lumina-md" => "lumina",
            "prism-core" => "core",
            "prism-kit" => "kit",
            "prism-agent" => "agent",
            "prism-renderer-d3d11" => "d3d11",
            "prism-platform-win32" => "win32",
            "prism-webview-bridge" => "wv2",
            "prism-math" => "math",
            "prism-mvp" => "mvp",
            "prism-spotlight" => "spotlight",
            other => other,
        };
        format!("{dir}/{}", parts[parts.len() - 1])
    } else {
        trimmed
    }
}
