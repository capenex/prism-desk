//! 通用离屏乒乓像素着色器（`ps_4_0`）与通用计算着色器（`cs_5_0`）运行时注册与执行器
//!
//! L1 纯渲染管线层：零 UI 概念，支持懒分配 `RGBA16F` 乒乓纹理、可选 `RWStructuredBuffer`、
//! 闲置 0 VRAM / 0 DrawCall 自动回收、严格 D3D11 SRV/RTV/UAV Hazard 解绑与 Debug 热重载。

use crate::device::GpuDeviceContext;
use crate::device_helpers::{
    create_cs, create_dummy_1x1_srv, create_dynamic_cb, create_opaque_blend_state, create_ps,
    create_vs, upload_dynamic_buffer,
};
use crate::material_hot_reload::{HotReloadReport, OffscreenHotReloader, OffscreenShaderKind};
use crate::offscreen_slot::{
    ComputeBufferSpec, ComputePassSpec, OffscreenPassCb, OffscreenPassSpec, OffscreenShaderSpec,
    OffscreenSurfaceId, PingPongPassSpec,
};
use std::borrow::Cow;
use std::collections::HashMap;
use std::path::PathBuf;
use windows::Win32::Graphics::Direct3D::{
    D3D_FEATURE_LEVEL_11_0, D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP, D3D_SRV_DIMENSION_BUFFER,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC,
};

include!(concat!(env!("OUT_DIR"), "/offscreen_manifest.rs"));

const FULLSCREEN_VS_DXBC: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/backdrop_vs.cso"));
const MIN_SURFACE_DIM: u32 = 16;
const MAX_SURFACE_DIM: u32 = 2048;

fn create_rgba16f_tex(device: &ID3D11Device, width: u32, height: u32, bind_flags: u32) -> Result<ID3D11Texture2D, String> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width, Height: height, MipLevels: 1, ArraySize: 1,
        Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT, BindFlags: bind_flags, CPUAccessFlags: 0, MiscFlags: 0,
    };
    let mut tex: Option<ID3D11Texture2D> = None;
    unsafe {
        device.CreateTexture2D(&desc, None, Some(&mut tex))
            .map_err(|e| format!("Offscreen CreateTexture2D failed: {e}"))?;
    }
    tex.ok_or_else(|| "Offscreen texture is None".to_string())
}

struct PsTarget { _tex: ID3D11Texture2D, rtv: ID3D11RenderTargetView, srv: ID3D11ShaderResourceView }

