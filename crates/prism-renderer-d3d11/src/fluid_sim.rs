//! GPU 真·二维阻尼波动方程 + 交互式冷凝水雾蒸发场（128×128 R16G16B16A16_FLOAT 乒乓场，总显存 256 KB）
//! 以及 Smooth-Min 动态水滴拓扑常量缓冲（`cbuffer MetaballFieldCb : register(b2)`）。
//!
//! - 严格按需懒分配：普通应用不启用 `FluidFieldInput` 时 `targets == None`，0 额外显存、0 额外 DrawCall；
//! - 启用时每帧仅 1 次 128×128 全屏三角形 PS 步进，WARP 软光栅与所有 D3D11 硬件全兼容。

use crate::device::GpuDeviceContext;
use crate::device_helpers::{
    create_dummy_1x1_srv, create_dynamic_cb, create_opaque_blend_state, create_ps, create_vs,
    upload_dynamic_buffer,
};
use windows::Win32::Graphics::Direct3D::D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_SAMPLE_DESC,
};

const FULLSCREEN_VS_DXBC: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/backdrop_vs.cso"));
const FLUID_SIM_PS_DXBC: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/fluid_sim_ps.cso"));

/// 乒乓物理场分辨率（128×128 × 8B × 2 = 256 KB）
pub const FLUID_GRID_SIZE: u32 = 128;

/// 单场景 Smooth-Min 隐式水滴/微珠最大数量
pub const MAX_METABALLS: usize = 6;

/// 2D 乒乓物理场求解模式：阻尼波动冷凝水雾 vs 宣纸纤维各向异性毛细渗墨
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u32)]
pub enum FluidSimMode {
    #[default]
    WaveCondensation = 0,
    InkCapillary = 1,
}

/// 每帧向 GPU 2D 物理场注入的控制参数（默认向后兼容 WaveCondensation）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FluidFieldInput {
    pub enabled: bool,
    pub dt_secs: f32,
    /// 指针归一化视口 UV `(0..1, 0..1)`
    pub pointer_uv: Option<[f32; 2]>,
    /// 指针归一化移动速度（`0..2`）
    pub pointer_speed: f32,
    /// 单帧点状波动冲量 / 宣纸滴墨注入位置 UV `(0..1, 0..1)`
    pub impulse_uv: Option<[f32; 2]>,
    /// 冲量 / 滴墨强度（波动模式 `0.6..=2.0`，宣纸模式 `0.4..=2.5`）
    pub impulse_strength: f32,
    /// 冲量 / 墨滴高斯半径（UV 空间，默认约 `0.032`）
    pub impulse_radius_uv: f32,
    /// 冷凝水雾强度或宣纸落笔供墨强度（`0.0..=1.5`）
    pub fog_strength: f32,
    /// 置 `true` 时本帧清空物理场（宣纸模式即换新宣纸）
    pub clear: bool,
    /// 物理场求解模式（默认 `WaveCondensation`）
    pub sim_mode: FluidSimMode,
    /// 宣纸润度 / 毛细扩散强度（`0.0..=2.0`，仅 `InkCapillary` 生效）
    pub ink_wetness: f32,
    /// 宣纸干墨沉淀速率（`0.05..=2.5`，仅 `InkCapillary` 生效）
    pub ink_dry_rate: f32,
    /// 墨色掩码（`0.0` 徽墨浓黑，`1.0` 朱砂印泥红，仅 `InkCapillary` 生效）
    pub ink_tint: f32,
}

impl Default for FluidFieldInput {
    fn default() -> Self {
        Self {
            enabled: false,
            dt_secs: 1.0 / 60.0,
            pointer_uv: None,
            pointer_speed: 0.0,
            impulse_uv: None,
            impulse_strength: 0.0,
            impulse_radius_uv: 0.032,
            fog_strength: 0.85,
            clear: false,
            sim_mode: FluidSimMode::WaveCondensation,
            ink_wetness: 0.95,
            ink_dry_rate: 0.42,
            ink_tint: 0.0,
        }
    }
}

/// 单颗隐式 Smooth-Min 水滴/胶囊/微珠（物理像素坐标）
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MetaballOrb {
    pub center_px: [f32; 2],
    pub radius_px: [f32; 2],
}

/// Smooth-Min 多水滴 / 磁流体隐式拓扑场参数（透传至 `cbuffer MetaballFieldCb : register(b2)`）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MetaballFieldSpec {
    pub count: u32,
    pub smooth_k_px: f32,
    pub tension: f32,
    /// 磁流体 3D Rosensweig 尖刺起伏强度（`0.0..=2.5`，写入 `metaball_meta.w`）
    pub ferrofluid_spike_amp: f32,
    pub orbs: [MetaballOrb; MAX_METABALLS],
}

