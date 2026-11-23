//! 三项实机修复专项无头验收管线：导出转场零位移图、光标悬停追光图及坐标/热区审计报告

use crate::{ShowcaseMode, StyleShowcaseApp, WIN_H, WIN_W};
use prism_core::interaction::InteractionSystem;
use prism_core::layout_engine::LayoutPipeline;
use prism_core::{
    EngineFrameMetrics, HeadlessAppDriver, Modifiers, MouseButton, PlatformEvent,
    PrismApplication, ThemeId, UiContext, WidgetId,
};
use prism_kit::AuroraMood;
use prism_math::{LogicalPx, PhysicalPx, Point, Rect, ScaleFactor, Size};
use prism_renderer_d3d11::{DirectWriteTextEngine, ScenePrimitiveList};
use std::fmt::Write as _;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

fn pt(x: f32, y: f32) -> Point<LogicalPx> {
    Point::new(LogicalPx(x), LogicalPx(y))
}
fn ev_move(position: Point<LogicalPx>) -> PlatformEvent {
    PlatformEvent::PointerMoved { position, modifiers: Modifiers::default() }
}
fn push_click(events: &mut Vec<PlatformEvent>, p: Point<LogicalPx>) {
    events.push(ev_move(p));
    events.push(PlatformEvent::PointerDown {
        position: p,
        button: MouseButton::Left,
        modifiers: Modifiers::default(),
    });
    events.push(PlatformEvent::PointerUp {
        position: p,
        button: MouseButton::Left,
        modifiers: Modifiers::default(),
    });
}
fn rect_center(r: Rect<LogicalPx>) -> Point<LogicalPx> {
    pt(r.x.0 + r.width.0 * 0.5, r.y.0 + r.height.0 * 0.5)
}
fn env_force_warp() -> bool {
    std::env::var("PRISM_FORCE_WARP")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}
fn dims_for_scale(scale: f32) -> (u32, u32, ScaleFactor) {
    let s = scale.clamp(1.0, 4.0);
    (
        (((WIN_W * s).round() as u32) & !1).max(2),
        (((WIN_H * s).round() as u32) & !1).max(2),
        ScaleFactor::new(s),
    )
}
fn save_bgra_png(path: &Path, bgra: &[u8], w: u32, h: u32) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("create_dir_all failed: {e}"))?;
        }
    }
    let mut child = Command::new("ffmpeg")
        .args([
            "-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "bgra",
            "-s", &format!("{w}x{h}"), "-i", "-", "-frames:v", "1",
        ])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("spawn ffmpeg PNG failed: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(bgra).map_err(|e| format!("write bgra PNG failed: {e}"))?;
    }
    let status = child.wait().map_err(|e| format!("wait ffmpeg PNG failed: {e}"))?;
    if !status.success() {
        return Err(format!("ffmpeg PNG exited with {status}"));
    }
    Ok(())
}

