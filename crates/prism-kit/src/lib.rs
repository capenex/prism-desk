//! L3 标准审美无状态组件配方（铁律 1 & 铁律 2：100% 由 L2 的 6 大原子原语拼装，零底层特权）
//! 严格遵循 ui-aesthetic-baseline：北欧冷雾 / 墨夜纯读高结构感、无强毛玻璃与高饱和光污染。

pub mod aurora;
pub mod aurora_widgets;
pub mod bento;
pub mod charts;
pub mod context_menu;
pub mod data_table;
pub mod ferro_widgets;
pub mod ferrofluid;
pub mod icons;
pub mod inline_md;
pub mod mhd_wave;
pub mod modal;
pub mod motion;
pub mod motion_states;
pub mod recipes;
pub mod select;
pub mod syntax;
pub mod text_edit;
pub mod theme;
pub mod toast;
pub mod tooltip;
pub mod tree_view;
pub mod xuan_paper;

#[cfg(test)]
mod b2_showcase_tests;

pub use aurora::{
    aurora_card, aurora_icon_circle, aurora_mood_switcher, aurora_pill_button,
    aurora_wave_progress, aurora_wave_progress_live, AuroraMood, AuroraWaveProps,
};
pub use mhd_wave::{MhdWaveState, MHD_BAND_COUNT, MHD_NODE_COUNT};
pub use aurora_widgets::{
    aurora_beam_card, aurora_geomagnetic_slider, aurora_glow_slider, aurora_glow_switch,
    aurora_plasma_readout, aurora_reconnection_switch,
};
pub use bento::{
    bento_col, bento_metric_card, bento_pill_tag, bento_row, bento_spark_card, BentoCard,
    BentoMetricProps, BentoPalette, BentoSparkChart, BentoSparkProps, BentoTone, BENTO_GAP,
    BENTO_RADIUS,
};
pub use charts::{
    bar_chart, line_chart, ring_gauge, BarChartProps, BarDatum, LineChartProps, RingGaugeProps,
};
pub use context_menu::{MenuEntry, MenuNav};
pub use data_table::{
    data_table, ColumnAlign, ColumnWidth, SortOrder, TableCell, TableColumn, TableSort,
    TableState, TABLE_HEADER_HEIGHT, TABLE_ROW_HEIGHT,
};
pub use ferro_widgets::{
    ferro_liquid_button, ferro_liquid_slider, ferro_liquid_switch, ferro_liquid_tabs,
};
pub use ferrofluid::{
    ferro_backdrop, ferro_button, ferro_panel, ferro_stage, FerrofluidState,
};
pub use icons::{kit_icon, KitIcon};
pub use xuan_paper::{
    xuan_backdrop, xuan_card, xuan_ink_button, xuan_seal_button, InkColor, InkDrop, XuanBrushState,
};
pub use inline_md::{inline_markdown_text, parse_inline_markdown, InlineMdStyle};
pub use modal::{modal_view_themed, DismissReason, ModalInput, ModalMotion, ModalSpec};
pub use motion::{
    ClickPulseState, SpringValue, TabSlideState, ThemeEngine, ThemeRippleState,
    CLICK_PULSE_DURATION_SECS, RIPPLE_DURATION_SECS,
};
pub use recipes::{
    liquid_glass_button, liquid_glass_button_with_motion, liquid_glass_button_with_state,
    liquid_glass_droplet, liquid_glass_icon_button, liquid_glass_pill_bar, splitter_handle,
    LiquidGlassMotion, LiquidGlassPillItem, LiquidGlassPreviewState, LiquidGlassSize,
    LiquidGlassVariant, SplitterAxis, SplitterState, LIQUID_JELLY_SPRING,
};
pub use select::{
    dropdown_item_id, dropdown_overlay, dropdown_trigger, place_dropdown, DropdownOption,
    DropdownState, DropdownTriggerConfig, DROPDOWN_DESC_ROW_HEIGHT, DROPDOWN_MAX_VISIBLE_ROWS,
    DROPDOWN_ROW_HEIGHT,
};
pub use syntax::{
    highlight_code_block, highlight_code_block_by_hint, highlight_code_line,
    highlight_numbered_preview, CodeLang,
};
pub use text_edit::{hit_test_char_index, EditKind, TextEditState, UndoStack};
pub use theme::{
    apply_visual_tuning, cached_gallery_backdrop_bmp, cached_liquid_backdrop_bmp,
    generate_gallery_wallpaper_bmp, generate_gallery_wallpaper_bmp_sized,
    generate_optical_wallpaper_bmp, ContrastProfile, DesignTheme, GlassTier, LiquidPalette,
    LiuliPalette, MetricsTokens, SemanticTokens, StylePreset, SurfaceTokens, SyntaxTokens,
    VisualTuning, BLUR_PRESETS_PX, CONTRAST_RANGE, EDGE_REFRACTION_RANGE,
    LIQUID_AURORA_WALLPAPER_KEY, LIQUID_DAYLIGHT_WALLPAPER_KEY, LIQUID_DEFAULT_BLUR_PX,
    LIQUID_GALLERY_WALLPAPER_KEY, LIQUID_SLATE_WALLPAPER_KEY, MAX_BLUR_RADIUS_PX,
    MIN_BLUR_RADIUS_PX, PANEL_OPACITY_RANGE, PRESET_OPTICAL_WP_H, PRESET_OPTICAL_WP_W,
    SATURATION_RANGE, TEXT_CONTRAST_RANGE,
};
pub use toast::{toast_stack_view_themed, Toast, ToastAnchor, ToastKind, ToastQueue};
pub use tooltip::{tooltip_view_themed, Placement, TooltipStyle};
pub use tree_view::{
    tree_view, FlatTreeRow, TreeNode, TreeNodeId, TreeNodeKind, TreeViewState, TREE_INDENT_PX,
    TREE_ROW_HEIGHT,
};