impl PsTarget {
    fn create(device: &ID3D11Device, width: u32, height: u32) -> Result<Self, String> {
        let tex = create_rgba16f_tex(device, width, height, (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32)?;
        let (mut rtv, mut srv) = (None, None);
        unsafe {
            device.CreateRenderTargetView(&tex, None, Some(&mut rtv)).map_err(|e| format!("PsTarget RTV failed: {e}"))?;
            device.CreateShaderResourceView(&tex, None, Some(&mut srv)).map_err(|e| format!("PsTarget SRV failed: {e}"))?;
        }
        Ok(Self {
            _tex: tex,
            rtv: rtv.ok_or_else(|| "PsTarget RTV is None".to_string())?,
            srv: srv.ok_or_else(|| "PsTarget SRV is None".to_string())?,
        })
    }
}

struct PingPongPsSurface { width: u32, height: u32, targets: [PsTarget; 2], read_idx: usize }

impl PingPongPsSurface {
    fn create(gpu: &GpuDeviceContext, width: u32, height: u32) -> Result<Self, String> {
        let (a, b) = (PsTarget::create(&gpu.device, width, height)?, PsTarget::create(&gpu.device, width, height)?);
        let zero = [0.0f32; 4];
        unsafe { gpu.context.ClearRenderTargetView(&a.rtv, &zero); gpu.context.ClearRenderTargetView(&b.rtv, &zero); }
        Ok(Self { width, height, targets: [a, b], read_idx: 0 })
    }
}

struct CsTexTarget { _tex: ID3D11Texture2D, srv: ID3D11ShaderResourceView, uav: ID3D11UnorderedAccessView }

impl CsTexTarget {
    fn create(device: &ID3D11Device, width: u32, height: u32) -> Result<Self, String> {
        let tex = create_rgba16f_tex(device, width, height, (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_UNORDERED_ACCESS.0) as u32)?;
        let (mut srv, mut uav) = (None, None);
        unsafe {
            device.CreateShaderResourceView(&tex, None, Some(&mut srv)).map_err(|e| format!("CsTex SRV failed: {e}"))?;
            device.CreateUnorderedAccessView(&tex, None, Some(&mut uav)).map_err(|e| format!("CsTex UAV failed: {e}"))?;
        }
        Ok(Self {
            _tex: tex,
            srv: srv.ok_or_else(|| "CsTex SRV is None".to_string())?,
            uav: uav.ok_or_else(|| "CsTex UAV is None".to_string())?,
        })
    }
}

struct StructuredBufTarget {
    spec: ComputeBufferSpec,
    _buf: ID3D11Buffer,
    uav: ID3D11UnorderedAccessView,
    _srv: ID3D11ShaderResourceView,
}

impl StructuredBufTarget {
    fn create(device: &ID3D11Device, spec: ComputeBufferSpec) -> Result<Self, String> {
        let count = spec.element_count.clamp(1, 1_048_576);
        let stride = spec.element_stride.clamp(4, 2048);
        let byte_width = count.checked_mul(stride).ok_or_else(|| "ComputeBufferSpec overflow".to_string())?;
        let zero_init = vec![0u8; byte_width as usize];
        let buf_desc = D3D11_BUFFER_DESC {
            ByteWidth: byte_width, Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_UNORDERED_ACCESS.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            CPUAccessFlags: 0, MiscFlags: D3D11_RESOURCE_MISC_BUFFER_STRUCTURED.0 as u32, StructureByteStride: stride,
        };
        let sub = D3D11_SUBRESOURCE_DATA { pSysMem: zero_init.as_ptr() as *const core::ffi::c_void, SysMemPitch: 0, SysMemSlicePitch: 0 };
        let (mut buf, mut uav, mut srv) = (None, None, None);
        let mut uav_desc = D3D11_UNORDERED_ACCESS_VIEW_DESC { Format: DXGI_FORMAT_UNKNOWN, ViewDimension: D3D11_UAV_DIMENSION_BUFFER, ..Default::default() };
        uav_desc.Anonymous.Buffer = D3D11_BUFFER_UAV { FirstElement: 0, NumElements: count, Flags: 0 };
        let mut srv_desc = D3D11_SHADER_RESOURCE_VIEW_DESC { Format: DXGI_FORMAT_UNKNOWN, ViewDimension: D3D_SRV_DIMENSION_BUFFER, ..Default::default() };
        srv_desc.Anonymous.Buffer.Anonymous1.FirstElement = 0;
        srv_desc.Anonymous.Buffer.Anonymous2.NumElements = count;
        unsafe {
            device.CreateBuffer(&buf_desc, Some(&sub), Some(&mut buf)).map_err(|e| format!("StructuredBuffer CreateBuffer failed: {e}"))?;
            let buf = buf.ok_or_else(|| "StructuredBuffer is None".to_string())?;
            device.CreateUnorderedAccessView(&buf, Some(&uav_desc), Some(&mut uav)).map_err(|e| format!("StructuredBuffer UAV failed: {e}"))?;
            device.CreateShaderResourceView(&buf, Some(&srv_desc), Some(&mut srv)).map_err(|e| format!("StructuredBuffer SRV failed: {e}"))?;
            Ok(Self {
                spec, _buf: buf,
                uav: uav.ok_or_else(|| "StructuredBuffer UAV is None".to_string())?,
                _srv: srv.ok_or_else(|| "StructuredBuffer SRV is None".to_string())?,
            })
        }
    }
}

struct ComputeSurface {
    width: u32, height: u32, ping_pong: bool,
    targets: Vec<CsTexTarget>, read_idx: usize, buffer: Option<StructuredBufTarget>,
}

impl ComputeSurface {
    fn create(gpu: &GpuDeviceContext, width: u32, height: u32, ping_pong: bool, buf_spec: Option<ComputeBufferSpec>) -> Result<Self, String> {
        let count = if ping_pong { 2 } else { 1 };
        let mut targets = Vec::with_capacity(count);
        for _ in 0..count {
            let t = CsTexTarget::create(&gpu.device, width, height)?;
            unsafe { gpu.context.ClearUnorderedAccessViewFloat(&t.uav, &[0.0f32; 4]); }
            targets.push(t);
        }
        let buffer = match buf_spec { Some(s) => Some(StructuredBufTarget::create(&gpu.device, s)?), None => None };
        Ok(Self { width, height, ping_pong, targets, read_idx: 0, buffer })
    }

