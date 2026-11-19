//! 60fps 真 GPU 离屏互动演示录制器（`--record-demo <out.mp4>`，直推 BGRA 帧至 `ffmpeg` 压制 H.264 MP4）

use crate::state::{
    ACT_RIGHT_TAB_STEPS, ACT_TOGGLE_POPOVER, ACT_TOGGLE_RIGHT_PANEL, APPEARANCE_ACTIONS,
};
use crate::PrismCoderApp;
use prism_core::{HeadlessAppDriver, Modifiers, MouseButton, PlatformEvent, UiContext};
use prism_math::{LogicalPx, PhysicalPx, Point, ScaleFactor, Size};
use std::io::Write;
use std::path::Path;
use std::process::{ChildStdin, Command, Stdio};

const DEMO_W: u32 = 1280;
const DEMO_H: u32 = 800;
const DEMO_FPS: u32 = 60;
const DT_SECS: f32 = 1.0 / (DEMO_FPS as f32);

struct DemoSession<'a> {
    app: &'a mut PrismCoderApp,
    ctx: &'a mut UiContext,
    driver: HeadlessAppDriver,
    stdin: ChildStdin,
    cursor: Point<LogicalPx>,
    frame_idx: u32,
    action_log: Vec<String>,
}

impl<'a> DemoSession<'a> {
    fn emit_frame(&mut self, events: &[PlatformEvent], record: bool) -> Result<(), String> {
        let bgra = self.driver.step_frame_bgra(self.app, self.ctx, events, DT_SECS)?;
        if record {
            self.stdin
                .write_all(bgra)
                .map_err(|e| format!("ffmpeg write failed at frame {}: {e}", self.frame_idx))?;
            self.frame_idx += 1;
        }
        Ok(())
    }

    fn move_ev(position: Point<LogicalPx>) -> PlatformEvent {
        PlatformEvent::PointerMoved { position, modifiers: Modifiers::empty() }
    }

    fn glide_to(&mut self, target: Point<LogicalPx>, frames: u32) -> Result<(), String> {
        let start = self.cursor;
        let n = frames.max(1);
        for i in 1..=n {
            let t = (i as f32) / (n as f32);
            let ease = t * t * (3.0 - 2.0 * t);
            let pos = Point::new(
                LogicalPx(start.x.0 + (target.x.0 - start.x.0) * ease),
                LogicalPx(start.y.0 + (target.y.0 - start.y.0) * ease),
            );
            self.cursor = pos;
            self.emit_frame(&[Self::move_ev(pos)], true)?;
        }
        Ok(())
    }

    fn hold(&mut self, frames: u32) -> Result<(), String> {
        let ev = [Self::move_ev(self.cursor)];
        for _ in 0..frames {
            self.emit_frame(&ev, true)?;
        }
        Ok(())
    }

    fn target_by_action(&self, tag: u32, label: &str) -> Result<Point<LogicalPx>, String> {
        self.driver
            .hit_center_by_action(tag)
            .ok_or_else(|| format!("demo target '{label}' (action={tag}) not found in hit_targets"))
    }

    fn click_current(&mut self, expected_tag: u32, label: &str) -> Result<(), String> {
        let position = self.cursor;
        let mods = Modifiers::empty();
        self.emit_frame(&[PlatformEvent::PointerDown { position, button: MouseButton::Left, modifiers: mods }], true)?;
        self.emit_frame(&[Self::move_ev(position)], true)?;
        self.emit_frame(&[PlatformEvent::PointerUp { position, button: MouseButton::Left, modifiers: mods }], true)?;

        let fired = self.driver.last_actions().iter().any(|a| a.action_tag == expected_tag);
        if !fired {
            return Err(format!(
                "demo click '{label}' at ({:.1},{:.1}) missed action={expected_tag} (actual={:?})",
                position.x.0, position.y.0, self.driver.last_actions()
            ));
        }
        let secs = (self.frame_idx as f32) / (DEMO_FPS as f32);
        self.action_log.push(format!(
            "t={secs:.2}s f={:03} [OK] {label} (tag={expected_tag}) @ ({:.0},{:.0}) preset={} dc={}",
            self.frame_idx, position.x.0, position.y.0,
            self.app.state.theme_engine.preset().label(), self.driver.metrics().draw_calls,
        ));
        Ok(())
    }

    fn glide_and_click(&mut self, tag: u32, label: &str, glide_frames: u32) -> Result<(), String> {
        let pt = self.target_by_action(tag, label)?;
        self.glide_to(pt, glide_frames)?;
        self.click_current(tag, label)
    }
}

