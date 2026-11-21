//! Windows 原生 WASAPI Loopback 系统音频实时采集与 24 频段 Goertzel 频谱分析器
//!
//! 零外部 crate、零外部 DLL：直接通过 `windows` COM 接口捕获默认播放设备的混音回环，
//! 在后台低优先级线程完成窗函数 Goertzel 24 频点能量提取与瞬态低音鼓点检测；
//! 无声卡/静音/拔插/无权限时优雅静默降级为全零 `live_signal = false`，停止后严格 0.0% CPU。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows::core::{GUID, HRESULT, Interface};
use windows::Win32::Media::Audio::{
    eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDevice, IMMDeviceEnumerator,
    MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_LOOPBACK, WAVEFORMATEX, WAVEFORMATEXTENSIBLE,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX, CLSCTX_ALL,
    COINIT_MULTITHREADED,
};
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
};

const BAND_COUNT: usize = 24;
const ANALYSIS_WINDOW: usize = 1024;
const WAVE_FORMAT_PCM_TAG: u16 = 1;
const WAVE_FORMAT_IEEE_FLOAT_TAG: u16 = 3;
const WAVE_FORMAT_EXTENSIBLE_TAG: u16 = 0xFFFE;

/// `KSDATAFORMAT_SUBTYPE_PCM` (`00000001-0000-0010-8000-00aa00389b71`)
const SUBTYPE_PCM: GUID = GUID::from_values(
    0x0000_0001,
    0x0000,
    0x0010,
    [0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71],
);

/// `KSDATAFORMAT_SUBTYPE_IEEE_FLOAT` (`00000003-0000-0010-8000-00aa00389b71`)
const SUBTYPE_IEEE_FLOAT: GUID = GUID::from_values(
    0x0000_0003,
    0x0000,
    0x0010,
    [0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71],
);

/// 实时音频频谱与低音鼓点能量快照（无锁拷贝至渲染主线程）
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AudioSpectrumSnapshot {
    pub bass: f32,        // 0.0..=1.0 低频鼓点能量 (20..180Hz)
    pub mid: f32,         // 0.0..=1.0 中频旋律能量 (180..2200Hz)
    pub treble: f32,      // 0.0..=1.0 高频泛音能量 (2200..12000Hz)
    pub beat_pulse: f32,  // 0.0..=1.0 瞬态鼓点冲击脉冲（快速抬升 + 平滑指数衰减）
    pub bands: [f32; 24], // 24 个对数分布频段能量 (0.0..=1.0)
    pub live_signal: bool,// 当前是否检测到真实系统音频信号（静音/无设备为 false）
}

/// 24 个对数分布分析中心频率（32Hz ~ 12000Hz）
pub fn band_center_frequencies() -> [f32; BAND_COUNT] {
    let mut freqs = [0.0_f32; BAND_COUNT];
    let f_min = 32.0_f32;
    let ratio = 12_000.0_f32 / f_min;
    for (k, slot) in freqs.iter_mut().enumerate() {
        *slot = f_min * ratio.powf(k as f32 / (BAND_COUNT - 1) as f32);
    }
    freqs
}