    fn matches(&self, w: u32, h: u32, ping_pong: bool, buf_spec: Option<ComputeBufferSpec>) -> bool {
        self.width == w && self.height == h && self.ping_pong == ping_pong && self.buffer.as_ref().map(|b| b.spec) == buf_spec
    }
}

pub struct OffscreenPassRegistry {
    device: ID3D11Device,
    fullscreen_vs: ID3D11VertexShader,
    pass_cb: ID3D11Buffer,
    blend_opaque: ID3D11BlendState,
    dummy_zero_srv: ID3D11ShaderResourceView,
    ps_shaders: HashMap<OffscreenSurfaceId, ID3D11PixelShader>,
    cs_shaders: HashMap<OffscreenSurfaceId, ID3D11ComputeShader>,
    custom_ps_specs: Vec<OffscreenShaderSpec>,
    custom_cs_specs: Vec<OffscreenShaderSpec>,
    ps_surfaces: HashMap<OffscreenSurfaceId, PingPongPsSurface>,
    cs_surfaces: HashMap<OffscreenSurfaceId, ComputeSurface>,
    hot_reloader: OffscreenHotReloader,
}

impl OffscreenPassRegistry {
    pub fn new(device: &ID3D11Device) -> Result<Self, String> {
        let mut ps_shaders = HashMap::with_capacity(BUILTIN_OFFSCREEN_PS_PASSES.len());
        let mut cs_shaders = HashMap::with_capacity(BUILTIN_OFFSCREEN_CS_PASSES.len());
        #[cfg_attr(not(debug_assertions), allow(unused_mut))]
        let mut hot_reloader = OffscreenHotReloader::new();
        for asset in BUILTIN_OFFSCREEN_PS_PASSES {
            let id = OffscreenSurfaceId::from_name(asset.name);
            ps_shaders.insert(id, create_ps(device, asset.dxbc)?);
            #[cfg(debug_assertions)]
            hot_reloader.track(id, OffscreenShaderKind::PingPongPs, PathBuf::from(asset.dev_hlsl_path));
        }
        if unsafe { device.GetFeatureLevel().0 >= D3D_FEATURE_LEVEL_11_0.0 } {
            for asset in BUILTIN_OFFSCREEN_CS_PASSES {
                let id = OffscreenSurfaceId::from_name(asset.name);
                cs_shaders.insert(id, create_cs(device, asset.dxbc)?);
                #[cfg(debug_assertions)]
                hot_reloader.track(id, OffscreenShaderKind::Compute, PathBuf::from(asset.dev_hlsl_path));
            }
        }
        Ok(Self {
            device: device.clone(),
            fullscreen_vs: create_vs(device, FULLSCREEN_VS_DXBC)?,
            pass_cb: create_dynamic_cb(device, core::mem::size_of::<OffscreenPassCb>())?,
            blend_opaque: create_opaque_blend_state(device)?,
            dummy_zero_srv: create_dummy_1x1_srv(device)?,
            ps_shaders, cs_shaders,
            custom_ps_specs: Vec::new(), custom_cs_specs: Vec::new(),
            ps_surfaces: HashMap::new(), cs_surfaces: HashMap::new(),
            hot_reloader,
        })
    }

    pub fn rebuild_for_device(&mut self, device: &ID3D11Device) -> Result<(), String> {
        self.device = device.clone();
        self.fullscreen_vs = create_vs(device, FULLSCREEN_VS_DXBC)?;
        self.pass_cb = create_dynamic_cb(device, core::mem::size_of::<OffscreenPassCb>())?;
        self.blend_opaque = create_opaque_blend_state(device)?;
        self.dummy_zero_srv = create_dummy_1x1_srv(device)?;
        self.ps_surfaces.clear();
        self.cs_surfaces.clear();
        self.ps_shaders.clear();
        for asset in BUILTIN_OFFSCREEN_PS_PASSES {
            self.ps_shaders.insert(OffscreenSurfaceId::from_name(asset.name), create_ps(device, asset.dxbc)?);
        }
        for spec in &self.custom_ps_specs {
            self.ps_shaders.insert(spec.id, create_ps(device, &spec.dxbc)?);
        }
        self.cs_shaders.clear();
        if unsafe { device.GetFeatureLevel().0 >= D3D_FEATURE_LEVEL_11_0.0 } {
            for asset in BUILTIN_OFFSCREEN_CS_PASSES {
                self.cs_shaders.insert(OffscreenSurfaceId::from_name(asset.name), create_cs(device, asset.dxbc)?);
            }
            for spec in &self.custom_cs_specs {
                self.cs_shaders.insert(spec.id, create_cs(device, &spec.dxbc)?);
            }
        }
        Ok(())
    }

