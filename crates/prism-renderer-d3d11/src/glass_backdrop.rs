//! 纯 GPU 氛围底图生成与双程可分离高斯模糊缓存（Liuli Glassmorphism）
//!
//! - 全分辨率 `sharp_tex`（R16G16B16A16_FLOAT 线性光强空间）存储细腻无色带的氛围极光散景底图；
//! - 半分辨率 ping-pong `blur_a`/`blur_b` 执行 13-tap 可分离高斯模糊（支持 2 轮大半径平滑迭代）；
//! - 脏键 `(width, height, backdrop_bits)` 未变化时零额外离屏 Pass，稳态帧仅 1 次 Blit DrawCall！

use crate::backdrop_wallpaper::{WallpaperTextureCache, BACKDROP_WALLPAPER_PS_DXBC};
use crate::device::GpuDeviceContext;
use crate::device_helpers::{
    create_dummy_1x1_srv, create_dynamic_cb, create_opaque_blend_state, create_ps, create_vs,
    upload_dynamic_buffer,
};
use crate::fluid_sim::FluidFieldSim;
use prism_math::Color;
use std::sync::Arc;
use windows::core::Interface;
use windows::Win32::Graphics::Direct3D::D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_SAMPLE_DESC,
};

const BACKDROP_VS_DXBC: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/backdrop_vs.cso"));
const BACKDROP_GEN_PS_DXBC: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/backdrop_gen_ps.cso"));
const BACKDROP_BLUR_PS_DXBC: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/backdrop_blur_ps.cso"));
const BACKDROP_BLIT_PS_DXBC: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/backdrop_blit_ps.cso"));

/// 场景级纯 GPU 氛围毛玻璃底图参数（支持三层山脊极光底图或自定义 WIC 本地壁纸）
#[derive(Debug, Clone)]
pub struct SceneBackdrop {
    pub base_top: Color,
    pub base_bottom: Color,
    pub orb_a: Color,
    pub orb_b: Color,
    pub orb_c: Color,
    pub blur_radius_px: f32,
    pub grain_strength: f32,
    pub window_opacity: f32,
    /// 实时光学色彩饱和提纯倍率（默认 `1.28`，范围 `0.70..=1.80`）
    pub saturation_boost: f32,
    /// 实时光学边缘凸透镜折射 / 色散 / 高光与追光倍率（默认 `1.20`，范围 `0.0..=2.0`）
    pub refraction_scale: f32,
    /// 实时光学底图与磨砂玻璃微对比度倍率（默认 `1.18`，范围 `0.70..=1.60`）
    pub contrast_boost: f32,
    /// 曲面微反光玻璃屏背景强度（默认 `0.0` 关闭，保持向后兼容；`1.0` 开启 1800R 曲面玻璃光学着色）
    pub curved_glass: f32,
    /// GPU 实时弥散极光网格强度（默认 `0.0` 关闭，保持 100% 原静态缓存零开销；`1.0` 开启极光）
    pub aurora_mesh: f32,
    /// 极光色盘编号（`0 = 午夜极光 / 1 = 深海潮汐 / 2 = 琥珀日落`）
    pub aurora_mood: u8,
    /// 极光漂移速度倍率（默认 `1.0`，`0.0` 静态冻结）
    pub aurora_speed: f32,
    pub wallpaper_bytes: Option<Arc<[u8]>>,
    pub wallpaper_key: u64,
}

impl SceneBackdrop {
    pub fn with_wallpaper(mut self, key: u64, bytes: Option<Arc<[u8]>>) -> Self {
        self.wallpaper_key = key;
        self.wallpaper_bytes = bytes;
        self
    }
}

