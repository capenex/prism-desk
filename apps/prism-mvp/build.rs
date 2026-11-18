use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let src_manifest = manifest_dir
        .join("..")
        .join("..")
        .join("crates")
        .join("prism-platform-win32")
        .join("app.manifest");

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", src_manifest.display());

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    assert!(
        src_manifest.is_file(),
        "Win32 PerMonitorV2 manifest missing at {}",
        src_manifest.display()
    );

    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env == "msvc" {
        let canonical = fs::canonicalize(&src_manifest).unwrap_or(src_manifest);
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
            canonical.display()
        );
        return;
    }

    // x86_64-pc-windows-gnu:
    // 直接在最终 bin crate 编译 RT_MANIFEST COFF 对象并通过 rustc-link-arg-bins 直传链接器，
    // 彻底杜绝 rlib 静态库归档裁剪与 -Wl,--gc-sections 丢弃 .rsrc 资源节！
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let staged_manifest = out_dir.join("app.manifest");
    fs::copy(&src_manifest, &staged_manifest).expect("Failed to stage app.manifest to OUT_DIR");

    let rc_path = out_dir.join("prism_mvp_manifest.rc");
    // CREATEPROCESS_MANIFEST_RESOURCE_ID (1), RT_MANIFEST (24)
    fs::write(&rc_path, "1 24 \"app.manifest\"\n").expect("Failed to write .rc file");

    let obj_path = out_dir.join("prism_mvp_manifest.res.o");
    let windres = resolve_windres();

    let status = Command::new(&windres)
        .current_dir(&out_dir)
        .args([
            "--input",
            "prism_mvp_manifest.rc",
            "--output",
            "prism_mvp_manifest.res.o",
            "--output-format=coff",
        ])
        .status()
        .unwrap_or_else(|e| panic!("Failed to execute windres ({}): {e}", windres.display()));

    assert!(
        status.success() && obj_path.is_file(),
        "windres failed to compile PerMonitorV2 manifest into COFF resource object"
    );

    println!("cargo:rustc-link-arg-bins={}", obj_path.display());
}

fn resolve_windres() -> PathBuf {
    if let Ok(custom) = env::var("WINDRES") {
        let p = PathBuf::from(custom);
        if p.is_file() {
            return p;
        }
    }

    for candidate in ["x86_64-w64-mingw32-windres.exe", "windres.exe"] {
        if let Some(found) = find_in_path(candidate) {
            return found;
        }
    }

    let fallback = Path::new(r"D:\ds workspace\tools\w64devkit\bin\windres.exe");
    if fallback.is_file() {
        return fallback.to_path_buf();
    }

    PathBuf::from("windres")
}

fn find_in_path(bin_name: &str) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        let full = dir.join(bin_name);
        if full.is_file() {
            return Some(full);
        }
    }
    None
}
