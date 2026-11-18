//! Declarative action dispatch, inline search sync, quick line editing, and block copy helpers.

use crate::contract::{
    LuminaThemeId, MdBlock, MdBlockKind, ACT_APPLY_LINE_EDIT, ACT_BLOCK_ITEM_BASE,
    ACT_CLOSE_SEARCH, ACT_CLOSE_TAB_BASE, ACT_CYCLE_THEME, ACT_DISMISS_OVERLAYS, ACT_NEW_TAB,
    ACT_OPEN_RICH_PREVIEW, ACT_OPEN_SAMPLE_BASE, ACT_OPEN_SEARCH, ACT_REAP_RICH_WINDOWS,
    ACT_SAVE_TAB, ACT_SEARCH_NEXT, ACT_SEARCH_PREV, ACT_SEARCH_TOGGLE_CASE, ACT_SELECT_TAB_BASE,
    ACT_SELECT_THEME_BASE, ACT_SYNC_RICH_THEME, ACT_TOC_ITEM_BASE, ACT_TOGGLE_QUICK_EDIT,
    ACT_TOGGLE_SIDEBAR, ACT_TOGGLE_THEME_GALLERY, ACT_TOGGLE_TOC, ACT_TOGGLE_VIEW_MODE,
    ACT_TREE_ITEM_BASE, ACT_WIN_CLOSE, ACT_WIN_MAXIMIZE, ACT_WIN_MINIMIZE,
    WIDGET_LINE_EDIT_INPUT, WIDGET_READER_LIST, WIDGET_SEARCH_INPUT,
};
use crate::controller::LuminaController;
use crate::doc::{
    build_blocks, builtin_samples, close_tab_guarded, create_sample_tab, new_draft_tab,
    open_or_activate, refresh_search, replace_line, sample_by_index, select_tab, step_search,
    toggle_dir_expanded,
};
use prism_core::{
    AppCommandSink, DispatchedAction, SystemAction, SystemIoCommand, UiContext, WidgetId,
    WindowCommand,
};
use prism_kit::ToastKind;

const WIDGET_SOURCE_LIST: &str = "lumina_source_vlist";
const READER_ROW_HEIGHT: f32 = 40.0;
const SOURCE_ROW_HEIGHT: f32 = 30.0;

impl LuminaController {
    pub fn handle_actions(
        &mut self,
        actions: &[DispatchedAction],
        ctx: &mut UiContext,
        sink: &mut AppCommandSink,
    ) {
        for act in actions {
            self.context_menu_open = false;
            self.dispatch_action(act.action_tag, act.widget_id, ctx, sink);
        }
    }

