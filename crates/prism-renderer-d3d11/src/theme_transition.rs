//! 纯 GPU 径向波纹切主题转场管线（零拷贝 `CopyResource` 旧帧快照 + 单 Pass 全屏 `ps_theme_ripple`）
//!
//! - 稳态（`scene.theme_transition == None`）自动释放中间纹理，零额外内存带宽、零额外 DrawCall；
//! - `capture_prev == true` 时将主后缓冲 / 离屏 RT 零拷贝保存至 `prev_frame`；
//! - `progress ∈ [0.0, 1.0)` 时先将新主题渲染至 `curr_frame`，再单次全屏 `ps_theme_ripple` 混合输出至主 RTV。

use crate::atlas::GlyphTextureAtlas;
use crate::batcher::{CompiledFrameBatches, ScenePrimitiveList};
use crate::device::GpuDeviceContext;
use crate::device_helpers::{
    create_dynamic_cb, create_opaque_blend_state, create_ps, create_vs, upload_dynamic_buffer,
};
use crate::execute_passes_on_rtv_with_materials;
use crate::glass_backdrop::GlassBackdropCache;
use crate::material_registry::MaterialRegistry;
use crate::material_slot::MaterialId;
use prism_math::{Color, PhysicalPx, Point};
use windows::core::Interface;
use windows::Win32::Graphics::Direct3D::D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

const FULLSCREEN_VS_DXBC: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/backdrop_vs.cso"));
pub(crate) const THEME_RIPPLE_PS_DXBC: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/theme_ripple_ps.cso"));

/// 场景级径向/卡带切主题转场参数（默认 `None` 时稳态 0 开销）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThemeTransitionSpec {
    /// 波纹扩散圆心（物理像素坐标）
    pub origin: Point<PhysicalPx>,
    /// 转场归一化进度（`0.0..1.0` 期间执行波纹混合，`>= 1.0` 自动回落直绘主 RTV）
    pub progress: f32,
    /// 波前光刃 / 氛围环色彩
    pub ring_color: Color,
    /// 为 `true` 时在清屏绘制当前帧前，将上一帧后缓冲零拷贝 `CopyResource` 保存至 `prev_frame`
    pub capture_prev: bool,
    /// 可选可插拔转场材质卡带 ID（`Some(id)` 且已注册时走 `MaterialRegistry` 全屏渲染并支持 Debug 热重载）
    pub material_id: Option<MaterialId>,
    /// 透传给转场材质卡带 `u2` 的 16B 自定义参数
    pub custom_params: [f32; 4],
}

impl ThemeTransitionSpec {
    #[inline]
    pub const fn new(
        origin: Point<PhysicalPx>,
        progress: f32,
        ring_color: Color,
        capture_prev: bool,
    ) -> Self {
        Self {
            origin,
            progress,
            ring_color,
            capture_prev,
            material_id: None,
            custom_params: [0.0; 4],
        }
    }

    #[inline]
    pub const fn with_material(mut self, material_id: MaterialId) -> Self {
        self.material_id = Some(material_id);
        self
    }

    #[inline]
    pub const fn with_custom_params(mut self, custom_params: [f32; 4]) -> Self {
        self.custom_params = custom_params;
        self
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct RippleParamsCpu {
    origin_progress_feather: [f32; 4],
    ring_color_pm: [f32; 4],
}

struct SnapshotTexture {
    tex: ID3D11Texture2D,
    srv: ID3D11ShaderResourceView,
}

impl SnapshotTexture {
    fn create(device: &ID3D11Device, width: u32, height: u32) -> Result<Self, String> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width.max(1),
            Height: height.max(1),
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let mut tex: Option<ID3D11Texture2D> = None;
        let mut srv: Option<ID3D11ShaderResourceView> = None;
        unsafe {
            device
                .CreateTexture2D(&desc, None, Some(&mut tex))
                .map_err(|e| format!("ThemeTransition prev CreateTexture2D failed: {e}"))?;
            let tex = tex.ok_or_else(|| "ThemeTransition prev texture is None".to_string())?;
            device
                .CreateShaderResourceView(&tex, None, Some(&mut srv))
                .map_err(|e| format!("ThemeTransition prev CreateSRV failed: {e}"))?;
            let srv = srv.ok_or_else(|| "ThemeTransition prev SRV is None".to_string())?;
            Ok(Self { tex, srv })
        }
    }
}

struct OffscreenFrameTarget {
    _tex: ID3D11Texture2D,
    rtv: ID3D11RenderTargetView,
    srv: ID3D11ShaderResourceView,
}

impl OffscreenFrameTarget {
    fn create(device: &ID3D11Device, width: u32, height: u32) -> Result<Self, String> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width.max(1),
            Height: height.max(1),
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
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
                .map_err(|e| format!("ThemeTransition curr CreateTexture2D failed: {e}"))?;
            let tex = tex.ok_or_else(|| "ThemeTransition curr texture is None".to_string())?;
            device
                .CreateRenderTargetView(&tex, None, Some(&mut rtv))
                .map_err(|e| format!("ThemeTransition curr CreateRTV failed: {e}"))?;
            device
                .CreateShaderResourceView(&tex, None, Some(&mut srv))
                .map_err(|e| format!("ThemeTransition curr CreateSRV failed: {e}"))?;
            let rtv = rtv.ok_or_else(|| "ThemeTransition curr RTV is None".to_string())?;
            let srv = srv.ok_or_else(|| "ThemeTransition curr SRV is None".to_string())?;
            Ok(Self {
                _tex: tex,
                rtv,
                srv,
            })
        }
    }
}

