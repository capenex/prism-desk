//! 开箱外观切换弹出浮窗配方（琉璃磨砂 5 色阶×3 档通透 + 模糊微调 + 纯色极简 3 套 2 DrawCalls）

use crate::motion::ThemeEngine;
use crate::recipes::controls::{segmented_tabs, segmented_tabs_sliding, TabItem};
use crate::theme::{
    DesignTheme, GlassTier, LiuliPalette, StylePreset, BLUR_PRESETS_PX, MAX_BLUR_RADIUS_PX,
    MIN_BLUR_RADIUS_PX,
};
use prism_core::{col, divider, row, Align, Div, Justify, Text, UiContext, WidgetId};
use prism_math::{Color, PhysicalPx, Point};

/// 外观浮窗统一的 Action Tag 映射表（支持 `from_base(u32)` 一键分配）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppearanceActions {
    pub close_popover: u32,
    pub noop_card: u32,
    pub liuli_twilight: u32,
    pub liuli_ice: u32,
    pub liuli_sakura: u32,
    pub liuli_amber: u32,
    pub liuli_nordic: u32,
    pub solid_nordic_clean: u32,
    pub solid_ink_minimal: u32,
    pub solid_kyoto_paper: u32,
    pub tier_airy: u32,
    pub tier_balanced: u32,
    pub tier_frosted: u32,
    pub blur_dec: u32,
    pub blur_inc: u32,
    pub clear_wallpaper: u32,
    /// 快捷模糊值 tag 基准：实际 tag = `blur_preset_base + px`（覆盖 `12..=32`）
    pub blur_preset_base: u32,
    pub pick_wallpaper: u32,
}

/// 外观浮窗处理 `action_tag` 后返回的领域事件
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AppearanceEvent {
    ClosePopover,
    PresetChanged(StylePreset),
    TierChanged(GlassTier),
    BlurChanged(f32),
    WallpaperCleared,
    PickWallpaperRequested,
    ConsumedNoop,
}

impl AppearanceActions {
    /// 从给定起始基准号一次性派生全部不冲突 Action Tag（共占用 64 个连续编号）
    pub const fn from_base(base: u32) -> Self {
        Self {
            close_popover: base,
            noop_card: base + 1,
            liuli_twilight: base + 2,
            liuli_ice: base + 3,
            liuli_sakura: base + 4,
            liuli_amber: base + 5,
            liuli_nordic: base + 6,
            solid_nordic_clean: base + 7,
            solid_ink_minimal: base + 8,
            solid_kyoto_paper: base + 9,
            tier_airy: base + 10,
            tier_balanced: base + 11,
            tier_frosted: base + 12,
            blur_dec: base + 13,
            blur_inc: base + 14,
            clear_wallpaper: base + 15,
            blur_preset_base: base + 16,
            pick_wallpaper: base + 50,
        }
    }

    pub const fn liuli_tag(&self, pal: LiuliPalette) -> u32 {
        match pal {
            LiuliPalette::TwilightInk => self.liuli_twilight,
            LiuliPalette::IceSky => self.liuli_ice,
            LiuliPalette::SakuraDay => self.liuli_sakura,
            LiuliPalette::MorningAmber => self.liuli_amber,
            LiuliPalette::NordicFrost => self.liuli_nordic,
        }
    }

    pub const fn solid_tag(&self, preset: StylePreset) -> u32 {
        match preset {
            StylePreset::NordicClean => self.solid_nordic_clean,
            StylePreset::InkMinimal => self.solid_ink_minimal,
            StylePreset::KyotoPaper => self.solid_kyoto_paper,
            StylePreset::Liuli { palette, .. } => self.liuli_tag(palette),
        }
    }

    pub const fn tier_tag(&self, tier: GlassTier) -> u32 {
        match tier {
            GlassTier::Airy => self.tier_airy,
            GlassTier::Balanced => self.tier_balanced,
            GlassTier::Frosted => self.tier_frosted,
        }
    }

