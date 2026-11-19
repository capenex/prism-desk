//! DirectWrite TextFormat / TextLayout / RichTextLayout 构建、文本测量与光标命中（依赖 `types` / `font_fallback`）

use super::font_fallback::{is_cjk_code_unit, is_emoji_codepoint, ResolvedFonts};
use super::types::{
    compute_rich_text_cache_key, compute_text_cache_key, FontRole, RichTextSpan, SpanColorEffect,
};
use prism_math::{LogicalPx, PhysicalPx, ScaleFactor, Size};
use std::collections::HashMap;
use windows::core::{BOOL, PCWSTR};
use windows::Win32::Graphics::DirectWrite::*;

#[inline]
fn to_descender_safe_logical(phys_sz: Size<PhysicalPx>, scale: ScaleFactor) -> Size<LogicalPx> {
    let logical = phys_sz.to_logical(scale);
    // 逻辑像素高度取整并增加 +2.0px 下伸部（descender）留白，彻底避免 g/y/p/q/_ 与中文底部笔画被 clip 切底
    Size::new(logical.width, LogicalPx(logical.height.0.ceil() + 2.0))
}

pub(crate) struct LayoutCache {
    dwrite_factory: IDWriteFactory,
    ui_latin_family: String,
    mono_family: String,
    ui_cjk_family_w: Vec<u16>,
    mono_family_w: Vec<u16>,
    emoji_family_w: Vec<u16>,
    tabular_typography: Option<IDWriteTypography>,
    format_cache: HashMap<(FontRole, u32), IDWriteTextFormat>,
    measure_cache: HashMap<u64, Size<PhysicalPx>>,
}

impl LayoutCache {
    pub(crate) fn new(dwrite_factory: IDWriteFactory, fonts: &ResolvedFonts) -> Self {
        let ui_cjk_family_w = fonts
            .ui_cjk_family
            .encode_utf16()
            .chain(core::iter::once(0))
            .collect();
        let mono_family_w = fonts
            .mono_family
            .encode_utf16()
            .chain(core::iter::once(0))
            .collect();
        let emoji_family_w = if fonts.emoji_family.is_empty() {
            Vec::new()
        } else {
            fonts
                .emoji_family
                .encode_utf16()
                .chain(core::iter::once(0))
                .collect()
        };
        let tabular_typography = unsafe {
            dwrite_factory.CreateTypography().ok().and_then(|typo| {
                let feat = DWRITE_FONT_FEATURE {
                    nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
                    parameter: 1,
                };
                typo.AddFontFeature(feat).ok().map(|()| typo)
            })
        };

        Self {
            dwrite_factory,
            ui_latin_family: fonts.ui_latin_family.clone(),
            mono_family: fonts.mono_family.clone(),
            ui_cjk_family_w,
            mono_family_w,
            emoji_family_w,
            tabular_typography,
            format_cache: HashMap::with_capacity(32),
            measure_cache: HashMap::with_capacity(2048),
        }
    }

    pub(crate) fn measure_text(
        &mut self,
        text: &str,
        role: FontRole,
        logical_font_size: LogicalPx,
        scale: ScaleFactor,
        max_logical_width: Option<LogicalPx>,
    ) -> Size<LogicalPx> {
        if text.is_empty() {
            return Size::new(
                LogicalPx(0.0),
                LogicalPx((logical_font_size.0 * 1.35).ceil() + 2.0),
            );
        }

        let phys_font_tenths = ((logical_font_size.0 * scale.0 * 10.0).round() as u32).max(60);
        let max_phys_w = max_logical_width
            .map(|w| (w.0 * scale.0).round().max(1.0))
            .unwrap_or(8192.0);
        let key = compute_text_cache_key(text, role, phys_font_tenths, max_phys_w as u32, false);

        if let Some(&phys_sz) = self.measure_cache.get(&key) {
            return to_descender_safe_logical(phys_sz, scale);
        }

        let Ok(layout) = self.build_layout(text, role, phys_font_tenths, max_phys_w, false) else {
            return Size::new(
                LogicalPx(text.chars().count() as f32 * logical_font_size.0 * 0.55),
                LogicalPx((logical_font_size.0 * 1.4).ceil() + 2.0),
            );
        };

        self.measure_layout_and_cache(key, &layout, logical_font_size, scale)
    }

