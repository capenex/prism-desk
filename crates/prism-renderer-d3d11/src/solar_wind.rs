//! GPU 15,000 颗太阳风粒子系统（`cs_5_0` Curl Noise 磁力线流场 + 玻璃卡片 SDF 自动绕流与电离火花）
//!
//! 严格惰性零开销设计：
//! - 仅当 `aurora_mesh > 0.001 && solar_wind > 0.001 && feature_level >= D3D_FEATURE_LEVEL_11_0` 时按需懒分配显存（~480 KB）；
//! - 关闭或非极光模式立即释放 GPU 缓冲与着色器，确保 `0 VRAM / 0 Dispatch / 0 DrawCall`！

use crate::backdrop_params::SceneBackdrop;
use crate::batcher::{PaintLayer, ScenePrimitiveList};
use crate::device::GpuDeviceContext;
use crate::device_helpers::{
    create_cs, create_dynamic_cb, create_ps, create_vs, upload_dynamic_buffer,
};
use windows::Win32::Graphics::Direct3D::{
    D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP, D3D_FEATURE_LEVEL_11_0,
};
use windows::Win32::Graphics::Direct3D11::*;

pub const SOLAR_WIND_PARTICLE_COUNT: u32 = 15_000;
const SOLAR_WIND_THREAD_GROUP_X: u32 = 64;
const MAX_COLLIDER_CARDS: usize = 16;

const SOLAR_WIND_CS_DXBC: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/solar_wind_cs.cso"));
const SOLAR_WIND_VS_DXBC: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/solar_wind_vs.cso"));
const SOLAR_WIND_PS_DXBC: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/solar_wind_ps.cso"));

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct SolarParticleCpu {
    pos: [f32; 2],
    vel: [f32; 2],
    life: f32,
    seed: f32,
    spark: f32,
    vis: f32,
}

const _: () = assert!(core::mem::size_of::<SolarParticleCpu>() == 32);

#[repr(C)]
#[derive(Debug, Clone, Copy)]
struct SolarWindCbCpu {
    sim_params: [f32; 4],
    wind_params: [f32; 4],
    cursor_info: [f32; 4],
    card_boxes: [[f32; 4]; MAX_COLLIDER_CARDS],
    card_radii: [[f32; 4]; MAX_COLLIDER_CARDS],
    audio_params: [f32; 4],
}

impl Default for SolarWindCbCpu {
    fn default() -> Self {
        Self {
            sim_params: [0.0; 4],
            wind_params: [0.0; 4],
            cursor_info: [0.0; 4],
            card_boxes: [[0.0; 4]; MAX_COLLIDER_CARDS],
            card_radii: [[0.0; 4]; MAX_COLLIDER_CARDS],
            audio_params: [0.0; 4],
        }
    }
}

const _: () = assert!(core::mem::size_of::<SolarWindCbCpu>() == 576);

struct SolarWindRuntime {
    cs: ID3D11ComputeShader,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    cb: ID3D11Buffer,
    _particle_buf: ID3D11Buffer,
    particle_uav: ID3D11UnorderedAccessView,
    particle_srv: ID3D11ShaderResourceView,
    last_time: Option<f32>,
    warmed_up: bool,
}

#[derive(Default)]
pub(crate) struct SolarWindSystem {
    runtime: Option<SolarWindRuntime>,
    dispatch_count: u64,
}

impl SolarWindSystem {
    pub fn is_allocated(&self) -> bool {
        self.runtime.is_some()
    }

    pub fn dispatch_count(&self) -> u64 {
        self.dispatch_count
    }

