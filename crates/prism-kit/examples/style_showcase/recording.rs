//! 1.5x HiDPI 静态验收图与 60fps 极光 30s 三主题 / 宣纸 / 磁流体动态录屏管线

use crate::{ShowcaseMode, StyleShowcaseApp, WIN_H, WIN_W};
use prism_core::{
    HeadlessAppDriver, Modifiers, MouseButton, PlatformEvent, ThemeId, UiContext, WidgetId,
};
use prism_kit::{AuroraMood, InkColor};
use prism_math::{LogicalPx, Point, Rect, ScaleFactor};
use std::io::Write;
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};

fn ev_move(position: Point<LogicalPx>) -> PlatformEvent {
    PlatformEvent::PointerMoved { position, modifiers: Modifiers::default() }
}
fn ev_down(position: Point<LogicalPx>) -> PlatformEvent {
    PlatformEvent::PointerDown { position, button: MouseButton::Left, modifiers: Modifiers::default() }
}
fn ev_up(position: Point<LogicalPx>) -> PlatformEvent {
    PlatformEvent::PointerUp { position, button: MouseButton::Left, modifiers: Modifiers::default() }
}
fn push_click(events: &mut Vec<PlatformEvent>, p: Point<LogicalPx>) {
    events.push(ev_move(p));
    events.push(ev_down(p));
    events.push(ev_up(p));
}
fn env_force_warp() -> bool {
    std::env::var("PRISM_FORCE_WARP").map(|v| v == "1" || v.eq_ignore_ascii_case("true")).unwrap_or(false)
}
#[inline]
fn dims_for_scale(scale: f32) -> (u32, u32, ScaleFactor) {
    let s = scale.clamp(1.0, 4.0);
    ((((WIN_W * s).round() as u32) & !1).max(2), (((WIN_H * s).round() as u32) & !1).max(2), ScaleFactor::new(s))
}
#[inline]
fn pt(x: f32, y: f32) -> Point<LogicalPx> { Point::new(LogicalPx(x), LogicalPx(y)) }
#[inline]
fn smoothstep(t: f32) -> f32 { let x = t.clamp(0.0, 1.0); x * x * (3.0 - 2.0 * x) }
#[inline]
fn lerp_pt(a: Point<LogicalPx>, b: Point<LogicalPx>, u: f32) -> Point<LogicalPx> {
    let t = smoothstep(u);
    pt(a.x.0 + (b.x.0 - a.x.0) * t, a.y.0 + (b.y.0 - a.y.0) * t)
}
#[inline]
fn rect_center(r: Rect<LogicalPx>) -> Point<LogicalPx> {
    pt(r.x.0 + r.width.0 * 0.5, r.y.0 + r.height.0 * 0.5)
}

fn save_bgra_png(path: &Path, bgra: &[u8], w: u32, h: u32) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("create_dir_all failed: {e}"))?;
        }
    }
    let mut child = Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "bgra", "-s", &format!("{w}x{h}"), "-i", "-", "-frames:v", "1"])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("spawn ffmpeg PNG failed: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(bgra).map_err(|e| format!("write bgra PNG failed: {e}"))?;
    }
    let status = child.wait().map_err(|e| format!("wait ffmpeg PNG failed: {e}"))?;
    if !status.success() { return Err(format!("ffmpeg PNG exited with {status}")); }
    Ok(())
}

fn spawn_ffmpeg_mp4(mp4_path: &Path, w: u32, h: u32, crf: &str, preset: &str) -> Result<(Child, ChildStdin), String> {
    if let Some(parent) = mp4_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("create_dir_all failed: {e}"))?;
        }
    }
    let mut child = Command::new("ffmpeg")
        .args([
            "-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "bgra",
            "-s", &format!("{w}x{h}"), "-r", "60", "-i", "-",
            "-c:v", "libx264", "-profile:v", "high", "-level:v", "5.1",
            "-pix_fmt", "yuv420p", "-crf", crf, "-preset", preset, "-movflags", "+faststart",
        ])
        .arg(mp4_path)
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("spawn ffmpeg MP4 failed: {e}"))?;
    let stdin = child.stdin.take().ok_or_else(|| "ffmpeg stdin unavailable".to_string())?;
    Ok((child, stdin))
}

