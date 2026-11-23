//! 开发期材质卡带热重载器（仅 `#[cfg(debug_assertions)]` 编译，Release 彻底零 DLL 引用）
//!
//! Release 产物中本模块退化为零大小空壳，不包含任何 `LoadLibraryA` 或 `d3dcompiler_47.dll` 符号与字符串。

use crate::material_slot::MaterialId;
use crate::offscreen_slot::OffscreenSurfaceId;

/// 离屏通道着色器热重载类型
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OffscreenShaderKind {
    PingPongPs,
    Compute,
}

/// 单次热重载轮询结果摘要
#[derive(Debug, Default, Clone)]
pub struct HotReloadReport {
    pub reloaded: Vec<MaterialId>,
    pub errors: Vec<(MaterialId, String)>,
    pub offscreen_reloaded: Vec<OffscreenSurfaceId>,
    pub offscreen_errors: Vec<(OffscreenSurfaceId, String)>,
}

#[cfg(not(debug_assertions))]
#[derive(Default)]
pub(crate) struct MaterialHotReloader;

#[cfg(not(debug_assertions))]
impl MaterialHotReloader {
    pub fn new() -> Self { Self }
    pub fn is_enabled(&self) -> bool { false }
    pub fn set_enabled(&mut self, _enabled: bool) {}
    pub fn track(&mut self, _id: MaterialId, _path: std::path::PathBuf) {}
    pub fn poll(
        &mut self,
        _device: &windows::Win32::Graphics::Direct3D11::ID3D11Device,
        _shaders: &mut std::collections::HashMap<
            MaterialId,
            windows::Win32::Graphics::Direct3D11::ID3D11PixelShader,
        >,
    ) -> HotReloadReport {
        HotReloadReport::default()
    }
}

#[cfg(not(debug_assertions))]
#[derive(Default)]
pub(crate) struct OffscreenHotReloader;

#[cfg(not(debug_assertions))]
impl OffscreenHotReloader {
    pub fn new() -> Self { Self }
    pub fn set_enabled(&mut self, _enabled: bool) {}
    pub fn track(&mut self, _id: OffscreenSurfaceId, _kind: OffscreenShaderKind, _path: std::path::PathBuf) {}
    pub fn poll(
        &mut self,
        _device: &windows::Win32::Graphics::Direct3D11::ID3D11Device,
        _ps_shaders: &mut std::collections::HashMap<
            OffscreenSurfaceId,
            windows::Win32::Graphics::Direct3D11::ID3D11PixelShader,
        >,
        _cs_shaders: &mut std::collections::HashMap<
            OffscreenSurfaceId,
            windows::Win32::Graphics::Direct3D11::ID3D11ComputeShader,
        >,
        _report: &mut HotReloadReport,
    ) {}
}

#[cfg(debug_assertions)]
mod dev_impl {
    use super::{HotReloadReport, OffscreenShaderKind};
    use crate::device_helpers::{create_cs, create_ps};
    use crate::material_slot::MaterialId;
    use crate::offscreen_slot::OffscreenSurfaceId;
    use std::collections::HashMap;
    use std::ffi::{c_char, c_void, CString};
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::time::SystemTime;
    use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
    use windows::Win32::Graphics::Direct3D11::{
        ID3D11ComputeShader, ID3D11Device, ID3D11PixelShader,
    };

    const D3DCOMPILE_OPTIMIZATION_LEVEL3: u32 = 1 << 15;
    const D3D_COMPILE_STANDARD_FILE_INCLUDE: *const c_void = core::ptr::without_provenance(1);

    #[repr(C)]
    struct ID3DBlobVtbl {
        query_interface:
            unsafe extern "system" fn(*mut ID3DBlobRaw, *const c_void, *mut *mut c_void) -> i32,
        add_ref: unsafe extern "system" fn(*mut ID3DBlobRaw) -> u32,
        release: unsafe extern "system" fn(*mut ID3DBlobRaw) -> u32,
        get_buffer_pointer: unsafe extern "system" fn(*mut ID3DBlobRaw) -> *const c_void,
        get_buffer_size: unsafe extern "system" fn(*mut ID3DBlobRaw) -> usize,
    }

    #[repr(C)]
    struct ID3DBlobRaw {
        vtbl: *const ID3DBlobVtbl,
    }

    struct BlobGuard(*mut ID3DBlobRaw);

