//! 展台顶部无边框自定义标题栏：品牌徽标、四风格切换胶囊与标准窗口控制三键（最小化 / 最大化 / 关闭）

use crate::{
    ShowcaseMode, StyleShowcaseApp, ACT_MODE_AURORA, ACT_MODE_BENTO, ACT_MODE_FERRO, ACT_MODE_XUAN,
    ACT_WIN_CLOSE, ACT_WIN_MAX, ACT_WIN_MIN, ID_MODE_AURORA, ID_MODE_BENTO, ID_MODE_FERRO,
    ID_MODE_XUAN, ID_WIN_CLOSE, ID_WIN_MAX, ID_WIN_MIN,
};
use prism_core::{
    col, row, Align, Div, Element, ImageSvg, Justify, Text, UiContext, WidgetFxMode, WidgetId,
};
use prism_kit::{kit_icon, AuroraMood, KitIcon};
use prism_math::Color;

#[derive(Clone, Copy, PartialEq, Eq)]
enum WinBtnKind {
    Min,
    Max,
    Close,
}

pub fn build_header(app: &StyleShowcaseApp, ctx: &UiContext) -> Div {
    let (is_xuan, is_ferro, is_aurora) = (
        app.mode == ShowcaseMode::Xuan,
        app.mode == ShowcaseMode::Ferro,
        app.mode == ShowcaseMode::Aurora,
    );
    let is_light = is_xuan || (app.mode == ShowcaseMode::Bento && app.bento_is_light);
    let (title_col, sub_col) = if is_xuan {
        (Color::from_rgba8(28, 27, 24, 255), Color::from_rgba8(108, 100, 88, 235))
    } else if is_light {
        (Color::from_rgba8(15, 23, 42, 255), Color::from_rgba8(100, 116, 139, 255))
    } else {
        (Color::WHITE, Color::from_rgba8(202, 214, 238, 215))
    };
    let (logo_top, logo_bot, subtitle) = match app.mode {
        ShowcaseMode::Aurora => (
            app.aurora_mood.swatches()[0],
            app.aurora_mood.swatches()[1],
            "3D 体积电离层极光 · MHD 音频频谱共振与 15k 太阳风绕卡",
        ),
        ShowcaseMode::Xuan => (
            Color::from_rgba8(182, 46, 36, 255),
            Color::from_rgba8(146, 32, 24, 255),
            "宣纸水墨特效库 · 手工纸纤维毛细晕染与干湿沉淀",
        ),
        ShowcaseMode::Ferro => (
            Color::from_rgba8(96, 118, 148, 255),
            Color::from_rgba8(32, 40, 56, 255),
            "液态磁流体特效库 · 3D 磁尖刺与液态铬银水银拉桥",
        ),
        ShowcaseMode::Bento => (
            Color::from_rgba8(37, 99, 235, 255),
            Color::from_rgba8(29, 78, 216, 255),
            "便当盒通用库 · 黑白强反差与清晰数据分区",
        ),
    };

    let left = row()
        .align(Align::Center)
        .gap(12.0)
        .child(
            row()
                .width(36.0)
                .height(36.0)
                .align(Align::Center)
                .justify(Justify::Center)
                .radius(12.0)
                .bg_gradient(logo_top, logo_bot)
                .shadow(14.0, 4.0, logo_top.with_alpha(0.32))
                .child(kit_icon(KitIcon::Layers, 18.0, Color::WHITE)),
        )
        .child(
            col()
                .gap(2.0)
                .child(Text::new("Prism 界面风格展台").size(16.0).semibold().color(title_col))
                .child(Text::new(subtitle).size(12.0).color(sub_col)),
        );

    let (track_bg, track_border) = if is_xuan {
        (Color::from_rgba8(242, 236, 223, 215), Color::from_rgba8(44, 41, 36, 36))
    } else if is_light {
        (Color::from_rgba8(226, 232, 240, 220), Color::from_rgba8(15, 23, 42, 18))
    } else if is_ferro {
        (Color::from_rgba8(24, 29, 40, 225), Color::from_rgba8(190, 210, 236, 40))
    } else {
        (Color::from_rgba8(255, 255, 255, 24), Color::from_rgba8(255, 255, 255, 48))
    };

    let tabs = [
        (ID_MODE_BENTO, ACT_MODE_BENTO, "便当盒", KitIcon::Layout, ShowcaseMode::Bento),
        (ID_MODE_AURORA, ACT_MODE_AURORA, "极光流彩", KitIcon::Sparkles, ShowcaseMode::Aurora),
        (ID_MODE_XUAN, ACT_MODE_XUAN, "宣纸水墨", KitIcon::File, ShowcaseMode::Xuan),
        (ID_MODE_FERRO, ACT_MODE_FERRO, "液态磁流体", KitIcon::Activity, ShowcaseMode::Ferro),
    ];
    let mut switcher = row()
        .align(Align::Center)
        .gap(4.0)
        .padding_xy(4.0, 4.0)
        .radius(999.0)
        .bg(track_bg)
        .border(1.0, track_border)
        .backdrop_glass(if is_aurora { 0.72 } else { 0.0 })
        .specular_rim(if is_aurora { 0.48 } else { 0.0 });
    for (id, act, lbl, icon, m) in tabs {
        switcher = switcher.child(mode_tab_btn(
            id,
            act,
            lbl,
            icon,
            app.mode == m,
            app.mode,
            is_light,
            app.aurora_mood,
        ));
    }

    let win_controls = row()
        .align(Align::Center)
        .gap(2.0)
        .padding_xy(4.0, 4.0)
        .radius(999.0)
        .bg(track_bg)
        .border(1.0, track_border)
        .backdrop_glass(if is_aurora { 0.72 } else { 0.0 })
        .specular_rim(if is_aurora { 0.48 } else { 0.0 })
        .child(window_ctrl_btn(ctx, ID_WIN_MIN, ACT_WIN_MIN, WinBtnKind::Min, app.mode, is_light))
        .child(window_ctrl_btn(ctx, ID_WIN_MAX, ACT_WIN_MAX, WinBtnKind::Max, app.mode, is_light))
        .child(window_ctrl_btn(
            ctx,
            ID_WIN_CLOSE,
            ACT_WIN_CLOSE,
            WinBtnKind::Close,
            app.mode,
            is_light,
        ));

    let right = row()
        .align(Align::Center)
        .gap(10.0)
        .child(switcher)
        .child(win_controls);

    row()
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .height(46.0)
        .child(left)
        .child(right)
}

