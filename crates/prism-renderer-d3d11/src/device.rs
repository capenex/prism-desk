//! D3D11 设备初始化、WARP 软光栅自动降级兜底、离线预编译 DXBC 着色器加载与 DEVICE_REMOVED 检测

use crate::device_helpers::{
    create_dynamic_cb, create_dynamic_vb, create_immutable_vb, create_linear_clamp_sampler,
    create_premultiplied_blend_state, create_ps, create_rasterizer_state, create_vs,
    upload_dynamic_buffer,
};
use windows::core::{Interface, PCSTR};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL, D3D_FEATURE_LEVEL_10_0,
    D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_R32G32B32A32_FLOAT, DXGI_FORMAT_R32G32_FLOAT,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, DXGI_ERROR_DEVICE_HUNG, DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET,
    DXGI_ERROR_DRIVER_INTERNAL_ERROR,
};

pub(crate) const SDF_VS_DXBC: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sdf_vs.cso"));
pub(crate) const SDF_PS_DXBC: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sdf_ps.cso"));
pub(crate) const GLYPH_VS_DXBC: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/glyph_vs.cso"));
pub(crate) const GLYPH_PS_DXBC: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/glyph_ps.cso"));

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RendererBackend {
    HardwareD3d11,
    WarpSoftware,
}

impl RendererBackend {
    pub const fn label(self) -> &'static str {
        match self {
            Self::HardwareD3d11 => "Hardware D3D11",
            Self::WarpSoftware => "WARP Software Rasterizer",
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct SceneGlobalsCpu {
    pub viewport_size: [f32; 2],
    pub window_corner_radius: f32,
    pub enable_srgb_manual_encode: f32,
    pub punch_hole_ltrb: [f32; 4],
    pub punch_hole_params: [f32; 4],
    /// xy = physical cursor px, z = active (1.0 / 0.0), w = reserved
    pub cursor_params: [f32; 4],
    /// xy = pulse origin px, z = progress (0..1), w = strength
    pub click_pulse_params: [f32; 4],
    /// rgb = linear pulse color, a = active (1.0 / 0.0)
    pub click_pulse_color: [f32; 4],
    /// x = saturation_boost, y = refraction_scale, z = contrast_boost, w = reserved
    pub optical_params: [f32; 4],
    /// x = fluid_time_secs, y = fluid_intensity (0..2), z = live_scene_capture (1/0), w = reserved
    pub fluid_params: [f32; 4],
    /// x = kp_index (0..1), y = aurora_hdr (1/0), z = aurora_mood (0/1/2), w = aurora_mesh (0..1.5)
    pub aurora_fx_params: [f32; 4],
}

const _: () = assert!(core::mem::size_of::<SceneGlobalsCpu>() == 144);

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct SdfInstanceGpu {
    pub rect_ltrb: [f32; 4],
    pub clip_ltrb: [f32; 4],
    pub radii: [f32; 4],
    pub fill_top: [f32; 4],
    pub fill_bottom: [f32; 4],
    pub border_color: [f32; 4],
    pub shadow_color: [f32; 4],
    pub params: [f32; 4],
    /// (glass_strength, specular_rim, grain_strength, hover_sheen)
    pub glass_params: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct GlyphInstanceGpu {
    pub dst_ltrb: [f32; 4],
    pub uv_ltrb: [f32; 4],
    pub clip_ltrb: [f32; 4],
    pub color_pm: [f32; 4],
    pub params: [f32; 4],
}

pub struct GpuDeviceContext {
    pub device: ID3D11Device,
    pub context: ID3D11DeviceContext,
    pub backend: RendererBackend,
    pub adapter_name: String,
    pub feature_level: D3D_FEATURE_LEVEL,

    pub sdf_vs: ID3D11VertexShader,
    pub sdf_ps: ID3D11PixelShader,
    pub sdf_layout: ID3D11InputLayout,

    pub glyph_vs: ID3D11VertexShader,
    pub glyph_ps: ID3D11PixelShader,
    pub glyph_layout: ID3D11InputLayout,

    pub globals_cb: ID3D11Buffer,
    pub quad_vb: ID3D11Buffer,
    pub sdf_instance_vb: ID3D11Buffer,
    pub sdf_instance_capacity: usize,
    pub glyph_instance_vb: ID3D11Buffer,
    pub glyph_instance_capacity: usize,

    pub blend_premul: ID3D11BlendState,
    pub rasterizer_state: ID3D11RasterizerState,
    pub linear_sampler: ID3D11SamplerState,
}

pub fn env_forces_warp() -> bool {
    std::env::var("PRISM_FORCE_WARP")
        .map(|v| {
            let t = v.trim();
            t == "1" || t.eq_ignore_ascii_case("true") || t.eq_ignore_ascii_case("yes")
        })
        .unwrap_or(false)
}

pub fn is_device_lost_hresult(hr: windows::core::HRESULT) -> bool {
    hr == DXGI_ERROR_DEVICE_REMOVED
        || hr == DXGI_ERROR_DEVICE_RESET
        || hr == DXGI_ERROR_DEVICE_HUNG
        || hr == DXGI_ERROR_DRIVER_INTERNAL_ERROR
}

impl GpuDeviceContext {
    pub fn create(force_warp_override: bool) -> Result<Self, String> {
        let force_warp = force_warp_override || env_forces_warp();
        let feature_levels = [
            D3D_FEATURE_LEVEL_11_1,
            D3D_FEATURE_LEVEL_11_0,
            D3D_FEATURE_LEVEL_10_1,
            D3D_FEATURE_LEVEL_10_0,
        ];
        let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT;

        let mut device: Option<ID3D11Device> = None;
        let mut context: Option<ID3D11DeviceContext> = None;
        let mut actual_fl = D3D_FEATURE_LEVEL_11_0;
        let backend: RendererBackend;

        unsafe {
            if !force_warp {
                let hw_res = D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_HARDWARE,
                    HMODULE::default(),
                    flags,
                    Some(&feature_levels),
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    Some(&mut actual_fl),
                    Some(&mut context),
                );
                if hw_res.is_ok() && device.is_some() && context.is_some() {
                    backend = RendererBackend::HardwareD3d11;
                } else {
                    D3D11CreateDevice(
                        None,
                        D3D_DRIVER_TYPE_WARP,
                        HMODULE::default(),
                        flags,
                        Some(&feature_levels),
                        D3D11_SDK_VERSION,
                        Some(&mut device),
                        Some(&mut actual_fl),
                        Some(&mut context),
                    )
                    .map_err(|e| format!("Both Hardware D3D11 and WARP fallback failed: {e}"))?;
                    backend = RendererBackend::WarpSoftware;
                }
            } else {
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_WARP,
                    HMODULE::default(),
                    flags,
                    Some(&feature_levels),
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    Some(&mut actual_fl),
                    Some(&mut context),
                )
                .map_err(|e| format!("Forced WARP device creation failed: {e}"))?;
                backend = RendererBackend::WarpSoftware;
            }
        }

        let device = device.ok_or_else(|| "D3D11 device is None".to_string())?;
        let context = context.ok_or_else(|| "D3D11 context is None".to_string())?;
        let adapter_name = query_adapter_name(&device, backend);

        // 加载编译期离线预编译的 SDF 单 Pass DXBC 着色器
        let sdf_vs = create_vs(&device, SDF_VS_DXBC)?;
        let sdf_ps = create_ps(&device, SDF_PS_DXBC)?;
        let sdf_layout = create_sdf_input_layout(&device, SDF_VS_DXBC)?;

        // 加载编译期离线预编译的字形与位图图集 DXBC 着色器
        let glyph_vs = create_vs(&device, GLYPH_VS_DXBC)?;
        let glyph_ps = create_ps(&device, GLYPH_PS_DXBC)?;
        let glyph_layout = create_glyph_input_layout(&device, GLYPH_VS_DXBC)?;

        // 全局常量缓冲
        let globals_cb = create_dynamic_cb(&device, core::mem::size_of::<SceneGlobalsCpu>())?;

        // 单位矩形 4 顶点 TriangleStrip: (0,0), (1,0), (0,1), (1,1)
        let quad_vertices: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]];
        let quad_vb = create_immutable_vb(&device, &quad_vertices)?;