    impl BlobGuard {
        fn as_bytes(&self) -> &[u8] {
            if self.0.is_null() {
                return &[];
            }
            unsafe {
                let vtbl = &*(*self.0).vtbl;
                let ptr = (vtbl.get_buffer_pointer)(self.0) as *const u8;
                let len = (vtbl.get_buffer_size)(self.0);
                if ptr.is_null() || len == 0 {
                    &[]
                } else {
                    core::slice::from_raw_parts(ptr, len)
                }
            }
        }
    }

    impl Drop for BlobGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    let vtbl = &*(*self.0).vtbl;
                    let _ = (vtbl.release)(self.0);
                }
            }
        }
    }

    type D3DCompileFn = unsafe extern "system" fn(
        p_src_data: *const c_void,
        src_data_size: usize,
        p_source_name: *const u8,
        p_defines: *const c_void,
        p_include: *const c_void,
        p_entrypoint: *const u8,
        p_target: *const u8,
        flags1: u32,
        flags2: u32,
        pp_code: *mut *mut ID3DBlobRaw,
        pp_error_msgs: *mut *mut ID3DBlobRaw,
    ) -> i32;

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryA(lp_lib_file_name: *const c_char) -> *mut c_void;
        fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const c_char) -> *const c_void;
        fn FreeLibrary(h_lib_module: *mut c_void) -> i32;
    }

    pub(super) struct DynamicD3dCompiler {
        module: *mut c_void,
        compile_fn: D3DCompileFn,
    }

    impl DynamicD3dCompiler {
        pub(super) fn load() -> Result<Self, String> {
            let module = unsafe { LoadLibraryA(c"d3dcompiler_47.dll".as_ptr()) };
            if module.is_null() {
                return Err("Failed to load d3dcompiler_47.dll for debug hot-reload".to_string());
            }
            let proc_ptr = unsafe { GetProcAddress(module, c"D3DCompile".as_ptr()) };
            if proc_ptr.is_null() {
                unsafe {
                    let _ = FreeLibrary(module);
                }
                return Err("GetProcAddress(D3DCompile) returned null".to_string());
            }
            let compile_fn: D3DCompileFn = unsafe { core::mem::transmute(proc_ptr) };
            Ok(Self { module, compile_fn })
        }

        pub(super) fn compile_hlsl(
            &self,
            hlsl_path: &Path,
            source: &[u8],
            entry: &str,
            target: &str,
        ) -> Result<Vec<u8>, String> {
            let src_name_c = format!("{}\0", hlsl_path.display());
            let entry_c = CString::new(entry).map_err(|e| format!("Invalid HLSL entry: {e}"))?;
            let target_c = CString::new(target).map_err(|e| format!("Invalid HLSL target: {e}"))?;

            let mut code_ptr: *mut ID3DBlobRaw = core::ptr::null_mut();
            let mut err_ptr: *mut ID3DBlobRaw = core::ptr::null_mut();

            let hr = unsafe {
                (self.compile_fn)(
                    source.as_ptr() as *const c_void,
                    source.len(),
                    src_name_c.as_ptr(),
                    core::ptr::null(),
                    D3D_COMPILE_STANDARD_FILE_INCLUDE,
                    entry_c.as_ptr().cast(),
                    target_c.as_ptr().cast(),
                    D3DCOMPILE_OPTIMIZATION_LEVEL3,
                    0,
                    &mut code_ptr,
                    &mut err_ptr,
                )
            };

            let code_guard = BlobGuard(code_ptr);
            let err_guard = BlobGuard(err_ptr);
            if hr < 0 {
                let err_msg = String::from_utf8_lossy(err_guard.as_bytes());
                return Err(format!(
                    "HLSL compile failed for '{}' [{entry}/{target}] (0x{:08X}): {}",
                    hlsl_path.display(),
                    hr as u32,
                    err_msg.trim()
                ));
            }
            let bytes = code_guard.as_bytes();
            if bytes.len() < 32 || &bytes[..4] != b"DXBC" || !bytes.len().is_multiple_of(4) {
                return Err(format!(
                    "Invalid DXBC output for '{}' (len={})",
                    hlsl_path.display(),
                    bytes.len()
                ));
            }
            Ok(bytes.to_vec())
        }

        pub(super) fn compile_ps(&self, hlsl_path: &Path, source: &[u8]) -> Result<Vec<u8>, String> {
            self.compile_hlsl(hlsl_path, source, "prism_ps_entry", "ps_4_0")
        }
    }

    impl Drop for DynamicD3dCompiler {
        fn drop(&mut self) {
            if !self.module.is_null() {
                unsafe {
                    let _ = FreeLibrary(self.module);
                }
            }
        }
    }

    struct WatchedShader {
        path: PathBuf,
        last_modified: Option<SystemTime>,
        last_hash: u64,
    }

    fn fnv1a_bytes(bytes: &[u8]) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for &b in bytes {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h
    }

    pub(crate) struct MaterialHotReloader {
        enabled: bool,
        watched: HashMap<MaterialId, WatchedShader>,
        compiler: Option<DynamicD3dCompiler>,
    }

    impl MaterialHotReloader {
        pub fn new() -> Self {
            let enabled = std::env::var("PRISM_SHADER_HOT_RELOAD")
                .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(false);
            Self {
                enabled,
                watched: HashMap::new(),
                compiler: None,
            }
        }

        pub fn is_enabled(&self) -> bool {
            self.enabled
        }

        pub fn set_enabled(&mut self, enabled: bool) {
            self.enabled = enabled;
        }

        pub fn track(&mut self, id: MaterialId, path: PathBuf) {
            let last_modified = fs::metadata(&path).and_then(|m| m.modified()).ok();
            let last_hash = fs::read(&path).map(|b| fnv1a_bytes(&b)).unwrap_or(0);
            self.watched.insert(
                id,
                WatchedShader {
                    path,
                    last_modified,
                    last_hash,
                },
            );
        }

        pub fn poll(
            &mut self,
            device: &ID3D11Device,
            shaders: &mut HashMap<MaterialId, ID3D11PixelShader>,
        ) -> HotReloadReport {
            let mut report = HotReloadReport::default();
            if !self.enabled || self.watched.is_empty() {
                return report;
            }

            let mut dirty: Vec<(MaterialId, PathBuf, Vec<u8>)> = Vec::new();
            for (&id, entry) in &mut self.watched {
                let Ok(source) = fs::read(&entry.path) else {
                    continue;
                };
                let hash = fnv1a_bytes(&source);
                let modified = fs::metadata(&entry.path).and_then(|m| m.modified()).ok();
                if hash != entry.last_hash || (modified != entry.last_modified && hash != entry.last_hash) {
                    entry.last_hash = hash;
                    entry.last_modified = modified;
                    dirty.push((id, entry.path.clone(), source));
                }
            }

            if dirty.is_empty() {
                return report;
            }

            if self.compiler.is_none() {
                match DynamicD3dCompiler::load() {
                    Ok(c) => self.compiler = Some(c),
                    Err(err) => {
                        eprintln!("[prism material hot-reload] {err}");
                        for (id, _, _) in dirty {
                            report.errors.push((id, err.clone()));
                        }
                        return report;
                    }
                }
            }

            let Some(compiler) = self.compiler.as_ref() else {
                return report;
            };

            for (id, path, source) in dirty {
                match compiler.compile_ps(&path, &source) {
                    Ok(dxbc) => match create_ps(device, &dxbc) {
                        Ok(ps) => {
                            shaders.insert(id, ps);
                            report.reloaded.push(id);
                        }
                        Err(err) => {
                            eprintln!("[prism material hot-reload] create_ps failed: {err}");
                            report.errors.push((id, err));
                        }
                    },
                    Err(err) => {
                        eprintln!("[prism material hot-reload] {err}");
                        report.errors.push((id, err));
                    }
                }
            }

            report
        }
    }

    struct WatchedOffscreen {
        kind: OffscreenShaderKind,
        path: PathBuf,
        last_modified: Option<SystemTime>,
        last_hash: u64,
    }

    pub(crate) struct OffscreenHotReloader {
        enabled: bool,
        watched: HashMap<OffscreenSurfaceId, WatchedOffscreen>,
        compiler: Option<DynamicD3dCompiler>,
    }

    impl OffscreenHotReloader {
        pub fn new() -> Self {
            let enabled = std::env::var("PRISM_SHADER_HOT_RELOAD")
                .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(false);
            Self { enabled, watched: HashMap::new(), compiler: None }
        }

        pub fn set_enabled(&mut self, enabled: bool) {
            self.enabled = enabled;
        }

        pub fn track(&mut self, id: OffscreenSurfaceId, kind: OffscreenShaderKind, path: PathBuf) {
            let last_modified = fs::metadata(&path).and_then(|m| m.modified()).ok();
            let last_hash = fs::read(&path).map(|b| fnv1a_bytes(&b)).unwrap_or(0);
            self.watched.insert(id, WatchedOffscreen { kind, path, last_modified, last_hash });
        }

        pub fn poll(
            &mut self,
            device: &ID3D11Device,
            ps_shaders: &mut HashMap<OffscreenSurfaceId, ID3D11PixelShader>,
            cs_shaders: &mut HashMap<OffscreenSurfaceId, ID3D11ComputeShader>,
            report: &mut HotReloadReport,
        ) {
            if !self.enabled || self.watched.is_empty() {
                return;
            }
            let mut dirty: Vec<(OffscreenSurfaceId, OffscreenShaderKind, PathBuf, Vec<u8>)> = Vec::new();
            for (&id, entry) in &mut self.watched {
                let Ok(source) = fs::read(&entry.path) else {
                    continue;
                };
                let hash = fnv1a_bytes(&source);
                let modified = fs::metadata(&entry.path).and_then(|m| m.modified()).ok();
                if hash != entry.last_hash || (modified != entry.last_modified && hash != entry.last_hash) {
                    entry.last_hash = hash;
                    entry.last_modified = modified;
                    dirty.push((id, entry.kind, entry.path.clone(), source));
                }
            }
            if dirty.is_empty() {
                return;
            }
            if self.compiler.is_none() {
                match DynamicD3dCompiler::load() {
                    Ok(c) => self.compiler = Some(c),
                    Err(err) => {
                        for (id, _, _, _) in dirty {
                            report.offscreen_errors.push((id, err.clone()));
                        }
                        return;
                    }
                }
            }
            let Some(compiler) = self.compiler.as_ref() else {
                return;
            };
            let supports_cs = unsafe { device.GetFeatureLevel().0 >= D3D_FEATURE_LEVEL_11_0.0 };
            for (id, kind, path, source) in dirty {
                let (entry, target) = match kind {
                    OffscreenShaderKind::PingPongPs => ("prism_pass_entry", "ps_4_0"),
                    OffscreenShaderKind::Compute => ("prism_cs_entry", "cs_5_0"),
                };
                match compiler.compile_hlsl(&path, &source, entry, target) {
                    Ok(dxbc) => match kind {
                        OffscreenShaderKind::PingPongPs => match create_ps(device, &dxbc) {
                            Ok(ps) => {
                                ps_shaders.insert(id, ps);
                                report.offscreen_reloaded.push(id);
                            }
                            Err(err) => report.offscreen_errors.push((id, err)),
                        },
                        OffscreenShaderKind::Compute => {
                            if !supports_cs {
                                continue;
                            }
                            match create_cs(device, &dxbc) {
                                Ok(cs) => {
                                    cs_shaders.insert(id, cs);
                                    report.offscreen_reloaded.push(id);
                                }
                                Err(err) => report.offscreen_errors.push((id, err)),
                            }
                        }
                    },
                    Err(err) => {
                        eprintln!("[prism offscreen hot-reload] {err}");
                        report.offscreen_errors.push((id, err));
                    }
                }
            }
        }
    }
}

#[cfg(debug_assertions)]
pub(crate) use dev_impl::{MaterialHotReloader, OffscreenHotReloader};

/// 开发期辅助函数：直接将单个材质 HLSL 源码文件编译为 DXBC 字节码（Release 下不可用）
#[cfg(debug_assertions)]
pub fn compile_material_hlsl_debug(hlsl_path: &std::path::Path) -> Result<Vec<u8>, String> {
    compile_hlsl_debug(hlsl_path, "prism_ps_entry", "ps_4_0")
}

/// 开发期辅助函数：按指定入口与目标档案编译单个 HLSL 文件为 DXBC（支持 `ps_4_0` / `cs_5_0`，Release 下不可用）
#[cfg(debug_assertions)]
pub fn compile_hlsl_debug(
    hlsl_path: &std::path::Path,
    entry: &str,
    target: &str,
) -> Result<Vec<u8>, String> {
    let source = std::fs::read(hlsl_path)
        .map_err(|e| format!("Failed to read '{}': {e}", hlsl_path.display()))?;
    let compiler = dev_impl::DynamicD3dCompiler::load()?;
    compiler.compile_hlsl(hlsl_path, &source, entry, target)
}
