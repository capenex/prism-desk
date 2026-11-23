//! 极光流彩（Aurora Curtain）实时 GPU 氛围、WASAPI 真音乐监听与 MHD 声波共振展示页

use crate::aurora_cover::build_aurora_orb_cover;
use crate::{
    StyleShowcaseApp, ACT_AURORA_AUDIO_SW, ACT_AURORA_SOLAR_SW, ACT_AURORA_SPATIAL_SW,
    ACT_FLOW_TOGGLE, ACT_FOCUS_RESET, ACT_FOCUS_TOGGLE, ACT_LIKE_TOGGLE, ACT_MOOD_BASE,
    ACT_NEXT_TRACK, ACT_PLAY_TOGGLE, ACT_PREV_TRACK, DRAG_AURORA_KP, DRAG_WAVE_PROGRESS,
    ID_AURORA_AUDIO_SW, ID_AURORA_KP_SLIDER, ID_AURORA_SOLAR_SW, ID_AURORA_SPATIAL_SW,
    ID_FLOW_TOGGLE, ID_FOCUS_RESET, ID_FOCUS_TOGGLE, ID_LIKE_TOGGLE, ID_MOOD_BASE, ID_NEXT_TRACK,
    ID_PLAY_TOGGLE, ID_PREV_TRACK, ID_WAVE_PROGRESS,
};
use prism_core::{col, row, Align, Div, Justify, Text, UiContext};
use prism_kit::{
    aurora_beam_card, aurora_geomagnetic_slider, aurora_icon_circle, aurora_mood_switcher,
    aurora_pill_button, aurora_plasma_readout, aurora_reconnection_switch,
    aurora_wave_progress_live, kit_icon, AuroraMood, AuroraWaveProps, KitIcon,
};
use prism_math::Color;

