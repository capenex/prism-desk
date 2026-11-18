//! Frozen Stage 3 contracts shared across Track A (doc), Track B (bridge), and Track C (ui).
#![allow(dead_code)]

use prism_core::{ThemeId, ThemePalette};
use prism_kit::ToastQueue;
use std::path::PathBuf;

// Action IDs: Chrome & Panels (100..199)
pub const ACT_WIN_MINIMIZE: u32 = 100;
pub const ACT_WIN_MAXIMIZE: u32 = 101;
pub const ACT_WIN_CLOSE: u32 = 102;
pub const ACT_CYCLE_THEME: u32 = 103;
pub const ACT_TOGGLE_THEME_GALLERY: u32 = 104;
pub const ACT_TOGGLE_SIDEBAR: u32 = 105;
pub const ACT_TOGGLE_TOC: u32 = 106;
pub const ACT_TOGGLE_VIEW_MODE: u32 = 107;
pub const ACT_SELECT_THEME_BASE: u32 = 110; // 110..=113
// Tabs & Samples (200..299)
pub const ACT_NEW_TAB: u32 = 200;
pub const ACT_SAVE_TAB: u32 = 201;
pub const ACT_OPEN_SAMPLE_BASE: u32 = 210; // 210..=219
pub const ACT_SELECT_TAB_BASE: u32 = 220; // 220..=259
pub const ACT_CLOSE_TAB_BASE: u32 = 260; // 260..=299
// Sidebar Tree (300..399), TOC (400..499), Overlays & Rich Window (500..599), Reader Blocks (600..)
pub const ACT_TREE_ITEM_BASE: u32 = 300;
pub const ACT_TOC_ITEM_BASE: u32 = 400;
pub const ACT_OPEN_RICH_PREVIEW: u32 = 500;
pub const ACT_SYNC_RICH_THEME: u32 = 501;
pub const ACT_REAP_RICH_WINDOWS: u32 = 502;
pub const ACT_OPEN_SEARCH: u32 = 503;
pub const ACT_CLOSE_SEARCH: u32 = 504;
pub const ACT_SEARCH_NEXT: u32 = 505;
pub const ACT_SEARCH_PREV: u32 = 506;
pub const ACT_SEARCH_TOGGLE_CASE: u32 = 507;
pub const ACT_DISMISS_OVERLAYS: u32 = 508;
pub const ACT_TOGGLE_QUICK_EDIT: u32 = 509;
pub const ACT_APPLY_LINE_EDIT: u32 = 510;
pub const ACT_BLOCK_ITEM_BASE: u32 = 600;

pub const WIDGET_SEARCH_INPUT: &str = "lumina_search_input";
pub const WIDGET_LINE_EDIT_INPUT: &str = "lumina_line_edit_input";
pub const WIDGET_READER_LIST: &str = "lumina_reader_vlist";
pub const WIDGET_SIDEBAR_LIST: &str = "lumina_sidebar_vlist";
pub const WIDGET_TOC_LIST: &str = "lumina_toc_vlist";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LuminaThemeId {
    InkNight,
    NordicFrost,
    KyotoEditorial,
    LatexAcademic,
}