fn finish_ffmpeg(mut child: Child, stdin: ChildStdin, mp4_path: &Path, w: u32, h: u32, frames: u32) -> Result<(), String> {
    drop(stdin);
    let status = child.wait().map_err(|e| format!("wait ffmpeg MP4 failed: {e}"))?;
    if !status.success() { return Err(format!("ffmpeg MP4 exited with {status}")); }
    eprintln!("[record] encoded {w}x{h} @ 60fps ({:.2}s, {frames} frames) -> {}", frames as f32 / 60.0, mp4_path.display());
    Ok(())
}

/// 导出指定模式与色盘的 HiDPI 静帧 PNG（极光模式定格在强低音鼓点爆发瞬间）
pub fn export_headless_png(
    out_path: &Path, mode: ShowcaseMode, mood: AuroraMood, kp_opt: Option<f32>, scale_val: f32,
) -> Result<(), String> {
    let (w, h, scale) = dims_for_scale(scale_val);
    let mut driver = HeadlessAppDriver::new(w, h, scale, env_force_warp())?;
    driver.set_draw_cursor_overlay(false);

    let mut app = StyleShowcaseApp::new(mode, mood);
    if let Some(kp) = kp_opt { app.aurora_kp = kp.clamp(0.0, 1.0); }
    app.fluid_time = match mood {
        AuroraMood::MidnightAurora => 1.35,
        AuroraMood::DeepOcean => 2.10,
        AuroraMood::SunsetGlow => 2.65,
    };
    app.wave_progress = match mood {
        AuroraMood::MidnightAurora => 0.52,
        AuroraMood::DeepOcean => 0.58,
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
            app.xuan_brush.clear_paper();
            let _ = driver.step_frame_bgra(&mut app, &mut ctx, &events, dt)?;
            app.xuan_brush.wetness = 1.24;
            app.xuan_brush.dry_rate = 0.30;
            app.xuan_brush.drop_ink([0.25, 0.43], InkColor::HuizhouBlack, 2.20, 0.062);
            app.xuan_brush.drop_ink([0.39, 0.31], InkColor::HuizhouBlack, 1.65, 0.042);
            for _ in 0..28 { let _ = driver.step_frame_bgra(&mut app, &mut ctx, &events, dt)?; }
            for s in 0..38u32 {
                let u = s as f32 / 37.0;
                let p = pt(210.0 + 440.0 * u, 460.0 - 155.0 * (u * core::f32::consts::PI).sin() + 36.0 * u);
                events.clear();
                events.push(ev_move(p));
                if s == 0 { events.push(ev_down(p)); } else if s == 37 { events.push(ev_up(p)); }
                let _ = driver.step_frame_bgra(&mut app, &mut ctx, &events, dt)?;
            }
            app.xuan_brush.drop_ink([0.57, 0.62], InkColor::CinnabarRed, 2.05, 0.036);
            for f in 0..38u32 {
                events.clear();
                if f == 24 {
                    if let Some(r) = driver.hit_rect_by_id(crate::ID_XUAN_DROP_BLACK) { events.push(ev_move(rect_center(r))); }
                }
                let bgra = driver.step_frame_bgra(&mut app, &mut ctx, &events, dt)?;
                if f == 37 { save_bgra_png(out_path, bgra, w, h)?; }
            }
        }
        ShowcaseMode::Ferro => {
            app.ferro.field_strength = 1.48;
            app.ferro.spike_sharpness = 1.65;
            for f in 0..46u32 {
                events.clear();
                if f == 2 { events.push(ev_move(pt(620.0, 265.0))); }
                else if f == 38 {
                    if let Some(r) = driver.hit_rect_by_id(crate::ID_FERRO_PULSE) { events.push(ev_move(rect_center(r))); }
                }
                let bgra = driver.step_frame_bgra(&mut app, &mut ctx, &events, dt)?;
                if f == 45 { save_bgra_png(out_path, bgra, w, h)?; }
            }
        }
        ShowcaseMode::Aurora => {
            // 推进至 124 BPM 第 2 拍强低音鼓点峰值瞬间（第 59 帧 ≈ 0.983s，刚触发底鼓冲击波峰高耸 + 24 频段满格 + 太阳风火花爆闪）
            let storm = app.aurora_kp >= 0.65;
            for f in 0..60u32 {
                events.clear();
                if f == 6 { events.push(ev_move(if storm { pt(676.0, 215.0) } else { pt(420.0, 96.0) })); }
                if f == 56 { app.mhd_wave.inject_impulse(0.26, 11.5); app.mhd_wave.inject_impulse(0.62, -9.8); }
                let bgra = driver.step_frame_bgra(&mut app, &mut ctx, &events, dt)?;
                if f == 59 { save_bgra_png(out_path, bgra, w, h)?; }
            }
        }
        _ => {
            for f in 0..8u32 {
                let bgra = driver.step_frame_bgra(&mut app, &mut ctx, &events, dt)?;
                if f == 7 { save_bgra_png(out_path, bgra, w, h)?; }
            }
        }
    }
    eprintln!("[headless] rendered {w}x{h} ({mode:?}, {mood:?}) -> {}", out_path.display());
    Ok(())
}

