//! 开箱外观切换与实时光学调参弹出浮窗配方（「预设 | 参数精调」双页，严守 shadcn 同心圆角）

use crate::motion::ThemeEngine;
use crate::recipes::appearance_tuning::{
    build_blur_section, build_tuning_tab, build_wallpaper_section,
};
use crate::recipes::controls::{segmented_tabs_sliding, TabItem};
use crate::theme::{
    ContrastProfile, DesignTheme, GlassTier, LiquidPalette, LiuliPalette, StylePreset,
    VisualTuning, BLUR_PRESETS_PX, CONTRAST_RANGE, EDGE_REFRACTION_RANGE, MAX_BLUR_RADIUS_PX,
    MIN_BLUR_RADIUS_PX, PANEL_OPACITY_RANGE, SATURATION_RANGE, TEXT_CONTRAST_RANGE,
};
use prism_core::{col, divider, row, Align, Div, DragEvent, Justify, Text, UiContext, WidgetId};
use prism_math::{Color, PhysicalPx, Point};

/// 外观浮窗卡片宽度（`308px`，内宽 `308 - 28 = 280px`）
const POPOVER_CARD_WIDTH: f32 = 308.0;
const POPOVER_INNER_WIDTH: f32 = 280.0;

/// 外观弹出浮窗页签（预设选择 / 实时参数精调）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AppearanceTab {
    #[default]
    Presets,
    Tuning,
}

impl AppearanceTab {
    #[inline]
    pub const fn index(self) -> usize {
        match self { Self::Presets => 0, Self::Tuning => 1 }
    }
}

/// 外观浮窗统一的 Action Tag 映射表（支持 `from_base(u32)` 一键分配，连续占用 96 个编号）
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
    pub tab_presets: u32,
    pub tab_tuning: u32,
    pub contrast_dec: u32,
    pub contrast_inc: u32,
    pub sat_dec: u32,
    pub sat_inc: u32,
    pub opacity_dec: u32,
    pub opacity_inc: u32,
    pub text_dec: u32,
    pub text_inc: u32,
    pub refract_dec: u32,
    pub refract_inc: u32,
    pub reset_tuning: u32,
    pub copy_tuning: u32,
    pub profile_soft: u32,
    pub profile_medium: u32,
    pub profile_high: u32,
    pub contrast_drag: u32,
    pub sat_drag: u32,
    pub opacity_drag: u32,
    pub text_drag: u32,
    pub refract_drag: u32,
    pub blur_drag: u32,
    pub liquid_aurora: u32,
    pub liquid_daylight: u32,
    pub liquid_slate: u32,
    pub liquid_gallery: u32,
}

/// 外观浮窗处理 `action_tag` 后返回的领域事件
#[derive(Debug, Clone, PartialEq)]
pub enum AppearanceEvent {
    ClosePopover,
    PresetChanged(StylePreset),
    TierChanged(GlassTier),
    BlurChanged(f32),
    WallpaperCleared,
    PickWallpaperRequested,
    TabChanged(AppearanceTab),
    TuningChanged(VisualTuning),
    CopyTuningRequested(String),
    ConsumedNoop,
}