    pub fn register_ps_dxbc(&mut self, id: OffscreenSurfaceId, dxbc: &[u8], dev_hlsl_path: Option<PathBuf>) -> Result<(), String> {
        self.ps_shaders.insert(id, create_ps(&self.device, dxbc)?);
        if let Some(ref p) = dev_hlsl_path { self.hot_reloader.track(id, OffscreenShaderKind::PingPongPs, p.clone()); }
        upsert_spec(&mut self.custom_ps_specs, id, "custom_offscreen_ps", dxbc, dev_hlsl_path);
        Ok(())
    }

    pub fn register_cs_dxbc(&mut self, id: OffscreenSurfaceId, dxbc: &[u8], dev_hlsl_path: Option<PathBuf>) -> Result<(), String> {
        if unsafe { self.device.GetFeatureLevel().0 >= D3D_FEATURE_LEVEL_11_0.0 } {
            self.cs_shaders.insert(id, create_cs(&self.device, dxbc)?);
        }
        if let Some(ref p) = dev_hlsl_path { self.hot_reloader.track(id, OffscreenShaderKind::Compute, p.clone()); }
        upsert_spec(&mut self.custom_cs_specs, id, "custom_offscreen_cs", dxbc, dev_hlsl_path);
        Ok(())
    }

    #[inline] pub fn contains_ps(&self, id: OffscreenSurfaceId) -> bool { self.ps_shaders.contains_key(&id) }
    #[inline] pub fn contains_cs(&self, id: OffscreenSurfaceId) -> bool { self.cs_shaders.contains_key(&id) }
    #[inline] pub fn allocated_surface_count(&self) -> usize { self.ps_surfaces.len() + self.cs_surfaces.len() }
    pub fn release_all_surfaces(&mut self) { self.ps_surfaces.clear(); self.cs_surfaces.clear(); }
    pub(crate) fn set_hot_reload_enabled(&mut self, enabled: bool) { self.hot_reloader.set_enabled(enabled); }
    pub(crate) fn poll_hot_reload(&mut self, device: &ID3D11Device, report: &mut HotReloadReport) {
        self.hot_reloader.poll(device, &mut self.ps_shaders, &mut self.cs_shaders, report);
    }

    pub(crate) fn srv_or_dummy(&self, id: Option<OffscreenSurfaceId>) -> &ID3D11ShaderResourceView {
        let Some(id) = id else { return &self.dummy_zero_srv; };
        if let Some(s) = self.ps_surfaces.get(&id) { return &s.targets[s.read_idx].srv; }
        if let Some(s) = self.cs_surfaces.get(&id) {
            if let Some(t) = s.targets.get(s.read_idx) { return &t.srv; }
        }
        &self.dummy_zero_srv
    }

    /// 按需执行全部离屏乒乓 PS 与计算着色器通道；`passes` 为空时立即释放全部离屏显存（0 VRAM / 0 DC）。
    pub(crate) fn prepare_and_step(
        &mut self, gpu: &GpuDeviceContext, passes: &[OffscreenPassSpec], cursor_uv: Option<[f32; 2]>, time_secs: f32,
    ) -> Result<u32, String> {
        if passes.is_empty() {
            if !self.ps_surfaces.is_empty() || !self.cs_surfaces.is_empty() { self.release_all_surfaces(); }
            return Ok(0);
        }
        self.ps_surfaces.retain(|id, _| passes.iter().any(|p| matches!(p, OffscreenPassSpec::PingPongPs(s) if s.id == *id)));
        self.cs_surfaces.retain(|id, _| passes.iter().any(|p| matches!(p, OffscreenPassSpec::Compute(s) if s.id == *id)));
        let mut total_calls = 0u32;
        for pass in passes {
            total_calls += match *pass {
                OffscreenPassSpec::PingPongPs(spec) => self.step_ping_pong_ps(gpu, spec, cursor_uv, time_secs)?,
                OffscreenPassSpec::Compute(spec) => self.step_compute(gpu, spec, cursor_uv, time_secs)?,
            };
        }
        Ok(total_calls)
    }

