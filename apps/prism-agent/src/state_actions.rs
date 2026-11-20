//! 交互事件与动作分发（按钮点击脉冲、外观浮窗联动、壁纸对话框、快捷键）

use crate::agent_worker::{read_file_preview, scan_workspace_files};
use crate::state::{AgentAppState, RightTab, PREVIEW_MAX_LINES};
use crate::state_seed::*;
use crate::wallpaper_dialog::open_wallpaper_file_dialog;
use prism_core::{
    AppCommandSink, AppEvent, DispatchedAction, DragPhase, KeyCode, SystemAction, UiContext,
    WidgetId, WindowCommand,
};
use prism_kit::modal::{modal_card_rect, should_dismiss, ModalInput};
use prism_kit::recipes::{AppearanceEvent, SplitterAxis};
use prism_kit::theme::StylePreset;
use prism_kit::toast::toast_widget_id;
use prism_kit::ToastKind;
use prism_math::{LogicalPx, Point};

impl AgentAppState {
    pub fn handle_event(&mut self, event: &AppEvent, ctx: &mut UiContext, sink: &mut AppCommandSink) {
        match event {
            AppEvent::Resized { logical_size, scale_factor, .. } => {
                self.last_viewport = *logical_size;
                self.last_scale_factor = *scale_factor;
            }
            AppEvent::UserWake => self.poll_worker(),
            AppEvent::KeyDown { key, .. } => {
                if *key == KeyCode::F12 {
                    ctx.inspector_open = !ctx.inspector_open;
                } else if *key == KeyCode::Escape && self.popover_open {
                    self.popover_open = false;
                    self.animator.set_popover_open(false);
                } else if *key == KeyCode::Escape && self.settings_open {
                    let spec = self.settings_modal_spec();
                    if should_dismiss(
                        &spec,
                        modal_card_rect(&spec, 340.0, self.last_viewport),
                        ModalInput::EscapePressed,
                    )
                    .is_some()
                    {
                        self.close_settings();
                    }
                } else if *key == KeyCode::Enter
                    && !self.settings_open
                    && ctx.is_focused(WidgetId::from_label(ID_COMPOSER_INPUT))
                {
                    let txt = ctx
                        .text_inputs
                        .get(&WidgetId::from_label(ID_COMPOSER_INPUT))
                        .map(|s| s.text.clone())
                        .unwrap_or_default();
                    self.submit_prompt(&txt, ctx);
                }
            }
            AppEvent::Drag(drag) => {
                if drag.drag_tag == DRAG_LEFT_SPLITTER {
                    let _ = self.left_splitter.apply_drag(drag, SplitterAxis::Horizontal, false);
                } else if drag.drag_tag == DRAG_RIGHT_SPLITTER {
                    let _ = self.right_splitter.apply_drag(drag, SplitterAxis::Horizontal, true);
                } else if let Some(ev) = APPEARANCE_ACTIONS.handle_drag(drag, &mut self.theme_engine) {
                    self.theme_engine.sync_ui_context(ctx);
                    if matches!(ev, AppearanceEvent::BlurChanged(_)) {
                        sink.window_commands.push(WindowCommand::SetDarkTitlebarHint(
                            !self.theme_engine.theme().is_light,
                        ));
                    }
                    self.refresh_preview_spans_cache();
                    if drag.phase == DragPhase::End {
                        self.save_persisted_visual_prefs();
                    }
                }
            }
            AppEvent::CloseRequested => {
                self.reaper.reap_all();
                sink.window_commands.push(WindowCommand::Close);
            }
            _ => {}
        }
    }

