//! 真实 Windows 开始菜单 `.lnk` 索引、内置高频工具、实用指令与中英文模糊打分排序

use crate::math_eval::{try_eval_expression, MathResult};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category { All, Apps, Calc, Commands }

impl Category {
    pub const fn label(self) -> &'static str {
        match self { Self::All => "全部", Self::Apps => "应用", Self::Calc => "计算", Self::Commands => "指令" }
    }
    pub const fn index(self) -> usize {
        match self { Self::All => 0, Self::Apps => 1, Self::Calc => 2, Self::Commands => 3 }
    }
    pub const fn from_index(idx: usize) -> Self {
        match idx % 4 { 1 => Self::Apps, 2 => Self::Calc, 3 => Self::Commands, _ => Self::All }
    }
    pub const fn next(self) -> Self { Self::from_index(self.index() + 1) }
    pub const fn prev(self) -> Self { Self::from_index(self.index() + 3) }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltinCmd { Quota, Uuid, Timestamp, OpenWorkspace }

#[derive(Debug, Clone)]
pub enum ItemKind {
    Calc(MathResult),
    App { target: String, source_label: &'static str },
    Command(BuiltinCmd),
}

#[derive(Debug, Clone)]
pub struct SpotlightItem {
    pub title: String,
    pub subtitle: String,
    pub keywords: String,
    pub badge: &'static str,
    pub priority: i32,
    pub kind: ItemKind,
}

#[derive(Debug, Clone)]
pub struct TimestampSnapshot {
    pub unix_secs: u64,
    pub unix_millis: u128,
    pub iso_utc: String,
    pub iso_local_cst: String,
}

pub fn default_workspace_dir() -> PathBuf {
    if let Some(env_dir) = std::env::var_os("PRISM_WORKSPACE")
        .map(PathBuf::from)
        .filter(|d| d.exists())
    {
        return env_dir;
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn resolve_prism_coder_target() -> String {
    let root = default_workspace_dir();
    let rel = root.join(r"target\release\prism-agent.exe");
    if rel.exists() { return rel.to_string_lossy().into_owned(); }
    let dbg = root.join(r"target\debug\prism-agent.exe");
    if dbg.exists() { dbg.to_string_lossy().into_owned() } else { rel.to_string_lossy().into_owned() }
}

/// 构建启动器完整索引：内置高频工具 + 实用指令 + 开始菜单真实 `.lnk`（深度 <= 3、去重）
pub fn build_catalog() -> Vec<SpotlightItem> {
    let mut items = Vec::with_capacity(96);
    let mut seen = HashSet::with_capacity(96);
    let ws_path = default_workspace_dir().to_string_lossy().into_owned();
    let coder_exe = resolve_prism_coder_target();

    let builtins = [
        mk_item("Prism Coder", "纯 GPU 桌面编程助手 · apps/prism-agent", "prism coder agent pc ai ide", "应用", 120,
            ItemKind::App { target: coder_exe, source_label: "Prism 套件" }),
        mk_item("查模型配额 (quota)", "实时运行 check_quota.py 查看模型配额与重置时间", "quota balance limit cmxpe peie yue argon gemini claude", "指令", 115,
            ItemKind::Command(BuiltinCmd::Quota)),
        mk_item("生成 UUID", "即时生成标准 v4 UUID · Enter 复制到剪贴板", "uuid guid id scuuid random", "指令", 110,
            ItemKind::Command(BuiltinCmd::Uuid)),
        mk_item("当前时间戳 (now)", "Unix 秒 / 毫秒 + ISO-8601 · Enter 复制", "now time timestamp unix iso sjc dqsjc", "指令", 108,
            ItemKind::Command(BuiltinCmd::Timestamp)),
        mk_item("打开 Prism 工作区", &ws_path, "prism workspace folder dir repo dk gz", "指令", 105,
            ItemKind::Command(BuiltinCmd::OpenWorkspace)),
        sys_app("PowerShell", "Windows 命令行与脚本终端", "ps pwsh shell terminal zhongduan", "powershell.exe", 96),
        sys_app("记事本", "轻量纯文本编辑器 · notepad.exe", "notepad jsb txt editor", "notepad.exe", 92),
        sys_app("任务管理器", "查看进程、CPU 与 GPU 性能 · taskmgr.exe", "taskmgr tm rwglq process cpu", "taskmgr.exe", 90),
        sys_app("资源管理器", "浏览本机磁盘与文件 · explorer.exe", "explorer file zyglq folder", "explorer.exe", 88),
        sys_app("系统设置", "Windows 系统与显示/网络配置 · ms-settings:", "settings config xtsz", "ms-settings:", 86),
        sys_app("计算器", "Windows 系统计算器 · calc.exe", "calc calculator jsq math", "calc.exe", 84),
    ];

    for item in builtins {
        seen.insert(item.title.to_ascii_lowercase());
        items.push(item);
    }
    scan_start_menu_shortcuts(&mut items, &mut seen);
    items
}

fn mk_item(t: &str, s: &str, kw: &str, badge: &'static str, pri: i32, kind: ItemKind) -> SpotlightItem {
    SpotlightItem { title: t.into(), subtitle: s.into(), keywords: kw.into(), badge, priority: pri, kind }
}

fn sys_app(t: &str, s: &str, kw: &str, target: &str, pri: i32) -> SpotlightItem {
    mk_item(t, s, kw, "应用", pri, ItemKind::App { target: target.into(), source_label: "系统工具" })
}

fn scan_start_menu_shortcuts(out: &mut Vec<SpotlightItem>, seen: &mut HashSet<String>) {
    let mut scanned = 0usize;
    for env_key in ["ProgramData", "APPDATA"] {
        if let Ok(base) = std::env::var(env_key) {
            let root = PathBuf::from(base).join(r"Microsoft\Windows\Start Menu\Programs");
            if root.is_dir() {
                walk_lnk_dir(&root, 0, out, seen, &mut scanned);
            }
        }
    }
}

fn walk_lnk_dir(dir: &Path, depth: usize, out: &mut Vec<SpotlightItem>, seen: &mut HashSet<String>, scanned: &mut usize) {
    if depth > 3 || *scanned >= 180 { return; }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        if *scanned >= 180 { break; }
        let path = entry.path();
        if path.is_dir() {
            walk_lnk_dir(&path, depth + 1, out, seen, scanned);
            continue;
        }
        if !path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
            continue;
        }
        let Some(name) = path.file_stem().and_then(|s| s.to_str()).map(str::trim) else { continue };
        let low = name.to_ascii_lowercase();
        if name.is_empty()
            || ["uninstall", "卸载", "readme", "website", "help"].iter().any(|k| low.contains(k))
            || !seen.insert(low.clone())
        {
            continue;
        }
        let folder = path.parent().and_then(|p| p.file_name()).and_then(|n| n.to_str()).unwrap_or("Programs");
        out.push(SpotlightItem {
            title: name.to_string(),
            subtitle: format!("开始菜单 · {folder}"),
            keywords: format!("{low} {} lnk", extract_initials(name)),
            badge: "应用",
            priority: 40,
            kind: ItemKind::App { target: path.to_string_lossy().into_owned(), source_label: "开始菜单" },
        });
        *scanned += 1;
    }
}

/// 综合计算器 + 分类过滤 + 模糊打分排序
pub fn query_items(catalog: &[SpotlightItem], query: &str, category: Category) -> Vec<SpotlightItem> {
    let trimmed = query.trim();
    let mut results = Vec::with_capacity(24);

    if matches!(category, Category::All | Category::Calc) {
        if let Some(math) = try_eval_expression(trimmed) {
            results.push(make_calc_item(math, 10_000));
        } else if category == Category::Calc && trimmed.is_empty() {
            for (idx, sample) in [
                "(1280*800)/1024 + sqrt(256)", "0xFF + 1", "2^16 - 1", "round(pi * 1000) / 1000",
            ].iter().enumerate() {
                if let Some(m) = try_eval_expression(sample) {
                    results.push(make_calc_item(m, 900 - idx as i32));
                }
            }
            return results;
        }
    }
    if category == Category::Calc { return results; }

    let mut scored: Vec<(i32, &SpotlightItem)> = catalog
        .iter()
        .filter(|it| match category {
            Category::All => true,
            Category::Apps => matches!(it.kind, ItemKind::App { .. }),
            Category::Commands => matches!(it.kind, ItemKind::Command(_)),
            Category::Calc => false,
        })
        .filter_map(|it| {
            if trimmed.is_empty() {
                Some((it.priority, it))
            } else {
                fuzzy_match_item(trimmed, it).map(|s| (s + it.priority / 4, it))
            }
        })
        .collect();

    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.title.cmp(&b.1.title)));
    results.extend(scored.into_iter().take(48).map(|(_, it)| it.clone()));
    results
}