struct TrackInfo {
    title: &'static str,
    artist: &'static str,
    duration_secs: u32,
    tags: [&'static str; 3],
}

const TRACKS: [TrackInfo; 3] = [
    TrackInfo {
        title: "冰岛极夜 · Midnight Curtain",
        artist: "北纬 66° 极光合成器 · MHD 磁流体声场",
        duration_secs: 276,
        tags: ["3D 体积极光", "MHD 声波", "太阳风共振"],
    },
    TrackInfo {
        title: "深海荧光 · Bioluminescent Drift",
        artist: "静渊实验室 · 深海荧光环境音",
        duration_secs: 312,
        tags: ["荧光律动", "24 段频谱", "无损流"],
    },
    TrackInfo {
        title: "鎏金晚霞 · Golden Silk Dusk",
        artist: "暮夜磁带社 · 模拟星尘合成器",
        duration_secs: 248,
        tags: ["鎏金丝绸", "磁暴共振", "轻节奏"],
    },
];

pub fn build_aurora_view(app: &StyleShowcaseApp, ctx: &mut UiContext) -> Div {
    let mood = app.aurora_mood;
    let track = &TRACKS[app.track_index % TRACKS.len()];

    let left_player = build_music_card(app, ctx, mood, track)
        .width(0.0)
        .min_width(0.0)
        .flex_grow(1.48);
    let right_col = col()
        .width(0.0)
        .min_width(0.0)
        .flex_grow(1.0)
        .gap(16.0)
        .align(Align::Stretch)
        .child(
            build_focus_card(app, ctx, mood)
                .height(0.0)
                .min_height(0.0)
                .flex_grow(1.02),
        )
        .child(
            build_mood_control_card(app, ctx, mood)
                .height(0.0)
                .min_height(0.0)
                .flex_grow(1.0),
        );

    row()
        .flex_grow(1.0)
        .gap(18.0)
        .align(Align::Stretch)
        .child(left_player)
        .child(right_col)
}

fn audio_status_badge(app: &StyleShowcaseApp, mood: AuroraMood) -> Div {
    let [c0, c1, _] = mood.swatches();
    let (label, dot_col, border_col, bg_col) =
        if app.audio_listen_enabled && app.mhd_wave.is_live_active() {
            (
                "真音乐共振中",
                Color::from_rgba8(74, 245, 168, 255),
                Color::from_rgba8(74, 245, 168, 175),
                Color::from_rgba8(16, 185, 129, 54),
            )
        } else if app.is_playing && app.flow_enabled {
            (
                "模拟节拍共振",
                c0.lerp_linear(Color::WHITE, 0.25),
                c0.lerp_linear(c1, 0.35).with_alpha(0.62),
                c0.with_alpha(0.18),
            )
        } else {
            (
                "待机静默",
                Color::from_rgba8(162, 176, 202, 220),
                Color::from_rgba8(180, 194, 220, 72),
                Color::from_rgba8(255, 255, 255, 16),
            )
        };

    row()
        .align(Align::Center)
        .gap(6.0)
        .padding_xy(10.0, 4.0)
        .radius(999.0)
        .bg(bg_col)
        .border(1.0, border_col)
        .child(Div::new().width(7.0).height(7.0).radius(3.5).bg(dot_col))
        .child(
            Text::new(label)
                .size(11.5)
                .semibold()
                .color(Color::from_rgba8(242, 248, 255, 255)),
        )
}

fn bass_pulse_meter(pulse: f32, mood: AuroraMood) -> Div {
    let [c0, c1, c2] = mood.swatches();
    let level = (pulse / 1.18).clamp(0.0, 1.0);
    let pct = (level * 100.0).round() as u32;
    let fill_w = (76.0 * level).max(if level > 0.02 { 7.0 } else { 0.0 });
    let end_col = if level > 0.70 { c2 } else { c1 };
    let bar = row()
        .width(76.0)
        .height(7.0)
        .radius(3.5)
        .bg(Color::from_rgba8(255, 255, 255, 32))
        .clip()
        .child(
            Div::new()
                .width(fill_w)
                .height(7.0)
                .radius(3.5)
                .bg_gradient(c0, end_col.lerp_linear(Color::WHITE, level * 0.25)),
        );

    row()
        .align(Align::Center)
        .gap(7.0)
        .child(
            Text::new("低音脉冲")
                .size(11.0)
                .color(Color::from_rgba8(204, 218, 242, 215)),
        )
        .child(bar)
        .child(
            row()
                .width(34.0)
                .justify(Justify::End)
                .child(
                    Text::new(format!("{pct:02}%"))
                        .mono()
                        .size(11.5)
                        .semibold()
                        .color(c0.lerp_linear(Color::WHITE, 0.30)),
                ),
        )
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
    let pulse = app.mhd_wave.audio_pulse();

    let cover = build_aurora_orb_cover(mood, app.fluid_time, pulse).flex_shrink(0.0);
    let status_pill = audio_status_badge(app, mood);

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
        .width(0.0)
        .min_width(0.0)
        .flex_grow(1.0)
        .height(142.0)
        .justify(Justify::Center)
        .gap(10.0)
        .child(row().align(Align::Center).gap(8.0).child(status_pill))
        .child(
            Text::new(track.title)
                .size(24.0)
                .semibold()
                .color(Color::WHITE)
                .ellipsis(),
        )
        .child(
            Text::new(track.artist)
                .size(13.5)
                .color(Color::from_rgba8(216, 228, 248, 222))
                .ellipsis(),
        )
        .child(tag_row);

    let top_section = row()
        .height(146.0)
        .align(Align::Center)
        .gap(20.0)
        .child(cover)
        .child(meta_col);

    // 中部：MHD 浅水波 + 24 频段实时频谱共振进度条
    let wave_section = col()
        .gap(6.0)
        .padding_xy(14.0, 12.0)
        .radius(18.0)
        .bg_gradient(
            Color::from_rgba8(8, 14, 30, 86),
            Color::from_rgba8(4, 8, 20, 108),
        )
        .border(1.0, c0.lerp_linear(c1, 0.5).with_alpha(0.32 + (pulse * 0.16).min(0.24)))
        .child(
            row()
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .child(
                    Text::new("MHD 浅水声波 · 24 频段实时共振")
                        .size(12.0)
                        .color(Color::from_rgba8(224, 236, 252, 228)),
                )
                .child(bass_pulse_meter(pulse, mood)),
        )
        .child(aurora_wave_progress_live(
            ID_WAVE_PROGRESS,
            DRAG_WAVE_PROGRESS,
            &AuroraWaveProps {
                progress: app.wave_progress,
                phase_secs: app.fluid_time,
                playing: app.is_playing && app.flow_enabled,
                mood,
                height_px: 64.0,
            },
            Some(app.mhd_wave.bands()),
            Some(app.mhd_wave.heights()),
        ))
        .child(
            row()
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .child(Text::new(cur_str).mono().size(12.0).color(Color::WHITE))
                .child(
                    Text::new(format!("{}%", (app.wave_progress * 100.0).round() as u32))
                        .mono()
                        .size(11.5)
                        .semibold()
                        .color(c0),
                )
                .child(
                    Text::new(tot_str)
                        .mono()
                        .size(12.0)
                        .color(Color::from_rgba8(208, 220, 242, 208)),
                ),
        );

    let prev_btn = aurora_icon_circle(
        ctx, ID_PREV_TRACK, ACT_PREV_TRACK, KitIcon::ChevronLeft, 44.0, false, mood,
    );
    let play_btn = aurora_icon_circle(
        ctx,
        ID_PLAY_TOGGLE,
        ACT_PLAY_TOGGLE,
        if app.is_playing { KitIcon::Pause } else { KitIcon::Play },
        56.0,
        true,
        mood,
    );
    let next_btn = aurora_icon_circle(
        ctx, ID_NEXT_TRACK, ACT_NEXT_TRACK, KitIcon::ChevronRight, 44.0, false, mood,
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

    let audio_sw = row()
        .align(Align::Center)
        .gap(8.0)
        .child(Text::new("音乐监听").size(12.5).semibold().color(Color::WHITE))
        .child(aurora_reconnection_switch(
            ctx,
            ID_AURORA_AUDIO_SW,
            ACT_AURORA_AUDIO_SW,
            app.audio_listen_enabled,
            app.audio_reconn_t,
            mood,
        ));

    let controls_row = row()
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .child(audio_sw)
        .child(
            row()
                .align(Align::Center)
                .gap(14.0)
                .child(prev_btn)
                .child(play_btn)
                .child(next_btn),
        )
        .child(like_btn);

    let beam_s = (0.58 + 0.36 * app.aurora_kp + 0.14 * pulse).clamp(0.45, 1.0);
    aurora_beam_card(mood, 26.0, beam_s)
        .padding_xy(26.0, 24.0)
        .justify(Justify::SpaceBetween)
        .child(top_section)
        .child(wave_section)
        .child(controls_row)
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
            Text::new("3D 体积电离层极光与 15k 太阳风粒子随声波鼓点共振起伏，伴你完成本轮专注。")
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
            if app.focus_running { "暂停倒计时" } else { "继续专注" },
            Some(if app.focus_running { KitIcon::Pause } else { KitIcon::Play }),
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

    let beam_s = (0.58 + 0.36 * app.aurora_kp + 0.12 * app.mhd_wave.audio_pulse()).clamp(0.45, 1.0);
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
            Some(if app.flow_enabled { KitIcon::Pause } else { KitIcon::Sparkles }),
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
            196.0,
            app.fluid_time,
        ))
        .child(
            row()
                .width(48.0)
                .justify(Justify::End)
                .child(
                    Text::new(format!("Kp {:.1}", kp_val))
                        .mono()
                        .size(12.0)
                        .semibold()
                        .color(kp_col),
                ),
        );

    let beam_s = (0.58 + 0.36 * app.aurora_kp + 0.12 * app.mhd_wave.audio_pulse()).clamp(0.45, 1.0);
    aurora_beam_card(mood, 24.0, beam_s)
        .padding_xy(20.0, 18.0)
        .justify(Justify::SpaceBetween)
        .child(header)
        .child(switcher)
        .child(toggles_row)
        .child(kp_row)
}
