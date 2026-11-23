pub mod atlas;
mod backdrop_params;
mod backdrop_wallpaper;
pub mod batcher;
pub mod device;
mod device_helpers;
pub mod fluid_sim;
pub mod glass_backdrop;
pub mod headless;
pub mod material_hot_reload;
pub mod material_registry;
pub mod material_slot;
pub mod offscreen_pass;
pub mod offscreen_slot;
pub mod solar_wind;
pub mod stage1_contract;
pub mod svg_raster;
pub mod swapchain;
pub mod text_engine;
pub mod theme_transition;
pub mod wic_image;

#[cfg(test)]
mod glass_tests;
#[cfg(test)]
mod liquid_flow_tests;
#[cfg(test)]
mod renderer_tests;
#[cfg(test)]
mod spectral_fluid_tests;
#[cfg(test)]
mod aurora_mesh_tests;
#[cfg(test)]
mod ink_ferro_tests;
#[cfg(test)]
mod v07_fx_tests;
#[cfg(test)]
mod widget_fx_tests;
#[cfg(test)]
mod material_tests;
#[cfg(test)]
mod offscreen_tests;

pub use atlas::{AtlasEntry, GlyphTextureAtlas, ATLAS_SIZE};
pub use batcher::{
    BitmapSourceData, ClickPulseSpec, PaintLayer, PunchOutHole, RasterBitmapPrimitive,
    RichTextRunPrimitive, ScenePrimitiveList, SdfRectPrimitive, SdfSegmentPrimitive,
    TextRunPrimitive, WidgetFxMode,
};
pub use device::RendererBackend;
pub use fluid_sim::{
    FluidFieldInput, FluidSimMode, MetaballFieldSpec, MetaballOrb, MAX_METABALLS,
};
pub use glass_backdrop::{GlassBackdropCache, SceneBackdrop};
pub use headless::{
    render_headless_png, render_headless_rgba8, render_headless_transition_rgba8,
    save_headless_png, HeadlessSession,
};
pub use material_hot_reload::HotReloadReport;
pub use material_registry::MaterialRegistry;
pub use material_slot::{MaterialCartridgeSpec, MaterialId, MaterialPrimitive};
pub use offscreen_pass::OffscreenPassRegistry;
pub use offscreen_slot::{ComputeBufferSpec, ComputePassSpec, OffscreenPassSpec, OffscreenShaderSpec, OffscreenSurfaceId, PingPongPassSpec};
pub use stage1_contract::{
    compute_fitted_rect_and_uv, sanitize_bitmap_atlas_key, AtlasSamplingMode, DecodedPremulImage,
    GlyphCacheKey, ImageFit, PositionedGlyph, SvgRasterSpec,
};
pub use svg_raster::compute_svg_atlas_key;
pub use text_engine::{DirectWriteTextEngine, FontRole, RichTextSpan, TextSpanStyle};
pub use theme_transition::{ThemeTransitionCache, ThemeTransitionSpec};
pub use wic_image::{compute_image_atlas_key, compute_image_atlas_key_with_fit};

use batcher::CompiledFrameBatches;
use device::{
    is_device_lost_hresult, GlyphInstanceGpu, GpuDeviceContext, SceneGlobalsCpu, SdfInstanceGpu,
};
use prism_math::{PhysicalPx, ScaleFactor, Size};
use swapchain::SurfaceSwapChain;
use windows::Win32::Graphics::Direct3D::D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP;
use windows::Win32::Graphics::Direct3D11::{
    ID3D11RenderTargetView, ID3D11ShaderResourceView, D3D11_VIEWPORT,
};

#[derive(Debug, Clone)]
pub struct RendererTelemetry {
    pub backend: RendererBackend,
    pub adapter_name: String,
    pub uses_direct_composition: bool,
    pub draw_calls_last_frame: u32,
    pub sdf_instances_last_frame: usize,
    pub glyph_instances_last_frame: usize,
    pub atlas_occupancy_ratio: f32,
    pub atlas_entries: usize,
    pub device_recovery_count: u32,
    pub resolved_fonts: String,
    pub text_shape_ms: f32,
    pub gpu_submit_ms: f32,
}