fn make_calc_item(math: MathResult, priority: i32) -> SpotlightItem {
    SpotlightItem {
        title: format!("= {}", math.formatted),
        subtitle: math.expr.clone(),
        keywords: "calc math".into(),
        badge: "计算",
        priority,
        kind: ItemKind::Calc(math),
    }
}

pub fn fuzzy_match_item(query: &str, item: &SpotlightItem) -> Option<i32> {
    let q = query.trim().to_lowercase();
    if q.is_empty() { return Some(0); }
    let (title, sub, kw) = (item.title.to_lowercase(), item.subtitle.to_lowercase(), item.keywords.to_lowercase());
    let mut best = score_field(&q, &title, 260, 180, 120);
    let initials = extract_initials(&item.title);
    if !initials.is_empty() && initials.starts_with(&q) {
        let sc = 195 + (q.len() as i32 * 8);
        best = Some(best.map_or(sc, |b| b.max(sc)));
    }
    for sc in [score_field(&q, &kw, 170, 130, 80), score_field(&q, &sub, 100, 75, 45)].into_iter().flatten() {
        best = Some(best.map_or(sc, |b| b.max(sc)));
    }
    best
}

fn score_field(q: &str, target: &str, prefix_w: i32, substr_w: i32, subseq_w: i32) -> Option<i32> {
    if target == q { return Some(prefix_w + 80); }
    if target.starts_with(q) { return Some(prefix_w + 20 - (target.len() as i32).min(40)); }
    if let Some(pos) = target.find(q) {
        let wb = if pos == 0 || target.as_bytes().get(pos.saturating_sub(1)).is_some_and(|b| !b.is_ascii_alphanumeric()) { 25 } else { 0 };
        return Some(substr_w + wb - (pos as i32).min(30));
    }
    let (mut t_chars, mut matched, mut gaps) = (target.chars(), 0i32, 0i32);
    for qc in q.chars() {
        let mut found = false;
        for tc in t_chars.by_ref() {
            if tc == qc { found = true; matched += 1; break; }
            gaps += 1;
        }
        if !found { return None; }
    }
    Some((subseq_w + matched * 6 - gaps.min(40)).max(10))
}

