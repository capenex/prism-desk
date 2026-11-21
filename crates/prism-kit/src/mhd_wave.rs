//! 1D 阻尼浅水 / 磁流体（MHD）波动物理方程与实时频谱共振状态机
//!
//! 物理方程：`dv/dt = c^2 * (h[i-1] - 2*h[i] + h[i+1]) - damp * v[i]`，
//! 支持由 Windows WASAPI Loopback 真实音频 `AudioSpectrumSnapshot` 直接注入波源，
//! 系统静音且处于播放态时无缝衔接内置 124 BPM 物理合成节拍演示共振。

use prism_core::AudioSpectrumSnapshot;

/// 1D MHD 浅水波动网格节点数（固定 48 节点，零堆分配）
pub const MHD_NODE_COUNT: usize = 48;
/// 频谱柱数量（与 `AudioSpectrumSnapshot::bands` 严格对齐）
pub const MHD_BAND_COUNT: usize = 24;

/// 1D MHD 磁流体浅水波与音频频谱共振状态
#[derive(Debug, Clone)]
pub struct MhdWaveState {
    heights: [f32; MHD_NODE_COUNT],
    velocities: [f32; MHD_NODE_COUNT],
    bands: [f32; MHD_BAND_COUNT],
    audio_pulse: f32,
    bass_level: f32,
    demo_phase: f32,
    last_beat_index: u32,
    live_active: bool,
    demo_beat_enabled: bool,
}

impl Default for MhdWaveState {
    fn default() -> Self {
        Self::new()
    }
}

impl MhdWaveState {
    pub fn new() -> Self {
        Self {
            heights: [0.0; MHD_NODE_COUNT],
            velocities: [0.0; MHD_NODE_COUNT],
            bands: [0.0; MHD_BAND_COUNT],
            audio_pulse: 0.0,
            bass_level: 0.0,
            demo_phase: 0.0,
            last_beat_index: u32::MAX,
            live_active: false,
            demo_beat_enabled: true,
        }
    }

    pub fn heights(&self) -> &[f32; MHD_NODE_COUNT] {
        &self.heights
    }

    pub fn bands(&self) -> &[f32; MHD_BAND_COUNT] {
        &self.bands
    }

    pub fn audio_pulse(&self) -> f32 {
        self.audio_pulse
    }

    pub fn bass_level(&self) -> f32 {
        self.bass_level
    }

    pub fn is_live_active(&self) -> bool {
        self.live_active
    }

    pub fn demo_beat_enabled(&self) -> bool {
        self.demo_beat_enabled
    }

    pub fn set_demo_beat_enabled(&mut self, enabled: bool) {
        self.demo_beat_enabled = enabled;
    }

    /// 手动向指定归一化位置 (`0.0..=1.0`) 注入高斯波包冲量
    pub fn inject_impulse(&mut self, center_norm: f32, strength: f32) {
        let c = center_norm.clamp(0.06, 0.94) * ((MHD_NODE_COUNT - 1) as f32);
        let sigma_sq = 6.5_f32;
        for (i, vel) in self
            .velocities
            .iter_mut()
            .enumerate()
            .take(MHD_NODE_COUNT - 1)
            .skip(1)
        {
            let d = i as f32 - c;
            let g = (-d * d / sigma_sq).exp();
            *vel = (*vel + strength * g).clamp(-14.0, 14.0);
        }
    }

    /// 推进一步 1D MHD 浅水波与频谱共振物理步进
    pub fn step(
        &mut self,
        dt_secs: f32,
        playing: bool,
        kp_index: f32,
        live: Option<&AudioSpectrumSnapshot>,
    ) {
        let dt = dt_secs.clamp(0.001, 0.04);
        let kp = kp_index.clamp(0.0, 1.0);

        if let Some(snap) = live.filter(|s| s.live_signal) {
            self.live_active = true;
            self.step_live_drive(snap, dt, kp);
        } else if self.demo_beat_enabled && playing {
            self.live_active = false;
            self.step_demo_124bpm(dt, kp);
        } else {
            self.live_active = false;
            self.step_silence_decay(dt);
        }

        self.integrate_shallow_water(dt, kp);
    }

