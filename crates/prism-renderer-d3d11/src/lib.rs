pub mod atlas;
pub mod batcher;
pub mod device;
pub mod headless;
pub mod stage1_contract;
pub mod svg_raster;
pub mod swapchain;
pub mod text_engine;
pub mod wic_image;

pub use atlas::{AtlasEntry, GlyphTextureAtlas, ATLAS_SIZE};
pub use stage1_contract::{
    sanitize_bitmap_atlas_key, AtlasSamplingMode, DecodedPremulImage, GlyphCacheKey,
    PositionedGlyph, SvgRasterSpec,
};
pub use batcher::{
    BitmapSourceData, PaintLayer, PunchOutHole, RasterBitmapPrimitive, RichTextRunPrimitive,
    ScenePrimitiveList, SdfRectPrimitive, SdfSegmentPrimitive, TextRunPrimitive,
};
pub use device::RendererBackend;
pub use headless::{render_headless_png, render_headless_rgba8, save_headless_png};
pub use svg_raster::compute_svg_atlas_key;
pub use text_engine::{DirectWriteTextEngine, FontRole, RichTextSpan, TextSpanStyle};
pub use wic_image::compute_image_atlas_key;

use batcher::CompiledFrameBatches;
use device::{
    is_device_lost_hresult, GlyphInstanceGpu, GpuDeviceContext, SceneGlobalsCpu, SdfInstanceGpu,
};
use prism_math::{PhysicalPx, ScaleFactor, Size};
use swapchain::SurfaceSwapChain;
use windows::Win32::Graphics::Direct3D::D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP;
use windows::Win32::Graphics::Direct3D11::{ID3D11RenderTargetView, D3D11_VIEWPORT};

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
}

pub struct D3d11Renderer {
    raw_hwnd: isize,
    gpu: GpuDeviceContext,
    swapchain: SurfaceSwapChain,
    atlas: GlyphTextureAtlas,
    text_engine: DirectWriteTextEngine,
    batches: CompiledFrameBatches,
    frame_counter: u64,
    force_warp: bool,
    pending_simulated_device_loss: bool,
    device_recovery_count: u32,
    last_draw_calls: u32,
}

impl D3d11Renderer {
    pub fn new(raw_hwnd: isize, physical_size: Size<PhysicalPx>) -> Result<Self, String> {
        let force_warp = device::env_forces_warp();
        let gpu = GpuDeviceContext::create(force_warp)?;
        let w = physical_size.width.0.round().max(1.0) as u32;
        let h = physical_size.height.0.round().max(1.0) as u32;
        let swapchain = SurfaceSwapChain::create_for_window(&gpu.device, raw_hwnd, w, h)?;
        let atlas = GlyphTextureAtlas::create(&gpu.device)?;
        let text_engine = DirectWriteTextEngine::new()?;

        Ok(Self {
            raw_hwnd,
            gpu,
            swapchain,
            atlas,
            text_engine,
            batches: CompiledFrameBatches::default(),
            frame_counter: 0,
            force_warp,
            pending_simulated_device_loss: false,
            device_recovery_count: 0,
            last_draw_calls: 0,
        })
    }

    pub fn text_engine_mut(&mut self) -> &mut DirectWriteTextEngine {
        &mut self.text_engine
    }