const SVG_WIN_MIN: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><line x1="6" y1="12" x2="18" y2="12"/></svg>"#;
const SVG_WIN_MAX: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="6" y="6" width="12" height="12" rx="2.5"/></svg>"#;
const SVG_WIN_CLOSE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><line x1="6.5" y1="6.5" x2="17.5" y2="17.5"/><line x1="17.5" y1="6.5" x2="6.5" y2="17.5"/></svg>"#;

fn win_btn_glyph(kind: WinBtnKind, fg: Color) -> Element {
    let svg = match kind {
        WinBtnKind::Min => SVG_WIN_MIN,
        WinBtnKind::Max => SVG_WIN_MAX,
        WinBtnKind::Close => SVG_WIN_CLOSE,
    };
    ImageSvg::svg_tinted(svg, 14.0, fg).into()
}

fn window_ctrl_btn(
    ctx: &UiContext,
    id: WidgetId,
    action_tag: u32,
    kind: WinBtnKind,
    mode: ShowcaseMode,
    is_light: bool,
) -> Div {
    let hovered = ctx.is_hovered(id);
    let pressed = ctx.is_captured(id);
    let is_xuan = mode == ShowcaseMode::Xuan;
    let is_close = kind == WinBtnKind::Close;

    let (bg, fg, shadow_blur, shadow_col) = if is_close && (hovered || pressed) {
        (
            if pressed {
                Color::from_rgba8(190, 18, 60, 245)
            } else {
                Color::from_rgba8(239, 68, 68, 225)
            },
            Color::WHITE,
            10.0,
            Color::from_rgba8(239, 68, 68, 125),
        )
    } else if hovered || pressed {
        if is_xuan {
            (
                Color::from_rgba8(44, 41, 36, if pressed { 44 } else { 24 }),
                Color::from_rgba8(28, 27, 24, 255),
                0.0,
                Color::TRANSPARENT,
            )
        } else if is_light {
            (
                Color::from_rgba8(15, 23, 42, if pressed { 28 } else { 16 }),
                Color::from_rgba8(15, 23, 42, 255),
                0.0,
                Color::TRANSPARENT,
            )
        } else {
            (
                Color::from_rgba8(255, 255, 255, if pressed { 52 } else { 32 }),
                Color::WHITE,
                0.0,
                Color::TRANSPARENT,
            )
        }
    } else if is_xuan {
        (Color::TRANSPARENT, Color::from_rgba8(78, 72, 62, 225), 0.0, Color::TRANSPARENT)
    } else if is_light {
        (Color::TRANSPARENT, Color::from_rgba8(71, 85, 105, 225), 0.0, Color::TRANSPARENT)
    } else {
        (Color::TRANSPARENT, Color::from_rgba8(224, 234, 252, 205), 0.0, Color::TRANSPARENT)
    };

    row()
        .width(31.0)
        .height(31.0)
        .align(Align::Center)
        .justify(Justify::Center)
        .radius(999.0)
        .bg(bg)
        .shadow(shadow_blur, 0.0, shadow_col)
        .visual_scale(if pressed { 0.92 } else { 1.0 })
        .on_click(id, action_tag)
        .caption_interactive()
        .child(win_btn_glyph(kind, fg))
}