pub struct D3d11Renderer {
    raw_hwnd: isize,
    gpu: GpuDeviceContext,
    swapchain: SurfaceSwapChain,
    atlas: GlyphTextureAtlas,
    backdrop_cache: GlassBackdropCache,
    transition_cache: ThemeTransitionCache,
    materials: MaterialRegistry,
    text_engine: DirectWriteTextEngine,
    batches: CompiledFrameBatches,
    frame_counter: u64,
    force_warp: bool,
    pending_simulated_device_loss: bool,
    device_recovery_count: u32,
    last_draw_calls: u32,
    last_gpu_submit_ms: f32,
}

impl D3d11Renderer {
    pub fn new(raw_hwnd: isize, physical_size: Size<PhysicalPx>) -> Result<Self, String> {
        let force_warp = device::env_forces_warp();
        let gpu = GpuDeviceContext::create(force_warp)?;
        let w = physical_size.width.0.round().max(1.0) as u32;
        let h = physical_size.height.0.round().max(1.0) as u32;
        let swapchain = SurfaceSwapChain::create_for_window(&gpu.device, raw_hwnd, w, h)?;
        let atlas = GlyphTextureAtlas::create(&gpu.device)?;
        let backdrop_cache = GlassBackdropCache::new(&gpu.device)?;
        let transition_cache = ThemeTransitionCache::new(&gpu.device)?;
        let materials = MaterialRegistry::new(&gpu.device)?;
        let text_engine = DirectWriteTextEngine::new()?;

        Ok(Self {
            raw_hwnd,
            gpu,
            swapchain,
            atlas,
            backdrop_cache,
            transition_cache,
            materials,
            text_engine,
            batches: CompiledFrameBatches::default(),
            frame_counter: 0,
            force_warp,
            pending_simulated_device_loss: false,
            device_recovery_count: 0,
            last_draw_calls: 0,
            last_gpu_submit_ms: 0.0,
        })
    }

    pub fn text_engine_mut(&mut self) -> &mut DirectWriteTextEngine { &mut self.text_engine }
    pub fn materials(&self) -> &MaterialRegistry { &self.materials }
    pub fn materials_mut(&mut self) -> &mut MaterialRegistry { &mut self.materials }

    pub fn register_material_dxbc(
        &mut self,
        id: MaterialId,
        dxbc: &[u8],
        dev_hlsl_path: Option<std::path::PathBuf>,
    ) -> Result<(), String> {
        self.materials.register_dxbc(&self.gpu.device, id, dxbc, dev_hlsl_path)
    }

    pub fn enable_material_hot_reload(&mut self, enabled: bool) {
        self.materials.enable_hot_reload(enabled);
    }

    fn compile_frame_batches(&mut self, scene: &ScenePrimitiveList, scale: ScaleFactor) {
        self.batches.compile(scene, scale, self.frame_counter, &self.gpu, &mut self.atlas, &mut self.text_engine);
        self.batches.set_material_handle(if scene.materials.is_empty() { None } else { Some(self.materials.draw_handle()) });
    }

    pub fn resize(&mut self, physical_size: Size<PhysicalPx>) -> Result<(), String> {
        if physical_size.width.0 < 1.0 || physical_size.height.0 < 1.0 {
            return Ok(());
        }
        let w = physical_size.width.0.round().clamp(1.0, 16384.0) as u32;
        let h = physical_size.height.0.round().clamp(1.0, 16384.0) as u32;
        if w != self.swapchain.width || h != self.swapchain.height {
            self.transition_cache.invalidate();
        }
        if let Err((hr, _msg)) = self
            .swapchain
            .resize(&self.gpu.device, &self.gpu.context, w, h)
        {
            if is_device_lost_hresult(hr) {
                self.recover_from_device_loss(w, h)?;
            } else {
                // 非设备丢失错误时仅重建轻量交换链，严禁在缩放消息流中盲目循环重建整套 D3D11Device 导致驱动 OOM！
                self.swapchain.release_target();
                unsafe {
                    self.gpu.context.ClearState();
                    self.gpu.context.Flush();
                }
                self.swapchain =
                    SurfaceSwapChain::create_for_window(&self.gpu.device, self.raw_hwnd, w, h)?;
            }
        }
        Ok(())
    }

