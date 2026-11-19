//! Action Tag 常量表、Widget ID 常量与默认种子对话构建器

use crate::agent_worker::{
    build_rich_report_html, AgentConfig, ApiProvider, ChatTurn, CodeSnippet, ToolCallLog,
    WorkspaceFile,
};
use prism_core::{UiContext, WidgetId};
use prism_kit::recipes::AppearanceActions;
use prism_webview_bridge::{open_detached_rich_window, EphemeralWindowReaper, RichContentSource};
use std::fs;
use std::path::{Path, PathBuf};

pub const ACT_WIN_MIN: u32 = 1;
pub const ACT_WIN_MAX: u32 = 2;
pub const ACT_WIN_CLOSE: u32 = 3;
pub const ACT_TOGGLE_POPOVER: u32 = 4;
pub const ACT_TOGGLE_RIGHT_PANEL: u32 = 7;
pub const ACT_OPEN_SETTINGS: u32 = 8;
pub const ACT_OPEN_RICH_REPORT: u32 = 9;

pub const ACT_PRESET_SCAN: u32 = 20;
pub const ACT_PRESET_CHECK: u32 = 21;
pub const ACT_PRESET_PE: u32 = 22;
pub const ACT_REFRESH_FILES: u32 = 24;

pub const ACT_SEND_PROMPT: u32 = 30;
pub const ACT_CLEAR_ATTACHED: u32 = 31;
pub const ACT_CLEAR_CHAT: u32 = 34;

pub const ACT_RIGHT_TAB_PREVIEW: u32 = 40;
pub const ACT_RIGHT_TAB_STEPS: u32 = 41;
pub const ACT_ATTACH_SELECTED: u32 = 42;
pub const ACT_COPY_PREVIEW: u32 = 43;

pub const ACT_SETTINGS_CLOSE: u32 = 50;
pub const ACT_SETTINGS_BACKDROP: u32 = 51;
pub const ACT_SETTINGS_SAVE: u32 = 52;
pub const ACT_SETTINGS_CLEAR_KEY: u32 = 53;
pub const ACT_SETTINGS_PROVIDER_CYCLE: u32 = 54;
pub const ACT_DISMISS_TOAST: u32 = 60;

/// 外观弹出浮窗统一 Action Tag 映射（连续预留 `70..166`，与 `ACT_FILE_ROW_BASE` 零冲突）
pub const APPEARANCE_ACTIONS: AppearanceActions = AppearanceActions::from_base(70);

pub const ACT_FILE_ROW_BASE: u32 = 10_000;
pub const ACT_COPY_CODE_BASE: u32 = 20_000;
pub const ACT_SELECT_TURN_BASE: u32 = 30_000;
pub const DRAG_LEFT_SPLITTER: u32 = 40_001;
pub const DRAG_RIGHT_SPLITTER: u32 = 40_002;

pub const ID_FILTER_INPUT: &str = "agent_file_filter";
pub const ID_COMPOSER_INPUT: &str = "agent_composer_input";
pub const ID_CFG_BASE_URL: &str = "cfg_base_url";
pub const ID_CFG_MODEL: &str = "cfg_model";
pub const ID_CFG_API_KEY: &str = "cfg_api_key";
pub const ID_FILE_VLIST: &str = "agent_file_vlist";
pub const ID_CHAT_VLIST: &str = "agent_chat_vlist";
pub const ID_SETTINGS_BACKDROP: &str = "settings_backdrop";
pub const ID_TOAST_BASE: &str = "agent_toast_base";
pub const ID_LEFT_SPLITTER: &str = "agent_left_splitter";
pub const ID_RIGHT_SPLITTER: &str = "agent_right_splitter";

pub(crate) fn input_val(ctx: &UiContext, label: &str, fallback: &str) -> String {
    ctx.text_inputs
        .get(&WidgetId::from_label(label))
        .map(|s| s.text.trim().to_string())
        .unwrap_or_else(|| fallback.into())
}

pub(crate) fn build_saved_config(
    ctx: &UiContext,
    current: &AgentConfig,
    provider: ApiProvider,
) -> AgentConfig {
    let base_url = input_val(ctx, ID_CFG_BASE_URL, &current.base_url);
    let model = input_val(ctx, ID_CFG_MODEL, &current.model);
    let entered_key = input_val(ctx, ID_CFG_API_KEY, "");
    let api_key = if entered_key.is_empty() { current.api_key.clone() } else { entered_key };
    AgentConfig {
        provider,
        base_url: if base_url.is_empty() {
            "https://generativelanguage.googleapis.com/v1beta".into()
        } else {
            base_url
        },
        model: if model.is_empty() { "gemini-4-neon".into() } else { model },
        api_key,
    }
}

