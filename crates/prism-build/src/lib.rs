//! Zero-dependency Windows PerMonitorV2 manifest embedder for Prism-Desk applications.
//!
//! Call [`embed_windows_manifest`], [`embed_windows_manifest_with_name`], or
//! [`embed_custom_windows_manifest`] from your application crate's `build.rs`.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const DEFAULT_APP_NAME: &str = "PrismDesk.App";
const STAGED_MANIFEST_NAME: &str = "prism_app.manifest";
const RC_FILE_NAME: &str = "prism_app_manifest.rc";
const OBJ_FILE_NAME: &str = "prism_app_manifest.res.o";

/// Embeds the default PerMonitorV2 Windows 10/11 application manifest
/// using `"PrismDesk.App"` as the Win32 assembly identity name.
pub fn embed_windows_manifest() {
    embed_windows_manifest_with_name(DEFAULT_APP_NAME);
}

/// Embeds a PerMonitorV2 Windows 10/11 application manifest with a custom
/// Win32 assembly identity name.
///
/// The name is sanitized to contain only ASCII alphanumeric characters,
/// `.`, `-`, and `_` (falling back to `"PrismDesk.App"` if empty).
pub fn embed_windows_manifest_with_name(app_name: &str) {
    println!("cargo:rerun-if-changed=build.rs");

    if !is_windows_target() {
        return;
    }

    let out_dir = out_dir_path();
    let xml = render_manifest_xml(app_name);
    let staged_manifest = out_dir.join(STAGED_MANIFEST_NAME);
    if let Err(err) = fs::write(&staged_manifest, xml) {
        panic!(
            "prism-build: failed to write generated manifest to {}: {err}",
            staged_manifest.display()
        );
    }

    embed_staged_manifest(&out_dir, &staged_manifest);
}

/// Embeds a custom Windows application manifest file.
///
/// Relative paths are resolved against `CARGO_MANIFEST_DIR`.
pub fn embed_custom_windows_manifest(manifest_path: impl AsRef<Path>) {
    println!("cargo:rerun-if-changed=build.rs");

    let input_path = manifest_path.as_ref();
    let resolved = if input_path.is_absolute() {
        input_path.to_path_buf()
    } else {
        let manifest_dir = match env::var("CARGO_MANIFEST_DIR") {
            Ok(dir) => PathBuf::from(dir),
            Err(err) => panic!("prism-build: CARGO_MANIFEST_DIR is not set: {err}"),
        };
        manifest_dir.join(input_path)
    };

    println!("cargo:rerun-if-changed={}", resolved.display());

    if !is_windows_target() {
        return;
    }

    assert!(
        resolved.is_file(),
        "prism-build: custom Windows manifest file not found at {}",
        resolved.display()
    );

    let out_dir = out_dir_path();
    let staged_manifest = out_dir.join(STAGED_MANIFEST_NAME);
    if let Err(err) = fs::copy(&resolved, &staged_manifest) {
        panic!(
            "prism-build: failed to stage custom manifest from {} to {}: {err}",
            resolved.display(),
            staged_manifest.display()
        );
    }

    embed_staged_manifest(&out_dir, &staged_manifest);
}

/// Sanitizes an assembly identity name for use inside a Win32 XML manifest.
pub fn sanitize_assembly_name(app_name: &str) -> String {
    let cleaned: String = app_name
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_'))
        .collect();
    if cleaned.is_empty() {
        DEFAULT_APP_NAME.to_string()
    } else {
        cleaned
    }
}

/// Generates the standard Windows 10/11 PerMonitorV2 XML manifest string.
pub fn render_manifest_xml(app_name: &str) -> String {
    let safe_name = sanitize_assembly_name(app_name);
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0" xmlns:asmv3="urn:schemas-microsoft-com:asm.v3">
  <assemblyIdentity type="win32" name="{safe_name}" version="0.1.0.0" processorArchitecture="amd64"/>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <!-- Windows 10 and Windows 11 -->
      <supportedOS Id="{{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}}"/>
    </application>
  </compatibility>
  <asmv3:application>
    <asmv3:windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2, PerMonitor</dpiAwareness>
    </asmv3:windowsSettings>
  </asmv3:application>
</assembly>
"#
    )
}

