//! Stage 2 (v0.3) 系统 I/O 无句柄集成、prism-kit 组件套件与 WebView2 RPC/Reaper 展区

use crate::state::{
    WorkbenchState, ACT_KIT_COPY, ACT_KIT_CUT, ACT_KIT_INSERT_STAMP, ACT_KIT_PASTE, ACT_KIT_REDO,
    ACT_KIT_SELECT_ALL, ACT_KIT_UNDO, ACT_OPEN_CONTEXT_MENU, ACT_OPEN_MODAL, ACT_PUSH_TOAST,
    ACT_REAP_ALL_RICH, ACT_RESTORE_PLACEMENT, ACT_RPC_PING_TEST, ACT_SAVE_PLACEMENT,
    ACT_TOGGLE_FILE_DROP, ACT_TOGGLE_HOTKEY, ACT_TOGGLE_TRAY, TOOLTIP_ANCHOR_ID_LABEL,
};
use prism_core::{
    col, divider, label, row, spacer, Align, BoxStyle, Div, Justify, Text, ThemePalette,
    UiContext, VectorIcon, WidgetId,
};
use prism_kit::{button, spring_switch, status_badge, ButtonVariant};

/// 左下卡片：Stage 2 无句柄系统 I/O（系统托盘 / 全局热键 / 窗口位置持久化 / OLE 文件拖放）
pub fn build_stage2_system_io_card(
    state: &WorkbenchState,
    ctx: &mut UiContext,
    pal: &ThemePalette,
) -> Div {
    let tray_badge_fg = if state.tray_enabled {
        pal.status_success
    } else {
        pal.text_muted
    };
    let hk_badge_fg = if state.hotkey_registered {
        pal.accent_primary
    } else {
        pal.status_warning
    };

    let drop_zone = col()
        .padding_xy(10.0, 7.0)
        .radius(8.0)
        .bg(pal.bg_subtle)
        .border(
            1.0,
            if state.file_drop_enabled && !state.dropped_files.is_empty() {
                pal.accent_primary
            } else {
                pal.border_subtle
            },
        )
        .gap(3.0)
        .child(
            row()
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .child(
                    Text::new(if state.file_drop_enabled {
                        "OLE 文件拖放接收区 (拖入任意文件)"
                    } else {
                        "OLE 文件拖放已关闭 (RevokeDragDrop)"
                    })
                    .size(11.5)
                    .semibold()
                    .color(pal.text_secondary),
                )
                .child(
                    row()
                        .align(Align::Center)
                        .gap(5.0)
                        .child(label("拖放", 11.2, pal.text_muted))
                        .child(spring_switch(
                            ctx,
                            WidgetId::from_label("sw_file_drop"),
                            ACT_TOGGLE_FILE_DROP,
                            state.file_drop_enabled,
                        )),
                ),
        )
        .when(state.dropped_files.is_empty(), |d| {
            d.child(
                Text::new("支持资源管理器多文件拖入，实时回报逻辑坐标与文件名")
                    .size(11.0)
                    .color(pal.text_muted)
                    .ellipsis(),
            )
        })
        .when(!state.dropped_files.is_empty(), |d| {
            let pos_str = state
                .last_drop_pos
                .map(|p| format!("@ ({:.0}, {:.0}): ", p.x.0, p.y.0))
                .unwrap_or_default();
            d.child(
                Text::new(format!("{pos_str}{}", state.dropped_files.join(", ")))
                    .size(11.2)
                    .mono()
                    .color(pal.accent_primary)
                    .ellipsis(),
            )
        });

    col()
        .apply(&BoxStyle::card(pal).padding_xy(15.0, 11.0).gap(8.0))
        .flex_grow(1.0)
        .child(
            row()
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .child(
                    Text::new("4. Stage 2 · 无句柄系统 I/O 集成")
                        .size(13.8)
                        .semibold()
                        .color(pal.text_primary),
                )
                .child(status_badge(
                    "0 HWND · PURE DATA",
                    pal.accent_primary,
                    pal.accent_subtle,
                    pal.accent_muted,
                )),
        )
        .child(
            row()
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .gap(6.0)
                .child(
                    row()
                        .align(Align::Center)
                        .gap(5.0)
                        .child(label("托盘", 12.0, pal.text_secondary))
                        .child(spring_switch(
                            ctx,
                            WidgetId::from_label("sw_tray"),
                            ACT_TOGGLE_TRAY,
                            state.tray_enabled,
                        ))
                        .child(status_badge(
                            if state.tray_enabled { "ON" } else { "OFF" },
                            tray_badge_fg,
                            pal.bg_subtle,
                            pal.border_subtle,
                        )),
                )
                .child(
                    row()
                        .align(Align::Center)
                        .gap(5.0)
                        .child(label("热键", 12.0, pal.text_secondary))
                        .child(spring_switch(
                            ctx,
                            WidgetId::from_label("sw_hotkey"),
                            ACT_TOGGLE_HOTKEY,
                            state.hotkey_registered,
                        ))
                        .child(status_badge(
                            format!("Ctrl+Shift+P · {}", state.hotkey_trigger_count),
                            hk_badge_fg,
                            pal.bg_subtle,
                            pal.border_subtle,
                        )),
                ),
        )
        .child(
            row()
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .gap(8.0)
                .child(
                    Text::new(format!("托盘: {} | {}", state.tray_last_event, state.placement_status))
                        .size(11.0)
                        .mono()
                        .color(pal.text_muted)
                        .ellipsis(),
                ),
        )
        .child(
            row()
                .align(Align::Center)
                .gap(8.0)
                .child(button(
                    ctx,
                    WidgetId::from_label("btn_save_placement"),
                    ACT_SAVE_PLACEMENT,
                    "保存窗口位置",
                    None,
                    ButtonVariant::Secondary,
                    false,
                ))
                .child(button(
                    ctx,
                    WidgetId::from_label("btn_restore_placement"),
                    ACT_RESTORE_PLACEMENT,
                    "恢复窗口位置",
                    None,
                    ButtonVariant::Subtle,
                    false,
                )),
        )
        .child(drop_zone)
}

