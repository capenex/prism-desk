//! Track B: Theme presets (4 classic themes), HTML rich-preview template, and WebView escape-hatch session.

pub mod html_export;
pub mod rich_session;
pub mod themes_preset;

pub use html_export::render_rich_preview_html;
pub use rich_session::RichPreviewManager;
pub use themes_preset::{palette_for_theme, theme_tagline};
