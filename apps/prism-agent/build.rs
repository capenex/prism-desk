use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let Ok(manifest_dir) = env::var("CARGO_MANIFEST_DIR").map(PathBuf::from) else {
        return;
    };
    let src_manifest = manifest_dir
        .join("..")
        .join("..")
        .join("crates")
        .join("prism-platform-win32")
        .join("app.manifest");

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", src_manifest.display());

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" || !src_manifest.is_file() {
        return;
    }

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

    let Ok(out_dir) = env::var("OUT_DIR").map(PathBuf::from) else {
        return;
    };
    let staged_manifest = out_dir.join("app.manifest");
    if fs::copy(&src_manifest, &staged_manifest).is_err() {
        return;
    }

    let rc_path = out_dir.join("prism_agent_manifest.rc");
    if fs::write(&rc_path, "1 24 \"app.manifest\"\n").is_err() {
        return;
    }

    let obj_path = out_dir.join("prism_agent_manifest.res.o");
    let windres = resolve_windres();

    if let Ok(status) = Command::new(&windres)
        .current_dir(&out_dir)
        .args([
            "--input",
            "prism_agent_manifest.rc",
            "--output",
            "prism_agent_manifest.res.o",
            "--output-format=coff",
        ])
        .status()
    {
        if status.success() && obj_path.is_file() {
            println!("cargo:rustc-link-arg-bins={}", obj_path.display());
        }
    }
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