/// 纯数学窗口分析器：输入单声道归一 PCM 窗口，输出 24 频段能量与瞬态鼓点脉冲
pub fn analyze_pcm_window(
    mono: &[f32],
    sample_rate: u32,
    prev_bass_avg: &mut f32,
    prev_pulse: &mut f32,
    dt_secs: f32,
) -> AudioSpectrumSnapshot {
    let dt = dt_secs.clamp(0.001, 0.12);
    let decay = (-dt * 7.8).exp();
    if mono.len() < 32 || sample_rate < 8_000 {
        *prev_bass_avg *= decay;
        *prev_pulse *= decay;
        return AudioSpectrumSnapshot {
            beat_pulse: if *prev_pulse > 0.005 { *prev_pulse } else { 0.0 },
            ..Default::default()
        };
    }

    let n = mono.len();
    let n_f = n as f32;
    let mut sum_sq = 0.0_f32;
    for &s in mono {
        if s.is_finite() {
            sum_sq += s * s;
        }
    }
    let rms = (sum_sq / n_f).sqrt();
    if rms < 1.5e-4 {
        *prev_bass_avg *= decay;
        *prev_pulse *= decay;
        return AudioSpectrumSnapshot {
            beat_pulse: if *prev_pulse > 0.005 { *prev_pulse } else { 0.0 },
            ..Default::default()
        };
    }

    let sr = sample_rate as f32;
    let use_len = n.min(ANALYSIS_WINDOW);
    let slice = &mono[n - use_len..];
    let win_scale = 1.0 / (use_len.saturating_sub(1).max(1) as f32);

    // Hann 窗 + 原位 1024 点 Radix-2 FFT（全频段零盲区、O(N log N) 零堆分配）
    let mut re = [0.0_f32; ANALYSIS_WINDOW];
    let mut im = [0.0_f32; ANALYSIS_WINDOW];
    for (i, &s) in slice.iter().enumerate() {
        let w = 0.5 * (1.0 - (core::f32::consts::TAU * i as f32 * win_scale).cos());
        re[i] = if s.is_finite() { s * w } else { 0.0 };
    }
    fft_radix2_inplace(&mut re, &mut im);

    let bin_hz = sr / (ANALYSIS_WINDOW as f32);
    let max_bin = ANALYSIS_WINDOW / 2 - 1;
    let norm_gain = 4.0 / (use_len as f32);
    let f_min = 28.0_f32;
    let f_ratio = 12_800.0_f32 / f_min;

    let mut bands = [0.0_f32; BAND_COUNT];
    for (k, slot) in bands.iter_mut().enumerate() {
        let f_lo = f_min * f_ratio.powf(k as f32 / BAND_COUNT as f32);
        let f_hi = f_min * f_ratio.powf((k + 1) as f32 / BAND_COUNT as f32);
        let b_lo = ((f_lo / bin_hz).floor() as usize).clamp(1, max_bin);
        let b_hi = ((f_hi / bin_hz).ceil() as usize).clamp(b_lo, max_bin);
        let mut energy_sq = 0.0_f32;
        let mut peak = 0.0_f32;
        for b in b_lo..=b_hi {
            let mag = (re[b] * re[b] + im[b] * im[b]).sqrt() * norm_gain;
            energy_sq += mag * mag;
            if mag > peak {
                peak = mag;
            }
        }
        let rms_band = (energy_sq / ((b_hi - b_lo + 1) as f32)).sqrt();
        let combined = peak * 0.72 + rms_band * 0.28;
        let tilt = 0.90 + 0.35 * (k as f32 / (BAND_COUNT - 1) as f32);
        *slot = (combined * 2.35 * tilt).powf(0.68).clamp(0.0, 1.0);
    }

    let bass = band_energy(&bands[0..7]);
    let mid = band_energy(&bands[7..16]);
    let treble = band_energy(&bands[16..24]);

    let prev_avg = *prev_bass_avg;
    *prev_bass_avg = prev_avg * 0.88 + bass * 0.12;
    let onset = (bass - prev_avg * 1.08).max(0.0);
    let instant_pulse = (onset * 2.9 + (bass - 0.52).max(0.0) * 0.72).clamp(0.0, 1.0);
    *prev_pulse = (*prev_pulse * decay).max(instant_pulse).clamp(0.0, 1.0);

    AudioSpectrumSnapshot {
        bass,
        mid,
        treble,
        beat_pulse: *prev_pulse,
        bands,
        live_signal: true,
    }
}