    /// 业务侧 1 行接入：将点击事件直接分派给 `ThemeEngine` 并返回语义事件
    pub fn handle_action(
        &self,
        action_tag: u32,
        engine: &mut ThemeEngine,
        origin: Option<Point<PhysicalPx>>,
    ) -> Option<AppearanceEvent> {
        if action_tag == self.close_popover {
            return Some(AppearanceEvent::ClosePopover);
        }
        if action_tag == self.noop_card {
            return Some(AppearanceEvent::ConsumedNoop);
        }
        for pal in LiuliPalette::ALL {
            if action_tag == self.liuli_tag(pal) {
                engine.set_liuli_palette(pal, origin);
                return Some(AppearanceEvent::PresetChanged(engine.preset()));
            }
        }
        for preset in StylePreset::all_solid_presets() {
            if action_tag == self.solid_tag(preset) {
                engine.switch_preset(preset, origin);
                return Some(AppearanceEvent::PresetChanged(preset));
            }
        }
        for tier in GlassTier::ALL {
            if action_tag == self.tier_tag(tier) {
                engine.set_tier(tier);
                return Some(AppearanceEvent::TierChanged(tier));
            }
        }
        if action_tag == self.blur_dec {
            engine.step_blur(-2.0);
            return Some(AppearanceEvent::BlurChanged(engine.effective_blur_px()));
        }
        if action_tag == self.blur_inc {
            engine.step_blur(2.0);
            return Some(AppearanceEvent::BlurChanged(engine.effective_blur_px()));
        }
        if action_tag == self.clear_wallpaper {
            engine.clear_custom_wallpaper();
            return Some(AppearanceEvent::WallpaperCleared);
        }
        if action_tag == self.pick_wallpaper {
            return Some(AppearanceEvent::PickWallpaperRequested);
        }
        if action_tag >= self.blur_preset_base {
            let px = action_tag - self.blur_preset_base;
            if BLUR_PRESETS_PX.contains(&px) {
                engine.set_blur(px as f32);
                return Some(AppearanceEvent::BlurChanged(engine.effective_blur_px()));
            }
        }
        None
    }
}

/// 构建全视口透明点击遮罩 + 右上锚定 `r=12, pad=14` 外观与材质弹出浮窗（挂载在 `PaintLayer::Overlay`）
pub fn appearance_popover(
    ctx: &UiContext,
    engine: &ThemeEngine,
    progress: f32,
    actions: &AppearanceActions,
) -> Div {
    let default_tier_pos = match engine.preset() {
        StylePreset::Liuli { tier, .. } => match tier {
            GlassTier::Airy => 0.0,
            GlassTier::Balanced => 1.0,
            GlassTier::Frosted => 2.0,
        },
        _ => 1.0,
    };
    appearance_popover_sliding(ctx, engine, progress, default_tier_pos, actions)
}

