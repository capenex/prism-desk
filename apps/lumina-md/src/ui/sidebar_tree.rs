//! Track C leaf: Virtualized workspace file explorer with live filter input and file-drop card.

use crate::contract::{
    FileKind, LuminaState, WorkspaceEntry, ACT_TREE_ITEM_BASE, WIDGET_SIDEBAR_LIST,
};
use prism_core::{
    col, label, row, Align, Div, Justify, Text, TextInput, ThemePalette, UiContext, VirtualList,
    WidgetId,
};

const WIDGET_SIDEBAR_FILTER: &str = "lumina_sidebar_filter";

pub fn filter_workspace_entries(
    entries: &[WorkspaceEntry],
    query: &str,
) -> Vec<(usize, WorkspaceEntry)> {
    let q = query.trim().to_lowercase();
    entries
        .iter()
        .enumerate()
        .filter(|(_, e)| q.is_empty() || e.name.to_lowercase().contains(&q))
        .map(|(i, e)| (i, e.clone()))
        .collect()
}

pub fn file_kind_badge(kind: FileKind) -> &'static str {
    match kind {
        FileKind::Markdown => "MD",
        FileKind::PlainText => "TXT",
        FileKind::Json => "JSON",
        FileKind::Rust => "RS",
        FileKind::TypeScript => "TS",
        FileKind::JavaScript => "JS",
        FileKind::Python => "PY",
        FileKind::Html => "HTML",
        FileKind::Css => "CSS",
        FileKind::Yaml => "YAML",
        FileKind::Sql => "SQL",
        FileKind::Xml => "XML",
        FileKind::Toml => "TOML",
    }
}

pub fn build_sidebar(state: &LuminaState, ctx: &mut UiContext, pal: &ThemePalette) -> Div {
    let filter_id = WidgetId::from_label(WIDGET_SIDEBAR_FILTER);
    let query = ctx.text_input(filter_id, "").text.clone();
    let filtered = filter_workspace_entries(&state.workspace_entries, &query);
    let filtered_len = filtered.len();
    let total_len = state.workspace_entries.len();
    let p = *pal;

    let root_name = state
        .workspace_root
        .as_ref()
        .and_then(|r| r.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("当前目录");

    let filter_input = TextInput::new(filter_id)
        .placeholder("筛选工作区文件...")
        .font_size(12.5)
        .height(30.0)
        .style_colors(
            pal.bg_subtle,
            pal.border_default,
            pal.border_focus,
            pal.text_primary,
            pal.text_muted,
            pal.accent_primary,
        );

    let list = VirtualList::new(
        WidgetId::from_label(WIDGET_SIDEBAR_LIST),
        filtered_len,
        28.0,
        move |idx| {
            let Some((orig_idx, entry)) = filtered.get(idx) else {
                return Div::new().height(28.0).into();
            };
            let indent = (entry.depth as f32) * 12.0 + 8.0;
            let prefix = if entry.is_dir {
                if entry.expanded { "▾ " } else { "▸ " }
            } else {
                "  "
            };
            let tag = ACT_TREE_ITEM_BASE + ((*orig_idx).min(99) as u32);
            let badge = if entry.is_dir { "DIR" } else { file_kind_badge(entry.file_kind) };

            row()
                .height(28.0)
                .padding_xy(indent, 0.0)
                .gap(6.0)
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .on_click(WidgetId::raw(0x51DE_0000 + *orig_idx as u64), tag)
                .child(
                    Text::new(format!("{prefix}{}", entry.name))
                        .size(12.0)
                        .color(if entry.is_dir { p.text_primary } else { p.text_secondary })
                        .ellipsis(),
                )
                .child(
                    Text::new(badge)
                        .size(10.0)
                        .mono()
                        .color(if entry.is_dir { p.accent_primary } else { p.text_muted }),
                )
                .into()
        },
    )
    .flex_grow(1.0)
    .chrome(pal.bg_card, pal.border_subtle, 8.0, pal.bg_subtle, pal.border_strong);

    let drop_sub = state
        .last_drop_hint
        .as_deref()
        .unwrap_or("支持直接拖拽文件到窗口打开");

    let drop_card = col()
        .padding_xy(10.0, 8.0)
        .gap(3.0)
        .radius(8.0)
        .bg(pal.bg_subtle)
        .border(1.0, pal.border_default)
        .child(
            Text::new("拖入本地 .md / 源码文件")
                .size(11.5)
                .semibold()
                .color(pal.text_primary),
        )
        .child(Text::new(drop_sub).size(10.5).color(pal.text_muted).ellipsis());

    col()
        .width(248.0)
        .flex_shrink(0.0)
        .padding_all(8.0)
        .gap(6.0)
        .bg(pal.bg_elevated)
        .border(1.0, pal.border_subtle)
        .child(
            row()
                .height(24.0)
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .child(
                    Text::new(format!("工作区 · {root_name}"))
                        .size(12.0)
                        .semibold()
                        .color(pal.text_secondary)
                        .ellipsis(),
                )
                .child(label(format!("{filtered_len}/{total_len}"), 11.0, pal.text_muted)),
        )
        .child(filter_input)
        .child_opt((filtered_len == 0).then(|| {
            row()
                .height(32.0)
                .align(Align::Center)
                .justify(Justify::Center)
                .child(label("无匹配工作区文件", 11.5, pal.text_muted))
        }))
        .child(list)
        .child(drop_card)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn filter_preserves_original_indices() {
        let entries = vec![
            WorkspaceEntry {
                name: "Cargo.toml".into(),
                path: PathBuf::from("Cargo.toml"),
                is_dir: false,
                depth: 0,
                expanded: false,
                file_kind: FileKind::Toml,
            },
            WorkspaceEntry {
                name: "README.md".into(),
                path: PathBuf::from("README.md"),
                is_dir: false,
                depth: 0,
                expanded: false,
                file_kind: FileKind::Markdown,
            },
        ];
        let matched = filter_workspace_entries(&entries, "readme");
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].0, 1);
        assert_eq!(file_kind_badge(matched[0].1.file_kind), "MD");
    }
}