    fn dispatch_action(
        &mut self,
        tag: u32,
        widget_id: WidgetId,
        ctx: &mut UiContext,
        sink: &mut AppCommandSink,
    ) {
        match tag {
            ACT_WIN_MINIMIZE => sink.window_commands.push(WindowCommand::Minimize),
            ACT_WIN_MAXIMIZE => {
                self.state.window_maximized = !self.state.window_maximized;
                sink.window_commands.push(WindowCommand::ToggleMaximize);
            }
            ACT_WIN_CLOSE => {
                let _ = self.rich_mgr.reap_all();
                sink.system_commands
                    .push(SystemIoCommand::SetFileDropEnabled(false));
                sink.window_commands.push(WindowCommand::Close);
            }
            ACT_CYCLE_THEME => self.apply_theme(self.state.theme_id.next(), ctx, sink),
            ACT_TOGGLE_THEME_GALLERY => {
                self.state.theme_gallery_open = !self.state.theme_gallery_open;
            }
            t if (ACT_SELECT_THEME_BASE..ACT_SELECT_THEME_BASE + 4).contains(&t) => {
                let id = LuminaThemeId::from_index((t - ACT_SELECT_THEME_BASE) as usize);
                self.apply_theme(id, ctx, sink);
                self.state.theme_gallery_open = false;
            }
            ACT_TOGGLE_SIDEBAR => self.state.sidebar_open = !self.state.sidebar_open,
            ACT_TOGGLE_TOC => self.state.toc_open = !self.state.toc_open,
            ACT_TOGGLE_VIEW_MODE => self.cycle_view_mode(),
            ACT_NEW_TAB => self.create_new_draft(ctx),
            ACT_SAVE_TAB => self.save_active_tab(),
            t if (ACT_OPEN_SAMPLE_BASE..ACT_OPEN_SAMPLE_BASE + 10).contains(&t) => {
                self.open_sample_by_action((t - ACT_OPEN_SAMPLE_BASE) as usize, ctx);
            }
            t if (ACT_SELECT_TAB_BASE..ACT_SELECT_TAB_BASE + 40).contains(&t) => {
                self.switch_to_tab((t - ACT_SELECT_TAB_BASE) as usize, ctx);
            }
            t if (ACT_CLOSE_TAB_BASE..ACT_CLOSE_TAB_BASE + 40).contains(&t) => {
                self.close_tab_at((t - ACT_CLOSE_TAB_BASE) as usize, ctx);
            }
            t if (ACT_TREE_ITEM_BASE..ACT_TREE_ITEM_BASE + 100).contains(&t) => {
                self.handle_tree_click((t - ACT_TREE_ITEM_BASE) as usize, ctx);
            }
            t if (ACT_TOC_ITEM_BASE..ACT_TOC_ITEM_BASE + 100).contains(&t) => {
                self.handle_toc_click((t - ACT_TOC_ITEM_BASE) as usize, ctx);
            }
            ACT_OPEN_RICH_PREVIEW => self.open_rich_preview(),
            ACT_SYNC_RICH_THEME => {
                self.rich_mgr.sync_theme(self.state.theme_id);
                self.state.rich_session = self.rich_mgr.snapshot();
            }
            ACT_REAP_RICH_WINDOWS => {
                let count = self.rich_mgr.reap_all();
                self.state.rich_session = self.rich_mgr.snapshot();
                self.state
                    .toasts
                    .push(ToastKind::Info, format!("已回收 {count} 个精读窗"));
            }
            ACT_OPEN_SEARCH => {
                if self.state.search.open {
                    self.close_search_bar(ctx);
                } else {
                    self.open_search_and_focus(ctx);
                }
            }
            ACT_CLOSE_SEARCH => self.close_search_bar(ctx),
            ACT_SEARCH_TOGGLE_CASE => {
                self.state.search.case_sensitive = !self.state.search.case_sensitive;
                self.refresh_active_search(ctx);
            }
            ACT_SEARCH_NEXT | ACT_SEARCH_PREV => {
                self.sync_search_from_ctx(ctx);
                if let Some(line) = step_search(&mut self.state.search, tag == ACT_SEARCH_NEXT) {
                    self.jump_active_tab_to_line(line, ctx);
                }
            }
            ACT_DISMISS_OVERLAYS => {
                self.state.theme_gallery_open = false;
                self.help_modal_open = false;
                self.context_menu_open = false;
                self.close_search_bar(ctx);
            }
            ACT_TOGGLE_QUICK_EDIT => self.toggle_quick_edit(ctx),
            ACT_APPLY_LINE_EDIT => self.apply_quick_line_edit(ctx),
            t if t >= ACT_BLOCK_ITEM_BASE => {
                self.handle_block_click((t - ACT_BLOCK_ITEM_BASE) as usize, widget_id, ctx, sink);
            }
            _ => {}
        }
    }

    pub fn close_search_bar(&mut self, ctx: &mut UiContext) {
        self.state.search.open = false;
        if ctx.focused_widget == Some(WidgetId::from_label(WIDGET_SEARCH_INPUT)) {
            ctx.focused_widget = None;
        }
    }

    pub fn open_search_and_focus(&mut self, ctx: &mut UiContext) {
        self.state.search.open = true;
        ctx.focused_widget = Some(WidgetId::from_label(WIDGET_SEARCH_INPUT));
        self.sync_search_from_ctx(ctx);
        if !self.state.search.query.is_empty() {
            self.refresh_active_search(ctx);
        }
    }

    pub fn sync_search_from_ctx(&mut self, ctx: &mut UiContext) {
        if !self.state.search.open {
            return;
        }
        let search_id = WidgetId::from_label(WIDGET_SEARCH_INPUT);
        let input_text = ctx.text_input(search_id, "").text.clone();
        if input_text != self.state.search.query {
            self.state.search.query = input_text;
            self.refresh_active_search(ctx);
        }
    }