    /// 触发模拟 DXGI_ERROR_DEVICE_REMOVED 驱动重置自愈演练（铁律 6.1）
    pub fn trigger_simulated_device_removed(&mut self) {
        self.pending_simulated_device_loss = true;
    }

    /// 在线热切换硬件 D3D11 与 WARP 软光栅后端（铁律 6.2）
    pub fn toggle_warp_backend(&mut self) -> Result<RendererBackend, String> {
        self.force_warp = self.gpu.backend == RendererBackend::HardwareD3d11;
        let w = self.swapchain.width;
        let h = self.swapchain.height;
        self.rebuild_pipeline(w, h)?;
        Ok(self.gpu.backend)
    }

    pub fn render_scene(
        &mut self,
        scene: &ScenePrimitiveList,
        viewport_phys: Size<PhysicalPx>,
        scale: ScaleFactor,
        vsync: bool,
    ) -> Result<u32, String> {
        if viewport_phys.width.0 < 1.0 || viewport_phys.height.0 < 1.0 {
            return Ok(0);
        }
        let target_w = viewport_phys.width.0.round().clamp(1.0, 16384.0) as u32;
        let target_h = viewport_phys.height.0.round().clamp(1.0, 16384.0) as u32;
        if target_w != self.swapchain.width || target_h != self.swapchain.height {
            self.resize(viewport_phys)?;
        }

        let w = self.swapchain.width;
        let h = self.swapchain.height;

        if self.pending_simulated_device_loss {
            self.pending_simulated_device_loss = false;
            self.recover_from_device_loss(w, h)?;
        }

        self.frame_counter = self.frame_counter.wrapping_add(1);
        self.materials.poll_hot_reload_throttled(&self.gpu.device);
        self.compile_frame_batches(scene, scale);

        let rtv = match self.swapchain.rtv.clone() {
            Some(v) => v,
            None => {
                self.recover_from_device_loss(w, h)?;
                self.swapchain
                    .rtv
                    .clone()
                    .ok_or_else(|| "RTV unavailable after recovery".to_string())?
            }
        };

        let gpu_start = std::time::Instant::now();
        let draw_calls = theme_transition::execute_scene_with_transition(
            &mut self.gpu,
            &rtv,
            &self.atlas,
            &mut self.backdrop_cache,
            &mut self.transition_cache,
            &mut self.materials,
            scene,
            &self.batches,
            w,
            h,
        )?;

        let hr = self.swapchain.present(vsync);
        let gpu_ms = gpu_start.elapsed().as_secs_f32() * 1000.0;
        if hr.is_err() && is_device_lost_hresult(hr) {
            // 遭遇显卡休眠唤醒 / 驱动重启 DEVICE_REMOVED：100ms 内自愈重建并立即补绘当前帧！
            self.recover_from_device_loss(w, h)?;
            self.compile_frame_batches(scene, scale);
            if let Some(new_rtv) = self.swapchain.rtv.clone() {
                let retry_start = std::time::Instant::now();
                let retry_dc = theme_transition::execute_scene_with_transition(
                    &mut self.gpu, &new_rtv, &self.atlas, &mut self.backdrop_cache,
                    &mut self.transition_cache, &mut self.materials, scene, &self.batches, w, h,
                )?;
                let _ = self.swapchain.present(vsync);
                self.last_gpu_submit_ms = retry_start.elapsed().as_secs_f32() * 1000.0;
                self.last_draw_calls = retry_dc;
                return Ok(retry_dc);
            }
        }

        self.last_gpu_submit_ms = gpu_ms;
        self.last_draw_calls = draw_calls;
        Ok(draw_calls)
    }