pub(crate) fn open_session_report(
    workspace_root: &Path,
    turns: &[ChatTurn],
    selected: Option<(&str, &str)>,
    theme_slug: &str,
    reaper: &mut EphemeralWindowReaper,
) -> Result<u64, String> {
    let html = build_rich_report_html(workspace_root, turns, selected);
    let win = open_detached_rich_window(
        "Prism Coder · 会话精读与 Diff 报告",
        RichContentSource::InlineHtml(&html),
        theme_slug,
    )
    .map_err(|e| e.to_string())?;
    let id = win.id;
    reaper.track(win);
    Ok(id)
}

pub(crate) fn resolve_workspace_root(workspace_override: Option<PathBuf>) -> PathBuf {
    if let Some(dir) = workspace_override.filter(|d| d.is_dir()) {
        return fs::canonicalize(&dir).unwrap_or(dir);
    }
    if let Ok(cwd) = std::env::current_dir() {
        if cwd.join("Cargo.toml").is_file() && cwd.join("crates").is_dir() {
            return cwd;
        }
    }
    let fb = PathBuf::from(r"E:\antigravity\prism-desk");
    if fb.join("Cargo.toml").is_file() {
        return fb;
    }
    std::env::current_dir().unwrap_or(fb)
}

pub(crate) fn build_seed_turns(ws_name: &str, files: &[WorkspaceFile], config: &AgentConfig) -> Vec<ChatTurn> {
    let mode = config.effective_mode_label();
    let r1_file = files
        .iter()
        .find(|f| f.rel_path == "Cargo.toml")
        .or_else(|| files.first())
        .map(|f| f.rel_path.clone());
    let r1 = ChatTurn {
        id: 1,
        prompt: format!("初始化工作区 `{ws_name}` 索引，检查纯 GPU 渲染管线与兼容导入表状态。"),
        attached_file: r1_file,
        tools: vec![ToolCallLog {
            tool: "list_files".into(),
            detail: format!("{} files · Canonical Path Jail", files.len()),
            duration_ms: 2,
            ok: true,
            output_preview: String::new(),
        }],
        reply: format!(
            "工作区 `{ws_name}` 已锁定在 **Canonical Path Jail** 沙箱内。当前已启用 *DirectWrite* 段内富文本混排与双程高斯模糊缓存，导入表已清零 `d3dcompiler_47.dll` 与静态 HiDPI 符号。"
        ),
        code: None,
        duration_ms: 11,
        est_tokens: 142,
        mode_label: mode.clone(),
    };
    let r2_file = files
        .iter()
        .find(|f| f.rel_path.ends_with("algo.py"))
        .map(|f| f.rel_path.clone())
        .or_else(|| Some("algo.py".into()));
    let fix_snippet = "def binary_search(nums: list[int], target: int) -> int:\n    left, right = 0, len(nums) - 1\n    while left <= right:  # 修复右边界与单元素数组遗漏\n        mid = (left + right) // 2\n        if nums[mid] == target: return mid\n        left, right = (mid + 1, right) if nums[mid] < target else (left, mid - 1)\n    return -1";
    let r2 = ChatTurn {
        id: 2,
        prompt: "定位二分查找边界缺陷，修复后跑一遍单测。".into(),
        attached_file: r2_file,
        tools: vec![
            ToolCallLog { tool: "read_file".into(), detail: "algo.py".into(), duration_ms: 1, ok: true, output_preview: String::new() },
            ToolCallLog { tool: "pytest".into(), detail: "4/4 PASS".into(), duration_ms: 28, ok: true, output_preview: String::new() },
        ],
        reply: "已定位第 5 行 `while left < right` 在**右边界与单元素数组**提前退出，修正为 `while left <= right`，4 组断言全部通过：".into(),
        code: Some(CodeSnippet {
            lang: "python".into(),
            title: "algo.py · binary_search".into(),
            content: fix_snippet.into(),
        }),
        duration_ms: 34,
        est_tokens: 268,
        mode_label: mode,
    };
    vec![r1, r2]
}