#[allow(clippy::too_many_arguments)]
fn mode_tab_btn(
    id: WidgetId,
    action_tag: u32,
    label: &str,
    icon: KitIcon,
    active: bool,
    cur_mode: ShowcaseMode,
    is_light: bool,
    mood: AuroraMood,
) -> Div {
    let [c0, c1, _] = mood.swatches();
    let (bg_top, bg_bot, fg) = if active {
        match cur_mode {
            ShowcaseMode::Xuan => (
                Color::from_rgba8(34, 33, 30, 255),
                Color::from_rgba8(22, 21, 19, 255),
                Color::from_rgba8(250, 246, 238, 255),
            ),
            ShowcaseMode::Ferro => (
                Color::from_rgba8(82, 106, 138, 255),
                Color::from_rgba8(44, 58, 82, 255),
                Color::from_rgba8(242, 248, 255, 255),
            ),
            ShowcaseMode::Bento if is_light => (
                Color::WHITE,
                Color::from_rgba8(248, 250, 252, 255),
                Color::from_rgba8(15, 23, 42, 255),
            ),
            _ => (c0.with_alpha(0.92), c1.with_alpha(0.90), Color::WHITE),
        }
    } else if cur_mode == ShowcaseMode::Xuan {
        (Color::TRANSPARENT, Color::TRANSPARENT, Color::from_rgba8(78, 72, 62, 245))
    } else if is_light {
        (Color::TRANSPARENT, Color::TRANSPARENT, Color::from_rgba8(71, 85, 105, 255))
    } else {
        (Color::TRANSPARENT, Color::TRANSPARENT, Color::from_rgba8(212, 222, 242, 225))
    };
    let fx = match cur_mode {
        ShowcaseMode::Ferro if active => WidgetFxMode::Ferrofluid(0.88),
        ShowcaseMode::Aurora if active => WidgetFxMode::AuroraBeam(0.88),
        ShowcaseMode::Xuan if active => WidgetFxMode::XuanInk(0.85),
        _ => WidgetFxMode::None,
    };
    let sh_col = if active {
        Color::from_rgba8(15, 23, 42, if is_light { 28 } else { 64 })
    } else {
        Color::TRANSPARENT
    };

    row()
        .align(Align::Center)
        .gap(6.0)
        .padding_xy(13.0, 7.0)
        .radius(999.0)
        .bg_gradient(bg_top, bg_bot)
        .widget_fx(fx)
        .shadow(
            if active { 10.0 } else { 0.0 },
            if active { 3.0 } else { 0.0 },
            sh_col,
        )
        .on_click(id, action_tag)
        .caption_interactive()
        .child(kit_icon(icon, 13.5, fg))
        .child(Text::new(label).size(12.5).semibold().color(fg))
}