fn is_windows_target() -> bool {
    env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
}

fn out_dir_path() -> PathBuf {
    match env::var("OUT_DIR") {
        Ok(dir) => PathBuf::from(dir),
        Err(err) => panic!("prism-build: OUT_DIR is not set: {err}"),
    }
}

fn embed_staged_manifest(out_dir: &Path, staged_manifest: &Path) {
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env == "msvc" {
        let canonical = fs::canonicalize(staged_manifest)
            .unwrap_or_else(|_| staged_manifest.to_path_buf());
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
            canonical.display()
        );
        return;
    }

    // x86_64-pc-windows-gnu:
    // Compile RT_MANIFEST (resource ID 1, type 24) directly into a COFF object
    // and pass it via rustc-link-arg-bins so the linker never strips .rsrc.
    let rc_path = out_dir.join(RC_FILE_NAME);
    let rc_body = format!("1 24 \"{STAGED_MANIFEST_NAME}\"\n");
    if let Err(err) = fs::write(&rc_path, rc_body) {
        panic!(
            "prism-build: failed to write resource script to {}: {err}",
            rc_path.display()
        );
    }

    let windres = match resolve_windres() {
        Some(path) => path,
        None => panic!(
            "prism-build: could not find `windres` for the Windows GNU toolchain.\n\
             Ensure your MinGW-w64 / w64devkit `bin` directory is in `PATH`, \
             or set the `WINDRES` environment variable to the full path of `windres.exe`."
        ),
    };

    let obj_path = out_dir.join(OBJ_FILE_NAME);
    let status = match Command::new(&windres)
        .current_dir(out_dir)
        .args([
            "--input",
            RC_FILE_NAME,
            "--output",
            OBJ_FILE_NAME,
            "--output-format=coff",
        ])
        .status()
    {
        Ok(status) => status,
        Err(err) => panic!(
            "prism-build: failed to execute windres ({}): {err}",
            windres.display()
        ),
    };

    assert!(
        status.success() && obj_path.is_file(),
        "prism-build: windres ({}) failed to compile PerMonitorV2 manifest into COFF resource object",
        windres.display()
    );

    println!("cargo:rustc-link-arg-bins={}", obj_path.display());
}

fn resolve_windres() -> Option<PathBuf> {
    if let Ok(custom) = env::var("WINDRES") {
        let p = PathBuf::from(custom);
        if p.is_file() {
            return Some(p);
        }
    }

    for candidate in [
        "x86_64-w64-mingw32-windres.exe",
        "windres.exe",
        "x86_64-w64-mingw32-windres",
        "windres",
    ] {
        if let Some(found) = find_in_path(candidate) {
            return Some(found);
        }
    }

    None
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

#[cfg(test)]
mod tests {
    use super::{render_manifest_xml, sanitize_assembly_name, DEFAULT_APP_NAME};

    #[test]
    fn sanitize_keeps_valid_chars_and_strips_unsafe_xml() {
        assert_eq!(sanitize_assembly_name("PrismDesk.App_1-beta"), "PrismDesk.App_1-beta");
        assert_eq!(sanitize_assembly_name("My App <v1>\"&"), "MyAppv1");
        assert_eq!(sanitize_assembly_name("   <>\"'   "), DEFAULT_APP_NAME);
        assert_eq!(sanitize_assembly_name(""), DEFAULT_APP_NAME);
    }

    #[test]
    fn manifest_xml_contains_per_monitor_v2_and_sanitized_name() {
        let xml = render_manifest_xml("Acme.Studio <2026>");
        assert!(xml.contains(r#"name="Acme.Studio2026""#));
        assert!(xml.contains("PerMonitorV2, PerMonitor"));
        assert!(xml.contains("{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"));
        assert!(xml.contains("<dpiAware xmlns=\"http://schemas.microsoft.com/SMI/2005/WindowsSettings\">true/pm</dpiAware>"));
    }
}