/// 录制 30 秒 60fps（1800 帧）1.5x HiDPI 三大极光主题各 10 秒 Phase 2 音频共振长版演示：
/// - 0..10s 午夜北极光：Kp 3 -> Kp 8.5 磁暴、绕卡电弧火花、MHD 声波与磁重联爆发
/// - 10..20s 深海荧光：460ms 径向波纹切换、拖拽 MHD 声波进度条、光标漩涡拨动与监听开关演示
/// - 20..30s 鎏金晚霞：460ms 径向波纹切换、拉升 Kp 9.0 超级磁暴强鼓点共振收尾
pub fn record_aurora_3themes_30s_mp4(mp4_path: &Path, scale_val: f32) -> Result<(), String> {
    let (w, h, scale) = dims_for_scale(scale_val);
    let mut driver = HeadlessAppDriver::new(w, h, scale, env_force_warp())?;
    driver.set_draw_cursor_overlay(true);

    let mut app = StyleShowcaseApp::new(ShowcaseMode::Aurora, AuroraMood::MidnightAurora);
    app.aurora_kp = 0.143; // Kp 3.0 起步
    app.solar_wind_enabled = true;
    app.fluid_time = 1.2;
    app.wave_progress = 0.34;
    let mut ctx = UiContext::new(ThemeId::InkNight);
    let (ffmpeg, mut stdin) = spawn_ffmpeg_mp4(mp4_path, w, h, "20", "fast")?;

    let dt = 1.0 / 60.0;
    let total_frames = 1800u32;
    let mut events = Vec::with_capacity(4);
    let mut kp_r = Rect::new(LogicalPx(800.0), LogicalPx(612.0), LogicalPx(224.0), LogicalPx(28.0));
    let mut wave_r = Rect::new(LogicalPx(64.0), LogicalPx(430.0), LogicalPx(560.0), LogicalPx(64.0));
    let mut solar_sw_pt = pt(1110.0, 575.0);
    let mut audio_sw_pt = pt(170.0, 620.0);
    let mut mood_ocean_pt = pt(960.0, 520.0);
    let mut mood_sunset_pt = pt(1090.0, 520.0);

    let kp_pt = |r: Rect<LogicalPx>, frac: f32| {
        pt(r.x.0 + 12.0 + (r.width.0 - 24.0) * frac.clamp(0.0, 1.0), r.y.0 + r.height.0 * 0.5)
    };
    let wave_pt = |r: Rect<LogicalPx>, frac: f32| {
        pt(r.x.0 + 12.0 + (r.width.0 - 24.0) * frac.clamp(0.0, 1.0), r.y.0 + r.height.0 * 0.5)
    };

    for f in 0..total_frames {
        events.clear();
        if f == 2 {
            if let Some(r) = driver.hit_rect_by_id(crate::ID_AURORA_KP_SLIDER) { kp_r = r; }
            if let Some(r) = driver.hit_rect_by_id(crate::ID_WAVE_PROGRESS) { wave_r = r; }
            if let Some(r) = driver.hit_rect_by_id(crate::ID_AURORA_SOLAR_SW) { solar_sw_pt = rect_center(r); }
            if let Some(r) = driver.hit_rect_by_id(crate::ID_AURORA_AUDIO_SW) { audio_sw_pt = rect_center(r); }
            if let Some(r) = driver.hit_rect_by_id(WidgetId(crate::ID_MOOD_BASE + 1)) { mood_ocean_pt = rect_center(r); }
            if let Some(r) = driver.hit_rect_by_id(WidgetId(crate::ID_MOOD_BASE + 2)) { mood_sunset_pt = rect_center(r); }
        }

        // === 段 1 (0..10s, 帧 0..600)：午夜北极光 ===
        if f < 90 {
            events.push(ev_move(lerp_pt(pt(320.0, 130.0), kp_pt(kp_r, 0.143), f as f32 / 89.0)));
        } else if f == 90 {
            let p = kp_pt(kp_r, 0.143);
            events.push(ev_move(p));
            events.push(ev_down(p));
        } else if f <= 268 {
            let frac = 0.143 + (0.93 - 0.143) * smoothstep((f - 90) as f32 / 178.0);
            events.push(ev_move(kp_pt(kp_r, frac)));
        } else if f == 269 {
            events.push(ev_up(kp_pt(kp_r, 0.93)));
        } else if f < 298 {
            events.push(ev_move(lerp_pt(kp_pt(kp_r, 0.93), pt(250.0, 88.0), (f - 269) as f32 / 28.0)));
        } else if f < 412 {
            let u = smoothstep((f - 298) as f32 / 113.0);
            let p = if u < 0.55 {
                let s = u / 0.55;
                pt(250.0 + 448.0 * s, 88.0 + 18.0 * (s * core::f32::consts::PI).sin())
            } else {
                let s = (u - 0.55) / 0.45;
                pt(698.0 + 8.0 * (s * core::f32::consts::PI).sin(), 88.0 + 360.0 * s)
            };
            events.push(ev_move(p));
        } else if f < 436 {
            events.push(ev_move(lerp_pt(pt(698.0, 448.0), solar_sw_pt, (f - 412) as f32 / 23.0)));
        } else if f == 436 || f == 468 {
            push_click(&mut events, solar_sw_pt);
        } else if (480..540).contains(&f) {
            events.push(ev_move(lerp_pt(solar_sw_pt, pt(420.0, 420.0), (f - 480) as f32 / 59.0)));
        } else if (540..600).contains(&f) {
            events.push(ev_move(lerp_pt(pt(420.0, 420.0), mood_ocean_pt, (f - 540) as f32 / 59.0)));
        }
        // === 段 2 (10..20s, 帧 600..1200)：深海荧光 ===
        else if f == 600 {
            push_click(&mut events, mood_ocean_pt);
        } else if (624..660).contains(&f) {
            events.push(ev_move(lerp_pt(mood_ocean_pt, kp_pt(kp_r, 0.93), (f - 624) as f32 / 35.0)));
        } else if f == 660 {
            let p = kp_pt(kp_r, 0.93);
            events.push(ev_move(p));
            events.push(ev_down(p));
        } else if (661..=708).contains(&f) {
            let frac = 0.93 + (0.60 - 0.93) * smoothstep((f - 660) as f32 / 48.0);
            events.push(ev_move(kp_pt(kp_r, frac)));
        } else if f == 709 {
            events.push(ev_up(kp_pt(kp_r, 0.60)));
        } else if (710..742).contains(&f) {
            events.push(ev_move(lerp_pt(kp_pt(kp_r, 0.60), wave_pt(wave_r, 0.36), (f - 710) as f32 / 31.0)));
        } else if f == 742 {
            let p = wave_pt(wave_r, 0.36);
            events.push(ev_move(p));
            events.push(ev_down(p));
        } else if (743..=855).contains(&f) {
            let frac = 0.36 + (0.76 - 0.36) * smoothstep((f - 742) as f32 / 113.0);
            events.push(ev_move(wave_pt(wave_r, frac)));
        } else if f == 856 {
            events.push(ev_up(wave_pt(wave_r, 0.76)));
        } else if (857..1075).contains(&f) {
            let u = (f - 857) as f32 / 217.0;
            let ang = u * core::f32::consts::TAU;
            let p = pt(560.0 + ang.sin() * 240.0, 220.0 + (ang * 2.0).sin() * 110.0);
            events.push(ev_move(p));
        } else if (1075..1105).contains(&f) {
            events.push(ev_move(lerp_pt(pt(560.0, 220.0), audio_sw_pt, (f - 1075) as f32 / 29.0)));
        } else if f == 1105 || f == 1145 {
            push_click(&mut events, audio_sw_pt);
        } else if (1146..1200).contains(&f) {
            events.push(ev_move(lerp_pt(audio_sw_pt, mood_sunset_pt, (f - 1146) as f32 / 53.0)));
        }
        // === 段 3 (20..30s, 帧 1200..1800)：鎏金晚霞 ===
        else if f == 1200 {
            push_click(&mut events, mood_sunset_pt);
        } else if (1228..1260).contains(&f) {
            events.push(ev_move(lerp_pt(mood_sunset_pt, kp_pt(kp_r, 0.60), (f - 1228) as f32 / 31.0)));
        } else if f == 1260 {
            let p = kp_pt(kp_r, 0.60);
            events.push(ev_move(p));
            events.push(ev_down(p));
        } else if (1261..=1340).contains(&f) {
            let frac = 0.60 + (1.0 - 0.60) * smoothstep((f - 1260) as f32 / 80.0);
            events.push(ev_move(kp_pt(kp_r, frac)));
        } else if f == 1341 {
            events.push(ev_up(kp_pt(kp_r, 1.0)));
        } else if (1342..1580).contains(&f) {
            let u = smoothstep((f - 1342) as f32 / 237.0);
            let p = if u < 0.50 {
                let s = u / 0.50;
                pt(980.0 - 700.0 * s, 96.0 + 30.0 * (s * core::f32::consts::PI).sin())
            } else {
                let s = (u - 0.50) / 0.50;
                pt(280.0 + 406.0 * s, 96.0 + 124.0 * s + 22.0 * (s * core::f32::consts::TAU).sin())
            };
            events.push(ev_move(p));
        } else if (1580..1800).contains(&f) {
            let u = (f - 1580) as f32 / 219.0;
            events.push(ev_move(pt(686.0 + (u * core::f32::consts::TAU).sin() * 24.0, 220.0 + (u * core::f32::consts::PI).sin() * 36.0)));
        }

        let bgra = driver.step_frame_bgra(&mut app, &mut ctx, &events, dt)?;
        stdin.write_all(bgra).map_err(|e| format!("write 30s MP4 frame {f} failed: {e}"))?;
    }
    finish_ffmpeg(ffmpeg, stdin, mp4_path, w, h, total_frames)
}

