//! DirectWrite 字形测量、中日英回退链优先解析、光标精确命中与离屏 Direct2D 灰阶光栅化管线

use crate::atlas::{AtlasEntry, GlyphTextureAtlas, ATLAS_SIZE};
use prism_math::{LogicalPx, PhysicalPx, ScaleFactor, Size};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use windows::core::{BOOL, PCWSTR};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, ID2D1SolidColorBrush,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT,
    D2D1_RENDER_TARGET_USAGE_NONE, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::Direct3D11::ID3D11DeviceContext;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
};
use windows_numerics::Vector2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontRole {
    UiRegular,
    UiSemibold,
    Mono,
}

struct OffscreenDib {
    hdc: HDC,
    hbmp: HBITMAP,
    old_obj: HGDIOBJ,
    bits: *mut u8,
    width: u32,
    height: u32,
}

impl Drop for OffscreenDib {
    fn drop(&mut self) {
        unsafe {
            if !self.hdc.is_invalid() {
                if !self.old_obj.is_invalid() {
                    let _ = SelectObject(self.hdc, self.old_obj);
                }
                if !self.hbmp.is_invalid() {
                    let _ = DeleteObject(self.hbmp.into());
                }
                let _ = DeleteDC(self.hdc);
            }
        }
    }
}

impl OffscreenDib {
    fn create(width: u32, height: u32) -> Result<Self, String> {
        let width = width.max(64);
        let height = height.max(64);
        unsafe {
            let hdc = CreateCompatibleDC(None);
            if hdc.is_invalid() {
                return Err("CreateCompatibleDC failed".to_string());
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: core::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width as i32,
                    biHeight: -(height as i32), // Top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut core::ffi::c_void = core::ptr::null_mut();
            let hbmp = CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
                .map_err(|e| format!("CreateDIBSection failed: {e}"))?;
            if hbmp.is_invalid() || bits.is_null() {
                let _ = DeleteDC(hdc);
                return Err("CreateDIBSection returned null".to_string());
            }
            let old_obj = SelectObject(hdc, hbmp.into());
            Ok(Self {
                hdc,
                hbmp,
                old_obj,
                bits: bits as *mut u8,
                width,
                height,
            })
        }
    }
}

pub struct DirectWriteTextEngine {
    dwrite_factory: IDWriteFactory,
    _d2d_factory: ID2D1Factory,
    dc_target: ID2D1DCRenderTarget,
    white_brush: ID2D1SolidColorBrush,
    dib: OffscreenDib,
    scratch_rgba: Vec<u8>,

    pub ui_latin_family: String,
    pub ui_cjk_family: String,
    pub mono_family: String,
    ui_cjk_family_w: Vec<u16>,

    format_cache: HashMap<(FontRole, u32), IDWriteTextFormat>,
    measure_cache: HashMap<u64, Size<PhysicalPx>>,
}

impl DirectWriteTextEngine {
    pub fn new() -> Result<Self, String> {
        let dwrite_factory: IDWriteFactory = unsafe {
            DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
                .map_err(|e| format!("DWriteCreateFactory failed: {e}"))?
        };

        let d2d_factory: ID2D1Factory = unsafe {
            D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
                .map_err(|e| format!("D2D1CreateFactory failed: {e}"))?
        };

        let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            minLevel: Default::default(),
        };

        let dc_target = unsafe {
            d2d_factory
                .CreateDCRenderTarget(&rt_props)
                .map_err(|e| format!("CreateDCRenderTarget failed: {e}"))?
        };

        let white = D2D1_COLOR_F {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        };
        let white_brush = unsafe {
            dc_target
                .CreateSolidColorBrush(&white, None)
                .map_err(|e| format!("CreateSolidColorBrush failed: {e}"))?
        };

        let dib = OffscreenDib::create(1024, 192)?;

        // 严格遵循 ui-aesthetic-baseline 解析最佳已安装字体栈
        let ui_latin_family = resolve_first_installed_font(
            &dwrite_factory,
            &[
                "Atkinson Hyperlegible Next",
                "Atkinson Hyperlegible",
                "Segoe UI",
                "Arial",
            ],
            "Segoe UI",
        );
        let ui_cjk_family = resolve_first_installed_font(
            &dwrite_factory,
            &[
                "Noto Sans SC",
                "HarmonyOS Sans SC",
                "MiSans",
                "Source Han Sans SC",
                "PingFang SC",
                "Microsoft YaHei UI",
            ],
            "Microsoft YaHei UI",
        );
        let mono_family = resolve_first_installed_font(
            &dwrite_factory,
            &[
                "Atkinson Hyperlegible Mono",
                "JetBrains Mono",
                "Cascadia Mono",
                "Consolas",
            ],
            "Consolas",
        );

