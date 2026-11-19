//! 系统字体族探测、缺字体安全回退链与 CJK / Emoji 码位判定（叶模块：无兄弟依赖）

use windows::core::{BOOL, PCWSTR};
use windows::Win32::Graphics::DirectWrite::{IDWriteFactory, IDWriteFontCollection};

/// 精简英文 Windows / LTSC 通用安全回退链
pub(crate) const UNIVERSAL_LATIN_FALLBACKS: &[&str] =
    &["Segoe UI", "Tahoma", "Arial", "MS Shell Dlg 2"];

/// 现代中日英同族无衬线字体（拉丁与汉字共享字重、字高与基线，彻底消除中英混排割裂感）
pub(crate) const UNIFIED_CJK_LATIN_FONTS: &[&str] = &[
    "Noto Sans SC",
    "HarmonyOS Sans SC",
    "MiSans",
    "Source Han Sans SC",
    "PingFang SC",
];

pub(crate) struct ResolvedFonts {
    pub ui_latin_family: String,
    pub ui_cjk_family: String,
    pub mono_family: String,
    pub emoji_family: String,
}

/// 解析整套系统字体栈：
/// - 若系统安装了现代同族 CJK+Latin 无衬线字体（如 Noto Sans SC / HarmonyOS Sans SC / MiSans），
///   优先令中英文 UI 共享同一字体族，保证混排字重、字高、数字风格与基线 100% 协调；
/// - 否则按 `Atkinson Hyperlegible -> Segoe UI -> Tahoma -> Arial -> MS Shell Dlg 2 -> 枚举首项` 逐级安全兜底。
pub(crate) fn resolve_system_fonts(factory: &IDWriteFactory) -> ResolvedFonts {
    let unified = resolve_optional_font(factory, UNIFIED_CJK_LATIN_FONTS);

    let (ui_latin_family, ui_cjk_family) = if let Some(family) = unified {
        (family.clone(), family)
    } else {
        let latin = resolve_font_with_safe_fallback(
            factory,
            &[
                "Atkinson Hyperlegible Next",
                "Atkinson Hyperlegible",
                "Segoe UI",
                "Tahoma",
                "Arial",
                "MS Shell Dlg 2",
            ],
            UNIVERSAL_LATIN_FALLBACKS,
            "Arial",
        );
        let cjk = resolve_font_with_safe_fallback(
            factory,
            &["Microsoft YaHei UI", "Microsoft YaHei", "SimHei"],
            UNIVERSAL_LATIN_FALLBACKS,
            &latin,
        );
        (latin, cjk)
    };

    let mono_family = resolve_font_with_safe_fallback(
        factory,
        &[
            "Atkinson Hyperlegible Mono",
            "JetBrains Mono",
            "Cascadia Mono",
            "Consolas",
            "Lucida Console",
            "Courier New",
        ],
        UNIVERSAL_LATIN_FALLBACKS,
        &ui_latin_family,
    );

    let emoji_family = resolve_optional_font(factory, &["Segoe UI Emoji"]).unwrap_or_default();

    ResolvedFonts {
        ui_latin_family,
        ui_cjk_family,
        mono_family,
        emoji_family,
    }
}

/// 按首选列表 -> 通用系统回退链 -> 枚举系统字体集合首个有效族名 -> 兜底字面量 顺次解析
pub(crate) fn resolve_font_with_safe_fallback(
    factory: &IDWriteFactory,
    preferred: &[&str],
    universal_fallbacks: &[&str],
    last_resort: &str,
) -> String {
    let mut collection: Option<IDWriteFontCollection> = None;
    let coll_ok = unsafe { factory.GetSystemFontCollection(&mut collection, false).is_ok() };
    if coll_ok {
        if let Some(coll) = collection {
            if let Some(found) = find_first_installed_in_collection(&coll, preferred) {
                return found;
            }
            if let Some(found) = find_first_installed_in_collection(&coll, universal_fallbacks) {
                return found;
            }
            if let Some(first_sys) = enumerate_first_system_font(&coll) {
                return first_sys;
            }
        }
    }
    last_resort.to_string()
}

fn resolve_optional_font(factory: &IDWriteFactory, candidates: &[&str]) -> Option<String> {
    let mut collection: Option<IDWriteFontCollection> = None;
    unsafe {
        factory
            .GetSystemFontCollection(&mut collection, false)
            .ok()?;
    }
    let coll = collection?;
    find_first_installed_in_collection(&coll, candidates)
}

pub(crate) fn find_first_installed_in_collection(
    coll: &IDWriteFontCollection,
    candidates: &[&str],
) -> Option<String> {
    for &name in candidates {
        let name_w: Vec<u16> = name.encode_utf16().chain(core::iter::once(0)).collect();
        let mut index = 0u32;
        let mut exists = BOOL(0);
        let ok = unsafe {
            coll.FindFamilyName(PCWSTR(name_w.as_ptr()), &mut index, &mut exists)
                .is_ok()
        };
        if ok && exists.as_bool() {
            return Some(name.to_string());
        }
    }
    None
}

/// 枚举系统字体集合中的首个有效非空族名（优先 `en-us`，缺失时取索引 0）
pub(crate) fn enumerate_first_system_font(coll: &IDWriteFontCollection) -> Option<String> {
    let count = unsafe { coll.GetFontFamilyCount() };
    let en_us: Vec<u16> = "en-us\0".encode_utf16().collect();

    for i in 0..count {
        let Ok(family) = (unsafe { coll.GetFontFamily(i) }) else {
            continue;
        };
        let Ok(names) = (unsafe { family.GetFamilyNames() }) else {
            continue;
        };

        let mut locale_idx = 0u32;
        let mut exists = BOOL(0);
        let idx = if unsafe {
            names
                .FindLocaleName(PCWSTR(en_us.as_ptr()), &mut locale_idx, &mut exists)
                .is_ok()
        } && exists.as_bool()
        {
            locale_idx
        } else {
            0
        };

        let Ok(len) = (unsafe { names.GetStringLength(idx) }) else {
            continue;
        };
        if len == 0 {
            continue;
        }
        let mut buf = vec![0u16; (len as usize) + 1];
        if unsafe { names.GetString(idx, &mut buf).is_ok() } {
            let trimmed = String::from_utf16_lossy(&buf[..len as usize]);
            if !trimmed.trim().is_empty() {
                return Some(trimmed);
            }
        }
    }
    None
}

#[inline]
pub(crate) fn is_cjk_code_unit(u: u16) -> bool {
    matches!(u, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}

#[inline]
pub(crate) fn is_emoji_codepoint(ch: char) -> bool {
    let u = ch as u32;
    matches!(
        u,
        0x200D
            | 0x20E3
            | 0x231A..=0x231B
            | 0x23E9..=0x23FA
            | 0x25FD..=0x25FE
            | 0x2600..=0x27BF
            | 0x2B50
            | 0x2B55
            | 0xFE0F
            | 0x1F000..=0x1FAFF
    )
}
