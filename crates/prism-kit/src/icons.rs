//! 内置标准线性图标库（48 个高频 Lucide 风格 24×24 线性 SVG 图标）
//!
//! 所有图标均使用 `viewBox="0 0 24 24"`、2px 圆头圆角线性描边，通过 `ImageSvg::svg_tinted`
//! 汇入主 GPU 图集单批次绘制（0 额外 DrawCall、0 外部字体或图像文件依赖）。

use prism_core::ImageSvg;
use prism_math::Color;

/// 内置 48 个高频 Lucide 风格 24×24 线性图标枚举。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KitIcon {
    Search,
    Folder,
    File,
    FileCode,
    Terminal,
    Copy,
    Check,
    X,
    Plus,
    Minus,
    Settings,
    Sliders,
    Sparkles,
    Sun,
    Moon,
    Play,
    Pause,
    RefreshCw,
    Trash2,
    Download,
    Upload,
    ExternalLink,
    ChevronRight,
    ChevronDown,
    ChevronLeft,
    ChevronUp,
    ArrowRight,
    ArrowLeft,
    ArrowUp,
    ArrowDown,
    Home,
    Clock,
    Cpu,
    Activity,
    Layers,
    Layout,
    Sidebar,
    PanelRight,
    Filter,
    Tag,
    Star,
    Heart,
    Bell,
    Lock,
    Unlock,
    Info,
    AlertTriangle,
    Code,
}

impl KitIcon {
    /// 全部 48 个内置图标变体列表（按语义分组排序，便于展示与全覆盖测试）。
    pub const ALL: [Self; 48] = [
        Self::Search,
        Self::Folder,
        Self::File,
        Self::FileCode,
        Self::Terminal,
        Self::Copy,
        Self::Check,
        Self::X,
        Self::Plus,
        Self::Minus,
        Self::Settings,
        Self::Sliders,
        Self::Sparkles,
        Self::Sun,
        Self::Moon,
        Self::Play,
        Self::Pause,
        Self::RefreshCw,
        Self::Trash2,
        Self::Download,
        Self::Upload,
        Self::ExternalLink,
        Self::ChevronRight,
        Self::ChevronDown,
        Self::ChevronLeft,
        Self::ChevronUp,
        Self::ArrowRight,
        Self::ArrowLeft,
        Self::ArrowUp,
        Self::ArrowDown,
        Self::Home,
        Self::Clock,
        Self::Cpu,
        Self::Activity,
        Self::Layers,
        Self::Layout,
        Self::Sidebar,
        Self::PanelRight,
        Self::Filter,
        Self::Tag,
        Self::Star,
        Self::Heart,
        Self::Bell,
        Self::Lock,
        Self::Unlock,
        Self::Info,
        Self::AlertTriangle,
        Self::Code,
    ];

