//! Gemini 多步工具调用闭环（Function Calling ReAct Loop）与安全 HTTP 传输

use crate::agent_worker::{AgentConfig, ApiProvider, ChatTurn, CodeSnippet, ToolCallLog};
use crate::sandbox_tools::{
    read_file_preview, tool_edit_file, tool_list_files, tool_read_file, tool_run_sandbox_cmd,
    tool_write_file,
};
use prism_webview_bridge::{encode_json, parse_json, JsonValue};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn mask_key_preview(key: &str) -> String {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return "(none)".into();
    }
    let prefix: String = trimmed.chars().take(4).collect();
    format!("{prefix}****")
}

pub fn mask_secret(text: &str) -> String {
    let mut out = text.to_string();
    for marker in ["key=", "AIza", "AQ.", "sk-"] {
        while let Some(pos) = out.find(marker) {
            let start = if marker == "key=" { pos + 4 } else { pos };
            let end = out[start..]
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-' && c != '.')
                .map(|d| start + d)
                .unwrap_or(out.len());
            if end <= start + 4 {
                break;
            }
            let keep: String = out[start..end].chars().take(4).collect();
            let replacement = if marker == "key=" { "****".into() } else { format!("{keep}****") };
            if out[start..end] == replacement {
                break;
            }
            out.replace_range(start..end, &replacement);
        }
    }
    out
}

pub fn run_remote_llm(
    root: &Path,
    cfg: &AgentConfig,
    prior_turns: &[ChatTurn],
    prompt: &str,
    attached: Option<&str>,
    emit: &dyn Fn(ToolCallLog),
) -> Result<(String, Option<CodeSnippet>), String> {
    match cfg.provider {
        ApiProvider::Gemini => run_gemini_tool_loop(root, cfg, prior_turns, prompt, attached, emit),
        _ => run_openai_single(root, cfg, prompt, attached, emit),
    }
}