impl AppearanceActions {
    /// 从给定起始基准号一次性派生全部不冲突 Action Tag（共预留 96 个连续编号）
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
            tab_presets: base + 51,
            tab_tuning: base + 52,
            contrast_dec: base + 53,
            contrast_inc: base + 54,
            sat_dec: base + 55,
            sat_inc: base + 56,
            opacity_dec: base + 57,
            opacity_inc: base + 58,
            text_dec: base + 59,
            text_inc: base + 60,
            refract_dec: base + 61,
            refract_inc: base + 62,
            reset_tuning: base + 63,
            copy_tuning: base + 64,
            profile_soft: base + 65,
            profile_medium: base + 66,
            profile_high: base + 67,
            contrast_drag: base + 68,
            sat_drag: base + 69,
            opacity_drag: base + 70,
            text_drag: base + 71,
            refract_drag: base + 72,
            blur_drag: base + 73,
            liquid_aurora: base + 74,
            liquid_daylight: base + 75,
            liquid_slate: base + 76,
            liquid_gallery: base + 77,
        }
    }

    pub const fn liquid_tag(&self, pal: LiquidPalette) -> u32 {
        match pal {
            LiquidPalette::Aurora => self.liquid_aurora,
            LiquidPalette::Daylight => self.liquid_daylight,
            LiquidPalette::ObsidianSlate => self.liquid_slate,
            LiquidPalette::GalleryWhite => self.liquid_gallery,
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
            StylePreset::LiquidCrystal { palette } => self.liquid_tag(palette),
            StylePreset::NordicClean => self.solid_nordic_clean,
            StylePreset::InkMinimal => self.solid_ink_minimal,
            StylePreset::KyotoPaper => self.solid_kyoto_paper,
            StylePreset::Liuli { palette, .. } => self.liuli_tag(palette),
        }
    }

    pub const fn tier_tag(&self, tier: GlassTier) -> u32 {
        match tier { GlassTier::Airy => self.tier_airy, GlassTier::Balanced => self.tier_balanced, GlassTier::Frosted => self.tier_frosted }
    }

    pub const fn profile_tag(&self, profile: ContrastProfile) -> u32 {
        match profile { ContrastProfile::Soft => self.profile_soft, ContrastProfile::Medium => self.profile_medium, ContrastProfile::High => self.profile_high }
    }

    /// 业务侧 1 行接入：将点击事件直接分派给 `ThemeEngine` 并返回语义事件
    pub fn handle_action(
        &self,
        tag: u32,
        engine: &mut ThemeEngine,
        origin: Option<Point<PhysicalPx>>,
    ) -> Option<AppearanceEvent> {
        if tag == self.close_popover { return Some(AppearanceEvent::ClosePopover); }
        if tag == self.noop_card { return Some(AppearanceEvent::ConsumedNoop); }
        if tag == self.tab_presets { return Some(AppearanceEvent::TabChanged(AppearanceTab::Presets)); }
        if tag == self.tab_tuning { return Some(AppearanceEvent::TabChanged(AppearanceTab::Tuning)); }
        for pal in LiquidPalette::ALL {
            if tag == self.liquid_tag(pal) {
                let next = StylePreset::LiquidCrystal { palette: pal };
                engine.switch_preset(next, origin);
                return Some(AppearanceEvent::PresetChanged(next));
            }
        }
        for pal in LiuliPalette::ALL {
            if tag == self.liuli_tag(pal) {
                engine.set_liuli_palette(pal, origin);
                return Some(AppearanceEvent::PresetChanged(engine.preset()));
            }
        }
        for preset in StylePreset::all_solid_presets() {
            if tag == self.solid_tag(preset) {
                engine.switch_preset(preset, origin);
                return Some(AppearanceEvent::PresetChanged(preset));
            }
        }
        for tier in GlassTier::ALL {
            if tag == self.tier_tag(tier) {
                engine.set_tier(tier);
                return Some(AppearanceEvent::TierChanged(tier));
            }
        }
        if tag == self.blur_dec { engine.step_blur(-2.0); return Some(AppearanceEvent::BlurChanged(engine.effective_blur_px())); }
        if tag == self.blur_inc { engine.step_blur(2.0); return Some(AppearanceEvent::BlurChanged(engine.effective_blur_px())); }
        if tag == self.clear_wallpaper { engine.clear_custom_wallpaper(); return Some(AppearanceEvent::WallpaperCleared); }
        if tag == self.pick_wallpaper { return Some(AppearanceEvent::PickWallpaperRequested); }
        if tag == self.contrast_dec { engine.step_contrast(-0.05); return Some(AppearanceEvent::TuningChanged(engine.tuning())); }
        if tag == self.contrast_inc { engine.step_contrast(0.05); return Some(AppearanceEvent::TuningChanged(engine.tuning())); }
        if tag == self.sat_dec { engine.step_saturation(-0.06); return Some(AppearanceEvent::TuningChanged(engine.tuning())); }
        if tag == self.sat_inc { engine.step_saturation(0.06); return Some(AppearanceEvent::TuningChanged(engine.tuning())); }
        if tag == self.opacity_dec { engine.step_panel_opacity(-0.06); return Some(AppearanceEvent::TuningChanged(engine.tuning())); }
        if tag == self.opacity_inc { engine.step_panel_opacity(0.06); return Some(AppearanceEvent::TuningChanged(engine.tuning())); }
        if tag == self.text_dec { engine.step_text_contrast(-0.05); return Some(AppearanceEvent::TuningChanged(engine.tuning())); }
        if tag == self.text_inc { engine.step_text_contrast(0.05); return Some(AppearanceEvent::TuningChanged(engine.tuning())); }
        if tag == self.refract_dec { engine.step_edge_refraction(-0.10); return Some(AppearanceEvent::TuningChanged(engine.tuning())); }
        if tag == self.refract_inc { engine.step_edge_refraction(0.10); return Some(AppearanceEvent::TuningChanged(engine.tuning())); }
        if tag == self.reset_tuning { engine.reset_tuning(); return Some(AppearanceEvent::TuningChanged(engine.tuning())); }
        if tag == self.copy_tuning { return Some(AppearanceEvent::CopyTuningRequested(engine.tuning_copy_text())); }
        for profile in ContrastProfile::ALL {
            if tag == self.profile_tag(profile) {
                engine.set_contrast_profile(profile);
                return Some(AppearanceEvent::TuningChanged(engine.tuning()));
            }
        }
        if tag >= self.blur_preset_base && tag < self.pick_wallpaper {
            let px = tag - self.blur_preset_base;
            if BLUR_PRESETS_PX.contains(&px) {
                engine.set_blur(px as f32);
                return Some(AppearanceEvent::BlurChanged(engine.effective_blur_px()));
            }
        }
        None
    }

    /// 业务侧 1 行接入：将滑轨连续拖拽事件直接归一化并写入 `ThemeEngine`
    pub fn handle_drag(
        &self,
        drag: &DragEvent,
        engine: &mut ThemeEngine,
    ) -> Option<AppearanceEvent> {
        let width = drag.target_rect.width.0.max(1.0);
        let ratio = ((drag.position.x.0 - drag.target_rect.x.0) / width).clamp(0.0, 1.0);
        let lerp_round2 = |range: (f32, f32)| -> f32 {
            let v = range.0 + ratio * (range.1 - range.0);
            ((v * 100.0).round() / 100.0).clamp(range.0, range.1)
        };

        let mut tuning = engine.tuning();
        if drag.drag_tag == self.contrast_drag {
            tuning.contrast = lerp_round2(CONTRAST_RANGE);
            engine.set_tuning(tuning);
            return Some(AppearanceEvent::TuningChanged(engine.tuning()));
        }
        if drag.drag_tag == self.sat_drag {
            tuning.saturation = lerp_round2(SATURATION_RANGE);
            engine.set_tuning(tuning);
            return Some(AppearanceEvent::TuningChanged(engine.tuning()));
        }
        if drag.drag_tag == self.opacity_drag {
            tuning.panel_opacity = lerp_round2(PANEL_OPACITY_RANGE);
            engine.set_tuning(tuning);
            return Some(AppearanceEvent::TuningChanged(engine.tuning()));
        }
        if drag.drag_tag == self.text_drag {
            tuning.text_contrast = lerp_round2(TEXT_CONTRAST_RANGE);
            engine.set_tuning(tuning);
            return Some(AppearanceEvent::TuningChanged(engine.tuning()));
        }
        if drag.drag_tag == self.refract_drag {
            tuning.edge_refraction = lerp_round2(EDGE_REFRACTION_RANGE);
            engine.set_tuning(tuning);
            return Some(AppearanceEvent::TuningChanged(engine.tuning()));
        }
        if drag.drag_tag == self.blur_drag {
            let blur = (MIN_BLUR_RADIUS_PX + ratio * (MAX_BLUR_RADIUS_PX - MIN_BLUR_RADIUS_PX))
                .round()
                .clamp(MIN_BLUR_RADIUS_PX, MAX_BLUR_RADIUS_PX);
            engine.set_blur(blur);
            return Some(AppearanceEvent::BlurChanged(engine.effective_blur_px()));
        }
        None
    }
}