    pub fn resize(&mut self, physical_size: Size<PhysicalPx>) -> Result<(), String> {
        if physical_size.width.0 < 1.0 || physical_size.height.0 < 1.0 {
            return Ok(());
        }
        let w = physical_size.width.0.round().clamp(1.0, 16384.0) as u32;
        let h = physical_size.height.0.round().clamp(1.0, 16384.0) as u32;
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
        self.batches.compile(
            scene,
            scale,
            self.frame_counter,
            &self.gpu,
            &mut self.atlas,
            &mut self.text_engine,
        );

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

        let draw_calls = execute_passes_on_rtv(
            &mut self.gpu,
            &rtv,
            &self.atlas,
            scene,
            &self.batches,
            w,
            h,
        )?;

        let hr = self.swapchain.present(vsync);
        if hr.is_err() && is_device_lost_hresult(hr) {
            // 遭遇显卡休眠唤醒 / 驱动重启 DEVICE_REMOVED：100ms 内自愈重建并立即补绘当前帧！
            self.recover_from_device_loss(w, h)?;
            self.batches.compile(
                scene,
                scale,
                self.frame_counter,
                &self.gpu,
                &mut self.atlas,
                &mut self.text_engine,
            );
            if let Some(new_rtv) = self.swapchain.rtv.clone() {
                let retry_dc = execute_passes_on_rtv(
                    &mut self.gpu,
                    &new_rtv,
                    &self.atlas,
                    scene,
                    &self.batches,
                    w,
                    h,
                )?;
                let _ = self.swapchain.present(vsync);
                self.last_draw_calls = retry_dc;
                return Ok(retry_dc);
            }
        }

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
        }
    }

    fn recover_from_device_loss(&mut self, w: u32, h: u32) -> Result<(), String> {
        self.rebuild_pipeline(w, h)?;
        self.device_recovery_count = self.device_recovery_count.saturating_add(1);
        Ok(())
    }

    fn rebuild_pipeline(&mut self, w: u32, h: u32) -> Result<(), String> {
        // 先显式解绑释放旧交换链持有的 DirectComposition HWND Target 并清空旧 Context 引用，防止驱动资源堆积与同 HWND AccessDenied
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
        self.gpu = new_gpu;
        self.swapchain = new_swapchain;
        self.atlas = new_atlas;
        Ok(())
    }
}

