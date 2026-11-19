//! 自定义本地壁纸 WIC 解码与 `DXGI_FORMAT_R8G8B8A8_UNORM_SRGB` GPU 纹理缓存
//!
//! - 复用 `wic_image::decode_image_bytes`，超大边长自动等比缩至 `≤ 3840px` 控显存；
//! - 按 `wallpaper_key` 命中跳过重解码与重复上传；解码失败记入失败键并静默回落三层山脊底图。

use crate::wic_image::decode_image_bytes;
use windows::Win32::Graphics::Direct3D11::{
    ID3D11Device, ID3D11ShaderResourceView, ID3D11Texture2D, D3D11_BIND_SHADER_RESOURCE,
    D3D11_SUBRESOURCE_DATA, D3D11_TEXTURE2D_DESC, D3D11_USAGE_IMMUTABLE,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, DXGI_SAMPLE_DESC,
};

pub(crate) const BACKDROP_WALLPAPER_PS_DXBC: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/backdrop_wallpaper_ps.cso"));

const MAX_WALLPAPER_DIM: u32 = 3840;

struct CachedWallpaper {
    key: u64,
    _tex: ID3D11Texture2D,
    srv: ID3D11ShaderResourceView,
    width: u32,
    height: u32,
}

impl CachedWallpaper {
    fn aspect(&self) -> f32 {
        (self.width.max(1) as f32) / (self.height.max(1) as f32)
    }
}

#[derive(Default)]
pub(crate) struct WallpaperTextureCache {
    cached: Option<CachedWallpaper>,
    failed_key: Option<u64>,
    decode_count: u64,
}

impl WallpaperTextureCache {
    pub(crate) fn decode_count(&self) -> u64 {
        self.decode_count
    }

    pub(crate) fn resolve(
        &mut self,
        device: &ID3D11Device,
        key: u64,
        bytes: Option<&[u8]>,
    ) -> Option<(ID3D11ShaderResourceView, f32)> {
        let raw = match bytes {
            Some(b) if !b.is_empty() => b,
            _ => {
                self.cached = None;
                self.failed_key = None;
                return None;
            }
        };

        if let Some(ref c) = self.cached {
            if c.key == key {
                return Some((c.srv.clone(), c.aspect()));
            }
        }
        if self.failed_key == Some(key) {
            return None;
        }

        match decode_and_upload_wallpaper(device, key, raw) {
            Ok(uploaded) => {
                let res = (uploaded.srv.clone(), uploaded.aspect());
                self.cached = Some(uploaded);
                self.failed_key = None;
                self.decode_count = self.decode_count.saturating_add(1);
                Some(res)
            }
            Err(_) => {
                self.cached = None;
                self.failed_key = Some(key);
                None
            }
        }
    }
}

fn clamp_wallpaper_dims(w: u32, h: u32) -> Option<(u32, u32)> {
    let max_side = w.max(h);
    if max_side <= MAX_WALLPAPER_DIM {
        return None;
    }
    let scale = (MAX_WALLPAPER_DIM as f64) / (max_side as f64);
    let tw = ((w as f64) * scale).round().clamp(1.0, MAX_WALLPAPER_DIM as f64) as u32;
    let th = ((h as f64) * scale).round().clamp(1.0, MAX_WALLPAPER_DIM as f64) as u32;
    Some((tw, th))
}

fn unpremultiply_srgb_in_place(rgba: &mut [u8]) {
    for px in rgba.as_chunks_mut::<4>().0 {
        let a = px[3];
        if a > 0 && a < 255 {
            let a_u32 = a as u32;
            let half = a_u32 / 2;
            px[0] = (((px[0] as u32) * 255 + half) / a_u32).min(255) as u8;
            px[1] = (((px[1] as u32) * 255 + half) / a_u32).min(255) as u8;
            px[2] = (((px[2] as u32) * 255 + half) / a_u32).min(255) as u8;
        }
    }
}

fn decode_and_upload_wallpaper(
    device: &ID3D11Device,
    key: u64,
    raw: &[u8],
) -> Result<CachedWallpaper, String> {
    let mut decoded = decode_image_bytes(raw, None).map_err(|e| e.to_string())?;
    if let Some((tw, th)) = clamp_wallpaper_dims(decoded.width_px, decoded.height_px) {
        decoded = decode_image_bytes(raw, Some((tw, th))).map_err(|e| e.to_string())?;
    }
    let expected_len = (decoded.width_px as usize)
        .checked_mul(decoded.height_px as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "Wallpaper byte size overflow".to_string())?;
    if decoded.premul_rgba8.len() < expected_len {
        return Err("Decoded wallpaper buffer smaller than expected".to_string());
    }

    unpremultiply_srgb_in_place(&mut decoded.premul_rgba8[..expected_len]);

    let desc = D3D11_TEXTURE2D_DESC {
        Width: decoded.width_px.max(1),
        Height: decoded.height_px.max(1),
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_IMMUTABLE,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let init = D3D11_SUBRESOURCE_DATA {
        pSysMem: decoded.premul_rgba8.as_ptr() as *const core::ffi::c_void,
        SysMemPitch: decoded.width_px.saturating_mul(4),
        SysMemSlicePitch: 0,
    };

    unsafe {
        let mut tex: Option<ID3D11Texture2D> = None;
        device
            .CreateTexture2D(&desc, Some(&init), Some(&mut tex))
            .map_err(|e| format!("Wallpaper CreateTexture2D failed: {e}"))?;
        let tex = tex.ok_or_else(|| "Wallpaper texture is None".to_string())?;

        let mut srv: Option<ID3D11ShaderResourceView> = None;
        device
            .CreateShaderResourceView(&tex, None, Some(&mut srv))
            .map_err(|e| format!("Wallpaper CreateSRV failed: {e}"))?;
        let srv = srv.ok_or_else(|| "Wallpaper SRV is None".to_string())?;

        Ok(CachedWallpaper {
            key,
            _tex: tex,
            srv,
            width: decoded.width_px,
            height: decoded.height_px,
        })
    }
}
