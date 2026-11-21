//! 1.5x HiDPI 静态验收图与 60fps 极光/宣纸/磁流体动态录屏管线

use crate::{ShowcaseMode, StyleShowcaseApp, WIN_H, WIN_W};
use prism_core::{
    HeadlessAppDriver, Modifiers, MouseButton, PlatformEvent, ThemeId, UiContext, WidgetId,
};
use prism_kit::{AuroraMood, InkColor};
use prism_math::{LogicalPx, Point, ScaleFactor};
use std::io::Write;
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};

fn ev_move(position: Point<LogicalPx>) -> PlatformEvent {
    PlatformEvent::PointerMoved {
        position,
        modifiers: Modifiers::default(),
    }
}

fn ev_down(position: Point<LogicalPx>) -> PlatformEvent {
    PlatformEvent::PointerDown {
        position,
        button: MouseButton::Left,
        modifiers: Modifiers::default(),
    }
}

fn ev_up(position: Point<LogicalPx>) -> PlatformEvent {
    PlatformEvent::PointerUp {
        position,
        button: MouseButton::Left,
        modifiers: Modifiers::default(),
    }
}

fn env_force_warp() -> bool {
    std::env::var("PRISM_FORCE_WARP")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

#[inline]
fn dims_for_scale(scale: f32) -> (u32, u32, ScaleFactor) {
    let s = scale.clamp(1.0, 4.0);
    let w = (((WIN_W * s).round() as u32) & !1).max(2);
    let h = (((WIN_H * s).round() as u32) & !1).max(2);
    (w, h, ScaleFactor::new(s))
}

#[inline]
fn pt(x: f32, y: f32) -> Point<LogicalPx> {
    Point::new(LogicalPx(x), LogicalPx(y))
}

#[inline]
fn smoothstep(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn save_bgra_png(path: &Path, bgra: &[u8], w: u32, h: u32) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("create_dir_all failed: {e}"))?;
        }
    }
    let mut child = Command::new("ffmpeg")
        .args([
            "-y",
            "-loglevel",
            "error",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "bgra",
            "-s",
            &format!("{w}x{h}"),
            "-i",
            "-",
            "-frames:v",
            "1",
        ])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("spawn ffmpeg PNG failed: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(bgra)
            .map_err(|e| format!("write bgra to ffmpeg PNG failed: {e}"))?;
    }
    let status = child
        .wait()
        .map_err(|e| format!("wait ffmpeg PNG failed: {e}"))?;
    if !status.success() {
        return Err(format!("ffmpeg PNG exited with {status}"));
    }
    Ok(())
}

fn spawn_ffmpeg_mp4(mp4_path: &Path, w: u32, h: u32) -> Result<(Child, ChildStdin), String> {
    if let Some(parent) = mp4_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("create_dir_all failed: {e}"))?;
        }
    }
    let mut child = Command::new("ffmpeg")
        .args([
            "-y",
            "-loglevel",
            "error",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "bgra",
            "-s",
            &format!("{w}x{h}"),
            "-r",
            "60",
            "-i",
            "-",
            "-c:v",
            "libx264",
            "-profile:v",
            "high",
            "-level:v",
            "5.1",
            "-pix_fmt",
            "yuv420p",
            "-crf",
            "18",
            "-preset",
            "medium",
            "-movflags",
            "+faststart",
        ])
        .arg(mp4_path)
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("spawn ffmpeg MP4 failed: {e}"))?;
    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| "ffmpeg stdin unavailable".to_string())?;
    Ok((child, stdin))
}

