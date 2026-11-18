//! 沙箱路径越界守卫（Canonical Path Jail）与受控 Coding Agent 工具集

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone)]
pub struct WorkspaceFile {
    pub rel_path: String,
    pub lines: usize,
}

/// 严格路径越界守卫：所有相对路径必须 canonicalize 并校验位于 `workspace_root` 内部
pub fn resolve_sandboxed_path(workspace_root: &Path, rel_path: &str) -> Result<PathBuf, String> {
    let canonical_root = fs::canonicalize(workspace_root)
        .map_err(|e| format!("无法规范化沙箱根目录 {}: {e}", workspace_root.display()))?;
    let trimmed = rel_path.trim();
    if trimmed.is_empty() || trimmed == "." || trimmed == "./" || trimmed == ".\\" {
        return Ok(canonical_root);
    }
    if trimmed.contains('\0') {
        return Err("安全拦截: 路径包含非法空字节，已拒绝".into());
    }
    if trimmed.contains(':') {
        return Err(format!("安全拦截: 禁止盘符或备用数据流路径，已拒绝 ({trimmed})"));
    }

    let rel = Path::new(trimmed);
    if rel.is_absolute() {
        return Err(format!("安全拦截: 禁止使用绝对路径，仅允许沙箱内相对路径 ({trimmed})"));
    }
    for comp in rel.components() {
        match comp {
            Component::ParentDir => {
                return Err(format!("安全拦截: 路径包含 '..' 越界逃逸，已拒绝 ({trimmed})"));
            }
            Component::Prefix(_) | Component::RootDir => {
                return Err(format!("安全拦截: 禁止根目录或跨盘符路径，已拒绝 ({trimmed})"));
            }
            Component::CurDir | Component::Normal(_) => {}
        }
    }

    let candidate = canonical_root.join(rel);
    if fs::symlink_metadata(&candidate).is_ok() {
        let canon = fs::canonicalize(&candidate)
            .map_err(|e| format!("路径规范化失败 ({trimmed}): {e}"))?;
        if !canon.starts_with(&canonical_root) {
            return Err(format!("安全拦截: 真实路径/符号链接逃逸至沙箱外，已拒绝 ({trimmed})"));
        }
        return Ok(canon);
    }

    // 目标文件尚不存在（如 write_file 新建）：向上寻找最近已存在祖先并做 canonicalize 校验
    let mut probe = candidate.as_path();
    let mut missing_tail: Vec<std::ffi::OsString> = Vec::new();
    while fs::symlink_metadata(probe).is_err() {
        let Some(name) = probe.file_name() else {
            return Err(format!("安全拦截: 无效目标路径 ({trimmed})"));
        };
        missing_tail.push(name.to_os_string());
        let Some(parent) = probe.parent() else {
            return Err(format!("安全拦截: 路径超出沙箱根目录 ({trimmed})"));
        };
        probe = parent;
    }

    let anc_canon = fs::canonicalize(probe)
        .map_err(|e| format!("父目录规范化失败 ({trimmed}): {e}"))?;
    if !anc_canon.starts_with(&canonical_root) {
        return Err(format!("安全拦截: 父目录位于沙箱外，已拒绝 ({trimmed})"));
    }
    let mut final_path = anc_canon;
    for part in missing_tail.into_iter().rev() {
        final_path.push(part);
    }
    Ok(final_path)
}

pub fn scan_workspace_files(root: &Path) -> Vec<WorkspaceFile> {
    let Ok(canon_root) = fs::canonicalize(root) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    collect_files(&canon_root, &canon_root, 0, &mut out);
    out.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    out
}

