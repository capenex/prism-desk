//! 无窗口离屏纹理渲染并导出 PNG（专供自动化视觉回归测试与快照校验）

use crate::atlas::GlyphTextureAtlas;
use crate::batcher::{CompiledFrameBatches, ScenePrimitiveList};
use crate::device::GpuDeviceContext;
use crate::glass_backdrop::GlassBackdropCache;
use crate::text_engine::DirectWriteTextEngine;
use crate::theme_transition::{execute_scene_with_transition, ThemeTransitionCache};
use prism_math::ScaleFactor;
use std::path::Path;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

fn create_offscreen_targets(
    device: &ID3D11Device,
    width: u32,
    height: u32,
) -> Result<(ID3D11Texture2D, ID3D11RenderTargetView, ID3D11Texture2D), String> {
    let rt_desc = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let staging_desc = D3D11_TEXTURE2D_DESC {
        Usage: D3D11_USAGE_STAGING,
        BindFlags: 0,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        ..rt_desc
    };
    unsafe {
        let mut rt: Option<ID3D11Texture2D> = None;
        device
            .CreateTexture2D(&rt_desc, None, Some(&mut rt))
            .map_err(|e| format!("Offscreen CreateTexture2D failed: {e}"))?;
        let rt = rt.ok_or_else(|| "Offscreen RT is None".to_string())?;

        let mut rtv: Option<ID3D11RenderTargetView> = None;
        device
            .CreateRenderTargetView(&rt, None, Some(&mut rtv))
            .map_err(|e| format!("Offscreen CreateRTV failed: {e}"))?;
        let rtv = rtv.ok_or_else(|| "Offscreen RTV is None".to_string())?;

        let mut st: Option<ID3D11Texture2D> = None;
        device
            .CreateTexture2D(&staging_desc, None, Some(&mut st))
            .map_err(|e| format!("Staging CreateTexture2D failed: {e}"))?;
        let st = st.ok_or_else(|| "Staging texture is None".to_string())?;
        Ok((rt, rtv, st))
    }
}

fn readback_bgra_to_rgba8(
    context: &ID3D11DeviceContext,
    rt_tex: &ID3D11Texture2D,
    staging_tex: &ID3D11Texture2D,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, String> {
    let mut rgba = vec![0u8; (width * height * 4) as usize];
    unsafe {
        context.CopyResource(staging_tex, rt_tex);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        context
            .Map(staging_tex, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
            .map_err(|e| format!("Map(Staging) failed: {e}"))?;

        let src_base = mapped.pData as *const u8;
        let pitch = mapped.RowPitch as usize;
        for y in 0..(height as usize) {
            let src = core::slice::from_raw_parts(src_base.add(y * pitch), (width as usize) * 4);
            let dst = &mut rgba[y * (width as usize) * 4..(y + 1) * (width as usize) * 4];
            for x in 0..(width as usize) {
                dst[x * 4] = src[x * 4 + 2];
                dst[x * 4 + 1] = src[x * 4 + 1];
                dst[x * 4 + 2] = src[x * 4];
                dst[x * 4 + 3] = src[x * 4 + 3];
            }
        }
        context.Unmap(staging_tex, 0);
    }
    Ok(rgba)
}

/// 在无窗口离屏 D3D11 纹理上完整渲染 ScenePrimitiveList 并返回原始 RGBA8 像素缓冲
pub fn render_headless_rgba8(
    scene: &ScenePrimitiveList,
    width: u32,
    height: u32,
    scale: ScaleFactor,
    force_warp: bool,
) -> Result<Vec<u8>, String> {
    let width = width.max(1);
    let height = height.max(1);

    let mut gpu = GpuDeviceContext::create(force_warp)?;
    let mut atlas = GlyphTextureAtlas::create(&gpu.device)?;
    let mut backdrop_cache = GlassBackdropCache::new(&gpu.device)?;
    let mut transition_cache = ThemeTransitionCache::new(&gpu.device)?;
    let mut text_engine = DirectWriteTextEngine::new()?;
    let (rt_tex, rtv, staging_tex) = create_offscreen_targets(&gpu.device, width, height)?;

    let mut batches = CompiledFrameBatches::default();
    batches.compile(scene, scale, 1, &gpu, &mut atlas, &mut text_engine);
    let _draw_calls = execute_scene_with_transition(
        &mut gpu,
        &rtv,
        &atlas,
        &mut backdrop_cache,
        &mut transition_cache,
        scene,
        &batches,
        width,
        height,
    )?;

    readback_bgra_to_rgba8(&gpu.context, &rt_tex, &staging_tex, width, height)
}

/// 无窗口离屏双帧径向波纹切主题渲染：先将 `prev_scene` 绘入离屏 RT，再执行带 `ThemeTransitionSpec` 的 `curr_scene`。
pub fn render_headless_transition_rgba8(
    prev_scene: &ScenePrimitiveList,
    curr_scene: &ScenePrimitiveList,
    width: u32,
    height: u32,
    scale: ScaleFactor,
    force_warp: bool,
) -> Result<Vec<u8>, String> {
    let width = width.max(1);
    let height = height.max(1);

    let mut gpu = GpuDeviceContext::create(force_warp)?;
    let mut atlas = GlyphTextureAtlas::create(&gpu.device)?;
    let mut backdrop_cache = GlassBackdropCache::new(&gpu.device)?;
    let mut transition_cache = ThemeTransitionCache::new(&gpu.device)?;
    let mut text_engine = DirectWriteTextEngine::new()?;
    let (rt_tex, rtv, staging_tex) = create_offscreen_targets(&gpu.device, width, height)?;

    let mut batches = CompiledFrameBatches::default();
    batches.compile(prev_scene, scale, 1, &gpu, &mut atlas, &mut text_engine);
    let _dc_prev = execute_scene_with_transition(
        &mut gpu,
        &rtv,
        &atlas,
        &mut backdrop_cache,
        &mut transition_cache,
        prev_scene,
        &batches,
        width,
        height,
    )?;

    batches.compile(curr_scene, scale, 2, &gpu, &mut atlas, &mut text_engine);
    let _dc_curr = execute_scene_with_transition(
        &mut gpu,
        &rtv,
        &atlas,
        &mut backdrop_cache,
        &mut transition_cache,
        curr_scene,
        &batches,
        width,
        height,
    )?;

    readback_bgra_to_rgba8(&gpu.context, &rt_tex, &staging_tex, width, height)
}

/// 在无窗口离屏 D3D11 纹理上完整渲染 ScenePrimitiveList 并导出 PNG 字节流
pub fn render_headless_png(
    scene: &ScenePrimitiveList,
    width: u32,
    height: u32,
    scale: ScaleFactor,
    force_warp: bool,
) -> Result<Vec<u8>, String> {
    let width = width.max(1);
    let height = height.max(1);
    let rgba = render_headless_rgba8(scene, width, height, scale, force_warp)?;

    let mut png_bytes = Vec::with_capacity(rgba.len() / 3);
    {
        let mut encoder = png::Encoder::new(&mut png_bytes, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|e| format!("PNG header error: {e}"))?;
        writer
            .write_image_data(&rgba)
            .map_err(|e| format!("PNG encode error: {e}"))?;
    }
    Ok(png_bytes)
}

pub fn save_headless_png(
    path: &Path,
    scene: &ScenePrimitiveList,
    width: u32,
    height: u32,
    scale: ScaleFactor,
    force_warp: bool,
) -> Result<(), String> {
    let bytes = render_headless_png(scene, width, height, scale, force_warp)?;
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    std::fs::write(path, bytes).map_err(|e| e.to_string())
}
