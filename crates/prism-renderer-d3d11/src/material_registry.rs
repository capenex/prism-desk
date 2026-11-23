//! 可插拔材质注册表与 D3D11 绘制管线执行器
//!
//! - 编译期自动发现并内嵌 `shaders/materials/*.hlsl` 预编译 DXBC（Release 零 DLL 依赖）
//! - 支持运行期外部应用通过 `register_dxbc` / `register_spec` 热挂载自定义 DXBC 卡带
//! - 场景无材质时 0 额外 DrawCall、0 状态切换

use crate::device::GpuDeviceContext;
use crate::device_helpers::{create_dynamic_cb, create_ps, create_vs, upload_dynamic_buffer};
use crate::glass_backdrop::GlassBackdropCache;
use crate::material_hot_reload::{HotReloadReport, MaterialHotReloader};
use crate::material_slot::{MaterialCartridgeSpec, MaterialId, MaterialParamsCb, MaterialPrimitive};
use crate::offscreen_pass::OffscreenPassRegistry;
use crate::offscreen_slot::OffscreenSurfaceId;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::Win32::Graphics::Direct3D::D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP;
use windows::Win32::Graphics::Direct3D11::{
    ID3D11BlendState, ID3D11Buffer, ID3D11Device, ID3D11PixelShader, ID3D11RenderTargetView,
    ID3D11ShaderResourceView, ID3D11VertexShader, D3D11_VIEWPORT,
};

include!(concat!(env!("OUT_DIR"), "/materials_manifest.rs"));

const MATERIAL_QUAD_VS_DXBC: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/material_quad_vs.cso"));

/// 轻量只读绘制句柄（每帧零分配 `Rc` + COM 引用传递，兼容转场管线）
#[derive(Clone)]
pub(crate) struct MaterialDrawHandle {
    pub quad_vs: ID3D11VertexShader,
    pub params_cb: ID3D11Buffer,
    pub shaders: Rc<HashMap<MaterialId, ID3D11PixelShader>>,
}

impl std::fmt::Debug for MaterialDrawHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MaterialDrawHandle")
            .field("shader_count", &self.shaders.len())
            .finish()
    }
}

pub struct MaterialRegistry {
    quad_vs: ID3D11VertexShader,
    params_cb: ID3D11Buffer,
    shaders: Rc<HashMap<MaterialId, ID3D11PixelShader>>,
    custom_specs: Vec<MaterialCartridgeSpec>,
    hot_reloader: MaterialHotReloader,
    offscreen: OffscreenPassRegistry,
    last_throttled_poll: Instant,
}

impl MaterialRegistry {
    pub fn new(device: &ID3D11Device) -> Result<Self, String> {
        let quad_vs = create_vs(device, MATERIAL_QUAD_VS_DXBC)?;
        let params_cb = create_dynamic_cb(device, core::mem::size_of::<MaterialParamsCb>())?;
        let mut shaders_map = HashMap::with_capacity(BUILTIN_MATERIALS.len());
        #[cfg_attr(not(debug_assertions), allow(unused_mut))]
        let mut hot_reloader = MaterialHotReloader::new();
        let offscreen = OffscreenPassRegistry::new(device)?;

        for asset in BUILTIN_MATERIALS {
            let id = MaterialId::from_name(asset.name);
            let ps = create_ps(device, asset.dxbc)?;
            shaders_map.insert(id, ps);
            #[cfg(debug_assertions)]
            {
                hot_reloader.track(id, PathBuf::from(asset.dev_hlsl_path));
            }
        }

        Ok(Self {
            quad_vs,
            params_cb,
            shaders: Rc::new(shaders_map),
            custom_specs: Vec::new(),
            hot_reloader,
            offscreen,
            last_throttled_poll: Instant::now(),
        })
    }