fn collect_files(canon_root: &Path, dir: &Path, depth: usize, out: &mut Vec<WorkspaceFile>) {
    if depth > 5 || out.len() >= 400 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.')
            || matches!(name.as_str(), "target" | "node_modules" | "dist" | "__pycache__")
        {
            continue;
        }
        let Ok(canon_entry) = fs::canonicalize(&path) else {
            continue;
        };
        if !canon_entry.starts_with(canon_root) {
            continue;
        }
        if canon_entry.is_dir() {
            collect_files(canon_root, &canon_entry, depth + 1, out);
        } else if is_supported_source_file(&name) {
            let rel = canon_entry
                .strip_prefix(canon_root)
                .unwrap_or(&canon_entry)
                .to_string_lossy()
                .replace('\\', "/");
            let lines = fs::read_to_string(&canon_entry).map(|s| s.lines().count()).unwrap_or(0);
            out.push(WorkspaceFile { rel_path: rel, lines });
        }
    }
}

fn is_supported_source_file(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    [".rs", ".toml", ".md", ".hlsl", ".manifest", ".ps1", ".json", ".py", ".js", ".ts", ".txt"]
        .iter()
        .any(|ext| low.ends_with(ext))
}

pub fn read_file_preview(root: &Path, rel_path: &str, max_lines: usize) -> String {
    let target = match resolve_sandboxed_path(root, rel_path) {
        Ok(p) => p,
        Err(err) => return err,
    };
    let Ok(raw) = fs::read_to_string(&target) else {
        return format!("无法读取文件：{rel_path}");
    };
    let lines: Vec<&str> = raw.lines().collect();
    let mut body: String = lines
        .iter()
        .take(max_lines)
        .enumerate()
        .map(|(i, l)| format!("{:>2} | {}", i + 1, l))
        .collect::<Vec<_>>()
        .join("\n");
    if lines.len() > max_lines {
        body.push_str(&format!("\n... (共 {} 行，预览前 {max_lines} 行)", lines.len()));
    }
    body
}

pub fn tool_list_files(root: &Path, rel_dir: Option<&str>) -> Result<(String, String), String> {
    let dir_arg = rel_dir.unwrap_or(".").trim();
    let target = resolve_sandboxed_path(root, dir_arg)?;
    if !target.is_dir() {
        return Err(format!("目标不是目录: {dir_arg}"));
    }
    let canon_root = fs::canonicalize(root).map_err(|e| format!("根目录校验失败: {e}"))?;
    let mut files = Vec::new();
    collect_files(&canon_root, &target, 0, &mut files);
    files.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    let listing = if files.is_empty() {
        "(目录为空)".to_string()
    } else {
        files.iter().map(|f| format!("{} ({} lines)", f.rel_path, f.lines)).collect::<Vec<_>>().join("\n")
    };
    let detail = format!("{} · {} files", if dir_arg.is_empty() { "." } else { dir_arg }, files.len());
    Ok((detail, listing))
}

pub fn tool_read_file(root: &Path, rel_path: &str) -> Result<(String, String), String> {
    let target = resolve_sandboxed_path(root, rel_path)?;
    if !target.is_file() {
        return Err(format!("文件不存在或非普通文件: {rel_path}"));
    }
    let raw = fs::read_to_string(&target).map_err(|e| format!("读取失败 ({rel_path}): {e}"))?;
    let total_lines = raw.lines().count();
    let numbered: String = raw
        .lines()
        .take(260)
        .enumerate()
        .map(|(i, l)| format!("{:>3} | {}", i + 1, l))
        .collect::<Vec<_>>()
        .join("\n");
    let detail = format!("{rel_path} · {total_lines} lines");
    Ok((detail, truncate_chars(&numbered, 12_000)))
}

pub fn tool_write_file(root: &Path, rel_path: &str, content: &str) -> Result<(String, String), String> {
    let target = resolve_sandboxed_path(root, rel_path)?;
    let canon_root = fs::canonicalize(root).map_err(|e| format!("根目录校验失败: {e}"))?;
    if target == canon_root {
        return Err("安全拦截: 不能将文件直接覆盖写入根目录".into());
    }
    if let Some(parent) = target.parent() {
        if !parent.starts_with(&canon_root) {
            return Err("安全拦截: 父目录越界".into());
        }
        fs::create_dir_all(parent).map_err(|e| format!("创建目录失败: {e}"))?;
    }
    fs::write(&target, content.as_bytes()).map_err(|e| format!("写入失败 ({rel_path}): {e}"))?;
    let lines = content.lines().count();
    let detail = format!("{rel_path} · {lines} lines");
    let msg = format!("已写入 {rel_path}（{lines} 行，{} 字节）", content.len());
    Ok((detail, msg))
}