    fn step_live_drive(&mut self, snap: &AudioSpectrumSnapshot, dt: f32, kp: f32) {
        for i in 0..MHD_BAND_COUNT {
            let target = snap.bands[i].clamp(0.0, 1.0);
            let rate = if target > self.bands[i] { 24.0 } else { 8.5 };
            self.bands[i] += (target - self.bands[i]) * (dt * rate).clamp(0.0, 1.0);
        }

        let target_bass = snap.bass.clamp(0.0, 1.0);
        self.bass_level += (target_bass - self.bass_level) * (dt * 18.0).clamp(0.0, 1.0);

        let target_pulse = (snap.beat_pulse * 0.92 + snap.bass * 0.42).clamp(0.0, 1.45);
        let pulse_rate = if target_pulse > self.audio_pulse { 26.0 } else { 7.5 };
        self.audio_pulse += (target_pulse - self.audio_pulse) * (dt * pulse_rate).clamp(0.0, 1.0);

        let drive_gain = 1.0 + kp * 0.35;
        if snap.beat_pulse > 0.16 {
            let sign = if ((self.demo_phase * 5.0) as i32) % 2 == 0 { 1.0 } else { -1.0 };
            self.inject_impulse(0.24, snap.beat_pulse * 5.8 * drive_gain * sign);
            self.inject_impulse(0.76, -snap.beat_pulse * 4.4 * drive_gain * sign);
        }
        // 中高频细波持续拨动中心与右侧磁力线波腹
        let mid_force = (snap.mid * 18.0 * drive_gain) * (self.demo_phase * 7.5).sin();
        let high_force = (snap.treble * 16.0 * drive_gain) * (self.demo_phase * 13.0).cos();
        self.velocities[MHD_NODE_COUNT / 2] =
            (self.velocities[MHD_NODE_COUNT / 2] + mid_force * dt).clamp(-14.0, 14.0);
        self.velocities[(MHD_NODE_COUNT * 3) / 4] =
            (self.velocities[(MHD_NODE_COUNT * 3) / 4] + high_force * dt).clamp(-14.0, 14.0);
        self.demo_phase = (self.demo_phase + dt) % 600.0;
    }

    fn step_demo_124bpm(&mut self, dt: f32, kp: f32) {
        const BEAT_HZ: f32 = 124.0 / 60.0; // 124 BPM
        self.demo_phase += dt;
        let beats_total = self.demo_phase * BEAT_HZ;
        let beat_idx = beats_total.floor() as u32;
        let beat_frac = beats_total.fract();
        let half_frac = (beats_total * 2.0).fract();
        let sixteenth_frac = (beats_total * 4.0).fract();

        // 4/4 强低音底鼓 + 2/4 拍反拍军鼓 + 16 分音符高频泛音闪烁
        let kick = (-beat_frac * 8.2).exp();
        let sub_tail = (-beat_frac * 3.1).exp() * (0.55 + 0.45 * (beats_total * 1.57).sin().abs());
        let snare = if beat_idx % 2 == 1 {
            (-beat_frac * 10.5).exp()
        } else {
            (-half_frac * 14.0).exp() * 0.25
        };
        let hat = (-sixteenth_frac * 16.0).exp() * (0.35 + 0.65 * ((beat_idx % 4) as f32 / 3.0));
        let chord_wave = 0.5 + 0.5 * (self.demo_phase * 1.45).sin();

        let storm_gain = 0.88 + 0.30 * kp;
        let mut target_bands = [0.0_f32; MHD_BAND_COUNT];
        for (k, slot) in target_bands.iter_mut().enumerate() {
            let u = k as f32 / (MHD_BAND_COUNT - 1) as f32;
            let v = if k < 6 {
                let shape = 1.0 - (k as f32 / 6.0) * 0.28;
                (kick * 0.92 + sub_tail * 0.34) * shape
            } else if k < 15 {
                let mid_u = (k - 6) as f32 / 8.0;
                let arp = (mid_u * 6.5 - self.demo_phase * 4.8).sin().abs();
                let bell = (mid_u * core::f32::consts::PI).sin();
                snare * 0.48 * bell + (0.20 + 0.44 * arp * chord_wave) * (0.65 + 0.35 * bell)
            } else {
                let hi_u = (k - 15) as f32 / 8.0;
                let shimmer = (hi_u * 9.0 + self.demo_phase * 7.2).cos().abs();
                hat * 0.62 + shimmer * (0.24 + 0.28 * snare) * (1.0 - hi_u * 0.25)
            };
            *slot = (v * storm_gain * (0.94 + 0.06 * (u * 12.0 + self.demo_phase * 3.0).sin()))
                .clamp(0.0, 1.0);
        }

        for i in 0..MHD_BAND_COUNT {
            let rate = if target_bands[i] > self.bands[i] { 26.0 } else { 9.5 };
            self.bands[i] += (target_bands[i] - self.bands[i]) * (dt * rate).clamp(0.0, 1.0);
        }

        let target_bass = (kick * 0.82 + sub_tail * 0.24).clamp(0.0, 1.0);
        self.bass_level += (target_bass - self.bass_level) * (dt * 20.0).clamp(0.0, 1.0);

        let target_pulse = (kick * 1.12 + snare * 0.22).clamp(0.0, 1.35) * (0.92 + 0.20 * kp);
        let p_rate = if target_pulse > self.audio_pulse { 32.0 } else { 7.8 };
        self.audio_pulse += (target_pulse - self.audio_pulse) * (dt * p_rate).clamp(0.0, 1.0);

        // 节拍触发瞬间向 1D MHD 浅水波注入对称磁暴孤子冲量
        if beat_idx != self.last_beat_index {
            self.last_beat_index = beat_idx;
            let sign = if beat_idx.is_multiple_of(2) { 1.0 } else { -1.0 };
            let amp = (5.6 + 2.6 * kp) * sign;
            self.inject_impulse(0.28, amp);
            self.inject_impulse(0.72, -amp * 0.82);
            if beat_idx % 2 == 1 {
                self.inject_impulse(0.50, -amp * 0.65);
            }
        } else {
            // 节拍间维持柔和旋律驻波张力
            let melodic = (self.demo_phase * 6.2).sin() * (8.5 + 4.5 * kp) * dt;
            self.velocities[MHD_NODE_COUNT / 2] =
                (self.velocities[MHD_NODE_COUNT / 2] + melodic).clamp(-14.0, 14.0);
        }
    }

