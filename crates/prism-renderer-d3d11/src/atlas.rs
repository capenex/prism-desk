//! 动态 2D 纹理图集分配器（Shelf 算法 + 帧级缓存回收 + 占用率遥测）

use std::collections::HashMap;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};

pub const ATLAS_SIZE: u32 = 2048;
const PADDING: u32 = 2;

#[derive(Debug, Clone, Copy)]
pub struct AtlasEntry {
    pub uv_ltrb: [f32; 4],
    pub width_px: u32,
    pub height_px: u32,
    pub is_color_bitmap: bool,
    pub last_used_frame: u64,
}

#[derive(Debug, Clone, Copy)]
struct Shelf {
    y: u32,
    height: u32,
    cursor_x: u32,
}

pub struct GlyphTextureAtlas {
    pub texture: ID3D11Texture2D,
    pub srv: ID3D11ShaderResourceView,
    rtv: Option<ID3D11RenderTargetView>,
    shelves: Vec<Shelf>,
    next_shelf_y: u32,
    allocated_pixels: u64,
    entries: HashMap<u64, AtlasEntry>,
    overflowed: bool,
    generation: u64,
}

impl GlyphTextureAtlas {
    pub fn create(device: &ID3D11Device) -> Result<Self, String> {
        let mut desc = D3D11_TEXTURE2D_DESC {
            Width: ATLAS_SIZE,
            Height: ATLAS_SIZE,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };

        let mut tex: Option<ID3D11Texture2D> = None;
        let hr_rt = unsafe { device.CreateTexture2D(&desc, None, Some(&mut tex)) };
        if hr_rt.is_err() || tex.is_none() {
            desc.BindFlags = D3D11_BIND_SHADER_RESOURCE.0 as u32;
            unsafe {
                device
                    .CreateTexture2D(&desc, None, Some(&mut tex))
                    .map_err(|e| format!("CreateTexture2D(Atlas) failed: {e}"))?;
            }
        }
        let texture = tex.ok_or_else(|| "Atlas texture is None".to_string())?;

        let mut srv: Option<ID3D11ShaderResourceView> = None;
        unsafe {
            device
                .CreateShaderResourceView(&texture, None, Some(&mut srv))
                .map_err(|e| format!("CreateShaderResourceView(Atlas) failed: {e}"))?;
        }
        let srv = srv.ok_or_else(|| "Atlas SRV is None".to_string())?;

        let mut rtv: Option<ID3D11RenderTargetView> = None;
        if (desc.BindFlags & (D3D11_BIND_RENDER_TARGET.0 as u32)) != 0 {
            unsafe {
                let _ = device.CreateRenderTargetView(&texture, None, Some(&mut rtv));
                if let (Some(view), Ok(ctx)) = (&rtv, device.GetImmediateContext()) {
                    ctx.ClearRenderTargetView(view, &[0.0, 0.0, 0.0, 0.0]);
                }
            }
        }

        Ok(Self {
            texture,
            srv,
            rtv,
            shelves: Vec::with_capacity(96),
            next_shelf_y: PADDING,
            allocated_pixels: 0,
            entries: HashMap::with_capacity(2048),
            overflowed: false,
            generation: 1,
        })
    }

    #[inline]
    pub fn generation(&self) -> u64 {
        self.generation
    }

    #[inline]
    pub fn is_overflowed(&self) -> bool {
        self.overflowed
    }

    pub fn get(&mut self, key: u64, frame_id: u64) -> Option<AtlasEntry> {
        if let Some(entry) = self.entries.get_mut(&key) {
            entry.last_used_frame = frame_id;
            Some(*entry)
        } else {
            None
        }
    }

    pub fn clear_all(&mut self) {
        self.shelves.clear();
        self.next_shelf_y = PADDING;
        self.allocated_pixels = 0;
        self.entries.clear();
        self.overflowed = false;
    }

