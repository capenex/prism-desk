//! 编译期离线 HLSL -> DXBC 预编译脚本（零新增 build-dependencies）
//!
//! 仅在构建宿主机动态加载系统 `d3dcompiler_47.dll` 的 `D3DCompile` 入口，
//! 以 O3 编译 4 份 Shader 字节码写入 `OUT_DIR`，彻底消除产物运行期对 `d3dcompiler_47.dll` 的任何依赖。

use std::env;
use std::ffi::{c_char, c_void};
use std::fs;
use std::path::{Path, PathBuf};
use std::process;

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

struct ModuleGuard(*mut c_void);

impl Drop for ModuleGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = FreeLibrary(self.0);
            }
        }
    }
}

struct ShaderJob<'a> {
    rel_hlsl: &'a str,
    source_name: &'a str,
    entry: &'a str,
    target: &'a str,
    out_cso: &'a str,
}

fn compile_shader_to_cso(
    d3d_compile: D3DCompileFn,
    manifest_dir: &Path,
    out_dir: &Path,
    job: &ShaderJob<'_>,
) -> Result<(), String> {
    let hlsl_path = manifest_dir.join(job.rel_hlsl);
    let source = fs::read(&hlsl_path)
        .map_err(|e| format!("Failed to read HLSL '{}': {e}", hlsl_path.display()))?;

    let src_name_c = format!("{}\0", hlsl_path.display());
    let entry_c = format!("{}\0", job.entry);
    let target_c = format!("{}\0", job.target);

    let mut code_ptr: *mut ID3DBlobRaw = core::ptr::null_mut();
    let mut err_ptr: *mut ID3DBlobRaw = core::ptr::null_mut();

    let hr = unsafe {
        d3d_compile(
            source.as_ptr() as *const c_void,
            source.len(),
            src_name_c.as_ptr(),
            core::ptr::null(),
            D3D_COMPILE_STANDARD_FILE_INCLUDE,
            entry_c.as_ptr(),
            target_c.as_ptr(),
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
            "D3DCompile({}:{} [{}]) failed with HRESULT 0x{:08X}: {}",
            job.source_name,
            job.entry,
            job.target,
            hr as u32,
            err_msg.trim()
        ));
    }

    let bytes = code_guard.as_bytes();
    if bytes.len() < 32 || &bytes[..4] != b"DXBC" || !bytes.len().is_multiple_of(4) {
        return Err(format!(
            "Invalid DXBC output for {}:{} (len={})",
            job.source_name,
            job.entry,
            bytes.len()
        ));
    }

    let out_path = out_dir.join(job.out_cso);
    fs::write(&out_path, bytes)
        .map_err(|e| format!("Failed to write '{}': {e}", out_path.display()))?;
    Ok(())
}