pub(crate) fn execute_passes_on_rtv(
    gpu: &mut GpuDeviceContext,
    rtv: &ID3D11RenderTargetView,
    atlas: &GlyphTextureAtlas,
    scene: &ScenePrimitiveList,
    batches: &CompiledFrameBatches,
    width: u32,
    height: u32,
) -> Result<u32, String> {
    let hole_ltrb = scene
        .punch_out_hole
        .map(|h| h.rect.to_ltrb_array())
        .unwrap_or([0.0; 4]);
    let hole_params = scene
        .punch_out_hole
        .map(|h| [h.radius.0, 1.0, 0.0, 0.0])
        .unwrap_or([0.0; 4]);

    let globals = SceneGlobalsCpu {
        viewport_size: [width as f32, height as f32],
        window_corner_radius: scene.window_corner_clip_px,
        enable_srgb_manual_encode: 1.0,
        punch_hole_ltrb: hole_ltrb,
        punch_hole_params: hole_params,
    };
    gpu.upload_globals(&globals)?;
    gpu.upload_sdf_instances(&batches.all_sdf)?;
    gpu.upload_glyph_instances(&batches.all_glyphs)?;

    let clear_pm_srgb = if scene.window_corner_clip_px > 0.5 || scene.punch_out_hole.is_some() {
        // 当存在局部透明孔洞或 Win10 外圆角遮罩时，底缓冲清为全透明 (0,0,0,0)，由首枚背景 SDF 矩形精确控形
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

    let mut draw_calls = 0u32;

    unsafe {
        let ctx = &gpu.context;
        ctx.ClearRenderTargetView(rtv, &clear_pm_srgb);
        ctx.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
        ctx.OMSetBlendState(&gpu.blend_premul, None, 0xFFFF_FFFF);
        ctx.RSSetState(&gpu.rasterizer_state);
        ctx.RSSetViewports(Some(&[vp]));
        ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
        ctx.VSSetConstantBuffers(0, Some(&[Some(gpu.globals_cb.clone())]));
        ctx.PSSetConstantBuffers(0, Some(&[Some(gpu.globals_cb.clone())]));

        // Pass 1: Base SDF Primitives (1 DrawCall)
        if batches.base_sdf_count > 0 {
            bind_sdf_pipeline(gpu);
            ctx.DrawInstanced(4, batches.base_sdf_count as u32, 0, 0);
            draw_calls += 1;
        }

        // Pass 2: Base DirectWrite Glyphs & Atlas Icons (1 DrawCall)
        if batches.base_glyph_count > 0 {
            bind_glyph_pipeline(gpu, atlas);
            ctx.DrawInstanced(4, batches.base_glyph_count as u32, 0, 0);
            draw_calls += 1;
        }

        // Pass 3: Optional Overlay / F12 Inspector SDF (0 DrawCalls when closed, 1 when open)
        if batches.overlay_sdf_count > 0 {
            bind_sdf_pipeline(gpu);
            ctx.DrawInstanced(
                4,
                batches.overlay_sdf_count as u32,
                0,
                batches.base_sdf_count as u32,
            );
            draw_calls += 1;
        }

        // Pass 4: Optional Overlay / F12 Inspector Text (0 DrawCalls when closed, 1 when open)
        if batches.overlay_glyph_count > 0 {
            bind_glyph_pipeline(gpu, atlas);
            ctx.DrawInstanced(
                4,
                batches.overlay_glyph_count as u32,
                0,
                batches.base_glyph_count as u32,
            );
            draw_calls += 1;
        }

        // 每帧绘制完毕立即解绑 BackBuffer RTV 与 Atlas SRV，确保后续 ResizeBuffers 引用计数为 0 且无 SRV/RTV 绑定冲突
        let null_srvs: [Option<windows::Win32::Graphics::Direct3D11::ID3D11ShaderResourceView>; 1] =
            [None];
        ctx.PSSetShaderResources(0, Some(&null_srvs));
        ctx.OMSetRenderTargets(None, None);
    }

    Ok(draw_calls)
}

unsafe fn bind_sdf_pipeline(gpu: &GpuDeviceContext) {
    let ctx = &gpu.context;
    ctx.IASetInputLayout(&gpu.sdf_layout);
    let buffers = [Some(gpu.quad_vb.clone()), Some(gpu.sdf_instance_vb.clone())];
    let strides = [
        core::mem::size_of::<[f32; 2]>() as u32,
        core::mem::size_of::<SdfInstanceGpu>() as u32,
    ];
    let offsets = [0u32, 0u32];
    ctx.IASetVertexBuffers(0, 2, Some(buffers.as_ptr()), Some(strides.as_ptr()), Some(offsets.as_ptr()));
    ctx.VSSetShader(&gpu.sdf_vs, None);
    ctx.PSSetShader(&gpu.sdf_ps, None);
}

unsafe fn bind_glyph_pipeline(gpu: &GpuDeviceContext, atlas: &GlyphTextureAtlas) {
    let ctx = &gpu.context;
    ctx.IASetInputLayout(&gpu.glyph_layout);
    let buffers = [
        Some(gpu.quad_vb.clone()),
        Some(gpu.glyph_instance_vb.clone()),
    ];
    let strides = [
        core::mem::size_of::<[f32; 2]>() as u32,
        core::mem::size_of::<GlyphInstanceGpu>() as u32,
    ];
    let offsets = [0u32, 0u32];
    ctx.IASetVertexBuffers(0, 2, Some(buffers.as_ptr()), Some(strides.as_ptr()), Some(offsets.as_ptr()));
    ctx.VSSetShader(&gpu.glyph_vs, None);
    ctx.PSSetShader(&gpu.glyph_ps, None);
    ctx.PSSetShaderResources(0, Some(&[Some(atlas.srv.clone())]));
    ctx.PSSetSamplers(0, Some(&[Some(gpu.linear_sampler.clone())]));
}

#[cfg(test)]
mod tests {
    use super::*;
    use prism_math::{Color, LogicalPx, Point, Rect};

    #[test]
    fn f12_high_frequency_churn_and_atlas_overflow_keep_glyphs_rock_solid() {
        let gpu = GpuDeviceContext::create(true).expect("Create WARP GPU");
        let mut atlas = GlyphTextureAtlas::create(&gpu.device).expect("Create 2048x2048 Atlas");
        let mut text_engine = DirectWriteTextEngine::new().expect("Create DirectWrite engine");
        let mut batches = CompiledFrameBatches::default();
        let scale = ScaleFactor::new(1.5); // 150% DPI (144 DPI)
        let clip = Rect::<PhysicalPx>::from_xywh(0.0, 0.0, 1860.0, 1200.0);

        let build_scene = |frame: u64| -> ScenePrimitiveList {
            let mut scene = ScenePrimitiveList {
                clear_color: Color::from_rgba8(241, 245, 249, 255),
                ..Default::default()
            };

            // 36 static Base UI text runs across window
            for i in 0..36usize {
                scene.texts.push(TextRunPrimitive {
                    layer: PaintLayer::Base,
                    origin: Point::new(
                        PhysicalPx(24.0),
                        PhysicalPx(20.0 + (i as f32) * 28.0),
                    ),
                    clip,
                    text: format!("Prism Static Label #{i:02} · 引擎静态基准文本锚点验证"),
                    font_role: FontRole::UiRegular,
                    logical_font_size: LogicalPx(13.5),
                    color: Color::from_rgba8(15, 23, 42, 255),
                    max_logical_width: Some(LogicalPx(520.0)),
                    ellipsis: true,
                });
            }

            // 8 high-frequency dynamic F12 HUD Overlay text runs changing every single frame
            for h in 0..8usize {
                scene.texts.push(TextRunPrimitive {
                    layer: PaintLayer::Overlay,
                    origin: Point::new(
                        PhysicalPx(1260.0),
                        PhysicalPx(90.0 + (h as f32) * 30.0),
                    ),
                    clip,
                    text: format!(
                        "F12 HUD Dynamic Telemetry [Line {h}] :: Frame #{frame:06} | {:.3} ms | {:.2}%",
                        0.15 + ((frame % 97) as f32) * 0.007,
                        ((frame * 13 + h as u64) % 1000) as f32 * 0.1
                    ),
                    font_role: FontRole::Mono,
                    logical_font_size: LogicalPx(12.0),
                    color: Color::from_rgba8(226, 232, 240, 255),
                    max_logical_width: Some(LogicalPx(360.0)),
                    ellipsis: true,
                });
            }
            scene
        };

        // Snapshot frame 1 rendered pixels of static Base text area on the SAME persistent pipeline!
        let rt_w = 900u32;
        let rt_h = 320u32;
        let rt_desc = windows::Win32::Graphics::Direct3D11::D3D11_TEXTURE2D_DESC {
            Width: rt_w,
            Height: rt_h,
            MipLevels: 1,
            ArraySize: 1,
            Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: windows::Win32::Graphics::Direct3D11::D3D11_USAGE_DEFAULT,
            BindFlags: windows::Win32::Graphics::Direct3D11::D3D11_BIND_RENDER_TARGET.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let staging_desc = windows::Win32::Graphics::Direct3D11::D3D11_TEXTURE2D_DESC {
            Usage: windows::Win32::Graphics::Direct3D11::D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: windows::Win32::Graphics::Direct3D11::D3D11_CPU_ACCESS_READ.0 as u32,
            ..rt_desc
        };
        let (rt_tex, rtv, staging_tex) = unsafe {
            let mut rt = None;
            gpu.device.CreateTexture2D(&rt_desc, None, Some(&mut rt)).unwrap();
            let rt = rt.unwrap();
            let mut rtv = None;
            gpu.device.CreateRenderTargetView(&rt, None, Some(&mut rtv)).unwrap();
            let mut st = None;
            gpu.device.CreateTexture2D(&staging_desc, None, Some(&mut st)).unwrap();
            (rt, rtv.unwrap(), st.unwrap())
        };

        let render_and_read = |gpu: &mut GpuDeviceContext,
                                   atlas: &mut GlyphTextureAtlas,
                                   text_engine: &mut DirectWriteTextEngine,
                                   batches: &mut CompiledFrameBatches,
                                   frame: u64|
         -> Vec<u8> {
            let sc = build_scene(frame);
            batches.compile(&sc, scale, frame, gpu, atlas, text_engine);
            execute_passes_on_rtv(gpu, &rtv, atlas, &sc, batches, rt_w, rt_h).unwrap();
            let mut out = vec![0u8; (rt_w * rt_h * 4) as usize];
            unsafe {
                gpu.context.CopyResource(&staging_tex, &rt_tex);
                let mut mapped = windows::Win32::Graphics::Direct3D11::D3D11_MAPPED_SUBRESOURCE::default();
                gpu.context
                    .Map(&staging_tex, 0, windows::Win32::Graphics::Direct3D11::D3D11_MAP_READ, 0, Some(&mut mapped))
                    .unwrap();
                let base = mapped.pData as *const u8;
                let pitch = mapped.RowPitch as usize;
                for y in 0..(rt_h as usize) {
                    let s = core::slice::from_raw_parts(base.add(y * pitch), (rt_w as usize) * 4);
                    out[y * (rt_w as usize) * 4..(y + 1) * (rt_w as usize) * 4].copy_from_slice(s);
                }
                gpu.context.Unmap(&staging_tex, 0);
            }
            out
        };

        let mut gpu = gpu;
        let pixels_f1 = render_and_read(&mut gpu, &mut atlas, &mut text_engine, &mut batches, 1);
        let expected_base_glyphs = batches.base_glyph_count;
        assert!(
            expected_base_glyphs >= 500,
            "Per-glyph path must emit individual glyph instances across 36 lines (got {expected_base_glyphs})"
        );
        assert!(
            batches.overlay_glyph_count >= 100,
            "Overlay HUD must emit individual glyph instances (got {})",
            batches.overlay_glyph_count
        );

        let occ_after_warmup = atlas.occupancy_ratio();
        // Phase A: Stress 1,000 continuous dynamic F12 frames — per-glyph cache must achieve < 5% occupancy & 0 overflows!
        for frame in 2..=1000u64 {
            let scene = build_scene(frame);
            batches.compile(&scene, scale, frame, &gpu, &mut atlas, &mut text_engine);

            assert_eq!(
                batches.base_glyph_count, expected_base_glyphs,
                "Frame {frame} changed static Base glyph count"
            );
            assert!(
                batches.overlay_glyph_count >= 100,
                "Frame {frame} lost Overlay glyphs"
            );
            assert!(
                atlas.occupancy_ratio() < 0.05,
                "Per-glyph Atlas occupancy exceeded 5% SLA at frame {frame}: {:.3}%",
                atlas.occupancy_ratio() * 100.0
            );
        }
        // After digits 0..9 warm up in early frames, occupancy settles completely
        let settled_occ = atlas.occupancy_ratio();
        assert!(
            settled_occ >= occ_after_warmup && settled_occ < 0.05,
            "Settled per-glyph occupancy must stay < 5% (got {:.3}%)",
            settled_occ * 100.0
        );

        // Phase B: Explicitly exercise full-atlas atomic repack under heavy bitmap churn and verify 0 pixel drift
        let dummy_tile = std::sync::Arc::<[u8]>::from(vec![128u8; 256 * 256 * 4]);
        let mut reset_count = 0u32;
        let mut prev_occ = atlas.occupancy_ratio();
        for burst in 0..70u64 {
            let mut scene = build_scene(1000 + burst);
            scene.bitmaps.push(RasterBitmapPrimitive {
                layer: PaintLayer::Overlay,
                cache_key: sanitize_bitmap_atlas_key(0x5000_0000 + burst),
                dst_rect: Rect::<PhysicalPx>::from_xywh(1400.0, 600.0, 64.0, 64.0),
                clip,
                color_pm: [1.0; 4],
                source: BitmapSourceData::RawRgba8 {
                    width_px: 256,
                    height_px: 256,
                    pixels: dummy_tile.clone(),
                    sampling_mode: AtlasSamplingMode::PremultipliedRgba,
                },
            });
            batches.compile(&scene, scale, 1000 + burst, &gpu, &mut atlas, &mut text_engine);
            let occ = atlas.occupancy_ratio();
            if occ < prev_occ {
                reset_count += 1;
                execute_passes_on_rtv(&mut gpu, &rtv, &atlas, &scene, &batches, rt_w, rt_h).unwrap();
            }
            prev_occ = occ;
        }

        assert!(
            reset_count >= 1,
            "Synthetic 256x256 bitmap burst must exercise full-atlas atomic repack"
        );

        let pixels_after = render_and_read(&mut gpu, &mut atlas, &mut text_engine, &mut batches, 1100);
        let mut major_diff_px = 0usize;
        let mut max_channel_delta = 0u8;
        let mut first_diff = None;
        for p in 0..((rt_w * rt_h) as usize) {
            let a = &pixels_f1[p * 4..p * 4 + 4];
            let b = &pixels_after[p * 4..p * 4 + 4];
            let d = (0..4)
                .map(|c| a[c].abs_diff(b[c]))
                .max()
                .unwrap_or(0);
            if d > max_channel_delta {
                max_channel_delta = d;
            }
            if d > 2 {
                major_diff_px += 1;
                if first_diff.is_none() {
                    first_diff = Some((p as u32 % rt_w, p as u32 / rt_w, [a[0], a[1], a[2], a[3]], [b[0], b[1], b[2], b[3]]));
                }
            }
        }
        assert_eq!(
            major_diff_px, 0,
            "Static Base UI text corrupted at {major_diff_px} pixels (max_delta={max_channel_delta}) after {reset_count} atlas resets! First diff: {first_diff:?}"
        );
    }

    #[test]
    fn stage1_end_to_end_batcher_draw_calls_and_atlas_sla() {
        let mut gpu = GpuDeviceContext::create(true).expect("Create WARP GPU");
        let mut atlas = GlyphTextureAtlas::create(&gpu.device).expect("Create Atlas");
        let mut text_engine = DirectWriteTextEngine::new().expect("Create DirectWrite");
        let mut batches = CompiledFrameBatches::default();
        let scale = ScaleFactor::new(1.25);
        let clip = Rect::<PhysicalPx>::from_xywh(0.0, 0.0, 800.0, 600.0);

        // Build minimal valid 2x2 32-bit uncompressed BMP for WIC decode channel
        let mut bmp_bytes = Vec::with_capacity(70);
        bmp_bytes.extend_from_slice(b"BM");
        bmp_bytes.extend_from_slice(&(70u32).to_le_bytes());
        bmp_bytes.extend_from_slice(&0u32.to_le_bytes());
        bmp_bytes.extend_from_slice(&(54u32).to_le_bytes());
        bmp_bytes.extend_from_slice(&(40u32).to_le_bytes());
        bmp_bytes.extend_from_slice(&(2i32).to_le_bytes());
        bmp_bytes.extend_from_slice(&(-2i32).to_le_bytes());
        bmp_bytes.extend_from_slice(&(1u16).to_le_bytes());
        bmp_bytes.extend_from_slice(&(32u16).to_le_bytes());
        bmp_bytes.extend_from_slice(&0u32.to_le_bytes());
        bmp_bytes.extend_from_slice(&(16u32).to_le_bytes());
        bmp_bytes.extend_from_slice(&2835i32.to_le_bytes());
        bmp_bytes.extend_from_slice(&2835i32.to_le_bytes());
        bmp_bytes.extend_from_slice(&0u32.to_le_bytes());
        bmp_bytes.extend_from_slice(&0u32.to_le_bytes());
        for _ in 0..4 {
            bmp_bytes.extend_from_slice(&[199, 132, 2, 255]); // BGRA glacier blue
        }

        let svg_xml = r##"<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9" fill="#0284C7"/><path d="M8 12l3 3 5-6" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round"/></svg>"##;
        let svg_spec = SvgRasterSpec {
            target_width_px: 32,
            target_height_px: 32,
            tint_rgba: None,
        };

        let mut scene = ScenePrimitiveList {
            clear_color: Color::WHITE,
            ..Default::default()
        };
        scene.sdf_rects.push(SdfRectPrimitive {
            layer: PaintLayer::Base,
            rect: Rect::<PhysicalPx>::from_xywh(10.0, 10.0, 400.0, 200.0),
            clip,
            radii: prism_math::Corners::<PhysicalPx>::ZERO,
            fill_top: Color::WHITE,
            fill_bottom: Color::WHITE,
            border_color: Color::from_rgba8(203, 213, 225, 255),
            border_width: PhysicalPx(1.0),
            shadow_color: Color::TRANSPARENT,
            shadow_blur: PhysicalPx::ZERO,
            shadow_offset_y: PhysicalPx::ZERO,
            immune_to_punch_hole: false,
        });
        scene.texts.push(TextRunPrimitive {
            layer: PaintLayer::Base,
            origin: Point::new(PhysicalPx(24.0), PhysicalPx(28.0)),
            clip,
            text: "Prism Stage 1 彩色混排 🚀 ✨ 🎨 ⚡".to_string(),
            font_role: FontRole::UiSemibold,
            logical_font_size: LogicalPx(15.0),
            color: Color::from_rgba8(15, 23, 42, 255),
            max_logical_width: Some(LogicalPx(360.0)),
            ellipsis: false,
        });
        scene.bitmaps.push(RasterBitmapPrimitive {
            layer: PaintLayer::Base,
            cache_key: compute_image_atlas_key(&bmp_bytes, Some((24, 24))),
            dst_rect: Rect::<PhysicalPx>::from_xywh(24.0, 72.0, 24.0, 24.0),
            clip,
            color_pm: [1.0; 4],
            source: BitmapSourceData::EncodedBytes {
                bytes: bmp_bytes.into(),
                target_size_px: Some((24, 24)),
            },
        });
        scene.bitmaps.push(RasterBitmapPrimitive {
            layer: PaintLayer::Base,
            cache_key: compute_svg_atlas_key(svg_xml, &svg_spec),
            dst_rect: Rect::<PhysicalPx>::from_xywh(60.0, 68.0, 32.0, 32.0),
            clip,
            color_pm: [1.0; 4],
            source: BitmapSourceData::InlineSvg {
                svg_xml: svg_xml.into(),
                spec: svg_spec,
            },
        });

        let rt_desc = windows::Win32::Graphics::Direct3D11::D3D11_TEXTURE2D_DESC {
            Width: 800,
            Height: 600,
            MipLevels: 1,
            ArraySize: 1,
            Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: windows::Win32::Graphics::Direct3D11::D3D11_USAGE_DEFAULT,
            BindFlags: windows::Win32::Graphics::Direct3D11::D3D11_BIND_RENDER_TARGET.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let rtv = unsafe {
            let mut rt = None;
            gpu.device.CreateTexture2D(&rt_desc, None, Some(&mut rt)).unwrap();
            let mut rtv = None;
            gpu.device.CreateRenderTargetView(&rt.unwrap(), None, Some(&mut rtv)).unwrap();
            rtv.unwrap()
        };

        batches.compile(&scene, scale, 1, &gpu, &mut atlas, &mut text_engine);
        let dc_base = execute_passes_on_rtv(&mut gpu, &rtv, &atlas, &scene, &batches, 800, 600).unwrap();
        assert_eq!(dc_base, 2, "Normal Base frame with SDF + Text + Emoji + WIC + SVG must be 2 DrawCalls");
        assert!(atlas.occupancy_ratio() < 0.05, "Atlas occupancy must be < 5%");
        assert!(
            batches.all_glyphs.iter().any(|g| (g.params[0] - 2.0).abs() < 0.01),
            "Must emit PremultipliedRgba (mode 2.0) instances for WIC/SVG/Color glyphs"
        );

        // Add F12 Overlay SDF + Text and verify 4 DrawCalls
        scene.sdf_rects.push(SdfRectPrimitive {
            layer: PaintLayer::Overlay,
            ..scene.sdf_rects[0]
        });
        scene.texts.push(TextRunPrimitive {
            layer: PaintLayer::Overlay,
            origin: Point::new(PhysicalPx(420.0), PhysicalPx(28.0)),
            clip,
            text: "F12 HUD Overlay".to_string(),
            font_role: FontRole::Mono,
            logical_font_size: LogicalPx(12.0),
            color: Color::WHITE,
            max_logical_width: None,
            ellipsis: false,
        });
        batches.compile(&scene, scale, 2, &gpu, &mut atlas, &mut text_engine);
        let dc_overlay = execute_passes_on_rtv(&mut gpu, &rtv, &atlas, &scene, &batches, 800, 600).unwrap();
        assert_eq!(dc_overlay, 4, "Frame with F12 Overlay must be 4 DrawCalls (<= 4 SLA)");
    }

    #[test]
    fn dcomp_swapchain_resize_storm_and_warp_toggle_zero_spurious_device_rebuilds() {
        use windows::core::PCWSTR;
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassExW, WNDCLASSEXW,
            WS_EX_NOREDIRECTIONBITMAP, WS_POPUP,
        };

        unsafe extern "system" fn test_wnd_proc(
            hwnd: HWND,
            msg: u32,
            wp: WPARAM,
            lp: LPARAM,
        ) -> LRESULT {
            DefWindowProcW(hwnd, msg, wp, lp)
        }

        unsafe {
            let hinst = GetModuleHandleW(None).expect("GetModuleHandleW");
            let cls: Vec<u16> = "PrismSwapChainResizeStormTest\0".encode_utf16().collect();
            let wc = WNDCLASSEXW {
                cbSize: core::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(test_wnd_proc),
                hInstance: hinst.into(),
                lpszClassName: PCWSTR(cls.as_ptr()),
                ..Default::default()
            };
            let _ = RegisterClassExW(&wc);
            let hwnd = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP,
                PCWSTR(cls.as_ptr()),
                PCWSTR(cls.as_ptr()),
                WS_POPUP,
                50,
                50,
                1860,
                1200,
                None,
                None,
                Some(hinst.into()),
                None,
            )
            .expect("CreateWindowExW");

            let init_sz = Size::new(PhysicalPx(1860.0), PhysicalPx(1200.0));
            let mut renderer =
                D3d11Renderer::new(hwnd.0 as isize, init_sz).expect("D3d11Renderer::new");
            let scale = ScaleFactor::new(1.5);

            let mut scene = ScenePrimitiveList {
                clear_color: Color::from_rgba8(241, 245, 249, 255),
                ..Default::default()
            };
            scene.sdf_rects.push(SdfRectPrimitive {
                layer: PaintLayer::Base,
                rect: Rect::<PhysicalPx>::from_xywh(0.0, 0.0, 1860.0, 1200.0),
                clip: Rect::<PhysicalPx>::from_xywh(0.0, 0.0, 2400.0, 1600.0),
                radii: prism_math::Corners::<PhysicalPx>::ZERO,
                fill_top: Color::WHITE,
                fill_bottom: Color::WHITE,
                border_color: Color::BLACK,
                border_width: PhysicalPx(1.0),
                shadow_color: Color::TRANSPARENT,
                shadow_blur: PhysicalPx::ZERO,
                shadow_offset_y: PhysicalPx::ZERO,
                immune_to_punch_hole: false,
            });

            // Frame 1 binds RTV via OMSetRenderTargets
            renderer
                .render_scene(&scene, init_sz, scale, false)
                .expect("initial render");

            // Hammer 250 resize + render cycles (including 0x0 minimized & exact crash size 1933x1405!)
            for step in 0..250u32 {
                let (w, h) = if step == 0 {
                    (1933.0, 1405.0)
                } else if step % 25 == 0 {
                    (0.0, 0.0)
                } else {
                    (960.0 + (step * 7 % 1100) as f32, 620.0 + (step * 5 % 820) as f32)
                };
                let sz = Size::new(PhysicalPx(w), PhysicalPx(h));
                renderer.resize(sz).expect("resize must succeed cleanly");
                renderer
                    .render_scene(&scene, sz, scale, false)
                    .expect("render after resize");
            }

            assert_eq!(
                renderer.telemetry().device_recovery_count,
                0,
                "ResizeBuffers must succeed in-place with ZERO spurious D3D11CreateDevice rebuilds!"
            );

            // Also verify repeated WARP <-> Hardware toggles and simulated device-loss recoveries
            for _ in 0..6 {
                renderer.toggle_warp_backend().expect("toggle warp");
                renderer
                    .render_scene(&scene, init_sz, scale, false)
                    .expect("render after backend toggle");
                renderer.trigger_simulated_device_removed();
                renderer
                    .render_scene(&scene, init_sz, scale, false)
                    .expect("render after device loss recovery");
            }
            assert_eq!(renderer.telemetry().device_recovery_count, 6);

            let _ = DestroyWindow(hwnd);
        }
    }
}