    pub fn release(&mut self) {
        self.runtime = None;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn step_and_draw(
        &mut self,
        gpu: &GpuDeviceContext,
        rtv: &ID3D11RenderTargetView,
        scene: &ScenePrimitiveList,
        backdrop: Option<&SceneBackdrop>,
        width: u32,
        height: u32,
        dpi_scale: f32,
    ) -> Result<u32, String> {
        let Some(bd) = backdrop else {
            self.release();
            return Ok(0);
        };
        let active = bd.aurora_mesh > 0.001
            && bd.solar_wind > 0.001
            && gpu.feature_level.0 >= D3D_FEATURE_LEVEL_11_0.0;
        if !active {
            self.release();
            return Ok(0);
        }

        let w = width.max(1) as f32;
        let h = height.max(1) as f32;
        let ds = if dpi_scale.is_finite() && dpi_scale > 0.1 {
            dpi_scale
        } else {
            1.5
        };

        if self.runtime.is_none() {
            self.runtime = Some(SolarWindRuntime::create(&gpu.device, w, h, ds)?);
        }
        let rt = self
            .runtime
            .as_mut()
            .ok_or_else(|| "SolarWindRuntime missing after create".to_string())?;

        // Extract up to 16 Base-layer frosted glass cards for automatic SDF bow-shock collision
        let mut cb = SolarWindCbCpu::default();
        let mut card_count = 0usize;
        for rect in &scene.sdf_rects {
            if card_count >= MAX_COLLIDER_CARDS {
                break;
            }
            if rect.layer == PaintLayer::Base
                && rect.glass_strength > 0.01
                && rect.rect.width.0 >= 32.0
                && rect.rect.height.0 >= 32.0
            {
                let hx = rect.rect.width.0 * 0.5;
                let hy = rect.rect.height.0 * 0.5;
                let cx = rect.rect.x.0 + hx;
                let cy = rect.rect.y.0 + hy;
                cb.card_boxes[card_count] = [cx, cy, hx, hy];
                cb.card_radii[card_count] = [
                    rect.radii.top_left.0,
                    rect.radii.top_right.0,
                    rect.radii.bottom_right.0,
                    rect.radii.bottom_left.0,
                ];
                card_count += 1;
            }
        }

        let dt = match rt.last_time {
            Some(prev) => {
                let raw = scene.fluid_time - prev;
                if raw.is_finite() && raw > 0.0 && raw < 0.25 {
                    raw
                } else if raw.abs() <= 0.00001 {
                    0.0
                } else {
                    1.0 / 60.0
                }
            }
            None => 1.0 / 60.0,
        };
        rt.last_time = Some(scene.fluid_time);

        let (cur_x, cur_y, cur_on) = match scene.cursor_pos {
            Some(p) => (p.x.0, p.y.0, 1.0),
            None => (0.0, 0.0, 0.0),
        };
        cb.wind_params = [
            bd.solar_wind.clamp(0.0, 1.5),
            bd.kp_index.clamp(0.0, 1.0),
            bd.aurora_mood.min(2) as f32,
            ds,
        ];
        cb.cursor_info = [cur_x, cur_y, cur_on, card_count as f32];
        cb.audio_params = [bd.audio_pulse.clamp(0.0, 2.0), 0.0, 0.0, 0.0];

        let ctx = &gpu.context;
        let groups_x = SOLAR_WIND_PARTICLE_COUNT.div_ceil(SOLAR_WIND_THREAD_GROUP_X);
        let null_srv: [Option<ID3D11ShaderResourceView>; 1] = [None];
        let null_uav: [Option<ID3D11UnorderedAccessView>; 1] = [None];

        // On first activation, run 10 short warm-up steps so frame 0 / static PNGs already show curved bow-shock trails & card-edge sparks
        let warmup_steps: u32 = if !rt.warmed_up { 10 } else { 0 };
        rt.warmed_up = true;

        unsafe {
            // Unbind SRVs before UAV compute pass to satisfy D3D11 hazard rules
            ctx.VSSetShaderResources(0, Some(&null_srv));
            ctx.CSSetShader(&rt.cs, None);
            ctx.CSSetUnorderedAccessViews(0, 1, Some(&Some(rt.particle_uav.clone())), None);
            ctx.CSSetConstantBuffers(1, Some(&[Some(rt.cb.clone())]));

            for step in 0..warmup_steps {
                let step_t = (scene.fluid_time - (warmup_steps - step) as f32 * (1.0 / 60.0)).max(0.0);
                cb.sim_params = [w, h, 1.0 / 60.0, step_t];
                upload_dynamic_buffer(ctx, &rt.cb, core::slice::from_ref(&cb))?;
                ctx.Dispatch(groups_x, 1, 1);
                self.dispatch_count = self.dispatch_count.saturating_add(1);
            }

            cb.sim_params = [w, h, dt, scene.fluid_time];
            upload_dynamic_buffer(ctx, &rt.cb, core::slice::from_ref(&cb))?;
            ctx.Dispatch(groups_x, 1, 1);
            self.dispatch_count = self.dispatch_count.saturating_add(1);

            // Unbind UAV before binding SRV in vertex shader
            ctx.CSSetUnorderedAccessViews(0, 1, Some(&null_uav[0]), None);
            ctx.CSSetShader(None, None);

            // Draw 15,000 velocity-aligned luminous particles + card-edge ionization sparks
            let vp = D3D11_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: w,
                Height: h,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            };
            ctx.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
            ctx.OMSetBlendState(&gpu.blend_premul, None, 0xFFFF_FFFF);
            ctx.RSSetState(&gpu.rasterizer_state);
            ctx.RSSetViewports(Some(&[vp]));
            ctx.IASetInputLayout(None);
            ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            ctx.VSSetShader(&rt.vs, None);
            ctx.PSSetShader(&rt.ps, None);
            ctx.VSSetConstantBuffers(0, Some(&[Some(gpu.globals_cb.clone())]));
            ctx.VSSetConstantBuffers(1, Some(&[Some(rt.cb.clone())]));
            ctx.PSSetConstantBuffers(0, Some(&[Some(gpu.globals_cb.clone())]));
            ctx.VSSetShaderResources(0, Some(&[Some(rt.particle_srv.clone())]));
            ctx.DrawInstanced(4, SOLAR_WIND_PARTICLE_COUNT, 0, 0);
            ctx.VSSetShaderResources(0, Some(&null_srv));
        }

        Ok(1)
    }
}