    pub fn handle_actions(
        &mut self,
        actions: &[DispatchedAction],
        ctx: &mut UiContext,
        sink: &mut AppCommandSink,
    ) {
        for act in actions {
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
        let fallback = Point::new(
            LogicalPx((self.last_viewport.width.0 - 210.0).max(40.0)),
            LogicalPx(26.0),
        );
        self.last_scale_factor = ctx.scale_factor;
        let origin_phys = ctx
            .pointer_pos_physical()
            .unwrap_or_else(|| fallback.to_physical(ctx.scale_factor));

        if tag >= ACT_SELECT_TURN_BASE {
            let idx = (tag - ACT_SELECT_TURN_BASE) as usize;
            if idx < self.turns.len() {
                self.page_from_end = self.turns.len() - 1 - idx;
            }
            self.trigger_click_pulse(origin_phys);
            return;
        }
        if tag >= ACT_COPY_CODE_BASE {
            let idx = (tag - ACT_COPY_CODE_BASE) as usize;
            if let Some(code) = self.turns.get(idx).and_then(|t| t.code.as_ref()) {
                sink.system_actions
                    .push(SystemAction::SetClipboardText(code.content.clone()));
                self.toasts.push(ToastKind::Success, "已复制代码块到系统剪贴板");
            }
            self.trigger_click_pulse(origin_phys);
            return;
        }
        if tag >= ACT_FILE_ROW_BASE {
            let idx = (tag - ACT_FILE_ROW_BASE) as usize;
            if let Some(file) = self.filtered_files(ctx).get(idx).cloned() {
                self.selected_preview =
                    read_file_preview(&self.workspace_root, &file.rel_path, PREVIEW_MAX_LINES);
                self.selected_file = Some(file.rel_path);
                self.refresh_preview_spans_cache();
                self.right_panel_open = true;
                self.animator.set_inspector_open(true);
                self.right_tab = RightTab::Preview;
                self.animator.set_right_tab_index(0);
            }
            self.trigger_click_pulse(origin_phys);
            return;
        }
        if let Some(ev) = APPEARANCE_ACTIONS.handle_action(tag, &mut self.theme_engine, Some(origin_phys)) {
            self.handle_appearance_event(ev, origin_phys, ctx, sink);
            return;
        }
        match tag {
            ACT_WIN_MIN => sink.window_commands.push(WindowCommand::Minimize),
            ACT_WIN_MAX => sink.window_commands.push(WindowCommand::ToggleMaximize),
            ACT_WIN_CLOSE => {
                self.reaper.reap_all();
                sink.window_commands.push(WindowCommand::Close);
            }
            ACT_TOGGLE_POPOVER => {
                self.popover_open = !self.popover_open;
                self.animator.set_popover_open(self.popover_open);
                self.trigger_click_pulse(origin_phys);
            }
            ACT_TOGGLE_RIGHT_PANEL => {
                self.right_panel_open = !self.right_panel_open;
                self.animator.set_inspector_open(self.right_panel_open);
                self.trigger_click_pulse(origin_phys);
            }
            ACT_RIGHT_TAB_PREVIEW => {
                self.right_tab = RightTab::Preview;
                self.animator.set_right_tab_index(0);
                self.trigger_click_pulse(origin_phys);
            }
            ACT_RIGHT_TAB_STEPS => {
                self.right_tab = RightTab::Steps;
                self.animator.set_right_tab_index(1);
                self.trigger_click_pulse(origin_phys);
            }
            ACT_ATTACH_SELECTED => {
                self.trigger_click_pulse(origin_phys);
                if let Some(sel) = &self.selected_file {
                    self.attached_file = Some(sel.clone());
                    self.toasts.push(ToastKind::Info, format!("已附加上下文 @{sel}"));
                }
            }
            ACT_COPY_PREVIEW => {
                self.trigger_click_pulse(origin_phys);
                sink.system_actions
                    .push(SystemAction::SetClipboardText(self.selected_preview.clone()));
                self.toasts.push(ToastKind::Success, "已复制右侧预览内容");
            }
            ACT_CLEAR_ATTACHED => self.attached_file = None,
            ACT_REFRESH_FILES => {
                self.trigger_click_pulse(origin_phys);
                self.all_files = scan_workspace_files(&self.workspace_root);
                self.toasts.push(
                    ToastKind::Info,
                    format!("已重新索引 {} 个源码文件", self.all_files.len()),
                );
            }
            ACT_PRESET_SCAN => {
                self.trigger_click_pulse(origin_phys);
                self.submit_prompt("扫描当前工作区项目结构与文件分布", ctx);
            }
            ACT_PRESET_CHECK => {
                self.trigger_click_pulse(origin_phys);
                self.submit_prompt("运行 cargo check 检查工作区编译健康度", ctx);
            }
            ACT_PRESET_PE => {
                self.trigger_click_pulse(origin_phys);
                self.submit_prompt("检查当前工作区 PE 导入表与编译兼容性状态", ctx);
            }
            ACT_SEND_PROMPT => {
                self.trigger_click_pulse(origin_phys);
                let txt = ctx
                    .text_inputs
                    .get(&WidgetId::from_label(ID_COMPOSER_INPUT))
                    .map(|s| s.text.clone())
                    .unwrap_or_default();
                self.submit_prompt(&txt, ctx);
            }
            ACT_CLEAR_CHAT => {
                self.trigger_click_pulse(origin_phys);
                if !self.is_running {
                    self.turns.clear();
                    self.page_from_end = 0;
                    self.toasts.push(ToastKind::Info, "已清空当前对话流");
                }
            }
            ACT_OPEN_SETTINGS => {
                self.popover_open = false;
                self.animator.set_popover_open(false);
                self.draft_provider = self.config.provider;
                self.sync_settings_inputs(ctx);
                self.settings_open = true;
                self.modal_spring.set_target(1.0);
            }
            ACT_SETTINGS_CLOSE | ACT_SETTINGS_BACKDROP => self.close_settings(),
            ACT_SETTINGS_PROVIDER_CYCLE => self.draft_provider = self.draft_provider.next(),
            ACT_SETTINGS_CLEAR_KEY => {
                self.config.api_key.clear();
                if let Some(inp) = ctx.text_inputs.get_mut(&WidgetId::from_label(ID_CFG_API_KEY)) {
                    inp.text.clear();
                    inp.cursor_chars = 0;
                }
            }
            ACT_SETTINGS_SAVE => {
                self.config = build_saved_config(ctx, &self.config, self.draft_provider);
                self.close_settings();
                self.toasts.push(
                    ToastKind::Success,
                    format!("配置已保存 · {}", self.config.effective_mode_label()),
                );
            }
            ACT_OPEN_RICH_REPORT => {
                let sel = self.selected_file.as_deref().map(|p| (p, self.selected_preview.as_str()));
                match open_session_report(
                    &self.workspace_root,
                    &self.turns,
                    sel,
                    ctx.active_theme_id.slug(),
                    &mut self.reaper,
                ) {
                    Ok(id) => {
                        self.toasts.push(ToastKind::Success, format!("已打开独立报告窗 #{id}"));
                    }
                    Err(e) => {
                        self.toasts.push(ToastKind::Error, format!("打开报告窗失败: {e}"));
                    }
                }
            }
            ACT_DISMISS_TOAST => {
                let base = WidgetId::from_label(ID_TOAST_BASE);
                let tid = self
                    .toasts
                    .visible()
                    .find(|t| toast_widget_id(base, t.id) == widget_id)
                    .map(|t| t.id);
                if let Some(tid) = tid {
                    self.toasts.dismiss(tid);
                }
            }
            _ => {}
        }
    }

    fn handle_appearance_event(
        &mut self,
        ev: AppearanceEvent,
        origin_phys: Point<prism_math::PhysicalPx>,
        ctx: &mut UiContext,
        sink: &mut AppCommandSink,
    ) {
        match ev {
            AppearanceEvent::ClosePopover => {
                self.popover_open = false;
                self.animator.set_popover_open(false);
            }
            AppearanceEvent::PresetChanged(preset) => {
                if let StylePreset::Liuli { tier, .. } = preset {
                    self.animator.set_tier(tier);
                }
                self.theme_engine.sync_ui_context(ctx);
                self.refresh_preview_spans_cache();
                self.save_persisted_visual_prefs();
                sink.window_commands
                    .push(WindowCommand::SetDarkTitlebarHint(!self.theme_engine.theme().is_light));
                self.trigger_click_pulse(origin_phys);
            }
            AppearanceEvent::TierChanged(tier) => {
                self.animator.set_tier(tier);
                self.theme_engine.sync_ui_context(ctx);
                self.refresh_preview_spans_cache();
                self.save_persisted_visual_prefs();
                sink.window_commands
                    .push(WindowCommand::SetDarkTitlebarHint(!self.theme_engine.theme().is_light));
                self.trigger_click_pulse(origin_phys);
            }
            AppearanceEvent::BlurChanged(_) => {
                self.theme_engine.sync_ui_context(ctx);
                self.refresh_preview_spans_cache();
                self.save_persisted_visual_prefs();
                sink.window_commands
                    .push(WindowCommand::SetDarkTitlebarHint(!self.theme_engine.theme().is_light));
                self.trigger_click_pulse(origin_phys);
            }
            AppearanceEvent::TabChanged(tab) => {
                self.appearance_tab = tab;
                self.animator.set_appearance_tab(tab);
                self.trigger_click_pulse(origin_phys);
            }
            AppearanceEvent::TuningChanged(_) => {
                self.theme_engine.sync_ui_context(ctx);
                self.refresh_preview_spans_cache();
                self.save_persisted_visual_prefs();
                self.trigger_click_pulse(origin_phys);
            }
            AppearanceEvent::CopyTuningRequested(summary) => {
                sink.system_actions.push(SystemAction::SetClipboardText(summary));
                self.toasts.push(ToastKind::Success, "已复制当前视觉调参到剪贴板");
                self.trigger_click_pulse(origin_phys);
            }
            AppearanceEvent::WallpaperCleared => {
                let msg = match self.theme_engine.preset() {
                    StylePreset::LiquidCrystal { palette } if palette.uses_gallery_backdrop() => {
                        "已恢复默认极简石板/画廊壁纸"
                    }
                    StylePreset::LiquidCrystal { .. } => "已恢复默认光学流光壁纸",
                    _ => "已恢复默认三层山脊壁纸",
                };
                self.toasts.push(ToastKind::Info, msg);
                self.trigger_click_pulse(origin_phys);
            }
            AppearanceEvent::PickWallpaperRequested => {
                self.trigger_click_pulse(origin_phys);
                match open_wallpaper_file_dialog() {
                    Ok(Some(path)) => match self.apply_wallpaper_path(&path) {
                        Ok(name) => {
                            self.theme_engine.sync_ui_context(ctx);
                            sink.window_commands.push(WindowCommand::SetDarkTitlebarHint(
                                !self.theme_engine.theme().is_light,
                            ));
                            self.toasts
                                .push(ToastKind::Success, format!("已切换自定义壁纸 · {name}"));
                        }
                        Err(e) => {
                            self.toasts.push(ToastKind::Error, e);
                        }
                    },
                    Ok(None) => {}
                    Err(e) => {
                        self.toasts.push(ToastKind::Error, e);
                    }
                }
            }
            AppearanceEvent::ConsumedNoop => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use prism_core::DragEvent;
    use prism_math::Rect;

    fn drag_ev(tag: u32, phase: DragPhase, x: f32, total_dx: f32, rect: Rect<LogicalPx>) -> DragEvent {
        DragEvent {
            widget_id: WidgetId::from_label("agent_drag_test"),
            drag_tag: tag,
            phase,
            position: Point::new(LogicalPx(x), LogicalPx(200.0)),
            delta: (0.0, 0.0),
            total_delta: (total_dx, 0.0),
            target_rect: rect,
        }
    }

    #[test]
    fn drag_events_resize_splitters_and_update_tuning_sliders() {
        let mut state = AgentAppState::new();
        let mut ctx = UiContext::new(state.preferred_theme_id());
        let mut sink = AppCommandSink::default();

        // 1. 左分栏向右拖 +50px -> 290px
        let sp_rect = Rect::<LogicalPx>::from_xywh(240.0, 44.0, 6.0, 700.0);
        state.handle_event(&AppEvent::Drag(drag_ev(DRAG_LEFT_SPLITTER, DragPhase::Start, 243.0, 0.0, sp_rect)), &mut ctx, &mut sink);
        state.handle_event(&AppEvent::Drag(drag_ev(DRAG_LEFT_SPLITTER, DragPhase::Move, 293.0, 50.0, sp_rect)), &mut ctx, &mut sink);
        assert!((state.left_splitter.size - 290.0).abs() < 1e-4);

        // 2. 右分栏 invert=true：向左拖 -80px -> 420px，并验证抽屉动画同步使用新宽度
        state.handle_event(&AppEvent::Drag(drag_ev(DRAG_RIGHT_SPLITTER, DragPhase::Start, 937.0, 0.0, sp_rect)), &mut ctx, &mut sink);
        state.handle_event(&AppEvent::Drag(drag_ev(DRAG_RIGHT_SPLITTER, DragPhase::End, 857.0, -80.0, sp_rect)), &mut ctx, &mut sink);
        assert!((state.right_splitter.size - 420.0).abs() < 1e-4);
        let drawer = crate::ui_panels::build_right_inspector(&state, &ctx, state.active_theme(), 0.5);
        assert_eq!(drawer.layout.width, Some(LogicalPx(420.0)));
        assert!((drawer.visual_offset.0 - 210.0).abs() < 1e-3);

        // 3. 外观滑块拖拽实时更新对比度与模糊半径
        let slider_rect = Rect::<LogicalPx>::from_xywh(100.0, 200.0, 200.0, 20.0);
        state.handle_event(
            &AppEvent::Drag(drag_ev(APPEARANCE_ACTIONS.contrast_drag, DragPhase::End, 300.0, 0.0, slider_rect)),
            &mut ctx,
            &mut sink,
        );
        assert!((state.theme_engine.tuning().contrast - prism_kit::CONTRAST_RANGE.1).abs() < 1e-4);
        state.handle_event(
            &AppEvent::Drag(drag_ev(APPEARANCE_ACTIONS.blur_drag, DragPhase::End, 200.0, 0.0, slider_rect)),
            &mut ctx,
            &mut sink,
        );
        assert!((state.theme_engine.effective_blur_px() - 21.0).abs() < 1e-4);
    }

    #[test]
    fn liquid_crystal_preset_switch_triggers_ripple_and_converges_to_zero_idle_cpu() {
        let mut state = AgentAppState::new();
        let mut ctx = UiContext::new(state.preferred_theme_id());
        let mut sink = AppCommandSink::default();

        state.handle_actions(
            &[DispatchedAction {
                widget_id: WidgetId::from_label("kit_pop_liquid-aurora"),
                action_tag: APPEARANCE_ACTIONS.liquid_aurora,
            }],
            &mut ctx,
            &mut sink,
        );
        assert!(state.theme_engine.preset().is_liquid_crystal());
        assert!(!state.active_theme().is_light);
        assert_eq!(state.active_theme().surface.curved_glass, 1.0);
        assert!(state.active_theme().surface.liquid_lens > 0.5);
        assert_eq!(state.active_backdrop().map(|b| b.curved_glass), Some(1.0));
        assert!(state.needs_animation_frame());

        for _ in 0..80 {
            state.tick(0.016, &mut sink);
        }
        assert!(!state.needs_animation_frame(), "idle liquid preset must stop animation pump (0.0% CPU)");

        state.handle_actions(
            &[DispatchedAction {
                widget_id: WidgetId::from_label("kit_pop_liquid-daylight"),
                action_tag: APPEARANCE_ACTIONS.liquid_daylight,
            }],
            &mut ctx,
            &mut sink,
        );
        assert!(state.active_theme().is_light);
        assert_eq!(state.active_theme().surface.curved_glass, 1.0);

        state.handle_actions(
            &[DispatchedAction {
                widget_id: WidgetId::from_label("kit_pop_liquid-slate"),
                action_tag: APPEARANCE_ACTIONS.liquid_slate,
            }],
            &mut ctx,
            &mut sink,
        );
        assert!(!state.active_theme().is_light);
        assert_eq!(state.active_theme().surface.curved_glass, 0.38);
        assert_eq!(state.active_backdrop().map(|b| b.curved_glass), Some(0.38));
        assert!(state.needs_animation_frame());
        for _ in 0..80 {
            state.tick(0.016, &mut sink);
        }
        assert!(!state.needs_animation_frame(), "idle liquid-slate must stop animation pump");

        state.handle_actions(
            &[DispatchedAction {
                widget_id: WidgetId::from_label("kit_pop_liquid-gallery"),
                action_tag: APPEARANCE_ACTIONS.liquid_gallery,
            }],
            &mut ctx,
            &mut sink,
        );
        assert!(state.active_theme().is_light);
        assert_eq!(state.active_theme().surface.curved_glass, 0.38);
        assert_eq!(state.active_backdrop().map(|b| b.curved_glass), Some(0.38));

        let metrics = prism_core::EngineFrameMetrics::default();
        let _view = crate::ui_view::build_main_view(&state, &mut ctx, &metrics);
        state.popover_open = true;
        state.animator.snap_popover_open(true);
        let _overlays = crate::ui_view::build_overlays(&state, &mut ctx, &metrics);
    }
}