    fn step_silence_decay(&mut self, dt: f32) {
        let decay = (-dt * 7.5).exp();
        for b in &mut self.bands {
            *b *= decay;
            if *b < 0.002 {
                *b = 0.0;
            }
        }
        self.bass_level *= decay;
        self.audio_pulse *= decay;
        if self.bass_level < 0.002 {
            self.bass_level = 0.0;
        }
        if self.audio_pulse < 0.002 {
            self.audio_pulse = 0.0;
        }
    }

    /// 2 次子步辛欧拉积分 1D 阻尼浅水波动方程（保证 CFL 数值无条件稳定）
    fn integrate_shallow_water(&mut self, dt: f32, kp: f32) {
        let sub_dt = dt * 0.5;
        let c_sq = 135.0 + kp * 115.0;
        let restore = 4.8 + kp * 1.4;
        let damp = 3.2 - kp * 0.45;
        let mut next_h = self.heights;

        for _ in 0..2 {
            for i in 1..(MHD_NODE_COUNT - 1) {
                let lap = self.heights[i - 1] - 2.0 * self.heights[i] + self.heights[i + 1];
                let accel = c_sq * lap - restore * self.heights[i] - damp * self.velocities[i];
                let v = (self.velocities[i] + accel * sub_dt).clamp(-14.0, 14.0);
                self.velocities[i] = v;
                next_h[i] = (self.heights[i] + v * sub_dt).clamp(-1.4, 1.4);
            }
            next_h[0] = 0.0;
            next_h[MHD_NODE_COUNT - 1] = 0.0;
            self.velocities[0] = 0.0;
            self.velocities[MHD_NODE_COUNT - 1] = 0.0;
            self.heights = next_h;
        }
    }
}