    pub(crate) fn measure_rich_text(
        &mut self,
        spans: &[RichTextSpan],
        base_role: FontRole,
        logical_font_size: LogicalPx,
        scale: ScaleFactor,
        max_logical_width: Option<LogicalPx>,
    ) -> Size<LogicalPx> {
        let total_chars: usize = spans.iter().map(|s| s.text.chars().count()).sum();
        if total_chars == 0 {
            return Size::new(
                LogicalPx(0.0),
                LogicalPx((logical_font_size.0 * 1.35).ceil() + 2.0),
            );
        }

        let phys_font_tenths = ((logical_font_size.0 * scale.0 * 10.0).round() as u32).max(60);
        let max_phys_w = max_logical_width
            .map(|w| (w.0 * scale.0).round().max(1.0))
            .unwrap_or(8192.0);
        let key = compute_rich_text_cache_key(
            spans,
            base_role,
            phys_font_tenths,
            max_phys_w as u32,
            false,
        );

        if let Some(&phys_sz) = self.measure_cache.get(&key) {
            return to_descender_safe_logical(phys_sz, scale);
        }

        let Ok(layout) =
            self.build_rich_layout(spans, base_role, phys_font_tenths, max_phys_w, false)
        else {
            return Size::new(
                LogicalPx(total_chars as f32 * logical_font_size.0 * 0.55),
                LogicalPx((logical_font_size.0 * 1.4).ceil() + 2.0),
            );
        };

        self.measure_layout_and_cache(key, &layout, logical_font_size, scale)
    }

    fn measure_layout_and_cache(
        &mut self,
        key: u64,
        layout: &IDWriteTextLayout,
        logical_font_size: LogicalPx,
        scale: ScaleFactor,
    ) -> Size<LogicalPx> {
        let mut metrics = DWRITE_TEXT_METRICS::default();
        if unsafe { layout.GetMetrics(&mut metrics).is_ok() } {
            let sz = Size::new(
                PhysicalPx(metrics.widthIncludingTrailingWhitespace.ceil() + 2.0),
                PhysicalPx(metrics.height.ceil()),
            );
            if self.measure_cache.len() > 8192 {
                self.measure_cache.clear();
            }
            self.measure_cache.insert(key, sz);
            to_descender_safe_logical(sz, scale)
        } else {
            Size::new(
                LogicalPx(0.0),
                LogicalPx((logical_font_size.0 * 1.4).ceil() + 2.0),
            )
        }
    }

    pub(crate) fn caret_x_at_char(
        &mut self,
        text: &str,
        char_index: usize,
        role: FontRole,
        logical_font_size: LogicalPx,
        scale: ScaleFactor,
    ) -> LogicalPx {
        if text.is_empty() || char_index == 0 {
            return LogicalPx(0.0);
        }
        let phys_font_tenths = ((logical_font_size.0 * scale.0 * 10.0).round() as u32).max(60);
        let Ok(layout) = self.build_layout(text, role, phys_font_tenths, 16384.0, false) else {
            return LogicalPx(0.0);
        };

        let utf16_pos: u32 = text
            .chars()
            .take(char_index)
            .map(|c| c.len_utf16() as u32)
            .sum();

        let mut px = 0.0f32;
        let mut py = 0.0f32;
        let mut hit = DWRITE_HIT_TEST_METRICS::default();
        if unsafe {
            layout
                .HitTestTextPosition(utf16_pos, false, &mut px, &mut py, &mut hit)
                .is_ok()
        } {
            PhysicalPx(px).to_logical(scale)
        } else {
            LogicalPx(0.0)
        }
    }