pub fn tool_edit_file(root: &Path, rel_path: &str, old_text: &str, new_text: &str) -> Result<(String, String), String> {
    if old_text.is_empty() {
        return Err("edit_file 参数错误: old_text 不能为空".into());
    }
    let target = resolve_sandboxed_path(root, rel_path)?;
    if !target.is_file() {
        return Err(format!("文件不存在: {rel_path}"));
    }
    let raw = fs::read_to_string(&target).map_err(|e| format!("读取失败 ({rel_path}): {e}"))?;
    let normalized = raw.replace("\r\n", "\n");
    let old_norm = old_text.replace("\r\n", "\n");
    let new_norm = new_text.replace("\r\n", "\n");
    let count = normalized.matches(&old_norm).count();
    if count == 0 {
        return Err(format!("未在 {rel_path} 中找到精确匹配的 old_text 片段"));
    }
    if count > 1 {
        return Err(format!("在 {rel_path} 中匹配到 {count} 处片段，请提供更精确上下文"));
    }
    let updated = normalized.replacen(&old_norm, &new_norm, 1);
    let final_body = if raw.contains("\r\n") { updated.replace('\n', "\r\n") } else { updated };
    fs::write(&target, final_body.as_bytes()).map_err(|e| format!("写回失败 ({rel_path}): {e}"))?;
    let detail = format!("{rel_path} · 1 hunk");
    let msg = format!("已精准更新 {rel_path}（替换 1 处代码片段）");
    Ok((detail, msg))
}

pub fn validate_sandbox_command(command: &str) -> Result<(), String> {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return Err("命令不能为空".into());
    }
    let low = trimmed.to_ascii_lowercase();
    if trimmed.contains("..") || low.contains("~/") || low.contains("~\\") || trimmed.contains("\\\\") {
        return Err(format!("安全拦截: 命令包含越界路径或 '..' 逃逸，已拒绝 ({trimmed})"));
    }
    if low.contains("set-location") || low.contains("push-location") || low.contains("cd /") || low.contains("cd \\") {
        return Err(format!("安全拦截: 禁止切换至沙箱外目录 ({trimmed})"));
    }
    // 禁止出现任何盘符绝对路径（如 E:/... 或 C:\...）
    let bytes = trimmed.as_bytes();
    for i in 0..bytes.len().saturating_sub(2) {
        if bytes[i].is_ascii_alphabetic() && bytes[i + 1] == b':' && (bytes[i + 2] == b'\\' || bytes[i + 2] == b'/') {
            return Err(format!("安全拦截: 命令禁止包含绝对路径，仅允许沙箱内相对路径 ({trimmed})"));
        }
    }
    Ok(())
}

pub fn tool_run_sandbox_cmd(root: &Path, rel_cwd: Option<&str>, command: &str) -> Result<(String, String), String> {
    let cwd = resolve_sandboxed_path(root, rel_cwd.unwrap_or("."))?;
    if !cwd.is_dir() {
        return Err("工作目录不存在或非目录".into());
    }
    validate_sandbox_command(command)?;
    let mut cmd = Command::new("cmd.exe");
    cmd.args(["/C", command]).current_dir(&cwd);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output().map_err(|e| format!("启动命令失败: {e}"))?;
    let merged = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
    .trim()
    .to_string();
    let code = out.status.code().unwrap_or(-1);
    let detail = format!("{} · exit {}", truncate_chars(command, 26), code);
    if out.status.success() {
        let body = if merged.is_empty() { "(exit 0, 无输出)".into() } else { truncate_chars(&merged, 4000) };
        Ok((detail, body))
    } else {
        Err(format!("命令返回非零退出码 ({code}):\n{}", truncate_chars(&merged, 3000)))
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    let cut: String = s.chars().take(max_chars).collect();
    format!("{cut}\n... (输出已截断)")
}