    pub fn refresh_active_search(&mut self, ctx: &mut UiContext) {
        let Some((tab_id, content, active_line)) = self
            .state
            .active_tab()
            .map(|t| (t.id, t.content.clone(), t.active_line))
        else {
            return;
        };
        self.tab_meta
            .remember_search(tab_id, &self.state.search.query);
        if let Some(line) = refresh_search(&mut self.state.search, &content, active_line) {
            self.jump_active_tab_to_line(line, ctx);
        }
    }

    pub fn create_new_draft(&mut self, ctx: &mut UiContext) {
        let id = self.next_tab_id;
        let draft = new_draft_tab(id, &self.state.tabs);
        if open_or_activate(&mut self.state.tabs, &mut self.state.active_tab_idx, draft).is_some()
        {
            self.next_tab_id += 1;
            self.sync_active_tab_inputs(ctx);
        } else {
            self.state
                .toasts
                .push(ToastKind::Warn, "已达最大标签上限 (40)");
        }
    }

    fn open_sample_by_action(&mut self, offset: usize, ctx: &mut UiContext) {
        let samples = builtin_samples();
        let spec = if offset == 0 {
            self.sample_cycle_idx = (self.sample_cycle_idx + 1) % samples.len();
            samples.get(self.sample_cycle_idx)
        } else {
            sample_by_index(offset)
        };
        let Some(sample) = spec else { return };
        let id = self.next_tab_id;
        let (blocks, toc) = build_blocks(sample.content, crate::contract::FileKind::Markdown);
        let tab = create_sample_tab(id, sample.id, sample.title, sample.content, blocks, toc);
        if open_or_activate(&mut self.state.tabs, &mut self.state.active_tab_idx, tab).is_some() {
            if self.state.tabs.iter().any(|t| t.id == id) {
                self.next_tab_id += 1;
            }
            self.sync_active_tab_inputs(ctx);
        }
    }

    pub fn switch_to_tab(&mut self, idx: usize, ctx: &mut UiContext) {
        if let Some(cur) = self.state.active_tab() {
            self.tab_meta.remember_scroll(cur.id, cur.active_line);
        }
        if select_tab(&self.state.tabs, &mut self.state.active_tab_idx, idx) {
            self.sync_active_tab_inputs(ctx);
        }
    }

    pub fn close_tab_at(&mut self, idx: usize, ctx: &mut UiContext) {
        if close_tab_guarded(
            &mut self.state.tabs,
            &mut self.state.active_tab_idx,
            idx,
            &mut self.tab_meta,
        ) {
            self.sync_active_tab_inputs(ctx);
        } else if self.state.tabs.len() <= 1 {
            self.state
                .toasts
                .push(ToastKind::Info, "至少保留一个打开的标签页");
        }
    }

    pub fn sync_active_tab_inputs(&mut self, ctx: &mut UiContext) {
        let Some((tab_id, line_text, content, active_line)) = self.state.active_tab().map(|tab| {
            let line = tab
                .blocks
                .iter()
                .find(|b| b.line_number == tab.active_line)
                .map(|b| b.raw_text.clone())
                .unwrap_or_default();
            (tab.id, line, tab.content.clone(), tab.active_line)
        }) else {
            return;
        };
        ctx.text_input(WidgetId::from_label(WIDGET_LINE_EDIT_INPUT), "")
            .text = line_text;
        let saved_q = self.tab_meta.search_query(tab_id).to_string();
        if !saved_q.is_empty() || self.state.search.open {
            self.state.search.query = saved_q.clone();
            ctx.text_input(WidgetId::from_label(WIDGET_SEARCH_INPUT), "").text = saved_q;
            let _ = refresh_search(&mut self.state.search, &content, active_line);
        }
    }

    fn handle_tree_click(&mut self, idx: usize, ctx: &mut UiContext) {
        let Some(entry) = self.state.workspace_entries.get(idx).cloned() else {
            return;
        };
        if entry.is_dir {
            toggle_dir_expanded(&mut self.state.workspace_entries, idx);
        } else {
            self.open_file_path(&entry.path, ctx);
        }
    }

    fn handle_toc_click(&mut self, idx: usize, ctx: &mut UiContext) {
        let Some((line_number, block_idx, anchor)) = self
            .state
            .active_tab()
            .and_then(|t| t.toc.get(idx))
            .map(|item| (item.line_number, item.block_idx, item.anchor.clone()))
        else {
            return;
        };
        self.scroll_to_block_and_line(block_idx, line_number, ctx);
        self.rich_mgr.navigate_anchor(&anchor);
        self.state.rich_session = self.rich_mgr.snapshot();
    }

