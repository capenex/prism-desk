//! 极光流彩（Aurora Mesh）实时 GPU 氛围与交互展示页 —— 午夜极光音乐 & 专注桌面

use crate::{
    StyleShowcaseApp, ACT_FLOW_TOGGLE, ACT_FOCUS_RESET, ACT_FOCUS_TOGGLE, ACT_LIKE_TOGGLE,
    ACT_MOOD_BASE, ACT_NEXT_TRACK, ACT_PLAY_TOGGLE, ACT_PREV_TRACK, DRAG_WAVE_PROGRESS,
    ID_FLOW_TOGGLE, ID_FOCUS_RESET, ID_FOCUS_TOGGLE, ID_LIKE_TOGGLE, ID_MOOD_BASE,
    ID_NEXT_TRACK, ID_PLAY_TOGGLE, ID_PREV_TRACK, ID_WAVE_PROGRESS,
};
use prism_core::{col, row, Align, Div, Justify, ShaderCanvas, Text, UiContext};
use prism_kit::{
    aurora_card, aurora_icon_circle, aurora_mood_switcher, aurora_pill_button,
    aurora_wave_progress, kit_icon, AuroraMood, AuroraWaveProps, KitIcon,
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
        title: "极夜星海 · Midnight Drift",
        artist: "北纬 68° 氛围合成器 · 沉浸白噪音",
        duration_secs: 276,
        tags: ["柔和低频", "深夜专注", "空间音效"],
    },
    TrackInfo {
        title: "深海微澜 · Abyssal Echo",
        artist: "静水实验室 · 慢速环境音景",
        duration_secs: 312,
        tags: ["海浪律动", "舒缓降噪", "无损流"],
    },
    TrackInfo {
        title: "琥珀黄昏 · Sunset Tape",
        artist: "暖风磁带社 · 模拟温暖合成器",
        duration_secs: 248,
        tags: ["暖调磁带", "傍晚放松", "轻节奏"],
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

    // 顶部左侧艺术封面 + 右侧曲目元信息
    let cover = build_vinyl_cover(mood, app.fluid_time);

    let status_pill = row()
        .align(Align::Center)
        .gap(6.0)
        .padding_xy(10.0, 4.0)
        .radius(999.0)
        .bg(c0.with_alpha(0.22))
        .border(1.0, c0.with_alpha(0.55))
        .child(kit_icon(KitIcon::Sparkles, 12.0, c0))
        .child(
            Text::new(if app.is_playing {
                "正在播放 · 实时极光同步"
            } else {
                "已暂停播放"
            })
            .size(11.5)
            .semibold()
            .color(Color::from_rgba8(236, 246, 255, 255)),
        );

    let mut tag_row = row().gap(8.0).align(Align::Center);
    for t in track.tags {
        tag_row = tag_row.child(
            Div::new()
                .padding_xy(9.0, 4.0)
                .radius(999.0)
                .bg(Color::from_rgba8(255, 255, 255, 20))
                .border(1.0, Color::from_rgba8(255, 255, 255, 36))
                .child(Text::new(t).size(11.5).color(Color::from_rgba8(226, 234, 250, 230))),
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
                .color(Color::from_rgba8(210, 222, 245, 215))
                .wrap(),
        )
        .child(tag_row);

    let top_section = row()
        .align(Align::Center)
        .gap(20.0)
        .child(cover)
        .child(meta_col);

    // 中部：三色渐变流动正弦音频波形进度条 + 实时时间戳
    let wave_section = col()
        .gap(6.0)
        .padding_xy(14.0, 12.0)
        .radius(18.0)
        .bg_gradient(
            Color::from_rgba8(255, 255, 255, 16),
            Color::from_rgba8(255, 255, 255, 8),
        )
        .border(1.0, Color::from_rgba8(255, 255, 255, 34))
        .child(
            row()
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .child(
                    Text::new("实时音频波形 · 按住左右拖拽跳转进度")
                        .size(12.0)
                        .color(Color::from_rgba8(216, 228, 250, 215)),
                )
                .child(
                    Text::new(format!("{}%", (app.wave_progress * 100.0).round() as u32))
                        .mono()
                        .size(12.0)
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
                height_px: 58.0,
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
                        .color(Color::from_rgba8(204, 216, 238, 200)),
                ),
        );

    // 下部：播放控制圆形按钮组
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
                .gap(8.0)
                .child(Div::new().width(8.0).height(8.0).radius(4.0).bg(c1))
                .child(Div::new().width(8.0).height(8.0).radius(4.0).bg(c2))
                .child(
                    Text::new("毛玻璃卡片自动透出背后流动极光")
                        .size(12.0)
                        .color(Color::from_rgba8(210, 222, 244, 205)),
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

    aurora_card(mood, 26.0)
        .padding_xy(26.0, 24.0)
        .justify(Justify::SpaceBetween)
        .child(top_section)
        .child(wave_section)
        .child(controls_row)
}

fn build_vinyl_cover(mood: AuroraMood, phase: f32) -> Div {
    let [c0, c1, c2] = mood.swatches();
    let art = ShaderCanvas::new(move |p| {
        let w = p.bounds_logical.width.0.max(40.0);
        let h = p.bounds_logical.height.0.max(40.0);
        let cx = w * 0.5;
        let cy = h * 0.5;
        let r_max = w.min(h) * 0.44;

        // 柔和双光晕球
        let ox = (phase * 0.9).sin() * 14.0;
        let oy = (phase * 0.7).cos() * 12.0;
        p.fill_rounded_rect(
            Rect::<LogicalPx>::from_xywh(cx - 56.0 + ox, cy - 52.0 + oy, 96.0, 96.0),
            48.0,
            c0.with_alpha(0.55),
            c1.with_alpha(0.32),
        );
        p.fill_rounded_rect(
            Rect::<LogicalPx>::from_xywh(cx - 32.0 - ox * 0.7, cy - 26.0 - oy * 0.8, 86.0, 86.0),
            43.0,
            c2.with_alpha(0.48),
            c1.with_alpha(0.24),
        );

        // 精致极光星轨弧线
        let segs = 36usize;
        for ring in [0.92_f32, 0.68, 0.44] {
            let rad = r_max * ring;
            let alpha = if ring > 0.8 { 0.42 } else { 0.24 };
            for i in 0..segs {
                let a0 = (i as f32 / segs as f32) * core::f32::consts::TAU + phase * 0.3;
                let a1 = ((i + 1) as f32 / segs as f32) * core::f32::consts::TAU + phase * 0.3;
                p.draw_line(
                    Point::new(LogicalPx(cx + a0.cos() * rad), LogicalPx(cy + a0.sin() * rad)),
                    Point::new(LogicalPx(cx + a1.cos() * rad), LogicalPx(cy + a1.sin() * rad)),
                    1.2,
                    Color::WHITE.with_alpha(alpha),
                );
            }
        }

        // 中心发光核心
        p.fill_rounded_rect(
            Rect::<LogicalPx>::from_xywh(cx - 16.0, cy - 16.0, 32.0, 32.0),
            16.0,
            Color::WHITE.with_alpha(0.92),
            c0.with_alpha(0.82),
        );
    })
    .height(142.0)
    .flex_grow(1.0);

    col()
        .width(142.0)
        .height(142.0)
        .radius(22.0)
        .bg_gradient(c1.with_alpha(0.35), Color::from_rgba8(12, 16, 36, 220))
        .border(1.0, Color::from_rgba8(255, 255, 255, 76))
        .shadow(22.0, 10.0, c0.with_alpha(0.28))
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
                .bg(Color::from_rgba8(255, 255, 255, 22))
                .child(
                    Text::new(if app.focus_running { "专注进行中" } else { "已暂停" })
                        .size(11.5)
                        .semibold()
                        .color(Color::from_rgba8(232, 242, 255, 245)),
                ),
        );

    let timer_block = col()
        .gap(4.0)
        .child(Text::new(time_text).mono().size(56.0).color(Color::WHITE))
        .child(
            Text::new("这轮番茄钟保持安静免打扰，累了随时停下来歇口气。")
                .size(12.5)
                .color(Color::from_rgba8(212, 224, 246, 210))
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

    aurora_card(mood, 24.0)
        .padding_xy(22.0, 20.0)
        .justify(Justify::SpaceBetween)
        .child(header)
        .child(timer_block)
        .child(actions)
}

fn build_mood_control_card(app: &StyleShowcaseApp, ctx: &mut UiContext, mood: AuroraMood) -> Div {
    let header = row()
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .child(Text::new("极光色盘切换").size(15.0).semibold().color(Color::WHITE))
        .child(
            Text::new("点色卡实时换光")
                .size(12.0)
                .color(Color::from_rgba8(210, 224, 248, 210)),
        );

    let switcher = aurora_mood_switcher(ctx, mood, ID_MOOD_BASE, ACT_MOOD_BASE);

    let footer = row()
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .gap(10.0)
        .child(
            Text::new(if app.flow_enabled {
                "光斑实时流动 · 轻柔跟随鼠标"
            } else {
                "光斑已暂停 · 休眠回落 0.0% CPU"
            })
            .size(12.0)
            .color(Color::from_rgba8(214, 226, 246, 215))
            .wrap(),
        )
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

    aurora_card(mood, 24.0)
        .padding_xy(22.0, 20.0)
        .justify(Justify::SpaceBetween)
        .child(header)
        .child(switcher)
        .child(footer)
}