pub struct ThemeTransitionCache {
    fullscreen_vs: ID3D11VertexShader,
    ripple_ps: ID3D11PixelShader,
    ripple_cb: ID3D11Buffer,
    blend_opaque: ID3D11BlendState,

    width: u32,
    height: u32,
    prev_frame: Option<SnapshotTexture>,
    curr_frame: Option<OffscreenFrameTarget>,
    has_prev_capture: bool,
}

impl ThemeTransitionCache {
    pub fn new(device: &ID3D11Device) -> Result<Self, String> {
        let fullscreen_vs = create_vs(device, FULLSCREEN_VS_DXBC)?;
        let ripple_ps = create_ps(device, THEME_RIPPLE_PS_DXBC)?;
        let ripple_cb = create_dynamic_cb(device, core::mem::size_of::<RippleParamsCpu>())?;
        let blend_opaque = create_opaque_blend_state(device)?;

        Ok(Self {
            fullscreen_vs,
            ripple_ps,
            ripple_cb,
            blend_opaque,
            width: 0,
            height: 0,
            prev_frame: None,
            curr_frame: None,
            has_prev_capture: false,
        })
    }

    pub fn invalidate(&mut self) {
        self.prev_frame = None;
        self.curr_frame = None;
        self.has_prev_capture = false;
        self.width = 0;
        self.height = 0;
    }

    pub fn capture_prev_from_rtv(
        &mut self,
        gpu: &GpuDeviceContext,
        main_rtv: &ID3D11RenderTargetView,
        width: u32,
        height: u32,
    ) -> Result<(), String> {
        let width = width.max(1);
        let height = height.max(1);
        if self.width != width || self.height != height {
            self.prev_frame = None;
            self.curr_frame = None;
            self.has_prev_capture = false;
            self.width = width;
            self.height = height;
        }
        if self.prev_frame.is_none() {
            self.prev_frame = Some(SnapshotTexture::create(&gpu.device, width, height)?);
        }
        let prev = self
            .prev_frame
            .as_ref()
            .ok_or_else(|| "prev_frame target missing".to_string())?;

        unsafe {
            gpu.context.OMSetRenderTargets(None, None);
            let src_res = main_rtv.GetResource().map_err(|e| format!("GetResource failed: {e}"))?;
            let src_tex: ID3D11Texture2D = src_res
                .cast()
                .map_err(|e| format!("Cast main RTV resource to ID3D11Texture2D failed: {e}"))?;
            let mut src_desc = D3D11_TEXTURE2D_DESC::default();
            src_tex.GetDesc(&mut src_desc);
            if src_desc.Width == width
                && src_desc.Height == height
                && src_desc.Format == DXGI_FORMAT_B8G8R8A8_UNORM
            {
                gpu.context.CopyResource(&prev.tex, &src_tex);
                self.has_prev_capture = true;
            }
        }
        Ok(())
    }

    fn can_composite(&self, width: u32, height: u32) -> bool {
        self.has_prev_capture
            && self.width == width
            && self.height == height
            && self.prev_frame.is_some()
    }

    fn ensure_curr_rtv(
        &mut self,
        device: &ID3D11Device,
        width: u32,
        height: u32,
    ) -> Result<ID3D11RenderTargetView, String> {
        if self.width != width || self.height != height || self.curr_frame.is_none() {
            self.curr_frame = Some(OffscreenFrameTarget::create(device, width, height)?);
        }
        self.curr_frame
            .as_ref()
            .map(|c| c.rtv.clone())
            .ok_or_else(|| "curr_frame target missing".to_string())
    }

