//! DirectComposition 逐像素预乘透明交换链 + HWND Flip 交换链降级兜底、VSync 与锁步缩放

use windows::core::Interface;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D11::{
    ID3D11Device, ID3D11DeviceContext, ID3D11RenderTargetView, ID3D11Texture2D,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_IGNORE, DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM,
    DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, IDXGIFactory2, IDXGISwapChain1, DXGI_PRESENT, DXGI_SCALING_STRETCH,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT,
};

pub struct SurfaceSwapChain {
    pub swap_chain: IDXGISwapChain1,
    pub rtv: Option<ID3D11RenderTargetView>,
    pub width: u32,
    pub height: u32,
    pub uses_direct_composition: bool,
    dcomp_device: Option<IDCompositionDevice>,
    _dcomp_target: Option<IDCompositionTarget>,
    _dcomp_visual: Option<IDCompositionVisual>,
}

impl SurfaceSwapChain {
    pub fn create_for_window(
        device: &ID3D11Device,
        raw_hwnd: isize,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        let hwnd = HWND(raw_hwnd as *mut core::ffi::c_void);
        let width = width.clamp(1, 16384);
        let height = height.clamp(1, 16384);

        let dxgi_device: IDXGIDevice = device
            .cast()
            .map_err(|e| format!("Cast IDXGIDevice failed: {e}"))?;
        let adapter = unsafe {
            dxgi_device
                .GetAdapter()
                .map_err(|e| format!("GetAdapter failed: {e}"))?
        };
        let factory: IDXGIFactory2 = unsafe {
            adapter
                .GetParent()
                .map_err(|e| format!("GetParent(IDXGIFactory2) failed: {e}"))?
        };

        // 优先建立 DirectComposition 预乘 Alpha 透明交换链（支持局部镂空透视与 Win10 自绘圆角无黑框）
        if let Ok(dcomp_res) =
            try_create_dcomp_swapchain(device, &dxgi_device, &factory, hwnd, width, height)
        {
            return Ok(dcomp_res);
        }

        // 自动兜底：标准 Flip Model HWND 交换链
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: width,
            Height: height,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            Stereo: false.into(),
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 3,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_IGNORE,
            Flags: 0,
        };

        let swap_chain = unsafe {
            factory
                .CreateSwapChainForHwnd(device, hwnd, &desc, None, None)
                .map_err(|e| format!("CreateSwapChainForHwnd failed: {e}"))?
        };

        let rtv = create_backbuffer_rtv(device, &swap_chain)?;
        Ok(Self {
            swap_chain,
            rtv: Some(rtv),
            width,
            height,
            uses_direct_composition: false,
            dcomp_device: None,
            _dcomp_target: None,
            _dcomp_visual: None,
        })
    }

    pub fn resize(
        &mut self,
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        new_width: u32,
        new_height: u32,
    ) -> Result<(), (windows::core::HRESULT, String)> {
        let w = new_width.clamp(1, 16384);
        let h = new_height.clamp(1, 16384);
        if w == self.width && h == self.height && self.rtv.is_some() {
            return Ok(());
        }

        // 关键：Flip Model (DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL) 要求所有 BackBuffer 引用计数严格归零才能 ResizeBuffers！
        // 除了丢弃 Rust 侧 RTV 包装外，必须显式解绑 ID3D11DeviceContext Output Merger 槽位并 Flush。
        self.rtv = None;
        unsafe {
            context.OMSetRenderTargets(None, None);
            context.ClearState();
            context.Flush();
            self.swap_chain
                .ResizeBuffers(
                    0,
                    w,
                    h,
                    DXGI_FORMAT_B8G8R8A8_UNORM,
                    DXGI_SWAP_CHAIN_FLAG(0),
                )
                .map_err(|e| (e.code(), format!("ResizeBuffers({w}x{h}) failed: {e}")))?;
        }
        let new_rtv = create_backbuffer_rtv(device, &self.swap_chain)
            .map_err(|msg| (windows::core::HRESULT(-1), msg))?;
        self.rtv = Some(new_rtv);
        self.width = w;
        self.height = h;

        if let Some(dcomp) = &self.dcomp_device {
            unsafe {
                let _ = dcomp.Commit();
            }
        }
        Ok(())
    }

    pub fn present(&self, vsync: bool) -> windows::core::HRESULT {
        let sync_interval = if vsync { 1 } else { 0 };
        let hr = unsafe { self.swap_chain.Present(sync_interval, DXGI_PRESENT(0)) };
        if hr.is_ok() {
            if let Some(dcomp) = &self.dcomp_device {
                unsafe {
                    let _ = dcomp.Commit();
                }
            }
        }
        hr
    }

    /// 显式解绑并释放旧 DirectComposition Target（供设备丢失自愈或切换 WARP 重建管线前调用，避免同 HWND AccessDenied）
    pub fn release_target(&mut self) {
        self.rtv = None;
        if let Some(target) = self._dcomp_target.take() {
            unsafe {
                let _ = target.SetRoot(None);
            }
            drop(target);
        }
        self._dcomp_visual = None;
        if let Some(dcomp) = self.dcomp_device.take() {
            unsafe {
                let _ = dcomp.Commit();
            }
            drop(dcomp);
        }
    }
}

fn try_create_dcomp_swapchain(
    device: &ID3D11Device,
    dxgi_device: &IDXGIDevice,
    factory: &IDXGIFactory2,
    hwnd: HWND,
    width: u32,
    height: u32,
) -> Result<SurfaceSwapChain, String> {
    unsafe {
        // 兼容硬件 D3D11 与 WARP 软光栅：当 WARP IDXGIDevice 不支持直绑时自动回退至桌面独立 DComp 设备 (None)
        let dcomp_device: IDCompositionDevice = DCompositionCreateDevice(dxgi_device)
            .or_else(|_| DCompositionCreateDevice(None))
            .map_err(|e| e.to_string())?;
        let target = dcomp_device
            .CreateTargetForHwnd(hwnd, true)
            .map_err(|e| e.to_string())?;
        let visual = dcomp_device.CreateVisual().map_err(|e| e.to_string())?;

        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: width,
            Height: height,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            Stereo: false.into(),
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 3,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            Flags: 0,
        };

        let swap_chain = factory
            .CreateSwapChainForComposition(device, &desc, None)
            .map_err(|e| e.to_string())?;

        visual.SetContent(&swap_chain).map_err(|e| e.to_string())?;
        target.SetRoot(&visual).map_err(|e| e.to_string())?;
        dcomp_device.Commit().map_err(|e| e.to_string())?;

        let rtv = create_backbuffer_rtv(device, &swap_chain)?;
        Ok(SurfaceSwapChain {
            swap_chain,
            rtv: Some(rtv),
            width,
            height,
            uses_direct_composition: true,
            dcomp_device: Some(dcomp_device),
            _dcomp_target: Some(target),
            _dcomp_visual: Some(visual),
        })
    }
}

fn create_backbuffer_rtv(
    device: &ID3D11Device,
    swap_chain: &IDXGISwapChain1,
) -> Result<ID3D11RenderTargetView, String> {
    unsafe {
        let back_buffer: ID3D11Texture2D = swap_chain
            .GetBuffer(0)
            .map_err(|e| format!("GetBuffer(0) failed: {e}"))?;
        let mut rtv: Option<ID3D11RenderTargetView> = None;
        device
            .CreateRenderTargetView(&back_buffer, None, Some(&mut rtv))
            .map_err(|e| format!("CreateRenderTargetView failed: {e}"))?;
        rtv.ok_or_else(|| "RTV is None".to_string())
    }
}