impl LuminaThemeId {
    pub const ALL: [Self; 4] = [Self::InkNight, Self::NordicFrost, Self::KyotoEditorial, Self::LatexAcademic];
    pub const fn slug(self) -> &'static str {
        match self {
            Self::InkNight => "ink-night",
            Self::NordicFrost => "nordic-frost",
            Self::KyotoEditorial => "kyoto-editorial",
            Self::LatexAcademic => "latex-academic",
        }
    }
    pub const fn display_name_zh(self) -> &'static str {
        match self {
            Self::InkNight => "墨夜纯读",
            Self::NordicFrost => "北欧冷雾",
            Self::KyotoEditorial => "京都手帐",
            Self::LatexAcademic => "学术论文",
        }
    }
    pub const fn is_dark(self) -> bool { matches!(self, Self::InkNight) }
    pub const fn next(self) -> Self { Self::from_index(self as usize + 1) }
    pub const fn from_index(idx: usize) -> Self {
        match idx % 4 { 0 => Self::InkNight, 1 => Self::NordicFrost, 2 => Self::KyotoEditorial, _ => Self::LatexAcademic }
    }
    pub const fn to_core_theme_id(self) -> ThemeId {
        if self.is_dark() { ThemeId::InkNight } else { ThemeId::NordicFrost }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocViewMode { Reading, Split, Source }

impl DocViewMode {
    pub const fn label(self) -> &'static str {
        match self { Self::Reading => "阅读", Self::Split => "分栏", Self::Source => "源码" }
    }
    pub const fn next(self) -> Self {
        match self { Self::Reading => Self::Split, Self::Split => Self::Source, Self::Source => Self::Reading }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind { Markdown, PlainText, Json, Rust, TypeScript, JavaScript, Python, Html, Css, Yaml, Sql, Xml, Toml }

impl FileKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Markdown => "Markdown", Self::PlainText => "Plain Text", Self::Json => "JSON",
            Self::Rust => "Rust", Self::TypeScript => "TypeScript", Self::JavaScript => "JavaScript",
            Self::Python => "Python", Self::Html => "HTML", Self::Css => "CSS",
            Self::Yaml => "YAML", Self::Sql => "SQL", Self::Xml => "XML", Self::Toml => "TOML",
        }
    }
    pub const fn is_markdown(self) -> bool { matches!(self, Self::Markdown) }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MdBlockKind {
    Heading { level: u8, anchor: String },
    Paragraph,
    CodeFence { lang: String },
    Blockquote,
    Callout { kind: String },
    ListItem { checked: Option<bool> },
    MathBlock,
    TableRow,
    ThematicBreak,
    BlankLine,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MdBlock {
    pub id: usize,
    pub line_number: usize,
    pub kind: MdBlockKind,
    pub raw_text: String,
    pub display_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TocItem {
    pub block_idx: usize,
    pub line_number: usize,
    pub level: u8,
    pub title: String,
    pub anchor: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub depth: u16,
    pub expanded: bool,
    pub file_kind: FileKind,
}

#[derive(Debug, Clone)]
pub struct DocTab {
    pub id: u64,
    pub title: String,
    pub path: Option<PathBuf>,
    pub sample_id: Option<String>,
    pub file_kind: FileKind,
    pub content: String,
    pub saved_content: String,
    pub encoding: String,
    pub line_ending: String,
    pub view_mode: DocViewMode,
    pub is_dirty: bool,
    pub blocks: Vec<MdBlock>,
    pub toc: Vec<TocItem>,
    pub active_line: usize,
    pub active_col: usize,
}

#[derive(Debug, Clone, Default)]
pub struct SearchOverlayState {
    pub open: bool,
    pub query: String,
    pub case_sensitive: bool,
    pub match_lines: Vec<usize>,
    pub current_match: usize,
}

#[derive(Debug, Clone)]
pub struct RichSessionSnapshot {
    pub active_window_count: usize,
    pub reaper_badge: String,
    pub last_sync_theme: String,
    pub last_anchor: Option<String>,
    pub webview_available: bool,
}

impl Default for RichSessionSnapshot {
    fn default() -> Self {
        Self { active_window_count: 0, reaper_badge: "Pure GPU (0 WV2)".into(), last_sync_theme: "ink-night".into(), last_anchor: None, webview_available: false }
    }
}

pub struct LuminaState {
    pub theme_id: LuminaThemeId,
    pub palette: ThemePalette,
    pub tabs: Vec<DocTab>,
    pub active_tab_idx: usize,
    pub sidebar_open: bool,
    pub toc_open: bool,
    pub quick_edit_open: bool,
    pub theme_gallery_open: bool,
    pub window_maximized: bool,
    pub workspace_root: Option<PathBuf>,
    pub workspace_entries: Vec<WorkspaceEntry>,
    pub search: SearchOverlayState,
    pub rich_session: RichSessionSnapshot,
    pub status_message: String,
    pub last_drop_hint: Option<String>,
    pub toasts: ToastQueue,
}

impl LuminaState {
    pub fn active_tab(&self) -> Option<&DocTab> { self.tabs.get(self.active_tab_idx) }
    pub fn active_tab_mut(&mut self) -> Option<&mut DocTab> { self.tabs.get_mut(self.active_tab_idx) }
}