/// 录制 5.5 秒 60fps（330 帧）极光 Phase 1 紧凑演示
pub fn record_aurora_mp4(mp4_path: &Path, scale_val: f32) -> Result<(), String> {
    let (w, h, scale) = dims_for_scale(scale_val);
    let mut driver = HeadlessAppDriver::new(w, h, scale, env_force_warp())?;
    driver.set_draw_cursor_overlay(true);
    let mut app = StyleShowcaseApp::new(ShowcaseMode::Aurora, AuroraMood::MidnightAurora);
    app.aurora_kp = 0.143;
    app.solar_wind_enabled = true;
    app.fluid_time = 1.2;
    app.wave_progress = 0.36;
    let mut ctx = UiContext::new(ThemeId::InkNight);
    let (ffmpeg, mut stdin) = spawn_ffmpeg_mp4(mp4_path, w, h, "18", "medium")?;
    let (dt, total_frames) = (1.0 / 60.0, 330u32);
    let mut events = Vec::with_capacity(4);
    let (mut kp_s, mut kp_e) = (pt(820.0, 620.0), pt(1060.0, 620.0));
    let (mut sw_p, mut oc_p, mut su_p) = (pt(1110.0, 575.0), pt(960.0, 520.0), pt(1090.0, 520.0));

    for f in 0..total_frames {
        events.clear();
        if f == 2 {
            if let Some(r) = driver.hit_rect_by_id(crate::ID_AURORA_KP_SLIDER) {
                kp_s = pt(r.x.0 + 12.0 + (r.width.0 - 24.0) * 0.143, r.y.0 + r.height.0 * 0.5);
                kp_e = pt(r.x.0 + r.width.0 - 12.0, r.y.0 + r.height.0 * 0.5);
            }
            if let Some(r) = driver.hit_rect_by_id(crate::ID_AURORA_SOLAR_SW) { sw_p = rect_center(r); }
            if let Some(r) = driver.hit_rect_by_id(WidgetId(crate::ID_MOOD_BASE + 1)) { oc_p = rect_center(r); }
            if let Some(r) = driver.hit_rect_by_id(WidgetId(crate::ID_MOOD_BASE + 2)) { su_p = rect_center(r); }
        }
        if f < 46 { events.push(ev_move(lerp_pt(pt(360.0, 150.0), kp_s, f as f32 / 45.0))); }
        else if f == 46 { events.push(ev_move(kp_s)); events.push(ev_down(kp_s)); }
        else if f <= 132 { events.push(ev_move(lerp_pt(kp_s, kp_e, (f - 46) as f32 / 86.0))); }
        else if f == 133 { events.push(ev_up(kp_e)); }
        else if f < 152 { events.push(ev_move(lerp_pt(kp_e, pt(310.0, 88.0), (f - 133) as f32 / 18.0))); }
        else if f < 212 {
            let u = smoothstep((f - 152) as f32 / 59.0);
            let p = if u < 0.55 { pt(310.0 + 388.0 * (u / 0.55), 88.0 + 18.0 * ((u / 0.55) * core::f32::consts::PI).sin()) }
            else { let s = (u - 0.55) / 0.45; pt(698.0 + 6.0 * (s * core::f32::consts::PI).sin(), 88.0 + 290.0 * s) };
            events.push(ev_move(p));
        } else if f < 226 { events.push(ev_move(lerp_pt(pt(698.0, 378.0), sw_p, (f - 212) as f32 / 13.0))); }
        else if f == 226 || f == 246 { push_click(&mut events, sw_p); }
        else if (256..268).contains(&f) { events.push(ev_move(lerp_pt(sw_p, oc_p, (f - 256) as f32 / 11.0))); }
        else if f == 268 { push_click(&mut events, oc_p); }
        else if (286..298).contains(&f) { events.push(ev_move(lerp_pt(oc_p, su_p, (f - 286) as f32 / 11.0))); }
        else if f == 298 { push_click(&mut events, su_p); }
        else if (304..330).contains(&f) { events.push(ev_move(lerp_pt(su_p, pt(680.0, 210.0), (f - 304) as f32 / 25.0))); }
        let bgra = driver.step_frame_bgra(&mut app, &mut ctx, &events, dt)?;
        stdin.write_all(bgra).map_err(|e| format!("write MP4 frame {f} failed: {e}"))?;
    }
    finish_ffmpeg(ffmpeg, stdin, mp4_path, w, h, total_frames)
}

