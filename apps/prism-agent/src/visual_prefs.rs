//! 轻量零依赖本地视觉调参持久化（读写 `%USERPROFILE%\.prism-desk\visual_tuning.ini`）

use prism_kit::theme::{GlassTier, LiuliPalette, StylePreset, VisualTuning};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SavedVisualPrefs {
    pub preset: Option<StylePreset>,
    pub blur_override: Option<f32>,
    pub tuning: VisualTuning,
}

pub fn default_visual_prefs_path() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE")?;
    if home.is_empty() {
        return None;
    }
    Some(PathBuf::from(home).join(".prism-desk").join("visual_tuning.ini"))
}

pub fn serialize_visual_prefs(
    preset: StylePreset,
    blur_override: Option<f32>,
    tuning: VisualTuning,
) -> String {
    let t = tuning.clamped();
    let tier_str = match preset {
        StylePreset::Liuli { tier, .. } => tier.slug(),
        _ => "",
    };
    let blur_line = match blur_override {
        Some(px) if px.is_finite() => format!("blur_px={px:.1}\n"),
        _ => String::new(),
    };
    format!(
        "# Prism-Desk Visual Tuning Preferences\npreset={}\ntier={}\n{}contrast={:.3}\nsaturation={:.3}\npanel_opacity={:.3}\ntext_contrast={:.3}\nedge_refraction={:.3}\n",
        preset.slug(),
        tier_str,
        blur_line,
        t.contrast,
        t.saturation,
        t.panel_opacity,
        t.text_contrast,
        t.edge_refraction,
    )
}

pub fn parse_visual_prefs(raw: &str) -> SavedVisualPrefs {
    let mut prefs = SavedVisualPrefs::default();
    let mut parsed_preset: Option<StylePreset> = None;
    let mut parsed_tier: Option<GlassTier> = None;

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        match key {
            "preset" => parsed_preset = StylePreset::from_cli_name(val),
            "tier" if !val.is_empty() => parsed_tier = GlassTier::from_cli_name(val),
            "blur_px" => {
                if let Ok(px) = val.parse::<f32>() {
                    if px.is_finite() {
                        prefs.blur_override = Some(px);
                    }
                }
            }
            "contrast" => parse_f32_into(val, &mut prefs.tuning.contrast),
            "saturation" => parse_f32_into(val, &mut prefs.tuning.saturation),
            "panel_opacity" => parse_f32_into(val, &mut prefs.tuning.panel_opacity),
            "text_contrast" => parse_f32_into(val, &mut prefs.tuning.text_contrast),
            "edge_refraction" => parse_f32_into(val, &mut prefs.tuning.edge_refraction),
            _ => {}
        }
    }

    prefs.preset = match (parsed_preset, parsed_tier) {
        (Some(StylePreset::Liuli { palette, .. }), Some(tier)) => {
            Some(StylePreset::Liuli { palette, tier })
        }
        (Some(other), _) => Some(other),
        (None, Some(tier)) => Some(StylePreset::Liuli {
            palette: LiuliPalette::TwilightInk,
            tier,
        }),
        (None, None) => None,
    };
    prefs.tuning = prefs.tuning.clamped();
    prefs
}

pub fn load_visual_prefs_from(path: &Path) -> Option<SavedVisualPrefs> {
    let raw = fs::read_to_string(path).ok()?;
    Some(parse_visual_prefs(&raw))
}

pub fn save_visual_prefs_to(
    path: &Path,
    preset: StylePreset,
    blur_override: Option<f32>,
    tuning: VisualTuning,
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("create prefs dir failed: {e}"))?;
        }
    }
    let body = serialize_visual_prefs(preset, blur_override, tuning);
    fs::write(path, body).map_err(|e| format!("write visual_tuning.ini failed: {e}"))
}

#[inline]
fn parse_f32_into(val: &str, out: &mut f32) {
    if let Ok(v) = val.parse::<f32>() {
        if v.is_finite() {
            *out = v;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visual_prefs_roundtrip_and_malformed_lines_fallback() {
        let preset = StylePreset::Liuli {
            palette: LiuliPalette::IceSky,
            tier: GlassTier::Airy,
        };
        let tuning = VisualTuning {
            contrast: 1.32,
            saturation: 1.44,
            panel_opacity: 0.88,
            text_contrast: 1.25,
            edge_refraction: 1.50,
        };
        let tmp = std::env::temp_dir().join("prism_desk_v092_visual_prefs_test.ini");
        let _ = fs::remove_file(&tmp);

        save_visual_prefs_to(&tmp, preset, Some(16.0), tuning).expect("save ini");
        let loaded = load_visual_prefs_from(&tmp).expect("load ini");
        let _ = fs::remove_file(&tmp);

        assert_eq!(loaded.preset, Some(preset));
        assert_eq!(loaded.blur_override, Some(16.0));
        assert!((loaded.tuning.contrast - 1.32).abs() < 1e-3);
        assert!((loaded.tuning.saturation - 1.44).abs() < 1e-3);
        assert!((loaded.tuning.panel_opacity - 0.88).abs() < 1e-3);
        assert!((loaded.tuning.text_contrast - 1.25).abs() < 1e-3);
        assert!((loaded.tuning.edge_refraction - 1.50).abs() < 1e-3);

        let noisy = "# comment\nbad_line\ncontrast=99.0\nsaturation=not_a_num\npreset=kyoto-paper\n";
        let parsed = parse_visual_prefs(noisy);
        assert_eq!(parsed.preset, Some(StylePreset::KyotoPaper));
        assert_eq!(parsed.tuning.contrast, 1.60);
        assert_eq!(parsed.tuning.saturation, VisualTuning::default().saturation);
        if let Some(p) = default_visual_prefs_path() {
            assert!(p.ends_with("visual_tuning.ini"));
        }

        // 验证全部 4 套液态光追预设（liquid-aurora / liquid-daylight / liquid-slate / liquid-gallery）完整 INI 持久化往返
        let liquids = StylePreset::all_liquid_presets();
        assert_eq!(liquids.len(), 4);
        for liquid in liquids {
            let text = serialize_visual_prefs(liquid, Some(20.0), tuning);
            assert!(text.contains(&format!("preset={}", liquid.slug())));
            let back = parse_visual_prefs(&text);
            assert_eq!(back.preset, Some(liquid));
            assert_eq!(back.blur_override, Some(20.0));
        }
    }
}