/// 支持通透档位滑动药丸进度 `tier_slide_pos` 的外观与材质弹出浮窗（引擎级零重排原子淡出缩放）
pub fn appearance_popover_sliding(
    ctx: &UiContext,
    engine: &ThemeEngine,
    progress: f32,
    tier_slide_pos: f32,
    actions: &AppearanceActions,
) -> Div {
    let theme = engine.theme();
    let m = &theme.metrics;
    let s = &theme.semantic;
    let surf = &theme.surface;
    let preset = engine.preset();
    let p = progress.clamp(0.0, 1.0);

    let badge = if preset.is_glass() {
        format!("琉璃 · r={:.0}px", engine.effective_blur_px())
    } else {
        "纯色 · 2 DC".to_string()
    };
    let header = row()
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .child(Text::new("外观与材质预设").size(12.0).semibold().color(s.text_primary))
        .child(Text::new(badge).size(11.0).mono().color(s.text_muted));

    // 分组 1：琉璃磨砂 5 色阶 + 3 档通透 + 模糊半径微调
    let active_liuli = match preset {
        StylePreset::Liuli { palette, tier } => Some((palette, tier)),
        _ => None,
    };
    let liuli_section = col()
        .gap(6.0)
        .child(Text::new("琉璃磨砂（3 DrawCalls）").size(11.0).color(s.text_muted))
        .child(
            row()
                .gap(6.0)
                .child(liuli_option(ctx, theme, LiuliPalette::IceSky, active_liuli, actions, true))
                .child(liuli_option(ctx, theme, LiuliPalette::SakuraDay, active_liuli, actions, true)),
        )
        .child(
            row()
                .gap(6.0)
                .child(liuli_option(ctx, theme, LiuliPalette::MorningAmber, active_liuli, actions, true))
                .child(liuli_option(ctx, theme, LiuliPalette::NordicFrost, active_liuli, actions, true)),
        )
        .child(liuli_option(ctx, theme, LiuliPalette::TwilightInk, active_liuli, actions, false));

    let active_tier = active_liuli.map(|(_, t)| t);
    let tier_items = [
        ("kit_pop_tier_airy", actions.tier_airy, GlassTier::Airy),
        ("kit_pop_tier_balanced", actions.tier_balanced, GlassTier::Balanced),
        ("kit_pop_tier_frosted", actions.tier_frosted, GlassTier::Frosted),
    ]
    .map(|(id, tag, tier)| TabItem {
        id: WidgetId::from_label(id),
        action_tag: tag,
        label: tier.label(),
        active: active_tier == Some(tier),
    });
    let tier_tabs = if active_tier.is_some() {
        segmented_tabs_sliding(ctx, theme, &tier_items, tier_slide_pos, Some(268.0))
    } else {
        segmented_tabs(ctx, theme, &tier_items)
    };
    let tier_section = col()
        .gap(6.0)
        .child(Text::new("通透与磨砂档位").size(11.0).color(s.text_muted))
        .child(tier_tabs);

    let blur_section = build_blur_section(ctx, engine, theme, actions);
    let wallpaper_section = build_wallpaper_section(ctx, engine, theme, actions);

    // 分组 2：纯色极简 3 套（北欧冷雾 / 墨夜极简 / 京都和纸）
    let mut solid_row = row().gap(6.0);
    for sp in StylePreset::all_solid_presets() {
        solid_row = solid_row.child(solid_option(ctx, theme, sp, preset == sp, actions));
    }
    let solid_section = col()
        .gap(6.0)
        .child(Text::new("纯色极简（2 DrawCalls）").size(11.0).color(s.text_muted))
        .child(solid_row);

    let top_pad = 52.0;

    let card = col()
        .width(296.0)
        .padding_all(14.0)
        .gap(11.0)
        .radius(m.radius_lg)
        .bg(s.popover_bg)
        .backdrop_glass(surf.popover_glass)
        .specular_rim(surf.popover_rim)
        .hover_sheen(surf.hover_sheen)
        .border(1.0, s.popover_border)
        .shadow(28.0, 12.0, s.popover_shadow)
        .opacity(p)
        .visual_offset(0.0, (1.0 - p) * -10.0)
        .visual_scale(0.96 + 0.04 * p)
        .immune_to_punch_hole(true)
        .on_click(WidgetId::from_label("kit_appearance_card"), actions.noop_card)
        .child(header)
        .child(liuli_section)
        .child(tier_section)
        .child(blur_section)
        .child(wallpaper_section)
        .child(divider(s.hairline, false))
        .child(solid_section);

    col()
        .width_full()
        .height_full()
        .padding_ltrb(0.0, top_pad, 16.0, 0.0)
        .justify(Justify::Start)
        .align(Align::End)
        .on_click(WidgetId::from_label("kit_appearance_backdrop"), actions.close_popover)
        .child(card)
}