/// 原位迭代 Cooley-Tukey Radix-2 FFT（固定 1024 点，零堆分配）
fn fft_radix2_inplace(re: &mut [f32; ANALYSIS_WINDOW], im: &mut [f32; ANALYSIS_WINDOW]) {
    let n = ANALYSIS_WINDOW;
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while (j & bit) != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2usize;
    while len <= n {
        let half = len >> 1;
        let ang = -core::f32::consts::TAU / (len as f32);
        let (wlen_re, wlen_im) = (ang.cos(), ang.sin());
        let mut start = 0usize;
        while start < n {
            let (mut wr, mut wi) = (1.0_f32, 0.0_f32);
            for k in 0..half {
                let u_idx = start + k;
                let v_idx = u_idx + half;
                let vr = re[v_idx] * wr - im[v_idx] * wi;
                let vi = re[v_idx] * wi + im[v_idx] * wr;
                let ur = re[u_idx];
                let ui = im[u_idx];
                re[u_idx] = ur + vr;
                im[u_idx] = ui + vi;
                re[v_idx] = ur - vr;
                im[v_idx] = ui - vi;
                let next_wr = wr * wlen_re - wi * wlen_im;
                wi = wr * wlen_im + wi * wlen_re;
                wr = next_wr;
            }
            start += len;
        }
        len <<= 1;
    }
}

#[inline]
fn band_energy(slice: &[f32]) -> f32 {
    if slice.is_empty() {
        return 0.0;
    }
    let mut sum = 0.0_f32;
    let mut peak = 0.0_f32;
    for &v in slice {
        sum += v;
        if v > peak {
            peak = v;
        }
    }
    let mean = sum / (slice.len() as f32);
    (peak * 0.68 + mean * 0.32).clamp(0.0, 1.0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SampleFormat {
    Float32,
    Int16,
}

struct MixFormatInfo {
    sample_rate: u32,
    channels: usize,
    format: SampleFormat,
}

unsafe fn inspect_wave_format(fmt_ptr: *const WAVEFORMATEX) -> Option<MixFormatInfo> {
    if fmt_ptr.is_null() {
        return None;
    }
    let wf = unsafe { *fmt_ptr };
    let channels = wf.nChannels as usize;
    let sample_rate = wf.nSamplesPerSec;
    if channels == 0 || sample_rate < 8_000 {
        return None;
    }
    let format = match wf.wFormatTag {
        WAVE_FORMAT_IEEE_FLOAT_TAG if wf.wBitsPerSample == 32 => SampleFormat::Float32,
        WAVE_FORMAT_PCM_TAG if wf.wBitsPerSample == 16 => SampleFormat::Int16,
        WAVE_FORMAT_EXTENSIBLE_TAG => {
            let ext = unsafe { *(fmt_ptr as *const WAVEFORMATEXTENSIBLE) };
            let sub = unsafe { core::ptr::addr_of!(ext.SubFormat).read_unaligned() };
            if sub == SUBTYPE_IEEE_FLOAT && wf.wBitsPerSample == 32 {
                SampleFormat::Float32
            } else if sub == SUBTYPE_PCM && wf.wBitsPerSample == 16 {
                SampleFormat::Int16
            } else {
                return None;
            }
        }
        _ => return None,
    };
    Some(MixFormatInfo {
        sample_rate,
        channels,
        format,
    })
}

/// Windows 原生 WASAPI 系统音频回环捕获器（支持热启停，关闭后 0.0% CPU）
pub struct WasapiLoopbackCapture {
    running: Arc<AtomicBool>,
    snapshot: Arc<Mutex<AudioSpectrumSnapshot>>,
    worker: Option<JoinHandle<()>>,
}

impl Default for WasapiLoopbackCapture {
    fn default() -> Self {
        Self::new()
    }
}

impl WasapiLoopbackCapture {
    pub fn new() -> Self {
        Self {
            running: Arc::new(AtomicBool::new(false)),
            snapshot: Arc::new(Mutex::new(AudioSpectrumSnapshot::default())),
            worker: None,
        }
    }

    /// 启动后台 WASAPI Loopback 线程；重复调用安全幂等
    pub fn start(&mut self) -> Result<(), String> {
        if self.is_running() {
            return Ok(());
        }
        self.stop();
        self.running.store(true, Ordering::SeqCst);
        let running = Arc::clone(&self.running);
        let snapshot = Arc::clone(&self.snapshot);
        let handle = thread::Builder::new()
            .name("prism-wasapi-loopback".to_string())
            .spawn(move || loopback_thread_main(running, snapshot))
            .map_err(|e| format!("spawn WASAPI loopback thread failed: {e}"))?;
        self.worker = Some(handle);
        Ok(())
    }

    /// 立即通知采集线程退出并回收 COM 与线程句柄（关闭后 0.0% CPU）
    pub fn stop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
        if let Ok(mut guard) = self.snapshot.lock() {
            *guard = AudioSpectrumSnapshot::default();
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Acquire) && self.worker.is_some()
    }

    /// 获取最新一帧音频频谱快照（无阻塞、绝不 panic）
    pub fn snapshot(&self) -> AudioSpectrumSnapshot {
        self.snapshot
            .lock()
            .map(|g| *g)
            .unwrap_or_default()
    }
}

impl Drop for WasapiLoopbackCapture {
    fn drop(&mut self) {
        self.stop();
    }
}

fn store_snapshot(slot: &Mutex<AudioSpectrumSnapshot>, snap: AudioSpectrumSnapshot) {
    if let Ok(mut guard) = slot.lock() {
        *guard = snap;
    }
}

fn smooth_snapshot(prev: AudioSpectrumSnapshot, target: AudioSpectrumSnapshot) -> AudioSpectrumSnapshot {
    let mut bands = [0.0_f32; BAND_COUNT];
    for i in 0..BAND_COUNT {
        let alpha = if target.bands[i] > prev.bands[i] { 0.62 } else { 0.24 };
        bands[i] = prev.bands[i] + (target.bands[i] - prev.bands[i]) * alpha;
    }
    let blend = |p: f32, t: f32| {
        let a = if t > p { 0.65 } else { 0.26 };
        (p + (t - p) * a).clamp(0.0, 1.0)
    };
    AudioSpectrumSnapshot {
        bass: blend(prev.bass, target.bass),
        mid: blend(prev.mid, target.mid),
        treble: blend(prev.treble, target.treble),
        beat_pulse: target.beat_pulse.max(prev.beat_pulse * 0.82).clamp(0.0, 1.0),
        bands,
        live_signal: target.live_signal,
    }
}

fn loopback_thread_main(running: Arc<AtomicBool>, snapshot: Arc<Mutex<AudioSpectrumSnapshot>>) {
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let need_uninit = hr.is_ok();
        let _ = run_wasapi_session(&running, &snapshot);
        store_snapshot(&snapshot, AudioSpectrumSnapshot::default());
        if need_uninit {
            CoUninitialize();
        }
    }
}

