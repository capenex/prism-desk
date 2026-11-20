//! Headless 自适应 HiDPI 静态验收图与 60fps MP4 动态演示视频录制管线
//!
//! 全部经由 `HeadlessAppDriver` 多帧真 D3D11 物理步进产出，确保 2D 波动方程涟漪、
//! 鼠标冷凝水雾蒸发轨迹、Smooth-Min 液桥融合与 Rayleigh-Plateau 断裂微珠 100% 实机一致。
//! 支持 `--scale <f32>`（默认 `1.5` = `1440×900`，传 `3.0` = `2880×1800` 3K HiDPI）与
//! `--cinema`（10.5 秒 / 630 帧慢镜头细致编排模式）。

use crate::choreography::{
    ev_down, ev_move, ev_up, lerp, pt, query_anchors, smoothstep, step_cinema_events,
    step_standard_events, CinemaState,
};
use crate::{LiquidGlassDemo, ID_DROPLET_B, WIN_H, WIN_W};
use prism_core::{HeadlessAppDriver, ThemeId, UiContext, WidgetId};
use prism_math::ScaleFactor;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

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

fn save_bgra_frame_png(path: &Path, bgra: &[u8], w: u32, h: u32) -> Result<(), String> {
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
        .map_err(|e| format!("spawn ffmpeg for PNG failed: {e}"))?;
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

/// 导出 HiDPI 双水滴液桥融合 + 7 波段色散 + 薄膜镀膜 + 冷凝水雾轨迹 + 2D 波动涟漪静帧
pub fn export_bridge_still(out_path: &Path, is_light: bool, scale_val: f32) -> Result<(), String> {
    let (w, h, scale) = dims_for_scale(scale_val);
    let mut driver = HeadlessAppDriver::new(w, h, scale, env_force_warp())?;
    driver.set_draw_cursor_overlay(false);

    let mut app = LiquidGlassDemo::new_with_scale(is_light, scale.0);
    app.refraction_scale = 1.62;
    app.fluid_intensity = 1.25;
    app.fog_strength = 1.35;
    let mut ctx = UiContext::new(if is_light {
        ThemeId::NordicFrost
    } else {
        ThemeId::InkNight
    });

    let dt = 1.0 / 60.0;
    let mut events = Vec::with_capacity(2);
    for f in 0..46u32 {
        events.clear();
        if f < 26 {
            let t = smoothstep(f as f32 / 25.0);
            events.push(ev_move(pt(lerp(332.0, 384.0, t), lerp(176.0, 218.0, t))));
        } else {
            events.push(ev_move(pt(610.0, 174.0)));
        }
        if f == 20 {
            app.inject_wave_impulse_logical(305.0, 425.0, 1.95);
        }
        if f == 34 {
            app.inject_wave_impulse_logical(535.0, 200.0, 1.05);
        }
        let bgra = driver.step_frame_bgra(&mut app, &mut ctx, &events, dt)?;
        if f == 45 {
            save_bgra_frame_png(out_path, bgra, w, h)?;
        }
    }
    Ok(())
}

/// 导出 HiDPI Rayleigh-Plateau 拉丝断裂瞬间：3 颗高亮微珠在颈部弹跳 + 2D 波动反射
pub fn export_snap_beads_still(out_path: &Path, scale_val: f32) -> Result<(), String> {
    let (w, h, scale) = dims_for_scale(scale_val);
    let mut driver = HeadlessAppDriver::new(w, h, scale, env_force_warp())?;
    driver.set_draw_cursor_overlay(false);

    let mut app = LiquidGlassDemo::new_with_scale(false, scale.0);
    app.refraction_scale = 1.62;
    app.fluid_intensity = 1.25;
    app.fog_strength = 0.65;
    let mut ctx = UiContext::new(ThemeId::InkNight);

    let dt = 1.0 / 60.0;
    let _ = driver.step_frame_bgra(&mut app, &mut ctx, &[], dt)?;
    let b_start = driver
        .hit_center_by_id(WidgetId::raw(ID_DROPLET_B))
        .unwrap_or_else(|| pt(544.0, 204.0));

    let mut events = Vec::with_capacity(2);
    let mut snapped_at: Option<u32> = None;

    for f in 0..95u32 {
        events.clear();
        if f == 4 {
            events.push(ev_move(b_start));
            events.push(ev_down(b_start));
        } else if f > 4 && f < 56 {
            let t = smoothstep((f - 4) as f32 / 51.0);
            events.push(ev_move(pt(lerp(b_start.x.0, 668.0, t), lerp(b_start.y.0, 208.0, t))));
        } else if f == 56 {
            events.push(ev_up(pt(668.0, 208.0)));
        }
        if f == 14 {
            app.inject_wave_impulse_logical(190.0, 415.0, 1.85);
        }

        let bgra = driver.step_frame_bgra(&mut app, &mut ctx, &events, dt)?;
        if snapped_at.is_none() && app.metaball.has_active_beads() {
            snapped_at = Some(f);
        }
        if let Some(sf) = snapped_at {
            if f >= sf + 11 {
                save_bgra_frame_png(out_path, bgra, w, h)?;
                return Ok(());
            }
        }
    }

    let bgra = driver.step_frame_bgra(&mut app, &mut ctx, &[], dt)?;
    save_bgra_frame_png(out_path, bgra, w, h)
}

/// 录制 60fps MP4 动态演示视频（默认 6.5s / 390 帧；`cinema = true` 启用 10.5s / 630 帧电影级慢镜头编排）
pub fn record_demo_mp4(
    mp4_path: &Path,
    scale_val: f32,
    cinema: bool,
    crf: u32,
) -> Result<(), String> {
    if let Some(parent) = mp4_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("create_dir_all failed: {e}"))?;
        }
    }

    let (w, h, scale) = dims_for_scale(scale_val);
    let mut driver = HeadlessAppDriver::new(w, h, scale, env_force_warp())?;
    driver.set_draw_cursor_overlay(true);

    let mut app = LiquidGlassDemo::new_with_scale(false, scale.0);
    app.refraction_scale = 1.62;
    app.fluid_intensity = 1.25;
    app.fog_strength = if cinema { 1.38 } else { 1.35 };
    if cinema {
        // 分离态开场：让 1.8s–3.8s 真实呈现双水滴拖近瞬间 Smooth-Min C² 液桥吸合！
        app.metaball.set_separated_start(344.0, 196.0, 552.0, 204.0);
    }
    let mut ctx = UiContext::new(ThemeId::InkNight);

    let dt = 1.0 / 60.0;
    let _ = driver.step_frame_bgra(&mut app, &mut ctx, &[], dt)?;
    let anchors = query_anchors(&driver);

    let crf_str = crf.clamp(12, 28).to_string();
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
            &crf_str,
            "-preset",
            "medium",
            "-movflags",
            "+faststart",
        ])
        .arg(mp4_path)
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("spawn ffmpeg for MP4 failed: {e}"))?;

    let mut stdin = ffmpeg
        .stdin
        .take()
        .ok_or_else(|| "ffmpeg stdin unavailable".to_string())?;

    let total_frames: u32 = if cinema { 630 } else { 390 };
    let mut events = Vec::with_capacity(4);
    let mut last_cursor = if cinema {
        pt(286.0, 174.0)
    } else {
        pt(335.0, 178.0)
    };
    let mut cinema_state = CinemaState::new(anchors.drop_a_init);

    for f in 0..total_frames {
        events.clear();
        if cinema {
            step_cinema_events(
                f,
                &driver,
                &anchors,
                &mut last_cursor,
                &mut cinema_state,
                &mut events,
            );
        } else {
            step_standard_events(f, &driver, &anchors, &mut last_cursor, &mut events);
        }

        let bgra = driver.step_frame_bgra(&mut app, &mut ctx, &events, dt)?;
        if cinema && cinema_state.logged_snap.is_none() && app.metaball.has_active_beads() {
            cinema_state.logged_snap = Some(f);
            eprintln!(
                "[cinema] Rayleigh-Plateau snap triggered at frame {f} ({:.2}s)",
                f as f32 / 60.0
            );
        }
        stdin
            .write_all(bgra)
            .map_err(|e| format!("write video frame {f} failed: {e}"))?;
    }

    drop(stdin);
    let status = ffmpeg
        .wait()
        .map_err(|e| format!("wait ffmpeg MP4 failed: {e}"))?;
    if !status.success() {
        return Err(format!("ffmpeg MP4 exited with {status}"));
    }
    eprintln!(
        "[record] encoded {w}x{h} @ 60fps ({total_frames} frames, {:.2}s, crf={crf_str}, cinema={cinema}) -> {}",
        total_frames as f32 / 60.0,
        mp4_path.display()
    );
    Ok(())
}
