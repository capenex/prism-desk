//! Track B leaf: Exact token presets & ThemePalette mapping for Lumina MD's 4 classic themes.
//!
//! Mirrors original Lumina MD (`ink-night`, `nordic-frost`, `kyoto-editorial`, `latex-academic`)
//! while enforcing `ui-aesthetic-baseline` typography (line-height 1.75, `Atkinson Hyperlegible`
//! + `Noto Sans SC`, crisp code borders, zero blur, zero neon glow).

use crate::contract::LuminaThemeId;
use prism_core::{ThemeId, ThemePalette};
use prism_math::Color;

pub const FONT_SANS_STACK: &str = "\"Atkinson Hyperlegible Next\", \"Atkinson Hyperlegible\", \"Noto Sans SC\", \"HarmonyOS Sans SC\", \"MiSans\", \"PingFang SC\", system-ui, -apple-system, sans-serif";
pub const FONT_SERIF_STACK: &str = "\"Atkinson Hyperlegible Next\", \"Atkinson Hyperlegible\", \"Noto Serif SC\", \"Source Han Serif SC\", \"LXGW WenKai\", \"Literata\", Georgia, serif";
pub const FONT_EDITORIAL_HEADING: &str = "\"Shippori Mincho\", \"Noto Serif SC\", \"Source Han Serif SC\", \"LXGW WenKai\", \"Literata\", Georgia, serif";
pub const FONT_MONO_STACK: &str = "\"Atkinson Hyperlegible Mono\", \"JetBrains Mono\", \"Cascadia Mono\", \"Cascadia Code\", Consolas, monospace";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalloutTokens {
    pub note: &'static str,
    pub tip: &'static str,
    pub important: &'static str,
    pub warning: &'static str,
    pub caution: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyntaxTokens {
    pub fg: &'static str,
    pub comment: &'static str,
    pub keyword: &'static str,
    pub string: &'static str,
    pub number: &'static str,
    pub func: &'static str,
    pub r#type: &'static str,
    pub attr: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LuminaThemeSpec {
    pub id: LuminaThemeId,
    pub slug: &'static str,
    pub name_zh: &'static str,
    pub tagline: &'static str,
    pub core_theme_id: ThemeId,
    pub is_dark: bool,
    pub font_heading: &'static str,
    pub font_body: &'static str,
    pub font_mono: &'static str,
    pub line_height: &'static str,
    pub radii: (&'static str, &'static str, &'static str),
    pub bg_canvas: &'static str,
    pub bg_surface: &'static str,
    pub bg_elevated: &'static str,
    pub bg_subtle: &'static str,
    pub bg_blockquote: &'static str,
    pub bg_code: &'static str,
    pub bg_code_header: &'static str,
    pub bg_inline_code: &'static str,
    pub bg_inline_code_hex: &'static str,
    pub bg_table_head: &'static str,
    pub bg_table_stripe: &'static str,
    pub bg_hover_css: &'static str,
    pub bg_hover_hex: &'static str,
    pub bg_pressed_hex: &'static str,
    pub text_primary: &'static str,
    pub text_secondary: &'static str,
    pub text_muted: &'static str,
    pub text_disabled: &'static str,
    pub text_inline_code: &'static str,
    pub border_subtle: &'static str,
    pub border_default: &'static str,
    pub border_strong: &'static str,
    pub accent: &'static str,
    pub accent_hover: &'static str,
    pub accent_pressed: &'static str,
    pub accent_subtle_hex: &'static str,
    pub accent_muted_hex: &'static str,
    pub accent_soft_css: &'static str,
    pub accent_contrast: &'static str,
    pub doc_card_shadow: &'static str,
    pub shadow_rgba: (f32, f32, f32, f32),
    pub callouts: CalloutTokens,
    pub syntax: SyntaxTokens,
}

pub const THEME_SPECS: [LuminaThemeSpec; 4] = [
    LuminaThemeSpec {
        id: LuminaThemeId::InkNight,
        slug: "ink-night",
        name_zh: "墨夜纯读",
        tagline: "纯色墨夜 #16181D · 零毛玻璃零发光 · 雾蓝 #7AA2F7",
        core_theme_id: ThemeId::InkNight,
        is_dark: true,
        font_heading: FONT_SANS_STACK,
        font_body: FONT_SANS_STACK,
        font_mono: FONT_MONO_STACK,
        line_height: "1.75",
        radii: ("6px", "10px", "12px"),
        bg_canvas: "#16181D", bg_surface: "#1B1E25", bg_elevated: "#20242D", bg_subtle: "#181B22",
        bg_blockquote: "#181B22", bg_code: "#13151A", bg_code_header: "#191C23",
        bg_inline_code: "rgba(216, 220, 227, 0.08)", bg_inline_code_hex: "#222630",
        bg_table_head: "#20242D", bg_table_stripe: "rgba(216, 220, 227, 0.024)",
        bg_hover_css: "rgba(216, 220, 227, 0.06)", bg_hover_hex: "#242934", bg_pressed_hex: "#2B313E",
        text_primary: "#D8DCE3", text_secondary: "#A8B1BE", text_muted: "#727B8A",
        text_disabled: "#525967", text_inline_code: "#C8D0DC",
        border_subtle: "#262A34", border_default: "#2C313D", border_strong: "#323744",
        accent: "#7AA2F7", accent_hover: "#8FB2FA", accent_pressed: "#638CE3",
        accent_subtle_hex: "#1E2638", accent_muted_hex: "#32456B",
        accent_soft_css: "rgba(122, 162, 247, 0.13)", accent_contrast: "#111318",
        doc_card_shadow: "none", shadow_rgba: (0.0, 0.0, 0.0, 0.0),
        callouts: CalloutTokens { note: "#7AA2F7", tip: "#6EC2A3", important: "#9D89D6", warning: "#D8AE6C", caution: "#D97780" },
        syntax: SyntaxTokens { fg: "#D0D6E0", comment: "#667082", keyword: "#9BA8E8", string: "#8CC4A2", number: "#D6B07A", func: "#7AA2F7", r#type: "#B296D6", attr: "#8FB5E6" },
    },
    LuminaThemeSpec {
        id: LuminaThemeId::NordicFrost,
        slug: "nordic-frost",
        name_zh: "北欧冷雾",
        tagline: "冷调雾白 #F1F5F9 · 冰川蓝 #0284C7 结构标线",
        core_theme_id: ThemeId::NordicFrost,
        is_dark: false,
        font_heading: FONT_SANS_STACK,
        font_body: FONT_SANS_STACK,
        font_mono: FONT_MONO_STACK,
        line_height: "1.75",
        radii: ("6px", "10px", "12px"),
        bg_canvas: "#F1F5F9", bg_surface: "#FFFFFF", bg_elevated: "#F8FAFC", bg_subtle: "#F8FAFC",
        bg_blockquote: "#F0F9FF", bg_code: "#F8FAFC", bg_code_header: "#EFF6FF",
        bg_inline_code: "rgba(15, 23, 42, 0.06)", bg_inline_code_hex: "#F1F5F9",
        bg_table_head: "#F1F5F9", bg_table_stripe: "#F8FAFC",
        bg_hover_css: "rgba(2, 132, 199, 0.07)", bg_hover_hex: "#E2E8F0", bg_pressed_hex: "#CBD5E1",
        text_primary: "#0F172A", text_secondary: "#334155", text_muted: "#64748B",
        text_disabled: "#94A3B8", text_inline_code: "#1E293B",
        border_subtle: "#E2E8F0", border_default: "#CBD5E1", border_strong: "#94A3B8",
        accent: "#0284C7", accent_hover: "#0369A1", accent_pressed: "#075985",
        accent_subtle_hex: "#E0F2FE", accent_muted_hex: "#BAE6FD",
        accent_soft_css: "rgba(2, 132, 199, 0.11)", accent_contrast: "#FFFFFF",
        doc_card_shadow: "0 4px 20px -4px rgba(15, 23, 42, 0.06)", shadow_rgba: (0.059, 0.090, 0.165, 0.06),
        callouts: CalloutTokens { note: "#0284C7", tip: "#059669", important: "#7C3AED", warning: "#D97706", caution: "#DC2626" },
        syntax: SyntaxTokens { fg: "#1E293B", comment: "#64748B", keyword: "#0369A1", string: "#047857", number: "#B45309", func: "#2563EB", r#type: "#7C3AED", attr: "#0284C7" },
    },
    LuminaThemeSpec {
        id: LuminaThemeId::KyotoEditorial,
        slug: "kyoto-editorial",
        name_zh: "京都手帐",
        tagline: "温润和纸 #FAF7F2 · 朱红印章 #D93829 + 绀青墨",
        core_theme_id: ThemeId::NordicFrost,
        is_dark: false,
        font_heading: FONT_EDITORIAL_HEADING,
        font_body: FONT_SANS_STACK,
        font_mono: FONT_MONO_STACK,
        line_height: "1.80",
        radii: ("3px", "4px", "6px"),
        bg_canvas: "#FAF7F2", bg_surface: "#FFFDF9", bg_elevated: "#F4EFE6", bg_subtle: "#F5F0E7",
        bg_blockquote: "rgba(244, 239, 230, 0.72)", bg_code: "#F4EFE6", bg_code_header: "#ECE5D8",
        bg_inline_code: "rgba(36, 52, 71, 0.065)", bg_inline_code_hex: "#F4EFE6",
        bg_table_head: "rgba(36, 52, 71, 0.055)", bg_table_stripe: "rgba(36, 52, 71, 0.022)",
        bg_hover_css: "rgba(36, 52, 71, 0.06)", bg_hover_hex: "#ECE5D8", bg_pressed_hex: "#E5DDD0",
        text_primary: "#243447", text_secondary: "#3B4959", text_muted: "#7A746C",
        text_disabled: "#ACA59B", text_inline_code: "#243447",
        border_subtle: "#E5DDD0", border_default: "#D7CCB9", border_strong: "#C9BFAE",
        accent: "#D93829", accent_hover: "#B92B1E", accent_pressed: "#991B1B",
        accent_subtle_hex: "#FBEAE8", accent_muted_hex: "#F4C7C3",
        accent_soft_css: "rgba(217, 56, 41, 0.09)", accent_contrast: "#FAF7F2",
        doc_card_shadow: "0 12px 36px -16px rgba(36, 52, 71, 0.08)", shadow_rgba: (0.141, 0.204, 0.278, 0.065),
        callouts: CalloutTokens { note: "#243447", tip: "#4A6B53", important: "#D93829", warning: "#B7791F", caution: "#C53030" },
        syntax: SyntaxTokens { fg: "#243447", comment: "#8A8277", keyword: "#D93829", string: "#4A6B53", number: "#A66321", func: "#2B5B84", r#type: "#7B4B6A", attr: "#5D6D7E" },
    },
    LuminaThemeSpec {
        id: LuminaThemeId::LatexAcademic,
        slug: "latex-academic",
        name_zh: "学术论文",
        tagline: "纯白纸面 #FFFFFF · 铅字黑 #111827 · 牛津蓝",
        core_theme_id: ThemeId::NordicFrost,
        is_dark: false,
        font_heading: FONT_SERIF_STACK,
        font_body: FONT_SERIF_STACK,
        font_mono: FONT_MONO_STACK,
        line_height: "1.78",
        radii: ("2px", "3px", "4px"),
        bg_canvas: "#FFFFFF", bg_surface: "#FFFFFF", bg_elevated: "#F8FAFC", bg_subtle: "#F9FAFB",
        bg_blockquote: "#F8FAFC", bg_code: "#F8FAFC", bg_code_header: "#F1F5F9",
        bg_inline_code: "rgba(17, 24, 39, 0.055)", bg_inline_code_hex: "#F1F5F9",
        bg_table_head: "transparent", bg_table_stripe: "transparent",
        bg_hover_css: "rgba(17, 24, 39, 0.045)", bg_hover_hex: "#F1F5F9", bg_pressed_hex: "#E5E7EB",
        text_primary: "#111827", text_secondary: "#1F2937", text_muted: "#6B7280",
        text_disabled: "#9CA3AF", text_inline_code: "#1F2937",
        border_subtle: "#E5E7EB", border_default: "#D1D5DB", border_strong: "#9CA3AF",
        accent: "#1D4ED8", accent_hover: "#1E40AF", accent_pressed: "#1E3A8A",
        accent_subtle_hex: "#EFF6FF", accent_muted_hex: "#BFDBFE",
        accent_soft_css: "rgba(29, 78, 216, 0.09)", accent_contrast: "#FFFFFF",
        doc_card_shadow: "0 1px 4px rgba(17, 24, 39, 0.04)", shadow_rgba: (0.067, 0.094, 0.153, 0.04),
        callouts: CalloutTokens { note: "#1D4ED8", tip: "#047857", important: "#4338CA", warning: "#B45309", caution: "#B91C1C" },
        syntax: SyntaxTokens { fg: "#1F2937", comment: "#6B7280", keyword: "#1D4ED8", string: "#047857", number: "#B45309", func: "#1E40AF", r#type: "#4338CA", attr: "#374151" },
    },
];

fn hex(code: &str) -> Color {
    Color::from_hex(code).unwrap_or(Color::BLACK)
}

pub const fn theme_spec(id: LuminaThemeId) -> &'static LuminaThemeSpec {
    match id {
        LuminaThemeId::InkNight => &THEME_SPECS[0],
        LuminaThemeId::NordicFrost => &THEME_SPECS[1],
        LuminaThemeId::KyotoEditorial => &THEME_SPECS[2],
        LuminaThemeId::LatexAcademic => &THEME_SPECS[3],
    }
}

#[allow(dead_code)]
pub const fn all_theme_specs() -> &'static [LuminaThemeSpec; 4] {
    &THEME_SPECS
}

pub fn theme_from_slug(slug: &str) -> Option<LuminaThemeId> {
    let normalized = slug.trim();
    THEME_SPECS
        .iter()
        .find(|s| s.slug.eq_ignore_ascii_case(normalized))
        .map(|s| s.id)
}

#[allow(dead_code)]
pub const fn core_theme_for(id: LuminaThemeId) -> ThemeId {
    theme_spec(id).core_theme_id
}

pub const fn theme_tagline(id: LuminaThemeId) -> &'static str {
    theme_spec(id).tagline
}

pub fn palette_for_theme(id: LuminaThemeId) -> ThemePalette {
    let s = theme_spec(id);
    let (sr, sg, sb, sa) = s.shadow_rgba;
    ThemePalette {
        bg_canvas: hex(s.bg_canvas),
        bg_card: hex(s.bg_surface),
        bg_elevated: hex(s.bg_elevated),
        bg_subtle: hex(s.bg_subtle),
        bg_hover: hex(s.bg_hover_hex),
        bg_pressed: hex(s.bg_pressed_hex),
        bg_code_inline: hex(s.bg_inline_code_hex),
        bg_code_block: hex(s.bg_code),
        accent_primary: hex(s.accent),
        accent_hover: hex(s.accent_hover),
        accent_pressed: hex(s.accent_pressed),
        accent_subtle: hex(s.accent_subtle_hex),
        accent_muted: hex(s.accent_muted_hex),
        accent_on_primary: hex(s.accent_contrast),
        border_subtle: hex(s.border_subtle),
        border_default: hex(s.border_default),
        border_strong: hex(s.border_strong),
        border_focus: hex(s.accent),
        text_primary: hex(s.text_primary),
        text_secondary: hex(s.text_secondary),
        text_muted: hex(s.text_muted),
        text_disabled: hex(s.text_disabled),
        text_inverse: hex(s.accent_contrast),
        status_success: hex(s.callouts.tip),
        status_warning: hex(s.callouts.warning),
        status_danger: hex(s.callouts.caution),
        shadow_card: Color::rgba(sr, sg, sb, sa),
    }
}

/// Generates CSS custom property declarations for all 4 classic themes plus editorial overrides.
pub fn build_all_themes_css() -> String {
    let mut css = String::with_capacity(4200);
    for s in &THEME_SPECS {
        let scheme = if s.is_dark { "dark" } else { "light" };
        let (rsm, rmd, rlg) = s.radii;
        css.push_str(&format!(
            ":root[data-theme=\"{slug}\"]{{color-scheme:{scheme};\
--font-heading:{fh};--font-body:{fb};--font-mono:{fm};--doc-line-height:{lh};\
--radius-sm:{rsm};--radius-md:{rmd};--radius-lg:{rlg};\
--bg-canvas:{bgc};--bg-surface:{bgs};--bg-elevated:{bge};--bg-subtle:{bgsub};\
--bg-blockquote:{bgq};--bg-code:{bgcode};--bg-code-header:{bgch};--bg-inline-code:{bgic};\
--bg-table-head:{bgth};--bg-table-stripe:{bgts};--bg-hover:{bgh};\
--text-primary:{tp};--text-secondary:{ts};--text-muted:{tm};--text-inline-code:{tic};\
--border-subtle:{bsub};--border-strong:{bstr};\
--accent:{acc};--accent-soft:{accs};--accent-contrast:{accc};\
--doc-card-shadow:{shd};--chrome-blur:0px;\
--callout-note:{cn};--callout-tip:{ct};--callout-important:{ci};--callout-warning:{cw};--callout-caution:{cc};\
--hljs-fg:{hfg};--hljs-comment:{hcm};--hljs-keyword:{hkw};--hljs-string:{hst};\
--hljs-number:{hnm};--hljs-func:{hfn};--hljs-type:{htp};--hljs-attr:{hat};}}\n",
            slug = s.slug, fh = s.font_heading, fb = s.font_body, fm = s.font_mono, lh = s.line_height,
            bgc = s.bg_canvas, bgs = s.bg_surface, bge = s.bg_elevated, bgsub = s.bg_subtle,
            bgq = s.bg_blockquote, bgcode = s.bg_code, bgch = s.bg_code_header, bgic = s.bg_inline_code,
            bgth = s.bg_table_head, bgts = s.bg_table_stripe, bgh = s.bg_hover_css,
            tp = s.text_primary, ts = s.text_secondary, tm = s.text_muted, tic = s.text_inline_code,
            bsub = s.border_subtle, bstr = s.border_strong,
            acc = s.accent, accs = s.accent_soft_css, accc = s.accent_contrast, shd = s.doc_card_shadow,
            cn = s.callouts.note, ct = s.callouts.tip, ci = s.callouts.important, cw = s.callouts.warning, cc = s.callouts.caution,
            hfg = s.syntax.fg, hcm = s.syntax.comment, hkw = s.syntax.keyword, hst = s.syntax.string,
            hnm = s.syntax.number, hfn = s.syntax.func, htp = s.syntax.r#type, hat = s.syntax.attr,
        ));
    }
    css.push_str(
        ":root[data-theme=\"kyoto-editorial\"] .markdown-body h1{border-bottom:1px dashed #C9BFAE;}\
:root[data-theme=\"kyoto-editorial\"] .markdown-body h1::after{content:\"\";display:block;width:28px;height:3px;margin-top:0.48em;border-radius:1px;background:#D93829;}\
:root[data-theme=\"kyoto-editorial\"] .markdown-body h2{position:relative;padding-left:0.72em;border-bottom:1px dashed #D8CFC0;}\
:root[data-theme=\"kyoto-editorial\"] .markdown-body h2::before{content:\"\";position:absolute;left:0;top:0.18em;bottom:0.38em;width:4px;border-radius:1.5px;background:#D93829;}\
:root[data-theme=\"latex-academic\"] .markdown-body{counter-reset:latex-sec latex-subsec;}\
:root[data-theme=\"latex-academic\"] .markdown-body h2:not([data-numbered=\"true\"]){counter-increment:latex-sec;counter-reset:latex-subsec;}\
:root[data-theme=\"latex-academic\"] .markdown-body h2:not([data-numbered=\"true\"])::before{content:counter(latex-sec) \". \";color:var(--accent);font-weight:700;}\
:root[data-theme=\"latex-academic\"] .table-wrap{border:none;border-top:2px solid #111827;border-bottom:2px solid #111827;border-radius:0;}\
:root[data-theme=\"latex-academic\"] .markdown-body th{border:none;border-bottom:1px solid #111827;}\
:root[data-theme=\"latex-academic\"] .markdown-body td{border:none;}\n",
    );
    css.push_str(BASE_RICH_LAYOUT_CSS);
    css
}

const BASE_RICH_LAYOUT_CSS: &str = "\
*{box-sizing:border-box;}html{scroll-behavior:smooth;}\
body{margin:0;background:var(--bg-canvas);color:var(--text-primary);font:17.5px/var(--doc-line-height,1.75) var(--font-body);letter-spacing:0.025em;line-break:strict;-webkit-font-smoothing:antialiased;}\
.reader-bar{position:sticky;top:0;z-index:10;height:46px;display:flex;align-items:center;justify-content:space-between;padding:0 24px;background:var(--bg-canvas);border-bottom:1px solid var(--border-subtle);}\
.reader-title{font-weight:600;font-size:14px;color:var(--text-secondary);white-space:nowrap;overflow:hidden;text-overflow:ellipsis;}\
.theme-pills{display:flex;gap:6px;align-items:center;}\
.theme-pill{appearance:none;border:1px solid var(--border-subtle);background:var(--bg-surface);color:var(--text-secondary);padding:4px 10px;border-radius:var(--radius-sm);font:12.5px/1.2 var(--font-body);cursor:pointer;}\
.theme-pill[data-active=\"true\"]{border-color:var(--accent);color:var(--accent);background:var(--accent-soft);font-weight:600;}\
.doc-shell{max-width:840px;margin:28px auto 56px;padding:34px 40px;background:var(--bg-surface);border:1px solid var(--border-subtle);border-radius:var(--radius-md);box-shadow:var(--doc-card-shadow);}\
.markdown-body > p{margin:0 0 1.08em;text-align:justify;text-justify:inter-ideograph;}\
.markdown-body h1,.markdown-body h2,.markdown-body h3,.markdown-body h4{font-family:var(--font-heading);color:var(--text-primary);line-height:1.35;letter-spacing:-0.01em;margin:1.5em 0 0.65em;}\
.markdown-body h1{font-size:1.95em;margin-top:0.2em;padding-bottom:0.38em;border-bottom:1px solid var(--border-subtle);}\
.markdown-body h2{font-size:1.44em;padding-bottom:0.28em;border-bottom:1px solid var(--border-subtle);}\
.heading-anchor{color:inherit;text-decoration:none;}.markdown-body a:not(.heading-anchor){color:var(--accent);text-underline-offset:3px;}\
.markdown-body code{font-family:var(--font-mono);font-size:0.88em;padding:2px 6px;border-radius:4px;background:var(--bg-inline-code);color:var(--text-inline-code);}\
.code-block{margin:1.2em 0;background:var(--bg-code);border:1px solid var(--border-subtle);border-radius:var(--radius-md);overflow:hidden;}\
.code-header{padding:6px 14px;background:var(--bg-code-header);border-bottom:1px solid var(--border-subtle);font:12px/1.4 var(--font-mono);color:var(--text-muted);}\
.code-block pre{margin:0;padding:14px 16px;overflow-x:auto;font:14px/1.6 var(--font-mono);color:var(--hljs-fg);}\
.code-block pre code{padding:0;background:transparent;color:inherit;font-size:inherit;}\
.tok-comment{color:var(--hljs-comment);font-style:italic;}.tok-keyword{color:var(--hljs-keyword);font-weight:600;}.tok-string{color:var(--hljs-string);}.tok-number{color:var(--hljs-number);}.tok-type{color:var(--hljs-type);}\
.markdown-body blockquote{margin:1.15em 0;padding:0.75em 1.15em;background:var(--bg-blockquote);border:1px solid var(--border-subtle);border-left:3px solid var(--accent);border-radius:0 var(--radius-sm) var(--radius-sm) 0;color:var(--text-secondary);}\
.markdown-body blockquote p{margin:0;}\
.callout{margin:1.2em 0;padding:12px 16px;background:var(--bg-blockquote);border:1px solid var(--border-subtle);border-left:3.5px solid var(--callout-note);border-radius:var(--radius-sm);}\
.callout-tip{border-left-color:var(--callout-tip);}.callout-important{border-left-color:var(--callout-important);}.callout-warning{border-left-color:var(--callout-warning);}.callout-caution{border-left-color:var(--callout-caution);}\
.callout-head{font-size:12px;font-weight:700;letter-spacing:0.05em;margin-bottom:6px;color:var(--text-secondary);}\
.table-wrap{margin:1.25em 0;overflow-x:auto;border:1px solid var(--border-subtle);border-radius:var(--radius-sm);}\
.markdown-body table{width:100%;border-collapse:collapse;font-size:15.5px;}\
.markdown-body th,.markdown-body td{padding:9px 14px;border-bottom:1px solid var(--border-subtle);text-align:left;}\
.markdown-body th{background:var(--bg-table-head);font-weight:600;}\
.markdown-body td:first-child,.markdown-body table code{white-space:nowrap;}\
.markdown-body tbody tr:nth-child(even){background:var(--bg-table-stripe);}\
.md-list{margin:0.8em 0 1.1em;padding-left:1.5em;}.task-list-item{list-style:none;margin-left:-1.2em;display:flex;align-items:baseline;gap:8px;}\
.math-inline{font-family:Georgia,\"Noto Serif SC\",serif;font-style:italic;padding:0 2px;}\
.math-block{margin:1.2em 0;padding:14px 18px;background:var(--bg-elevated);border:1px solid var(--border-subtle);border-radius:var(--radius-sm);text-align:center;font:italic 1.06em/1.6 Georgia,\"Noto Serif SC\",serif;overflow-x:auto;}\
.markdown-body hr{border:none;border-top:1px solid var(--border-subtle);margin:2em 0;}\n";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_four_classic_themes_exact_tokens() {
        let ink = theme_spec(LuminaThemeId::InkNight);
        assert_eq!((ink.bg_canvas, ink.bg_surface, ink.accent), ("#16181D", "#1B1E25", "#7AA2F7"));
        assert!(ink.is_dark);
        assert_eq!(ink.core_theme_id, ThemeId::InkNight);

        let nordic = theme_spec(LuminaThemeId::NordicFrost);
        assert_eq!((nordic.bg_canvas, nordic.bg_surface, nordic.accent), ("#F1F5F9", "#FFFFFF", "#0284C7"));
        assert!(!nordic.is_dark);

        let kyoto = theme_spec(LuminaThemeId::KyotoEditorial);
        assert_eq!((kyoto.bg_canvas, kyoto.accent, kyoto.text_primary), ("#FAF7F2", "#D93829", "#243447"));

        let latex = theme_spec(LuminaThemeId::LatexAcademic);
        assert_eq!((latex.bg_canvas, latex.text_primary, latex.accent), ("#FFFFFF", "#111827", "#1D4ED8"));
    }

    #[test]
    fn test_slug_roundtrip_and_palette_mapping() {
        for id in LuminaThemeId::ALL {
            assert_eq!(theme_from_slug(id.slug()), Some(id));
            assert_eq!(core_theme_for(id), id.to_core_theme_id());
            assert!(!theme_tagline(id).is_empty());
            let pal = palette_for_theme(id);
            assert_ne!(pal.bg_canvas, pal.text_primary);
        }
        assert_eq!(theme_from_slug("  INK-NIGHT "), Some(LuminaThemeId::InkNight));
        assert_eq!(theme_from_slug("invalid"), None);
        assert_eq!(palette_for_theme(LuminaThemeId::InkNight).shadow_card.a, 0.0);
    }

    #[test]
    fn test_all_themes_css_generation_baseline_rules() {
        let css = build_all_themes_css();
        for id in LuminaThemeId::ALL {
            assert!(css.contains(&format!(":root[data-theme=\"{}\"]", id.slug())));
        }
        assert!(css.contains("Atkinson Hyperlegible"));
        assert!(css.contains("Noto Sans SC"));
        assert!(css.contains("--doc-line-height:1.75"));
        assert!(css.contains("--chrome-blur:0px"));
    }
}