    fn step_ping_pong_ps(&mut self, gpu: &GpuDeviceContext, spec: PingPongPassSpec, cursor_uv: Option<[f32; 2]>, time_secs: f32) -> Result<u32, String> {
        let Some(ps) = self.ps_shaders.get(&spec.id).cloned() else { return Ok(0); };
        let (w, h) = (spec.width.clamp(MIN_SURFACE_DIM, MAX_SURFACE_DIM), spec.height.clamp(MIN_SURFACE_DIM, MAX_SURFACE_DIM));
        let need_create = self.ps_surfaces.get(&spec.id).map(|s| s.width != w || s.height != h).unwrap_or(true);
        if need_create { self.ps_surfaces.insert(spec.id, PingPongPsSurface::create(gpu, w, h)?); }
        let Some(surf) = self.ps_surfaces.get_mut(&spec.id) else { return Ok(0); };

        let steps = spec.steps_per_frame.clamp(1, 32);
        let (cu, cv, cact) = unpack_cursor(cursor_uv);
        let vp = D3D11_VIEWPORT { TopLeftX: 0.0, TopLeftY: 0.0, Width: w as f32, Height: h as f32, MinDepth: 0.0, MaxDepth: 1.0 };
        let cbs = [Some(gpu.globals_cb.clone()), Some(self.pass_cb.clone())];
        let null_srvs: [Option<ID3D11ShaderResourceView>; 5] = [None, None, None, None, None];
        let ctx = &gpu.context;
        unsafe {
            ctx.PSSetShaderResources(0, Some(&null_srvs));
            ctx.OMSetRenderTargets(None, None);
            ctx.OMSetBlendState(&self.blend_opaque, None, 0xFFFF_FFFF);
            ctx.RSSetState(&gpu.rasterizer_state);
            ctx.RSSetViewports(Some(&[vp]));
            ctx.IASetInputLayout(None);
            ctx.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            ctx.VSSetShader(&self.fullscreen_vs, None);
            ctx.PSSetShader(&ps, None);
            ctx.PSSetConstantBuffers(0, Some(&cbs));
            ctx.PSSetSamplers(0, Some(&[Some(gpu.linear_sampler.clone())]));
        }
        for step in 0..steps {
            let reset_flag = if (need_create || spec.reset) && step == 0 { 1.0 } else { 0.0 };
            let cb = OffscreenPassCb {
                pass_info: [w as f32, h as f32, spec.dt_secs.clamp(0.0001, 0.2), time_secs],
                cursor_info: [cu, cv, cact, reset_flag],
                u0: spec.uniforms[0], u1: spec.uniforms[1], u2: spec.uniforms[2], u3: spec.uniforms[3],
            };
            upload_dynamic_buffer(ctx, &self.pass_cb, core::slice::from_ref(&cb))?;
            let write_idx = 1 - surf.read_idx;
            let (src_srv, dst_rtv) = (surf.targets[surf.read_idx].srv.clone(), surf.targets[write_idx].rtv.clone());
            unsafe {
                ctx.OMSetRenderTargets(Some(&[Some(dst_rtv)]), None);
                ctx.PSSetShaderResources(0, Some(&[Some(src_srv)]));
                ctx.Draw(3, 0);
                ctx.PSSetShaderResources(0, Some(&[None]));
                ctx.OMSetRenderTargets(None, None);
            }
            surf.read_idx = write_idx;
        }
        Ok(steps)
    }