impl PartialEq for SceneBackdrop {
    fn eq(&self, other: &Self) -> bool {
        self.base_top == other.base_top
            && self.base_bottom == other.base_bottom
            && self.orb_a == other.orb_a
            && self.orb_b == other.orb_b
            && self.orb_c == other.orb_c
            && self.blur_radius_px == other.blur_radius_px
            && self.grain_strength == other.grain_strength
            && self.window_opacity == other.window_opacity
            && self.saturation_boost == other.saturation_boost
            && self.refraction_scale == other.refraction_scale
            && self.contrast_boost == other.contrast_boost
            && self.curved_glass == other.curved_glass
            && self.aurora_mesh == other.aurora_mesh
            && self.aurora_mood == other.aurora_mood
            && self.aurora_speed == other.aurora_speed
            && self.wallpaper_key == other.wallpaper_key
            && self.wallpaper_bytes.is_some() == other.wallpaper_bytes.is_some()
    }
}

impl Default for SceneBackdrop {
    fn default() -> Self {
        Self {
            base_top: Color::from_rgba8(14, 21, 38, 255),
            base_bottom: Color::from_rgba8(9, 13, 26, 255),
            orb_a: Color::from_rgba8(56, 189, 248, 175),
            orb_b: Color::from_rgba8(168, 85, 247, 155),
            orb_c: Color::from_rgba8(45, 212, 191, 145),
            blur_radius_px: 22.0,
            grain_strength: 0.35,
            window_opacity: 0.96,
            saturation_boost: 1.28,
            refraction_scale: 1.20,
            contrast_boost: 1.18,
            curved_glass: 0.0,
            aurora_mesh: 0.0,
            aurora_mood: 0,
            aurora_speed: 1.0,
            wallpaper_bytes: None,
            wallpaper_key: 0,
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct BackdropParamsCpu {
    base_top: [f32; 4],
    base_bottom: [f32; 4],
    orb_a: [f32; 4],
    orb_b: [f32; 4],
    orb_c: [f32; 4],
    blur_dir_step: [f32; 4],
    extra_params: [f32; 4],
    /// xy = normalized cursor_uv (0..1), z = cursor_active (1.0 / 0.0), w = fluid_time_secs
    curved_params: [f32; 4],
    /// x = aurora_mesh, y = mood (0/1/2), z = speed, w = cursor_attract
    aurora_params: [f32; 4],
}

const _: () = assert!(core::mem::size_of::<BackdropParamsCpu>() == 144);

struct RenderTexture {
    _tex: ID3D11Texture2D,
    rtv: ID3D11RenderTargetView,
    srv: ID3D11ShaderResourceView,
}

impl RenderTexture {
    fn create(device: &ID3D11Device, width: u32, height: u32) -> Result<Self, String> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width.max(1),
            Height: height.max(1),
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
                .map_err(|e| format!("GlassBackdrop CreateTexture2D({width}x{height}) failed: {e}"))?;
            let tex = tex.ok_or_else(|| "GlassBackdrop texture is None".to_string())?;
            device
                .CreateRenderTargetView(&tex, None, Some(&mut rtv))
                .map_err(|e| format!("GlassBackdrop CreateRTV failed: {e}"))?;
            device
                .CreateShaderResourceView(&tex, None, Some(&mut srv))
                .map_err(|e| format!("GlassBackdrop CreateSRV failed: {e}"))?;
            let rtv = rtv.ok_or_else(|| "GlassBackdrop RTV is None".to_string())?;
            let srv = srv.ok_or_else(|| "GlassBackdrop SRV is None".to_string())?;
            Ok(Self {
                _tex: tex,
                rtv,
                srv,
            })
        }
    }
}

struct SceneCaptureTexture {
    tex: ID3D11Texture2D,
    srv: ID3D11ShaderResourceView,
    width: u32,
    height: u32,
}

impl SceneCaptureTexture {
    fn create(device: &ID3D11Device, width: u32, height: u32) -> Result<Self, String> {
        let width = width.max(1);
        let height = height.max(1);
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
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
                .map_err(|e| format!("SceneCapture CreateTexture2D({width}x{height}) failed: {e}"))?;
            let tex = tex.ok_or_else(|| "SceneCapture texture is None".to_string())?;
            device
                .CreateShaderResourceView(&tex, None, Some(&mut srv))
                .map_err(|e| format!("SceneCapture CreateSRV failed: {e}"))?;
            let srv = srv.ok_or_else(|| "SceneCapture SRV is None".to_string())?;
            Ok(Self { tex, srv, width, height })
        }
    }
}