use prism_core::{
    Align, Div, Element, ImageSvg, Justify, Text, ThemeId, ThemePalette, UiContext, VectorIcon,
    WidgetId,
};
use prism_math::{Color, Edges, LogicalPx, SpringConfig};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
    Primary,
    Secondary,
    Subtle,
    DangerOutline,
}

/// 二阶弹簧驱动的高颜值按钮（完全由 Div + ImageSvg + Text 组合）
pub fn button(
    ctx: &mut UiContext,
    id: WidgetId,
    action_tag: u32,
    label: impl Into<String>,
    icon: Option<VectorIcon>,
    variant: ButtonVariant,
    caption_interactive: bool,
) -> Div {
    let pal = ctx.palette();
    let is_hovered = ctx.hovered_widget == Some(id);
    let is_pressed = ctx.captured_widget == Some(id) && is_hovered;

    let hover_t = ctx.spring_value(
        WidgetId::raw(id.0 ^ 0xB770_0001),
        if is_pressed {
            1.35
        } else if is_hovered {
            1.0
        } else {
            0.0
        },
        SpringConfig::MICRO_HOVER,
    );
    let t = hover_t.clamp(0.0, 1.0);

    let (bg_base, bg_hov, bg_act, border_c, text_c) = match variant {
        ButtonVariant::Primary => (
            pal.accent_primary,
            pal.accent_hover,
            pal.accent_pressed,
            pal.accent_primary,
            pal.accent_on_primary,
        ),
        ButtonVariant::Secondary => (
            pal.bg_elevated,
            pal.bg_hover,
            pal.bg_pressed,
            pal.border_default,
            pal.text_primary,
        ),
        ButtonVariant::Subtle => (
            pal.bg_subtle,
            pal.bg_hover,
            pal.bg_pressed,
            pal.border_subtle,
            pal.text_secondary,
        ),
        ButtonVariant::DangerOutline => (
            pal.bg_elevated,
            pal.status_danger.with_alpha(0.14),
            pal.status_danger.with_alpha(0.24),
            pal.status_danger.with_alpha(0.55),
            pal.status_danger,
        ),
    };

    let bg = if is_pressed {
        bg_hov.lerp_linear(bg_act, (hover_t - 1.0).clamp(0.0, 1.0))
    } else {
        bg_base.lerp_linear(bg_hov, t)
    };

    let mut d = Div::row()
        .align(Align::Center)
        .justify(Justify::Center)
        .gap(7.0)
        .height(32.0)
        .padding_xy(12.0, 0.0)
        .radius(7.0)
        .bg(bg)
        .border(1.0, border_c)
        .on_click(id, action_tag);

    if caption_interactive {
        d = d.caption_interactive();
    }

    if let Some(ic) = icon {
        d = d.child(ImageSvg::icon(ic, 14.0, text_c));
    }

    d.child(Text::new(label).size(13.0).semibold().color(text_c))
}