    /// 设备丢失（DEVICE_REMOVED）恢复后，在新 D3D11 设备上重建全部内置与外部已注册材质及离屏通道
    pub fn rebuild_for_device(&mut self, device: &ID3D11Device) -> Result<(), String> {
        self.quad_vs = create_vs(device, MATERIAL_QUAD_VS_DXBC)?;
        self.params_cb = create_dynamic_cb(device, core::mem::size_of::<MaterialParamsCb>())?;
        let mut shaders_map =
            HashMap::with_capacity(BUILTIN_MATERIALS.len() + self.custom_specs.len());

        for asset in BUILTIN_MATERIALS {
            let id = MaterialId::from_name(asset.name);
            shaders_map.insert(id, create_ps(device, asset.dxbc)?);
        }
        for spec in &self.custom_specs {
            shaders_map.insert(spec.id, create_ps(device, &spec.dxbc)?);
        }
        self.shaders = Rc::new(shaders_map);
        self.offscreen.rebuild_for_device(device)?;
        Ok(())
    }

    /// 外部应用直接注册预编译 DXBC 字节码（无需修改 `prism-renderer-d3d11`）
    pub fn register_dxbc(
        &mut self,
        device: &ID3D11Device,
        id: MaterialId,
        dxbc: &[u8],
        dev_hlsl_path: Option<PathBuf>,
    ) -> Result<(), String> {
        let ps = create_ps(device, dxbc)?;
        Rc::make_mut(&mut self.shaders).insert(id, ps);
        if let Some(ref path) = dev_hlsl_path {
            self.hot_reloader.track(id, path.clone());
        }
        if let Some(existing) = self.custom_specs.iter_mut().find(|s| s.id == id) {
            existing.dxbc = std::borrow::Cow::Owned(dxbc.to_vec());
            existing.dev_hlsl_path = dev_hlsl_path;
        } else {
            self.custom_specs.push(MaterialCartridgeSpec::from_dxbc(
                id,
                "custom_dxbc",
                dxbc.to_vec(),
                dev_hlsl_path,
            ));
        }
        Ok(())
    }

    pub fn register_spec(
        &mut self,
        device: &ID3D11Device,
        spec: MaterialCartridgeSpec,
    ) -> Result<(), String> {
        self.register_dxbc(device, spec.id, &spec.dxbc, spec.dev_hlsl_path)
    }

    #[inline]
    pub fn contains(&self, id: MaterialId) -> bool {
        self.shaders.contains_key(&id)
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.shaders.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.shaders.is_empty()
    }

    #[inline]
    pub fn enable_hot_reload(&mut self, enabled: bool) {
        self.hot_reloader.set_enabled(enabled);
        self.offscreen.set_hot_reload_enabled(enabled);
    }

    #[inline]
    pub fn is_hot_reload_enabled(&self) -> bool {
        self.hot_reloader.is_enabled()
    }

    #[inline]
    pub fn offscreen(&self) -> &OffscreenPassRegistry {
        &self.offscreen
    }

    #[inline]
    pub fn offscreen_mut(&mut self) -> &mut OffscreenPassRegistry {
        &mut self.offscreen
    }

    pub fn register_offscreen_ps_dxbc(
        &mut self,
        id: OffscreenSurfaceId,
        dxbc: &[u8],
        dev_hlsl_path: Option<PathBuf>,
    ) -> Result<(), String> {
        self.offscreen.register_ps_dxbc(id, dxbc, dev_hlsl_path)
    }

    pub fn register_offscreen_cs_dxbc(
        &mut self,
        id: OffscreenSurfaceId,
        dxbc: &[u8],
        dev_hlsl_path: Option<PathBuf>,
    ) -> Result<(), String> {
        self.offscreen.register_cs_dxbc(id, dxbc, dev_hlsl_path)
    }

    /// 立即轮询所有已注册的 `dev_hlsl_path` 并热更新变更的材质与离屏着色器（Release 下为零开销空操作）
    pub fn poll_hot_reload(&mut self, device: &ID3D11Device) -> HotReloadReport {
        if !self.hot_reloader.is_enabled() {
            return HotReloadReport::default();
        }
        let map = Rc::make_mut(&mut self.shaders);
        let mut report = self.hot_reloader.poll(device, map);
        self.offscreen.poll_hot_reload(device, &mut report);
        report
    }

