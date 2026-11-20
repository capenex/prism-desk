//! 演示视频光标交互分镜脚本（10.5s 电影级慢镜头 `--cinema` 与 6.5s 标准演示双模式，100% 逻辑像素自适应）

use crate::{ACT_BTN_BASE, ACT_THEME_TOGGLE, ID_DROPLET_A, ID_DROPLET_B, ID_REFRACT_TRACK, SLIDER_TRACK_W};
use prism_core::{HeadlessAppDriver, Modifiers, MouseButton, PlatformEvent, WidgetId};
use prism_math::{LogicalPx, Point, Rect};

#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    a + (b - a) * t
}

#[inline]
pub fn lerp_pt(a: Point<LogicalPx>, b: Point<LogicalPx>, t: f32) -> Point<LogicalPx> {
    pt(lerp(a.x.0, b.x.0, t), lerp(a.y.0, b.y.0, t))
}

#[inline]
pub fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
pub fn pt(x: f32, y: f32) -> Point<LogicalPx> {
    Point::new(LogicalPx(x), LogicalPx(y))
}

pub fn ev_move(p: Point<LogicalPx>) -> PlatformEvent {
    PlatformEvent::PointerMoved {
        position: p,
        modifiers: Modifiers::default(),
    }
}

pub fn ev_down(p: Point<LogicalPx>) -> PlatformEvent {
    PlatformEvent::PointerDown {
        position: p,
        button: MouseButton::Left,
        modifiers: Modifiers::default(),
    }
}

pub fn ev_up(p: Point<LogicalPx>) -> PlatformEvent {
    PlatformEvent::PointerUp {
        position: p,
        button: MouseButton::Left,
        modifiers: Modifiers::default(),
    }
}

pub struct StageAnchors {
    pub drop_a_init: Point<LogicalPx>,
    pub drop_b_init: Point<LogicalPx>,
    pub btn_clear: Point<LogicalPx>,
    pub btn_tinted: Point<LogicalPx>,
    pub btn_accent: Point<LogicalPx>,
    pub btn_danger: Point<LogicalPx>,
    pub btn_theme: Point<LogicalPx>,
    pub refract_track: Rect<LogicalPx>,
}

pub fn query_anchors(driver: &HeadlessAppDriver) -> StageAnchors {
    StageAnchors {
        drop_a_init: driver
            .hit_center_by_id(WidgetId::raw(ID_DROPLET_A))
            .unwrap_or_else(|| pt(344.0, 196.0)),
        drop_b_init: driver
            .hit_center_by_id(WidgetId::raw(ID_DROPLET_B))
            .unwrap_or_else(|| pt(552.0, 204.0)),
        btn_clear: driver
            .hit_center_by_action(ACT_BTN_BASE + 1)
            .unwrap_or_else(|| pt(124.0, 404.0)),
        btn_tinted: driver
            .hit_center_by_action(ACT_BTN_BASE + 2)
            .unwrap_or_else(|| pt(296.0, 404.0)),
        btn_accent: driver
            .hit_center_by_action(ACT_BTN_BASE + 3)
            .unwrap_or_else(|| pt(474.0, 404.0)),
        btn_danger: driver
            .hit_center_by_action(ACT_BTN_BASE + 4)
            .unwrap_or_else(|| pt(652.0, 404.0)),
        btn_theme: driver
            .hit_center_by_action(ACT_THEME_TOGGLE)
            .unwrap_or_else(|| pt(868.0, 38.0)),
        refract_track: driver
            .hit_rect_by_id(WidgetId::raw(ID_REFRACT_TRACK))
            .unwrap_or_else(|| {
                Rect::new(
                    LogicalPx(148.0),
                    LogicalPx(460.0),
                    LogicalPx(SLIDER_TRACK_W),
                    LogicalPx(24.0),
                )
            }),
    }
}

pub struct CinemaState {
    grab_a_pos: Point<LogicalPx>,
    regrab_a_pos: Point<LogicalPx>,
    pub logged_snap: Option<u32>,
}

impl CinemaState {
    pub fn new(a_init: Point<LogicalPx>) -> Self {
        Self {
            grab_a_pos: a_init,
            regrab_a_pos: pt(288.0, 195.0),
            logged_snap: None,
        }
    }
}

