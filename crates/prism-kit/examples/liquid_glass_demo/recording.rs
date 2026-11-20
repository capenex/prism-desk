//! Headless 1.5x HiDPI 静态验收图与 60fps MP4 动态演示视频录制管线
//!
//! 全部经由 `HeadlessAppDriver` 多帧真 D3D11 物理步进产出，确保 2D 波动方程涟漪、
//! 鼠标冷凝水雾蒸发轨迹、Smooth-Min 液桥融合与 Rayleigh-Plateau 断裂微珠 100% 实机一致。

use crate::backdrop::{WP_H, WP_W};
use crate::{LiquidGlassDemo, ACT_BTN_BASE, ACT_THEME_TOGGLE, ID_DROPLET_B};
use prism_core::{HeadlessAppDriver, Modifiers, MouseButton, PlatformEvent, ThemeId, UiContext, WidgetId};
use prism_math::{LogicalPx, Point, ScaleFactor};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

fn env_force_warp() -> bool {
    std::env::var("PRISM_FORCE_WARP")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    a + (b - a) * t
}

#[inline]
fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn pt(x: f32, y: f32) -> Point<LogicalPx> {
    Point::new(LogicalPx(x), LogicalPx(y))
}

fn ev_move(p: Point<LogicalPx>) -> PlatformEvent {
    PlatformEvent::PointerMoved {
        position: p,
        modifiers: Modifiers::default(),
    }
}

fn ev_down(p: Point<LogicalPx>) -> PlatformEvent {
    PlatformEvent::PointerDown {
        position: p,
        button: MouseButton::Left,
        modifiers: Modifiers::default(),
    }
}

fn ev_up(p: Point<LogicalPx>) -> PlatformEvent {
    PlatformEvent::PointerUp {
        position: p,
        button: MouseButton::Left,
        modifiers: Modifiers::default(),
    }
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

/// 导出 1440×900 (1.5x HiDPI) 双水滴液桥融合 + 7 波段色散 + 薄膜镀膜 + 冷凝水雾轨迹 + 2D 波动涟漪静帧
pub fn export_bridge_still(out_path: &Path, is_light: bool) -> Result<(), String> {
    let scale = ScaleFactor::new(1.5);
    let mut driver = HeadlessAppDriver::new(WP_W, WP_H, scale, env_force_warp())?;
    driver.set_draw_cursor_overlay(false);

    let mut app = LiquidGlassDemo::new(is_light);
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
    // 步进 46 帧：前 26 帧光标轻扫水滴 A 左半弧留下清晰冷凝水雾轨迹（右侧与液桥保持晶莹镜面形成强对比！）
    for f in 0..46u32 {
        events.clear();
        if f < 26 {
            let t = smoothstep(f as f32 / 25.0);
            let cx = lerp(332.0, 384.0, t);
            let cy = lerp(176.0, 218.0, t);
            events.push(ev_move(pt(cx, cy)));
        } else {
            // 光标移至水滴 B 右上边缘激发 3D 棚拍悬空追光，同时左半水雾已开始边缘蒸发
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
            save_bgra_frame_png(out_path, bgra, WP_W, WP_H)?;
        }
    }
    Ok(())
}

/// 导出 1440×900 (1.5x HiDPI) Rayleigh-Plateau 拉丝断裂瞬间：3 颗高亮微珠在颈部弹跳 + 2D 波动反射
pub fn export_snap_beads_still(out_path: &Path) -> Result<(), String> {
    let scale = ScaleFactor::new(1.5);
    let mut driver = HeadlessAppDriver::new(WP_W, WP_H, scale, env_force_warp())?;
    driver.set_draw_cursor_overlay(false);

    let mut app = LiquidGlassDemo::new(false);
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
            let tx = lerp(b_start.x.0, 668.0, t);
            let ty = lerp(b_start.y.0, 208.0, t);
            events.push(ev_move(pt(tx, ty)));
        } else if f == 56 {
            events.push(ev_up(pt(668.0, 208.0)));
        }
        if f == 14 {
            // 提前注入一发边界反射波，与断裂冲击波同帧干涉
            app.inject_wave_impulse_logical(190.0, 415.0, 1.85);
        }

        let bgra = driver.step_frame_bgra(&mut app, &mut ctx, &events, dt)?;
        if snapped_at.is_none() && app.metaball.has_active_beads() {
            snapped_at = Some(f);
        }
        // 在断裂后第 11 帧（~183ms）抓取微珠弹跳清晰分离且冲击波正扩散的巅峰瞬间！
        if let Some(sf) = snapped_at {
            if f >= sf + 11 {
                save_bgra_frame_png(out_path, bgra, WP_W, WP_H)?;
                return Ok(());
            }
        }
    }

    // 兜底导出末帧
    let bgra = driver.step_frame_bgra(&mut app, &mut ctx, &[], dt)?;
    save_bgra_frame_png(out_path, bgra, WP_W, WP_H)
}