    /// 渲染主循环节流轮询（每 250ms 最多检查一次文件变动，避免高频 IO 抖动）
    pub(crate) fn poll_hot_reload_throttled(&mut self, device: &ID3D11Device) {
        if !self.hot_reloader.is_enabled() {
            return;
        }
        if self.last_throttled_poll.elapsed() >= Duration::from_millis(250) {
            self.last_throttled_poll = Instant::now();
            let _ = self.poll_hot_reload(device);
        }
    }

    #[inline]
    pub(crate) fn draw_handle(&self) -> MaterialDrawHandle {
        MaterialDrawHandle {
            quad_vs: self.quad_vs.clone(),
            params_cb: self.params_cb.clone(),
            shaders: Rc::clone(&self.shaders),
        }
    }

    /// 全屏执行指定转场/后处理材质卡带（复用 `vs_material` + `MaterialParamsCb` + `t0=prev, t1=curr` + 实时热重载表）。
    /// 若 `material_id` 未注册则返回 `Ok(false)` 供调用方回退内置着色器。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_fullscreen_material(
        &self,
        gpu: &GpuDeviceContext,
        main_rtv: &ID3D11RenderTargetView,
        blend_opaque: &ID3D11BlendState,
        material_id: MaterialId,
        prev_srv: &ID3D11ShaderResourceView,
        curr_srv: &ID3D11ShaderResourceView,
        uniforms: [[f32; 4]; 4],
        width: u32,
        height: u32,
    ) -> Result<bool, String> {
        let Some(ps) = self.shaders.get(&material_id) else {
            return Ok(false);
        };

        let w = width.max(1) as f32;
        let h = height.max(1) as f32;
        let cb = MaterialParamsCb {
            rect_ltrb: [0.0, 0.0, w, h],
            clip_ltrb: [0.0, 0.0, w, h],
            radii: [0.0; 4],
            meta: [1.0, 0.0, 0.0, 1.0],
            u0: uniforms[0],
            u1: uniforms[1],
            u2: uniforms[2],
            u3: uniforms[3],
        };
        upload_dynamic_buffer(&gpu.context, &self.params_cb, core::slice::from_ref(&cb))?;

        let vp = D3D11_VIEWPORT {
            TopLeftX: 0.0,
            TopLeftY: 0.0,
            Width: w,
            Height: h,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        };
        let cbs = [
            Some(gpu.globals_cb.clone()),
            Some(self.params_cb.clone()),
        ];
        let srvs = [Some(prev_srv.clone()), Some(curr_srv.clone())];
        let null_srvs: [Option<ID3D11ShaderResourceView>; 2] = [None, None];

        unsafe {
            let ctx = &gpu.context;
            ctx.OMSetRenderTargets(Some(&[Some(main_rtv.clone())]), None);
            ctx.OMSetBlendState(blend_opaque, None, 0xFFFF_FFFF);
            ctx.RSSetState(&gpu.rasterizer_state);
            ctx.RSSetViewports(Some(&[vp]));
            ctx.IASetInputLayout(None);
            ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            ctx.VSSetShader(&self.quad_vs, None);
            ctx.PSSetShader(ps, None);
            ctx.VSSetConstantBuffers(0, Some(&cbs));
            ctx.PSSetConstantBuffers(0, Some(&cbs));
            ctx.PSSetShaderResources(0, Some(&srvs));
            ctx.PSSetSamplers(0, Some(&[Some(gpu.linear_sampler.clone())]));
            ctx.Draw(4, 0);
            ctx.PSSetShaderResources(0, Some(&null_srvs));
            ctx.OMSetRenderTargets(None, None);
        }
        Ok(true)
    }
}

