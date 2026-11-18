//! Track C leaf: 46px frameless draggable titlebar, 4-theme capsule, rich CTA, and multi-tab strip.

use crate::contract::{
    LuminaState, LuminaThemeId, ACT_CLOSE_TAB_BASE, ACT_NEW_TAB, ACT_OPEN_RICH_PREVIEW,
    ACT_OPEN_SAMPLE_BASE, ACT_OPEN_SEARCH, ACT_SAVE_TAB, ACT_SELECT_TAB_BASE,
    ACT_SELECT_THEME_BASE, ACT_TOGGLE_SIDEBAR, ACT_TOGGLE_THEME_GALLERY, ACT_TOGGLE_TOC,
    ACT_TOGGLE_VIEW_MODE, ACT_WIN_CLOSE, ACT_WIN_MAXIMIZE, ACT_WIN_MINIMIZE,
};
use prism_core::{
    col, label, row, spacer, Align, Div, ImageSvg, Justify, Text, ThemePalette, UiContext,
    VectorIcon, WidgetId,
};
use prism_kit::{button, window_control_button, ButtonVariant};

pub fn build_topbar_and_tabs(
    state: &LuminaState,
    ctx: &mut UiContext,
    pal: &ThemePalette,
) -> Div {
    let view_mode_label = state
        .active_tab()
        .map(|t| t.view_mode.label())
        .unwrap_or("阅读");
    let has_dirty = state.active_tab().is_some_and(|t| t.is_dirty);

    let title_bar = row()
        .height(46.0)
        .padding_xy(12.0, 0.0)
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .bg(pal.bg_elevated)
        .border(1.0, pal.border_subtle)
        .child(
            row()
                .align(Align::Center)
                .gap(6.0)
                .child(ImageSvg::icon(VectorIcon::PrismMark, 18.0, pal.accent_primary))
                .child(Text::new("Lumina MD").size(13.5).semibold().color(pal.text_primary))
                .child(button(
                    ctx,
                    WidgetId::from_label("btn_sidebar"),
                    ACT_TOGGLE_SIDEBAR,
                    "目录",
                    None,
                    if state.sidebar_open { ButtonVariant::Secondary } else { ButtonVariant::Subtle },
                    true,
                ))
                .child(button(
                    ctx,
                    WidgetId::from_label("btn_toc"),
                    ACT_TOGGLE_TOC,
                    "大纲",
                    None,
                    if state.toc_open { ButtonVariant::Secondary } else { ButtonVariant::Subtle },
                    true,
                ))
                .child(button(
                    ctx,
                    WidgetId::from_label("btn_sample_next"),
                    ACT_OPEN_SAMPLE_BASE,
                    "示例",
                    None,
                    ButtonVariant::Subtle,
                    true,
                )),
        )
        .child(spacer())
        .child(
            row()
                .align(Align::Center)
                .gap(6.0)
                .child(button(
                    ctx,
                    WidgetId::from_label("btn_view_mode"),
                    ACT_TOGGLE_VIEW_MODE,
                    view_mode_label,
                    None,
                    ButtonVariant::Secondary,
                    true,
                ))
                .child(button(
                    ctx,
                    WidgetId::from_label("btn_search"),
                    ACT_OPEN_SEARCH,
                    "查找",
                    None,
                    ButtonVariant::Subtle,
                    true,
                ))
                .child(build_theme_capsule(state, pal))
                .child(button(
                    ctx,
                    WidgetId::from_label("btn_theme_gallery"),
                    ACT_TOGGLE_THEME_GALLERY,
                    "主题",
                    Some(if state.theme_id.is_dark() { VectorIcon::Moon } else { VectorIcon::Sun }),
                    ButtonVariant::Subtle,
                    true,
                ))
                .child(button(
                    ctx,
                    WidgetId::from_label("btn_rich_preview"),
                    ACT_OPEN_RICH_PREVIEW,
                    "富排版精读窗 (GFM/KaTeX)",
                    Some(VectorIcon::ExternalWindow),
                    ButtonVariant::Primary,
                    true,
                ))
                .child(window_control_button(
                    ctx,
                    WidgetId::from_label("win_min"),
                    ACT_WIN_MINIMIZE,
                    VectorIcon::Minimize,
                    false,
                ))
                .child(window_control_button(
                    ctx,
                    WidgetId::from_label("win_max"),
                    ACT_WIN_MAXIMIZE,
                    VectorIcon::Maximize,
                    false,
                ))
                .child(window_control_button(
                    ctx,
                    WidgetId::from_label("win_close"),
                    ACT_WIN_CLOSE,
                    VectorIcon::Close,
                    true,
                )),
        );

    let tab_strip = build_tab_strip(state, pal, has_dirty);
    col().child(title_bar).child(tab_strip)
}

fn short_theme_label(theme: LuminaThemeId) -> &'static str {
    match theme {
        LuminaThemeId::InkNight => "墨夜",
        LuminaThemeId::NordicFrost => "冷雾",
        LuminaThemeId::KyotoEditorial => "京都",
        LuminaThemeId::LatexAcademic => "学术",
    }
}

