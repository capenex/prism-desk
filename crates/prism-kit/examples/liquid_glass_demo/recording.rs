//! Headless 1.5x HiDPI 静态验收图与 60fps MP4 动态演示视频录制管线

use crate::backdrop::{WP_H, WP_W};
use crate::{
    LiquidGlassDemo, ACT_BTN_BASE, ACT_THEME_TOGGLE, ID_DROPLET,
};
use prism_core::{
    render_app_headless_png, ClickPulseSpec, HeadlessAppDriver, Modifiers, MouseButton,
    PlatformEvent, ThemeId, UiContext, WidgetId,
};
use prism_math::{Color, LogicalPx, PhysicalPx, Point, ScaleFactor};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

fn env_force_warp() -> bool {
    std::env::var("PRISM_FORCE_WARP")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

/// 导出 1440×900 (1.5x HiDPI) 高清验收静帧（含悬浮水滴压文字实时折射 + 活体流波 + 点击毛细冲击波）
pub fn export_headless_still(out_path: &Path, is_light: bool) -> Result<(), String> {
    let mut app = LiquidGlassDemo::new(is_light);
    app.fluid_time = if is_light { 2.35 } else { 1.45 };
    app.fluid_intensity = 1.35;
    app.refraction_scale = 1.55;

    let scale = ScaleFactor::new(1.5);
    let mut ctx = UiContext::new(if is_light { ThemeId::NordicFrost } else { ThemeId::InkNight });

    // 虚拟指针落在悬浮活体水滴边缘偏右上，激发镜面追光与局部流波增强
    ctx.pointer_pos = Some(Point::new(LogicalPx(462.0), LogicalPx(162.0)));

    // 在下方「蓝琉璃 Tinted」按钮中心注入中段毛细折射冲击波（视觉清晰呈现虹彩冲击波环）
    app.headless_pulse = Some(ClickPulseSpec {
        origin: Point::new(PhysicalPx(284.0 * scale.0), PhysicalPx(342.0 * scale.0)),
        progress: 0.30,
        color: if is_light {
            Color::from_rgba8(32, 152, 255, 240)
        } else {
            Color::from_rgba8(146, 234, 255, 250)
        },
        strength: 0.95,
    });

    render_app_headless_png(
        &mut app,
        &mut ctx,
        WP_W,
        WP_H,
        scale,
        env_force_warp(),
        out_path,
    )
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    a + (b - a) * t
}

fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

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

/// 利用 `HeadlessAppDriver` 录制 4.8 秒 60fps (288 帧, 1440×900) 流体交互演示 MP4，并抓取点击涟漪中段静帧
pub fn record_demo_mp4(mp4_path: &Path, ripple_png_path: Option<&Path>) -> Result<(), String> {
    if let Some(parent) = mp4_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("create_dir_all failed: {e}"))?;
        }
    }

    let scale = ScaleFactor::new(1.5);
    let mut driver = HeadlessAppDriver::new(WP_W, WP_H, scale, env_force_warp())?;
    driver.set_draw_cursor_overlay(true);

    let mut app = LiquidGlassDemo::new(false);
    app.fluid_intensity = 1.45;
    app.refraction_scale = 1.60;
    let mut ctx = UiContext::new(ThemeId::InkNight);

    // 预热第 0 帧以拿到真实命中坐标
    let _ = driver.step_frame_bgra(&mut app, &mut ctx, &[], 1.0 / 60.0)?;
    let droplet_start = driver
        .hit_center_by_id(WidgetId::raw(ID_DROPLET))
        .unwrap_or_else(|| pt(444.0, 174.0));
    let btn_clear = driver
        .hit_center_by_action(ACT_BTN_BASE + 1)
        .unwrap_or_else(|| pt(124.0, 322.0));
    let btn_tinted = driver
        .hit_center_by_action(ACT_BTN_BASE + 2)
        .unwrap_or_else(|| pt(292.0, 322.0));
    let btn_theme = driver
        .hit_center_by_action(ACT_THEME_TOGGLE)
        .unwrap_or_else(|| pt(780.0, 42.0));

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

    let total_frames = 300u32;
    let dt = 1.0 / 60.0;
    let mut events = Vec::with_capacity(4);
    let mut saved_ripple_still = false;
    let mut last_cursor = pt(droplet_start.x.0 - 90.0, droplet_start.y.0 + 40.0);

    for f in 0..total_frames {
        events.clear();

        if f < 36 {
            // 0.0s - 0.6s: 活体流体自然流动 + 光标平滑滑向悬浮水滴
            let t = smoothstep(f as f32 / 35.0);
            last_cursor = pt(
                lerp(droplet_start.x.0 - 110.0, droplet_start.x.0, t),
                lerp(droplet_start.y.0 + 52.0, droplet_start.y.0, t),
            );
            events.push(ev_move(last_cursor));
        } else if f == 36 {
            // 抓住悬浮水滴透镜
            last_cursor = droplet_start;
            events.push(ev_move(last_cursor));
            events.push(ev_down(last_cursor));
        } else if f < 132 {
            // 0.6s - 2.2s: 拖拽水滴沿优雅 S 曲线划过中英文大标题、代码行与极光彩带，展示实时文字放大与果冻滞后
            let t = (f - 36) as f32 / 95.0;
            let s = smoothstep(t);
            let x = lerp(190.0, 680.0, s) + (t * std::f32::consts::TAU).sin() * 26.0;
            let y = 166.0 + (t * std::f32::consts::TAU * 1.25).sin() * 32.0;
            last_cursor = pt(x, y);
            events.push(ev_move(last_cursor));
        } else if f == 132 {
            // 松手触发果冻惯性回弹 + 水滴毛细冲击波
            events.push(ev_up(last_cursor));
        } else if f < 164 {
            // 2.2s - 2.73s: 水滴果冻微颤，光标平滑滑向 Clear 液态按钮
            let t = smoothstep((f - 133) as f32 / 30.0);
            last_cursor = pt(
                lerp(last_cursor.x.0, btn_clear.x.0, t * 0.25),
                lerp(last_cursor.y.0, btn_clear.y.0, t * 0.25),
            );
            events.push(ev_move(last_cursor));
        } else if f == 164 {
            last_cursor = btn_clear;
            events.push(ev_move(last_cursor));
            events.push(ev_down(last_cursor));
        } else if f < 168 {
            // 保持按压态 4 帧（~66ms），不移开鼠标
            events.push(ev_move(btn_clear));
        } else if f == 168 {
            // 松手点击 Clear 按钮激起第一波毛细折射冲击波！
            last_cursor = btn_clear;
            events.push(ev_up(btn_clear));
        } else if f < 178 {
            // 停留观察清晰冲击波扩散（第 174 帧抓波峰静帧！）
            events.push(ev_move(btn_clear));
        } else if f < 194 {
            let t = smoothstep((f - 178) as f32 / 15.0);
            last_cursor = pt(lerp(btn_clear.x.0, btn_tinted.x.0, t), lerp(btn_clear.y.0, btn_tinted.y.0, t));
            events.push(ev_move(last_cursor));
        } else if f == 194 {
            last_cursor = btn_tinted;
            events.push(ev_move(btn_tinted));
            events.push(ev_down(btn_tinted));
        } else if f < 198 {
            events.push(ev_move(btn_tinted));
        } else if f == 198 {
            // 点击 Tinted 按钮激起第二波毛细折射冲击波！
            last_cursor = btn_tinted;
            events.push(ev_up(btn_tinted));
        } else if f < 222 {
            let t = smoothstep((f - 199) as f32 / 22.0);
            last_cursor = pt(lerp(btn_tinted.x.0, btn_theme.x.0, t), lerp(btn_tinted.y.0, btn_theme.y.0, t));
            events.push(ev_move(last_cursor));
        } else if f == 222 {
            // 点击右上角「浅色晨曦」触发 460ms 纯 GPU 径向波纹切主题！
            last_cursor = btn_theme;
            events.push(ev_move(btn_theme));
            events.push(ev_down(btn_theme));
        } else if f < 226 {
            events.push(ev_move(btn_theme));
        } else if f == 226 {
            events.push(ev_up(btn_theme));
        } else if f < 244 {
            // 停留于点击点附近展示径向波纹由按钮处清晰向外扩散（第 238 帧 progress ≈ 43.5% 抓取验收中段静帧）
            events.push(ev_move(btn_theme));
        } else if f < 262 {
            // 浅色主题下平滑移动光标回水滴中心，准备回拖一段展示浅色曲面屏与折射
            let cur_drop = driver
                .hit_center_by_id(WidgetId::raw(ID_DROPLET))
                .unwrap_or_else(|| pt(620.0, 174.0));
            let t = smoothstep((f - 244) as f32 / 17.0);
            last_cursor = pt(lerp(btn_theme.x.0, cur_drop.x.0, t), lerp(btn_theme.y.0, cur_drop.y.0, t));
            events.push(ev_move(last_cursor));
        } else if f == 262 {
            events.push(ev_down(last_cursor));
        } else if f < 294 {
            let t = smoothstep((f - 262) as f32 / 31.0);
            last_cursor = pt(lerp(last_cursor.x.0, 390.0, t * 0.14), lerp(last_cursor.y.0, 172.0, t * 0.14));
            events.push(ev_move(last_cursor));
        } else if f == 294 {
            events.push(ev_up(last_cursor));
        }

        let bgra = driver.step_frame_bgra(&mut app, &mut ctx, &events, dt)?;
        stdin
            .write_all(bgra)
            .map_err(|e| format!("write video frame {f} failed: {e}"))?;

        // 在第 238 帧（点击右上角主题切换按钮后 ~200ms，progress ≈ 43.5%）抓取径向波纹切主题中段验收静帧！
        if f == 238 && !saved_ripple_still {
            if let Some(rip_path) = ripple_png_path {
                save_bgra_frame_png(rip_path, bgra, WP_W, WP_H)?;
                saved_ripple_still = true;
            }
        }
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