/// 右侧卡片：prism-kit 增强编辑、浮层组件套件与 WebView2 JSON-RPC 往返测试
pub fn build_stage2_kit_rpc_card(
    state: &WorkbenchState,
    ctx: &mut UiContext,
    pal: &ThemePalette,
) -> Div {
    let tooltip_id = WidgetId::from_label(TOOLTIP_ANCHOR_ID_LABEL);
    let tooltip_hovered = ctx.hovered_widget == Some(tooltip_id);

    let edit_preview = build_kit_edit_preview(state, pal);

    let kit_edit_actions = row()
        .align(Align::Center)
        .gap(6.0)
        .child(button(
            ctx,
            WidgetId::from_label("btn_kit_sel_all"),
            ACT_KIT_SELECT_ALL,
            "全选",
            None,
            ButtonVariant::Subtle,
            false,
        ))
        .child(button(
            ctx,
            WidgetId::from_label("btn_kit_stamp"),
            ACT_KIT_INSERT_STAMP,
            "+✨",
            None,
            ButtonVariant::Subtle,
            false,
        ))
        .child(button(
            ctx,
            WidgetId::from_label("btn_kit_copy"),
            ACT_KIT_COPY,
            "Copy",
            None,
            ButtonVariant::Secondary,
            false,
        ))
        .child(button(
            ctx,
            WidgetId::from_label("btn_kit_cut"),
            ACT_KIT_CUT,
            "Cut",
            None,
            ButtonVariant::Secondary,
            false,
        ))
        .child(button(
            ctx,
            WidgetId::from_label("btn_kit_paste"),
            ACT_KIT_PASTE,
            "Paste",
            None,
            ButtonVariant::Secondary,
            false,
        ))
        .child(button(
            ctx,
            WidgetId::from_label("btn_kit_undo"),
            ACT_KIT_UNDO,
            "Undo",
            None,
            ButtonVariant::Subtle,
            false,
        ))
        .child(button(
            ctx,
            WidgetId::from_label("btn_kit_redo"),
            ACT_KIT_REDO,
            "Redo",
            None,
            ButtonVariant::Subtle,
            false,
        ));

    let tooltip_pill = row()
        .align(Align::Center)
        .height(32.0)
        .padding_xy(11.0, 0.0)
        .radius(7.0)
        .bg(if tooltip_hovered {
            pal.accent_subtle
        } else {
            pal.bg_subtle
        })
        .border(
            1.0,
            if tooltip_hovered {
                pal.accent_primary
            } else {
                pal.border_default
            },
        )
        .hoverable(tooltip_id)
        .child(
            Text::new("悬停 Tooltip 气泡")
                .size(12.2)
                .semibold()
                .color(if tooltip_hovered {
                    pal.accent_primary
                } else {
                    pal.text_secondary
                }),
        );

    let overlay_actions = row()
        .align(Align::Center)
        .gap(7.0)
        .child(button(
            ctx,
            WidgetId::from_label("btn_push_toast"),
            ACT_PUSH_TOAST,
            "触发 Toast",
            None,
            ButtonVariant::Primary,
            false,
        ))
        .child(button(
            ctx,
            WidgetId::from_label("btn_open_modal"),
            ACT_OPEN_MODAL,
            "打开 Modal",
            None,
            ButtonVariant::Secondary,
            false,
        ))
        .child(button(
            ctx,
            WidgetId::from_label("btn_open_ctx_menu"),
            ACT_OPEN_CONTEXT_MENU,
            "GPU 菜单",
            None,
            ButtonVariant::Secondary,
            false,
        ))
        .child(tooltip_pill)
        .child(spacer())
        .child(button(
            ctx,
            WidgetId::from_label("btn_rpc_ping"),
            ACT_RPC_PING_TEST,
            "RPC Ping",
            Some(VectorIcon::Bolt),
            ButtonVariant::Subtle,
            false,
        ))
        .child_opt(
            (state.reaper_metrics_cache.active_window_count > 0).then(|| {
                button(
                    ctx,
                    WidgetId::from_label("btn_reap_all"),
                    ACT_REAP_ALL_RICH,
                    "清场 WV2",
                    None,
                    ButtonVariant::DangerOutline,
                    false,
                )
            }),
        );

    col()
        .apply(&BoxStyle::card(pal).padding_xy(15.0, 11.0).gap(8.0))
        .child(
            row()
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .gap(10.0)
                .child(
                    row()
                        .align(Align::Center)
                        .gap(8.0)
                        .child(
                            Text::new("Stage 2 (v0.3) · prism-kit 组件套件与 JSON-RPC")
                                .size(13.8)
                                .semibold()
                                .color(pal.text_primary),
                        )
                        .child(status_badge(
                            "OVERLAY ROOT · <=4 DC",
                            pal.accent_primary,
                            pal.accent_subtle,
                            pal.accent_muted,
                        )),
                )
                .child(
                    Text::new(format!(
                        "RPC: {} · {}",
                        state.rpc_roundtrip_count, state.rpc_last_summary
                    ))
                    .size(11.2)
                    .mono()
                    .color(pal.text_muted)
                    .ellipsis(),
                ),
        )
        .child(edit_preview)
        .child(kit_edit_actions)
        .child(divider(pal.border_subtle, false))
        .child(overlay_actions)
}