/// 导出指定模式与色盘的 HiDPI 静帧 PNG
pub fn export_headless_png(
    out_path: &Path,
    mode: ShowcaseMode,
    mood: AuroraMood,
    scale_val: f32,
) -> Result<(), String> {
    let (w, h, scale) = dims_for_scale(scale_val);
    let mut driver = HeadlessAppDriver::new(w, h, scale, env_force_warp())?;
    driver.set_draw_cursor_overlay(false);

    let mut app = StyleShowcaseApp::new(mode, mood);
    app.fluid_time = match mood {
        AuroraMood::MidnightAurora => 1.35,
        AuroraMood::DeepOcean => 2.10,
        AuroraMood::SunsetGlow => 2.65,
    };
    app.wave_progress = match mood {
        AuroraMood::MidnightAurora => 0.48,
        AuroraMood::DeepOcean => 0.56,
        AuroraMood::SunsetGlow => 0.64,
    };

    let mut ctx = UiContext::new(match mode {
        ShowcaseMode::Bento | ShowcaseMode::Xuan => ThemeId::NordicFrost,
        ShowcaseMode::Aurora | ShowcaseMode::Ferro => ThemeId::InkNight,
    });
    let dt = 1.0 / 60.0;
    let mut events = Vec::new();

    match mode {
        ShowcaseMode::Xuan => {
            // 艺术构图：泼墨主团 + 连续苍劲行笔弧线 + 浓淡副墨 + 朱砂印泥红点睛
            app.xuan_brush.clear_paper();
            let _ = driver.step_frame_bgra(&mut app, &mut ctx, &events, dt)?;
            app.xuan_brush.wetness = 1.24;
            app.xuan_brush.dry_rate = 0.30;
            app.xuan_brush
                .drop_ink([0.25, 0.43], InkColor::HuizhouBlack, 2.20, 0.062);
            app.xuan_brush
                .drop_ink([0.39, 0.31], InkColor::HuizhouBlack, 1.65, 0.042);

            // 推进 28 帧让泼墨晕开水痕
            for _ in 0..28 {
                let _ = driver.step_frame_bgra(&mut app, &mut ctx, &events, dt)?;
            }
            // 挥一笔饱满流畅的禅意水墨弧线（由浓转淡、飞白自然）
            for s in 0..38u32 {
                let u = s as f32 / 37.0;
                let x = 210.0 + 440.0 * u;
                let y = 460.0 - 155.0 * (u * core::f32::consts::PI).sin() + 36.0 * u;
                events.clear();
                if s == 0 {
                    events.push(ev_move(pt(x, y)));
                    events.push(ev_down(pt(x, y)));
                } else if s == 37 {
                    events.push(ev_move(pt(x, y)));
                    events.push(ev_up(pt(x, y)));
                } else {
                    events.push(ev_move(pt(x, y)));
                }
                let _ = driver.step_frame_bgra(&mut app, &mut ctx, &events, dt)?;
            }
            events.clear();
            // 落一滴浓润朱砂印泥红点睛，再晕染 36 帧定格焦墨重边与淡灰水晕，并悬停在「滴浓墨」展示宣纸墨韵外晕！
            app.xuan_brush
                .drop_ink([0.57, 0.62], InkColor::CinnabarRed, 2.05, 0.036);
            for f in 0..38u32 {
                events.clear();
                if f == 24 {
                    if let Some(r) = driver.hit_rect_by_id(crate::ID_XUAN_DROP_BLACK) {
                        events.push(ev_move(pt(r.x.0 + r.width.0 * 0.5, r.y.0 + r.height.0 * 0.5)));
                    }
                }
                let bgra = driver.step_frame_bgra(&mut app, &mut ctx, &events, dt)?;
                if f == 37 {
                    save_bgra_png(out_path, bgra, w, h)?;
                }
            }
        }
        ShowcaseMode::Ferro => {
            app.ferro.field_strength = 1.48;
            app.ferro.spike_sharpness = 1.65;
            let magnet = pt(620.0, 265.0);
            for f in 0..46u32 {
                events.clear();
                if f == 2 {
                    events.push(ev_move(magnet));
                } else if f == 38 {
                    // 靠向右侧液态金属按钮与滑块珠，让组件边缘磁刺随光标激增！
                    if let Some(r) = driver.hit_rect_by_id(crate::ID_FERRO_PULSE) {
                        events.push(ev_move(pt(r.x.0 + r.width.0 * 0.5, r.y.0 + r.height.0 * 0.5)));
                    }
                }
                let bgra = driver.step_frame_bgra(&mut app, &mut ctx, &events, dt)?;
                if f == 45 {
                    save_bgra_png(out_path, bgra, w, h)?;
                }
            }
        }
        ShowcaseMode::Aurora => {
            // 光标停在左侧播放卡右上沿，同时呈现双束极光流光绕边 + 光标聚光追光弧！
            for f in 0..14u32 {
                events.clear();
                if f == 4 {
                    events.push(ev_move(pt(650.0, 128.0)));
                }
                let bgra = driver.step_frame_bgra(&mut app, &mut ctx, &events, dt)?;
                if f == 13 {
                    save_bgra_png(out_path, bgra, w, h)?;
                }
            }
        }
        _ => {
            for f in 0..8u32 {
                let bgra = driver.step_frame_bgra(&mut app, &mut ctx, &events, dt)?;
                if f == 7 {
                    save_bgra_png(out_path, bgra, w, h)?;
                }
            }
        }
    }

    eprintln!(
        "[headless] rendered {w}x{h} ({mode:?}, {mood:?}) -> {}",
        out_path.display()
    );
    Ok(())
}

