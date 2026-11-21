//! 极光流彩（Aurora Curtain）实时 GPU 氛围与交互展示页 —— 冰岛极夜音乐 & 专注桌面

use crate::{
    StyleShowcaseApp, ACT_AURORA_SOLAR_SW, ACT_AURORA_SPATIAL_SW, ACT_FLOW_TOGGLE,
    ACT_FOCUS_RESET, ACT_FOCUS_TOGGLE, ACT_LIKE_TOGGLE, ACT_MOOD_BASE, ACT_NEXT_TRACK,
    ACT_PLAY_TOGGLE, ACT_PREV_TRACK, DRAG_AURORA_KP, DRAG_WAVE_PROGRESS,
    ID_AURORA_KP_SLIDER, ID_AURORA_SOLAR_SW, ID_AURORA_SPATIAL_SW, ID_FLOW_TOGGLE,
    ID_FOCUS_RESET, ID_FOCUS_TOGGLE, ID_LIKE_TOGGLE, ID_MOOD_BASE, ID_NEXT_TRACK, ID_PLAY_TOGGLE,
    ID_PREV_TRACK, ID_WAVE_PROGRESS,
};
use prism_core::{col, row, Align, Div, Justify, ShaderCanvas, Text, UiContext};
use prism_kit::{
    aurora_beam_card, aurora_geomagnetic_slider, aurora_icon_circle, aurora_mood_switcher,
    aurora_pill_button, aurora_plasma_readout, aurora_reconnection_switch, aurora_wave_progress,
    kit_icon, AuroraMood, AuroraWaveProps, KitIcon,
};
use prism_math::{Color, LogicalPx, Point, Rect};

