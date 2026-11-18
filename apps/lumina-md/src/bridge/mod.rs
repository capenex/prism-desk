//! Track B: Theme presets (4 classic themes), GFM HTML rich-preview compiler, and WebView2
//! zero-resident escape-hatch session manager (`BridgeRpcChannel` + `EphemeralWindowReaper`).

pub mod html_export;
pub mod rich_session;
pub mod themes_preset;

#[allow(unused_imports)]
pub use html_export::{
    escape_html, highlight_code, render_inline_gfm, render_markdown_to_rich_html,
    render_math_fallback, render_rich_preview_html, slugify_anchor,
};
#[allow(unused_imports)]
pub use rich_session::{RichInboundEvent, RichPreviewManager};
#[allow(unused_imports)]
pub use themes_preset::{
    all_theme_specs, build_all_themes_css, core_theme_for, palette_for_theme, theme_from_slug,
    theme_spec, theme_tagline, CalloutTokens, LuminaThemeSpec, SyntaxTokens,
};