/// 在指定 `PaintLayer` 上执行材质卡带绘制批次；返回 `(draw_calls, used_live_capture)`。
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_material_layer(
    gpu: &mut GpuDeviceContext,
    rtv: &ID3D11RenderTargetView,
    backdrop_cache: &mut GlassBackdropCache,
    handle: Option<&MaterialDrawHandle>,
    offscreen: Option<&OffscreenPassRegistry>,
    materials: &[MaterialPrimitive],
    has_backdrop: bool,
    fluid_srv: &ID3D11ShaderResourceView,
    vp: &D3D11_VIEWPORT,
    width: u32,
    height: u32,
) -> Result<(u32, bool), String> {
    if materials.is_empty() {
        return Ok((0, false));
    }
    let Some(handle) = handle else {
        return Ok((0, false));
    };

    let any_live = materials.iter().any(|m| {
        m.needs_live_backdrop && m.opacity > 0.001 && handle.shaders.contains_key(&m.material_id)
    });

    let live_capture_srv = if any_live {
        unsafe {
            let null_srvs: [Option<ID3D11ShaderResourceView>; 5] = [None, None, None, None, None];
            gpu.context.PSSetShaderResources(0, Some(&null_srvs));
            gpu.context.OMSetRenderTargets(None, None);
        }
        backdrop_cache.capture_live_scene_from_rtv(gpu, rtv, width, height)?
    } else {
        None
    };

    let blurred_srv = backdrop_cache.blurred_srv_or_dummy(has_backdrop);
    let default_sharp_srv = backdrop_cache.sharp_srv_or_dummy(has_backdrop);
    let mut draw_calls = 0u32;

    unsafe {
        let ctx = &gpu.context;
        ctx.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
        ctx.OMSetBlendState(&gpu.blend_premul, None, 0xFFFF_FFFF);
        ctx.RSSetState(&gpu.rasterizer_state);
        ctx.RSSetViewports(Some(&[*vp]));
        ctx.IASetInputLayout(None);
        ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
        ctx.VSSetShader(&handle.quad_vs, None);
        let cbs = [
            Some(gpu.globals_cb.clone()),
            Some(handle.params_cb.clone()),
        ];
        ctx.VSSetConstantBuffers(0, Some(&cbs));
        ctx.PSSetConstantBuffers(0, Some(&cbs));
        ctx.PSSetSamplers(0, Some(&[Some(gpu.linear_sampler.clone())]));

        for mat in materials {
            if mat.opacity <= 0.001 {
                continue;
            }
            let Some(ps) = handle.shaders.get(&mat.material_id) else {
                continue;
            };
            let (sharp_srv, live_flag) = if mat.needs_live_backdrop {
                if let Some(ref cap) = live_capture_srv {
                    (cap, 1.0f32)
                } else {
                    (default_sharp_srv, 0.0f32)
                }
            } else {
                (default_sharp_srv, 0.0f32)
            };
            let t3_srv = offscreen.map(|o| o.srv_or_dummy(mat.offscreen_t3).clone());
            let t4_srv = offscreen.map(|o| o.srv_or_dummy(mat.offscreen_t4).clone());

            let cb = MaterialParamsCb {
                rect_ltrb: mat.rect,
                clip_ltrb: mat.clip,
                radii: mat.radii,
                meta: [
                    mat.opacity.clamp(0.0, 1.0),
                    mat.padding_px.max(0.0),
                    live_flag,
                    0.0,
                ],
                u0: mat.uniforms[0],
                u1: mat.uniforms[1],
                u2: mat.uniforms[2],
                u3: mat.uniforms[3],
            };
            upload_dynamic_buffer(ctx, &handle.params_cb, core::slice::from_ref(&cb))?;

            ctx.PSSetShader(ps, None);
            ctx.PSSetShaderResources(
                0,
                Some(&[
                    Some(blurred_srv.clone()),
                    Some(sharp_srv.clone()),
                    Some(fluid_srv.clone()),
                    t3_srv,
                    t4_srv,
                ]),
            );
            ctx.Draw(4, 0);
            draw_calls += 1;
        }
        let null_srvs: [Option<ID3D11ShaderResourceView>; 5] = [None, None, None, None, None];
        ctx.PSSetShaderResources(0, Some(&null_srvs));
    }

    Ok((draw_calls, live_capture_srv.is_some()))
}
