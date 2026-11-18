//! Track C leaf: Context menu, shortcut help modal, theme gallery, and toast stack overlays.

use crate::contract::{
    LuminaState, LuminaThemeId, ACT_DISMISS_OVERLAYS, ACT_OPEN_RICH_PREVIEW, ACT_OPEN_SEARCH,
    ACT_REAP_RICH_WINDOWS, ACT_SAVE_TAB, ACT_SELECT_THEME_BASE, ACT_TOGGLE_QUICK_EDIT,
    ACT_TOGGLE_VIEW_MODE,
};
use prism_core::{
    col, label, row, spacer, Align, BoxStyle, Div, Element, Justify, Text, ThemePalette, UiContext,
    WidgetId,
};
use prism_kit::context_menu::{context_menu_view, MenuEntry, MenuNav};
use prism_kit::modal::{modal_view, ModalMotion, ModalSpec};
use prism_kit::toast::{toast_stack_view, ToastAnchor};
use prism_math::{LogicalPx, Point, Size};

pub fn build_overlays(
    state: &LuminaState,
    _ctx: &mut UiContext,
    pal: &ThemePalette,
) -> Vec<Element> {
    let mut out = Vec::new();

    if state.theme_gallery_open {
        let mut cards = col()
            .width(390.0)
            .gap(8.0)
            .apply(&BoxStyle::popup(pal).padding_all(16.0))
            .child(
                row()
                    .align(Align::Center)
                    .justify(Justify::SpaceBetween)
                    .child(
                        Text::new("阅读主题与快捷键速览")
                            .size(14.0)
                            .semibold()
                            .color(pal.text_primary),
                    )
                    .child(overlay_chip("关闭", pal, ACT_DISMISS_OVERLAYS, 0x7E00)),
            );

        for (idx, theme_id) in LuminaThemeId::ALL.iter().enumerate() {
            let active = *theme_id == state.theme_id;
            cards = cards.child(
                row()
                    .padding_xy(12.0, 9.0)
                    .radius(8.0)
                    .align(Align::Center)
                    .justify(Justify::SpaceBetween)
                    .bg(if active { pal.accent_subtle } else { pal.bg_subtle })
                    .border(
                        1.0,
                        if active { pal.accent_primary } else { pal.border_subtle },
                    )
                    .on_click(
                        WidgetId::raw(0x7E10 + idx as u64),
                        ACT_SELECT_THEME_BASE + idx as u32,
                    )
                    .child(
                        Text::new(theme_id.display_name_zh())
                            .size(13.0)
                            .semibold()
                            .color(pal.text_primary),
                    )
                    .child(
                        Text::new(theme_id.slug())
                            .size(11.5)
                            .mono()
                            .color(pal.text_muted),
                    ),
            );
        }

        cards = cards
            .child(shortcut_cheat_sheet(pal))
            .child(
                row()
                    .align(Align::Center)
                    .justify(Justify::SpaceBetween)
                    .child(label(&state.rich_session.reaper_badge, 11.0, pal.text_muted))
                    .child(overlay_chip("回收精读窗", pal, ACT_REAP_RICH_WINDOWS, 0x7E99)),
            );

        let modal = col()
            .width_full()
            .height_full()
            .padding_all(58.0)
            .align(Align::End)
            .justify(Justify::Start)
            .child(cards)
            .child(spacer());
        out.push(modal.into());
    }

    if state.toasts.visible().next().is_some() {
        out.push(
            toast_stack_view(
                pal,
                &state.toasts,
                ToastAnchor::BottomCenter,
                WidgetId::from_label("lumina_toasts"),
                ACT_DISMISS_OVERLAYS,
            )
            .into(),
        );
    }

    out
}

pub fn build_shortcut_help_modal(pal: &ThemePalette, open_t: f32, dark: bool) -> Div {
    let spec = ModalSpec::new("Lumina MD 快捷键帮助").width(440.0);
    let motion = ModalMotion::from_progress(open_t, dark);
    let body = shortcut_cheat_sheet(pal).into();
    let footer = Some(overlay_chip("我知道了", pal, ACT_DISMISS_OVERLAYS, 0x9100).into());
    modal_view(
        pal,
        &spec,
        motion,
        WidgetId::from_label("lumina_help_backdrop"),
        ACT_DISMISS_OVERLAYS,
        body,
        footer,
    )
}

pub fn build_editor_context_menu(
    pal: &ThemePalette,
    click: Point<LogicalPx>,
    viewport: Size<LogicalPx>,
    nav: MenuNav,
    is_dirty: bool,
) -> Div {
    let entries = vec![
        MenuEntry::item("文内查找", ACT_OPEN_SEARCH).shortcut("Ctrl+F"),
        MenuEntry::item("快速修订当前行", ACT_TOGGLE_QUICK_EDIT).shortcut("Ctrl+E"),
        MenuEntry::item("切换阅读 / 分栏 / 源码", ACT_TOGGLE_VIEW_MODE).shortcut("Ctrl+M"),
        MenuEntry::Separator,
        MenuEntry::item("打开富排版精读窗", ACT_OPEN_RICH_PREVIEW).shortcut("Ctrl+Shift+P"),
        MenuEntry::item("保存当前文档", ACT_SAVE_TAB)
            .shortcut("Ctrl+S")
            .disabled(!is_dirty),
    ];
    context_menu_view(
        pal,
        WidgetId::from_label("lumina_ctx_menu"),
        &entries,
        nav,
        click,
        viewport,
    )
}

fn shortcut_cheat_sheet(pal: &ThemePalette) -> Div {
    const ROWS: [(&str, &str); 5] = [
        ("Ctrl + F", "展开 / 关闭文内查找"),
        ("Ctrl + S", "保存当前修改标签页"),
        ("Ctrl + B / O", "折叠工作区侧栏 / 大纲"),
        ("Ctrl + Shift + P", "打开独立富排版精读窗"),
        ("Esc", "关闭浮层与查找栏"),
    ];

    let mut box_col = col()
        .padding_xy(10.0, 8.0)
        .gap(5.0)
        .radius(8.0)
        .bg(pal.bg_subtle)
        .border(1.0, pal.border_subtle);

    for (key, desc) in ROWS {
        box_col = box_col.child(
            row()
                .justify(Justify::SpaceBetween)
                .align(Align::Center)
                .child(Text::new(desc).size(11.5).color(pal.text_secondary))
                .child(Text::new(key).size(11.0).mono().color(pal.accent_primary)),
        );
    }
    box_col
}

fn overlay_chip(text: &str, pal: &ThemePalette, action_tag: u32, id: u64) -> Div {
    Div::row()
        .height(26.0)
        .padding_xy(8.0, 0.0)
        .radius(6.0)
        .align(Align::Center)
        .bg(pal.bg_subtle)
        .border(1.0, pal.border_subtle)
        .on_click(WidgetId::raw(id), action_tag)
        .child(label(text, 11.5, pal.text_secondary))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kit_modal_and_context_menu_assemble_cleanly() {
        let pal = ThemePalette::nordic_frost();
        let modal = build_shortcut_help_modal(&pal, 1.0, false);
        assert!(!modal.children.is_empty());

        let menu = build_editor_context_menu(
            &pal,
            Point::new(LogicalPx(120.0), LogicalPx(140.0)),
            Size::new(LogicalPx(1280.0), LogicalPx(800.0)),
            MenuNav { highlighted: Some(0) },
            false,
        );
        assert!(!menu.children.is_empty());
    }
}