    fn composite_ripple(
        &self,
        gpu: &GpuDeviceContext,
        main_rtv: &ID3D11RenderTargetView,
        materials: &MaterialRegistry,
        spec: &ThemeTransitionSpec,
        width: u32,
        height: u32,
    ) -> Result<(), String> {
        let prev = self
            .prev_frame
            .as_ref()
            .ok_or_else(|| "prev_frame missing for ripple composite".to_string())?;
        let curr = self
            .curr_frame
            .as_ref()
            .ok_or_else(|| "curr_frame missing for ripple composite".to_string())?;

        if let Some(material_id) = spec.material_id {
            let w = width.max(1) as f32;
            let h = height.max(1) as f32;
            let ox = spec.origin.x.0;
            let oy = spec.origin.y.0;
            let max_r = ox
                .hypot(oy)
                .max((ox - w).hypot(oy))
                .max(ox.hypot(oy - h))
                .max((ox - w).hypot(oy - h));
            let uniforms = [
                [ox, oy, spec.progress.clamp(0.0, 1.0), 0.0],
                spec.ring_color.to_premultiplied_linear_array(),
                spec.custom_params,
                [max_r, 0.0, 0.0, 0.0],
            ];
            if materials.render_fullscreen_material(
                gpu,
                main_rtv,
                &self.blend_opaque,
                material_id,
                &prev.srv,
                &curr.srv,
                uniforms,
                width,
                height,
            )? {
                return Ok(());
            }
        }

        let params = RippleParamsCpu {
            origin_progress_feather: [
                spec.origin.x.0,
                spec.origin.y.0,
                spec.progress.clamp(0.0, 1.0),
                22.0,
            ],
            ring_color_pm: spec.ring_color.to_premultiplied_linear_array(),
        };
        upload_dynamic_buffer(&gpu.context, &self.ripple_cb, core::slice::from_ref(&params))?;

        let vp = D3D11_VIEWPORT {
            TopLeftX: 0.0,
            TopLeftY: 0.0,
            Width: width.max(1) as f32,
            Height: height.max(1) as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        };
        let null_srvs: [Option<ID3D11ShaderResourceView>; 2] = [None, None];
        let srvs = [Some(prev.srv.clone()), Some(curr.srv.clone())];

        unsafe {
            let ctx = &gpu.context;
            ctx.OMSetRenderTargets(Some(&[Some(main_rtv.clone())]), None);
            ctx.OMSetBlendState(&self.blend_opaque, None, 0xFFFF_FFFF);
            ctx.RSSetState(&gpu.rasterizer_state);
            ctx.RSSetViewports(Some(&[vp]));
            ctx.IASetInputLayout(None);
            ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            ctx.VSSetShader(&self.fullscreen_vs, None);
            ctx.PSSetShader(&self.ripple_ps, None);
            ctx.PSSetConstantBuffers(0, Some(&[Some(gpu.globals_cb.clone())]));
            ctx.PSSetConstantBuffers(1, Some(&[Some(self.ripple_cb.clone())]));
            ctx.PSSetShaderResources(0, Some(&srvs));
            ctx.PSSetSamplers(0, Some(&[Some(gpu.linear_sampler.clone())]));
            ctx.Draw(3, 0);
            ctx.PSSetShaderResources(0, Some(&null_srvs));
            ctx.OMSetRenderTargets(None, None);
        }
        Ok(())
    }
}

/// 统一帧执行入口：无转场时直绘主 RTV（0 额外开销），转场进行时自动走 `curr_frame` + 单 Pass 全屏转场（支持材质卡带或内置回退）。
#[allow(clippy::too_many_arguments)]
pub(crate) fn execute_scene_with_transition(
    gpu: &mut GpuDeviceContext,
    main_rtv: &ID3D11RenderTargetView,
    atlas: &GlyphTextureAtlas,
    backdrop_cache: &mut GlassBackdropCache,
    transition_cache: &mut ThemeTransitionCache,
    materials: &mut MaterialRegistry,
    scene: &ScenePrimitiveList,
    batches: &CompiledFrameBatches,
    width: u32,
    height: u32,
) -> Result<u32, String> {
    let Some(spec) = scene.theme_transition else {
        if transition_cache.prev_frame.is_some() || transition_cache.curr_frame.is_some() {
            transition_cache.invalidate();
        }
        return execute_passes_on_rtv_with_materials(
            gpu,
            main_rtv,
            atlas,
            backdrop_cache,
            Some(materials),
            scene,
            batches,
            width,
            height,
        );
    };

    if spec.capture_prev {
        transition_cache.capture_prev_from_rtv(gpu, main_rtv, width, height)?;
    }

    let active_ripple = spec.progress >= 0.0
        && spec.progress < 1.0
        && transition_cache.can_composite(width, height);

    if active_ripple {
        let curr_rtv = transition_cache.ensure_curr_rtv(&gpu.device, width, height)?;
        let mut dc = execute_passes_on_rtv_with_materials(
            gpu,
            &curr_rtv,
            atlas,
            backdrop_cache,
            Some(materials),
            scene,
            batches,
            width,
            height,
        )?;
        transition_cache.composite_ripple(gpu, main_rtv, materials, &spec, width, height)?;
        dc += 1;
        Ok(dc)
    } else {
        execute_passes_on_rtv_with_materials(
            gpu,
            main_rtv,
            atlas,
            backdrop_cache,
            Some(materials),
            scene,
            batches,
            width,
            height,
        )
    }
}