fn run() -> Result<(), String> {
    println!("cargo:rerun-if-changed=shaders/sdf_primitive.hlsl");
    println!("cargo:rerun-if-changed=shaders/liquid_raytrace.hlsli");
    println!("cargo:rerun-if-changed=shaders/liquid_optics.hlsli");
    println!("cargo:rerun-if-changed=shaders/ferrofluid.hlsli");
    println!("cargo:rerun-if-changed=shaders/widget_fx.hlsli");
    println!("cargo:rerun-if-changed=shaders/fluid_sim.hlsl");
    println!("cargo:rerun-if-changed=shaders/textured_glyph.hlsl");
    println!("cargo:rerun-if-changed=shaders/glass_backdrop.hlsl");
    println!("cargo:rerun-if-changed=shaders/aurora_curtain.hlsli");
    println!("cargo:rerun-if-changed=shaders/xuan_paper.hlsli");
    println!("cargo:rerun-if-changed=shaders/theme_transition.hlsl");
    println!("cargo:rerun-if-changed=shaders/solar_wind.hlsl");
    println!("cargo:rerun-if-changed=shaders/material_prelude.hlsli");
    println!("cargo:rerun-if-changed=shaders/material_quad.hlsl");
    println!("cargo:rerun-if-changed=shaders/materials");
    println!("cargo:rerun-if-changed=shaders/offscreen_prelude.hlsli");
    println!("cargo:rerun-if-changed=shaders/passes");
    println!("cargo:rerun-if-changed=shaders/compute");
    println!("cargo:rerun-if-changed=build.rs");

    let manifest_dir = PathBuf::from(
        env::var("CARGO_MANIFEST_DIR").map_err(|e| format!("CARGO_MANIFEST_DIR missing: {e}"))?,
    );
    let out_dir =
        PathBuf::from(env::var("OUT_DIR").map_err(|e| format!("OUT_DIR missing: {e}"))?);

    let module = unsafe { LoadLibraryA(c"d3dcompiler_47.dll".as_ptr()) };
    if module.is_null() {
        return Err("Failed to load host d3dcompiler_47.dll for offline shader build".to_string());
    }
    let _module_guard = ModuleGuard(module);

    let proc_ptr = unsafe { GetProcAddress(module, c"D3DCompile".as_ptr()) };
    if proc_ptr.is_null() {
        return Err("GetProcAddress(D3DCompile) returned null".to_string());
    }
    let d3d_compile: D3DCompileFn = unsafe { core::mem::transmute(proc_ptr) };

    let jobs = [
        ShaderJob {
            rel_hlsl: "shaders/sdf_primitive.hlsl",
            source_name: "sdf_primitive.hlsl",
            entry: "vs_main",
            target: "vs_4_0",
            out_cso: "sdf_vs.cso",
        },
        ShaderJob {
            rel_hlsl: "shaders/sdf_primitive.hlsl",
            source_name: "sdf_primitive.hlsl",
            entry: "ps_main",
            target: "ps_4_0",
            out_cso: "sdf_ps.cso",
        },
        ShaderJob {
            rel_hlsl: "shaders/textured_glyph.hlsl",
            source_name: "textured_glyph.hlsl",
            entry: "vs_main",
            target: "vs_4_0",
            out_cso: "glyph_vs.cso",
        },
        ShaderJob {
            rel_hlsl: "shaders/textured_glyph.hlsl",
            source_name: "textured_glyph.hlsl",
            entry: "ps_main",
            target: "ps_4_0",
            out_cso: "glyph_ps.cso",
        },
        ShaderJob {
            rel_hlsl: "shaders/glass_backdrop.hlsl",
            source_name: "glass_backdrop.hlsl",
            entry: "vs_fullscreen",
            target: "vs_4_0",
            out_cso: "backdrop_vs.cso",
        },
        ShaderJob {
            rel_hlsl: "shaders/glass_backdrop.hlsl",
            source_name: "glass_backdrop.hlsl",
            entry: "ps_backdrop_gen",
            target: "ps_4_0",
            out_cso: "backdrop_gen_ps.cso",
        },
        ShaderJob {
            rel_hlsl: "shaders/glass_backdrop.hlsl",
            source_name: "glass_backdrop.hlsl",
            entry: "ps_backdrop_wallpaper",
            target: "ps_4_0",
            out_cso: "backdrop_wallpaper_ps.cso",
        },
        ShaderJob {
            rel_hlsl: "shaders/glass_backdrop.hlsl",
            source_name: "glass_backdrop.hlsl",
            entry: "ps_gaussian_blur",
            target: "ps_4_0",
            out_cso: "backdrop_blur_ps.cso",
        },
        ShaderJob {
            rel_hlsl: "shaders/glass_backdrop.hlsl",
            source_name: "glass_backdrop.hlsl",
            entry: "ps_backdrop_blit",
            target: "ps_4_0",
            out_cso: "backdrop_blit_ps.cso",
        },
        ShaderJob {
            rel_hlsl: "shaders/theme_transition.hlsl",
            source_name: "theme_transition.hlsl",
            entry: "ps_theme_ripple",
            target: "ps_4_0",
            out_cso: "theme_ripple_ps.cso",
        },
        ShaderJob {
            rel_hlsl: "shaders/fluid_sim.hlsl",
            source_name: "fluid_sim.hlsl",
            entry: "ps_fluid_step",
            target: "ps_4_0",
            out_cso: "fluid_sim_ps.cso",
        },
        ShaderJob {
            rel_hlsl: "shaders/solar_wind.hlsl",
            source_name: "solar_wind.hlsl",
            entry: "cs_solar_wind",
            target: "cs_5_0",
            out_cso: "solar_wind_cs.cso",
        },
        ShaderJob {
            rel_hlsl: "shaders/solar_wind.hlsl",
            source_name: "solar_wind.hlsl",
            entry: "vs_solar_wind",
            target: "vs_5_0",
            out_cso: "solar_wind_vs.cso",
        },
        ShaderJob {
            rel_hlsl: "shaders/solar_wind.hlsl",
            source_name: "solar_wind.hlsl",
            entry: "ps_solar_wind",
            target: "ps_5_0",
            out_cso: "solar_wind_ps.cso",
        },
        ShaderJob {
            rel_hlsl: "shaders/material_quad.hlsl",
            source_name: "material_quad.hlsl",
            entry: "vs_material",
            target: "vs_4_0",
            out_cso: "material_quad_vs.cso",
        },
    ];

    for job in &jobs {
        compile_shader_to_cso(d3d_compile, &manifest_dir, &out_dir, job)?;
    }

    compile_material_cartridges(d3d_compile, &manifest_dir, &out_dir)?;
    compile_offscreen_cartridges(d3d_compile, &manifest_dir, &out_dir)?;

    Ok(())
}