fn build_theme_capsule(state: &LuminaState, pal: &ThemePalette) -> Div {
    let mut capsule = row()
        .height(30.0)
        .padding_xy(3.0, 2.0)
        .gap(2.0)
        .radius(8.0)
        .align(Align::Center)
        .bg(pal.bg_subtle)
        .border(1.0, pal.border_subtle)
        .caption_interactive();

    for (idx, theme_id) in LuminaThemeId::ALL.iter().enumerate() {
        let active = *theme_id == state.theme_id;
        let bg = if active { pal.bg_card } else { pal.bg_subtle };
        let fg = if active { pal.accent_primary } else { pal.text_muted };
        let border = if active { pal.accent_primary } else { pal.bg_subtle };

        let mut chip = row()
            .height(24.0)
            .padding_xy(7.0, 0.0)
            .radius(6.0)
            .align(Align::Center)
            .bg(bg)
            .border(1.0, border)
            .on_click(
                WidgetId::raw(0x7E40_0000 + idx as u64),
                ACT_SELECT_THEME_BASE + idx as u32,
            )
            .caption_interactive();

        let txt = Text::new(short_theme_label(*theme_id)).size(11.5).color(fg);
        chip = chip.child(if active { txt.semibold() } else { txt });
        capsule = capsule.child(chip);
    }

    capsule
}

fn build_tab_strip(state: &LuminaState, pal: &ThemePalette, has_dirty: bool) -> Div {
    let mut tab_strip = row()
        .height(34.0)
        .padding_xy(10.0, 0.0)
        .gap(6.0)
        .align(Align::Center)
        .bg(pal.bg_canvas)
        .border(1.0, pal.border_subtle);

    for (idx, tab) in state.tabs.iter().enumerate().take(40) {
        let active = idx == state.active_tab_idx;
        let bg = if active { pal.bg_card } else { pal.bg_subtle };
        let fg = if active { pal.text_primary } else { pal.text_secondary };
        let border = if active { pal.accent_primary } else { pal.border_subtle };

        let title = if active {
            Text::new(&tab.title).size(12.0).semibold().color(fg)
        } else {
            Text::new(&tab.title).size(12.0).color(fg)
        };

        tab_strip = tab_strip.child(
            row()
                .height(26.0)
                .padding_xy(10.0, 0.0)
                .gap(6.0)
                .radius(6.0)
                .align(Align::Center)
                .bg(bg)
                .border(1.0, border)
                .on_click(
                    WidgetId::raw(0x7AB0_0000 + idx as u64),
                    ACT_SELECT_TAB_BASE + idx as u32,
                )
                .child_opt(tab.is_dirty.then(|| {
                    Div::new()
                        .width(6.0)
                        .height(6.0)
                        .radius(3.0)
                        .bg(pal.accent_primary)
                }))
                .child(title)
                .child(
                    Div::row()
                        .padding_xy(3.0, 1.0)
                        .radius(4.0)
                        .on_click(
                            WidgetId::raw(0x7AB1_0000 + idx as u64),
                            ACT_CLOSE_TAB_BASE + idx as u32,
                        )
                        .child(label("×", 12.0, pal.text_muted)),
                ),
        );
    }

    tab_strip
        .child(
            Div::row()
                .height(24.0)
                .padding_xy(8.0, 0.0)
                .radius(6.0)
                .align(Align::Center)
                .bg(pal.bg_subtle)
                .border(1.0, pal.border_subtle)
                .on_click(WidgetId::from_label("btn_new_tab"), ACT_NEW_TAB)
                .child(label("+", 13.0, pal.text_secondary)),
        )
        .child(spacer())
        .child_opt(has_dirty.then(|| {
            Div::row()
                .height(24.0)
                .padding_xy(8.0, 0.0)
                .radius(6.0)
                .align(Align::Center)
                .bg(pal.accent_subtle)
                .border(1.0, pal.accent_muted)
                .on_click(WidgetId::from_label("btn_strip_save"), ACT_SAVE_TAB)
                .child(label("保存修改", 11.5, pal.accent_primary))
        }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::{DocTab, DocViewMode, FileKind, RichSessionSnapshot, SearchOverlayState};
    use prism_core::{ThemeId, ThemePalette};
    use prism_kit::ToastQueue;

    fn mock_state(dirty: bool) -> LuminaState {
        LuminaState {
            theme_id: LuminaThemeId::NordicFrost,
            palette: ThemePalette::nordic_frost(),
            tabs: vec![DocTab {
                id: 1,
                title: "README.md".into(),
                path: None,
                sample_id: None,
                file_kind: FileKind::Markdown,
                content: "# Hi".into(),
                saved_content: "# Hi".into(),
                encoding: "UTF-8".into(),
                line_ending: "LF".into(),
                view_mode: DocViewMode::Reading,
                is_dirty: dirty,
                blocks: vec![],
                toc: vec![],
                active_line: 1,
                active_col: 1,
            }],
            active_tab_idx: 0,
            sidebar_open: true,
            toc_open: true,
            quick_edit_open: false,
            theme_gallery_open: false,
            window_maximized: false,
            workspace_root: None,
            workspace_entries: vec![],
            search: SearchOverlayState::default(),
            rich_session: RichSessionSnapshot::default(),
            status_message: "ready".into(),
            last_drop_hint: None,
            toasts: ToastQueue::new(3),
        }
    }

    #[test]
    fn topbar_builds_46px_titlebar_and_tabs() {
        let state = mock_state(true);
        let pal = state.palette;
        let mut ctx = UiContext::new(ThemeId::NordicFrost);
        let root = build_topbar_and_tabs(&state, &mut ctx, &pal);
        assert_eq!(root.children.len(), 2);
        assert_eq!(short_theme_label(LuminaThemeId::KyotoEditorial), "京都");
    }
}
