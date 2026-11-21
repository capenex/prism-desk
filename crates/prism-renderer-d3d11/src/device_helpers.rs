//! D3D11 基础资源创建、着色器加载与动态缓冲上传辅助函数（供 device 与 glass_backdrop 共享）

use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};

pub(crate) fn create_vs(
    device: &ID3D11Device,
    bytecode: &[u8],
) -> Result<ID3D11VertexShader, String> {
    let mut vs: Option<ID3D11VertexShader> = None;
    unsafe {
        device
            .CreateVertexShader(bytecode, None, Some(&mut vs))
            .map_err(|e| format!("CreateVertexShader failed: {e}"))?;
    }
    vs.ok_or_else(|| "VertexShader is None".to_string())
}

pub(crate) fn create_ps(
    device: &ID3D11Device,
    bytecode: &[u8],
) -> Result<ID3D11PixelShader, String> {
    let mut ps: Option<ID3D11PixelShader> = None;
    unsafe {
        device
            .CreatePixelShader(bytecode, None, Some(&mut ps))
            .map_err(|e| format!("CreatePixelShader failed: {e}"))?;
    }
    ps.ok_or_else(|| "PixelShader is None".to_string())
}

pub(crate) fn create_cs(
    device: &ID3D11Device,
    bytecode: &[u8],
) -> Result<ID3D11ComputeShader, String> {
    let mut cs: Option<ID3D11ComputeShader> = None;
    unsafe {
        device
            .CreateComputeShader(bytecode, None, Some(&mut cs))
            .map_err(|e| format!("CreateComputeShader failed: {e}"))?;
    }
    cs.ok_or_else(|| "ComputeShader is None".to_string())
}

pub(crate) fn create_dynamic_cb(
    device: &ID3D11Device,
    byte_width: usize,
) -> Result<ID3D11Buffer, String> {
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

pub(crate) fn create_dynamic_vb(
    device: &ID3D11Device,
    byte_width: usize,
) -> Result<ID3D11Buffer, String> {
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

pub(crate) fn create_immutable_vb<T: Copy>(
    device: &ID3D11Device,
    data: &[T],
) -> Result<ID3D11Buffer, String> {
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

pub(crate) fn upload_dynamic_buffer<T: Copy>(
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

pub(crate) fn create_premultiplied_blend_state(
    device: &ID3D11Device,
) -> Result<ID3D11BlendState, String> {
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

pub(crate) fn create_opaque_blend_state(device: &ID3D11Device) -> Result<ID3D11BlendState, String> {
    let mut desc = D3D11_BLEND_DESC::default();
    desc.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
        BlendEnable: false.into(),
        SrcBlend: D3D11_BLEND_ONE,
        DestBlend: D3D11_BLEND_ZERO,
        BlendOp: D3D11_BLEND_OP_ADD,
        SrcBlendAlpha: D3D11_BLEND_ONE,
        DestBlendAlpha: D3D11_BLEND_ZERO,
        BlendOpAlpha: D3D11_BLEND_OP_ADD,
        RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
    };
    let mut bs: Option<ID3D11BlendState> = None;
    unsafe {
        device
            .CreateBlendState(&desc, Some(&mut bs))
            .map_err(|e| format!("CreateBlendState(Opaque) failed: {e}"))?;
    }
    bs.ok_or_else(|| "Opaque BlendState is None".to_string())
}

pub(crate) fn create_rasterizer_state(
    device: &ID3D11Device,
) -> Result<ID3D11RasterizerState, String> {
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

pub(crate) fn create_linear_clamp_sampler(
    device: &ID3D11Device,
) -> Result<ID3D11SamplerState, String> {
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

pub(crate) fn create_dummy_1x1_srv(
    device: &ID3D11Device,
) -> Result<ID3D11ShaderResourceView, String> {
    let zero_pixel: [u8; 4] = [0, 0, 0, 0];
    let desc = D3D11_TEXTURE2D_DESC {
        Width: 1,
        Height: 1,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_IMMUTABLE,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let sub = D3D11_SUBRESOURCE_DATA {
        pSysMem: zero_pixel.as_ptr() as *const core::ffi::c_void,
        SysMemPitch: 4,
        SysMemSlicePitch: 0,
    };
    let mut tex: Option<ID3D11Texture2D> = None;
    let mut srv: Option<ID3D11ShaderResourceView> = None;
    unsafe {
        device
            .CreateTexture2D(&desc, Some(&sub), Some(&mut tex))
            .map_err(|e| format!("CreateTexture2D(Dummy1x1) failed: {e}"))?;
        let tex = tex.ok_or_else(|| "Dummy 1x1 texture is None".to_string())?;
        device
            .CreateShaderResourceView(&tex, None, Some(&mut srv))
            .map_err(|e| format!("CreateSRV(Dummy1x1) failed: {e}"))?;
    }
    srv.ok_or_else(|| "Dummy 1x1 SRV is None".to_string())
}