fn liuli_option(
    ctx: &UiContext,
    theme: &DesignTheme,
    pal: LiuliPalette,
    active_liuli: Option<(LiuliPalette, GlassTier)>,
    actions: &AppearanceActions,
    half_width: bool,
) -> Div {
    let s = &theme.semantic;
    let wid = WidgetId::from_label(&format!("kit_pop_liuli_{}", pal.slug()));
    let active = active_liuli.map(|(p, _)| p) == Some(pal);
    let hov = ctx.is_hovered(wid);
    let (sw_top, sw_bot, sw_border) = pal.swatch_gradient();

    let mut btn = row()
        .height(theme.metrics.control_md)
        .padding_xy(10.0, 0.0)
        .gap(8.0)
        .radius(7.0)
        .align(Align::Center)
        .bg(if active {
            s.active_fill
        } else if hov {
            s.hover_fill
        } else {
            Color::TRANSPARENT
        })
        .on_click(wid, actions.liuli_tag(pal));
    if half_width {
        btn = btn.flex_grow(1.0).min_width(0.0);
    }

    let lbl = if active {
        Text::new(pal.popover_label()).size(12.0).semibold().color(s.text_primary)
    } else {
        Text::new(pal.popover_label())
            .size(12.0)
            .color(if hov { s.text_primary } else { s.text_secondary })
    };

    btn.child(swatch_dot(sw_top, sw_bot, sw_border)).child(lbl)
}

fn solid_option(
    ctx: &UiContext,
    theme: &DesignTheme,
    preset: StylePreset,
    active: bool,
    actions: &AppearanceActions,
) -> Div {
    let s = &theme.semantic;
    let wid = WidgetId::from_label(&format!("kit_pop_solid_{}", preset.slug()));
    let hov = ctx.is_hovered(wid);
    let (sw_top, sw_bot, sw_border) = preset.swatch_gradient();

    let lbl = if active {
        Text::new(preset.label()).size(11.5).semibold().color(s.text_primary)
    } else {
        Text::new(preset.label())
            .size(11.5)
            .color(if hov { s.text_primary } else { s.text_secondary })
    };

    row()
        .flex_grow(1.0)
        .min_width(0.0)
        .height(theme.metrics.control_md)
        .padding_xy(8.0, 0.0)
        .gap(6.0)
        .radius(7.0)
        .align(Align::Center)
        .justify(Justify::Center)
        .bg(if active {
            s.active_fill
        } else if hov {
            s.hover_fill
        } else {
            Color::TRANSPARENT
        })
        .on_click(wid, actions.solid_tag(preset))
        .child(swatch_dot(sw_top, sw_bot, sw_border))
        .child(lbl)
}

fn swatch_dot(top: Color, bottom: Color, border: Color) -> Div {
    Div::new()
        .width(12.0)
        .height(12.0)
        .flex_shrink(0.0)
        .radius(999.0)
        .bg_gradient(top, bottom)
        .border(1.0, border)
}