/// 录制 6.5 秒 60fps (390 帧, 1440×900) 五连击完整交互演示 MP4
pub fn record_demo_mp4(mp4_path: &Path) -> Result<(), String> {
    if let Some(parent) = mp4_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("create_dir_all failed: {e}"))?;
        }
    }

    let scale = ScaleFactor::new(1.5);
    let mut driver = HeadlessAppDriver::new(WP_W, WP_H, scale, env_force_warp())?;
    driver.set_draw_cursor_overlay(true);

    let mut app = LiquidGlassDemo::new(false);
    app.refraction_scale = 1.62;
    app.fluid_intensity = 1.25;
    app.fog_strength = 1.35;
    let mut ctx = UiContext::new(ThemeId::InkNight);

    let dt = 1.0 / 60.0;
    let _ = driver.step_frame_bgra(&mut app, &mut ctx, &[], dt)?;
    let drop_b_init = driver
        .hit_center_by_id(WidgetId::raw(ID_DROPLET_B))
        .unwrap_or_else(|| pt(544.0, 204.0));
    let btn_clear = driver
        .hit_center_by_action(ACT_BTN_BASE + 1)
        .unwrap_or_else(|| pt(124.0, 404.0));
    let btn_tinted = driver
        .hit_center_by_action(ACT_BTN_BASE + 2)
        .unwrap_or_else(|| pt(296.0, 404.0));
    let btn_theme = driver
        .hit_center_by_action(ACT_THEME_TOGGLE)
        .unwrap_or_else(|| pt(868.0, 38.0));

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
            &format!("{WP_W}x{WP_H}"),
            "-r",
            "60",
            "-i",
            "-",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-crf",
            "17",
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

    let total_frames = 390u32;
    let mut events = Vec::with_capacity(4);
    let mut last_cursor = pt(335.0, 178.0);

    for f in 0..total_frames {
        events.clear();

        if f < 50 {
            // 0.00s - 0.83s: 光标划过液桥与水滴 A/B 留下清晰冷凝水雾轨迹
            let t = smoothstep(f as f32 / 49.0);
            last_cursor = pt(lerp(332.0, 560.0, t), 192.0 + (t * std::f32::consts::TAU).sin() * 24.0);
            events.push(ev_move(last_cursor));
        } else if f < 88 {
            // 0.83s - 1.46s: 移开指针观察水雾从边缘向中心缓缓蒸发，再靠近水滴 B 准备抓取
            let t = smoothstep((f - 50) as f32 / 37.0);
            let mid = if f < 70 { pt(690.0, 140.0) } else { drop_b_init };
            last_cursor = pt(lerp(last_cursor.x.0, mid.x.0, t * 0.25 + 0.08), lerp(last_cursor.y.0, mid.y.0, t * 0.25 + 0.08));
            events.push(ev_move(last_cursor));
        } else if f == 88 {
            // 抓住水滴 B
            let cur_b = driver
                .hit_center_by_id(WidgetId::raw(ID_DROPLET_B))
                .unwrap_or(drop_b_init);
            last_cursor = cur_b;
            events.push(ev_move(last_cursor));
            events.push(ev_down(last_cursor));
        } else if f < 118 {
            // 1.46s - 1.96s: 先向水滴 A 推近，展现厚实饱满的液桥深度融合
            let t = smoothstep((f - 88) as f32 / 29.0);
            last_cursor = pt(lerp(544.0, 496.0, t), lerp(204.0, 198.0, t));
            events.push(ev_move(last_cursor));
        } else if f < 182 {
            // 1.96s - 3.03s: 缓慢向右拉开 -> 拉出细长玻璃丝 -> 越过临界阈值触发 Rayleigh-Plateau 断裂炸出 3 颗微珠！
            let t = smoothstep((f - 118) as f32 / 63.0);
            last_cursor = pt(lerp(496.0, 676.0, t), lerp(198.0, 210.0, t));
            events.push(ev_move(last_cursor));
        } else if f == 182 {
            events.push(ev_up(last_cursor));
        } else if f < 224 {
            // 3.03s - 3.73s: 欣赏微珠弹跳并被表面张力吸回，光标滑向下方 Clear 液态按键
            let t = smoothstep((f - 183) as f32 / 40.0);
            last_cursor = pt(lerp(676.0, btn_clear.x.0, t), lerp(210.0, btn_clear.y.0, t));
            events.push(ev_move(last_cursor));
        } else if f == 224 {
            last_cursor = btn_clear;
            events.push(ev_move(btn_clear));
            events.push(ev_down(btn_clear));
        } else if f < 228 {
            events.push(ev_move(btn_clear));
        } else if f == 228 {
            // 点击 Clear 按键：向 2D 波动方程注入强凹陷冲量（激起撞边反弹干涉波！）
            events.push(ev_up(btn_clear));
        } else if f < 248 {
            let t = smoothstep((f - 229) as f32 / 18.0);
            last_cursor = pt(lerp(btn_clear.x.0, btn_tinted.x.0, t), lerp(btn_clear.y.0, btn_tinted.y.0, t));
            events.push(ev_move(last_cursor));
        } else if f == 248 {
            last_cursor = btn_tinted;
            events.push(ev_move(btn_tinted));
            events.push(ev_down(btn_tinted));
        } else if f < 252 {
            events.push(ev_move(btn_tinted));
        } else if f == 252 {
            // 点击 Tinted 按键：注入第二波 2D 波动，与第一波及边界反射波交叉干涉！
            events.push(ev_up(btn_tinted));
        } else if f < 284 {
            let t = smoothstep((f - 253) as f32 / 30.0);
            last_cursor = pt(lerp(btn_tinted.x.0, btn_theme.x.0, t), lerp(btn_tinted.y.0, btn_theme.y.0, t));
            events.push(ev_move(last_cursor));
        } else if f == 284 {
            // 点击「浅色画廊」触发纯 GPU 径向波纹切极简浅色背景！
            last_cursor = btn_theme;
            events.push(ev_move(btn_theme));
            events.push(ev_down(btn_theme));
        } else if f < 288 {
            events.push(ev_move(btn_theme));
        } else if f == 288 {
            events.push(ev_up(btn_theme));
        } else if f < 320 {
            let cur_b = driver
                .hit_center_by_id(WidgetId::raw(ID_DROPLET_B))
                .unwrap_or_else(|| pt(668.0, 210.0));
            let t = smoothstep((f - 289) as f32 / 30.0);
            last_cursor = pt(lerp(btn_theme.x.0, cur_b.x.0, t), lerp(btn_theme.y.0, cur_b.y.0, t));
            events.push(ev_move(last_cursor));
        } else if f == 320 {
            events.push(ev_down(last_cursor));
        } else if f < 372 {
            // 浅色画廊下将水滴 B 拖回水滴 A 旁，重新拉出饱满纯净的日光液桥融合！
            let t = smoothstep((f - 320) as f32 / 51.0);
            last_cursor = pt(lerp(668.0, 534.0, t), lerp(210.0, 200.0, t));
            events.push(ev_move(last_cursor));
        } else if f == 372 {
            events.push(ev_up(last_cursor));
        }

        let bgra = driver.step_frame_bgra(&mut app, &mut ctx, &events, dt)?;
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
    Ok(())
}