/// 构建全视口透明点击遮罩 + 右上锚定外观与调参弹出浮窗（默认停留在「预设」页）
pub fn appearance_popover(
    ctx: &UiContext, engine: &ThemeEngine, progress: f32, actions: &AppearanceActions,
) -> Div {
    let default_tier_pos = match engine.preset() {
        StylePreset::Liuli { tier: GlassTier::Airy, .. } => 0.0,
        StylePreset::Liuli { tier: GlassTier::Frosted, .. } => 2.0,
        _ => 1.0,
    };
    appearance_popover_sliding(ctx, engine, progress, default_tier_pos, actions)
}

/// 支持通透档位滑动药丸进度 `tier_slide_pos` 的外观浮窗（默认停留在「预设」页）
pub fn appearance_popover_sliding(
    ctx: &UiContext, engine: &ThemeEngine, progress: f32, tier_slide_pos: f32, actions: &AppearanceActions,
) -> Div {
    appearance_popover_tabbed(ctx, engine, progress, AppearanceTab::Presets, 0.0, tier_slide_pos, actions)
}

/// 完整双页外观与实时光学调参浮窗（「预设 | 参数精调」，支持零重排滑动 Tab 药丸）
pub fn appearance_popover_tabbed(
    ctx: &UiContext,
    engine: &ThemeEngine,
    progress: f32,
    active_tab: AppearanceTab,
    tab_slide_pos: f32,
    tier_slide_pos: f32,
    actions: &AppearanceActions,
) -> Div {
    let theme = engine.theme();
    let m = &theme.metrics;
    let s = &theme.semantic;
    let surf = &theme.surface;
    let preset = engine.preset();
    let p = progress.clamp(0.0, 1.0);

    // 浮窗位于 Overlay 层：内部控件关闭 liquid_lens，避免触发跨层 live_cap 把浮窗背后被遮挡的 Base UI 文字透穿上来
    let mut pop_theme = theme.clone();
    pop_theme.surface.liquid_lens = 0.0;

    let badge = if active_tab == AppearanceTab::Tuning {
        format!("对比 {:.2} · 饱和 {:.2}", engine.tuning().contrast, engine.tuning().saturation)
    } else if preset.is_liquid_crystal() {
        format!("光追 · r={:.0}px", engine.effective_blur_px())
    } else if preset.is_glass() {
        format!("琉璃 · r={:.0}px", engine.effective_blur_px())
    } else {
        "纯色模式".to_string()
    };
    let header = row()
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .child(Text::new("外观与光学调参").size(13.0).semibold().color(s.text_primary))
        .child(Text::new(badge).size(11.0).mono().color(s.text_muted));

    let mode_tabs = segmented_tabs_sliding(
        ctx,
        &pop_theme,
        &[
            TabItem {
                id: WidgetId::from_label("kit_pop_tab_presets"),
                action_tag: actions.tab_presets,
                label: "预设",
                active: active_tab == AppearanceTab::Presets,
            },
            TabItem {
                id: WidgetId::from_label("kit_pop_tab_tuning"),
                action_tag: actions.tab_tuning,
                label: "参数精调",
                active: active_tab == AppearanceTab::Tuning,
            },
        ],
        tab_slide_pos,
        Some(POPOVER_INNER_WIDTH),
    );

    let body = match active_tab {
        AppearanceTab::Presets => build_presets_body(ctx, engine, &pop_theme, tier_slide_pos, actions),
        AppearanceTab::Tuning => build_tuning_tab(ctx, engine, &pop_theme, actions),
    };

    let card = col()
        .width(POPOVER_CARD_WIDTH)
        .padding_all(14.0)
        .gap(9.0)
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
        .child(mode_tabs)
        .child(body);

    col()
        .width_full()
        .height_full()
        .padding_ltrb(0.0, 52.0, 16.0, 0.0)
        .justify(Justify::Start)
        .align(Align::End)
        .on_click(WidgetId::from_label("kit_appearance_backdrop"), actions.close_popover)
        .child(card)
}