fn build_blur_section(
    ctx: &UiContext,
    engine: &ThemeEngine,
    theme: &DesignTheme,
    actions: &AppearanceActions,
) -> Div {
    let s = &theme.semantic;
    let blur = engine.effective_blur_px();
    let cur = blur.round() as u32;
    let ratio = if blur <= 0.0 {
        0.0
    } else {
        ((blur - MIN_BLUR_RADIUS_PX) / (MAX_BLUR_RADIUS_PX - MIN_BLUR_RADIUS_PX)).clamp(0.0, 1.0)
    };
    let fill_w = (ratio * 192.0).clamp(8.0, 192.0);

    let bar = row()
        .flex_grow(1.0)
        .height(6.0)
        .radius(999.0)
        .bg(s.tab_track_bg)
        .align(Align::Center)
        .child(Div::new().width(fill_w).height(6.0).radius(999.0).bg(s.accent));

    let stepper_row = row()
        .align(Align::Center)
        .gap(8.0)
        .child(blur_step_btn(ctx, theme, "kit_pop_blur_dec", actions.blur_dec, "−"))
        .child(bar)
        .child(blur_step_btn(ctx, theme, "kit_pop_blur_inc", actions.blur_inc, "+"));

    let mut presets_row = row().gap(4.0);
    for px in BLUR_PRESETS_PX {
        let wid = WidgetId::from_label(&format!("kit_pop_blur_{px}"));
        let active = engine.preset().is_glass() && cur == px;
        let hov = ctx.is_hovered(wid);
        presets_row = presets_row.child(
            row()
                .flex_grow(1.0)
                .height(theme.metrics.control_sm)
                .radius(theme.metrics.radius_sm)
                .center()
                .bg(if active {
                    s.active_fill
                } else if hov {
                    s.hover_fill
                } else {
                    Color::TRANSPARENT
                })
                .on_click(wid, actions.blur_preset_base + px)
                .child(
                    Text::new(format!("{px}"))
                        .size(11.0)
                        .mono()
                        .color(if active || hov { s.text_primary } else { s.text_muted }),
                ),
        );
    }

    let val_label = if engine.preset().is_glass() {
        format!("{cur}px")
    } else {
        "关闭".to_string()
    };

    col()
        .gap(7.0)
        .child(
            row()
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .child(Text::new("高斯模糊半径").size(11.0).color(s.text_muted))
                .child(Text::new(val_label).size(11.0).mono().color(s.text_muted)),
        )
        .child(stepper_row)
        .child(presets_row)
}

fn blur_step_btn(
    ctx: &UiContext,
    theme: &DesignTheme,
    id: &str,
    tag: u32,
    lbl: &str,
) -> Div {
    let s = &theme.semantic;
    let wid = WidgetId::from_label(id);
    let hov = ctx.is_hovered(wid);
    row()
        .width(theme.metrics.control_sm)
        .height(theme.metrics.control_sm)
        .flex_shrink(0.0)
        .radius(theme.metrics.radius_sm)
        .center()
        .bg(if hov { s.active_fill } else { s.hover_fill })
        .on_click(wid, tag)
        .child(Text::new(lbl).size(12.0).semibold().color(s.text_primary))
}

fn build_wallpaper_section(
    ctx: &UiContext,
    engine: &ThemeEngine,
    theme: &DesignTheme,
    actions: &AppearanceActions,
) -> Div {
    let s = &theme.semantic;
    let has_wp = engine.has_custom_wallpaper();
    let status = if has_wp {
        "背景壁纸：自定义壁纸"
    } else {
        "背景壁纸：默认三层山脊"
    };
    row()
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .gap(6.0)
        .child(
            row()
                .flex_grow(1.0)
                .min_width(0.0)
                .height(22.0)
                .align(Align::Center)
                .clip()
                .child(
                    Text::new(status)
                        .size(11.0)
                        .color(if has_wp { s.text_primary } else { s.text_muted })
                        .ellipsis(),
                ),
        )
        .child(
            row()
                .flex_shrink(0.0)
                .gap(4.0)
                .child(wp_mini_btn(ctx, theme, "kit_pop_wp_pick", actions.pick_wallpaper, "选择", true))
                .child(wp_mini_btn(ctx, theme, "kit_pop_wp_clear", actions.clear_wallpaper, "清除", has_wp)),
        )
}

fn wp_mini_btn(
    ctx: &UiContext,
    theme: &DesignTheme,
    id: &str,
    tag: u32,
    lbl: &str,
    enabled: bool,
) -> Div {
    let s = &theme.semantic;
    let wid = WidgetId::from_label(id);
    let hov = ctx.is_hovered(wid);
    let fg = if !enabled {
        s.text_muted
    } else if hov {
        s.text_primary
    } else {
        s.text_secondary
    };
    row()
        .height(24.0)
        .padding_xy(8.0, 0.0)
        .radius(theme.metrics.radius_sm)
        .center()
        .bg(if enabled && hov { s.active_fill } else { s.hover_fill })
        .on_click(wid, tag)
        .child(Text::new(lbl).size(11.0).color(fg))
}
