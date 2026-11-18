//! D3D11 设备初始化、WARP 软光栅自动降级兜底、运行时 D3DCompile 着色器编译与 DEVICE_REMOVED 检测

use windows::core::{Interface, PCSTR};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::Fxc::{D3DCompile, D3DCOMPILE_OPTIMIZATION_LEVEL3};
use windows::Win32::Graphics::Direct3D::{
    ID3DBlob, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL,
    D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_R32G32B32A32_FLOAT, DXGI_FORMAT_R32G32_FLOAT,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, DXGI_ERROR_DEVICE_HUNG, DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET,
    DXGI_ERROR_DRIVER_INTERNAL_ERROR,
};

const SDF_HLSL_SRC: &str = include_str!("../shaders/sdf_primitive.hlsl");
const GLYPH_HLSL_SRC: &str = include_str!("../shaders/textured_glyph.hlsl");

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
}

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

        // 编译 SDF 单 Pass 着色器
        let sdf_vs_blob = compile_hlsl(SDF_HLSL_SRC, "sdf_primitive.hlsl", "vs_main", "vs_4_0")?;
        let sdf_ps_blob = compile_hlsl(SDF_HLSL_SRC, "sdf_primitive.hlsl", "ps_main", "ps_4_0")?;
        let sdf_vs = create_vs(&device, &sdf_vs_blob)?;
        let sdf_ps = create_ps(&device, &sdf_ps_blob)?;
        let sdf_layout = create_sdf_input_layout(&device, &sdf_vs_blob)?;

        // 编译字形与位图图集着色器
        let glyph_vs_blob =
            compile_hlsl(GLYPH_HLSL_SRC, "textured_glyph.hlsl", "vs_main", "vs_4_0")?;
        let glyph_ps_blob =
            compile_hlsl(GLYPH_HLSL_SRC, "textured_glyph.hlsl", "ps_main", "ps_4_0")?;
        let glyph_vs = create_vs(&device, &glyph_vs_blob)?;
        let glyph_ps = create_ps(&device, &glyph_ps_blob)?;
        let glyph_layout = create_glyph_input_layout(&device, &glyph_vs_blob)?;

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

fn compile_hlsl(
    source: &str,
    source_name: &str,
    entry: &str,
    target: &str,
) -> Result<ID3DBlob, String> {
    let src_name_c = format!("{source_name}\0");
    let entry_c = format!("{entry}\0");
    let target_c = format!("{target}\0");
    let mut code_blob: Option<ID3DBlob> = None;
    let mut err_blob: Option<ID3DBlob> = None;

    let hr = unsafe {
        D3DCompile(
            source.as_ptr() as *const core::ffi::c_void,
            source.len(),
            PCSTR(src_name_c.as_ptr()),
            None,
            None,
            PCSTR(entry_c.as_ptr()),
            PCSTR(target_c.as_ptr()),
            D3DCOMPILE_OPTIMIZATION_LEVEL3,
            0,
            &mut code_blob,
            Some(&mut err_blob),
        )
    };

    if let Err(e) = hr {
        let detail = if let Some(err) = err_blob {
            unsafe {
                let ptr = err.GetBufferPointer() as *const u8;
                let len = err.GetBufferSize();
                String::from_utf8_lossy(core::slice::from_raw_parts(ptr, len)).to_string()
            }
        } else {
            e.to_string()
        };
        return Err(format!("HLSL compile error ({source_name}:{entry}): {detail}"));
    }

    code_blob.ok_or_else(|| "D3DCompile succeeded without output blob".to_string())
}

fn blob_bytes(blob: &ID3DBlob) -> &[u8] {
    unsafe {
        core::slice::from_raw_parts(blob.GetBufferPointer() as *const u8, blob.GetBufferSize())
    }
}

fn create_vs(device: &ID3D11Device, blob: &ID3DBlob) -> Result<ID3D11VertexShader, String> {
    let mut vs: Option<ID3D11VertexShader> = None;
    unsafe {
        device
            .CreateVertexShader(blob_bytes(blob), None, Some(&mut vs))
            .map_err(|e| format!("CreateVertexShader failed: {e}"))?;
    }
    vs.ok_or_else(|| "VertexShader is None".to_string())
}