    fn step_compute(&mut self, gpu: &GpuDeviceContext, spec: ComputePassSpec, cursor_uv: Option<[f32; 2]>, time_secs: f32) -> Result<u32, String> {
        if gpu.feature_level.0 < D3D_FEATURE_LEVEL_11_0.0 { return Ok(0); }
        let Some(cs) = self.cs_shaders.get(&spec.id).cloned() else { return Ok(0); };
        let (w, h) = (spec.width.clamp(MIN_SURFACE_DIM, MAX_SURFACE_DIM), spec.height.clamp(MIN_SURFACE_DIM, MAX_SURFACE_DIM));
        let need_create = self.cs_surfaces.get(&spec.id).map(|s| !s.matches(w, h, spec.ping_pong, spec.buffer)).unwrap_or(true);
        if need_create {
            self.cs_surfaces.insert(spec.id, ComputeSurface::create(gpu, w, h, spec.ping_pong, spec.buffer)?);
        }
        let Some(surf) = self.cs_surfaces.get_mut(&spec.id) else { return Ok(0); };

        let steps = spec.steps_per_frame.clamp(1, 16);
        let (cu, cv, cact) = unpack_cursor(cursor_uv);
        let [gx, gy, gz] = spec.dispatch_groups.unwrap_or([w.div_ceil(8), h.div_ceil(8), 1]);
        let (gx, gy, gz) = (gx.clamp(1, 65535), gy.clamp(1, 65535), gz.clamp(1, 65535));
        let cbs = [Some(gpu.globals_cb.clone()), Some(self.pass_cb.clone())];
        let null_ps_srvs: [Option<ID3D11ShaderResourceView>; 5] = [None, None, None, None, None];
        let null_cs_uavs: [Option<ID3D11UnorderedAccessView>; 2] = [None, None];
        let ctx = &gpu.context;
        unsafe {
            ctx.PSSetShaderResources(0, Some(&null_ps_srvs));
            ctx.OMSetRenderTargets(None, None);
            ctx.CSSetShader(&cs, None);
            ctx.CSSetConstantBuffers(0, Some(&cbs));
            ctx.CSSetSamplers(0, Some(&[Some(gpu.linear_sampler.clone())]));
        }
        let buf_uav = surf.buffer.as_ref().map(|b| b.uav.clone());
        for step in 0..steps {
            let reset_flag = if (need_create || spec.reset) && step == 0 { 1.0 } else { 0.0 };
            let cb = OffscreenPassCb {
                pass_info: [w as f32, h as f32, spec.dt_secs.clamp(0.0001, 0.2), time_secs],
                cursor_info: [cu, cv, cact, reset_flag],
                u0: spec.uniforms[0], u1: spec.uniforms[1], u2: spec.uniforms[2], u3: spec.uniforms[3],
            };
            upload_dynamic_buffer(ctx, &self.pass_cb, core::slice::from_ref(&cb))?;
            let write_idx = if surf.ping_pong { 1 - surf.read_idx } else { 0 };
            let src_srv = if surf.ping_pong { surf.targets[surf.read_idx].srv.clone() } else { self.dummy_zero_srv.clone() };
            let dst_uav = surf.targets[write_idx].uav.clone();
            unsafe {
                if spec.clear_each_frame { ctx.ClearUnorderedAccessViewFloat(&dst_uav, &[0.0f32; 4]); }
                ctx.CSSetShaderResources(0, Some(&[Some(src_srv)]));
                let uavs = [Some(dst_uav), buf_uav.clone()];
                ctx.CSSetUnorderedAccessViews(0, 2, Some(uavs.as_ptr()), None);
                ctx.Dispatch(gx, gy, gz);
                ctx.CSSetUnorderedAccessViews(0, 2, Some(null_cs_uavs.as_ptr()), None);
                ctx.CSSetShaderResources(0, Some(&[None]));
            }
            if surf.ping_pong { surf.read_idx = write_idx; }
        }
        unsafe { ctx.CSSetShader(None, None); }
        Ok(steps)
    }
}

fn unpack_cursor(cursor_uv: Option<[f32; 2]>) -> (f32, f32, f32) {
    match cursor_uv {
        Some([u, v]) if u.is_finite() && v.is_finite() => (u.clamp(0.0, 1.0), v.clamp(0.0, 1.0), 1.0),
        _ => (0.0, 0.0, 0.0),
    }
}

fn upsert_spec(specs: &mut Vec<OffscreenShaderSpec>, id: OffscreenSurfaceId, name: &'static str, dxbc: &[u8], dev_hlsl_path: Option<PathBuf>) {
    if let Some(e) = specs.iter_mut().find(|s| s.id == id) {
        e.dxbc = Cow::Owned(dxbc.to_vec());
        e.dev_hlsl_path = dev_hlsl_path;
    } else {
        specs.push(OffscreenShaderSpec { id, name: Cow::Borrowed(name), dxbc: Cow::Owned(dxbc.to_vec()), dev_hlsl_path });
    }
}