/// 10.5 秒（630 帧 @ 60fps）电影级慢镜头细致分镜脚本（100% 逻辑像素自适应）
pub fn step_cinema_events(
    f: u32,
    driver: &HeadlessAppDriver,
    a: &StageAnchors,
    cursor: &mut Point<LogicalPx>,
    st: &mut CinemaState,
    events: &mut Vec<PlatformEvent>,
) {
    let clear_left = pt(a.btn_clear.x.0 - 62.0, a.btn_clear.y.0 - 6.0);
    let clear_right = pt(a.btn_clear.x.0 + 62.0, a.btn_clear.y.0 + 6.0);
    let calm_rest = pt(214.0, 294.0);
    let track_cy = a.refract_track.y.0 + a.refract_track.height.0 * 0.5;
    let slider_162 = pt(a.refract_track.x.0 + SLIDER_TRACK_W * (1.62 / 2.0), track_cy);
    let slider_195 = pt(a.refract_track.x.0 + SLIDER_TRACK_W * (1.95 / 2.0), track_cy);

    match f {
        // 0.00s - 1.80s (0..108): 深色曜石石板开场，慢速划过左水滴与下方「光学水晶 Clear」留冷凝水雾，停留观蒸发
        0..=31 => {
            let t = smoothstep(f as f32 / 31.0);
            *cursor = pt(
                lerp(286.0, 398.0, t),
                lerp(174.0, 214.0, t) - (t * std::f32::consts::PI).sin() * 14.0,
            );
            events.push(ev_move(*cursor));
        }
        32..=44 => {
            let t = smoothstep((f - 32) as f32 / 12.0);
            *cursor = lerp_pt(pt(398.0, 214.0), clear_left, t);
            events.push(ev_move(*cursor));
        }
        45..=70 => {
            let t = smoothstep((f - 45) as f32 / 25.0);
            *cursor = pt(
                lerp(clear_left.x.0, clear_right.x.0, t),
                lerp(clear_left.y.0, clear_right.y.0, t) + (t * std::f32::consts::TAU).sin() * 5.5,
            );
            events.push(ev_move(*cursor));
        }
        71..=95 => {
            let t = smoothstep((f - 71) as f32 / 14.0);
            *cursor = lerp_pt(clear_right, calm_rest, t);
            events.push(ev_move(*cursor));
        }
        96..=107 => {
            let cur_a = driver
                .hit_center_by_id(WidgetId::raw(ID_DROPLET_A))
                .unwrap_or(a.drop_a_init);
            let t = smoothstep((f - 96) as f32 / 11.0);
            *cursor = lerp_pt(calm_rest, cur_a, t);
            events.push(ev_move(*cursor));
        }

        // 1.80s - 3.80s (108..228): 慢速拖动水滴 A 靠近水滴 B，展示 C² 液桥吸合、7 波段色散与纳米薄膜流转
        108 => {
            let cur_a = driver
                .hit_center_by_id(WidgetId::raw(ID_DROPLET_A))
                .unwrap_or(a.drop_a_init);
            st.grab_a_pos = cur_a;
            *cursor = cur_a;
            events.push(ev_move(*cursor));
            events.push(ev_down(*cursor));
        }
        109..=192 => {
            let t = smoothstep((f - 108) as f32 / 84.0);
            *cursor = pt(
                lerp(st.grab_a_pos.x.0, 414.0, t),
                lerp(st.grab_a_pos.y.0, 199.0, t) - (t * std::f32::consts::PI).sin() * 6.0,
            );
            events.push(ev_move(*cursor));
        }
        193..=227 => {
            let t = (f - 192) as f32 / 35.0;
            *cursor = pt(
                lerp(414.0, 404.0, smoothstep(t)),
                199.0 - (t * std::f32::consts::TAU).sin() * 7.5,
            );
            events.push(ev_move(*cursor));
        }

        // 3.80s - 5.80s (228..348): 慢速拉开水滴 A -> 玻璃丝拉细 -> Rayleigh-Plateau 断裂 -> 3 颗微珠弹跳两下回吸
        228..=257 => {
            let t = smoothstep((f - 228) as f32 / 29.0);
            *cursor = pt(lerp(404.0, 381.0, t), lerp(199.0, 197.0, t));
            events.push(ev_move(*cursor));
        }
        258..=291 => {
            let t = smoothstep((f - 258) as f32 / 33.0);
            *cursor = pt(lerp(381.0, 286.0, t), lerp(197.0, 195.0, t));
            events.push(ev_move(*cursor));
        }
        292 => {
            *cursor = pt(286.0, 195.0);
            events.push(ev_move(*cursor));
            events.push(ev_up(*cursor));
        }
        293..=329 => events.push(ev_move(*cursor)),
        330..=347 => {
            let t = smoothstep((f - 330) as f32 / 17.0);
            *cursor = lerp_pt(pt(286.0, 195.0), a.btn_clear, t);
            events.push(ev_move(*cursor));
        }

        // 5.80s - 7.60s (348..456): 依次点击 Clear -> Accent -> Danger，展示 2D 波动凹陷、撞边反弹干涉与水滴联动
        348 => {
            *cursor = a.btn_clear;
            events.push(ev_move(*cursor));
            events.push(ev_down(*cursor));
        }
        349..=352 => events.push(ev_move(a.btn_clear)),
        353 => events.push(ev_up(a.btn_clear)),
        354..=369 => events.push(ev_move(a.btn_clear)),
        370..=383 => {
            *cursor = lerp_pt(a.btn_clear, a.btn_accent, smoothstep((f - 370) as f32 / 13.0));
            events.push(ev_move(*cursor));
        }
        384 => {
            *cursor = a.btn_accent;
            events.push(ev_move(*cursor));
            events.push(ev_down(*cursor));
        }
        385..=388 => events.push(ev_move(a.btn_accent)),
        389 => events.push(ev_up(a.btn_accent)),
        390..=405 => events.push(ev_move(a.btn_accent)),
        406..=419 => {
            *cursor = lerp_pt(a.btn_accent, a.btn_danger, smoothstep((f - 406) as f32 / 13.0));
            events.push(ev_move(*cursor));
        }
        420 => {
            *cursor = a.btn_danger;
            events.push(ev_move(*cursor));
            events.push(ev_down(*cursor));
        }
        421..=424 => events.push(ev_move(a.btn_danger)),
        425 => events.push(ev_up(a.btn_danger)),
        426..=437 => events.push(ev_move(a.btn_danger)),
        438..=455 => {
            *cursor = lerp_pt(a.btn_danger, a.btn_theme, smoothstep((f - 438) as f32 / 17.0));
            events.push(ev_move(*cursor));
        }

        // 7.60s - 8.60s (456..516): 点击「浅色画廊」完整展现 460ms 径向波纹扩散切换至纯净画廊白
        456 => {
            *cursor = a.btn_theme;
            events.push(ev_move(*cursor));
            events.push(ev_down(*cursor));
        }
        457..=459 => events.push(ev_move(a.btn_theme)),
        460 => events.push(ev_up(a.btn_theme)),
        461..=491 => events.push(ev_move(a.btn_theme)),
        492..=515 => {
            let cur_a = driver
                .hit_center_by_id(WidgetId::raw(ID_DROPLET_A))
                .unwrap_or_else(|| pt(286.0, 195.0));
            *cursor = lerp_pt(a.btn_theme, cur_a, smoothstep((f - 492) as f32 / 23.0));
            events.push(ev_move(*cursor));
        }

        // 8.60s - 10.50s (516..630): 浅色画廊白特写——日光液桥融合 + 清透冷凝水雾 + 柯西折射 1.62x -> 1.95x
        516 => {
            let cur_a = driver
                .hit_center_by_id(WidgetId::raw(ID_DROPLET_A))
                .unwrap_or_else(|| pt(286.0, 195.0));
            st.regrab_a_pos = cur_a;
            *cursor = cur_a;
            events.push(ev_move(*cursor));
            events.push(ev_down(*cursor));
        }
        517..=547 => {
            let t = smoothstep((f - 516) as f32 / 31.0);
            *cursor = pt(
                lerp(st.regrab_a_pos.x.0, 414.0, t),
                lerp(st.regrab_a_pos.y.0, 198.0, t),
            );
            events.push(ev_move(*cursor));
        }
        548 => {
            *cursor = pt(414.0, 198.0);
            events.push(ev_move(*cursor));
            events.push(ev_up(*cursor));
        }
        549..=565 => {
            let t = smoothstep((f - 549) as f32 / 16.0);
            *cursor = pt(
                lerp(348.0, 422.0, t),
                lerp(182.0, 222.0, t) - (t * std::f32::consts::PI).sin() * 8.0,
            );
            events.push(ev_move(*cursor));
        }
        566..=573 => {
            *cursor = lerp_pt(pt(422.0, 222.0), slider_162, smoothstep((f - 566) as f32 / 7.0));
            events.push(ev_move(*cursor));
        }
        574 => {
            *cursor = slider_162;
            events.push(ev_move(*cursor));
            events.push(ev_down(*cursor));
        }
        575..=587 => {
            *cursor = lerp_pt(slider_162, slider_195, smoothstep((f - 574) as f32 / 13.0));
            events.push(ev_move(*cursor));
        }
        588 => {
            *cursor = slider_195;
            events.push(ev_move(*cursor));
            events.push(ev_up(*cursor));
        }
        _ => {
            let t = smoothstep((f.saturating_sub(589)) as f32 / 26.0);
            *cursor = lerp_pt(slider_195, pt(482.0, 192.0), t);
            events.push(ev_move(*cursor));
        }
    }
}