type DirtyKey = (u32, u32, [u32; 24], u64, bool);
type AuroraDynKey = (u32, Option<[u32; 2]>);

pub struct GlassBackdropCache {
    backdrop_vs: ID3D11VertexShader,
    backdrop_gen_ps: ID3D11PixelShader,
    backdrop_wallpaper_ps: ID3D11PixelShader,
    backdrop_blur_ps: ID3D11PixelShader,
    backdrop_blit_ps: ID3D11PixelShader,
    backdrop_cb: ID3D11Buffer,
    blend_opaque: ID3D11BlendState,
    dummy_srv: ID3D11ShaderResourceView,

    tex_width: u32,
    tex_height: u32,
    blur_width: u32,
    blur_height: u32,
    sharp: Option<RenderTexture>,
    blur_a: Option<RenderTexture>,
    blur_b: Option<RenderTexture>,
    scene_capture: Option<SceneCaptureTexture>,

    wallpaper_cache: WallpaperTextureCache,
    pub(crate) fluid_sim: FluidFieldSim,
    dirty_key: Option<DirtyKey>,
    aurora_dyn_key: Option<AuroraDynKey>,
    recompute_count: u64,
    live_capture_count: u64,
}

impl GlassBackdropCache {
    pub fn new(device: &ID3D11Device) -> Result<Self, String> {
        let backdrop_vs = create_vs(device, BACKDROP_VS_DXBC)?;
        let backdrop_gen_ps = create_ps(device, BACKDROP_GEN_PS_DXBC)?;
        let backdrop_wallpaper_ps = create_ps(device, BACKDROP_WALLPAPER_PS_DXBC)?;
        let backdrop_blur_ps = create_ps(device, BACKDROP_BLUR_PS_DXBC)?;
        let backdrop_blit_ps = create_ps(device, BACKDROP_BLIT_PS_DXBC)?;
        let backdrop_cb = create_dynamic_cb(device, core::mem::size_of::<BackdropParamsCpu>())?;
        let blend_opaque = create_opaque_blend_state(device)?;
        let dummy_srv = create_dummy_1x1_srv(device)?;
        let fluid_sim = FluidFieldSim::new(device)?;

        Ok(Self {
            backdrop_vs,
            backdrop_gen_ps,
            backdrop_wallpaper_ps,
            backdrop_blur_ps,
            backdrop_blit_ps,
            backdrop_cb,
            blend_opaque,
            dummy_srv,
            tex_width: 0,
            tex_height: 0,
            blur_width: 0,
            blur_height: 0,
            sharp: None,
            blur_a: None,
            blur_b: None,
            scene_capture: None,
            wallpaper_cache: WallpaperTextureCache::default(),
            fluid_sim,
            dirty_key: None,
            aurora_dyn_key: None,
            recompute_count: 0,
            live_capture_count: 0,
        })
    }

    pub fn recompute_count(&self) -> u64 {
        self.recompute_count
    }

    pub fn live_capture_count(&self) -> u64 {
        self.live_capture_count
    }

    pub fn has_live_scene_capture(&self) -> bool {
        self.scene_capture.is_some()
    }

    pub fn release_live_scene_capture(&mut self) {
        self.scene_capture = None;
    }