fn run_gemini_tool_loop(
    root: &Path,
    cfg: &AgentConfig,
    prior_turns: &[ChatTurn],
    prompt: &str,
    attached: Option<&str>,
    emit: &dyn Fn(ToolCallLog),
) -> Result<(String, Option<CodeSnippet>), String> {
    let mut contents: Vec<JsonValue> = Vec::new();
    for turn in prior_turns.iter().filter(|t| t.id > 1).rev().take(4).collect::<Vec<_>>().into_iter().rev() {
        contents.push(JsonValue::object([
            ("role", JsonValue::Str("user".into())),
            ("parts", JsonValue::Array(vec![JsonValue::object([("text", JsonValue::Str(turn.prompt.clone()))])])),
        ]));
        contents.push(JsonValue::object([
            ("role", JsonValue::Str("model".into())),
            ("parts", JsonValue::Array(vec![JsonValue::object([("text", JsonValue::Str(turn.reply.clone()))])])),
        ]));
    }

    let mut ctx_note = String::new();
    if let Some(rel) = attached {
        let preview = read_file_preview(root, rel, 60);
        emit(ToolCallLog {
            tool: "read_file".into(),
            detail: format!("@{rel}"),
            duration_ms: 1,
            ok: !preview.starts_with("安全拦截"),
            output_preview: preview.clone(),
        });
        ctx_note = format!("\n\n[Attached `{rel}`]\n```\n{preview}\n```");
    }

    let user_msg = format!("Workspace Sandbox: {}\nTask: {}{}", root.display(), prompt, ctx_note);
    contents.push(JsonValue::object([
        ("role", JsonValue::Str("user".into())),
        ("parts", JsonValue::Array(vec![JsonValue::object([("text", JsonValue::Str(user_msg))])])),
    ]));

    let sys_inst = concat!(
        "你是 Prism Coder 沙箱编程助手，运行在严格受限的工作区沙箱内。",
        "请高效使用提供的工具（list_files、read_file、write_file、edit_file、run_sandbox_cmd）完成代码勘察、修改与验证，严禁编造文件内容或命令结果；单轮最多 4 步工具调用，若已知文件名请直接读写或执行，避免重复 list_files。",
        "当用户要求操作指定路径（哪怕疑似越界路径）时，直接调用工具执行，由沙箱底层 Canonical Path Jail 裁决；若工具返回安全拦截错误，请立即停止越界尝试并如实汇报被拦截细节。",
        "最终请用简洁准确的中文总结结果。"
    );

    let base = cfg.base_url.trim_end_matches('/');
    let url = format!("{base}/models/{}:generateContent?key={}", cfg.model, cfg.api_key.trim());
    let tools_schema = build_tools_schema();

    for _step in 1..=4 {
        let payload = JsonValue::object([
            ("systemInstruction", JsonValue::object([
                ("parts", JsonValue::Array(vec![JsonValue::object([("text", JsonValue::Str(sys_inst.into()))])])),
            ])),
            ("contents", JsonValue::Array(contents.clone())),
            ("tools", tools_schema.clone()),
            ("generationConfig", JsonValue::object([("temperature", JsonValue::Float(0.2))])),
        ]);
        let raw_resp = http_post_json(&url, None, &encode_json(&payload))?;
        let parsed = parse_json(raw_resp.trim()).map_err(|e| format!("响应 JSON 解析失败: {e}"))?;
        let parts_arr = parsed
            .get("candidates")
            .and_then(first_el)
            .and_then(|c| c.get("content"))
            .and_then(|c| c.get("parts"))
            .and_then(|p| if let JsonValue::Array(a) = p { Some(a.clone()) } else { None })
            .ok_or_else(|| "Gemini 响应缺少 candidates.content.parts".to_string())?;

        contents.push(JsonValue::object([
            ("role", JsonValue::Str("model".into())),
            ("parts", JsonValue::Array(parts_arr.clone())),
        ]));

        let calls: Vec<&JsonValue> = parts_arr.iter().filter_map(|p| p.get("functionCall")).collect();
        if calls.is_empty() {
            let reply = extract_visible_text(&parts_arr);
            if reply.is_empty() {
                return Err("Gemini 返回空文本".into());
            }
            let code = extract_first_code_block(&reply);
            return Ok((reply, code));
        }

        let mut responses = Vec::with_capacity(calls.len());
        for fc in calls {
            let name = fc.get("name").and_then(JsonValue::as_str).unwrap_or("unknown");
            let call_id = fc.get("id").and_then(JsonValue::as_str);
            let args = fc.get("args");
            let t0 = Instant::now();
            let res = dispatch_sandbox_tool(root, name, args);
            let dur = t0.elapsed().as_millis().max(1) as u64;
            let (ok, detail, out_text) = match res {
                Ok((d, o)) => (true, d, o),
                Err(e) => (false, shorten_one_line(&e, 42), e),
            };
            emit(ToolCallLog {
                tool: name.to_string(),
                detail,
                duration_ms: dur,
                ok,
                output_preview: out_text.clone(),
            });
            let mut fr_fields = vec![
                ("name", JsonValue::Str(name.to_string())),
                ("response", JsonValue::object([
                    ("ok", JsonValue::Bool(ok)),
                    ("output", JsonValue::Str(out_text)),
                ])),
            ];
            if let Some(cid) = call_id {
                fr_fields.push(("id", JsonValue::Str(cid.to_string())));
            }
            responses.push(JsonValue::object([("functionResponse", JsonValue::object(fr_fields))]));
        }

        contents.push(JsonValue::object([
            ("role", JsonValue::Str("user".into())),
            ("parts", JsonValue::Array(responses)),
        ]));
    }

    Err("达到最大多步工具调用上限 (4 步)".into())
}