    /// 返回图标对应的标准英文名（与枚举变体名一致）。
    pub const fn name(self) -> &'static str {
        match self {
            Self::Search => "Search",
            Self::Folder => "Folder",
            Self::File => "File",
            Self::FileCode => "FileCode",
            Self::Terminal => "Terminal",
            Self::Copy => "Copy",
            Self::Check => "Check",
            Self::X => "X",
            Self::Plus => "Plus",
            Self::Minus => "Minus",
            Self::Settings => "Settings",
            Self::Sliders => "Sliders",
            Self::Sparkles => "Sparkles",
            Self::Sun => "Sun",
            Self::Moon => "Moon",
            Self::Play => "Play",
            Self::Pause => "Pause",
            Self::RefreshCw => "RefreshCw",
            Self::Trash2 => "Trash2",
            Self::Download => "Download",
            Self::Upload => "Upload",
            Self::ExternalLink => "ExternalLink",
            Self::ChevronRight => "ChevronRight",
            Self::ChevronDown => "ChevronDown",
            Self::ChevronLeft => "ChevronLeft",
            Self::ChevronUp => "ChevronUp",
            Self::ArrowRight => "ArrowRight",
            Self::ArrowLeft => "ArrowLeft",
            Self::ArrowUp => "ArrowUp",
            Self::ArrowDown => "ArrowDown",
            Self::Home => "Home",
            Self::Clock => "Clock",
            Self::Cpu => "Cpu",
            Self::Activity => "Activity",
            Self::Layers => "Layers",
            Self::Layout => "Layout",
            Self::Sidebar => "Sidebar",
            Self::PanelRight => "PanelRight",
            Self::Filter => "Filter",
            Self::Tag => "Tag",
            Self::Star => "Star",
            Self::Heart => "Heart",
            Self::Bell => "Bell",
            Self::Lock => "Lock",
            Self::Unlock => "Unlock",
            Self::Info => "Info",
            Self::AlertTriangle => "AlertTriangle",
            Self::Code => "Code",
        }
    }

    /// 返回该图标的静态 24×24 SVG 源码（`currentColor` 线性描边）。
    pub const fn svg_xml(self) -> &'static str {
        macro_rules! icon_svg {
            ($body:literal) => {
                concat!(
                    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">"#,
                    $body,
                    "</svg>"
                )
            };
        }
        match self {
            Self::Search => icon_svg!(
                r#"<circle cx="11" cy="11" r="8"/><path d="M21 21l-4.35-4.35"/>"#
            ),
            Self::Folder => icon_svg!(
                r#"<path d="M4 20h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.93a2 2 0 0 1-1.66-.9l-.82-1.2A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2z"/>"#
            ),
            Self::File => icon_svg!(
                r#"<path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7z"/><path d="M14 2v4a2 2 0 0 0 2 2h4"/>"#
            ),
            Self::FileCode => icon_svg!(
                r#"<path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7z"/><path d="M14 2v4a2 2 0 0 0 2 2h4"/><path d="M10 12.5L8 15l2 2.5"/><path d="M14 12.5l2 2.5-2 2.5"/>"#
            ),
            Self::Terminal => icon_svg!(
                r#"<polyline points="4 17 10 11 4 5"/><line x1="12" y1="19" x2="20" y2="19"/>"#
            ),
            Self::Copy => icon_svg!(
                r#"<rect x="8" y="8" width="14" height="14" rx="2" ry="2"/><path d="M4 16a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2"/>"#
            ),
            Self::Check => icon_svg!(r#"<polyline points="20 6 9 17 4 12"/>"#),
            Self::X => icon_svg!(
                r#"<line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/>"#
            ),
            Self::Plus => icon_svg!(
                r#"<line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/>"#
            ),
            Self::Minus => icon_svg!(r#"<line x1="5" y1="12" x2="19" y2="12"/>"#),
            Self::Settings => icon_svg!(
                r#"<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/>"#
            ),
            Self::Sliders => icon_svg!(
                r#"<line x1="4" y1="21" x2="4" y2="14"/><line x1="4" y1="10" x2="4" y2="3"/><line x1="12" y1="21" x2="12" y2="12"/><line x1="12" y1="8" x2="12" y2="3"/><line x1="20" y1="21" x2="20" y2="16"/><line x1="20" y1="12" x2="20" y2="3"/><line x1="1" y1="14" x2="7" y2="14"/><line x1="9" y1="8" x2="15" y2="8"/><line x1="17" y1="16" x2="23" y2="16"/>"#
            ),
            Self::Sparkles => icon_svg!(
                r#"<path d="M12 3l1.9 5.8a2 2 0 0 0 1.3 1.3L21 12l-5.8 1.9a2 2 0 0 0-1.3 1.3L12 21l-1.9-5.8a2 2 0 0 0-1.3-1.3L3 12l5.8-1.9a2 2 0 0 0 1.3-1.3z"/><path d="M5 3v4"/><path d="M3 5h4"/><path d="M19 17v4"/><path d="M17 19h4"/>"#
            ),
            Self::Sun => icon_svg!(
                r#"<circle cx="12" cy="12" r="4"/><path d="M12 2v2"/><path d="M12 20v2"/><path d="M4.93 4.93l1.41 1.41"/><path d="M17.66 17.66l1.41 1.41"/><path d="M2 12h2"/><path d="M20 12h2"/><path d="M6.34 17.66l-1.41 1.41"/><path d="M19.07 4.93l-1.41 1.41"/>"#
            ),
            Self::Moon => icon_svg!(
                r#"<path d="M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9z"/>"#
            ),
            Self::Play => icon_svg!(r#"<polygon points="6 3 20 12 6 21 6 3"/>"#),
            Self::Pause => icon_svg!(
                r#"<rect x="6" y="4" width="4" height="16" rx="1"/><rect x="14" y="4" width="4" height="16" rx="1"/>"#
            ),
            Self::RefreshCw => icon_svg!(
                r#"<path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/><path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"/><path d="M8 16H3v5"/>"#
            ),
            Self::Trash2 => icon_svg!(
                r#"<path d="M3 6h18"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/><line x1="10" y1="11" x2="10" y2="17"/><line x1="14" y1="11" x2="14" y2="17"/>"#
            ),
            Self::Download => icon_svg!(
                r#"<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" y1="15" x2="12" y2="3"/>"#
            ),
            Self::Upload => icon_svg!(
                r#"<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="17 8 12 3 7 8"/><line x1="12" y1="3" x2="12" y2="15"/>"#
            ),
            Self::ExternalLink => icon_svg!(
                r#"<path d="M15 3h6v6"/><path d="M10 14L21 3"/><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/>"#
            ),
            Self::ChevronRight => icon_svg!(r#"<polyline points="9 18 15 12 9 6"/>"#),
            Self::ChevronDown => icon_svg!(r#"<polyline points="6 9 12 15 18 9"/>"#),
            Self::ChevronLeft => icon_svg!(r#"<polyline points="15 18 9 12 15 6"/>"#),
            Self::ChevronUp => icon_svg!(r#"<polyline points="18 15 12 9 6 15"/>"#),
            Self::ArrowRight => icon_svg!(
                r#"<line x1="5" y1="12" x2="19" y2="12"/><polyline points="12 5 19 12 12 19"/>"#
            ),
            Self::ArrowLeft => icon_svg!(
                r#"<line x1="19" y1="12" x2="5" y2="12"/><polyline points="12 19 5 12 12 5"/>"#
            ),
            Self::ArrowUp => icon_svg!(
                r#"<line x1="12" y1="19" x2="12" y2="5"/><polyline points="5 12 12 5 19 12"/>"#
            ),
            Self::ArrowDown => icon_svg!(
                r#"<line x1="12" y1="5" x2="12" y2="19"/><polyline points="19 12 12 19 5 12"/>"#
            ),
            Self::Home => icon_svg!(
                r#"<path d="M3 10.5L12 3l9 7.5"/><path d="M5 9.5V20a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V9.5"/><path d="M9 21v-7h6v7"/>"#
            ),
            Self::Clock => icon_svg!(
                r#"<circle cx="12" cy="12" r="9"/><polyline points="12 7 12 12 16 14"/>"#
            ),
            Self::Cpu => icon_svg!(
                r#"<rect x="5" y="5" width="14" height="14" rx="2"/><rect x="9" y="9" width="6" height="6"/><path d="M9 2v3"/><path d="M15 2v3"/><path d="M9 19v3"/><path d="M15 19v3"/><path d="M2 9h3"/><path d="M2 15h3"/><path d="M19 9h3"/><path d="M19 15h3"/>"#
            ),
            Self::Activity => icon_svg!(
                r#"<polyline points="22 12 18 12 15 21 9 3 6 12 2 12"/>"#
            ),
            Self::Layers => icon_svg!(
                r#"<polygon points="12 2 2 7 12 12 22 7 12 2"/><polyline points="2 12 12 17 22 12"/><polyline points="2 17 12 22 22 17"/>"#
            ),
            Self::Layout => icon_svg!(
                r#"<rect x="3" y="3" width="18" height="18" rx="2"/><line x1="3" y1="9" x2="21" y2="9"/><line x1="9" y1="21" x2="9" y2="9"/>"#
            ),
            Self::Sidebar => icon_svg!(
                r#"<rect x="3" y="3" width="18" height="18" rx="2"/><line x1="9" y1="3" x2="9" y2="21"/>"#
            ),
            Self::PanelRight => icon_svg!(
                r#"<rect x="3" y="3" width="18" height="18" rx="2"/><line x1="15" y1="3" x2="15" y2="21"/>"#
            ),
            Self::Filter => icon_svg!(
                r#"<polygon points="22 3 2 3 10 12.46 10 19 14 21 14 12.46 22 3"/>"#
            ),
            Self::Tag => icon_svg!(
                r#"<path d="M12.59 2.59A2 2 0 0 0 11.17 2H4a2 2 0 0 0-2 2v7.17a2 2 0 0 0 .59 1.42l8.7 8.7a2.41 2.41 0 0 0 3.42 0l6.58-6.58a2.41 2.41 0 0 0 0-3.42z"/><circle cx="7.5" cy="7.5" r="1.25" fill="currentColor" stroke="none"/>"#
            ),
            Self::Star => icon_svg!(
                r#"<polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2"/>"#
            ),
            Self::Heart => icon_svg!(
                r#"<path d="M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7z"/>"#
            ),
            Self::Bell => icon_svg!(
                r#"<path d="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9"/><path d="M10.3 21a1.94 1.94 0 0 0 3.4 0"/>"#
            ),
            Self::Lock => icon_svg!(
                r#"<rect x="3" y="11" width="18" height="11" rx="2" ry="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/>"#
            ),
            Self::Unlock => icon_svg!(
                r#"<rect x="3" y="11" width="18" height="11" rx="2" ry="2"/><path d="M7 11V7a5 5 0 0 1 9.9-1"/>"#
            ),
            Self::Info => icon_svg!(
                r#"<circle cx="12" cy="12" r="10"/><line x1="12" y1="16" x2="12" y2="12"/><circle cx="12" cy="8" r="1" fill="currentColor" stroke="none"/>"#
            ),
            Self::AlertTriangle => icon_svg!(
                r#"<path d="M10.29 3.86L1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0z"/><line x1="12" y1="9" x2="12" y2="13"/><circle cx="12" cy="17" r="1" fill="currentColor" stroke="none"/>"#
            ),
            Self::Code => icon_svg!(
                r#"<polyline points="16 18 22 12 16 6"/><polyline points="8 6 2 12 8 18"/>"#
            ),
        }
    }
}

/// 构造指定尺寸与着色的内置标准线性图标（直接复用 `ImageSvg::svg_tinted` 与 GPU 图集缓存）。
pub fn kit_icon(icon: KitIcon, size_px: f32, color: Color) -> ImageSvg {
    ImageSvg::svg_tinted(icon.svg_xml(), size_px, color)
}

#[cfg(test)]
mod tests {
    use super::*;
    use prism_renderer_d3d11::svg_raster::rasterize_svg;
    use prism_renderer_d3d11::SvgRasterSpec;

    #[test]
    fn all_48_kit_icons_rasterize_cleanly_with_non_empty_pixels() {
        assert_eq!(KitIcon::ALL.len(), 48);
        let spec = SvgRasterSpec {
            target_width_px: 24,
            target_height_px: 24,
            tint_rgba: Some([255, 255, 255, 255]),
        };
        for icon in KitIcon::ALL {
            let img = rasterize_svg(icon.svg_xml(), &spec)
                .unwrap_or_else(|e| panic!("KitIcon::{:?} failed to rasterize: {e}", icon));
            assert_eq!((img.width_px, img.height_px), (24, 24));
            assert!(
                img.check_premultiplied_invariant(),
                "KitIcon::{:?} violated premultiplied invariant",
                icon
            );
            let non_zero_pixels = img
                .premul_rgba8
                .chunks_exact(4)
                .filter(|px| px[3] > 24)
                .count();
            assert!(
                non_zero_pixels >= 12,
                "KitIcon::{:?} rasterized too sparsely ({non_zero_pixels} opaque pixels)",
                icon
            );

            let el = kit_icon(icon, 20.0, Color::WHITE);
            assert_eq!(el.width.0, 20.0);
            assert_eq!(el.height.0, 20.0);
        }
    }
}