impl Default for MetaballFieldSpec {
    fn default() -> Self {
        Self {
            count: 0,
            smooth_k_px: 48.0,
            tension: 0.0,
            ferrofluid_spike_amp: 0.0,
            orbs: [MetaballOrb::default(); MAX_METABALLS],
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct FluidSimCbCpu {
    sim_params: [f32; 4],
    pointer_params: [f32; 4],
    impulse_params: [f32; 4],
    fog_params: [f32; 4],
    mode_params: [f32; 4],
}

const _: () = assert!(core::mem::size_of::<FluidSimCbCpu>() == 80);

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct MetaballFieldCbCpu {
    metaball_meta: [f32; 4],
    metaball_orbs: [[f32; 4]; MAX_METABALLS],
}

const _: () = assert!(core::mem::size_of::<MetaballFieldCbCpu>() == 112);

struct FluidTarget {
    #[cfg_attr(not(test), allow(dead_code))]
    tex: ID3D11Texture2D,
    rtv: ID3D11RenderTargetView,
    srv: ID3D11ShaderResourceView,
}

impl FluidTarget {
    fn create(device: &ID3D11Device) -> Result<Self, String> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: FLUID_GRID_SIZE,
            Height: FLUID_GRID_SIZE,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let mut tex: Option<ID3D11Texture2D> = None;
        let mut rtv: Option<ID3D11RenderTargetView> = None;
        let mut srv: Option<ID3D11ShaderResourceView> = None;
        unsafe {
            device
                .CreateTexture2D(&desc, None, Some(&mut tex))
                .map_err(|e| format!("FluidTarget CreateTexture2D failed: {e}"))?;
            let tex = tex.ok_or_else(|| "FluidTarget texture is None".to_string())?;
            device
                .CreateRenderTargetView(&tex, None, Some(&mut rtv))
                .map_err(|e| format!("FluidTarget CreateRTV failed: {e}"))?;
            device
                .CreateShaderResourceView(&tex, None, Some(&mut srv))
                .map_err(|e| format!("FluidTarget CreateSRV failed: {e}"))?;
            let rtv = rtv.ok_or_else(|| "FluidTarget RTV is None".to_string())?;
            let srv = srv.ok_or_else(|| "FluidTarget SRV is None".to_string())?;
            Ok(Self { tex, rtv, srv })
        }
    }
}

pub struct FluidFieldSim {
    fullscreen_vs: ID3D11VertexShader,
    sim_ps: ID3D11PixelShader,
    sim_cb: ID3D11Buffer,
    metaball_cb: ID3D11Buffer,
    blend_opaque: ID3D11BlendState,
    dummy_zero_srv: ID3D11ShaderResourceView,
    targets: Option<[FluidTarget; 2]>,
    read_idx: usize,
    metaball_uploaded_active: bool,
    last_mode: FluidSimMode,
}

impl FluidFieldSim {
    pub fn new(device: &ID3D11Device) -> Result<Self, String> {
        let fullscreen_vs = create_vs(device, FULLSCREEN_VS_DXBC)?;
        let sim_ps = create_ps(device, FLUID_SIM_PS_DXBC)?;
        let sim_cb = create_dynamic_cb(device, core::mem::size_of::<FluidSimCbCpu>())?;
        let metaball_cb = create_dynamic_cb(device, core::mem::size_of::<MetaballFieldCbCpu>())?;
        let blend_opaque = create_opaque_blend_state(device)?;
        let dummy_zero_srv = create_dummy_1x1_srv(device)?;
        Ok(Self {
            fullscreen_vs,
            sim_ps,
            sim_cb,
            metaball_cb,
            blend_opaque,
            dummy_zero_srv,
            targets: None,
            read_idx: 0,
            metaball_uploaded_active: true,
            last_mode: FluidSimMode::WaveCondensation,
        })
    }

    #[inline]
    pub fn has_allocated_field(&self) -> bool {
        self.targets.is_some()
    }

    pub fn release_field(&mut self) {
        self.targets = None;
        self.read_idx = 0;
    }

    #[inline]
    pub fn current_srv(&self) -> &ID3D11ShaderResourceView {
        match &self.targets {
            Some(pair) => &pair[self.read_idx].srv,
            None => &self.dummy_zero_srv,
        }
    }

    #[inline]
    pub fn metaball_cb(&self) -> &ID3D11Buffer {
        &self.metaball_cb
    }

    /// 同步 `MetaballFieldCb` 并按需推进 1 步 128×128 2D 阻尼波动方程与冷凝水雾物理场。
    /// 返回 `(draw_calls, field_active)`：未启用时返回 `(0, false)` 且自动释放乒乓显存。
    pub fn prepare_and_step(
        &mut self,
        gpu: &GpuDeviceContext,
        input: Option<&FluidFieldInput>,
        metaball: Option<&MetaballFieldSpec>,
        viewport_w: u32,
        viewport_h: u32,
        time_secs: f32,
    ) -> Result<(u32, bool), String> {
        // 1. 按需上传 Smooth-Min Metaball 常量缓冲（无水滴场时零每帧冗余上传）
        match metaball {
            Some(mb) if mb.count > 0 => {
                let mut cb = MetaballFieldCbCpu {
                    metaball_meta: [
                        (mb.count.min(MAX_METABALLS as u32)) as f32,
                        mb.smooth_k_px.clamp(1.0, 720.0),
                        mb.tension.clamp(0.0, 1.0),
                        mb.ferrofluid_spike_amp.clamp(0.0, 2.5),
                    ],
                    metaball_orbs: [[0.0; 4]; MAX_METABALLS],
                };
                for (dst, src) in cb.metaball_orbs.iter_mut().zip(mb.orbs.iter()) {
                    *dst = [
                        src.center_px[0],
                        src.center_px[1],
                        src.radius_px[0],
                        src.radius_px[1],
                    ];
                }
                upload_dynamic_buffer(&gpu.context, &self.metaball_cb, core::slice::from_ref(&cb))?;
                self.metaball_uploaded_active = true;
            }
            _ => {
                if self.metaball_uploaded_active {
                    let zero = MetaballFieldCbCpu::default();
                    upload_dynamic_buffer(
                        &gpu.context,
                        &self.metaball_cb,
                        core::slice::from_ref(&zero),
                    )?;
                    self.metaball_uploaded_active = false;
                }
            }
        }

        // 2. 2D 波动方程与冷凝水雾物理场：未启用时自动释放显存并跳过 Pass（0 DrawCall / 0 VRAM）
        let Some(inp) = input.filter(|f| f.enabled) else {
            if self.targets.is_some() {
                self.release_field();
            }
            return Ok((0, false));
        };

        if self.targets.is_none() {
            let a = FluidTarget::create(&gpu.device)?;
            let b = FluidTarget::create(&gpu.device)?;
            let zero = [0.0f32; 4];
            unsafe {
                gpu.context.ClearRenderTargetView(&a.rtv, &zero);
                gpu.context.ClearRenderTargetView(&b.rtv, &zero);
            }
            self.targets = Some([a, b]);
            self.read_idx = 0;
            self.last_mode = inp.sim_mode;
        } else if self.last_mode != inp.sim_mode {
            if let Some([a, b]) = &self.targets {
                let zero = [0.0f32; 4];
                unsafe {
                    gpu.context.ClearRenderTargetView(&a.rtv, &zero);
                    gpu.context.ClearRenderTargetView(&b.rtv, &zero);
                }
            }
            self.read_idx = 0;
            self.last_mode = inp.sim_mode;
        }

        let aspect = (viewport_w.max(1) as f32) / (viewport_h.max(1) as f32);
        let (ptr_u, ptr_v, ptr_act) = match inp.pointer_uv {
            Some([u, v]) if u.is_finite() && v.is_finite() => (u.clamp(0.0, 1.0), v.clamp(0.0, 1.0), 1.0),
            _ => (0.0, 0.0, 0.0),
        };
        let (imp_u, imp_v, imp_str) = match inp.impulse_uv {
            Some([u, v]) if inp.impulse_strength.abs() > 0.001 && u.is_finite() && v.is_finite() => {
                (u.clamp(0.0, 1.0), v.clamp(0.0, 1.0), inp.impulse_strength.clamp(-3.0, 3.0))
            }
            _ => (0.0, 0.0, 0.0),
        };

        let cb = FluidSimCbCpu {
            sim_params: [
                inp.dt_secs.clamp(0.0005, 0.022),
                aspect,
                if inp.clear { 1.0 } else { 0.0 },
                time_secs,
            ],
            pointer_params: [ptr_u, ptr_v, ptr_act, inp.pointer_speed.clamp(0.0, 2.0)],
            impulse_params: [
                imp_u,
                imp_v,
                imp_str,
                inp.impulse_radius_uv.clamp(0.012, 0.16),
            ],
            fog_params: [
                inp.fog_strength.clamp(0.0, 1.5),
                1.05,  // wave_damping gamma
                0.54,  // wave_c2 (strictly within 9-point CFL <= 0.75)
                0.295, // base evaporation rate (~3.5s full clear from edge inward)
            ],
            mode_params: [
                inp.sim_mode as u32 as f32,
                inp.ink_wetness.clamp(0.0, 2.0),
                inp.ink_dry_rate.clamp(0.05, 2.5),
                inp.ink_tint.clamp(0.0, 1.0),
            ],
        };
        upload_dynamic_buffer(&gpu.context, &self.sim_cb, core::slice::from_ref(&cb))?;

        let write_idx = 1 - self.read_idx;
        let Some(pair) = self.targets.as_ref() else {
            return Err("FluidFieldSim targets missing".to_string());
        };
        let src_srv = &pair[self.read_idx].srv;
        let dst_rtv = &pair[write_idx].rtv;

        let vp = D3D11_VIEWPORT {
            TopLeftX: 0.0,
            TopLeftY: 0.0,
            Width: FLUID_GRID_SIZE as f32,
            Height: FLUID_GRID_SIZE as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        };
        let null_srvs: [Option<ID3D11ShaderResourceView>; 3] = [None, None, None];
        unsafe {
            let ctx = &gpu.context;
            ctx.PSSetShaderResources(0, Some(&null_srvs));
            ctx.OMSetRenderTargets(Some(&[Some(dst_rtv.clone())]), None);
            ctx.OMSetBlendState(&self.blend_opaque, None, 0xFFFF_FFFF);
            ctx.RSSetState(&gpu.rasterizer_state);
            ctx.RSSetViewports(Some(&[vp]));
            ctx.IASetInputLayout(None);
            ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            ctx.VSSetShader(&self.fullscreen_vs, None);
            ctx.PSSetShader(&self.sim_ps, None);
            ctx.PSSetConstantBuffers(0, Some(&[Some(self.sim_cb.clone())]));
            ctx.PSSetShaderResources(0, Some(&[Some(src_srv.clone())]));
            ctx.PSSetSamplers(0, Some(&[Some(gpu.linear_sampler.clone())]));
            ctx.Draw(3, 0);
            ctx.PSSetShaderResources(0, Some(&[None]));
            ctx.OMSetRenderTargets(None, None);
        }

        self.read_idx = write_idx;
        Ok((1, true))
    }

    #[cfg(test)]
    pub(crate) fn readback_field_f32(&self, gpu: &GpuDeviceContext) -> Result<Vec<[f32; 4]>, String> {
        let pair = self
            .targets
            .as_ref()
            .ok_or_else(|| "FluidFieldSim not allocated".to_string())?;
        let src_tex = &pair[self.read_idx].tex;
        let desc = D3D11_TEXTURE2D_DESC {
            Width: FLUID_GRID_SIZE,
            Height: FLUID_GRID_SIZE,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
        };
        let mut out = vec![[0.0f32; 4]; (FLUID_GRID_SIZE * FLUID_GRID_SIZE) as usize];
        unsafe {
            let mut st: Option<ID3D11Texture2D> = None;
            gpu.device
                .CreateTexture2D(&desc, None, Some(&mut st))
                .map_err(|e| format!("Fluid staging CreateTexture2D failed: {e}"))?;
            let st = st.ok_or_else(|| "Fluid staging texture is None".to_string())?;
            gpu.context.CopyResource(&st, src_tex);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            gpu.context
                .Map(&st, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .map_err(|e| format!("Fluid staging Map failed: {e}"))?;
            let base = mapped.pData as *const u8;
            let pitch = mapped.RowPitch as usize;
            for y in 0..(FLUID_GRID_SIZE as usize) {
                let row_ptr = base.add(y * pitch) as *const u16;
                for x in 0..(FLUID_GRID_SIZE as usize) {
                    let p = core::slice::from_raw_parts(row_ptr.add(x * 4), 4);
                    out[y * (FLUID_GRID_SIZE as usize) + x] = [
                        f16_to_f32(p[0]),
                        f16_to_f32(p[1]),
                        f16_to_f32(p[2]),
                        f16_to_f32(p[3]),
                    ];
                }
            }
            gpu.context.Unmap(&st, 0);
        }
        Ok(out)
    }
}

#[cfg(test)]
fn f16_to_f32(bits: u16) -> f32 {
    let sign = ((bits >> 15) as u32) << 31;
    let exp = ((bits >> 10) & 0x1F) as u32;
    let mant = (bits & 0x03FF) as u32;
    let f_bits = if exp == 0 {
        if mant == 0 {
            sign
        } else {
            let mut m = mant;
            let mut e = 127 - 14;
            while (m & 0x0400) == 0 {
                m <<= 1;
                e -= 1;
            }
            m &= 0x03FF;
            sign | (e << 23) | (m << 13)
        }
    } else if exp == 31 {
        sign | (0xFF << 23) | (mant << 13)
    } else {
        sign | ((exp + 112) << 23) | (mant << 13)
    };
    f32::from_bits(f_bits)
}