fn dispatch_sandbox_tool(
    root: &Path,
    name: &str,
    args: Option<&JsonValue>,
) -> Result<(String, String), String> {
    let str_arg = |k: &str| args.and_then(|a| a.get(k)).and_then(JsonValue::as_str);
    match name {
        "list_files" => tool_list_files(root, str_arg("rel_dir")),
        "read_file" => tool_read_file(root, str_arg("rel_path").unwrap_or("")),
        "write_file" => tool_write_file(root, str_arg("rel_path").unwrap_or(""), str_arg("content").unwrap_or("")),
        "edit_file" => tool_edit_file(
            root,
            str_arg("rel_path").unwrap_or(""),
            str_arg("old_text").unwrap_or(""),
            str_arg("new_text").unwrap_or(""),
        ),
        "run_sandbox_cmd" => tool_run_sandbox_cmd(root, str_arg("rel_cwd"), str_arg("command").unwrap_or("")),
        _ => Err(format!("未知工具: {name}")),
    }
}

fn build_tools_schema() -> JsonValue {
    let decl = |name: &str, desc: &str, props: Vec<(&str, &str)>, req: Vec<&str>| {
        let p_obj = JsonValue::object(props.into_iter().map(|(k, d)| {
            (k, JsonValue::object([("type", JsonValue::Str("STRING".into())), ("description", JsonValue::Str(d.into()))]))
        }));
        let mut param_fields = vec![
            ("type", JsonValue::Str("OBJECT".into())),
            ("properties", p_obj),
        ];
        if !req.is_empty() {
            param_fields.push(("required", JsonValue::Array(req.into_iter().map(|r| JsonValue::Str(r.into())).collect())));
        }
        JsonValue::object([
            ("name", JsonValue::Str(name.into())),
            ("description", JsonValue::Str(desc.into())),
            ("parameters", JsonValue::object(param_fields)),
        ])
    };
    JsonValue::Array(vec![JsonValue::object([(
        "functionDeclarations",
        JsonValue::Array(vec![
            decl("list_files", "递归列出沙箱工作区内文件", vec![("rel_dir", "相对目录路径，默认 '.'")], vec![]),
            decl("read_file", "读取沙箱内指定文件（带行号）", vec![("rel_path", "沙箱内相对文件路径")], vec!["rel_path"]),
            decl("write_file", "在沙箱内写入或新建文件", vec![("rel_path", "沙箱内相对文件路径"), ("content", "完整文件内容")], vec!["rel_path", "content"]),
            decl("edit_file", "精确替换沙箱内文件的指定代码片段", vec![("rel_path", "沙箱内相对文件路径"), ("old_text", "待替换的精确原文片段"), ("new_text", "替换后的新内容")], vec!["rel_path", "old_text", "new_text"]),
            decl("run_sandbox_cmd", "在沙箱工作目录内执行测试或构建命令", vec![("command", "要执行的命令"), ("rel_cwd", "相对工作目录，默认 '.'")], vec!["command"]),
        ]),
    )])])
}

fn run_openai_single(
    root: &Path,
    cfg: &AgentConfig,
    prompt: &str,
    attached: Option<&str>,
    emit: &dyn Fn(ToolCallLog),
) -> Result<(String, Option<CodeSnippet>), String> {
    let mut ctx_note = String::new();
    if let Some(rel) = attached {
        let preview = read_file_preview(root, rel, 50);
        emit(ToolCallLog { tool: "read_file".into(), detail: format!("@{rel}"), duration_ms: 1, ok: true, output_preview: preview.clone() });
        ctx_note = format!("\n\n[Attached `{rel}`]\n```\n{preview}\n```");
    }
    let user_msg = format!("Workspace: {}\nTask: {}{}", root.display(), prompt, ctx_note);
    let url = format!("{}/chat/completions", cfg.base_url.trim_end_matches('/'));
    let body = encode_json(&JsonValue::object([
        ("model", JsonValue::Str(cfg.model.clone())),
        ("messages", JsonValue::Array(vec![
            JsonValue::object([("role", JsonValue::Str("system".into())), ("content", JsonValue::Str("你是 Prism Coder 桌面编程助手，请简洁准确地用中文回答。".into()))]),
            JsonValue::object([("role", JsonValue::Str("user".into())), ("content", JsonValue::Str(user_msg))]),
        ])),
    ]));
    let raw = http_post_json(&url, Some(cfg.api_key.trim()), &body)?;
    let parsed = parse_json(raw.trim()).map_err(|e| format!("JSON 解析失败: {e}"))?;
    let text = parsed
        .get("choices")
        .and_then(first_el)
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(JsonValue::as_str)
        .map(str::to_string)
        .ok_or_else(|| "响应体缺少文本".to_string())?;
    Ok((text, None))
}