    /// 跨层实时场景捕获（纯 GPU `CopyResource`，零 CPU 同步）：
    /// 仅在 `Overlay` 层存在 `liquid_lens > 0.0` 图元时按需懒分配并拷贝当前 RT 纹理供液态玻璃实时折射底层文字与 UI。
    pub fn capture_live_scene_from_rtv(
        &mut self,
        gpu: &GpuDeviceContext,
        rtv: &ID3D11RenderTargetView,
        width: u32,
        height: u32,
    ) -> Result<Option<ID3D11ShaderResourceView>, String> {
        let width = width.max(1);
        let height = height.max(1);
        let needs_alloc = match self.scene_capture {
            Some(ref cap) => cap.width != width || cap.height != height,
            None => true,
        };
        if needs_alloc {
            self.scene_capture = Some(SceneCaptureTexture::create(&gpu.device, width, height)?);
        }
        let cap = self
            .scene_capture
            .as_ref()
            .ok_or_else(|| "scene_capture target missing".to_string())?;
        unsafe {
            let src_res = rtv.GetResource().map_err(|e| format!("LiveCapture GetResource failed: {e}"))?;
            let src_tex: ID3D11Texture2D = src_res
                .cast()
                .map_err(|e| format!("LiveCapture cast RTV resource failed: {e}"))?;
            let mut src_desc = D3D11_TEXTURE2D_DESC::default();
            src_tex.GetDesc(&mut src_desc);
            if src_desc.Width == width
                && src_desc.Height == height
                && src_desc.Format == DXGI_FORMAT_B8G8R8A8_UNORM
            {
                gpu.context.CopyResource(&cap.tex, &src_tex);
                self.live_capture_count = self.live_capture_count.saturating_add(1);
                return Ok(Some(cap.srv.clone()));
            }
        }
        Ok(None)
    }

    pub fn wallpaper_decode_count(&self) -> u64 {
        self.wallpaper_cache.decode_count()
    }

    pub fn dummy_srv(&self) -> &ID3D11ShaderResourceView {
        &self.dummy_srv
    }

    pub fn blurred_srv_or_dummy(&self, has_backdrop: bool) -> &ID3D11ShaderResourceView {
        if has_backdrop {
            if let Some(ref b) = self.blur_b {
                return &b.srv;
            }
        }
        &self.dummy_srv
    }

    pub fn sharp_srv_or_dummy(&self, has_backdrop: bool) -> &ID3D11ShaderResourceView {
        if has_backdrop {
            if let Some(ref s) = self.sharp {
                return &s.srv;
            }
        }
        &self.dummy_srv
    }

    /// 按需更新全分辨率氛围底图与半分辨率 13-tap 双程高斯模糊纹理，并将清晰底图 Blit 至主 RTV。
    /// 缓存命中时仅执行 1 次全屏 Blit DrawCall（零重复模糊）。
    #[allow(clippy::too_many_arguments)]
    pub fn prepare_and_blit(
        &mut self,
        gpu: &GpuDeviceContext,
        main_rtv: &ID3D11RenderTargetView,
        backdrop: &SceneBackdrop,
        width: u32,
        height: u32,
        cursor_pos: Option<[f32; 2]>,
        fluid_time: f32,
    ) -> Result<u32, String> {
        let width = width.max(1);
        let height = height.max(1);
        let key = build_dirty_key(width, height, backdrop);
        let is_aurora = backdrop.aurora_mesh > 0.001;
        let dyn_key = is_aurora.then(|| {
            (f32_bits(fluid_time), cursor_pos.map(|[x, y]| [f32_bits(x), f32_bits(y)]))
        });
        let mut draw_calls = 0u32;

        let needs_recompute = self.dirty_key != Some(key)
            || self.sharp.is_none()
            || self.blur_b.is_none()
            || (is_aurora && self.aurora_dyn_key != dyn_key);

        if needs_recompute {
            self.ensure_targets(&gpu.device, width, height)?;
            draw_calls += self.recompute_cache(gpu, backdrop, width, height, cursor_pos, fluid_time)?;
            self.dirty_key = Some(key);
            self.aurora_dyn_key = dyn_key;
            self.recompute_count = self.recompute_count.saturating_add(1);
        }

        // 将全分辨率清晰氛围底图 Blit 到主 RTV（应用曲面微反光玻璃 + 外窗口圆角裁剪 + 穿透孔洞 + 整体透明度）
        self.blit_sharp_to_main(gpu, main_rtv, backdrop, width, height, cursor_pos, fluid_time)?;
        draw_calls += 1;

        Ok(draw_calls)
    }

