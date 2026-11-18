//! 后台 Agent 执行核（std::thread + mpsc + WakeHandle 零轮询唤醒）

use crate::gemini_loop::{mask_secret, run_remote_llm};
pub use crate::gemini_loop::mask_key_preview;
use crate::sandbox_tools::resolve_sandboxed_path;
pub use crate::sandbox_tools::{read_file_preview, scan_workspace_files, WorkspaceFile};
use prism_core::WakeHandle;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::Sender;
use std::time::Instant;

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const DEFAULT_VERTEX_BASE: &str =
    "https://aiplatform.googleapis.com/v1beta1/projects/456059700996/locations/global/publishers/google";
const DEFAULT_AISTUDIO_BASE: &str = "https://generativelanguage.googleapis.com/v1beta";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiProvider {
    AutoLocal,
    OpenAi,
    Gemini,
}

impl ApiProvider {
    pub fn label(self) -> &'static str {
        match self {
            Self::AutoLocal => "Auto (Local / Env)",
            Self::OpenAi => "OpenAI Compatible",
            Self::Gemini => "Google Gemini API",
        }
    }
    pub fn next(self) -> Self {
        match self {
            Self::AutoLocal => Self::OpenAi,
            Self::OpenAi => Self::Gemini,
            Self::Gemini => Self::AutoLocal,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AgentConfig {
    pub provider: ApiProvider,
    pub base_url: String,
    pub model: String,
    pub api_key: String,
}

impl AgentConfig {
    pub fn from_env() -> Self {
        if let Some(key) = env_non_empty("GEMINI_API_KEY").or_else(|| env_non_empty("GOOGLE_API_KEY")) {
            let is_vertex = key.starts_with("AQ.");
            let base_url = env_non_empty("GEMINI_BASE_URL").unwrap_or_else(|| {
                if is_vertex { DEFAULT_VERTEX_BASE.into() } else { DEFAULT_AISTUDIO_BASE.into() }
            });
            let model = env_non_empty("GEMINI_MODEL").unwrap_or_else(|| {
                if is_vertex { "gemini-4-neon".into() } else { "gemini-2.5-flash".into() }
            });
            return Self { provider: ApiProvider::Gemini, base_url, model, api_key: key };
        }
        if let Some(key) = env_non_empty("OPENAI_API_KEY") {
            let base = env_non_empty("OPENAI_BASE_URL").unwrap_or_else(|| "https://api.openai.com/v1".into());
            return Self { provider: ApiProvider::OpenAi, base_url: base, model: "gpt-4o-mini".into(), api_key: key };
        }
        Self {
            provider: ApiProvider::AutoLocal,
            base_url: DEFAULT_AISTUDIO_BASE.into(),
            model: "gemini-4-neon".into(),
            api_key: String::new(),
        }
    }

    pub fn effective_mode_label(&self) -> String {
        if self.api_key.trim().is_empty() {
            "Local Analyzer".into()
        } else {
            format!("AI · {}", self.model)
        }
    }
}

fn env_non_empty(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

#[derive(Debug, Clone)]
pub struct ToolCallLog {
    pub tool: String,
    pub detail: String,
    pub duration_ms: u64,
    pub ok: bool,
    pub output_preview: String,
}

#[derive(Debug, Clone)]
pub struct CodeSnippet {
    pub lang: String,
    pub title: String,
    pub content: String,
}

#[derive(Debug, Clone)]
pub struct ChatTurn {
    pub id: u64,
    pub prompt: String,
    pub attached_file: Option<String>,
    pub tools: Vec<ToolCallLog>,
    pub reply: String,
    pub code: Option<CodeSnippet>,
    pub duration_ms: u64,
    pub est_tokens: usize,
    pub mode_label: String,
}

#[derive(Debug, Clone)]
pub enum WorkerUpdate {
    ToolDone { turn_id: u64, log: ToolCallLog },
    Finished {
        turn_id: u64,
        reply: String,
        code: Option<CodeSnippet>,
        duration_ms: u64,
        est_tokens: usize,
        mode_label: String,
    },
}

pub struct SpawnTaskRequest {
    pub root: PathBuf,
    pub config: AgentConfig,
    pub prior_turns: Vec<ChatTurn>,
    pub prompt: String,
    pub attached_file: Option<String>,
    pub turn_id: u64,
    pub tx: Sender<WorkerUpdate>,
    pub wake: Option<WakeHandle>,
}

pub fn spawn_agent_task(req: SpawnTaskRequest) {
    let SpawnTaskRequest { root, config, prior_turns, prompt, attached_file, turn_id, tx, wake } = req;
    std::thread::spawn(move || {
        let emit_tool = |log: ToolCallLog| {
            let _ = tx.send(WorkerUpdate::ToolDone { turn_id, log });
            if let Some(w) = wake {
                w.wake();
            }
        };
        let (reply, code, duration_ms, est_tokens, mode_label) = execute_turn(
            &root,
            &config,
            &prior_turns,
            &prompt,
            attached_file.as_deref(),
            &emit_tool,
        );
        let _ = tx.send(WorkerUpdate::Finished {
            turn_id,
            reply,
            code,
            duration_ms,
            est_tokens,
            mode_label,
        });
        if let Some(w) = wake {
            w.wake();
        }
    });
}

pub fn run_agent_turn_sync(
    root: &Path,
    config: &AgentConfig,
    prior_turns: &[ChatTurn],
    prompt: &str,
    turn_id: u64,
) -> ChatTurn {
    let tools = std::cell::RefCell::new(Vec::new());
    let emit_tool = |log: ToolCallLog| tools.borrow_mut().push(log);
    let (reply, code, duration_ms, est_tokens, mode_label) =
        execute_turn(root, config, prior_turns, prompt, None, &emit_tool);
    ChatTurn {
        id: turn_id,
        prompt: prompt.to_string(),
        attached_file: None,
        tools: tools.into_inner(),
        reply,
        code,
        duration_ms,
        est_tokens,
        mode_label,
    }
}

fn execute_turn(
    root: &Path,
    config: &AgentConfig,
    prior_turns: &[ChatTurn],
    prompt: &str,
    attached: Option<&str>,
    emit_tool: &dyn Fn(ToolCallLog),
) -> (String, Option<CodeSnippet>, u64, usize, String) {
    let start = Instant::now();
    let (reply, code, mode_label) = if !config.api_key.trim().is_empty() {
        match run_remote_llm(root, config, prior_turns, prompt, attached, emit_tool) {
            Ok((r, c)) => (r, c, config.effective_mode_label()),
            Err(err) => {
                let safe_err = mask_secret(&err);
                let (r, c) = run_local_analyzer(root, prompt, attached, emit_tool);
                (
                    format!("远程模型请求失败（{safe_err}），已切换本地分析：\n\n{r}"),
                    c,
                    "Fallback Local".into(),
                )
            }
        }
    } else {
        let (r, c) = run_local_analyzer(root, prompt, attached, emit_tool);
        (r, c, "Local Analyzer".into())
    };
    let duration_ms = start.elapsed().as_millis().max(1) as u64;
    let est_tokens = (prompt.chars().count() + reply.chars().count()) / 3 + 48;
    (reply, code, duration_ms, est_tokens, mode_label)
}

fn run_local_analyzer(
    root: &Path,
    prompt: &str,
    attached: Option<&str>,
    emit: &dyn Fn(ToolCallLog),
) -> (String, Option<CodeSnippet>) {
    let low = prompt.to_ascii_lowercase();
    if let Some(rel) = attached.filter(|_| low.contains("预览") || low.contains("分析") || low.contains("解释") || low.contains("读取")) {
        return analyze_file(root, rel, emit);
    }
    if low.contains("cargo") || low.contains("编译") || low.contains("check") {
        let (log, raw) = exec_cargo_check(root);
        let ok = log.ok;
        emit(log);
        let msg = if ok {
            "工作区 `cargo check --workspace` 校验通过，所有 crate 与应用入口编译零错误。"
        } else {
            "编译检查返回诊断信息，请查看下方编译器输出。"
        };
        return (msg.into(), Some(CodeSnippet { lang: "shell".into(), title: "cargo check --workspace".into(), content: trim_lines(&raw, 16) }));
    }
    if low.contains("git") || low.contains("diff") || low.contains("变更") {
        let (log, raw) = exec_git_status(root);
        emit(log);
        return (
            "已完成 Git 工作区状态与变更统计扫描，可点击顶栏「Diff/报告窗」查看完整排版报告。".into(),
            Some(CodeSnippet { lang: "diff".into(), title: "git status & diff --stat".into(), content: trim_lines(&raw, 16) }),
        );
    }
    if low.contains("行数") || low.contains("体检") || low.contains("loc") || low.contains("统计") {
        let (log, summary, table) = exec_loc_audit(root);
        emit(log);
        return (summary, Some(CodeSnippet { lang: "text".into(), title: "源码行数体检 (Top Files)".into(), content: table }));
    }
    if low.starts_with("搜索 ") || low.starts_with("search ") || low.starts_with("查找 ") {
        let q = prompt.split_once(' ').map(|x| x.1.trim()).unwrap_or("");
        let (log, hits, count) = exec_search_code(root, q);
        emit(log);
        return (
            format!("已在源码中检索 `{q}`，共命中 {count} 处匹配项。"),
            Some(CodeSnippet { lang: "text".into(), title: format!("search_code · {q}"), content: hits }),
        );
    }
    if let Some(rel) = attached {
        return analyze_file(root, rel, emit);
    }
    if low.contains("结构") || low.contains("扫描") || low.contains("目录") || low.contains("scan") {
        return analyze_overview(root, emit);
    }
    for tok in prompt.split_whitespace() {
        let c = tok.trim_matches(|ch| matches!(ch, '`' | '@' | ',' | '。' | ';'));
        if !c.is_empty() && (c.contains('/') || c.contains('.')) {
            if let Ok(p) = resolve_sandboxed_path(root, c) {
                if p.is_file() {
                    return analyze_file(root, &c.replace('\\', "/"), emit);
                }
            }
        }
    }
    let (log, hits, count) = exec_search_code(root, prompt.trim());
    emit(log);
    if count > 0 {
        return (
            format!("当前为本地路由模式，针对 `{}` 检索到 {count} 处引用；在右上角「API 配置」填入 Key 即可开启 AI 多轮推理。", prompt.trim()),
            Some(CodeSnippet { lang: "text".into(), title: "相关代码命中".into(), content: hits }),
        );
    }
    analyze_overview(root, emit)
}

fn analyze_overview(root: &Path, emit: &dyn Fn(ToolCallLog)) -> (String, Option<CodeSnippet>) {
    let t0 = Instant::now();
    let files = scan_workspace_files(root);
    let snippet = files.iter().take(20).map(|f| format!("{} ({}L)", f.rel_path, f.lines)).collect::<Vec<_>>().join("\n");
    emit(ToolCallLog { tool: "list_files".into(), detail: format!("{} files", files.len()), duration_ms: t0.elapsed().as_millis().max(1) as u64, ok: true, output_preview: snippet.clone() });
    (format!("沙箱工作区扫描完成：共索引 {} 个源码文件。", files.len()), Some(CodeSnippet { lang: "text".into(), title: "Workspace Files".into(), content: snippet }))
}

fn analyze_file(root: &Path, rel: &str, emit: &dyn Fn(ToolCallLog)) -> (String, Option<CodeSnippet>) {
    let t0 = Instant::now();
    let preview = read_file_preview(root, rel, 16);
    let ok = !preview.starts_with("安全拦截");
    let total = resolve_sandboxed_path(root, rel).ok().and_then(|p| fs::read_to_string(p).ok()).map(|s| s.lines().count()).unwrap_or(0);
    emit(ToolCallLog { tool: "read_file".into(), detail: format!("{rel} · {total} lines"), duration_ms: t0.elapsed().as_millis().max(1) as u64, ok, output_preview: preview.clone() });
    let lang = rel.rsplit('.').next().unwrap_or("text").to_string();
    (format!("已读取 `{rel}`（共 {total} 行）。"), Some(CodeSnippet { lang, title: rel.into(), content: preview }))
}

fn exec_search_code(root: &Path, q: &str) -> (ToolCallLog, String, usize) {
    let t0 = Instant::now();
    let q = q.trim();
    if q.is_empty() {
        return (ToolCallLog { tool: "search_code".into(), detail: "empty".into(), duration_ms: 1, ok: false, output_preview: "请提供关键词".into() }, "请提供搜索关键词".into(), 0);
    }
    let q_low = q.to_ascii_lowercase();
    let mut hits = Vec::new();
    for f in scan_workspace_files(root) {
        if let Ok(p) = resolve_sandboxed_path(root, &f.rel_path) {
            if let Ok(raw) = fs::read_to_string(p) {
                for (idx, line) in raw.lines().enumerate() {
                    if line.to_ascii_lowercase().contains(&q_low) {
                        hits.push(format!("{}:{}  {}", f.rel_path, idx + 1, line.trim()));
                        if hits.len() >= 16 { break; }
                    }
                }
            }
        }
        if hits.len() >= 16 { break; }
    }
    let count = hits.len();
    let preview = if hits.is_empty() { format!("未在源码中命中 `{q}`") } else { hits.join("\n") };
    (ToolCallLog { tool: "search_code".into(), detail: format!("`{q}` · {count} hits"), duration_ms: t0.elapsed().as_millis().max(1) as u64, ok: true, output_preview: preview.clone() }, preview, count)
}

fn exec_git_status(root: &Path) -> (ToolCallLog, String) {
    let t0 = Instant::now();
    let st = run_cmd(root, "git", &["status", "--short"]);
    let df = run_cmd(root, "git", &["diff", "--stat"]);
    let out = format!("$ git status --short\n{}\n$ git diff --stat\n{}",
        if st.trim().is_empty() { "(working tree clean)" } else { st.trim() },
        if df.trim().is_empty() { "(no unstaged diff)" } else { df.trim() });
    (ToolCallLog { tool: "git_status".into(), detail: "working tree & diff".into(), duration_ms: t0.elapsed().as_millis().max(1) as u64, ok: true, output_preview: out.clone() }, out)
}

fn exec_cargo_check(root: &Path) -> (ToolCallLog, String) {
    let t0 = Instant::now();
    let mut cmd = Command::new("cargo");
    cmd.args(["check", "--workspace", "--message-format=short"]).current_dir(root);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let (ok, out) = match cmd.output() {
        Ok(r) => {
            let txt = format!("{}{}", String::from_utf8_lossy(&r.stdout), String::from_utf8_lossy(&r.stderr)).trim().to_string();
            (r.status.success(), if txt.is_empty() { "Finished cleanly".into() } else { txt })
        }
        Err(e) => (false, format!("无法启动 cargo: {e}")),
    };
    (ToolCallLog { tool: "cargo_check".into(), detail: if ok { "workspace ok" } else { "diagnostics" }.into(), duration_ms: t0.elapsed().as_millis().max(1) as u64, ok, output_preview: trim_lines(&out, 20) }, out)
}

fn exec_loc_audit(root: &Path) -> (ToolCallLog, String, String) {
    let t0 = Instant::now();
    let mut files = scan_workspace_files(root);
    let total_lines: usize = files.iter().map(|f| f.lines).sum();
    files.sort_by_key(|a| std::cmp::Reverse(a.lines));
    let table = files.iter().take(12).map(|f| format!("{:>4} lines  {}", f.lines, f.rel_path)).collect::<Vec<_>>().join("\n");
    let summary = format!("共扫描 {} 个源码文件，累计 {} 行。", files.len(), total_lines);
    (ToolCallLog { tool: "loc_audit".into(), detail: format!("{} files · {} lines", files.len(), total_lines), duration_ms: t0.elapsed().as_millis().max(1) as u64, ok: true, output_preview: table.clone() }, summary, table)
}

fn run_cmd(root: &Path, bin: &str, args: &[&str]) -> String {
    let mut cmd = Command::new(bin);
    cmd.args(args).current_dir(root);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.output().map(|o| format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)))
        .unwrap_or_else(|e| format!("执行 {bin} 失败: {e}"))
}

fn trim_lines(s: &str, max: usize) -> String {
    let lines: Vec<&str> = s.lines().collect();
    if lines.len() <= max { lines.join("\n") } else { format!("{}\n... (已折叠 {} 行)", lines[..max].join("\n"), lines.len() - max) }
}

pub fn build_rich_report_html(root: &Path, turns: &[ChatTurn], selected_file: Option<(&str, &str)>) -> String {
    let git_diff = run_cmd(root, "git", &["diff", "--stat"]);
    let mut turns_html = String::new();
    for t in turns {
        let tools = t.tools.iter().map(|tl| format!("<span class='pill'>{} · {} ({}ms)</span>", esc(&tl.tool), esc(&tl.detail), tl.duration_ms)).collect::<String>();
        let code = t.code.as_ref().map(|c| format!("<div class='ch'>{} · {}</div><pre><code>{}</code></pre>", esc(&c.lang), esc(&c.title), esc(&c.content))).unwrap_or_default();
        turns_html.push_str(&format!("<section class='card'><div class='meta'>USER · {}</div><h3>{}</h3><div class='tools'>{tools}</div><p>{}</p>{code}</section>", esc(&t.mode_label), esc(&t.prompt), esc(&t.reply).replace('\n', "<br/>")));
    }
    let prev = selected_file.map(|(p, b)| format!("<section class='card'><h3>文件预览: {}</h3><pre><code>{}</code></pre></section>", esc(p), esc(b))).unwrap_or_default();
    format!("<!doctype html><html lang='zh-CN'><head><meta charset='utf-8'/><title>Prism Coder Report</title><style>:root{{--bg:#16181D;--card:#1E222A;--fg:#D8DCE3;--muted:#8A94A6;--accent:#7AA2F7;--border:#2E3440;--code:#13151A;}}body{{margin:0;padding:28px;background:var(--bg);color:var(--fg);font:15px/1.75 'Noto Sans SC',system-ui,sans-serif;}}main{{max-width:860px;margin:0 auto;}}.card{{background:var(--card);border:1px solid var(--border);border-radius:12px;padding:18px;margin-bottom:14px;}}.meta{{font-size:12px;color:var(--accent);font-weight:600;}}.tools{{display:flex;flex-wrap:wrap;gap:8px;margin:8px 0;}}.pill{{font-size:12px;padding:2px 9px;border-radius:999px;background:var(--code);border:1px solid var(--border);color:var(--muted);}}.ch{{font-size:12px;color:var(--muted);padding:7px 12px;background:var(--code);border:1px solid var(--border);border-bottom:none;border-radius:8px 8px 0 0;margin-top:10px;}}pre{{margin:0;padding:12px;background:var(--code);border:1px solid var(--border);border-radius:0 0 8px 8px;overflow:auto;font:13px/1.6 'JetBrains Mono',Consolas,monospace;}}</style></head><body><main><h1>Prism Coder · 会话精读与 Diff 报告</h1><section class='card'><div class='meta'>WORKSPACE: {}</div><pre><code>{}</code></pre></section>{turns_html}{prev}</main></body></html>",
        esc(&root.display().to_string()), esc(if git_diff.trim().is_empty() { "(working tree clean)" } else { git_diff.trim() }))
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