fn build_kit_edit_preview(state: &WorkbenchState, pal: &ThemePalette) -> Div {
    let text = state.kit_edit.text();
    let (s, e) = state
        .kit_edit
        .selection_bytes()
        .unwrap_or((state.kit_edit.cursor_byte(), state.kit_edit.cursor_byte()));
    let prefix = &text[..s];
    let selected = &text[s..e];
    let suffix = &text[e..];

    let text_row = row()
        .align(Align::Center)
        .flex_grow(1.0)
        .min_width(0.0)
        .when(!prefix.is_empty(), |d| {
            d.child(Text::new(prefix).size(12.2).color(pal.text_primary))
        })
        .when(!selected.is_empty(), |d| {
            d.child(
                Div::row()
                    .padding_xy(3.0, 1.0)
                    .radius(3.0)
                    .bg(pal.accent_primary.with_alpha(0.22))
                    .child(
                        Text::new(selected)
                            .size(12.2)
                            .semibold()
                            .color(pal.accent_primary),
                    ),
            )
        })
        .when(!suffix.is_empty(), |d| {
            d.child(
                Text::new(suffix)
                    .size(12.2)
                    .color(pal.text_primary)
                    .ellipsis(),
            )
        });

    row()
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .gap(10.0)
        .padding_xy(10.0, 6.0)
        .radius(8.0)
        .bg(pal.bg_canvas)
        .border(1.0, pal.border_default)
        .child(text_row)
        .child(
            Text::new(format!(
                "cur={} undo={}/{}",
                state.kit_edit.cursor_char(),
                state.kit_edit.history.undo_len(),
                state.kit_edit.history.redo_len()
            ))
            .size(11.0)
            .mono()
            .color(pal.text_muted),
        )
}