        let init_sdf_cap = 2048usize;
        let sdf_instance_vb = create_dynamic_vb(
            &device,
            init_sdf_cap * core::mem::size_of::<SdfInstanceGpu>(),
        )?;

        let init_glyph_cap = 2048usize;
        let glyph_instance_vb = create_dynamic_vb(
            &device,
            init_glyph_cap * core::mem::size_of::<GlyphInstanceGpu>(),
        )?;

        let blend_premul = create_premultiplied_blend_state(&device)?;
        let rasterizer_state = create_rasterizer_state(&device)?;
        let linear_sampler = create_linear_clamp_sampler(&device)?;

        Ok(Self {
            device,
            context,
            backend,
            adapter_name,
            feature_level: actual_fl,
            sdf_vs,
            sdf_ps,
            sdf_layout,
            glyph_vs,
            glyph_ps,
            glyph_layout,
            globals_cb,
            quad_vb,
            sdf_instance_vb,
            sdf_instance_capacity: init_sdf_cap,
            glyph_instance_vb,
            glyph_instance_capacity: init_glyph_cap,
            blend_premul,
            rasterizer_state,
            linear_sampler,
        })
    }

    pub fn ensure_sdf_capacity(&mut self, count: usize) -> Result<(), String> {
        if count > self.sdf_instance_capacity {
            let new_cap = count.next_power_of_two().max(2048);
            self.sdf_instance_vb = create_dynamic_vb(
                &self.device,
                new_cap * core::mem::size_of::<SdfInstanceGpu>(),
            )?;
            self.sdf_instance_capacity = new_cap;
        }
        Ok(())
    }

    pub fn ensure_glyph_capacity(&mut self, count: usize) -> Result<(), String> {
        if count > self.glyph_instance_capacity {
            let new_cap = count.next_power_of_two().max(2048);
            self.glyph_instance_vb = create_dynamic_vb(
                &self.device,
                new_cap * core::mem::size_of::<GlyphInstanceGpu>(),
            )?;
            self.glyph_instance_capacity = new_cap;
        }
        Ok(())
    }

    pub fn upload_globals(&self, globals: &SceneGlobalsCpu) -> Result<(), String> {
        upload_dynamic_buffer(
            &self.context,
            &self.globals_cb,
            core::slice::from_ref(globals),
        )
    }

    pub fn upload_sdf_instances(&mut self, instances: &[SdfInstanceGpu]) -> Result<(), String> {
        if instances.is_empty() {
            return Ok(());
        }
        self.ensure_sdf_capacity(instances.len())?;
        upload_dynamic_buffer(&self.context, &self.sdf_instance_vb, instances)
    }

    pub fn upload_glyph_instances(&mut self, instances: &[GlyphInstanceGpu]) -> Result<(), String> {
        if instances.is_empty() {
            return Ok(());
        }
        self.ensure_glyph_capacity(instances.len())?;
        upload_dynamic_buffer(&self.context, &self.glyph_instance_vb, instances)
    }
}

