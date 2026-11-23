//! 通用离屏乒乓像素着色器（`ps_4_0`）与通用计算着色器（`cs_5_0`）槽位契约
//!
//! L1 纯渲染原语层：零 UI 概念，仅定义离屏表面 ID、通道声明、结构化缓冲描述与 GPU 常量布局。

use std::borrow::Cow;
use std::path::PathBuf;

/// 确定性 64 位离屏表面标识符（FNV-1a 64-bit，支持 `const fn` 编译期求值）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct OffscreenSurfaceId(pub u64);

impl OffscreenSurfaceId {
    /// 内置示例离屏乒乓通道：Gray-Scott 反应扩散（Turing 斑图 PDE）
    pub const DEMO_REACTION_DIFFUSION: Self = Self::from_name("demo_reaction_diffusion");
    /// 内置示例计算着色器通道：4096 粒子漩涡星云（`cs_5_0` + `RWStructuredBuffer` + `RWTexture2D`）
    pub const DEMO_PARTICLE_SWARM: Self = Self::from_name("demo_particle_swarm");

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

/// 可选持久化计算结构化缓冲描述（绑定至 `u1` `RWStructuredBuffer`）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ComputeBufferSpec {
    pub element_count: u32,
    pub element_stride: u32,
}

impl ComputeBufferSpec {
    #[inline]
    pub const fn new(element_count: u32, element_stride: u32) -> Self {
        Self {
            element_count,
            element_stride,
        }
    }
}

/// 离屏乒乓像素着色器通道声明（`ps_4_0`，双 `RGBA16F` 纹理乒乓迭代）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PingPongPassSpec {
    pub id: OffscreenSurfaceId,
    pub width: u32,
    pub height: u32,
    pub steps_per_frame: u32,
    pub dt_secs: f32,
    pub reset: bool,
    pub uniforms: [[f32; 4]; 4],
}

impl PingPongPassSpec {
    pub const fn new(id: OffscreenSurfaceId, width: u32, height: u32) -> Self {
        Self {
            id,
            width,
            height,
            steps_per_frame: 1,
            dt_secs: 1.0 / 60.0,
            reset: false,
            uniforms: [[0.0; 4]; 4],
        }
    }
}

/// 离屏通用计算着色器通道声明（`cs_5_0`，`FL_11_0+` 门禁，支持可选乒乓与 `u1` 结构化缓冲）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ComputePassSpec {
    pub id: OffscreenSurfaceId,
    pub width: u32,
    pub height: u32,
    pub ping_pong: bool,
    pub clear_each_frame: bool,
    pub steps_per_frame: u32,
    pub dt_secs: f32,
    pub reset: bool,
    pub dispatch_groups: Option<[u32; 3]>,
    pub buffer: Option<ComputeBufferSpec>,
    pub uniforms: [[f32; 4]; 4],
}

impl ComputePassSpec {
    pub const fn new(id: OffscreenSurfaceId, width: u32, height: u32) -> Self {
        Self {
            id,
            width,
            height,
            ping_pong: false,
            clear_each_frame: false,
            steps_per_frame: 1,
            dt_secs: 1.0 / 60.0,
            reset: false,
            dispatch_groups: None,
            buffer: None,
            uniforms: [[0.0; 4]; 4],
        }
    }
}

/// 统一离屏通道声明（由 `ScenePrimitiveList::offscreen_passes` 每帧声明，空列表零显存零开销）
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OffscreenPassSpec {
    PingPongPs(PingPongPassSpec),
    Compute(ComputePassSpec),
}

impl OffscreenPassSpec {
    #[inline]
    pub const fn id(&self) -> OffscreenSurfaceId {
        match self {
            Self::PingPongPs(p) => p.id,
            Self::Compute(c) => c.id,
        }
    }
}

/// 外部注册离屏通道着色器字节码描述符
#[derive(Debug, Clone)]
pub struct OffscreenShaderSpec {
    pub id: OffscreenSurfaceId,
    pub name: Cow<'static, str>,
    pub dxbc: Cow<'static, [u8]>,
    pub dev_hlsl_path: Option<PathBuf>,
}

/// GPU 离屏通道常量缓冲 `cbuffer OffscreenPassCb : register(b1)`（严格 96 字节 16B 对齐）
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct OffscreenPassCb {
    /// `x = width`, `y = height`, `z = dt_secs`, `w = time_secs`
    pub pass_info: [f32; 4],
    /// `x = cursor_u (0..1)`, `y = cursor_v (0..1)`, `z = cursor_active (1/0)`, `w = reset_flag (1/0)`
    pub cursor_info: [f32; 4],
    pub u0: [f32; 4],
    pub u1: [f32; 4],
    pub u2: [f32; 4],
    pub u3: [f32; 4],
}

const _: () = assert!(core::mem::size_of::<OffscreenPassCb>() == 96);
