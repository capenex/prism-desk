//! 1.5x HiDPI 静态验收图与 4 秒 60fps 极光流彩动态录屏管线

use crate::{ShowcaseMode, StyleShowcaseApp, WIN_H, WIN_W};
use prism_core::{
    HeadlessAppDriver, Modifiers, MouseButton, PlatformEvent, ThemeId, UiContext, WidgetId,
};
use prism_kit::AuroraMood;
use prism_math::{LogicalPx, Point, ScaleFactor};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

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
        ShowcaseMode::Bento => ThemeId::NordicFrost,
        ShowcaseMode::Aurora => ThemeId::InkNight,
    });
    let dt = 1.0 / 60.0;
    let events = Vec::new();
    for f in 0..8u32 {
        let bgra = driver.step_frame_bgra(&mut app, &mut ctx, &events, dt)?;
        if f == 7 {
            save_bgra_png(out_path, bgra, w, h)?;
        }
    }
    eprintln!(
        "[headless] rendered {w}x{h} ({mode:?}, {mood:?}) -> {}",
        out_path.display()
    );
    Ok(())
}

/// 录制 4 秒 60fps（240 帧）1.5x HiDPI 极光流彩动态视频：
/// 0.0~1.3s 午夜极光流动 + 指针柔和引光；1.3~2.5s 实时拖拽三色音频波形；2.5~4.0s 切换深海潮汐与琥珀日落色盘！
pub fn record_aurora_mp4(mp4_path: &Path, scale_val: f32) -> Result<(), String> {
    if let Some(parent) = mp4_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("create_dir_all failed: {e}"))?;
        }
    }
    let (w, h, scale) = dims_for_scale(scale_val);
    let mut driver = HeadlessAppDriver::new(w, h, scale, env_force_warp())?;
    driver.set_draw_cursor_overlay(true);

    let mut app = StyleShowcaseApp::new(ShowcaseMode::Aurora, AuroraMood::MidnightAurora);
    app.fluid_time = 0.4;
    app.wave_progress = 0.28;
    let mut ctx = UiContext::new(ThemeId::InkNight);

    let mut ffmpeg = Command::new("ffmpeg")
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

    let mut stdin = ffmpeg
        .stdin
        .take()
        .ok_or_else(|| "ffmpeg stdin unavailable".to_string())?;

    let dt = 1.0 / 60.0;
    let total_frames = 240u32;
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

        if f < 75 {
            // 柔和巡航带动背景极光微偏转
            let u = smoothstep(f as f32 / 74.0);
            let cx = 240.0 + 380.0 * u;
            let cy = 220.0 + 95.0 * (u * core::f32::consts::PI).sin();
            events.push(ev_move(pt(cx, cy)));
        } else if let Some(wr) = wave_rect {
            let y_mid = wr.y.0 + wr.height.0 * 0.5;
            let x_start = wr.x.0 + wr.width.0 * 0.28;
            let x_end = wr.x.0 + wr.width.0 * 0.78;
            if f == 75 {
                events.push(ev_move(pt(x_start, y_mid)));
                events.push(ev_down(pt(x_start, y_mid)));
            } else if f <= 145 {
                let u = smoothstep((f - 75) as f32 / 70.0);
                let cx = x_start + (x_end - x_start) * u;
                events.push(ev_move(pt(cx, y_mid)));
            } else if f == 146 {
                events.push(ev_up(pt(x_end, y_mid)));
            } else if f < 162 {
                let u = smoothstep((f - 146) as f32 / 15.0);
                let cx = x_end + (mood_ocean_pt.x.0 - x_end) * u;
                let cy = y_mid + (mood_ocean_pt.y.0 - y_mid) * u;
                events.push(ev_move(pt(cx, cy)));
            } else if f == 162 {
                events.push(ev_down(mood_ocean_pt));
                events.push(ev_up(mood_ocean_pt));
            } else if (198..210).contains(&f) {
                let u = smoothstep((f - 198) as f32 / 11.0);
                let cx = mood_ocean_pt.x.0 + (mood_sunset_pt.x.0 - mood_ocean_pt.x.0) * u;
                let cy = mood_ocean_pt.y.0 + (mood_sunset_pt.y.0 - mood_ocean_pt.y.0) * u;
                events.push(ev_move(pt(cx, cy)));
            } else if f == 210 {
                events.push(ev_down(mood_sunset_pt));
                events.push(ev_up(mood_sunset_pt));
            }
        }

        let bgra = driver.step_frame_bgra(&mut app, &mut ctx, &events, dt)?;
        stdin
            .write_all(bgra)
            .map_err(|e| format!("write MP4 frame {f} failed: {e}"))?;
    }

    drop(stdin);
    let status = ffmpeg
        .wait()
        .map_err(|e| format!("wait ffmpeg MP4 failed: {e}"))?;
    if !status.success() {
        return Err(format!("ffmpeg MP4 exited with {status}"));
    }
    eprintln!(
        "[record] encoded {w}x{h} @ 60fps (4.00s, 240 frames) -> {}",
        mp4_path.display()
    );
    Ok(())
}