/// 直接通过 `IMMDevice` 标准 COM vtable 槽位 3 (`Activate`) 激活 `IAudioClient`（免引入 `Win32_System_Variant` / `PROPVARIANT`）
unsafe fn activate_audio_client(device: &IMMDevice) -> Result<IAudioClient, ()> {
    type ActivateFn = unsafe extern "system" fn(
        this: *mut core::ffi::c_void,
        iid: *const GUID,
        dwclsctx: CLSCTX,
        pactivationparams: *const core::ffi::c_void,
        ppinterface: *mut *mut core::ffi::c_void,
    ) -> HRESULT;
    let raw = device.as_raw();
    if raw.is_null() {
        return Err(());
    }
    let vtbl = unsafe { *(raw as *const *const *const core::ffi::c_void) };
    let activate: ActivateFn = unsafe { core::mem::transmute(*vtbl.add(3)) };
    let mut out_ptr: *mut core::ffi::c_void = core::ptr::null_mut();
    let hr = unsafe { activate(raw, &IAudioClient::IID, CLSCTX_ALL, core::ptr::null(), &mut out_ptr) };
    if hr.is_err() || out_ptr.is_null() {
        return Err(());
    }
    Ok(unsafe { IAudioClient::from_raw(out_ptr) })
}

unsafe fn run_wasapi_session(
    running: &AtomicBool,
    snapshot: &Mutex<AudioSpectrumSnapshot>,
) -> Result<(), ()> {
    let enumerator: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.map_err(|_| ())?;
    let device = unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }.map_err(|_| ())?;
    let audio_client = unsafe { activate_audio_client(&device) }?;

    let fmt_ptr = unsafe { audio_client.GetMixFormat() }.map_err(|_| ())?;
    let fmt_info = unsafe { inspect_wave_format(fmt_ptr) };
    let init_res = match fmt_info {
        Some(_) => unsafe {
            audio_client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK,
                500_000, // 50ms shared buffer
                0,
                fmt_ptr,
                None,
            )
        },
        None => {
            unsafe { CoTaskMemFree(Some(fmt_ptr.cast())) };
            return Err(());
        }
    };
    unsafe { CoTaskMemFree(Some(fmt_ptr.cast())) };
    init_res.map_err(|_| ())?;

    let fmt = match fmt_info {
        Some(v) => v,
        None => return Err(()),
    };
    let capture: IAudioCaptureClient = unsafe { audio_client.GetService() }.map_err(|_| ())?;
    unsafe { audio_client.Start() }.map_err(|_| ())?;

    let mut ring = [0.0_f32; ANALYSIS_WINDOW];
    let mut ring_pos = 0usize;
    let mut filled = 0usize;
    let mut ordered = [0.0_f32; ANALYSIS_WINDOW];
    let mut prev_bass_avg = 0.0_f32;
    let mut prev_pulse = 0.0_f32;
    let mut smoothed = AudioSpectrumSnapshot::default();
    let mut last_tick = Instant::now();
    let mut last_packet_at = Instant::now();

    while running.load(Ordering::Acquire) {
        let mut received_frames = false;
        loop {
            let packet_len = match unsafe { capture.GetNextPacketSize() } {
                Ok(n) => n,
                Err(_) => {
                    let _ = unsafe { audio_client.Stop() };
                    return Err(());
                }
            };
            if packet_len == 0 {
                break;
            }
            let mut data_ptr: *mut u8 = core::ptr::null_mut();
            let mut num_frames = 0u32;
            let mut flags = 0u32;
            if unsafe { capture.GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None) }
                .is_err()
            {
                let _ = unsafe { audio_client.Stop() };
                return Err(());
            }

            let silent = (flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)) != 0 || data_ptr.is_null();
            let frames = num_frames as usize;
            if frames > 0 {
                received_frames = true;
                push_frames_to_ring(
                    &mut ring,
                    &mut ring_pos,
                    &mut filled,
                    data_ptr,
                    frames,
                    fmt.channels,
                    fmt.format,
                    silent,
                );
            }
            let _ = unsafe { capture.ReleaseBuffer(num_frames) };
        }

        let now = Instant::now();
        let dt = now.duration_since(last_tick).as_secs_f32().clamp(0.004, 0.10);
        last_tick = now;

        if received_frames {
            last_packet_at = now;
            if filled >= 256 {
                let len = filled.min(ANALYSIS_WINDOW);
                let start = (ring_pos + ANALYSIS_WINDOW - len) % ANALYSIS_WINDOW;
                for i in 0..len {
                    ordered[i] = ring[(start + i) % ANALYSIS_WINDOW];
                }
                let raw = analyze_pcm_window(
                    &ordered[..len],
                    fmt.sample_rate,
                    &mut prev_bass_avg,
                    &mut prev_pulse,
                    dt,
                );
                smoothed = smooth_snapshot(smoothed, raw);
                store_snapshot(snapshot, smoothed);
            }
        } else if now.duration_since(last_packet_at) > Duration::from_millis(160) {
            // 系统当前无音频渲染会话：平滑衰减并归位 live_signal = false
            let silent_raw = AudioSpectrumSnapshot::default();
            smoothed = smooth_snapshot(smoothed, silent_raw);
            smoothed.live_signal = false;
            prev_bass_avg *= 0.85;
            prev_pulse *= 0.82;
            store_snapshot(snapshot, smoothed);
        }

        thread::sleep(Duration::from_millis(10));
    }

    let _ = unsafe { audio_client.Stop() };
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn push_frames_to_ring(
    ring: &mut [f32; ANALYSIS_WINDOW],
    ring_pos: &mut usize,
    filled: &mut usize,
    data_ptr: *const u8,
    frames: usize,
    channels: usize,
    format: SampleFormat,
    silent: bool,
) {
    let inv_ch = 1.0 / (channels.max(1) as f32);
    for f in 0..frames {
        let mono = if silent {
            0.0_f32
        } else {
            let mut acc = 0.0_f32;
            match format {
                SampleFormat::Float32 => {
                    let base = unsafe { (data_ptr as *const f32).add(f * channels) };
                    for c in 0..channels {
                        acc += unsafe { base.add(c).read_unaligned() };
                    }
                }
                SampleFormat::Int16 => {
                    let base = unsafe { (data_ptr as *const i16).add(f * channels) };
                    for c in 0..channels {
                        acc += unsafe { base.add(c).read_unaligned() } as f32 / 32768.0;
                    }
                }
            }
            (acc * inv_ch).clamp(-1.0, 1.0)
        };
        ring[*ring_pos] = mono;
        *ring_pos = (*ring_pos + 1) % ANALYSIS_WINDOW;
        *filled = (*filled + 1).min(ANALYSIS_WINDOW);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synth_sine(freq_hz: f32, sample_rate: u32, len: usize, amp: f32) -> Vec<f32> {
        (0..len)
            .map(|i| {
                let t = i as f32 / sample_rate as f32;
                (core::f32::consts::TAU * freq_hz * t).sin() * amp
            })
            .collect()
    }

    #[test]
    fn analyze_pcm_separates_60hz_bass_4000hz_treble_and_silence() {
        let sr = 48_000u32;
        let bass_wave = synth_sine(60.0, sr, ANALYSIS_WINDOW, 0.72);
        let mut bass_avg = 0.0;
        let mut pulse = 0.0;
        let snap_bass = analyze_pcm_window(&bass_wave, sr, &mut bass_avg, &mut pulse, 0.016);
        assert!(snap_bass.live_signal, "60Hz sine must report live_signal=true");
        assert!(
            snap_bass.bass > 0.65 && snap_bass.treble < 0.08,
            "60Hz sine must produce high bass ({:.3}) and low treble ({:.3})",
            snap_bass.bass,
            snap_bass.treble
        );
        assert!(
            snap_bass.beat_pulse > 0.45,
            "Sudden 60Hz bass onset must trigger beat_pulse ({:.3})",
            snap_bass.beat_pulse
        );

        let treble_wave = synth_sine(4000.0, sr, ANALYSIS_WINDOW, 0.68);
        let mut bass_avg2 = 0.0;
        let mut pulse2 = 0.0;
        let snap_treble = analyze_pcm_window(&treble_wave, sr, &mut bass_avg2, &mut pulse2, 0.016);
        assert!(snap_treble.live_signal, "4000Hz sine must report live_signal=true");
        assert!(
            snap_treble.treble > 0.65 && snap_treble.bass < 0.08,
            "4000Hz sine must produce high treble ({:.3}) and low bass ({:.3})",
            snap_treble.treble,
            snap_treble.bass
        );

        let silence = vec![0.0_f32; ANALYSIS_WINDOW];
        let snap_silent = analyze_pcm_window(&silence, sr, &mut bass_avg2, &mut pulse2, 0.016);
        assert!(!snap_silent.live_signal, "Zero buffer must report live_signal=false");
        assert_eq!(snap_silent.bass, 0.0);
        assert_eq!(snap_silent.mid, 0.0);
        assert_eq!(snap_silent.treble, 0.0);
    }

    #[test]
    fn loopback_capture_default_stopped_and_safe_drop() {
        let mut cap = WasapiLoopbackCapture::new();
        assert!(!cap.is_running());
        assert!(!cap.snapshot().live_signal);
        cap.stop();
        assert!(!cap.is_running());
    }
}