/// 录制 4.5 秒 60fps（270 帧）1.5x HiDPI 极光帷幕翻卷 + 鼠标拨动漩涡 + 三色盘切换 + 频谱跳动动态视频
pub fn record_aurora_mp4(mp4_path: &Path, scale_val: f32) -> Result<(), String> {
    let (w, h, scale) = dims_for_scale(scale_val);
    let mut driver = HeadlessAppDriver::new(w, h, scale, env_force_warp())?;
    driver.set_draw_cursor_overlay(true);

    let mut app = StyleShowcaseApp::new(ShowcaseMode::Aurora, AuroraMood::MidnightAurora);
    app.fluid_time = 1.1;
    app.wave_progress = 0.28;
    let mut ctx = UiContext::new(ThemeId::InkNight);
    let (mut ffmpeg, mut stdin) = spawn_ffmpeg_mp4(mp4_path, w, h)?;

    let dt = 1.0 / 60.0;
    let total_frames = 270u32;
    let mut events = Vec::with_capacity(4);
    let mut wave_rect = None;
    let mut mood_ocean_pt = pt(960.0, 560.0);
    let mut mood_sunset_pt = pt(1090.0, 560.0);

    for f in 0..total_frames {
        events.clear();
        if f == 2 {
            wave_rect = driver.hit_rect_by_id(crate::ID_WAVE_PROGRESS);
            if let Some(r) = driver.hit_rect_by_id(WidgetId(crate::ID_MOOD_BASE + 1)) {
                mood_ocean_pt = pt(r.x.0 + r.width.0 * 0.5, r.y.0 + r.height.0 * 0.5);
            }
            if let Some(r) = driver.hit_rect_by_id(WidgetId(crate::ID_MOOD_BASE + 2)) {
                mood_sunset_pt = pt(r.x.0 + r.width.0 * 0.5, r.y.0 + r.height.0 * 0.5);
            }
        }

        if f < 82 {
            // 0.0~1.37s：鼠标在午夜北极光主光幕中划出优雅 S 弧，实时拨动激起磁旋涡与追光辉光
            let u = smoothstep(f as f32 / 81.0);
            let cx = 210.0 + 720.0 * u;
            let cy = 320.0 - 145.0 * (u * core::f32::consts::PI * 1.35).sin();
            events.push(ev_move(pt(cx, cy)));
        } else if let Some(wr) = wave_rect {
            let y_mid = wr.y.0 + wr.height.0 * 0.5;
            let x_start = wr.x.0 + wr.width.0 * 0.28;
            let x_end = wr.x.0 + wr.width.0 * 0.80;
            if f == 82 {
                events.push(ev_move(pt(x_start, y_mid)));
                events.push(ev_down(pt(x_start, y_mid)));
            } else if f <= 136 {
                let u = smoothstep((f - 82) as f32 / 54.0);
                let cx = x_start + (x_end - x_start) * u;
                events.push(ev_move(pt(cx, y_mid)));
            } else if f == 137 {
                events.push(ev_up(pt(x_end, y_mid)));
            } else if f < 152 {
                let u = smoothstep((f - 137) as f32 / 14.0);
                let cx = x_end + (mood_ocean_pt.x.0 - x_end) * u;
                let cy = y_mid + (mood_ocean_pt.y.0 - y_mid) * u;
                events.push(ev_move(pt(cx, cy)));
            } else if f == 152 {
                events.push(ev_down(mood_ocean_pt));
                events.push(ev_up(mood_ocean_pt));
            } else if (162..196).contains(&f) {
                // 切入深海荧光后轻扫上方极光帷幕展示漩涡互动
                let u = smoothstep((f - 162) as f32 / 33.0);
                let cx = mood_ocean_pt.x.0 - 260.0 * (u * core::f32::consts::PI).sin();
                let cy = mood_ocean_pt.y.0 - 260.0 * (u * core::f32::consts::PI).sin();
                events.push(ev_move(pt(cx, cy)));
            } else if (196..208).contains(&f) {
                let u = smoothstep((f - 196) as f32 / 11.0);
                let cx = mood_ocean_pt.x.0 + (mood_sunset_pt.x.0 - mood_ocean_pt.x.0) * u;
                let cy = mood_ocean_pt.y.0 + (mood_sunset_pt.y.0 - mood_ocean_pt.y.0) * u;
                events.push(ev_move(pt(cx, cy)));
            } else if f == 208 {
                events.push(ev_down(mood_sunset_pt));
                events.push(ev_up(mood_sunset_pt));
            } else if (216..270).contains(&f) {
                // 切入鎏金晚霞后缓缓扫过金色丝绸光带收尾
                let u = smoothstep((f - 216) as f32 / 53.0);
                let cx = mood_sunset_pt.x.0 - 520.0 * u;
                let cy = mood_sunset_pt.y.0 - 300.0 * u - 55.0 * (u * core::f32::consts::PI).sin();
                events.push(ev_move(pt(cx, cy)));
            }
        }

        let bgra = driver.step_frame_bgra(&mut app, &mut ctx, &events, dt)?;
        stdin
            .write_all(bgra)
            .map_err(|e| format!("write MP4 frame {f} failed: {e}"))?;
    }

    drop(stdin);
    let status = ffmpeg.wait().map_err(|e| format!("wait ffmpeg MP4 failed: {e}"))?;
    if !status.success() {
        return Err(format!("ffmpeg MP4 exited with {status}"));
    }
    eprintln!(
        "[record] encoded {w}x{h} @ 60fps (4.50s, 270 frames) -> {}",
        mp4_path.display()
    );
    Ok(())
}