fn build_presets_body(
    ctx: &UiContext,
    engine: &ThemeEngine,
    theme: &DesignTheme,
    tier_slide_pos: f32,
    actions: &AppearanceActions,
) -> Div {
    let s = &theme.semantic;
    let preset = engine.preset();
    let active_liquid = match preset {
        StylePreset::LiquidCrystal { palette } => Some(palette),
        _ => None,
    };
    let active_liuli = match preset {
        StylePreset::Liuli { palette, tier } => Some((palette, tier)),
        _ => None,
    };

    let liquid_section = col()
        .gap(5.0)
        .child(Text::new("液态光追（3D 折射 · 2.5D 曲面）").size(11.0).color(s.text_muted))
        .child(
            row()
                .gap(6.0)
                .child(liquid_option(ctx, theme, LiquidPalette::Aurora, active_liquid, actions))
                .child(liquid_option(ctx, theme, LiquidPalette::Daylight, active_liquid, actions)),
        )
        .child(
            row()
                .gap(6.0)
                .child(liquid_option(ctx, theme, LiquidPalette::ObsidianSlate, active_liquid, actions))
                .child(liquid_option(ctx, theme, LiquidPalette::GalleryWhite, active_liquid, actions)),
        );

    let liuli_section = col()
        .gap(5.0)
        .child(Text::new("琉璃磨砂").size(11.0).color(s.text_muted))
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

    let mut solid_row = row().gap(6.0);
    for sp in StylePreset::all_solid_presets() {
        solid_row = solid_row.child(solid_option(ctx, theme, sp, preset == sp, actions));
    }
    let solid_section = col()
        .gap(5.0)
        .child(Text::new("纯色极简").size(11.0).color(s.text_muted))
        .child(solid_row);

    let mut col_body = col().gap(9.0).child(liquid_section).child(liuli_section);
    if let Some((_, active_tier)) = active_liuli {
        let tier_items = [
            ("kit_pop_tier_airy", actions.tier_airy, GlassTier::Airy),
            ("kit_pop_tier_balanced", actions.tier_balanced, GlassTier::Balanced),
            ("kit_pop_tier_frosted", actions.tier_frosted, GlassTier::Frosted),
        ]
        .map(|(id, tag, tier)| TabItem {
            id: WidgetId::from_label(id),
            action_tag: tag,
            label: tier.label(),
            active: active_tier == tier,
        });
        let tier_tabs = segmented_tabs_sliding(ctx, theme, &tier_items, tier_slide_pos, Some(POPOVER_INNER_WIDTH));
        let tier_section = col()
            .gap(5.0)
            .child(Text::new("通透与磨砂档位").size(11.0).color(s.text_muted))
            .child(tier_tabs);

        col_body = col_body
            .child(tier_section)
            .child(build_blur_section(ctx, engine, theme, actions))
            .child(build_wallpaper_section(ctx, engine, theme, actions));
    } else if active_liquid.is_some() {
        col_body = col_body
            .child(build_blur_section(ctx, engine, theme, actions))
            .child(build_wallpaper_section(ctx, engine, theme, actions));
    }

    col_body
        .child(divider(s.hairline, false))
        .child(solid_section)
}