        let ui_cjk_family_w = ui_cjk_family
            .encode_utf16()
            .chain(core::iter::once(0))
            .collect();

        Ok(Self {
            dwrite_factory,
            _d2d_factory: d2d_factory,
            dc_target,
            white_brush,
            dib,
            scratch_rgba: Vec::with_capacity(64 * 1024),
            ui_latin_family,
            ui_cjk_family,
            mono_family,
            ui_cjk_family_w,
            format_cache: HashMap::with_capacity(32),
            measure_cache: HashMap::with_capacity(2048),
        })
    }

    pub fn resolved_font_summary(&self) -> String {
        format!(
            "{} + {} / {}",
            self.ui_latin_family, self.ui_cjk_family, self.mono_family
        )
    }

    /// 测量纯文本在逻辑坐标系下的尺寸（内部基于当前物理 DPI 精确排版后转回逻辑尺寸）
    pub fn measure_text(
        &mut self,
        text: &str,
        role: FontRole,
        logical_font_size: LogicalPx,
        scale: ScaleFactor,
        max_logical_width: Option<LogicalPx>,
    ) -> Size<LogicalPx> {
        if text.is_empty() {
            return Size::new(LogicalPx(0.0), LogicalPx((logical_font_size.0 * 1.35).ceil()));
        }

        let phys_font_tenths = ((logical_font_size.0 * scale.0 * 10.0).round() as u32).max(60);
        let max_phys_w = max_logical_width
            .map(|w| (w.0 * scale.0).round().max(1.0))
            .unwrap_or(8192.0);
        let key = compute_text_cache_key(text, role, phys_font_tenths, max_phys_w as u32, false);

        if let Some(&phys_sz) = self.measure_cache.get(&key) {
            return phys_sz.to_logical(scale);
        }

        let Ok(layout) = self.build_layout(text, role, phys_font_tenths, max_phys_w, false) else {
            return Size::new(
                LogicalPx(text.chars().count() as f32 * logical_font_size.0 * 0.55),
                LogicalPx(logical_font_size.0 * 1.4),
            );
        };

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
            sz.to_logical(scale)
        } else {
            Size::new(LogicalPx(0.0), LogicalPx(logical_font_size.0 * 1.4))
        }
    }

    /// 计算单行文本中指定字符索引处的精确逻辑光标 X 偏移（供 TextInput 光标与 IME 候选框定位）
    pub fn caret_x_at_char(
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

    /// 点击位置反查单行文本中的字符索引（支持中英文混排半字对齐）
    pub fn char_index_at_x(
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

    /// 光栅化或命中缓存，返回该文本块在动态图集中的 AtlasEntry
    pub fn rasterize_or_get(
        &mut self,
        d3d_context: &ID3D11DeviceContext,
        atlas: &mut GlyphTextureAtlas,
        frame_id: u64,
        text: &str,
        role: FontRole,
        logical_font_size: LogicalPx,
        scale: ScaleFactor,
        max_logical_width: Option<LogicalPx>,
        ellipsis: bool,
    ) -> Option<AtlasEntry> {
        if text.is_empty() {
            return None;
        }

        let phys_font_tenths = ((logical_font_size.0 * scale.0 * 10.0).round() as u32).max(60);
        let max_phys_w = max_logical_width
            .map(|w| (w.0 * scale.0).round().max(4.0))
            .unwrap_or((ATLAS_SIZE - 16) as f32)
            .min((ATLAS_SIZE - 16) as f32);

        let key = compute_text_cache_key(text, role, phys_font_tenths, max_phys_w as u32, ellipsis);
        if let Some(hit) = atlas.get(key, frame_id) {
            return Some(hit);
        }

        let layout = self
            .build_layout(text, role, phys_font_tenths, max_phys_w, ellipsis)
            .ok()?;

        let mut metrics = DWRITE_TEXT_METRICS::default();
        unsafe {
            layout.GetMetrics(&mut metrics).ok()?;
        }

        let bmp_w = ((metrics.widthIncludingTrailingWhitespace.ceil() as u32) + 3)
            .min(max_phys_w.ceil() as u32 + 3)
            .min(ATLAS_SIZE - 12);
        let bmp_h = ((metrics.height.ceil() as u32) + 2).min(512);
        if bmp_w == 0 || bmp_h == 0 {
            return None;
        }

        self.ensure_dib_size(bmp_w, bmp_h).ok()?;

        let bind_rc = RECT {
            left: 0,
            top: 0,
            right: bmp_w as i32,
            bottom: bmp_h as i32,
        };
        let clear_zero = D2D1_COLOR_F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        };

        unsafe {
            self.dc_target.BindDC(self.dib.hdc, &bind_rc).ok()?;
            self.dc_target.BeginDraw();
            self.dc_target
                .SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            self.dc_target.Clear(Some(&clear_zero));
            self.dc_target.DrawTextLayout(
                Vector2 { X: 1.0, Y: 1.0 },
                &layout,
                &self.white_brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
            let _ = self.dc_target.EndDraw(None, None);
        }

        // 从 DIBSection 提取灰阶覆盖率 Alpha 到紧凑 RGBA8 缓冲
        let pixel_count = (bmp_w * bmp_h) as usize;
        self.scratch_rgba.resize(pixel_count * 4, 0);
        let src_stride = (self.dib.width * 4) as usize;
        unsafe {
            for y in 0..(bmp_h as usize) {
                let src_row = self.dib.bits.add(y * src_stride);
                let dst_row = &mut self.scratch_rgba[y * (bmp_w as usize) * 4..(y + 1) * (bmp_w as usize) * 4];
                for x in 0..(bmp_w as usize) {
                    // BGRA 预乘白字在黑透底上的 G / A 通道即精准灰阶覆盖率
                    let b = *src_row.add(x * 4);
                    let g = *src_row.add(x * 4 + 1);
                    let r = *src_row.add(x * 4 + 2);
                    let a = *src_row.add(x * 4 + 3);
                    let cov = a.max(g).max(r).max(b);
                    dst_row[x * 4] = 255;
                    dst_row[x * 4 + 1] = 255;
                    dst_row[x * 4 + 2] = 255;
                    dst_row[x * 4 + 3] = cov;
                }
            }
        }

        atlas.insert_rgba8(
            d3d_context,
            key,
            bmp_w,
            bmp_h,
            &self.scratch_rgba,
            false,
            frame_id,
        )
    }

    fn ensure_dib_size(&mut self, req_w: u32, req_h: u32) -> Result<(), String> {
        if req_w <= self.dib.width && req_h <= self.dib.height {
            return Ok(());
        }
        let nw = req_w.next_power_of_two().max(self.dib.width).min(2048);
        let nh = req_h.next_power_of_two().max(self.dib.height).min(1024);
        self.dib = OffscreenDib::create(nw, nh)?;
        Ok(())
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
            FontRole::UiRegular | FontRole::UiSemibold => &self.ui_latin_family,
            FontRole::Mono => &self.mono_family,
        };
        let weight = match role {
            FontRole::UiSemibold => DWRITE_FONT_WEIGHT_SEMI_BOLD,
            _ => DWRITE_FONT_WEIGHT_REGULAR,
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

    fn build_layout(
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

        unsafe {
            if ellipsis || max_phys_w >= 8000.0 {
                let _ = layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            } else {
                let _ = layout.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
            }

            if ellipsis {
                if let Ok(sign) = self.dwrite_factory.CreateEllipsisTrimmingSign(&fmt) {
                    let trim = DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        delimiter: 0,
                        delimiterCount: 0,
                    };
                    let _ = layout.SetTrimming(&trim, &sign);
                }
            }

            // 针对中文/CJK 字符区间显式指定 Noto Sans SC / HarmonyOS Sans SC / MiSans，拒绝落回生硬 SimSun/YaHei！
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
        }

        Ok(layout)
    }
}

#[inline]
fn is_cjk_code_unit(u: u16) -> bool {
    matches!(u, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}

fn resolve_first_installed_font(
    factory: &IDWriteFactory,
    candidates: &[&str],
    fallback: &str,
) -> String {
    unsafe {
        let mut collection: Option<IDWriteFontCollection> = None;
        if factory
            .GetSystemFontCollection(&mut collection, false)
            .is_ok()
        {
            if let Some(coll) = collection {
                for &name in candidates {
                    let name_w: Vec<u16> = name.encode_utf16().chain(core::iter::once(0)).collect();
                    let mut index = 0u32;
                    let mut exists = BOOL(0);
                    if coll
                        .FindFamilyName(PCWSTR(name_w.as_ptr()), &mut index, &mut exists)
                        .is_ok()
                        && exists.as_bool()
                    {
                        return name.to_string();
                    }
                }
            }
        }
    }
    fallback.to_string()
}

fn compute_text_cache_key(
    text: &str,
    role: FontRole,
    phys_font_tenths: u32,
    max_w: u32,
    ellipsis: bool,
) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    role.hash(&mut hasher);
    phys_font_tenths.hash(&mut hasher);
    max_w.hash(&mut hasher);
    ellipsis.hash(&mut hasher);
    hasher.finish()
}