fn create_ps(device: &ID3D11Device, blob: &ID3DBlob) -> Result<ID3D11PixelShader, String> {
    let mut ps: Option<ID3D11PixelShader> = None;
    unsafe {
        device
            .CreatePixelShader(blob_bytes(blob), None, Some(&mut ps))
            .map_err(|e| format!("CreatePixelShader failed: {e}"))?;
    }
    ps.ok_or_else(|| "PixelShader is None".to_string())
}

fn create_sdf_input_layout(
    device: &ID3D11Device,
    vs_blob: &ID3DBlob,
) -> Result<ID3D11InputLayout, String> {
    let elems = [
        D3D11_INPUT_ELEMENT_DESC {
            SemanticName: PCSTR(b"POSITION\0".as_ptr()),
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
    ];
    let mut layout: Option<ID3D11InputLayout> = None;
    unsafe {
        device
            .CreateInputLayout(&elems, blob_bytes(vs_blob), Some(&mut layout))
            .map_err(|e| format!("CreateInputLayout(SDF) failed: {e}"))?;
    }
    layout.ok_or_else(|| "SDF InputLayout is None".to_string())
}

fn create_glyph_input_layout(
    device: &ID3D11Device,
    vs_blob: &ID3DBlob,
) -> Result<ID3D11InputLayout, String> {
    let elems = [
        D3D11_INPUT_ELEMENT_DESC {
            SemanticName: PCSTR(b"POSITION\0".as_ptr()),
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
            .CreateInputLayout(&elems, blob_bytes(vs_blob), Some(&mut layout))
            .map_err(|e| format!("CreateInputLayout(Glyph) failed: {e}"))?;
    }
    layout.ok_or_else(|| "Glyph InputLayout is None".to_string())
}

const fn inst_float4(semantic_index: u32, offset: u32) -> D3D11_INPUT_ELEMENT_DESC {
    D3D11_INPUT_ELEMENT_DESC {
        SemanticName: PCSTR(b"TEXCOORD\0".as_ptr()),
        SemanticIndex: semantic_index,
        Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
        InputSlot: 1,
        AlignedByteOffset: offset,
        InputSlotClass: D3D11_INPUT_PER_INSTANCE_DATA,
        InstanceDataStepRate: 1,
    }
}

fn create_dynamic_cb(device: &ID3D11Device, byte_width: usize) -> Result<ID3D11Buffer, String> {
    let aligned = (byte_width + 15) & !15;
    let desc = D3D11_BUFFER_DESC {
        ByteWidth: aligned as u32,
        Usage: D3D11_USAGE_DYNAMIC,
        BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
        CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
        MiscFlags: 0,
        StructureByteStride: 0,
    };
    let mut buf: Option<ID3D11Buffer> = None;
    unsafe {
        device
            .CreateBuffer(&desc, None, Some(&mut buf))
            .map_err(|e| format!("CreateBuffer(CB) failed: {e}"))?;
    }
    buf.ok_or_else(|| "CB is None".to_string())
}

fn create_dynamic_vb(device: &ID3D11Device, byte_width: usize) -> Result<ID3D11Buffer, String> {
    let desc = D3D11_BUFFER_DESC {
        ByteWidth: byte_width.max(64) as u32,
        Usage: D3D11_USAGE_DYNAMIC,
        BindFlags: D3D11_BIND_VERTEX_BUFFER.0 as u32,
        CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
        MiscFlags: 0,
        StructureByteStride: 0,
    };
    let mut buf: Option<ID3D11Buffer> = None;
    unsafe {
        device
            .CreateBuffer(&desc, None, Some(&mut buf))
            .map_err(|e| format!("CreateBuffer(DynamicVB) failed: {e}"))?;
    }
    buf.ok_or_else(|| "DynamicVB is None".to_string())
}

fn create_immutable_vb<T: Copy>(device: &ID3D11Device, data: &[T]) -> Result<ID3D11Buffer, String> {
    let desc = D3D11_BUFFER_DESC {
        ByteWidth: core::mem::size_of_val(data) as u32,
        Usage: D3D11_USAGE_IMMUTABLE,
        BindFlags: D3D11_BIND_VERTEX_BUFFER.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
        StructureByteStride: 0,
    };
    let sub = D3D11_SUBRESOURCE_DATA {
        pSysMem: data.as_ptr() as *const core::ffi::c_void,
        SysMemPitch: 0,
        SysMemSlicePitch: 0,
    };
    let mut buf: Option<ID3D11Buffer> = None;
    unsafe {
        device
            .CreateBuffer(&desc, Some(&sub), Some(&mut buf))
            .map_err(|e| format!("CreateBuffer(ImmutableVB) failed: {e}"))?;
    }
    buf.ok_or_else(|| "ImmutableVB is None".to_string())
}

fn upload_dynamic_buffer<T: Copy>(
    context: &ID3D11DeviceContext,
    buffer: &ID3D11Buffer,
    data: &[T],
) -> Result<(), String> {
    unsafe {
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        context
            .Map(buffer, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))
            .map_err(|e| format!("Map(WRITE_DISCARD) failed: {e}"))?;
        core::ptr::copy_nonoverlapping(
            data.as_ptr() as *const u8,
            mapped.pData as *mut u8,
            core::mem::size_of_val(data),
        );
        context.Unmap(buffer, 0);
    }
    Ok(())
}

fn create_premultiplied_blend_state(device: &ID3D11Device) -> Result<ID3D11BlendState, String> {
    let mut desc = D3D11_BLEND_DESC::default();
    desc.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
        BlendEnable: true.into(),
        SrcBlend: D3D11_BLEND_ONE,
        DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
        BlendOp: D3D11_BLEND_OP_ADD,
        SrcBlendAlpha: D3D11_BLEND_ONE,
        DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
        BlendOpAlpha: D3D11_BLEND_OP_ADD,
        RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
    };
    let mut bs: Option<ID3D11BlendState> = None;
    unsafe {
        device
            .CreateBlendState(&desc, Some(&mut bs))
            .map_err(|e| format!("CreateBlendState failed: {e}"))?;
    }
    bs.ok_or_else(|| "BlendState is None".to_string())
}