    fn handle_block_click(
        &mut self,
        idx: usize,
        widget_id: WidgetId,
        ctx: &mut UiContext,
        sink: &mut AppCommandSink,
    ) {
        let Some((line_number, raw_text, code_copy)) = self.state.active_tab().and_then(|t| {
            let block = t.blocks.get(idx)?;
            let is_copy = widget_id == WidgetId::raw(0xC0DE_0000 + idx as u64);
            let snippet = is_copy.then(|| extract_code_block_text(&t.blocks, idx));
            Some((block.line_number, block.raw_text.clone(), snippet))
        }) else {
            return;
        };

        if let Some(tab) = self.state.active_tab_mut() {
            tab.active_line = line_number;
            tab.active_col = 1;
        }
        ctx.text_input(WidgetId::from_label(WIDGET_LINE_EDIT_INPUT), "")
            .text = raw_text;

        if let Some(code) = code_copy {
            sink.system_actions.push(SystemAction::SetClipboardText(code));
            self.state
                .toasts
                .push(ToastKind::Success, "已复制代码块内容到剪贴板");
        }
    }

    pub fn toggle_quick_edit(&mut self, ctx: &mut UiContext) {
        self.state.quick_edit_open = !self.state.quick_edit_open;
        if self.state.quick_edit_open {
            self.sync_active_tab_inputs(ctx);
            ctx.focused_widget = Some(WidgetId::from_label(WIDGET_LINE_EDIT_INPUT));
        }
    }

    fn apply_quick_line_edit(&mut self, ctx: &mut UiContext) {
        let new_line = ctx
            .text_input(WidgetId::from_label(WIDGET_LINE_EDIT_INPUT), "")
            .text
            .clone();
        if let Some(tab) = self.state.active_tab_mut() {
            let line_no = tab.active_line;
            if replace_line(tab, line_no, &new_line) {
                self.state.status_message = format!("已修订第 {line_no} 行 (未保存)");
            }
        }
    }

    pub fn cycle_view_mode(&mut self) {
        if let Some(tab) = self.state.active_tab_mut() {
            tab.view_mode = tab.view_mode.next();
            self.state.status_message = format!("视图模式: {}", tab.view_mode.label());
        }
    }

    pub fn jump_active_tab_to_line(&mut self, line: usize, ctx: &mut UiContext) {
        let block_idx = self
            .state
            .active_tab()
            .and_then(|t| t.blocks.iter().position(|b| b.line_number == line))
            .unwrap_or_else(|| line.saturating_sub(1));
        self.scroll_to_block_and_line(block_idx, line, ctx);
    }

    pub fn scroll_to_block_and_line(&mut self, block_idx: usize, line_number: usize, ctx: &mut UiContext) {
        if let Some(tab) = self.state.active_tab_mut() {
            tab.active_line = line_number;
            tab.active_col = 1;
            if let Some(b) = tab.blocks.get(block_idx) {
                ctx.text_input(WidgetId::from_label(WIDGET_LINE_EDIT_INPUT), "")
                    .text = b.raw_text.clone();
            }
        }
        ctx.virtual_list(WidgetId::from_label(WIDGET_READER_LIST))
            .scroll_spring
            .set_target(block_idx as f32 * READER_ROW_HEIGHT);
        ctx.virtual_list(WidgetId::from_label(WIDGET_SOURCE_LIST))
            .scroll_spring
            .set_target(block_idx as f32 * SOURCE_ROW_HEIGHT);
    }
}

fn extract_code_block_text(blocks: &[MdBlock], idx: usize) -> String {
    let mut start = idx;
    while start > 0 && matches!(blocks[start - 1].kind, MdBlockKind::CodeFence { .. }) {
        start -= 1;
    }
    let mut end = idx;
    while end + 1 < blocks.len() && matches!(blocks[end + 1].kind, MdBlockKind::CodeFence { .. }) {
        end += 1;
    }
    let lines: Vec<&str> = blocks[start..=end]
        .iter()
        .map(|b| b.raw_text.as_str())
        .filter(|t| {
            let trimmed = t.trim_start();
            !trimmed.starts_with("```") && !trimmed.starts_with("~~~")
        })
        .collect();
    if lines.is_empty() {
        blocks[idx].raw_text.clone()
    } else {
        lines.join("\n")
    }
}