    pub fn telemetry(&self) -> RendererTelemetry {
        RendererTelemetry {
            backend: self.gpu.backend,
            adapter_name: self.gpu.adapter_name.clone(),
            uses_direct_composition: self.swapchain.uses_direct_composition,
            draw_calls_last_frame: self.last_draw_calls,
            sdf_instances_last_frame: self.batches.all_sdf.len(),
            glyph_instances_last_frame: self.batches.all_glyphs.len(),
            atlas_occupancy_ratio: self.atlas.occupancy_ratio(),
            atlas_entries: self.atlas.entry_count(),
            device_recovery_count: self.device_recovery_count,
            resolved_fonts: self.text_engine.resolved_font_summary(),
            text_shape_ms: self.batches.last_text_shape_ms,
            gpu_submit_ms: self.last_gpu_submit_ms,
        }
    }

    fn recover_from_device_loss(&mut self, w: u32, h: u32) -> Result<(), String> {
        self.rebuild_pipeline(w, h)?;
        self.device_recovery_count = self.device_recovery_count.saturating_add(1);
        Ok(())
    }

    fn rebuild_pipeline(&mut self, w: u32, h: u32) -> Result<(), String> {
        // 先显式解绑释放旧交换链持有的 DirectComposition HWND Target 并清空旧 Context 引用
        self.swapchain.release_target();
        unsafe {
            self.gpu.context.ClearState();
            self.gpu.context.Flush();
        }
        let w = w.clamp(1, 16384);
        let h = h.clamp(1, 16384);
        let new_gpu = GpuDeviceContext::create(self.force_warp)?;
        let new_swapchain =
            SurfaceSwapChain::create_for_window(&new_gpu.device, self.raw_hwnd, w, h)?;
        let new_atlas = GlyphTextureAtlas::create(&new_gpu.device)?;
        let new_backdrop_cache = GlassBackdropCache::new(&new_gpu.device)?;
        let new_transition_cache = ThemeTransitionCache::new(&new_gpu.device)?;
        self.materials.rebuild_for_device(&new_gpu.device)?;
        self.gpu = new_gpu;
        self.swapchain = new_swapchain;
        self.atlas = new_atlas;
        self.text_engine.invalidate_shaped_cache();
        self.backdrop_cache = new_backdrop_cache;
        self.transition_cache = new_transition_cache;
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn execute_passes_on_rtv(
    gpu: &mut GpuDeviceContext, rtv: &ID3D11RenderTargetView, atlas: &GlyphTextureAtlas,
    backdrop_cache: &mut GlassBackdropCache, scene: &ScenePrimitiveList, batches: &CompiledFrameBatches, width: u32, height: u32,
) -> Result<u32, String> {
    execute_passes_on_rtv_with_materials(gpu, rtv, atlas, backdrop_cache, None, scene, batches, width, height)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn execute_passes_on_rtv_with_materials(
    gpu: &mut GpuDeviceContext, rtv: &ID3D11RenderTargetView, atlas: &GlyphTextureAtlas,
    backdrop_cache: &mut GlassBackdropCache, mut materials: Option<&mut MaterialRegistry>,
    scene: &ScenePrimitiveList, batches: &CompiledFrameBatches, width: u32, height: u32,
) -> Result<u32, String> {
    let hole_ltrb = scene
        .punch_out_hole
        .map(|h| h.rect.to_ltrb_array())
        .unwrap_or([0.0; 4]);
    let hole_params = scene
        .punch_out_hole
        .map(|h| [h.radius.0, 1.0, 0.0, 0.0])
        .unwrap_or([0.0; 4]);
    let dpi_scale = if batches.dpi_scale > 0.1 {
        batches.dpi_scale
    } else {
        1.5
    };
    let cursor_params = scene
        .cursor_pos
        .map(|p| [p.x.0, p.y.0, 1.0, dpi_scale])
        .unwrap_or([0.0, 0.0, 0.0, dpi_scale]);
    let (click_pulse_params, click_pulse_color) = match scene.click_pulse {
        Some(pulse) if pulse.strength > 0.001 && pulse.progress < 1.0 => {
            let lin = pulse.color.to_linear();
            let eff_strength = (pulse.strength * pulse.color.a.clamp(0.0, 1.0)).clamp(0.0, 2.0);
            (
                [
                    pulse.origin.x.0,
                    pulse.origin.y.0,
                    pulse.progress.clamp(0.0, 1.0),
                    eff_strength,
                ],
                [lin.r, lin.g, lin.b, 1.0],
            )
        }
        _ => ([0.0; 4], [0.0; 4]),
    };

    let optical_params = scene
        .backdrop
        .as_ref()
        .map(|b| {
            [
                b.saturation_boost.clamp(0.70, 1.80),
                b.refraction_scale.clamp(0.0, 2.0),
                b.contrast_boost.clamp(0.70, 1.60),
                b.curved_glass.clamp(0.0, 1.5),
            ]
        })
        .unwrap_or([1.0, 1.0, 1.0, 0.0]);

    let (fluid_dc, fluid_field_active) = backdrop_cache.fluid_sim.prepare_and_step(
        gpu,
        scene.fluid_field.as_ref(),
        scene.metaball_field.as_ref(),
        width,
        height,
        scene.fluid_time,
    )?;

    let fluid_mode_code = if fluid_field_active {
        match scene.fluid_field.as_ref().map(|f| f.sim_mode) {
            Some(FluidSimMode::InkCapillary) => 2.0,
            _ => 1.0,
        }
    } else {
        0.0
    };

    let aurora_fx_params = scene
        .backdrop
        .as_ref()
        .map(|b| {
            [
                b.kp_index.clamp(0.0, 1.0),
                if b.aurora_hdr { 1.0 } else { 0.0 },
                b.aurora_mood.min(2) as f32,
                b.aurora_mesh.clamp(0.0, 1.5),
            ]
        })
        .unwrap_or([0.0; 4]);

    let mut globals = SceneGlobalsCpu {
        viewport_size: [width as f32, height as f32],
        window_corner_radius: scene.window_corner_clip_px,
        enable_srgb_manual_encode: 1.0,
        punch_hole_ltrb: hole_ltrb,
        punch_hole_params: hole_params,
        cursor_params,
        click_pulse_params,
        click_pulse_color,
        optical_params,
        fluid_params: [
            scene.fluid_time,
            scene.fluid_intensity.clamp(0.0, 2.0),
            0.0,
            fluid_mode_code,
        ],
        aurora_fx_params,
    };
    gpu.upload_globals(&globals)?;
    let offscreen_dc = if let Some(mat_reg) = materials.as_deref_mut() {
        let cu = scene.cursor_pos.map(|p| [p.x.0 / width.max(1) as f32, p.y.0 / height.max(1) as f32]);
        mat_reg.offscreen_mut().prepare_and_step(gpu, &scene.offscreen_passes, cu, scene.fluid_time)?
    } else { 0 };
    gpu.upload_sdf_instances(&batches.all_sdf)?;
    gpu.upload_glyph_instances(&batches.all_glyphs)?;

    let clear_pm_srgb = if scene.backdrop.is_some()
        || scene.window_corner_clip_px > 0.5
        || scene.punch_out_hole.is_some()
    {
        [0.0, 0.0, 0.0, 0.0]
    } else {
        scene
            .clear_color
            .to_premultiplied_linear()
            .to_srgb_premultiplied_array()
    };

    let vp = D3D11_VIEWPORT {
        TopLeftX: 0.0,
        TopLeftY: 0.0,
        Width: width as f32,
        Height: height as f32,
        MinDepth: 0.0,
        MaxDepth: 1.0,
    };

    let mut draw_calls = fluid_dc + offscreen_dc;

    unsafe {
        gpu.context.ClearRenderTargetView(rtv, &clear_pm_srgb);
    }

    // Pass 0 (Optional): 氛围底图与双程高斯模糊缓存 + 清晰底图 Blit（稳态缓存命中仅 1 DrawCall）
    if let Some(ref backdrop) = scene.backdrop {
        let cursor_xy = scene.cursor_pos.map(|p| [p.x.0, p.y.0]);
        draw_calls += backdrop_cache.prepare_and_blit(
            gpu,
            rtv,
            backdrop,
            width,
            height,
            cursor_xy,
            scene.fluid_time,
        )?;
    }

    let blurred_srv = backdrop_cache.blurred_srv_or_dummy(scene.backdrop.is_some());
    let sharp_srv = backdrop_cache.sharp_srv_or_dummy(scene.backdrop.is_some());
    let fluid_srv = backdrop_cache.fluid_sim.current_srv().clone();
    let metaball_cb = backdrop_cache.fluid_sim.metaball_cb().clone();

    unsafe {
        bind_common_pass_state(gpu, rtv, &vp, &metaball_cb);
        // Pass 1: Base SDF & Frosted/Liquid Glass Primitives (1 DrawCall)
        if batches.base_sdf_count > 0 {
            bind_sdf_pipeline(gpu, blurred_srv, sharp_srv, &fluid_srv);
            gpu.context.DrawInstanced(4, batches.base_sdf_count as u32, 0, 0);
            draw_calls += 1;
        }
    }

    // Pass 1.2 (Optional): Base Material Cartridges (0 DC when empty)
    let offscreen_ref = materials.as_deref().map(|m| m.offscreen());
    let (base_mat_dc, base_mat_live) = material_registry::draw_material_layer(
        gpu, rtv, backdrop_cache, batches.material_handle.as_ref(), offscreen_ref, &batches.base_materials,
        scene.backdrop.is_some(), &fluid_srv, &vp, width, height,
    )?;
    draw_calls += base_mat_dc;

    // Pass 1.5 (Optional): 15,000 GPU Solar Wind Particles + Card SDF Bow-Shock Sparks (0 DC when disabled)
    draw_calls += backdrop_cache.solar_wind.step_and_draw(
        gpu, rtv, scene, scene.backdrop.as_ref(), width, height, dpi_scale,
    )?;

    unsafe {
        bind_common_pass_state(gpu, rtv, &vp, &metaball_cb);
        // Pass 2: Base DirectWrite Glyphs & Atlas Icons (1 DrawCall)
        if batches.base_glyph_count > 0 {
            bind_glyph_pipeline(gpu, atlas);
            gpu.context.DrawInstanced(4, batches.base_glyph_count as u32, 0, 0);
            draw_calls += 1;
        }

        // Pass 3: Optional Overlay / F12 Inspector / Live-Refracting Liquid Droplet & Metaball Stage
        if batches.overlay_sdf_count > 0 {
            let live_capture_srv = if batches.overlay_has_liquid_glass {
                let null_srvs: [Option<ID3D11ShaderResourceView>; 3] = [None, None, None];
                gpu.context.PSSetShaderResources(0, Some(&null_srvs));
                gpu.context.OMSetRenderTargets(None, None);
                backdrop_cache.capture_live_scene_from_rtv(gpu, rtv, width, height)?
            } else {
                None
            };

            let (overlay_blurred, overlay_sharp) = if let Some(ref cap_srv) = live_capture_srv {
                globals.fluid_params[2] = 1.0;
                gpu.upload_globals(&globals)?;
                bind_common_pass_state(gpu, rtv, &vp, &metaball_cb);
                (backdrop_cache.blurred_srv_or_dummy(scene.backdrop.is_some()), cap_srv)
            } else {
                (
                    backdrop_cache.blurred_srv_or_dummy(scene.backdrop.is_some()),
                    backdrop_cache.sharp_srv_or_dummy(scene.backdrop.is_some()),
                )
            };

            bind_sdf_pipeline(gpu, overlay_blurred, overlay_sharp, &fluid_srv);
            gpu.context.DrawInstanced(4, batches.overlay_sdf_count as u32, 0, batches.base_sdf_count as u32);
            draw_calls += 1;
        }
    }

    // Pass 3.2 (Optional): Overlay Material Cartridges (supports live-backdrop capture over Base UI!)
    let (overlay_mat_dc, overlay_mat_live) = material_registry::draw_material_layer(
        gpu, rtv, backdrop_cache, batches.material_handle.as_ref(), offscreen_ref, &batches.overlay_materials,
        scene.backdrop.is_some(), &fluid_srv, &vp, width, height,
    )?;
    draw_calls += overlay_mat_dc;

    if !batches.overlay_has_liquid_glass && !base_mat_live && !overlay_mat_live && backdrop_cache.has_live_scene_capture() {
        backdrop_cache.release_live_scene_capture();
    }

    unsafe {
        let ctx = &gpu.context;
        if overlay_mat_dc > 0 {
            bind_common_pass_state(gpu, rtv, &vp, &metaball_cb);
        }
        // Pass 4: Optional Overlay / F12 Inspector Text (0 DrawCalls when closed)
        if batches.overlay_glyph_count > 0 {
            bind_glyph_pipeline(gpu, atlas);
            ctx.DrawInstanced(4, batches.overlay_glyph_count as u32, 0, batches.base_glyph_count as u32);
            draw_calls += 1;
        }

        // 每帧绘制完毕立即解绑 BackBuffer RTV 与 SRV，防止 ResizeBuffers 与 SRV/RTV 绑定冲突
        let null_srvs: [Option<ID3D11ShaderResourceView>; 5] = [None, None, None, None, None];
        ctx.PSSetShaderResources(0, Some(&null_srvs));
        ctx.OMSetRenderTargets(None, None);
    }

    Ok(draw_calls)
}

unsafe fn bind_common_pass_state(
    gpu: &GpuDeviceContext,
    rtv: &ID3D11RenderTargetView,
    vp: &D3D11_VIEWPORT,
    metaball_cb: &windows::Win32::Graphics::Direct3D11::ID3D11Buffer,
) {
    let ctx = &gpu.context;
    ctx.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
    ctx.OMSetBlendState(&gpu.blend_premul, None, 0xFFFF_FFFF);
    ctx.RSSetState(&gpu.rasterizer_state);
    ctx.RSSetViewports(Some(&[*vp]));
    ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
    ctx.VSSetConstantBuffers(0, Some(&[Some(gpu.globals_cb.clone())]));
    ctx.PSSetConstantBuffers(0, Some(&[Some(gpu.globals_cb.clone())]));
    ctx.PSSetConstantBuffers(2, Some(&[Some(metaball_cb.clone())]));
}

unsafe fn bind_sdf_pipeline(
    gpu: &GpuDeviceContext,
    blurred_srv: &ID3D11ShaderResourceView,
    sharp_srv: &ID3D11ShaderResourceView,
    fluid_srv: &ID3D11ShaderResourceView,
) {
    let ctx = &gpu.context;
    ctx.IASetInputLayout(&gpu.sdf_layout);
    let buffers = [Some(gpu.quad_vb.clone()), Some(gpu.sdf_instance_vb.clone())];
    let strides = [core::mem::size_of::<[f32; 2]>() as u32, core::mem::size_of::<SdfInstanceGpu>() as u32];
    let offsets = [0u32, 0u32];
    ctx.IASetVertexBuffers(0, 2, Some(buffers.as_ptr()), Some(strides.as_ptr()), Some(offsets.as_ptr()));
    ctx.VSSetShader(&gpu.sdf_vs, None);
    ctx.PSSetShader(&gpu.sdf_ps, None);
    ctx.PSSetShaderResources(0, Some(&[Some(blurred_srv.clone()), Some(sharp_srv.clone()), Some(fluid_srv.clone())]));
    ctx.PSSetSamplers(0, Some(&[Some(gpu.linear_sampler.clone())]));
}

unsafe fn bind_glyph_pipeline(gpu: &GpuDeviceContext, atlas: &GlyphTextureAtlas) {
    let ctx = &gpu.context;
    ctx.IASetInputLayout(&gpu.glyph_layout);
    let buffers = [Some(gpu.quad_vb.clone()), Some(gpu.glyph_instance_vb.clone())];
    let strides = [core::mem::size_of::<[f32; 2]>() as u32, core::mem::size_of::<GlyphInstanceGpu>() as u32];
    let offsets = [0u32, 0u32];
    ctx.IASetVertexBuffers(0, 2, Some(buffers.as_ptr()), Some(strides.as_ptr()), Some(offsets.as_ptr()));
    ctx.VSSetShader(&gpu.glyph_vs, None);
    ctx.PSSetShader(&gpu.glyph_ps, None);
    ctx.PSSetShaderResources(0, Some(&[Some(atlas.srv.clone())]));
    ctx.PSSetSamplers(0, Some(&[Some(gpu.linear_sampler.clone())]));
}