/// 录制 6 秒 60fps（360 帧）1.5x HiDPI 宣纸滴墨晕染 + 径向波纹切入液态水银磁流体演示视频：
/// - 0.0~3.0s：宣纸落浓墨 -> 拖笔挥毫 -> 纤维毛细晕染与水痕外扩 -> 点击「落朱砂」点睛；
/// - 3.0~6.0s：点击「液态磁流体」460ms 径向波纹切入 -> 鼠标绕行拉出液态水银磁桥与 3D 尖刺 -> 点击激发脉冲驻波！
pub fn record_xuan_ferro_mp4(mp4_path: &Path, scale_val: f32) -> Result<(), String> {
    let (w, h, scale) = dims_for_scale(scale_val);
    let mut driver = HeadlessAppDriver::new(w, h, scale, env_force_warp())?;
    driver.set_draw_cursor_overlay(true);

    let mut app = StyleShowcaseApp::new(ShowcaseMode::Xuan, AuroraMood::MidnightAurora);
    app.xuan_brush.clear_paper();
    app.xuan_brush.wetness = 1.18;
    app.xuan_brush.dry_rate = 0.34;
    app.ferro.field_strength = 1.35;
    app.ferro.spike_sharpness = 1.45;
    let mut ctx = UiContext::new(ThemeId::NordicFrost);
    let (mut ffmpeg, mut stdin) = spawn_ffmpeg_mp4(mp4_path, w, h)?;

    let dt = 1.0 / 60.0;
    let total_frames = 360u32;
    let mut events = Vec::with_capacity(4);
    let mut ferro_tab_pt = pt(1110.0, 42.0);
    let mut drop_red_pt = pt(1095.0, 315.0);

    for f in 0..total_frames {
        events.clear();
        if f == 2 {
            if let Some(r) = driver.hit_rect_by_id(crate::ID_MODE_FERRO) {
                ferro_tab_pt = pt(r.x.0 + r.width.0 * 0.5, r.y.0 + r.height.0 * 0.5);
            }
            if let Some(r) = driver.hit_rect_by_id(crate::ID_XUAN_DROP_RED) {
                drop_red_pt = pt(r.x.0 + r.width.0 * 0.5, r.y.0 + r.height.0 * 0.5);
            }
        }

        // 前半 3s（帧 0..180）：宣纸滴墨、挥毫、水痕扩散与点朱砂
        if f == 8 {
            events.push(ev_move(pt(330.0, 310.0)));
            app.xuan_brush
                .drop_ink([0.275, 0.445], InkColor::HuizhouBlack, 1.85, 0.056);
        } else if (28..84).contains(&f) {
            let u = smoothstep((f - 28) as f32 / 55.0);
            let x = 230.0 + 390.0 * u;
            let y = 450.0 - 150.0 * (u * core::f32::consts::PI).sin() + 30.0 * u;
            if f == 28 {
                events.push(ev_move(pt(x, y)));
                events.push(ev_down(pt(x, y)));
            } else if f == 83 {
                events.push(ev_move(pt(x, y)));
                events.push(ev_up(pt(x, y)));
            } else {
                events.push(ev_move(pt(x, y)));
            }
        } else if (102..118).contains(&f) {
            let u = smoothstep((f - 102) as f32 / 15.0);
            let cx = 620.0 + (drop_red_pt.x.0 - 620.0) * u;
            let cy = 480.0 + (drop_red_pt.y.0 - 480.0) * u;
            events.push(ev_move(pt(cx, cy)));
        } else if f == 118 {
            events.push(ev_down(drop_red_pt));
            events.push(ev_up(drop_red_pt));
        } else if (162..180).contains(&f) {
            let u = smoothstep((f - 162) as f32 / 17.0);
            let cx = drop_red_pt.x.0 + (ferro_tab_pt.x.0 - drop_red_pt.x.0) * u;
            let cy = drop_red_pt.y.0 + (ferro_tab_pt.y.0 - drop_red_pt.y.0) * u;
            events.push(ev_move(pt(cx, cy)));
        } else if f == 180 {
            // 3.0s：点击「液态磁流体」触发 460ms 径向波纹转场！
            events.push(ev_down(ferro_tab_pt));
            events.push(ev_up(ferro_tab_pt));
        } else if (195..296).contains(&f) {
            // 后半 3s：鼠标沿优美弧线贴近主磁流体，拉出丝滑液态水银桥并激起翻涌 3D 尖刺
            let u = (f - 195) as f32 / 100.0;
            let ang = -0.65 + u * 3.85;
            let rx = 185.0 + 38.0 * (u * core::f32::consts::PI).sin();
            let ry = 132.0;
            let cx = 600.0 + ang.cos() * rx;
            let cy = 340.0 + ang.sin() * ry;
            events.push(ev_move(pt(cx, cy)));
        } else if (296..308).contains(&f) {
            let u = smoothstep((f - 296) as f32 / 11.0);
            let start_ang: f32 = -0.65 + 3.85;
            let sx = 600.0 + start_ang.cos() * 185.0;
            let sy = 340.0 + start_ang.sin() * 132.0;
            let cx = sx + (640.0 - sx) * u;
            let cy = sy + (335.0 - sy) * u;
            events.push(ev_move(pt(cx, cy)));
        } else if f == 308 {
            // 点击舞台中央激发液态金属高能脉冲驻波！
            events.push(ev_down(pt(640.0, 335.0)));
            events.push(ev_up(pt(640.0, 335.0)));
        }

        let bgra = driver.step_frame_bgra(&mut app, &mut ctx, &events, dt)?;
        stdin
            .write_all(bgra)
            .map_err(|e| format!("write Xuan+Ferro MP4 frame {f} failed: {e}"))?;
    }

    drop(stdin);
    let status = ffmpeg.wait().map_err(|e| format!("wait ffmpeg MP4 failed: {e}"))?;
    if !status.success() {
        return Err(format!("ffmpeg MP4 exited with {status}"));
    }
    eprintln!(
        "[record] encoded {w}x{h} @ 60fps (6.00s, 360 frames) -> {}",
        mp4_path.display()
    );
    Ok(())
}

