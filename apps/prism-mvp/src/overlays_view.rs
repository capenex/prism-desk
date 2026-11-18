//! Stage 2 顶层叠加根管线视图（Modal / ContextMenu / Tooltip / ToastQueue，统一发射至 PaintLayer::Overlay）

use crate::state::{
    WorkbenchState, ACT_CLOSE_MODAL, ACT_DISMISS_TOAST, ACT_MODAL_BACKDROP,
    ACT_TOGGLE_MODAL_BLOCKING, CONTEXT_MENU_BASE_ID_LABEL, MODAL_BACKDROP_ID_LABEL,
    TOAST_BASE_ID_LABEL, TOOLTIP_ANCHOR_ID_LABEL,
};
use prism_core::{col, row, Align, Element, EngineFrameMetrics, Text, UiContext, WidgetId};
use prism_kit::context_menu::context_menu_view;
use prism_kit::modal::modal_view;
use prism_kit::toast::toast_stack_view;
use prism_kit::tooltip::{should_show, tooltip_view, Placement, TooltipStyle};
use prism_kit::{button, status_badge, ButtonVariant, ToastAnchor};
use prism_math::Rect;

pub fn build_overlays(
    state: &WorkbenchState,
    ctx: &mut UiContext,
    metrics: &EngineFrameMetrics,
) -> Vec<Element> {
    let pal = ctx.palette();
    let mut out = Vec::with_capacity(4);

    // 1. 悬停延迟 Tooltip 气泡（4 向智能避让）
    let tooltip_id = WidgetId::from_label(TOOLTIP_ANCHOR_ID_LABEL);
    let tip_style = TooltipStyle::default();
    if ctx.hovered_widget == Some(tooltip_id) && should_show(state.tooltip_hover_secs, &tip_style) {
        let p = metrics.pointer_pos.unwrap_or(state.last_pointer_pos);
        let anchor = Rect::logical_xywh(p.x.0 - 48.0, p.y.0 - 16.0, 96.0, 32.0);
        let (_chosen, tip_el) = tooltip_view(
            &pal,
            "prism-kit 无状态 Tooltip：4 向视口避让 + 450ms 悬停零空转唤醒",
            anchor,
            metrics.viewport_logical,
            Placement::Top,
            &tip_style,
        );
        out.push(tip_el.into());
    }

    // 2. GPU 无状态右键/按钮 ContextMenu（支持键盘上下高亮与边界翻转）
    if state.context_menu_open {
        let entries = state.context_menu_entries();
        let menu_el = context_menu_view(
            &pal,
            WidgetId::from_label(CONTEXT_MENU_BASE_ID_LABEL),
            &entries,
            state.context_menu_nav,
            state.context_menu_origin,
            metrics.viewport_logical,
        );
        out.push(menu_el.into());
    }

    // 3. 居中弹簧 Modal 对话框（支持 ESC / 遮罩关闭与 blocking 模式切换）
    let motion = state.modal_motion(ctx.active_theme_id.is_dark());
    if state.modal_open || !motion.is_hidden() {
        let spec = state.modal_spec();
        let a = motion.content_alpha;
        let body = col()
            .gap(8.0)
            .child(
                Text::new("本模态框完全由 Div + Text 组合，通过 PrismApplication::overlays 独立叠加根节点渲染至 PaintLayer::Overlay，免疫局部鼠标穿透镂空且保持 <=4 DrawCall SLA。")
                    .size(12.8)
                    .color(pal.text_secondary.with_alpha(a))
                    .wrap(),
            )
            .child(
                row()
                    .align(Align::Center)
                    .gap(8.0)
                    .child(status_badge(
                        if state.modal_blocking {
                            "BLOCKING: ON (禁 ESC/遮罩)"
                        } else {
                            "DISMISS: ESC / 遮罩"
                        },
                        pal.accent_primary,
                        pal.accent_subtle,
                        pal.accent_muted,
                    ))
                    .child(
                        Text::new(format!("上次关闭: {}", state.modal_last_dismiss))
                            .size(11.5)
                            .mono()
                            .color(pal.text_muted.with_alpha(a)),
                    ),
            )
            .into();

        let footer = row()
            .gap(8.0)
            .child(button(
                ctx,
                WidgetId::from_label("btn_modal_blocking"),
                ACT_TOGGLE_MODAL_BLOCKING,
                if state.modal_blocking {
                    "解除 Blocking"
                } else {
                    "切换 Blocking"
                },
                None,
                ButtonVariant::Subtle,
                false,
            ))
            .child(button(
                ctx,
                WidgetId::from_label("btn_modal_close"),
                ACT_CLOSE_MODAL,
                "关闭模态框",
                None,
                ButtonVariant::Primary,
                false,
            ))
            .into();

        let modal_el = modal_view(
            &pal,
            &spec,
            motion,
            WidgetId::from_label(MODAL_BACKDROP_ID_LABEL),
            ACT_MODAL_BACKDROP,
            body,
            Some(footer),
        );
        out.push(modal_el.into());
    }

    // 4. 非阻塞 Toast 轻提示队列（底部居中，不遮挡右上角窗口控制按钮）
    if !state.toasts.is_empty() {
        let toast_el = toast_stack_view(
            &pal,
            &state.toasts,
            ToastAnchor::BottomCenter,
            WidgetId::from_label(TOAST_BASE_ID_LABEL),
            ACT_DISMISS_TOAST,
        );
        out.push(toast_el.into());
    }

    out
}