/// 二阶弹簧滑块开关 Switch（快速连点可直观观察瞬时速度平滑继承）
pub fn spring_switch(
    ctx: &mut UiContext,
    id: WidgetId,
    action_tag: u32,
    checked: bool,
) -> Div {
    let pal = ctx.palette();
    let slide = ctx.spring_value(
        WidgetId::raw(id.0 ^ 0x571C_0002),
        if checked { 1.0 } else { 0.0 },
        SpringConfig::default(),
    );
    let clamped = slide.clamp(0.0, 1.0);

    let track_bg = pal.bg_pressed.lerp_linear(pal.accent_primary, clamped);
    let track_border = pal.border_default.lerp_linear(pal.accent_primary, clamped);
    let left_pad = (3.0 + slide * 18.0).clamp(1.5, 22.5);

    let thumb_color = Color::WHITE;

    Div::row()
        .align(Align::Center)
        .width(42.0)
        .height(24.0)
        .padding(Edges {
            top: LogicalPx(0.0),
            right: LogicalPx(0.0),
            bottom: LogicalPx(0.0),
            left: LogicalPx(left_pad),
        })
        .radius(999.0)
        .bg(track_bg)
        .border(1.0, track_border)
        .on_click(id, action_tag)
        .child(
            Div::new()
                .width(18.0)
                .height(18.0)
                .radius(999.0)
                .bg(thumb_color)
                .shadow(3.0, 1.0, Color::rgba(0.0, 0.0, 0.0, 0.20)),
        )
}

/// 顶栏主题切换胶囊（nordic-frost 北欧冷雾 <-> ink-night 墨夜纯读）
pub fn theme_capsule_toggle(
    ctx: &mut UiContext,
    id: WidgetId,
    action_tag: u32,
) -> Div {
    let pal = ctx.palette();
    let active = ctx.active_theme_id;
    let is_hovered = ctx.hovered_widget == Some(id);
    let hov_t = ctx.spring_value(
        WidgetId::raw(id.0 ^ 0x7E3E_0009),
        if is_hovered { 1.0 } else { 0.0 },
        SpringConfig::MICRO_HOVER,
    );

    let bg = pal.bg_subtle.lerp_linear(pal.bg_hover, hov_t.clamp(0.0, 1.0));
    let icon = match active {
        ThemeId::NordicFrost => VectorIcon::Sun,
        ThemeId::InkNight => VectorIcon::Moon,
    };

    Div::row()
        .align(Align::Center)
        .gap(7.0)
        .height(30.0)
        .padding_xy(11.0, 0.0)
        .radius(999.0)
        .bg(bg)
        .border(1.0, pal.border_default)
        .caption_interactive()
        .on_click(id, action_tag)
        .child(ImageSvg::icon(icon, 14.0, pal.accent_primary))
        .child(
            Text::new(format!("{} · {}", active.display_name_zh(), active.slug()))
                .size(12.5)
                .semibold()
                .color(pal.text_primary),
        )
}

/// 无边框顶栏右上角窗口控制按钮（最小化 / 最大化 / 关闭）
pub fn window_control_button(
    ctx: &mut UiContext,
    id: WidgetId,
    action_tag: u32,
    icon: VectorIcon,
    is_close: bool,
) -> Div {
    let pal = ctx.palette();
    let hovered = ctx.hovered_widget == Some(id);
    let t = ctx
        .spring_value(
            WidgetId::raw(id.0 ^ 0xC781_00AA),
            if hovered { 1.0 } else { 0.0 },
            SpringConfig::MICRO_HOVER,
        )
        .clamp(0.0, 1.0);

    let hover_bg = if is_close {
        Color::from_hex("#DC2626").unwrap_or(pal.status_danger)
    } else {
        pal.bg_hover
    };
    let bg = Color::TRANSPARENT.lerp_linear(hover_bg, t);
    let icon_col = if is_close && t > 0.45 {
        Color::WHITE
    } else {
        pal.text_secondary.lerp_linear(pal.text_primary, t)
    };

    Div::row()
        .align(Align::Center)
        .justify(Justify::Center)
        .width(42.0)
        .height(32.0)
        .radius(6.0)
        .bg(bg)
        .caption_interactive()
        .on_click(id, action_tag)
        .child(ImageSvg::icon(icon, 13.0, icon_col))
}

/// 高结构感浮卡容器（北欧冷雾纯白浮卡 / 墨夜纯读微抬升护眼卡片）
pub fn surface_card(pal: &ThemePalette) -> Div {
    Div::col()
        .padding_all(18.0)
        .gap(12.0)
        .radius(12.0)
        .bg(pal.bg_card)
        .border(1.0, pal.border_subtle)
        .shadow(14.0, 4.0, pal.shadow_card)
}

/// 低饱和中性胶囊标签 Badge
pub fn status_badge(text: impl Into<String>, fg: Color, bg: Color, border: Color) -> Element {
    Div::row()
        .align(Align::Center)
        .height(22.0)
        .padding_xy(8.5, 0.0)
        .radius(999.0)
        .bg(bg)
        .border(1.0, border)
        .child(Text::new(text).size(11.5).mono().color(fg))
        .into()
}