fn liquid_option(
    ctx: &UiContext,
    theme: &DesignTheme,
    pal: LiquidPalette,
    active_liquid: Option<LiquidPalette>,
    actions: &AppearanceActions,
) -> Div {
    let s = &theme.semantic;
    let wid = WidgetId::from_label(&format!("kit_pop_{}", pal.slug()));
    let active = active_liquid == Some(pal);
    let hov = ctx.is_hovered(wid);
    let (t, b, bd) = pal.swatch_gradient();
    let lbl = if active {
        Text::new(pal.label()).size(12.0).semibold().color(s.text_primary)
    } else {
        Text::new(pal.label()).size(12.0).color(if hov { s.text_primary } else { s.text_secondary })
    };
    let mut btn = row()
        .flex_grow(1.0)
        .min_width(0.0)
        .height(theme.metrics.control_md)
        .padding_xy(10.0, 0.0)
        .gap(8.0)
        .radius(if active { 999.0 } else { 7.0 })
        .align(Align::Center)
        .bg(if active { s.active_fill } else if hov { s.hover_fill } else { Color::TRANSPARENT })
        .on_click(wid, actions.liquid_tag(pal))
        .child(swatch_dot(t, b, bd))
        .child(lbl);
    if active {
        btn = btn.border(1.0, s.accent_border);
    }
    btn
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
    let (t, b, bd) = pal.swatch_gradient();
    let mut btn = row()
        .height(theme.metrics.control_md)
        .padding_xy(10.0, 0.0)
        .gap(8.0)
        .radius(7.0)
        .align(Align::Center)
        .bg(if active { s.active_fill } else if hov { s.hover_fill } else { Color::TRANSPARENT })
        .on_click(wid, actions.liuli_tag(pal));
    if half_width { btn = btn.flex_grow(1.0).min_width(0.0); }
    let lbl = if active {
        Text::new(pal.popover_label()).size(12.0).semibold().color(s.text_primary)
    } else {
        Text::new(pal.popover_label()).size(12.0).color(if hov { s.text_primary } else { s.text_secondary })
    };
    btn.child(swatch_dot(t, b, bd)).child(lbl)
}

fn solid_option(ctx: &UiContext, theme: &DesignTheme, preset: StylePreset, active: bool, actions: &AppearanceActions) -> Div {
    let s = &theme.semantic;
    let wid = WidgetId::from_label(&format!("kit_pop_solid_{}", preset.slug()));
    let hov = ctx.is_hovered(wid);
    let (t, b, bd) = preset.swatch_gradient();
    let lbl = if active {
        Text::new(preset.label()).size(11.5).semibold().color(s.text_primary)
    } else {
        Text::new(preset.label()).size(11.5).color(if hov { s.text_primary } else { s.text_secondary })
    };
    row()
        .flex_grow(1.0).min_width(0.0).height(theme.metrics.control_md).padding_xy(8.0, 0.0)
        .gap(6.0).radius(7.0).align(Align::Center).justify(Justify::Center)
        .bg(if active { s.active_fill } else if hov { s.hover_fill } else { Color::TRANSPARENT })
        .on_click(wid, actions.solid_tag(preset))
        .child(swatch_dot(t, b, bd))
        .child(lbl)
}

fn swatch_dot(top: Color, bottom: Color, border: Color) -> Div {
    Div::new().width(12.0).height(12.0).flex_shrink(0.0).radius(999.0).bg_gradient(top, bottom).border(1.0, border)
}