fn scan_hlsl_dir(dir: &Path) -> Result<Vec<(String, String, PathBuf)>, String> {
    let mut entries: Vec<(String, String, PathBuf)> = Vec::new();
    if !dir.is_dir() {
        return Ok(entries);
    }
    let read_dir = fs::read_dir(dir)
        .map_err(|e| format!("Failed to scan '{}': {e}", dir.display()))?;
    for item in read_dir {
        let entry = item.map_err(|e| format!("Failed to read shader dir entry: {e}"))?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let is_hlsl = path
            .extension()
            .and_then(|s| s.to_str())
            .map(|ext| ext.eq_ignore_ascii_case("hlsl"))
            .unwrap_or(false);
        if !is_hlsl {
            continue;
        }
        let Some(file_name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if !stem.is_empty() {
            entries.push((stem.to_string(), file_name.to_string(), path));
        }
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(entries)
}

fn compile_offscreen_cartridges(
    d3d_compile: D3DCompileFn,
    manifest_dir: &Path,
    out_dir: &Path,
) -> Result<(), String> {
    let passes = scan_hlsl_dir(&manifest_dir.join("shaders").join("passes"))?;
    let computes = scan_hlsl_dir(&manifest_dir.join("shaders").join("compute"))?;

    let mut manifest = String::from(
        "// Auto-generated by build.rs — do not edit.\n\
         pub(crate) struct BuiltinOffscreenPassAsset {\n\
             pub name: &'static str,\n\
             pub dxbc: &'static [u8],\n\
             #[cfg(debug_assertions)]\n\
             pub dev_hlsl_path: &'static str,\n\
         }\n\n\
         pub(crate) const BUILTIN_OFFSCREEN_PS_PASSES: &[BuiltinOffscreenPassAsset] = &[\n",
    );

    for (stem, file_name, abs_path) in &passes {
        let rel_hlsl = format!("shaders/passes/{file_name}");
        let out_cso = format!("pass_{stem}.cso");
        println!("cargo:rerun-if-changed={rel_hlsl}");
        let job = ShaderJob {
            rel_hlsl: &rel_hlsl,
            source_name: file_name,
            entry: "prism_pass_entry",
            target: "ps_4_0",
            out_cso: &out_cso,
        };
        compile_shader_to_cso(d3d_compile, manifest_dir, out_dir, &job)?;
        let abs_str = abs_path.to_string_lossy();
        manifest.push_str(&format!(
            "    BuiltinOffscreenPassAsset {{\n\
                 name: {stem:?},\n\
                 dxbc: include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{out_cso}\")),\n\
                 #[cfg(debug_assertions)]\n\
                 dev_hlsl_path: {abs_str:?},\n\
             }},\n"
        ));
    }
    manifest.push_str("];\n\npub(crate) const BUILTIN_OFFSCREEN_CS_PASSES: &[BuiltinOffscreenPassAsset] = &[\n");

    for (stem, file_name, abs_path) in &computes {
        let rel_hlsl = format!("shaders/compute/{file_name}");
        let out_cso = format!("cs_{stem}.cso");
        println!("cargo:rerun-if-changed={rel_hlsl}");
        let job = ShaderJob {
            rel_hlsl: &rel_hlsl,
            source_name: file_name,
            entry: "prism_cs_entry",
            target: "cs_5_0",
            out_cso: &out_cso,
        };
        compile_shader_to_cso(d3d_compile, manifest_dir, out_dir, &job)?;
        let abs_str = abs_path.to_string_lossy();
        manifest.push_str(&format!(
            "    BuiltinOffscreenPassAsset {{\n\
                 name: {stem:?},\n\
                 dxbc: include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{out_cso}\")),\n\
                 #[cfg(debug_assertions)]\n\
                 dev_hlsl_path: {abs_str:?},\n\
             }},\n"
        ));
    }
    manifest.push_str("];\n");

    let manifest_path = out_dir.join("offscreen_manifest.rs");
    fs::write(&manifest_path, manifest)
        .map_err(|e| format!("Failed to write '{}': {e}", manifest_path.display()))?;
    Ok(())
}

fn compile_material_cartridges(
    d3d_compile: D3DCompileFn,
    manifest_dir: &Path,
    out_dir: &Path,
) -> Result<(), String> {
    let materials_dir = manifest_dir.join("shaders").join("materials");
    let mut entries: Vec<(String, String, PathBuf)> = Vec::new();
    if materials_dir.is_dir() {
        let read_dir = fs::read_dir(&materials_dir)
            .map_err(|e| format!("Failed to scan '{}': {e}", materials_dir.display()))?;
        for item in read_dir {
            let entry = item.map_err(|e| format!("Failed to read material dir entry: {e}"))?;
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let is_hlsl = path
                .extension()
                .and_then(|s| s.to_str())
                .map(|ext| ext.eq_ignore_ascii_case("hlsl"))
                .unwrap_or(false);
            if !is_hlsl {
                continue;
            }
            let Some(file_name) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if stem.is_empty() {
                continue;
            }
            entries.push((stem.to_string(), file_name.to_string(), path));
        }
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));

    let mut manifest = String::from(
        "// Auto-generated by build.rs — do not edit.\n\
         pub(crate) struct BuiltinMaterialAsset {\n\
             pub name: &'static str,\n\
             pub dxbc: &'static [u8],\n\
             #[cfg(debug_assertions)]\n\
             pub dev_hlsl_path: &'static str,\n\
         }\n\n\
         pub(crate) const BUILTIN_MATERIALS: &[BuiltinMaterialAsset] = &[\n",
    );

    for (stem, file_name, abs_path) in &entries {
        let rel_hlsl = format!("shaders/materials/{file_name}");
        let out_cso = format!("mat_{stem}.cso");
        println!("cargo:rerun-if-changed={rel_hlsl}");
        let job = ShaderJob {
            rel_hlsl: &rel_hlsl,
            source_name: file_name,
            entry: "prism_ps_entry",
            target: "ps_4_0",
            out_cso: &out_cso,
        };
        compile_shader_to_cso(d3d_compile, manifest_dir, out_dir, &job)?;

        let abs_str = abs_path.to_string_lossy();
        manifest.push_str(&format!(
            "    BuiltinMaterialAsset {{\n\
                 name: {stem:?},\n\
                 dxbc: include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{out_cso}\")),\n\
                 #[cfg(debug_assertions)]\n\
                 dev_hlsl_path: {abs_str:?},\n\
             }},\n"
        ));
    }
    manifest.push_str("];\n");

    let manifest_path = out_dir.join("materials_manifest.rs");
    fs::write(&manifest_path, manifest)
        .map_err(|e| format!("Failed to write '{}': {e}", manifest_path.display()))?;
    Ok(())
}

fn main() {
    if let Err(err) = run() {
        eprintln!("prism-renderer-d3d11 build.rs error: {err}");
        process::exit(1);
    }
}