/// 导出 3 项实机修复验收包（两张 1800x1050 真实 PNG + 坐标/热区零偏移审计报告）
pub fn export_fix_verification_pack(out_dir: &Path, scale_val: f32) -> Result<(), String> {
    std::fs::create_dir_all(out_dir).map_err(|e| format!("create_dir_all failed: {e}"))?;
    let (w, h, scale) = dims_for_scale(scale_val);
    let dt = 1.0 / 60.0;

    // 1. 导出 fix_aurora_transition_zero_shift.png：SunsetGlow -> DeepOcean 转场中途 (progress ≈ 0.50)
    {
        let mut driver = HeadlessAppDriver::new(w, h, scale, env_force_warp())?;
        driver.set_draw_cursor_overlay(false);
        let mut app = StyleShowcaseApp::new(ShowcaseMode::Aurora, AuroraMood::SunsetGlow);
        app.aurora_kp = 0.42;
        app.fluid_time = 2.2;
        app.wave_progress = 0.58;
        let mut ctx = UiContext::new(ThemeId::InkNight);
        let mut events = Vec::new();
        let mut ocean_btn_pt = pt(960.0, 520.0);
        let mut saved = false;
        for f in 0..70u32 {
            events.clear();
            if f == 4 {
                if let Some(r) = driver.hit_rect_by_id(WidgetId(crate::ID_MOOD_BASE + 1)) {
                    ocean_btn_pt = rect_center(r);
                }
            }
            if f == 8 {
                push_click(&mut events, ocean_btn_pt);
            }
            let bgra = driver.step_frame_bgra(&mut app, &mut ctx, &events, dt)?;
            if f > 8 {
                if let Some(spec) = app.theme_transition(&ctx) {
                    if spec.progress >= 0.48 {
                        save_bgra_png(
                            &out_dir.join("fix_aurora_transition_zero_shift.png"),
                            bgra,
                            w,
                            h,
                        )?;
                        saved = true;
                        break;
                    }
                }
            }
        }
        if !saved {
            return Err("transition progress did not reach 0.48".to_string());
        }
    }

    // 2. 导出 fix_aurora_cursor_hover.png：DeepOcean 稳态 + 光标悬停在两卡顶部中缝 (700, 96)
    {
        let mut driver = HeadlessAppDriver::new(w, h, scale, env_force_warp())?;
        driver.set_draw_cursor_overlay(false);
        let mut app = StyleShowcaseApp::new(ShowcaseMode::Aurora, AuroraMood::DeepOcean);
        app.aurora_kp = 0.46;
        app.fluid_time = 2.1;
        app.wave_progress = 0.56;
        let mut ctx = UiContext::new(ThemeId::InkNight);
        let mut events = Vec::new();
        for f in 0..56u32 {
            events.clear();
            if f == 2 {
                events.push(ev_move(pt(700.0, 96.0)));
            }
            let bgra = driver.step_frame_bgra(&mut app, &mut ctx, &events, dt)?;
            if f == 55 {
                save_bgra_png(&out_dir.join("fix_aurora_cursor_hover.png"), bgra, w, h)?;
            }
        }
    }

    // 3. 精确布局坐标 & caption_interactive_rects 审计
    let mut report = String::new();
    let mut text_engine = DirectWriteTextEngine::new()?;
    let vp_phys = Size::new(PhysicalPx(w as f32), PhysicalPx(h as f32));
    let metrics = EngineFrameMetrics {
        scale_factor: scale,
        viewport_logical: vp_phys.to_logical(scale),
        ..Default::default()
    };
    let track_ids: [(&str, WidgetId); 9] = [
        ("wave_progress", crate::ID_WAVE_PROGRESS),
        ("play_toggle", crate::ID_PLAY_TOGGLE),
        ("audio_switch", crate::ID_AURORA_AUDIO_SW),
        ("like_toggle", crate::ID_LIKE_TOGGLE),
        ("focus_toggle", crate::ID_FOCUS_TOGGLE),
        ("kp_slider", crate::ID_AURORA_KP_SLIDER),
        ("mood_0", WidgetId(crate::ID_MOOD_BASE)),
        ("mood_1", WidgetId(crate::ID_MOOD_BASE + 1)),
        ("mood_2", WidgetId(crate::ID_MOOD_BASE + 2)),
    ];
    let mut baseline: Vec<Rect<LogicalPx>> = Vec::new();
    let mut max_delta = 0.0_f32;
    let mut header_check_done = false;

    for mood in AuroraMood::ALL {
        let mut app = StyleShowcaseApp::new(ShowcaseMode::Aurora, mood);
        let mut ctx = UiContext::new(ThemeId::InkNight);
        ctx.scale_factor = scale;
        let root = app.view(&mut ctx, &metrics);
        let mut pipe = LayoutPipeline::new();
        let mut interaction = InteractionSystem::default();
        let mut scene = ScenePrimitiveList::default();
        let artifacts = pipe.evaluate_and_emit(
            &root,
            vp_phys,
            scale,
            &mut ctx,
            &mut interaction,
            &mut text_engine,
            &mut scene,
        );
        let _ = writeln!(report, "=== Mood: {:?} ===", mood);
        let mut cur_rects = Vec::new();
        for (name, wid) in track_ids {
            let r = interaction
                .hit_targets
                .iter()
                .rev()
                .find(|h| h.id == wid)
                .map(|h| h.rect)
                .ok_or_else(|| format!("missing widget {name} in {:?}", mood))?;
            cur_rects.push(r);
            let _ = writeln!(
                report,
                "  {name:14}: x={:.2}, y={:.2}, w={:.2}, h={:.2}",
                r.x.0, r.y.0, r.width.0, r.height.0
            );
        }
        if baseline.is_empty() {
            baseline = cur_rects;
        } else {
            for (b, c) in baseline.iter().zip(cur_rects.iter()) {
                max_delta = max_delta
                    .max((b.x.0 - c.x.0).abs())
                    .max((b.y.0 - c.y.0).abs())
                    .max((b.width.0 - c.width.0).abs())
                    .max((b.height.0 - c.height.0).abs());
            }
        }
        if !header_check_done {
            header_check_done = true;
            let _ = writeln!(
                report,
                "=== Header caption_interactive_rects (count={}) ===",
                artifacts.hit_regions.caption_interactive_rects.len()
            );
            let header_ids = [
                ("tab_bento", crate::ID_MODE_BENTO),
                ("tab_aurora", crate::ID_MODE_AURORA),
                ("tab_xuan", crate::ID_MODE_XUAN),
                ("tab_ferro", crate::ID_MODE_FERRO),
                ("win_min", crate::ID_WIN_MIN),
                ("win_max", crate::ID_WIN_MAX),
                ("win_close", crate::ID_WIN_CLOSE),
            ];
            for (name, wid) in header_ids {
                let r = interaction
                    .hit_targets
                    .iter()
                    .rev()
                    .find(|h| h.id == wid)
                    .map(|h| h.rect)
                    .ok_or_else(|| format!("missing header widget {name}"))?;
                let covered = artifacts.hit_regions.caption_interactive_rects.iter().any(|cr| {
                    (cr.x.0 - r.x.0).abs() < 0.01
                        && (cr.y.0 - r.y.0).abs() < 0.01
                        && (cr.width.0 - r.width.0).abs() < 0.01
                        && (cr.height.0 - r.height.0).abs() < 0.01
                });
                let _ = writeln!(
                    report,
                    "  {name:11}: x={:.2}, y={:.2}, w={:.2}, h={:.2}, covered_in_caption_interactive={covered}",
                    r.x.0, r.y.0, r.width.0, r.height.0
                );
                if !covered {
                    return Err(format!("header button {name} missing from caption_interactive_rects"));
                }
            }
        }
    }
    let _ = writeln!(report, "MAX_MOOD_LAYOUT_DELTA_PX={:.4}", max_delta);
    std::fs::write(out_dir.join("verify_metrics.txt"), &report)
        .map_err(|e| format!("write verify_metrics.txt failed: {e}"))?;
    if max_delta > 0.001 {
        return Err(format!("mood layout shift detected: max_delta={max_delta:.4}px"));
    }
    Ok(())
}