pub(crate) fn record_demo_mp4(
    app: &mut PrismCoderApp,
    out_path: &Path,
    force_warp: bool,
) -> Result<(), String> {
    if let Some(parent) = out_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(|e| format!("create output dir failed: {e}"))?;
    }

    app.state.persist_visual_prefs = false;
    let initial_profile = app
        .state
        .theme_engine
        .contrast_profile()
        .map(prism_kit::ContrastProfile::slug)
        .unwrap_or("custom");
    let initial_contrast = app.state.theme_engine.tuning().contrast;
    let mut ctx = UiContext::new(app.state.preferred_theme_id());
    app.state.theme_engine.sync_ui_context(&mut ctx);

    let scale = ScaleFactor::new(1.0);
    let driver = HeadlessAppDriver::new(DEMO_W, DEMO_H, scale, force_warp)?;
    let mut child = Command::new("ffmpeg")
        .args([
            "-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "bgra",
            "-s", "1280x800", "-r", "60", "-i", "-",
            "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "18",
            "-preset", "medium", "-movflags", "+faststart",
        ])
        .arg(out_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("failed to launch ffmpeg: {e}"))?;

    let stdin = child.stdin.take().ok_or_else(|| "ffmpeg stdin unavailable".to_string())?;
    let start_pos = Point::new(LogicalPx(460.0), LogicalPx(480.0));
    let mut sess = DemoSession {
        app, ctx: &mut ctx, driver, stdin, cursor: start_pos, frame_idx: 0,
        action_log: Vec::with_capacity(16),
    };

    // 预热首帧以同步视口尺寸、字形图集遥测与全部基础 HitTarget
    sess.emit_frame(
        &[
            PlatformEvent::Resized {
                physical_size: Size::new(PhysicalPx(DEMO_W as f32), PhysicalPx(DEMO_H as f32)),
                scale_factor: scale,
                is_maximized: false,
            },
            DemoSession::move_ev(start_pos),
        ],
        false,
    )?;

    // 1. 0.0–0.8s：微光夜璃开场，扫过聊天气泡与顶栏按钮展示 Fluent Reveal 光边
    sess.glide_to(Point::new(LogicalPx(680.0), LogicalPx(260.0)), 24)?;
    let pop_btn = sess.target_by_action(ACT_TOGGLE_POPOVER, "appearance_btn")?;
    sess.glide_to(pop_btn, 24)?;

    // 2. 0.8–1.5s：点击「微光夜璃」弹出外观浮窗（光脉冲 + 弹性缩放），移向「晴空冰璃」
    sess.click_current(ACT_TOGGLE_POPOVER, "open_popover")?;
    sess.hold(18)?;
    let ice_btn = sess.target_by_action(APPEARANCE_ACTIONS.liuli_ice, "liuli_ice_sky")?;
    sess.glide_to(ice_btn, 21)?;

    // 3. 1.5–2.6s：点击「晴空冰璃」触发 460ms 径向波纹全屏换肤，随后移向「参数精调」
    sess.click_current(APPEARANCE_ACTIONS.liuli_ice, "switch_ice_sky")?;
    sess.hold(42)?;
    sess.glide_and_click(APPEARANCE_ACTIONS.tab_tuning, "tab_tuning", 21)?;

    // 4. 2.6–3.6s：展示滑动药丸切至参数精调，连点 2 下「全局对比度 +」实时调参
    sess.hold(15)?;
    sess.glide_and_click(APPEARANCE_ACTIONS.contrast_inc, "contrast_inc_1", 12)?;
    sess.hold(9)?;
    sess.click_current(APPEARANCE_ACTIONS.contrast_inc, "contrast_inc_2")?;
    sess.glide_and_click(APPEARANCE_ACTIONS.tab_presets, "tab_presets", 15)?;

    // 5. 3.6–4.7s：切回预设点击「京都和纸」（3 DC -> 2 DC 波纹），再点空白区原子化收起浮窗
    sess.glide_and_click(APPEARANCE_ACTIONS.solid_kyoto_paper, "switch_kyoto_paper", 14)?;
    sess.glide_to(Point::new(LogicalPx(520.0), LogicalPx(340.0)), 17)?;
    sess.click_current(APPEARANCE_ACTIONS.close_popover, "close_popover")?;
    sess.hold(10)?;

    // 6. 4.7–5.8s：点击右侧「执行遥测」（滑动药丸 Tab），再点「检视」零重排滑出右栏
    sess.glide_and_click(ACT_RIGHT_TAB_STEPS, "right_tab_steps", 16)?;
    sess.hold(12)?;
    sess.glide_and_click(ACT_TOGGLE_RIGHT_PANEL, "collapse_inspector", 13)?;
    sess.hold(35)?;

    // 7. 5.8–7.6s：再点「检视」展开右栏，打开浮窗切回「微光夜璃」波纹收官并优雅定格 0.5s
    sess.click_current(ACT_TOGGLE_RIGHT_PANEL, "expand_inspector")?;
    sess.hold(11)?;
    sess.glide_and_click(ACT_TOGGLE_POPOVER, "reopen_popover", 10)?;
    sess.hold(10)?;
    sess.glide_and_click(APPEARANCE_ACTIONS.liuli_twilight, "switch_twilight_ink", 12)?;
    sess.hold(56)?;

    let DemoSession { frame_idx: total_frames, action_log, stdin, app, .. } = sess;
    let contrast_final = app.state.theme_engine.tuning().contrast;
    drop(stdin);

    let output = child.wait_with_output().map_err(|e| format!("wait ffmpeg failed: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("ffmpeg exited with {}: {stderr}", output.status));
    }

    println!(
        "DEMO_RECORD_OK frames={total_frames} duration={:.2}s size={DEMO_W}x{DEMO_H} fps={DEMO_FPS} profile={initial_profile} initial_contrast={initial_contrast:.2} final_contrast={contrast_final:.2} out={}",
        (total_frames as f32) / (DEMO_FPS as f32),
        out_path.display()
    );
    for line in action_log {
        println!("  {line}");
    }
    Ok(())
}
