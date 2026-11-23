//! 无窗口离屏纹理渲染并导出 PNG（专供自动化视觉回归测试与快照校验）

use crate::atlas::GlyphTextureAtlas;
use crate::batcher::{CompiledFrameBatches, ScenePrimitiveList};
use crate::device::GpuDeviceContext;
use crate::glass_backdrop::GlassBackdropCache;
use crate::material_hot_reload::HotReloadReport;
use crate::material_registry::MaterialRegistry;
use crate::material_slot::{MaterialCartridgeSpec, MaterialId};
use crate::text_engine::DirectWriteTextEngine;
use crate::theme_transition::{execute_scene_with_transition, ThemeTransitionCache};
use prism_math::ScaleFactor;
use std::path::{Path, PathBuf};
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

fn readback_bgra_into(
    context: &ID3D11DeviceContext,
    rt_tex: &ID3D11Texture2D,
    staging_tex: &ID3D11Texture2D,
    width: u32,
    height: u32,
    out_bgra: &mut Vec<u8>,
) -> Result<(), String> {
    let row_bytes = (width as usize) * 4;
    let total_bytes = row_bytes * (height as usize);
    out_bgra.resize(total_bytes, 0);
    unsafe {
        context.CopyResource(staging_tex, rt_tex);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        context
            .Map(staging_tex, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
            .map_err(|e| format!("Map(Staging) failed: {e}"))?;

        let src_base = mapped.pData as *const u8;
        let pitch = mapped.RowPitch as usize;
        for y in 0..(height as usize) {
            let src = core::slice::from_raw_parts(src_base.add(y * pitch), row_bytes);
            let dst = &mut out_bgra[y * row_bytes..(y + 1) * row_bytes];
            dst.copy_from_slice(src);
        }
        context.Unmap(staging_tex, 0);
    }
    Ok(())
}

/// 可复用多帧无窗口离屏渲染会话（持久复用 D3D11 设备、字形图集、高斯模糊与径向波纹转场缓存）
pub struct HeadlessSession {
    gpu: GpuDeviceContext,
    atlas: GlyphTextureAtlas,
    backdrop_cache: GlassBackdropCache,
    transition_cache: ThemeTransitionCache,
    materials: MaterialRegistry,
    text_engine: DirectWriteTextEngine,
    batches: CompiledFrameBatches,
    rt_tex: ID3D11Texture2D,
    rtv: ID3D11RenderTargetView,
    staging_tex: ID3D11Texture2D,
    width: u32,
    height: u32,
    frame_counter: u64,
    last_draw_calls: u32,
    last_gpu_submit_ms: f32,
}

impl HeadlessSession {
    pub fn new(width: u32, height: u32, force_warp: bool) -> Result<Self, String> {
        let width = width.max(1);
        let height = height.max(1);
        let gpu = GpuDeviceContext::create(force_warp)?;
        let atlas = GlyphTextureAtlas::create(&gpu.device)?;
        let backdrop_cache = GlassBackdropCache::new(&gpu.device)?;
        let transition_cache = ThemeTransitionCache::new(&gpu.device)?;
        let materials = MaterialRegistry::new(&gpu.device)?;
        let text_engine = DirectWriteTextEngine::new()?;
        let (rt_tex, rtv, staging_tex) = create_offscreen_targets(&gpu.device, width, height)?;
        Ok(Self {
            gpu,
            atlas,
            backdrop_cache,
            transition_cache,
            materials,
            text_engine,
            batches: CompiledFrameBatches::default(),
            rt_tex,
            rtv,
            staging_tex,
            width,
            height,
            frame_counter: 0,
            last_draw_calls: 0,
            last_gpu_submit_ms: 0.0,
        })
    }

    #[inline]
    pub const fn width(&self) -> u32 {
        self.width
    }

    #[inline]
    pub const fn height(&self) -> u32 {
        self.height
    }

    #[inline]
    pub fn text_engine_mut(&mut self) -> &mut DirectWriteTextEngine {
        &mut self.text_engine
    }

    #[inline]
    pub fn materials(&self) -> &MaterialRegistry {
        &self.materials
    }

    #[inline]
    pub fn materials_mut(&mut self) -> &mut MaterialRegistry {
        &mut self.materials
    }

    pub fn register_material_dxbc(
        &mut self,
        id: MaterialId,
        dxbc: &[u8],
        dev_hlsl_path: Option<PathBuf>,
    ) -> Result<(), String> {
        self.materials
            .register_dxbc(&self.gpu.device, id, dxbc, dev_hlsl_path)
    }

    pub fn register_material(&mut self, spec: MaterialCartridgeSpec) -> Result<(), String> {
        self.materials.register_spec(&self.gpu.device, spec)
    }

    pub fn enable_material_hot_reload(&mut self, enabled: bool) {
        self.materials.enable_hot_reload(enabled);
    }

    pub fn poll_material_hot_reload(&mut self) -> HotReloadReport {
        self.materials.poll_hot_reload(&self.gpu.device)
    }

    fn execute_scene(&mut self, scene: &ScenePrimitiveList, scale: ScaleFactor) -> Result<u32, String> {
        self.frame_counter = self.frame_counter.wrapping_add(1);
        self.batches.compile(
            scene,
            scale,
            self.frame_counter,
            &self.gpu,
            &mut self.atlas,
            &mut self.text_engine,
        );
        self.batches.set_material_handle(if scene.materials.is_empty() {
            None
        } else {
            Some(self.materials.draw_handle())
        });
        let gpu_start = std::time::Instant::now();
        let draw_calls = execute_scene_with_transition(
            &mut self.gpu,
            &self.rtv,
            &self.atlas,
            &mut self.backdrop_cache,
            &mut self.transition_cache,
            &mut self.materials,
            scene,
            &self.batches,
            self.width,
            self.height,
        )?;
        self.last_gpu_submit_ms = gpu_start.elapsed().as_secs_f32() * 1000.0;
        self.last_draw_calls = draw_calls;
        Ok(draw_calls)
    }

    /// 渲染单帧并将原始 BGRA 像素写入调用方复用缓冲（零重复分配，保留跨帧 `ThemeTransitionCache` 状态）
    pub fn render_frame_bgra_into(
        &mut self,
        scene: &ScenePrimitiveList,
        scale: ScaleFactor,
        out_bgra: &mut Vec<u8>,
    ) -> Result<u32, String> {
        let dc = self.execute_scene(scene, scale)?;
        readback_bgra_into(
            &self.gpu.context,
            &self.rt_tex,
            &self.staging_tex,
            self.width,
            self.height,
            out_bgra,
        )?;
        Ok(dc)
    }

    /// 渲染单帧并返回原始 BGRA 像素缓冲
    pub fn render_frame_bgra(
        &mut self,
        scene: &ScenePrimitiveList,
        scale: ScaleFactor,
    ) -> Result<Vec<u8>, String> {
        let mut bgra = Vec::with_capacity((self.width * self.height * 4) as usize);
        self.render_frame_bgra_into(scene, scale, &mut bgra)?;
        Ok(bgra)
    }

    /// 渲染单帧并返回原始 RGBA8 像素缓冲
    pub fn render_frame_rgba8(
        &mut self,
        scene: &ScenePrimitiveList,
        scale: ScaleFactor,
    ) -> Result<Vec<u8>, String> {
        let mut buf = self.render_frame_bgra(scene, scale)?;
        for px in buf.as_chunks_mut::<4>().0 {
            px.swap(0, 2);
        }
        Ok(buf)
    }

    pub fn telemetry(&self) -> crate::RendererTelemetry {
        crate::RendererTelemetry {
            backend: self.gpu.backend,
            adapter_name: self.gpu.adapter_name.clone(),
            uses_direct_composition: false,
            draw_calls_last_frame: self.last_draw_calls,
            sdf_instances_last_frame: self.batches.all_sdf.len(),
            glyph_instances_last_frame: self.batches.all_glyphs.len(),
            atlas_occupancy_ratio: self.atlas.occupancy_ratio(),
            atlas_entries: self.atlas.entry_count(),
            device_recovery_count: 0,
            resolved_fonts: self.text_engine.resolved_font_summary(),
            text_shape_ms: self.batches.last_text_shape_ms,
            gpu_submit_ms: self.last_gpu_submit_ms,
        }
    }
}

/// 在无窗口离屏 D3D11 纹理上完整渲染 ScenePrimitiveList 并返回原始 RGBA8 像素缓冲
pub fn render_headless_rgba8(
    scene: &ScenePrimitiveList,
    width: u32,
    height: u32,
    scale: ScaleFactor,
    force_warp: bool,
) -> Result<Vec<u8>, String> {
    let mut session = HeadlessSession::new(width, height, force_warp)?;
    session.render_frame_rgba8(scene, scale)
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
    let mut session = HeadlessSession::new(width, height, force_warp)?;
    let _ = session.execute_scene(prev_scene, scale)?;
    session.render_frame_rgba8(curr_scene, scale)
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