/// 标准 6.5 秒（390 帧 @ 60fps）紧凑交互演示分镜
pub fn step_standard_events(
    f: u32,
    driver: &HeadlessAppDriver,
    a: &StageAnchors,
    last_cursor: &mut Point<LogicalPx>,
    events: &mut Vec<PlatformEvent>,
) {
    if f < 50 {
        let t = smoothstep(f as f32 / 49.0);
        *last_cursor = pt(
            lerp(332.0, 560.0, t),
            192.0 + (t * std::f32::consts::TAU).sin() * 24.0,
        );
        events.push(ev_move(*last_cursor));
    } else if f < 88 {
        let t = smoothstep((f - 50) as f32 / 37.0);
        let mid = if f < 70 { pt(690.0, 140.0) } else { a.drop_b_init };
        *last_cursor = pt(
            lerp(last_cursor.x.0, mid.x.0, t * 0.25 + 0.08),
            lerp(last_cursor.y.0, mid.y.0, t * 0.25 + 0.08),
        );
        events.push(ev_move(*last_cursor));
    } else if f == 88 {
        let cur_b = driver
            .hit_center_by_id(WidgetId::raw(ID_DROPLET_B))
            .unwrap_or(a.drop_b_init);
        *last_cursor = cur_b;
        events.push(ev_move(*last_cursor));
        events.push(ev_down(*last_cursor));
    } else if f < 118 {
        let t = smoothstep((f - 88) as f32 / 29.0);
        *last_cursor = pt(lerp(544.0, 496.0, t), lerp(204.0, 198.0, t));
        events.push(ev_move(*last_cursor));
    } else if f < 182 {
        let t = smoothstep((f - 118) as f32 / 63.0);
        *last_cursor = pt(lerp(496.0, 676.0, t), lerp(198.0, 210.0, t));
        events.push(ev_move(*last_cursor));
    } else if f == 182 {
        events.push(ev_up(*last_cursor));
    } else if f < 224 {
        *last_cursor = lerp_pt(pt(676.0, 210.0), a.btn_clear, smoothstep((f - 183) as f32 / 40.0));
        events.push(ev_move(*last_cursor));
    } else if f == 224 {
        *last_cursor = a.btn_clear;
        events.push(ev_move(a.btn_clear));
        events.push(ev_down(a.btn_clear));
    } else if f < 228 {
        events.push(ev_move(a.btn_clear));
    } else if f == 228 {
        events.push(ev_up(a.btn_clear));
    } else if f < 248 {
        *last_cursor = lerp_pt(a.btn_clear, a.btn_tinted, smoothstep((f - 229) as f32 / 18.0));
        events.push(ev_move(*last_cursor));
    } else if f == 248 {
        *last_cursor = a.btn_tinted;
        events.push(ev_move(a.btn_tinted));
        events.push(ev_down(a.btn_tinted));
    } else if f < 252 {
        events.push(ev_move(a.btn_tinted));
    } else if f == 252 {
        events.push(ev_up(a.btn_tinted));
    } else if f < 284 {
        *last_cursor = lerp_pt(a.btn_tinted, a.btn_theme, smoothstep((f - 253) as f32 / 30.0));
        events.push(ev_move(*last_cursor));
    } else if f == 284 {
        *last_cursor = a.btn_theme;
        events.push(ev_move(a.btn_theme));
        events.push(ev_down(a.btn_theme));
    } else if f < 288 {
        events.push(ev_move(a.btn_theme));
    } else if f == 288 {
        events.push(ev_up(a.btn_theme));
    } else if f < 320 {
        let cur_b = driver
            .hit_center_by_id(WidgetId::raw(ID_DROPLET_B))
            .unwrap_or_else(|| pt(668.0, 210.0));
        *last_cursor = lerp_pt(a.btn_theme, cur_b, smoothstep((f - 289) as f32 / 30.0));
        events.push(ev_move(*last_cursor));
    } else if f == 320 {
        events.push(ev_down(*last_cursor));
    } else if f < 372 {
        let t = smoothstep((f - 320) as f32 / 51.0);
        *last_cursor = pt(lerp(668.0, 534.0, t), lerp(210.0, 200.0, t));
        events.push(ev_move(*last_cursor));
    } else if f == 372 {
        events.push(ev_up(*last_cursor));
    }
}