struct TrackInfo {
    title: &'static str,
    artist: &'static str,
    duration_secs: u32,
    tags: [&'static str; 3],
}

const TRACKS: [TrackInfo; 3] = [
    TrackInfo {
        title: "冰岛极夜 · Midnight Curtain",
        artist: "北纬 66° 极光合成器 · 冰川空间音景",
        duration_secs: 276,
        tags: ["丝绸光幕", "深夜专注", "空间音效"],
    },
    TrackInfo {
        title: "深海荧光 · Bioluminescent Drift",
        artist: "静渊实验室 · 深海荧光环境音",
        duration_secs: 312,
        tags: ["荧光律动", "舒缓降噪", "无损流"],
    },
    TrackInfo {
        title: "鎏金晚霞 · Golden Silk Dusk",
        artist: "暮夜磁带社 · 模拟星尘合成器",
        duration_secs: 248,
        tags: ["鎏金丝绸", "暮夜放松", "轻节奏"],
    },
];

pub fn build_aurora_view(app: &StyleShowcaseApp, ctx: &mut UiContext) -> Div {
    let mood = app.aurora_mood;
    let track = &TRACKS[app.track_index % TRACKS.len()];

    let left_player = build_music_card(app, ctx, mood, track).flex_grow(1.48);
    let right_col = col()
        .flex_grow(1.0)
        .gap(16.0)
        .align(Align::Stretch)
        .child(build_focus_card(app, ctx, mood).flex_grow(1.02))
        .child(build_mood_control_card(app, ctx, mood).flex_grow(1.0));

    row()
        .flex_grow(1.0)
        .gap(18.0)
        .align(Align::Stretch)
        .child(left_player)
        .child(right_col)
}

fn build_music_card(
    app: &StyleShowcaseApp,
    ctx: &mut UiContext,
    mood: AuroraMood,
    track: &TrackInfo,
) -> Div {
    let [c0, c1, c2] = mood.swatches();
    let elapsed = ((track.duration_secs as f32) * app.wave_progress).round() as u32;
    let cur_str = format!("{:02}:{:02}", elapsed / 60, elapsed % 60);
    let tot_str = format!("{:02}:{:02}", track.duration_secs / 60, track.duration_secs % 60);

    let cover = build_aurora_orb_cover(mood, app.fluid_time);

    let status_pill = row()
        .align(Align::Center)
        .gap(6.0)
        .padding_xy(10.0, 4.0)
        .radius(999.0)
        .bg(c0.with_alpha(0.18))
        .border(1.0, c0.lerp_linear(Color::WHITE, 0.25).with_alpha(0.58))
        .child(kit_icon(KitIcon::Sparkles, 12.0, c0))
        .child(
            Text::new(if app.is_playing {
                "正在播放 · 极光丝绸实时同步"
            } else {
                "已暂停播放"
            })
            .size(11.5)
            .semibold()
            .color(Color::from_rgba8(240, 248, 255, 255)),
        );

    let mut tag_row = row().gap(8.0).align(Align::Center);
    for (idx, t) in track.tags.iter().copied().enumerate() {
        let accent = [c0, c1, c2][idx % 3];
        tag_row = tag_row.child(
            Div::new()
                .padding_xy(9.0, 4.0)
                .radius(999.0)
                .bg(accent.with_alpha(0.12))
                .border(1.0, accent.lerp_linear(Color::WHITE, 0.35).with_alpha(0.32))
                .child(Text::new(t).size(11.5).color(Color::from_rgba8(232, 240, 255, 238))),
        );
    }

    let meta_col = col()
        .flex_grow(1.0)
        .justify(Justify::Center)
        .gap(10.0)
        .child(row().child(status_pill))
        .child(
            Text::new(track.title)
                .size(26.0)
                .semibold()
                .color(Color::WHITE)
                .wrap(),
        )
        .child(
            Text::new(track.artist)
                .size(13.5)
                .color(Color::from_rgba8(216, 228, 248, 222))
                .wrap(),
        )
        .child(tag_row);

    let top_section = row()
        .align(Align::Center)
        .gap(20.0)
        .child(cover)
        .child(meta_col);

    // 中部：双层发光极光声波 + 对称渐变频谱进度条
    let wave_section = col()
        .gap(6.0)
        .padding_xy(14.0, 12.0)
        .radius(18.0)
        .bg_gradient(
            Color::from_rgba8(8, 14, 30, 86),
            Color::from_rgba8(4, 8, 20, 108),
        )
        .border(1.0, c0.lerp_linear(c1, 0.5).with_alpha(0.32))
        .child(
            row()
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .child(
                    Text::new("实时双层极光声波 · 拖拽进度同步频谱律动")
                        .size(12.0)
                        .color(Color::from_rgba8(222, 234, 252, 222)),
                )
                .child(
                    Text::new(format!("{}%", (app.wave_progress * 100.0).round() as u32))
                        .mono()
                        .size(12.5)
                        .semibold()
                        .color(c0),
                ),
        )
        .child(aurora_wave_progress(
            ID_WAVE_PROGRESS,
            DRAG_WAVE_PROGRESS,
            &AuroraWaveProps {
                progress: app.wave_progress,
                phase_secs: app.fluid_time,
                playing: app.is_playing && app.flow_enabled,
                mood,
                height_px: 64.0,
            },
        ))
        .child(
            row()
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .child(Text::new(cur_str).mono().size(12.0).color(Color::WHITE))
                .child(
                    Text::new(tot_str)
                        .mono()
                        .size(12.0)
                        .color(Color::from_rgba8(208, 220, 242, 208)),
                ),
        );

    let prev_btn = aurora_icon_circle(
        ctx,
        ID_PREV_TRACK,
        ACT_PREV_TRACK,
        KitIcon::ChevronLeft,
        44.0,
        false,
        mood,
    );
    let play_btn = aurora_icon_circle(
        ctx,
        ID_PLAY_TOGGLE,
        ACT_PLAY_TOGGLE,
        if app.is_playing {
            KitIcon::Pause
        } else {
            KitIcon::Play
        },
        56.0,
        true,
        mood,
    );
    let next_btn = aurora_icon_circle(
        ctx,
        ID_NEXT_TRACK,
        ACT_NEXT_TRACK,
        KitIcon::ChevronRight,
        44.0,
        false,
        mood,
    );
    let like_btn = aurora_pill_button(
        ctx,
        ID_LIKE_TOGGLE,
        ACT_LIKE_TOGGLE,
        if app.liked { "已收藏" } else { "收藏" },
        Some(KitIcon::Heart),
        mood,
        app.liked,
    );

    let controls_row = row()
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .child(
            row()
                .align(Align::Center)
                .gap(7.0)
                .child(Div::new().width(8.0).height(8.0).radius(4.0).bg(c0))
                .child(Div::new().width(8.0).height(8.0).radius(4.0).bg(c1))
                .child(Div::new().width(8.0).height(8.0).radius(4.0).bg(c2))
                .child(
                    Text::new("清透磨砂实时透出流动极光帷幕")
                        .size(12.0)
                        .color(Color::from_rgba8(218, 230, 248, 215)),
                ),
        )
        .child(
            row()
                .align(Align::Center)
                .gap(14.0)
                .child(prev_btn)
                .child(play_btn)
                .child(next_btn),
        )
        .child(like_btn);

    let beam_s = (0.58 + 0.42 * app.aurora_kp).clamp(0.45, 1.0);
    aurora_beam_card(mood, 26.0, beam_s)
        .padding_xy(26.0, 24.0)
        .justify(Justify::SpaceBetween)
        .child(top_section)
        .child(wave_section)
        .child(controls_row)
}

fn build_aurora_orb_cover(mood: AuroraMood, phase: f32) -> Div {
    let [c0, c1, c2] = mood.swatches();
    let art = ShaderCanvas::new(move |p| {
        let w = p.bounds_logical.width.0.max(40.0);
        let h = p.bounds_logical.height.0.max(40.0);
        let cx = w * 0.5;
        let cy = h * 0.5;
        let r_max = w.min(h) * 0.45;

        // 1. 多层极光光晕底座
        let ox = (phase * 0.85).sin() * 14.0;
        let oy = (phase * 0.65).cos() * 12.0;
        p.fill_rounded_rect(
            Rect::<LogicalPx>::from_xywh(cx - 58.0 + ox, cy - 54.0 + oy, 100.0, 100.0),
            50.0,
            c0.with_alpha(0.46),
            c1.with_alpha(0.24),
        );
        p.fill_rounded_rect(
            Rect::<LogicalPx>::from_xywh(cx - 34.0 - ox * 0.75, cy - 28.0 - oy * 0.7, 90.0, 90.0),
            45.0,
            c2.with_alpha(0.44),
            c1.with_alpha(0.20),
        );

        // 2. 迷你动态丝绸极光弧带（双条交错）
        let segs = 28usize;
        for ribbon in 0..2usize {
            let mut prev = Point::new(LogicalPx(8.0), LogicalPx(cy));
            let base_y = if ribbon == 0 { cy + 8.0 } else { cy - 12.0 };
            let col_a = if ribbon == 0 { c0 } else { c1 };
            let col_b = if ribbon == 0 { c1 } else { c2 };
            for i in 0..=segs {
                let u = i as f32 / segs as f32;
                let x = 8.0 + (w - 16.0) * u;
                let wave = (u * 5.2 + phase * (1.3 - 0.3 * ribbon as f32) + ribbon as f32 * 2.1).sin()
                    * (16.0 - ribbon as f32 * 4.0)
                    + (u * 9.0 - phase * 1.1).cos() * 5.0;
                let y = base_y - (u - 0.5) * 26.0 + wave;
                let cur = Point::new(LogicalPx(x), LogicalPx(y));
                if i > 0 {
                    let ca = col_a.lerp_linear(col_b, (i - 1) as f32 / segs as f32);
                    let cb = col_a.lerp_linear(col_b, u);
                    p.draw_gradient_line(prev, cur, 9.0, ca.with_alpha(0.26), cb.with_alpha(0.26));
                    p.draw_gradient_line(
                        prev,
                        cur,
                        2.6,
                        ca.lerp_linear(Color::WHITE, 0.35),
                        cb.lerp_linear(Color::WHITE, 0.35),
                    );
                }
                prev = cur;
            }
        }

        // 3. 极光星轨细环
        let ring_segs = 36usize;
        for (ring, col, alpha) in [(0.92_f32, c0, 0.45_f32), (0.64, Color::WHITE, 0.28)] {
            let rad = r_max * ring;
            for i in 0..ring_segs {
                let a0 = (i as f32 / ring_segs as f32) * core::f32::consts::TAU + phase * 0.28;
                let a1 = ((i + 1) as f32 / ring_segs as f32) * core::f32::consts::TAU + phase * 0.28;
                p.draw_line(
                    Point::new(LogicalPx(cx + a0.cos() * rad), LogicalPx(cy + a0.sin() * rad)),
                    Point::new(LogicalPx(cx + a1.cos() * rad), LogicalPx(cy + a1.sin() * rad)),
                    1.15,
                    col.with_alpha(alpha),
                );
            }
        }

        // 4. 中心发光星核与 4 颗微星尘
        p.fill_rounded_rect(
            Rect::<LogicalPx>::from_xywh(cx - 18.0, cy - 18.0, 36.0, 36.0),
            18.0,
            c0.with_alpha(0.38),
            c1.with_alpha(0.22),
        );
        p.fill_rounded_rect(
            Rect::<LogicalPx>::from_xywh(cx - 10.0, cy - 10.0, 20.0, 20.0),
            10.0,
            Color::WHITE,
            c0.lerp_linear(Color::WHITE, 0.55),
        );
        for &(sx, sy, sr) in &[(28.0_f32, 26.0_f32, 2.2_f32), (112.0, 34.0, 2.5), (34.0, 114.0, 2.0), (108.0, 106.0, 2.4)] {
            p.fill_rounded_rect(
                Rect::<LogicalPx>::from_xywh(sx - sr, sy - sr, sr * 2.0, sr * 2.0),
                sr,
                Color::WHITE.with_alpha(0.86),
                c0.with_alpha(0.75),
            );
        }
    })
    .height(142.0)
    .flex_grow(1.0);

    col()
        .width(142.0)
        .height(142.0)
        .radius(22.0)
        .bg_gradient(
            Color::from_rgba8(6, 12, 28, 224),
            Color::from_rgba8(10, 18, 38, 232),
        )
        .border(1.25, c0.lerp_linear(Color::WHITE, 0.4).with_alpha(0.56))
        .shadow(24.0, 10.0, c0.with_alpha(0.36))
        .clip()
        .child(art)
}

fn build_focus_card(app: &StyleShowcaseApp, ctx: &mut UiContext, mood: AuroraMood) -> Div {
    let [c0, _, _] = mood.swatches();
    let secs = app.focus_remaining_secs.ceil().max(0.0) as u32;
    let time_text = format!("{:02}:{:02}", secs / 60, secs % 60);

    let header = row()
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .child(
            row()
                .align(Align::Center)
                .gap(8.0)
                .child(kit_icon(KitIcon::Clock, 16.0, c0))
                .child(Text::new("专注倒计时").size(15.0).semibold().color(Color::WHITE)),
        )
        .child(
            Div::new()
                .padding_xy(10.0, 4.0)
                .radius(999.0)
                .bg(c0.with_alpha(0.16))
                .border(1.0, c0.with_alpha(0.42))
                .child(
                    Text::new(if app.focus_running { "专注进行中" } else { "已暂停" })
                        .size(11.5)
                        .semibold()
                        .color(Color::from_rgba8(238, 248, 255, 250)),
                ),
        );

    let timer_block = col()
        .gap(6.0)
        .child(aurora_plasma_readout(time_text, mood, app.fluid_time, app.aurora_kp))
        .child(
            Text::new("3D 体积电离层极光与太阳风粒子在卡片四周实时绕流，伴你完成本轮专注。")
                .size(12.0)
                .color(Color::from_rgba8(216, 228, 248, 218))
                .wrap(),
        );

    let actions = row()
        .gap(10.0)
        .align(Align::Center)
        .child(aurora_pill_button(
            ctx,
            ID_FOCUS_TOGGLE,
            ACT_FOCUS_TOGGLE,
            if app.focus_running {
                "暂停倒计时"
            } else {
                "继续专注"
            },
            Some(if app.focus_running {
                KitIcon::Pause
            } else {
                KitIcon::Play
            }),
            mood,
            true,
        ))
        .child(aurora_pill_button(
            ctx,
            ID_FOCUS_RESET,
            ACT_FOCUS_RESET,
            "重设 25 分钟",
            Some(KitIcon::RefreshCw),
            mood,
            false,
        ));

    let beam_s = (0.58 + 0.42 * app.aurora_kp).clamp(0.45, 1.0);
    aurora_beam_card(mood, 24.0, beam_s)
        .padding_xy(20.0, 18.0)
        .justify(Justify::SpaceBetween)
        .child(header)
        .child(timer_block)
        .child(actions)
}

fn build_mood_control_card(app: &StyleShowcaseApp, ctx: &mut UiContext, mood: AuroraMood) -> Div {
    let [c0, _, _] = mood.swatches();
    let kp_val = 2.0 + app.aurora_kp * 7.0;
    let kp_col = if kp_val >= 6.5 {
        Color::from_rgba8(255, 118, 198, 255)
    } else {
        c0.lerp_linear(Color::WHITE, 0.35)
    };

    let header = row()
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .child(Text::new("3D 体积极光与地磁暴控制").size(15.0).semibold().color(Color::WHITE))
        .child(aurora_pill_button(
            ctx,
            ID_FLOW_TOGGLE,
            ACT_FLOW_TOGGLE,
            if app.flow_enabled { "暂停流动" } else { "恢复流动" },
            Some(if app.flow_enabled {
                KitIcon::Pause
            } else {
                KitIcon::Sparkles
            }),
            mood,
            !app.flow_enabled,
        ));

    let switcher = aurora_mood_switcher(ctx, mood, ID_MOOD_BASE, ACT_MOOD_BASE);

    let toggles_row = row()
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .gap(12.0)
        .child(
            row()
                .align(Align::Center)
                .gap(8.0)
                .child(Text::new("空间环绕").size(12.5).semibold().color(Color::WHITE))
                .child(aurora_reconnection_switch(
                    ctx,
                    ID_AURORA_SPATIAL_SW,
                    ACT_AURORA_SPATIAL_SW,
                    app.spatial_audio,
                    app.spatial_reconn_t,
                    mood,
                )),
        )
        .child(
            row()
                .align(Align::Center)
                .gap(8.0)
                .child(Text::new("太阳风绕卡").size(12.5).semibold().color(Color::WHITE))
                .child(aurora_reconnection_switch(
                    ctx,
                    ID_AURORA_SOLAR_SW,
                    ACT_AURORA_SOLAR_SW,
                    app.solar_wind_enabled,
                    app.solar_wind_reconn_t,
                    mood,
                )),
        );

    let kp_row = row()
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .gap(10.0)
        .child(Text::new("地磁暴").size(12.5).semibold().color(Color::WHITE))
        .child(aurora_geomagnetic_slider(
            ctx,
            ID_AURORA_KP_SLIDER,
            DRAG_AURORA_KP,
            app.aurora_kp,
            mood,
            224.0,
            app.fluid_time,
        ))
        .child(
            Text::new(format!("Kp {:.1}", kp_val))
                .mono()
                .size(12.0)
                .semibold()
                .color(kp_col),
        );

    let beam_s = (0.58 + 0.42 * app.aurora_kp).clamp(0.45, 1.0);
    aurora_beam_card(mood, 24.0, beam_s)
        .padding_xy(20.0, 18.0)
        .justify(Justify::SpaceBetween)
        .child(header)
        .child(switcher)
        .child(toggles_row)
        .child(kp_row)
}
