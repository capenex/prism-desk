//! Action Tag 常量表、Widget ID 常量与默认种子对话构建器

use crate::agent_worker::{AgentConfig, ChatTurn, CodeSnippet, ToolCallLog, WorkspaceFile};
use prism_core::{UiContext, WidgetId};
use std::fs;
use std::path::PathBuf;

pub const ACT_WIN_MIN: u32 = 1;
pub const ACT_WIN_MAX: u32 = 2;
pub const ACT_WIN_CLOSE: u32 = 3;
pub const ACT_TOGGLE_POPOVER: u32 = 4;
pub const ACT_CLOSE_POPOVER: u32 = 5;
pub const ACT_POPOVER_NOOP: u32 = 6;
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

pub const ACT_PALETTE_TWILIGHT: u32 = 70;
pub const ACT_PALETTE_ICE: u32 = 71;
pub const ACT_PALETTE_SAKURA: u32 = 72;
pub const ACT_PALETTE_AMBER: u32 = 73;
pub const ACT_PALETTE_NORDIC: u32 = 74;

pub const ACT_GLASS_AIRY: u32 = 80;
pub const ACT_GLASS_BALANCED: u32 = 81;
pub const ACT_GLASS_FROSTED: u32 = 82;
pub const ACT_BLUR_DEC: u32 = 85;
pub const ACT_BLUR_INC: u32 = 86;
pub const ACT_BLUR_PRESET_BASE: u32 = 100;
pub const ACT_BLUR_PRESET_MAX: u32 = 150;

pub const ACT_FILE_ROW_BASE: u32 = 10_000;
pub const ACT_COPY_CODE_BASE: u32 = 20_000;
pub const ACT_SELECT_TURN_BASE: u32 = 30_000;

pub const ID_FILTER_INPUT: &str = "agent_file_filter";
pub const ID_COMPOSER_INPUT: &str = "agent_composer_input";
pub const ID_CFG_BASE_URL: &str = "cfg_base_url";
pub const ID_CFG_MODEL: &str = "cfg_model";
pub const ID_CFG_API_KEY: &str = "cfg_api_key";
pub const ID_FILE_VLIST: &str = "agent_file_vlist";
pub const ID_CHAT_VLIST: &str = "agent_chat_vlist";
pub const ID_SETTINGS_BACKDROP: &str = "settings_backdrop";
pub const ID_TOAST_BASE: &str = "agent_toast_base";

pub(crate) fn input_val(ctx: &UiContext, label: &str, fallback: &str) -> String {
    ctx.text_inputs
        .get(&WidgetId::from_label(label))
        .map(|s| s.text.trim().to_string())
        .unwrap_or_else(|| fallback.into())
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