impl SolarWindRuntime {
    fn create(device: &ID3D11Device, width: f32, height: f32, dpi_scale: f32) -> Result<Self, String> {
        let cs = create_cs(device, SOLAR_WIND_CS_DXBC)?;
        let vs = create_vs(device, SOLAR_WIND_VS_DXBC)?;
        let ps = create_ps(device, SOLAR_WIND_PS_DXBC)?;
        let cb = create_dynamic_cb(device, core::mem::size_of::<SolarWindCbCpu>())?;

        let count = SOLAR_WIND_PARTICLE_COUNT as usize;
        let mut init = Vec::with_capacity(count);
        for i in 0..count {
            let h1 = hash_u32(i as u32 ^ 0x9E37_79B9);
            let h2 = hash_u32((i as u32).wrapping_mul(0x85EB_CA6B) ^ 0xC2B2_AE35);
            let h3 = hash_u32((i as u32).wrapping_mul(0x27D4_EB2D) ^ 0x1656_67B1);
            let h4 = hash_u32((i as u32).wrapping_mul(0x1B87_3593) ^ 0xA5A5_5A5A);
            init.push(SolarParticleCpu {
                pos: [h1 * width, h2 * height],
                vel: [(52.0 + h3 * 45.0) * dpi_scale, (-14.0 + (h4 - 0.5) * 28.0) * dpi_scale],
                life: h3,
                seed: h4,
                spark: 0.0,
                vis: 1.0,
            });
        }

        let buf_desc = D3D11_BUFFER_DESC {
            ByteWidth: (count * core::mem::size_of::<SolarParticleCpu>()) as u32,
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_UNORDERED_ACCESS.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: D3D11_RESOURCE_MISC_BUFFER_STRUCTURED.0 as u32,
            StructureByteStride: core::mem::size_of::<SolarParticleCpu>() as u32,
        };
        let sub = D3D11_SUBRESOURCE_DATA {
            pSysMem: init.as_ptr() as *const core::ffi::c_void,
            SysMemPitch: 0,
            SysMemSlicePitch: 0,
        };
        let mut particle_buf: Option<ID3D11Buffer> = None;
        unsafe {
            device
                .CreateBuffer(&buf_desc, Some(&sub), Some(&mut particle_buf))
                .map_err(|e| format!("SolarWind CreateBuffer failed: {e}"))?;
        }
        let particle_buf = particle_buf.ok_or_else(|| "SolarWind buffer is None".to_string())?;

        let mut uav_desc = D3D11_UNORDERED_ACCESS_VIEW_DESC {
            Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_UNKNOWN,
            ViewDimension: D3D11_UAV_DIMENSION_BUFFER,
            ..Default::default()
        };
        uav_desc.Anonymous.Buffer = D3D11_BUFFER_UAV {
            FirstElement: 0,
            NumElements: SOLAR_WIND_PARTICLE_COUNT,
            Flags: 0,
        };
        let mut particle_uav: Option<ID3D11UnorderedAccessView> = None;
        unsafe {
            device
                .CreateUnorderedAccessView(&particle_buf, Some(&uav_desc), Some(&mut particle_uav))
                .map_err(|e| format!("SolarWind CreateUAV failed: {e}"))?;
        }
        let particle_uav = particle_uav.ok_or_else(|| "SolarWind UAV is None".to_string())?;

        let mut srv_desc = D3D11_SHADER_RESOURCE_VIEW_DESC {
            Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_UNKNOWN,
            ViewDimension: windows::Win32::Graphics::Direct3D::D3D_SRV_DIMENSION_BUFFER,
            ..Default::default()
        };
        srv_desc.Anonymous.Buffer.Anonymous1.FirstElement = 0;
        srv_desc.Anonymous.Buffer.Anonymous2.NumElements = SOLAR_WIND_PARTICLE_COUNT;
        let mut particle_srv: Option<ID3D11ShaderResourceView> = None;
        unsafe {
            device
                .CreateShaderResourceView(&particle_buf, Some(&srv_desc), Some(&mut particle_srv))
                .map_err(|e| format!("SolarWind CreateSRV failed: {e}"))?;
        }
        let particle_srv = particle_srv.ok_or_else(|| "SolarWind SRV is None".to_string())?;

        Ok(Self {
            cs,
            vs,
            ps,
            cb,
            _particle_buf: particle_buf,
            particle_uav,
            particle_srv,
            last_time: None,
            warmed_up: false,
        })
    }
}

#[inline]
fn hash_u32(mut x: u32) -> f32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    (x as f32) / (u32::MAX as f32)
}