fn create_rasterizer_state(device: &ID3D11Device) -> Result<ID3D11RasterizerState, String> {
    let desc = D3D11_RASTERIZER_DESC {
        FillMode: D3D11_FILL_SOLID,
        CullMode: D3D11_CULL_NONE,
        FrontCounterClockwise: false.into(),
        DepthBias: 0,
        DepthBiasClamp: 0.0,
        SlopeScaledDepthBias: 0.0,
        DepthClipEnable: true.into(),
        ScissorEnable: false.into(),
        MultisampleEnable: false.into(),
        AntialiasedLineEnable: false.into(),
    };
    let mut rs: Option<ID3D11RasterizerState> = None;
    unsafe {
        device
            .CreateRasterizerState(&desc, Some(&mut rs))
            .map_err(|e| format!("CreateRasterizerState failed: {e}"))?;
    }
    rs.ok_or_else(|| "RasterizerState is None".to_string())
}

fn create_linear_clamp_sampler(device: &ID3D11Device) -> Result<ID3D11SamplerState, String> {
    let desc = D3D11_SAMPLER_DESC {
        Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
        AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
        AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
        AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
        MipLODBias: 0.0,
        MaxAnisotropy: 1,
        ComparisonFunc: D3D11_COMPARISON_NEVER,
        BorderColor: [0.0; 4],
        MinLOD: 0.0,
        MaxLOD: f32::MAX,
    };
    let mut ss: Option<ID3D11SamplerState> = None;
    unsafe {
        device
            .CreateSamplerState(&desc, Some(&mut ss))
            .map_err(|e| format!("CreateSamplerState failed: {e}"))?;
    }
    ss.ok_or_else(|| "SamplerState is None".to_string())
}