fn query_adapter_name(device: &ID3D11Device, backend: RendererBackend) -> String {
    if backend == RendererBackend::WarpSoftware {
        return "Microsoft Basic Render Driver (WARP)".to_string();
    }
    unsafe {
        if let Ok(dxgi_dev) = device.cast::<IDXGIDevice>() {
            if let Ok(adapter) = dxgi_dev.GetAdapter() {
                if let Ok(desc) = adapter.GetDesc() {
                    let end = desc
                        .Description
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(desc.Description.len());
                    let s = String::from_utf16_lossy(&desc.Description[..end]);
                    if !s.trim().is_empty() {
                        return s.trim().to_string();
                    }
                }
            }
        }
    }
    "Direct3D 11 Hardware".to_string()
}

fn create_sdf_input_layout(
    device: &ID3D11Device,
    vs_bytecode: &[u8],
) -> Result<ID3D11InputLayout, String> {
    let elems = [
        D3D11_INPUT_ELEMENT_DESC {
            SemanticName: PCSTR(c"POSITION".as_ptr().cast()),
            SemanticIndex: 0,
            Format: DXGI_FORMAT_R32G32_FLOAT,
            InputSlot: 0,
            AlignedByteOffset: 0,
            InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
            InstanceDataStepRate: 0,
        },
        inst_float4(0, 0),
        inst_float4(1, 16),
        inst_float4(2, 32),
        inst_float4(3, 48),
        inst_float4(4, 64),
        inst_float4(5, 80),
        inst_float4(6, 96),
        inst_float4(7, 112),
        inst_float4(8, 128),
    ];
    let mut layout: Option<ID3D11InputLayout> = None;
    unsafe {
        device
            .CreateInputLayout(&elems, vs_bytecode, Some(&mut layout))
            .map_err(|e| format!("CreateInputLayout(SDF) failed: {e}"))?;
    }
    layout.ok_or_else(|| "SDF InputLayout is None".to_string())
}

fn create_glyph_input_layout(
    device: &ID3D11Device,
    vs_bytecode: &[u8],
) -> Result<ID3D11InputLayout, String> {
    let elems = [
        D3D11_INPUT_ELEMENT_DESC {
            SemanticName: PCSTR(c"POSITION".as_ptr().cast()),
            SemanticIndex: 0,
            Format: DXGI_FORMAT_R32G32_FLOAT,
            InputSlot: 0,
            AlignedByteOffset: 0,
            InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
            InstanceDataStepRate: 0,
        },
        inst_float4(0, 0),
        inst_float4(1, 16),
        inst_float4(2, 32),
        inst_float4(3, 48),
        inst_float4(4, 64),
    ];
    let mut layout: Option<ID3D11InputLayout> = None;
    unsafe {
        device
            .CreateInputLayout(&elems, vs_bytecode, Some(&mut layout))
            .map_err(|e| format!("CreateInputLayout(Glyph) failed: {e}"))?;
    }
    layout.ok_or_else(|| "Glyph InputLayout is None".to_string())
}

const fn inst_float4(semantic_index: u32, offset: u32) -> D3D11_INPUT_ELEMENT_DESC {
    D3D11_INPUT_ELEMENT_DESC {
        SemanticName: PCSTR(c"TEXCOORD".as_ptr().cast()),
        SemanticIndex: semantic_index,
        Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
        InputSlot: 1,
        AlignedByteOffset: offset,
        InputSlotClass: D3D11_INPUT_PER_INSTANCE_DATA,
        InstanceDataStepRate: 1,
    }
}
