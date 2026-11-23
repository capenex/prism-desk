//! 可插拔材质卡带槽（Material Cartridge Slot）核心契约
//!
//! L1 纯渲染原语层：零 UI 概念，仅定义材质 ID、卡带描述、场景材质图元与 GPU 常量布局。

use crate::batcher::PaintLayer;
use crate::offscreen_slot::OffscreenSurfaceId;
use std::borrow::Cow;
use std::path::PathBuf;

/// 确定性 64 位材质标识符（FNV-1a 64-bit，支持 `const fn` 编译期求值）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct MaterialId(pub u64);

impl MaterialId {
    /// 内置示例卡带：全息虹彩薄箔材质
    pub const DEMO_HOLO: Self = Self::from_name("demo_holo");
    /// 内置示例卡带：实时折射色散光学玻璃透镜
    pub const DEMO_REFRACT_LENS: Self = Self::from_name("demo_refract_lens");
    /// 内置示例卡带：通用离屏表面（`t3`/`t4`）色彩映射与 HDR 展示卡带
    pub const DEMO_OFFSCREEN_VIEW: Self = Self::from_name("demo_offscreen_view");
    /// 内置转场卡带：零偏移光学棱镜光刃转场
    pub const TRANSITION_PRISM_BLADE: Self = Self::from_name("transition_prism_blade");
    /// 内置转场卡带：宣纸水墨渗透晕染转场
    pub const TRANSITION_INK_BLOOM: Self = Self::from_name("transition_ink_bloom");
    /// 内置转场卡带：极光流光帷幕扫屏转场
    pub const TRANSITION_AURORA_CURTAIN: Self = Self::from_name("transition_aurora_curtain");

    /// 通过名称计算确定性 FNV-1a 64-bit 哈希，可用于 `const` 常量声明
    pub const fn from_name(name: &str) -> Self {
        let bytes = name.as_bytes();
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        let mut i = 0;
        while i < bytes.len() {
            hash ^= bytes[i] as u64;
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
            i += 1;
        }
        Self(hash)
    }

    #[inline]
    pub const fn raw(self) -> u64 {
        self.0
    }
}

/// 外部或内置材质卡带注册描述符
#[derive(Debug, Clone)]
pub struct MaterialCartridgeSpec {
    pub id: MaterialId,
    pub name: Cow<'static, str>,
    pub dxbc: Cow<'static, [u8]>,
    pub dev_hlsl_path: Option<PathBuf>,
}

impl MaterialCartridgeSpec {
    pub fn from_static(
        name: &'static str,
        dxbc: &'static [u8],
        dev_hlsl_path: Option<&'static str>,
    ) -> Self {
        Self {
            id: MaterialId::from_name(name),
            name: Cow::Borrowed(name),
            dxbc: Cow::Borrowed(dxbc),
            dev_hlsl_path: dev_hlsl_path.map(PathBuf::from),
        }
    }

    pub fn from_dxbc(
        id: MaterialId,
        name: impl Into<Cow<'static, str>>,
        dxbc: Vec<u8>,
        dev_hlsl_path: Option<PathBuf>,
    ) -> Self {
        Self {
            id,
            name: name.into(),
            dxbc: Cow::Owned(dxbc),
            dev_hlsl_path,
        }
    }
}

/// 单条可插拔材质绘制原语（物理像素坐标系）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MaterialPrimitive {
    pub layer: PaintLayer,
    /// 目标矩形 `[left, top, right, bottom]`（物理像素）
    pub rect: [f32; 4],
    /// 裁剪矩形 `[left, top, right, bottom]`（物理像素）
    pub clip: [f32; 4],
    /// 四角圆角半径 `[tl, tr, br, bl]`（物理像素）
    pub radii: [f32; 4],
    pub material_id: MaterialId,
    /// 64 字节用户自定义参数（`u0..u3`）
    pub uniforms: [[f32; 4]; 4],
    /// 不透明度 `0.0..=1.0`
    pub opacity: f32,
    /// 是否需要实时捕获当前 RTV 下层画面作为 `t1` 背景纹理（用于光学折射/滤镜）
    pub needs_live_backdrop: bool,
    /// 向外扩展的渲染留白边距（物理像素，用于外发光/光晕）
    pub padding_px: f32,
    /// 可选主离屏表面绑定（`t3`，供材质通过 `prism_sample_offscreen(uv)` 采样）
    pub offscreen_t3: Option<OffscreenSurfaceId>,
    /// 可选副离屏表面绑定（`t4`，供材质通过 `prism_sample_offscreen_2(uv)` 采样）
    pub offscreen_t4: Option<OffscreenSurfaceId>,
}

impl Default for MaterialPrimitive {
    fn default() -> Self {
        Self {
            layer: PaintLayer::Base,
            rect: [0.0; 4],
            clip: [0.0, 0.0, 16384.0, 16384.0],
            radii: [0.0; 4],
            material_id: MaterialId::default(),
            uniforms: [[0.0; 4]; 4],
            opacity: 1.0,
            needs_live_backdrop: false,
            padding_px: 0.0,
            offscreen_t3: None,
            offscreen_t4: None,
        }
    }
}

/// GPU Per-Draw 常量缓冲 `cbuffer MaterialParamsCb : register(b1)`（严格 128 字节 16B 对齐）
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct MaterialParamsCb {
    pub rect_ltrb: [f32; 4],
    pub clip_ltrb: [f32; 4],
    pub radii: [f32; 4],
    /// `x = opacity`, `y = padding_px`, `z = live_capture (1/0)`, `w = fullscreen_mode (1/0)`
    pub meta: [f32; 4],
    pub u0: [f32; 4],
    pub u1: [f32; 4],
    pub u2: [f32; 4],
    pub u3: [f32; 4],
}

const _: () = assert!(core::mem::size_of::<MaterialParamsCb>() == 128);