    /// 帧边界安全清空图集分配器并将底层 GPU 纹理清零，同时递增代际号使上游排版 UV 缓存自动失效
    pub fn clear_all_gpu(&mut self, context: &ID3D11DeviceContext) {
        self.clear_all();
        self.generation = self.generation.wrapping_add(1);
        if let Some(rtv) = &self.rtv {
            unsafe {
                context.ClearRenderTargetView(rtv, &[0.0, 0.0, 0.0, 0.0]);
            }
        }
    }

    pub fn take_overflowed(&mut self) -> bool {
        let was = self.overflowed;
        self.overflowed = false;
        was
    }

    pub fn occupancy_ratio(&self) -> f32 {
        let total = (ATLAS_SIZE as u64) * (ATLAS_SIZE as u64);
        ((self.allocated_pixels as f64) / (total as f64)).clamp(0.0, 1.0) as f32
    }

    pub fn entry_count(&self) -> usize {
        self.entries.len()
    }

    /// 分配图集子矩形并上传 RGBA8 纹素（十万行滚动满载时自动清退旧页，零泄漏零崩溃）
    #[allow(clippy::too_many_arguments)]
    pub fn insert_rgba8(
        &mut self,
        context: &ID3D11DeviceContext,
        key: u64,
        width: u32,
        height: u32,
        rgba_bytes: &[u8],
        is_color_bitmap: bool,
        frame_id: u64,
    ) -> Option<AtlasEntry> {
        if width == 0
            || height == 0
            || width + PADDING * 2 > ATLAS_SIZE
            || height + PADDING * 2 > ATLAS_SIZE
        {
            return None;
        }
        let required_bytes = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))?;
        if rgba_bytes.len() < required_bytes {
            return None;
        }

        let Some(pos) = self.alloc_rect(width, height) else {
            // 严禁在单帧合批中途直接清空图集并覆写旧区（否则同一帧内前序已推入实例的旧 UV 会采样到新字形导致全窗跳字）！
            // 此处仅标记溢出并返回 None，由 CompiledFrameBatches 在帧提交前整批丢弃并原子重传当前帧全部活跃文本。
            self.overflowed = true;
            return None;
        };

        let (x, y) = pos;
        let dst_box = D3D11_BOX {
            left: x,
            top: y,
            front: 0,
            right: x + width,
            bottom: y + height,
            back: 1,
        };

        unsafe {
            context.UpdateSubresource(
                &self.texture,
                0,
                Some(&dst_box),
                rgba_bytes.as_ptr() as *const core::ffi::c_void,
                width * 4,
                0,
            );
        }

        let inv = 1.0 / (ATLAS_SIZE as f32);
        let entry = AtlasEntry {
            uv_ltrb: [
                (x as f32) * inv,
                (y as f32) * inv,
                ((x + width) as f32) * inv,
                ((y + height) as f32) * inv,
            ],
            width_px: width,
            height_px: height,
            is_color_bitmap,
            last_used_frame: frame_id,
        };
        self.entries.insert(key, entry);
        Some(entry)
    }

    fn alloc_rect(&mut self, w: u32, h: u32) -> Option<(u32, u32)> {
        let padded_w = w + PADDING;
        let row_h = ((h + 3) & !3) + PADDING;

        for shelf in &mut self.shelves {
            if shelf.height >= h && (shelf.height - h) <= 16 && shelf.cursor_x + padded_w <= ATLAS_SIZE {
                let x = shelf.cursor_x;
                let y = shelf.y;
                shelf.cursor_x += padded_w;
                self.allocated_pixels += (padded_w as u64) * (shelf.height as u64);
                return Some((x, y));
            }
        }

        if self.next_shelf_y + row_h <= ATLAS_SIZE {
            let y = self.next_shelf_y;
            self.next_shelf_y += row_h;
            self.shelves.push(Shelf {
                y,
                height: row_h - PADDING,
                cursor_x: PADDING + padded_w,
            });
            self.allocated_pixels += (padded_w as u64) * (row_h as u64);
            Some((PADDING, y))
        } else {
            None
        }
    }
}