/// 录制 6 秒 60fps（360 帧）宣纸滴墨晕染 + 径向波纹切入液态磁流体演示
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
    let (ffmpeg, mut stdin) = spawn_ffmpeg_mp4(mp4_path, w, h, "18", "medium")?;
    let (dt, total_frames) = (1.0 / 60.0, 360u32);
    let mut events = Vec::with_capacity(4);
    let (mut ferro_tab, mut drop_red) = (pt(1110.0, 42.0), pt(1095.0, 315.0));

    for f in 0..total_frames {
        events.clear();
        if f == 2 {
            if let Some(r) = driver.hit_rect_by_id(crate::ID_MODE_FERRO) { ferro_tab = rect_center(r); }
            if let Some(r) = driver.hit_rect_by_id(crate::ID_XUAN_DROP_RED) { drop_red = rect_center(r); }
        }
        if f == 8 {
            events.push(ev_move(pt(330.0, 310.0)));
            app.xuan_brush.drop_ink([0.275, 0.445], InkColor::HuizhouBlack, 1.85, 0.056);
        } else if (28..84).contains(&f) {
            let u = smoothstep((f - 28) as f32 / 55.0);
            let p = pt(230.0 + 390.0 * u, 450.0 - 150.0 * (u * core::f32::consts::PI).sin() + 30.0 * u);
            events.push(ev_move(p));
            if f == 28 { events.push(ev_down(p)); } else if f == 83 { events.push(ev_up(p)); }
        } else if (102..118).contains(&f) { events.push(ev_move(lerp_pt(pt(620.0, 480.0), drop_red, (f - 102) as f32 / 15.0))); }
        else if f == 118 { push_click(&mut events, drop_red); }
        else if (162..180).contains(&f) { events.push(ev_move(lerp_pt(drop_red, ferro_tab, (f - 162) as f32 / 17.0))); }
        else if f == 180 { push_click(&mut events, ferro_tab); }
        else if (195..296).contains(&f) {
            let u = (f - 195) as f32 / 100.0;
            let ang = -0.65 + u * 3.85;
            events.push(ev_move(pt(600.0 + ang.cos() * (185.0 + 38.0 * (u * core::f32::consts::PI).sin()), 340.0 + ang.sin() * 132.0)));
        } else if (296..308).contains(&f) {
            let sa: f32 = 3.20;
            events.push(ev_move(lerp_pt(pt(600.0 + sa.cos() * 185.0, 340.0 + sa.sin() * 132.0), pt(640.0, 335.0), (f - 296) as f32 / 11.0)));
        } else if f == 308 { push_click(&mut events, pt(640.0, 335.0)); }
        let bgra = driver.step_frame_bgra(&mut app, &mut ctx, &events, dt)?;
        stdin.write_all(bgra).map_err(|e| format!("write Xuan+Ferro frame {f} failed: {e}"))?;
    }
    finish_ffmpeg(ffmpeg, stdin, mp4_path, w, h, total_frames)
}