fn lerp_pt(a: Point<LogicalPx>, b: Point<LogicalPx>, u: f32) -> Point<LogicalPx> {
    let t = smoothstep(u);
    pt(a.x.0 + (b.x.0 - a.x.0) * t, a.y.0 + (b.y.0 - a.y.0) * t)
}

fn rect_center(r: prism_math::Rect<LogicalPx>) -> Point<LogicalPx> {
    pt(r.x.0 + r.width.0 * 0.5, r.y.0 + r.height.0 * 0.5)
}

/// 录制 6 秒 60fps（360 帧）1.5x HiDPI 三大主题组件级纯 GPU 特效交互演示视频：
/// - 0.0~2.0s：磁流体页——切「强磁」分段胶囊 -> 拖尖刺水银滑块 -> 拨水银珠开关 -> 点击「释放脉冲」长刺钮；
/// - 2.0~4.0s：极光页——切极光流彩 -> 沿发光绕边划过光标聚光弧 -> 拨「空间环绕」极光开关 -> 拖「光幕亮度」滑块；
/// - 4.0~6.0s：宣纸页——切宣纸水墨 -> 悬停「滴浓墨」绽放墨韵外晕 -> 点「落朱砂」石印章钮 -> 挥毫落墨收尾！
pub fn record_widgets_showcase_mp4(mp4_path: &Path, scale_val: f32) -> Result<(), String> {
    let (w, h, scale) = dims_for_scale(scale_val);
    let mut driver = HeadlessAppDriver::new(w, h, scale, env_force_warp())?;
    driver.set_draw_cursor_overlay(true);

    let mut app = StyleShowcaseApp::new(ShowcaseMode::Ferro, AuroraMood::MidnightAurora);
    app.ferro.field_strength = 1.10;
    app.ferro.spike_sharpness = 1.15;
    let mut ctx = UiContext::new(ThemeId::InkNight);
    let (mut ffmpeg, mut stdin) = spawn_ffmpeg_mp4(mp4_path, w, h)?;

    let dt = 1.0 / 60.0;
    let total_frames = 360u32;
    let mut events = Vec::with_capacity(4);

    let mut p_ferro_high = pt(1110.0, 200.0);
    let mut p_ferro_spike_l = pt(930.0, 325.0);
    let mut p_ferro_spike_r = pt(1120.0, 325.0);
    let mut p_ferro_sw = pt(1125.0, 415.0);
    let mut p_ferro_pulse = pt(965.0, 565.0);
    let mut p_tab_aurora = pt(920.0, 42.0);
    let mut p_tab_xuan = pt(1015.0, 42.0);
    let mut p_aurora_sw = pt(860.0, 565.0);
    let mut p_aurora_sl_l = pt(820.0, 618.0);
    let mut p_aurora_sl_r = pt(1040.0, 618.0);
    let mut p_xuan_black = pt(960.0, 320.0);
    let mut p_xuan_red = pt(1095.0, 320.0);

    for f in 0..total_frames {
        events.clear();
        if f == 2 {
            if let Some(r) = driver.hit_rect_by_id(crate::ID_FERRO_FIELD_HIGH) { p_ferro_high = rect_center(r); }
            if let Some(r) = driver.hit_rect_by_id(crate::ID_FERRO_SPIKE_SLIDER) {
                p_ferro_spike_l = pt(r.x.0 + r.width.0 * 0.28, r.y.0 + r.height.0 * 0.5);
                p_ferro_spike_r = pt(r.x.0 + r.width.0 * 0.92, r.y.0 + r.height.0 * 0.5);
            }
            if let Some(r) = driver.hit_rect_by_id(crate::ID_FERRO_FOLLOW_SW) { p_ferro_sw = rect_center(r); }
            if let Some(r) = driver.hit_rect_by_id(crate::ID_FERRO_PULSE) { p_ferro_pulse = rect_center(r); }
            if let Some(r) = driver.hit_rect_by_id(crate::ID_MODE_AURORA) { p_tab_aurora = rect_center(r); }
            if let Some(r) = driver.hit_rect_by_id(crate::ID_MODE_XUAN) { p_tab_xuan = rect_center(r); }
        }
        if f == 124 {
            if let Some(r) = driver.hit_rect_by_id(crate::ID_AURORA_SPATIAL_SW) { p_aurora_sw = rect_center(r); }
            if let Some(r) = driver.hit_rect_by_id(crate::ID_AURORA_BRIGHT_SLIDER) {
                p_aurora_sl_l = pt(r.x.0 + r.width.0 * 0.25, r.y.0 + r.height.0 * 0.5);
                p_aurora_sl_r = pt(r.x.0 + r.width.0 * 0.96, r.y.0 + r.height.0 * 0.5);
            }
        }
        if f == 246 {
            if let Some(r) = driver.hit_rect_by_id(crate::ID_XUAN_DROP_BLACK) { p_xuan_black = rect_center(r); }
            if let Some(r) = driver.hit_rect_by_id(crate::ID_XUAN_DROP_RED) { p_xuan_red = rect_center(r); }
        }

        // === 0.0~2.0s (帧 0..120)：磁流体组件全套交互 ===
        if f < 20 {
            events.push(ev_move(lerp_pt(pt(480.0, 320.0), p_ferro_high, f as f32 / 19.0)));
        } else if f == 20 {
            events.push(ev_down(p_ferro_high));
            events.push(ev_up(p_ferro_high));
        } else if f < 34 {
            events.push(ev_move(lerp_pt(p_ferro_high, p_ferro_spike_l, (f - 20) as f32 / 13.0)));
        } else if f == 34 {
            events.push(ev_down(p_ferro_spike_l));
        } else if f <= 62 {
            events.push(ev_move(lerp_pt(p_ferro_spike_l, p_ferro_spike_r, (f - 34) as f32 / 28.0)));
        } else if f == 63 {
            events.push(ev_up(p_ferro_spike_r));
        } else if f < 76 {
            events.push(ev_move(lerp_pt(p_ferro_spike_r, p_ferro_sw, (f - 63) as f32 / 12.0)));
        } else if f == 76 {
            events.push(ev_down(p_ferro_sw));
            events.push(ev_up(p_ferro_sw));
        } else if f < 92 {
            events.push(ev_move(lerp_pt(p_ferro_sw, p_ferro_pulse, (f - 76) as f32 / 15.0)));
        } else if f == 92 {
            events.push(ev_down(p_ferro_pulse));
            events.push(ev_up(p_ferro_pulse));
        } else if f < 120 {
            events.push(ev_move(lerp_pt(p_ferro_pulse, p_tab_aurora, (f - 92) as f32 / 27.0)));
        }
        // === 2.0~4.0s (帧 120..240)：极光旋转光束绕边 + 开关 + 滑块 ===
        else if f == 120 {
            events.push(ev_down(p_tab_aurora));
            events.push(ev_up(p_tab_aurora));
        } else if (128..168).contains(&f) {
            // 沿左侧极光卡片上边与右边滑动，点亮光标追光聚光弧！
            let u = smoothstep((f - 128) as f32 / 39.0);
            let cx = 240.0 + 440.0 * u;
            let cy = 96.0 + 18.0 * (u * core::f32::consts::PI).sin();
            events.push(ev_move(pt(cx, cy)));
        } else if (168..184).contains(&f) {
            events.push(ev_move(lerp_pt(pt(680.0, 96.0), p_aurora_sw, (f - 168) as f32 / 15.0)));
        } else if f == 184 {
            events.push(ev_down(p_aurora_sw));
            events.push(ev_up(p_aurora_sw));
        } else if (185..198).contains(&f) {
            events.push(ev_move(lerp_pt(p_aurora_sw, p_aurora_sl_l, (f - 185) as f32 / 12.0)));
        } else if f == 198 {
            events.push(ev_down(p_aurora_sl_l));
        } else if (199..=222).contains(&f) {
            events.push(ev_move(lerp_pt(p_aurora_sl_l, p_aurora_sl_r, (f - 198) as f32 / 24.0)));
        } else if f == 223 {
            events.push(ev_up(p_aurora_sl_r));
        } else if (224..240).contains(&f) {
            events.push(ev_move(lerp_pt(p_aurora_sl_r, p_tab_xuan, (f - 224) as f32 / 15.0)));
        }
        // === 4.0~6.0s (帧 240..360)：宣纸纤维毛边悬停墨晕 + 朱砂石印按钮 ===
        else if f == 240 {
            events.push(ev_down(p_tab_xuan));
            events.push(ev_up(p_tab_xuan));
        } else if (250..272).contains(&f) {
            events.push(ev_move(lerp_pt(p_tab_xuan, p_xuan_black, (f - 250) as f32 / 21.0)));
        } else if f == 278 {
            events.push(ev_down(p_xuan_black));
            events.push(ev_up(p_xuan_black));
        } else if (282..298).contains(&f) {
            events.push(ev_move(lerp_pt(p_xuan_black, p_xuan_red, (f - 282) as f32 / 15.0)));
        } else if f == 302 {
            events.push(ev_down(p_xuan_red));
            events.push(ev_up(p_xuan_red));
        } else if (308..354).contains(&f) {
            let u = smoothstep((f - 308) as f32 / 45.0);
            let x = 220.0 + 380.0 * u;
            let y = 445.0 - 125.0 * (u * core::f32::consts::PI).sin();
            if f == 308 {
                events.push(ev_move(pt(x, y)));
                events.push(ev_down(pt(x, y)));
            } else if f == 353 {
                events.push(ev_move(pt(x, y)));
                events.push(ev_up(pt(x, y)));
            } else {
                events.push(ev_move(pt(x, y)));
            }
        }

        let bgra = driver.step_frame_bgra(&mut app, &mut ctx, &events, dt)?;
        stdin
            .write_all(bgra)
            .map_err(|e| format!("write widgets MP4 frame {f} failed: {e}"))?;
    }

    drop(stdin);
    let status = ffmpeg.wait().map_err(|e| format!("wait ffmpeg MP4 failed: {e}"))?;
    if !status.success() {
        return Err(format!("ffmpeg MP4 exited with {status}"));
    }
    eprintln!(
        "[record] encoded {w}x{h} @ 60fps (6.00s, 360 frames) -> {}",
        mp4_path.display()
    );
    Ok(())
}