fn extract_initials(s: &str) -> String {
    let (mut out, mut prev_sep) = (String::new(), true);
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            if prev_sep || ch.is_ascii_uppercase() { out.push(ch.to_ascii_lowercase()); }
            prev_sep = false;
        } else {
            prev_sep = true;
        }
    }
    out
}

pub fn generate_uuid_v4(counter: u64) -> String {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0x517C_C1B7_2722_0A95);
    let hi = splitmix64(nanos ^ (std::process::id() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ counter);
    let lo = splitmix64(hi ^ counter.wrapping_mul(0xBF58_476D_1CE4_E5B9) ^ 0xA076_1D64_78BD_642F);
    let mut b = [0u8; 16];
    b[..8].copy_from_slice(&hi.to_be_bytes());
    b[8..].copy_from_slice(&lo.to_be_bytes());
    b[6] = (b[6] & 0x0F) | 0x40;
    b[8] = (b[8] & 0x3F) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    )
}

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

pub fn current_timestamp_snapshot() -> TimestampSnapshot {
    let dur = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = dur.as_secs();
    TimestampSnapshot {
        unix_secs: secs,
        unix_millis: dur.as_millis(),
        iso_utc: format_iso8601(secs as i64, 0, "Z"),
        iso_local_cst: format_iso8601(secs as i64, 8 * 3600, "+08:00"),
    }
}

fn format_iso8601(unix_secs: i64, offset_secs: i64, suffix: &str) -> String {
    let total = unix_secs + offset_secs;
    let (days, sod) = (total.div_euclid(86_400), total.rem_euclid(86_400));
    let (h, m, s) = (sod / 3600, (sod % 3600) / 60, sod % 60);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let mut y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    if mo <= 2 { y += 1; }
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{m:02}:{s:02}{suffix}")
}

pub fn launch_external_target(target: &str) -> Result<(), String> {
    let mut cmd = Command::new("cmd");
    cmd.args(["/C", "start", "", target]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.spawn().map(|_| ()).map_err(|e| format!("启动失败: {e}"))
}

pub fn run_quota_script() -> Result<String, String> {
    let script_path = std::env::var("PRISM_QUOTA_SCRIPT")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "未配置 PRISM_QUOTA_SCRIPT 环境变量".to_string())?;
    let mut cmd = Command::new("python");
    cmd.arg(&script_path);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output().map_err(|e| format!("无法执行 python: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if out.status.success() {
        Ok(if stdout.is_empty() { "(无输出)".into() } else { stdout })
    } else if !stderr.is_empty() {
        Err(stderr)
    } else {
        Err(format!("脚本退出码 {:?}", out.status.code()))
    }
}