    pub(crate) fn char_index_at_x(
        &mut self,
        text: &str,
        local_x: LogicalPx,
        role: FontRole,
        logical_font_size: LogicalPx,
        scale: ScaleFactor,
    ) -> usize {
        if text.is_empty() || local_x.0 <= 0.0 {
            return 0;
        }
        let phys_font_tenths = ((logical_font_size.0 * scale.0 * 10.0).round() as u32).max(60);
        let Ok(layout) = self.build_layout(text, role, phys_font_tenths, 16384.0, false) else {
            return text.chars().count();
        };

        let phys_x = local_x.0 * scale.0;
        let mut is_trailing = BOOL(0);
        let mut is_inside = BOOL(0);
        let mut hit = DWRITE_HIT_TEST_METRICS::default();
        if unsafe {
            layout
                .HitTestPoint(phys_x, 2.0, &mut is_trailing, &mut is_inside, &mut hit)
                .is_ok()
        } {
            let target_u16 = hit.textPosition + if is_trailing.as_bool() { hit.length } else { 0 };
            let mut acc_u16 = 0u32;
            for (char_idx, ch) in text.chars().enumerate() {
                if acc_u16 >= target_u16 {
                    return char_idx;
                }
                acc_u16 += ch.len_utf16() as u32;
            }
        }
        text.chars().count()
    }

    pub(crate) fn build_layout(
        &mut self,
        text: &str,
        role: FontRole,
        phys_font_tenths: u32,
        max_phys_w: f32,
        ellipsis: bool,
    ) -> Result<IDWriteTextLayout, String> {
        let fmt = self.get_or_create_format(role, phys_font_tenths)?;
        let utf16: Vec<u16> = text.encode_utf16().collect();

        let layout = unsafe {
            self.dwrite_factory
                .CreateTextLayout(&utf16, &fmt, max_phys_w, 4096.0)
                .map_err(|e| format!("CreateTextLayout failed: {e}"))?
        };

        self.configure_wrapping_and_trimming(&layout, &fmt, max_phys_w, ellipsis);
        self.apply_cjk_and_emoji_ranges(&layout, text, &utf16);
        if role != FontRole::Mono && !utf16.is_empty() {
            if let Some(typo) = &self.tabular_typography {
                let full_range = DWRITE_TEXT_RANGE {
                    startPosition: 0,
                    length: utf16.len() as u32,
                };
                unsafe {
                    let _ = layout.SetTypography(typo, full_range);
                }
            }
        }
        Ok(layout)
    }

    pub(crate) fn build_rich_layout(
        &mut self,
        spans: &[RichTextSpan],
        base_role: FontRole,
        phys_font_tenths: u32,
        max_phys_w: f32,
        ellipsis: bool,
    ) -> Result<IDWriteTextLayout, String> {
        let fmt = self.get_or_create_format(base_role, phys_font_tenths)?;

        let total_bytes: usize = spans.iter().map(|s| s.text.len()).sum();
        let mut full_text = String::with_capacity(total_bytes);
        for span in spans {
            full_text.push_str(&span.text);
        }
        let utf16: Vec<u16> = full_text.encode_utf16().collect();

        let layout = unsafe {
            self.dwrite_factory
                .CreateTextLayout(&utf16, &fmt, max_phys_w, 4096.0)
                .map_err(|e| format!("CreateTextLayout(rich) failed: {e}"))?
        };

        self.configure_wrapping_and_trimming(&layout, &fmt, max_phys_w, ellipsis);

        let mut utf16_pos = 0u32;
        unsafe {
            for span in spans {
                let len_u16 = span.text.encode_utf16().count() as u32;
                if len_u16 == 0 {
                    continue;
                }
                let range = DWRITE_TEXT_RANGE {
                    startPosition: utf16_pos,
                    length: len_u16,
                };
                if span.style.bold {
                    let _ = layout.SetFontWeight(DWRITE_FONT_WEIGHT_BOLD, range);
                }
                if span.style.italic {
                    let _ = layout.SetFontStyle(DWRITE_FONT_STYLE_ITALIC, range);
                }
                if span.style.mono {
                    let _ = layout.SetFontFamilyName(PCWSTR(self.mono_family_w.as_ptr()), range);
                }
                if let Some(color) = span.style.color {
                    let effect = SpanColorEffect::into_unknown(color);
                    let _ = layout.SetDrawingEffect(&effect, range);
                }
                utf16_pos = utf16_pos.saturating_add(len_u16);
            }
        }

        // 在 span 字体族之后覆盖 CJK 与 Emoji 子区间，保持清晰中文字体与彩色 Emoji 管线不受破坏
        self.apply_cjk_and_emoji_ranges(&layout, &full_text, &utf16);
        Ok(layout)
    }