pub(crate) fn resample_mhd_48(src: &[f32]) -> Option<[f32; MHD_NODE_COUNT]> {
    if src.len() < 2 {
        return None;
    }
    let mut out = [0.0_f32; MHD_NODE_COUNT];
    let max_idx = (src.len() - 1) as f32;
    for (i, slot) in out.iter_mut().enumerate() {
        let pos = (i as f32 / (MHD_NODE_COUNT - 1) as f32) * max_idx;
        let i0 = pos.floor() as usize;
        let i1 = (i0 + 1).min(src.len() - 1);
        let frac = pos - i0 as f32;
        let v = src[i0] * (1.0 - frac) + src[i1] * frac;
        *slot = if v.is_finite() { v.clamp(-1.4, 1.4) } else { 0.0 };
    }
    Some(out)
}

#[inline]
pub(crate) fn sample_band_24(bands: &[f32; MHD_BAND_COUNT], u: f32) -> f32 {
    let fidx = u.clamp(0.0, 1.0) * ((MHD_BAND_COUNT - 1) as f32);
    let k0 = fidx.floor() as usize;
    let k1 = (k0 + 1).min(MHD_BAND_COUNT - 1);
    let fr = fidx - k0 as f32;
    (bands[k0] * (1.0 - fr) + bands[k1] * fr).clamp(0.0, 1.0)
}

#[inline]
pub(crate) fn sample_mhd_48(wv: &[f32; MHD_NODE_COUNT], u: f32, echo: bool) -> f32 {
    let su = if echo { (1.0 - u * 0.92 - 0.04).clamp(0.0, 1.0) } else { u.clamp(0.0, 1.0) };
    let pos = su * ((MHD_NODE_COUNT - 1) as f32);
    let i0 = pos.floor() as usize;
    let i1 = (i0 + 1).min(MHD_NODE_COUNT - 1);
    let fr = pos - i0 as f32;
    let val = wv[i0] * (1.0 - fr) + wv[i1] * fr;
    if echo { -val * 0.72 } else { val }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mhd_wave_propagates_crest_and_decays_cleanly() {
        let mut wave = MhdWaveState::new();
        wave.set_demo_beat_enabled(false);
        wave.inject_impulse(0.5, 8.0);

        let mid = MHD_NODE_COUNT / 2;
        let side = mid + 8;
        assert_eq!(wave.heights()[side], 0.0);

        let mut side_peak = 0.0_f32;
        for _ in 0..60 {
            wave.step(1.0 / 60.0, false, 0.5, None);
            side_peak = side_peak.max(wave.heights()[side].abs());
        }
        assert!(
            side_peak > 0.08,
            "1D MHD wave crest must propagate outward from center (side_peak={side_peak:.4})"
        );

        for _ in 0..320 {
            wave.step(1.0 / 60.0, false, 0.5, None);
        }
        let residual = wave.heights().iter().fold(0.0_f32, |m, v| m.max(v.abs()));
        assert!(
            residual < 0.02 && wave.heights().iter().all(|v| v.is_finite()),
            "Damped MHD wave must converge cleanly toward zero (residual={residual:.4})"
        );
    }

    #[test]
    fn mhd_wave_tracks_live_signal_and_falls_back_to_demo_on_silence() {
        let mut wave = MhdWaveState::new();
        let mut live_snap = AudioSpectrumSnapshot {
            bass: 0.85,
            mid: 0.48,
            treble: 0.32,
            beat_pulse: 0.92,
            bands: [0.25; 24],
            live_signal: true,
        };
        live_snap.bands[1] = 0.95;

        for _ in 0..10 {
            wave.step(1.0 / 60.0, true, 0.6, Some(&live_snap));
        }
        assert!(wave.is_live_active());
        assert!(wave.audio_pulse() > 0.55);
        assert!(wave.bands()[1] > 0.65);

        // 切回静音 + 播放态：无缝回退至 124 BPM 演示共振
        let silent = AudioSpectrumSnapshot::default();
        let mut demo_peak = 0.0_f32;
        for _ in 0..40 {
            wave.step(1.0 / 60.0, true, 0.5, Some(&silent));
            demo_peak = demo_peak.max(wave.audio_pulse());
        }
        assert!(!wave.is_live_active());
        assert!(demo_peak > 0.45, "Demo 124 BPM fallback must drive audio_pulse ({demo_peak:.3})");

        // 暂停后平滑归零
        for _ in 0..80 {
            wave.step(1.0 / 60.0, false, 0.5, Some(&silent));
        }
        assert!(wave.audio_pulse() < 0.02, "Paused silent state must decay to ~0");
    }
}