    fn ensure_targets(&mut self, device: &ID3D11Device, width: u32, height: u32) -> Result<(), String> {
        if self.tex_width == width && self.tex_height == height && self.sharp.is_some() {
            return Ok(());
        }
        let bw = (width / 2).max(1);
        let bh = (height / 2).max(1);
        self.sharp = Some(RenderTexture::create(device, width, height)?);
        self.blur_a = Some(RenderTexture::create(device, bw, bh)?);
        self.blur_b = Some(RenderTexture::create(device, bw, bh)?);
        self.tex_width = width;
        self.tex_height = height;
        self.blur_width = bw;
        self.blur_height = bh;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn recompute_cache(
        &mut self,
        gpu: &GpuDeviceContext,
        backdrop: &SceneBackdrop,
        width: u32,
        height: u32,
        cursor_pos: Option<[f32; 2]>,
        fluid_time: f32,
    ) -> Result<u32, String> {
        let is_aurora = backdrop.aurora_mesh > 0.001;
        let wallpaper = if is_aurora {
            None
        } else {
            self.wallpaper_cache.resolve(
                &gpu.device,
                backdrop.wallpaper_key,
                backdrop.wallpaper_bytes.as_deref(),
            )
        };
        let sharp = self.sharp.as_ref().ok_or("sharp target missing")?;
        let blur_a = self.blur_a.as_ref().ok_or("blur_a target missing")?;
        let blur_b = self.blur_b.as_ref().ok_or("blur_b target missing")?;

        let ctx = &gpu.context;
        let mut passes = 0u32;
        let (eff_cursor, eff_time) = if is_aurora {
            (cursor_pos, fluid_time)
        } else {
            (None, 0.0)
        };
        let mut params = encode_backdrop_params(backdrop, width, height, [0.0, 0.0], eff_cursor, eff_time);
        let full_vp = make_viewport(width, height);
        let half_vp = make_viewport(self.blur_width, self.blur_height);
        let null_srv: [Option<ID3D11ShaderResourceView>; 1] = [None];

        unsafe {
            ctx.OMSetBlendState(&self.blend_opaque, None, 0xFFFF_FFFF);
            ctx.RSSetState(&gpu.rasterizer_state);
            ctx.IASetInputLayout(None);
            ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            ctx.VSSetShader(&self.backdrop_vs, None);
            ctx.PSSetSamplers(0, Some(&[Some(gpu.linear_sampler.clone())]));

            // Pass 0: 生成全分辨率线性空间底图（自定义 WIC 壁纸或三层山脊回落）-> sharp_tex
            if let Some((wp_srv, img_aspect)) = wallpaper {
                params.extra_params[2] = img_aspect;
                upload_dynamic_buffer(ctx, &self.backdrop_cb, core::slice::from_ref(&params))?;
                ctx.OMSetRenderTargets(Some(&[Some(sharp.rtv.clone())]), None);
                ctx.RSSetViewports(Some(&[full_vp]));
                ctx.PSSetConstantBuffers(1, Some(&[Some(self.backdrop_cb.clone())]));
                ctx.PSSetShaderResources(0, Some(&[Some(wp_srv)]));
                ctx.PSSetShader(&self.backdrop_wallpaper_ps, None);
                ctx.Draw(3, 0);
                ctx.PSSetShaderResources(0, Some(&null_srv));
                ctx.OMSetRenderTargets(None, None);
            } else {
                upload_dynamic_buffer(ctx, &self.backdrop_cb, core::slice::from_ref(&params))?;
                ctx.PSSetShaderResources(0, Some(&null_srv));
                ctx.OMSetRenderTargets(Some(&[Some(sharp.rtv.clone())]), None);
                ctx.RSSetViewports(Some(&[full_vp]));
                ctx.PSSetConstantBuffers(1, Some(&[Some(self.backdrop_cb.clone())]));
                ctx.PSSetShader(&self.backdrop_gen_ps, None);
                ctx.Draw(3, 0);
                ctx.OMSetRenderTargets(None, None);
            }
            passes += 1;

            // 可分离 13-tap 高斯模糊（半分辨率 ping-pong，大半径自动执行 2 轮无条纹迭代）
            ctx.RSSetViewports(Some(&[half_vp]));
            ctx.PSSetShader(&self.backdrop_blur_ps, None);

            let radius = backdrop.blur_radius_px.clamp(0.0, 64.0);
            let (w_f, h_f) = (width as f32, height as f32);
            let (rounds, steps_px): (usize, [f32; 2]) = if radius <= 0.5 {
                (1, [0.0, 0.0])
            } else if is_aurora {
                // 极光弥散光斑天然柔滑，每帧仅 1 轮半分辨率可分离模糊即可供所有玻璃卡透出动态流光
                (1, [(radius / 7.5).clamp(1.0, 3.2), 0.0])
            } else if radius <= 12.0 {
                (1, [(radius / 6.0).clamp(0.5, 2.0), 0.0])
            } else {
                (2, [(radius / 10.0).clamp(1.2, 3.6), (radius / 8.5).clamp(1.4, 4.2)])
            };

            for (round_idx, &step_px) in steps_px.iter().take(rounds).enumerate() {
                let h_src = if round_idx == 0 { &sharp.srv } else { &blur_b.srv };
                params.blur_dir_step[0] = step_px / w_f;
                params.blur_dir_step[1] = 0.0;
                upload_dynamic_buffer(ctx, &self.backdrop_cb, core::slice::from_ref(&params))?;
                ctx.PSSetShaderResources(0, Some(&null_srv));
                ctx.OMSetRenderTargets(Some(&[Some(blur_a.rtv.clone())]), None);
                ctx.PSSetShaderResources(0, Some(&[Some(h_src.clone())]));
                ctx.Draw(3, 0);
                ctx.PSSetShaderResources(0, Some(&null_srv));
                ctx.OMSetRenderTargets(None, None);
                passes += 1;

                params.blur_dir_step[0] = 0.0;
                params.blur_dir_step[1] = step_px / h_f;
                upload_dynamic_buffer(ctx, &self.backdrop_cb, core::slice::from_ref(&params))?;
                ctx.OMSetRenderTargets(Some(&[Some(blur_b.rtv.clone())]), None);
                ctx.PSSetShaderResources(0, Some(&[Some(blur_a.srv.clone())]));
                ctx.Draw(3, 0);
                ctx.PSSetShaderResources(0, Some(&null_srv));
                ctx.OMSetRenderTargets(None, None);
                passes += 1;
            }
        }
        Ok(passes)
    }

    #[allow(clippy::too_many_arguments)]
    fn blit_sharp_to_main(
        &self,
        gpu: &GpuDeviceContext,
        main_rtv: &ID3D11RenderTargetView,
        backdrop: &SceneBackdrop,
        width: u32,
        height: u32,
        cursor_pos: Option<[f32; 2]>,
        fluid_time: f32,
    ) -> Result<(), String> {
        let sharp = self
            .sharp
            .as_ref()
            .ok_or_else(|| "sharp backdrop target missing for blit".to_string())?;
        let ctx = &gpu.context;
        let params = encode_backdrop_params(backdrop, width, height, [0.0, 0.0], cursor_pos, fluid_time);
        let full_vp = make_viewport(width, height);
        let null_srv: [Option<ID3D11ShaderResourceView>; 1] = [None];

        upload_dynamic_buffer(ctx, &self.backdrop_cb, core::slice::from_ref(&params))?;
        unsafe {
            ctx.OMSetRenderTargets(Some(&[Some(main_rtv.clone())]), None);
            ctx.OMSetBlendState(&gpu.blend_premul, None, 0xFFFF_FFFF);
            ctx.RSSetState(&gpu.rasterizer_state);
            ctx.RSSetViewports(Some(&[full_vp]));
            ctx.IASetInputLayout(None);
            ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            ctx.VSSetShader(&self.backdrop_vs, None);
            ctx.PSSetShader(&self.backdrop_blit_ps, None);
            ctx.PSSetConstantBuffers(0, Some(&[Some(gpu.globals_cb.clone())]));
            ctx.PSSetConstantBuffers(1, Some(&[Some(self.backdrop_cb.clone())]));
            ctx.PSSetShaderResources(0, Some(&[Some(sharp.srv.clone())]));
            ctx.PSSetSamplers(0, Some(&[Some(gpu.linear_sampler.clone())]));
            ctx.Draw(3, 0);
            ctx.PSSetShaderResources(0, Some(&null_srv));
        }
        Ok(())
    }
}

fn make_viewport(width: u32, height: u32) -> D3D11_VIEWPORT {
    D3D11_VIEWPORT {
        TopLeftX: 0.0,
        TopLeftY: 0.0,
        Width: width.max(1) as f32,
        Height: height.max(1) as f32,
        MinDepth: 0.0,
        MaxDepth: 1.0,
    }
}

fn color_to_linear_straight(c: Color) -> [f32; 4] {
    let lin = c.to_linear();
    [lin.r, lin.g, lin.b, lin.a]
}

fn encode_backdrop_params(
    b: &SceneBackdrop,
    width: u32,
    height: u32,
    dir_step: [f32; 2],
    cursor_pos: Option<[f32; 2]>,
    fluid_time: f32,
) -> BackdropParamsCpu {
    let w_f = width.max(1) as f32;
    let h_f = height.max(1) as f32;
    let aspect = w_f / h_f;
    let (cx, cy, c_active) = match cursor_pos {
        Some([px, py]) => ((px / w_f).clamp(0.0, 1.0), (py / h_f).clamp(0.0, 1.0), 1.0),
        None => (0.5, 0.5, 0.0),
    };
    BackdropParamsCpu {
        base_top: color_to_linear_straight(b.base_top),
        base_bottom: color_to_linear_straight(b.base_bottom),
        orb_a: color_to_linear_straight(b.orb_a),
        orb_b: color_to_linear_straight(b.orb_b),
        orb_c: color_to_linear_straight(b.orb_c),
        blur_dir_step: [
            dir_step[0],
            dir_step[1],
            b.blur_radius_px.clamp(0.0, 64.0),
            b.window_opacity.clamp(0.0, 1.0),
        ],
        extra_params: [
            b.grain_strength.clamp(0.0, 1.0),
            aspect,
            0.0,
            b.curved_glass.clamp(0.0, 1.5),
        ],
        curved_params: [cx, cy, c_active, fluid_time],
        aurora_params: [
            b.aurora_mesh.clamp(0.0, 1.5),
            b.aurora_mood.min(2) as f32,
            b.aurora_speed.clamp(0.0, 4.0),
            1.0,
        ],
    }
}

#[inline]
fn f32_bits(v: f32) -> u32 {
    if v == 0.0 { 0.0f32.to_bits() } else { v.to_bits() }
}

fn build_dirty_key(width: u32, height: u32, b: &SceneBackdrop) -> DirtyKey {
    let c = [b.base_top, b.base_bottom, b.orb_a, b.orb_b, b.orb_c];
    let mut bits = [0u32; 24];
    for (i, col) in c.iter().enumerate() {
        bits[i * 4] = f32_bits(col.r);
        bits[i * 4 + 1] = f32_bits(col.g);
        bits[i * 4 + 2] = f32_bits(col.b);
        bits[i * 4 + 3] = f32_bits(col.a);
    }
    bits[20] = f32_bits(b.blur_radius_px);
    bits[21] = f32_bits(b.aurora_mesh);
    bits[22] = b.aurora_mood as u32;
    bits[23] = f32_bits(b.aurora_speed);
    (width, height, bits, b.wallpaper_key, b.wallpaper_bytes.is_some())
}