/// 录制 6 秒 60fps（360 帧）三大主题组件级纯 GPU 特效交互演示
pub fn record_widgets_showcase_mp4(mp4_path: &Path, scale_val: f32) -> Result<(), String> {
    let (w, h, scale) = dims_for_scale(scale_val);
    let mut driver = HeadlessAppDriver::new(w, h, scale, env_force_warp())?;
    driver.set_draw_cursor_overlay(true);
    let mut app = StyleShowcaseApp::new(ShowcaseMode::Ferro, AuroraMood::MidnightAurora);
    app.ferro.field_strength = 1.10;
    app.ferro.spike_sharpness = 1.15;
    let mut ctx = UiContext::new(ThemeId::InkNight);
    let (ffmpeg, mut stdin) = spawn_ffmpeg_mp4(mp4_path, w, h, "18", "medium")?;
    let (dt, total_frames) = (1.0 / 60.0, 360u32);
    let mut events = Vec::with_capacity(4);
    let (mut p_fh, mut p_fsl, mut p_fsr, mut p_fsw, mut p_fp) = (pt(1110.0, 200.0), pt(930.0, 325.0), pt(1120.0, 325.0), pt(1125.0, 415.0), pt(965.0, 565.0));
    let (mut p_ta, mut p_tx, mut p_asw, mut p_asl, mut p_asr, mut p_xb, mut p_xr) = (pt(920.0, 42.0), pt(1015.0, 42.0), pt(860.0, 565.0), pt(820.0, 618.0), pt(1040.0, 618.0), pt(960.0, 320.0), pt(1095.0, 320.0));

    for f in 0..total_frames {
        events.clear();
        if f == 2 {
            if let Some(r) = driver.hit_rect_by_id(crate::ID_FERRO_FIELD_HIGH) { p_fh = rect_center(r); }
            if let Some(r) = driver.hit_rect_by_id(crate::ID_FERRO_SPIKE_SLIDER) {
                p_fsl = pt(r.x.0 + r.width.0 * 0.28, r.y.0 + r.height.0 * 0.5);
                p_fsr = pt(r.x.0 + r.width.0 * 0.92, r.y.0 + r.height.0 * 0.5);
            }
            if let Some(r) = driver.hit_rect_by_id(crate::ID_FERRO_FOLLOW_SW) { p_fsw = rect_center(r); }
            if let Some(r) = driver.hit_rect_by_id(crate::ID_FERRO_PULSE) { p_fp = rect_center(r); }
            if let Some(r) = driver.hit_rect_by_id(crate::ID_MODE_AURORA) { p_ta = rect_center(r); }
            if let Some(r) = driver.hit_rect_by_id(crate::ID_MODE_XUAN) { p_tx = rect_center(r); }
        } else if f == 124 {
            if let Some(r) = driver.hit_rect_by_id(crate::ID_AURORA_SPATIAL_SW) { p_asw = rect_center(r); }
            if let Some(r) = driver.hit_rect_by_id(crate::ID_AURORA_KP_SLIDER) {
                p_asl = pt(r.x.0 + r.width.0 * 0.25, r.y.0 + r.height.0 * 0.5);
                p_asr = pt(r.x.0 + r.width.0 * 0.96, r.y.0 + r.height.0 * 0.5);
            }
        } else if f == 246 {
            if let Some(r) = driver.hit_rect_by_id(crate::ID_XUAN_DROP_BLACK) { p_xb = rect_center(r); }
            if let Some(r) = driver.hit_rect_by_id(crate::ID_XUAN_DROP_RED) { p_xr = rect_center(r); }
        }
        if f < 20 { events.push(ev_move(lerp_pt(pt(480.0, 320.0), p_fh, f as f32 / 19.0))); }
        else if f == 20 { push_click(&mut events, p_fh); }
        else if f < 34 { events.push(ev_move(lerp_pt(p_fh, p_fsl, (f - 20) as f32 / 13.0))); }
        else if f == 34 { events.push(ev_down(p_fsl)); }
        else if f <= 62 { events.push(ev_move(lerp_pt(p_fsl, p_fsr, (f - 34) as f32 / 28.0))); }
        else if f == 63 { events.push(ev_up(p_fsr)); }
        else if f < 76 { events.push(ev_move(lerp_pt(p_fsr, p_fsw, (f - 63) as f32 / 12.0))); }
        else if f == 76 { push_click(&mut events, p_fsw); }
        else if f < 92 { events.push(ev_move(lerp_pt(p_fsw, p_fp, (f - 76) as f32 / 15.0))); }
        else if f == 92 { push_click(&mut events, p_fp); }
        else if f < 120 { events.push(ev_move(lerp_pt(p_fp, p_ta, (f - 92) as f32 / 27.0))); }
        else if f == 120 { push_click(&mut events, p_ta); }
        else if (128..168).contains(&f) {
            let u = smoothstep((f - 128) as f32 / 39.0);
            events.push(ev_move(pt(240.0 + 440.0 * u, 96.0 + 18.0 * (u * core::f32::consts::PI).sin())));
        } else if (168..184).contains(&f) { events.push(ev_move(lerp_pt(pt(680.0, 96.0), p_asw, (f - 168) as f32 / 15.0))); }
        else if f == 184 { push_click(&mut events, p_asw); }
        else if (185..198).contains(&f) { events.push(ev_move(lerp_pt(p_asw, p_asl, (f - 185) as f32 / 12.0))); }
        else if f == 198 { events.push(ev_down(p_asl)); }
        else if (199..=222).contains(&f) { events.push(ev_move(lerp_pt(p_asl, p_asr, (f - 198) as f32 / 24.0))); }
        else if f == 223 { events.push(ev_up(p_asr)); }
        else if (224..240).contains(&f) { events.push(ev_move(lerp_pt(p_asr, p_tx, (f - 224) as f32 / 15.0))); }
        else if f == 240 { push_click(&mut events, p_tx); }
        else if (250..272).contains(&f) { events.push(ev_move(lerp_pt(p_tx, p_xb, (f - 250) as f32 / 21.0))); }
        else if f == 278 { push_click(&mut events, p_xb); }
        else if (282..298).contains(&f) { events.push(ev_move(lerp_pt(p_xb, p_xr, (f - 282) as f32 / 15.0))); }
        else if f == 302 { push_click(&mut events, p_xr); }
        else if (308..354).contains(&f) {
            let u = smoothstep((f - 308) as f32 / 45.0);
            let p = pt(220.0 + 380.0 * u, 445.0 - 125.0 * (u * core::f32::consts::PI).sin());
            events.push(ev_move(p));
            if f == 308 { events.push(ev_down(p)); } else if f == 353 { events.push(ev_up(p)); }
        }
        let bgra = driver.step_frame_bgra(&mut app, &mut ctx, &events, dt)?;
        stdin.write_all(bgra).map_err(|e| format!("write widgets frame {f} failed: {e}"))?;
    }
    finish_ffmpeg(ffmpeg, stdin, mp4_path, w, h, total_frames)
}