    fn get_or_create_format(
        &mut self,
        role: FontRole,
        phys_font_tenths: u32,
    ) -> Result<IDWriteTextFormat, String> {
        if let Some(fmt) = self.format_cache.get(&(role, phys_font_tenths)) {
            return Ok(fmt.clone());
        }

        let family = match role {
            FontRole::UiRegular | FontRole::UiMedium | FontRole::UiSemibold | FontRole::UiBold => {
                &self.ui_latin_family
            }
            FontRole::Mono => &self.mono_family,
        };
        let weight = match role {
            FontRole::UiMedium => DWRITE_FONT_WEIGHT_MEDIUM,
            FontRole::UiSemibold => DWRITE_FONT_WEIGHT_SEMI_BOLD,
            FontRole::UiBold => DWRITE_FONT_WEIGHT_BOLD,
            FontRole::UiRegular | FontRole::Mono => DWRITE_FONT_WEIGHT_REGULAR,
        };

        let family_w: Vec<u16> = family.encode_utf16().chain(core::iter::once(0)).collect();
        let locale_w: Vec<u16> = "zh-CN\0".encode_utf16().collect();
        let size_px = (phys_font_tenths as f32) / 10.0;

        let fmt = unsafe {
            self.dwrite_factory
                .CreateTextFormat(
                    PCWSTR(family_w.as_ptr()),
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size_px,
                    PCWSTR(locale_w.as_ptr()),
                )
                .map_err(|e| format!("CreateTextFormat failed: {e}"))?
        };

        self.format_cache.insert((role, phys_font_tenths), fmt.clone());
        Ok(fmt)
    }

    fn configure_wrapping_and_trimming(
        &self,
        layout: &IDWriteTextLayout,
        fmt: &IDWriteTextFormat,
        max_phys_w: f32,
        ellipsis: bool,
    ) {
        unsafe {
            if ellipsis || max_phys_w >= 8000.0 {
                let _ = layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            } else {
                let _ = layout.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
            }

            if ellipsis {
                if let Ok(sign) = self.dwrite_factory.CreateEllipsisTrimmingSign(fmt) {
                    let trim = DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        delimiter: 0,
                        delimiterCount: 0,
                    };
                    let _ = layout.SetTrimming(&trim, &sign);
                }
            }
        }
    }

    fn apply_cjk_and_emoji_ranges(&self, layout: &IDWriteTextLayout, text: &str, utf16: &[u16]) {
        unsafe {
            let mut idx = 0usize;
            while idx < utf16.len() {
                if is_cjk_code_unit(utf16[idx]) {
                    let start = idx;
                    while idx < utf16.len() && is_cjk_code_unit(utf16[idx]) {
                        idx += 1;
                    }
                    let range = DWRITE_TEXT_RANGE {
                        startPosition: start as u32,
                        length: (idx - start) as u32,
                    };
                    let _ = layout.SetFontFamilyName(PCWSTR(self.ui_cjk_family_w.as_ptr()), range);
                } else {
                    idx += 1;
                }
            }

            if !self.emoji_family_w.is_empty() {
                let mut u16_pos = 0u32;
                let mut span_start: Option<u32> = None;
                let mut has_text_vs15 = false;

                for ch in text.chars() {
                    let len_u16 = ch.len_utf16() as u32;
                    if ch == '\u{FE0E}' {
                        has_text_vs15 = true;
                    }
                    if is_emoji_codepoint(ch) {
                        if span_start.is_none() {
                            span_start = Some(u16_pos);
                            has_text_vs15 = false;
                        }
                    } else if let Some(start) = span_start.take() {
                        if !has_text_vs15 && u16_pos > start {
                            let range = DWRITE_TEXT_RANGE {
                                startPosition: start,
                                length: u16_pos - start,
                            };
                            let _ = layout
                                .SetFontFamilyName(PCWSTR(self.emoji_family_w.as_ptr()), range);
                        }
                        has_text_vs15 = false;
                    }
                    u16_pos += len_u16;
                }

                if let Some(start) = span_start {
                    if !has_text_vs15 && u16_pos > start {
                        let range = DWRITE_TEXT_RANGE {
                            startPosition: start,
                            length: u16_pos - start,
                        };
                        let _ =
                            layout.SetFontFamilyName(PCWSTR(self.emoji_family_w.as_ptr()), range);
                    }
                }
            }
        }
    }
}
