//! `style_showcase` 命令行参数解析（支持离屏静帧 PNG 与多段 60fps MP4 录制）

use crate::ShowcaseMode;
use prism_kit::AuroraMood;
use std::path::PathBuf;

pub struct CliOpts {
    pub headless_png: Option<PathBuf>,
    pub verify_fix_dir: Option<PathBuf>,
    pub record_mp4: Option<PathBuf>,
    pub record_aurora_30s_mp4: Option<PathBuf>,
    pub record_xuan_ferro_mp4: Option<PathBuf>,
    pub record_widgets_mp4: Option<PathBuf>,
    pub mode: ShowcaseMode,
    pub mood: AuroraMood,
    pub kp: Option<f32>,
    pub scale: f32,
}

impl CliOpts {
    pub fn has_batch_job(&self) -> bool {
        self.headless_png.is_some()
            || self.verify_fix_dir.is_some()
            || self.record_mp4.is_some()
            || self.record_aurora_30s_mp4.is_some()
            || self.record_xuan_ferro_mp4.is_some()
            || self.record_widgets_mp4.is_some()
    }
}

pub fn parse_cli() -> CliOpts {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut opts = CliOpts {
        headless_png: None,
        verify_fix_dir: None,
        record_mp4: None,
        record_aurora_30s_mp4: None,
        record_xuan_ferro_mp4: None,
        record_widgets_mp4: None,
        mode: ShowcaseMode::Aurora,
        mood: AuroraMood::MidnightAurora,
        kp: None,
        scale: 1.5,
    };
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--headless-png" if i + 1 < args.len() => {
                opts.headless_png = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--verify-fix-dir" if i + 1 < args.len() => {
                opts.verify_fix_dir = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--record-mp4" | "--record-aurora-phase1" if i + 1 < args.len() => {
                opts.record_mp4 = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--record-aurora-phase2" | "--record-aurora-30s" if i + 1 < args.len() => {
                opts.record_aurora_30s_mp4 = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--record-xuan-ferro-mp4" if i + 1 < args.len() => {
                opts.record_xuan_ferro_mp4 = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--record-widgets-mp4" if i + 1 < args.len() => {
                opts.record_widgets_mp4 = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--mode" if i + 1 < args.len() => {
                opts.mode = match args[i + 1].to_ascii_lowercase().as_str() {
                    "bento" => ShowcaseMode::Bento,
                    "xuan" => ShowcaseMode::Xuan,
                    "ferro" => ShowcaseMode::Ferro,
                    _ => ShowcaseMode::Aurora,
                };
                i += 2;
            }
            "--mood" if i + 1 < args.len() => {
                if let Ok(v) = args[i + 1].parse::<u8>() {
                    opts.mood = AuroraMood::from_id(v);
                }
                i += 2;
            }
            "--kp" if i + 1 < args.len() => {
                if let Ok(v) = args[i + 1].parse::<f32>() {
                    if v.is_finite() {
                        opts.kp = Some(if v > 1.0 {
                            ((v - 2.0) / 7.0).clamp(0.0, 1.0)
                        } else {
                            v.clamp(0.0, 1.0)
                        });
                    }
                }
                i += 2;
            }
            "--scale" if i + 1 < args.len() => {
                if let Ok(v) = args[i + 1].parse::<f32>() {
                    if v.is_finite() {
                        opts.scale = v.clamp(1.0, 4.0);
                    }
                }
                i += 2;
            }
            _ => i += 1,
        }
    }
    opts
}

pub fn exit_on_err(label: &str, res: Result<(), String>) {
    if let Err(err) = res {
        eprintln!("{label} failed: {err}");
        std::process::exit(1);
    }
}