fn http_post_json(url: &str, bearer: Option<&str>, body_json: &str) -> Result<String, String> {
    let tmp = std::env::temp_dir().join(format!("prism_agent_req_{}.json", std::process::id()));
    fs::write(&tmp, body_json.as_bytes()).map_err(|e| format!("写临时请求失败: {e}"))?;
    let data_arg = format!("@{}", tmp.display());
    for attempt in 0..=3u64 {
        let mut cmd = Command::new("curl.exe");
        cmd.args(["-sS", "-w", "\n__HTTP_STATUS__:%{http_code}", "-X", "POST", url, "-H", "Content-Type: application/json", "-H", "Expect:"]);
        if let Some(tok) = bearer {
            cmd.args(["-H", &format!("Authorization: Bearer {tok}")]);
        }
        cmd.args(["--max-time", "60", "--data-binary", &data_arg]);
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        let out = cmd.output();
        let res = match out {
            Ok(r) => r,
            Err(e) => {
                let _ = fs::remove_file(&tmp);
                return Err(format!("启动 curl 失败: {e}"));
            }
        };
        if !res.status.success() {
            let err_txt = mask_secret(&String::from_utf8_lossy(&res.stderr));
            let _ = fs::remove_file(&tmp);
            return Err(format!("网络请求失败: {}", shorten_one_line(&err_txt, 140)));
        }
        let full = String::from_utf8_lossy(&res.stdout).to_string();
        let (body, status) = split_http_status(&full);
        if status == 429 && attempt < 3 {
            std::thread::sleep(Duration::from_secs(2 * (attempt + 1)));
            continue;
        }
        let _ = fs::remove_file(&tmp);
        if !(200..300).contains(&status) {
            let safe_err = mask_secret(&body);
            return Err(format!("HTTP {status}: {}", shorten_one_line(&safe_err, 180)));
        }
        return Ok(body);
    }
    let _ = fs::remove_file(&tmp);
    Err("HTTP 429 重试后仍限流".into())
}

fn split_http_status(raw: &str) -> (String, u16) {
    if let Some(pos) = raw.rfind("\n__HTTP_STATUS__:") {
        let body = raw[..pos].to_string();
        let code = raw[pos + "\n__HTTP_STATUS__:".len()..].trim().parse::<u16>().unwrap_or(0);
        (body, code)
    } else {
        (raw.to_string(), 0)
    }
}

fn extract_visible_text(parts: &[JsonValue]) -> String {
    let mut out = String::new();
    for p in parts {
        let is_thought = p.get("thought").and_then(JsonValue::as_bool).unwrap_or(false);
        if !is_thought {
            if let Some(t) = p.get("text").and_then(JsonValue::as_str) {
                out.push_str(t);
            }
        }
    }
    out.trim().to_string()
}

fn extract_first_code_block(text: &str) -> Option<CodeSnippet> {
    let start = text.find("```")?;
    let after_ticks = &text[start + 3..];
    let nl = after_ticks.find('\n')?;
    let lang = after_ticks[..nl].trim();
    let rest = &after_ticks[nl + 1..];
    let end = rest.find("```")?;
    let content = rest[..end].trim();
    if content.is_empty() {
        return None;
    }
    Some(CodeSnippet {
        lang: if lang.is_empty() { "text".into() } else { lang.into() },
        title: "Agent Output".into(),
        content: content.into(),
    })
}

fn first_el(v: &JsonValue) -> Option<&JsonValue> {
    if let JsonValue::Array(a) = v { a.first() } else { None }
}

fn shorten_one_line(s: &str, max_chars: usize) -> String {
    let one = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() <= max_chars {
        one
    } else {
        let cut: String = one.chars().take(max_chars).collect();
        format!("{cut}…")
    }
}
