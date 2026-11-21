//! 通用便当盒（Bento Grid）高质感组件库
//!
//! 严格基于 L2 六大冻结原语组合，零底层特权：
//! - 苹果式黑白强反差 + 钴蓝主强调 + 温润暖色点缀；
//! - 同时适配浅色（北欧冷雾/暖白纸感）与深色（墨夜炭黑）主题；
//! - 开箱即用：`BentoCard`、`bento_row`、`bento_col`、`bento_metric_card`、`bento_spark_card`、`bento_pill_tag`。

use crate::charts::{
    bar_chart, line_chart, ring_gauge, BarChartProps, LineChartProps, RingGaugeProps,
};
use crate::icons::{kit_icon, KitIcon};
use crate::theme::DesignTheme;
use prism_core::{col, row, Align, Div, Element, Justify, Text, WidgetId};
use prism_math::Color;

/// 便当盒统一标准卡片槽宽（逻辑像素）
pub const BENTO_GAP: f32 = 14.0;

/// 便当盒默认大圆角半径（逻辑像素）
pub const BENTO_RADIUS: f32 = 22.0;

/// 便当盒卡片视觉语调（兼顾浅色与深色主题）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BentoTone {
    /// 纯净主卡片（浅色纯白 / 深色深蓝灰）
    Surface,
    /// 反差深色主视觉卡（苹果式黑白强对比）
    ContrastDark,
    /// 品牌钴蓝强调卡（高识别核心亮点）
    Accent,
    /// 温润暖杏 / 琥珀点缀卡（柔化冷色网格节奏）
    Warm,
    /// 浅雾面辅助卡（次要信息与总结说明）
    Subtle,
}

/// 解析后的便当盒卡片配色组合
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BentoPalette {
    pub bg_top: Color,
    pub bg_bottom: Color,
    pub border: Color,
    pub shadow: Color,
    pub title: Color,
    pub value: Color,
    pub muted: Color,
    pub tag_bg: Color,
    pub tag_fg: Color,
    pub accent: Color,
    pub dark_surface: bool,
}

impl BentoTone {
    /// 结合当前设计主题解析卡片高对比配色
    pub fn palette(self, theme: &DesignTheme) -> BentoPalette {
        if theme.is_light {
            match self {
                Self::Surface => BentoPalette {
                    bg_top: Color::from_rgba8(255, 255, 255, 255),
                    bg_bottom: Color::from_rgba8(250, 251, 254, 255),
                    border: Color::from_rgba8(15, 23, 42, 22),
                    shadow: Color::from_rgba8(15, 23, 42, 18),
                    title: Color::from_rgba8(15, 23, 42, 255),
                    value: Color::from_rgba8(11, 15, 26, 255),
                    muted: Color::from_rgba8(71, 85, 105, 255),
                    tag_bg: Color::from_rgba8(239, 244, 255, 255),
                    tag_fg: Color::from_rgba8(29, 78, 216, 255),
                    accent: Color::from_rgba8(37, 99, 235, 255),
                    dark_surface: false,
                },
                Self::ContrastDark => BentoPalette {
                    bg_top: Color::from_rgba8(24, 28, 39, 255),
                    bg_bottom: Color::from_rgba8(14, 17, 26, 255),
                    border: Color::from_rgba8(255, 255, 255, 26),
                    shadow: Color::from_rgba8(10, 15, 28, 46),
                    title: Color::from_rgba8(248, 250, 252, 255),
                    value: Color::WHITE,
                    muted: Color::from_rgba8(168, 179, 198, 255),
                    tag_bg: Color::from_rgba8(45, 212, 191, 34),
                    tag_fg: Color::from_rgba8(94, 234, 212, 255),
                    accent: Color::from_rgba8(52, 211, 153, 255),
                    dark_surface: true,
                },
                Self::Accent => BentoPalette {
                    bg_top: Color::from_rgba8(37, 99, 235, 255),
                    bg_bottom: Color::from_rgba8(29, 78, 216, 255),
                    border: Color::from_rgba8(147, 197, 253, 88),
                    shadow: Color::from_rgba8(29, 78, 216, 56),
                    title: Color::WHITE,
                    value: Color::WHITE,
                    muted: Color::from_rgba8(219, 234, 254, 240),
                    tag_bg: Color::from_rgba8(255, 255, 255, 42),
                    tag_fg: Color::WHITE,
                    accent: Color::from_rgba8(186, 230, 253, 255),
                    dark_surface: true,
                },
                Self::Warm => BentoPalette {
                    bg_top: Color::from_rgba8(255, 248, 238, 255),
                    bg_bottom: Color::from_rgba8(254, 237, 214, 255),
                    border: Color::from_rgba8(234, 88, 12, 42),
                    shadow: Color::from_rgba8(154, 52, 18, 22),
                    title: Color::from_rgba8(67, 20, 7, 255),
                    value: Color::from_rgba8(124, 45, 18, 255),
                    muted: Color::from_rgba8(133, 77, 44, 255),
                    tag_bg: Color::from_rgba8(251, 146, 60, 44),
                    tag_fg: Color::from_rgba8(154, 52, 18, 255),
                    accent: Color::from_rgba8(234, 88, 12, 255),
                    dark_surface: false,
                },
                Self::Subtle => BentoPalette {
                    bg_top: Color::from_rgba8(244, 246, 251, 255),
                    bg_bottom: Color::from_rgba8(237, 241, 248, 255),
                    border: Color::from_rgba8(15, 23, 42, 20),
                    shadow: Color::from_rgba8(15, 23, 42, 12),
                    title: Color::from_rgba8(15, 23, 42, 255),
                    value: Color::from_rgba8(15, 23, 42, 255),
                    muted: Color::from_rgba8(71, 85, 105, 255),
                    tag_bg: Color::from_rgba8(15, 23, 42, 16),
                    tag_fg: Color::from_rgba8(51, 65, 85, 255),
                    accent: Color::from_rgba8(37, 99, 235, 255),
                    dark_surface: false,
                },
            }
        } else {
            match self {
                Self::Surface => BentoPalette {
                    bg_top: Color::from_rgba8(26, 32, 46, 255),
                    bg_bottom: Color::from_rgba8(20, 25, 38, 255),
                    border: Color::from_rgba8(255, 255, 255, 24),
                    shadow: Color::from_rgba8(0, 0, 0, 56),
                    title: Color::from_rgba8(241, 245, 249, 255),
                    value: Color::WHITE,
                    muted: Color::from_rgba8(158, 172, 194, 255),
                    tag_bg: Color::from_rgba8(56, 189, 248, 32),
                    tag_fg: Color::from_rgba8(125, 211, 252, 255),
                    accent: Color::from_rgba8(56, 189, 248, 255),
                    dark_surface: true,
                },
                Self::ContrastDark => BentoPalette {
                    bg_top: Color::from_rgba8(13, 17, 27, 255),
                    bg_bottom: Color::from_rgba8(9, 12, 20, 255),
                    border: Color::from_rgba8(148, 163, 184, 34),
                    shadow: Color::from_rgba8(0, 0, 0, 72),
                    title: Color::WHITE,
                    value: Color::WHITE,
                    muted: Color::from_rgba8(148, 163, 184, 255),
                    tag_bg: Color::from_rgba8(52, 211, 153, 36),
                    tag_fg: Color::from_rgba8(110, 231, 183, 255),
                    accent: Color::from_rgba8(52, 211, 153, 255),
                    dark_surface: true,
                },
                Self::Accent => BentoPalette {
                    bg_top: Color::from_rgba8(37, 99, 235, 255),
                    bg_bottom: Color::from_rgba8(29, 78, 216, 255),
                    border: Color::from_rgba8(147, 197, 253, 92),
                    shadow: Color::from_rgba8(30, 64, 175, 68),
                    title: Color::WHITE,
                    value: Color::WHITE,
                    muted: Color::from_rgba8(219, 234, 254, 242),
                    tag_bg: Color::from_rgba8(255, 255, 255, 42),
                    tag_fg: Color::WHITE,
                    accent: Color::from_rgba8(186, 230, 253, 255),
                    dark_surface: true,
                },
                Self::Warm => BentoPalette {
                    bg_top: Color::from_rgba8(48, 29, 20, 255),
                    bg_bottom: Color::from_rgba8(34, 20, 14, 255),
                    border: Color::from_rgba8(251, 146, 60, 62),
                    shadow: Color::from_rgba8(0, 0, 0, 56),
                    title: Color::from_rgba8(255, 237, 213, 255),
                    value: Color::from_rgba8(253, 186, 116, 255),
                    muted: Color::from_rgba8(214, 176, 148, 255),
                    tag_bg: Color::from_rgba8(251, 146, 60, 40),
                    tag_fg: Color::from_rgba8(253, 186, 116, 255),
                    accent: Color::from_rgba8(251, 146, 60, 255),
                    dark_surface: true,
                },
                Self::Subtle => BentoPalette {
                    bg_top: Color::from_rgba8(21, 26, 38, 255),
                    bg_bottom: Color::from_rgba8(17, 22, 33, 255),
                    border: Color::from_rgba8(255, 255, 255, 18),
                    shadow: Color::from_rgba8(0, 0, 0, 44),
                    title: Color::from_rgba8(226, 232, 240, 255),
                    value: Color::WHITE,
                    muted: Color::from_rgba8(148, 163, 184, 255),
                    tag_bg: Color::from_rgba8(255, 255, 255, 20),
                    tag_fg: Color::from_rgba8(203, 213, 225, 255),
                    accent: Color::from_rgba8(96, 165, 250, 255),
                    dark_surface: true,
                },
            }
        }
    }
}

/// 统一 14px 槽宽的水平便当盒行容器
pub fn bento_row() -> Div {
    row().gap(BENTO_GAP).align(Align::Stretch)
}

/// 统一 14px 槽宽的垂直便当盒列容器
pub fn bento_col() -> Div {
    col().gap(BENTO_GAP).align(Align::Stretch)
}

/// 顶部圆润胶囊标签（支持可选线性图标）
pub fn bento_pill_tag(label: &str, bg: Color, fg: Color, icon: Option<KitIcon>) -> Div {
    let mut pill = row()
        .align(Align::Center)
        .gap(5.0)
        .padding_xy(10.0, 4.0)
        .radius(999.0)
        .bg(bg);
    if let Some(ic) = icon {
        pill = pill.child(kit_icon(ic, 12.0, fg));
    }
    pill.child(Text::new(label).size(11.5).semibold().color(fg))
}

/// 通用便当盒卡片构建器（22px 大圆角、克制描边、柔和浮影、鼠标扫光）
#[derive(Clone)]
pub struct BentoCard {
    div: Div,
    palette: BentoPalette,
}

impl BentoCard {
    pub fn new(theme: &DesignTheme, tone: BentoTone) -> Self {
        let pal = tone.palette(theme);
        let rim = if pal.dark_surface { 0.30 } else { 0.14 };
        let div = col()
            .min_width(0.0)
            .padding_xy(22.0, 20.0)
            .gap(10.0)
            .radius(BENTO_RADIUS)
            .bg_gradient(pal.bg_top, pal.bg_bottom)
            .border(1.0, pal.border)
            .shadow(22.0, 8.0, pal.shadow)
            .specular_rim(rim)
            .hover_sheen(0.18)
            .clip();
        Self { div, palette: pal }
    }

    pub fn palette(&self) -> BentoPalette {
        self.palette
    }

    pub fn radius(mut self, r: f32) -> Self {
        self.div = self.div.radius(r.clamp(12.0, 32.0));
        self
    }

    pub fn padding_xy(mut self, x: f32, y: f32) -> Self {
        self.div = self.div.padding_xy(x, y);
        self
    }

    pub fn gap(mut self, g: f32) -> Self {
        self.div = self.div.gap(g);
        self
    }

    pub fn justify(mut self, j: Justify) -> Self {
        self.div = self.div.justify(j);
        self
    }

    pub fn flex_grow(mut self, g: f32) -> Self {
        self.div = self.div.flex_grow(g);
        self
    }

    /// 水平 `bento_row` 内的严格按比例弹性列宽（清零基础宽度，彻底防止长文本撑爆右边界）
    pub fn span(mut self, weight: f32) -> Self {
        self.div = self.div.width(0.0).min_width(0.0).flex_grow(weight.max(0.1));
        self
    }

    pub fn width(mut self, px: f32) -> Self {
        self.div = self.div.width(px);
        self
    }

    pub fn height(mut self, px: f32) -> Self {
        self.div = self.div.height(px);
        self
    }

    pub fn min_height(mut self, px: f32) -> Self {
        self.div = self.div.min_height(px);
        self
    }

    pub fn hover_sheen(mut self, s: f32) -> Self {
        self.div = self.div.hover_sheen(s);
        self
    }

    pub fn on_click(mut self, id: WidgetId, action_tag: u32) -> Self {
        self.div = self.div.on_click(id, action_tag);
        self
    }

    pub fn child(mut self, el: impl Into<Element>) -> Self {
        self.div = self.div.child(el);
        self
    }

    pub fn into_div(self) -> Div {
        self.div
    }
}

impl From<BentoCard> for Element {
    fn from(card: BentoCard) -> Self {
        Element::Div(card.div)
    }
}

/// 大数字核心指标卡配置
#[derive(Debug, Clone)]
pub struct BentoMetricProps<'a> {
    pub title: &'a str,
    pub value: &'a str,
    pub unit: Option<&'a str>,
    pub description: &'a str,
    pub tag: Option<&'a str>,
    pub icon: Option<KitIcon>,
    pub value_size_px: f32,
}

impl<'a> BentoMetricProps<'a> {
    pub const fn new(title: &'a str, value: &'a str, description: &'a str) -> Self {
        Self {
            title,
            value,
            unit: None,
            description,
            tag: None,
            icon: None,
            value_size_px: 44.0,
        }
    }

    pub const fn unit(mut self, unit: &'a str) -> Self {
        self.unit = Some(unit);
        self
    }

    pub const fn tag(mut self, tag: &'a str) -> Self {
        self.tag = Some(tag);
        self
    }

    pub const fn icon(mut self, icon: KitIcon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub const fn value_size(mut self, px: f32) -> Self {
        self.value_size_px = px;
        self
    }
}

/// 高频大数字核心指标便当盒卡片
pub fn bento_metric_card(
    theme: &DesignTheme,
    tone: BentoTone,
    props: &BentoMetricProps<'_>,
) -> BentoCard {
    let card = BentoCard::new(theme, tone).justify(Justify::SpaceBetween);
    let pal = card.palette();

    let mut header = row().align(Align::Center).justify(Justify::SpaceBetween).gap(8.0);
    header = header.child(Text::new(props.title).size(14.0).semibold().color(pal.title));
    if let Some(tag_text) = props.tag {
        header = header.child(bento_pill_tag(tag_text, pal.tag_bg, pal.tag_fg, props.icon));
    }

    let mut num_row = row().align(Align::End).gap(6.0);
    num_row = num_row.child(
        Text::new(props.value)
            .mono()
            .size(props.value_size_px.clamp(24.0, 64.0))
            .color(pal.value),
    );
    if let Some(u) = props.unit {
        num_row = num_row.child(
            Div::new()
                .padding_xy(0.0, 6.0)
                .child(Text::new(u).size(15.0).semibold().color(pal.muted)),
        );
    }

    let desc = Text::new(props.description)
        .size(13.0)
        .color(pal.muted)
        .wrap();

    card.child(header).child(num_row).child(desc)
}

/// 便当盒内嵌图表类型（直接复用 `prism_kit::charts`）
#[derive(Debug, Clone)]
pub enum BentoSparkChart<'a> {
    Line(LineChartProps<'a>),
    Bar(BarChartProps<'a>),
    Ring(RingGaugeProps<'a>),
}

/// 便当盒图表卡配置
#[derive(Debug, Clone)]
pub struct BentoSparkProps<'a> {
    pub title: &'a str,
    pub headline: Option<&'a str>,
    pub description: &'a str,
    pub tag: Option<&'a str>,
    pub chart: BentoSparkChart<'a>,
}

/// 根据卡片深浅表面动态调整图表子主题，防止反差黑卡内部文字/网格线变暗
fn chart_theme_for_surface(base: &DesignTheme, pal: &BentoPalette) -> DesignTheme {
    let mut t = base.clone();
    t.is_light = !pal.dark_surface;
    t.semantic.text_primary = pal.title;
    t.semantic.text_secondary = pal.muted;
    t.semantic.text_muted = pal.muted;
    t.semantic.accent = pal.accent;
    t
}

/// 带折线图 / 柱状图 / 环形进度盘的便当盒卡片
pub fn bento_spark_card(
    theme: &DesignTheme,
    tone: BentoTone,
    props: &BentoSparkProps<'_>,
) -> BentoCard {
    let card = BentoCard::new(theme, tone).justify(Justify::SpaceBetween).gap(8.0);
    let pal = card.palette();
    let c_theme = chart_theme_for_surface(theme, &pal);

    let mut header = row().align(Align::Center).justify(Justify::SpaceBetween).gap(8.0);
    let mut left_head = row().align(Align::Center).gap(8.0);
    left_head = left_head.child(Text::new(props.title).size(14.0).semibold().color(pal.title));
    if let Some(hl) = props.headline {
        left_head = left_head.child(Text::new(hl).mono().size(16.0).color(pal.accent));
    }
    header = header.child(left_head);
    if let Some(tag) = props.tag {
        header = header.child(bento_pill_tag(tag, pal.tag_bg, pal.tag_fg, None));
    }

    let chart_el: Div = match &props.chart {
        BentoSparkChart::Line(p) => line_chart(&c_theme, p),
        BentoSparkChart::Bar(p) => bar_chart(&c_theme, p),
        BentoSparkChart::Ring(p) => ring_gauge(&c_theme, p),
    };

    let desc = Text::new(props.description)
        .size(12.5)
        .color(pal.muted)
        .wrap();

    card.child(header).child(chart_el).child(desc)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::charts::BarDatum;
    use crate::theme::StylePreset;

    #[test]
    fn bento_tones_resolve_high_contrast_for_light_and_dark() {
        let light = StylePreset::NordicClean.resolve(None);
        let dark = StylePreset::InkMinimal.resolve(None);
        for tone in [
            BentoTone::Surface,
            BentoTone::ContrastDark,
            BentoTone::Accent,
            BentoTone::Warm,
            BentoTone::Subtle,
        ] {
            let pl = tone.palette(&light);
            let pd = tone.palette(&dark);
            assert!(pl.bg_top.a > 0.99 && pd.bg_top.a > 0.99);
            assert_ne!(pl.bg_top, pl.title, "title must contrast with card background");
            assert_ne!(pd.bg_top, pd.title, "dark theme title must contrast with background");
        }
        assert!(BentoTone::ContrastDark.palette(&light).dark_surface);
        assert!(BentoTone::Accent.palette(&light).dark_surface);
    }

    #[test]
    fn bento_metric_and_spark_cards_build_cleanly() {
        let theme = StylePreset::NordicClean.resolve(None);
        let m = bento_metric_card(
            &theme,
            BentoTone::Accent,
            &BentoMetricProps::new("帧率表现", "144", "拖动缩放不掉帧")
                .unit("FPS")
                .tag("丝滑")
                .icon(KitIcon::Activity),
        )
        .flex_grow(1.0)
        .into_div();
        assert_eq!(m.children.len(), 3);

        let bars = [
            BarDatum { label: "一", value: 18.0 },
            BarDatum { label: "二", value: 32.0 },
        ];
        let s = bento_spark_card(
            &theme,
            BentoTone::ContrastDark,
            &BentoSparkProps {
                title: "空闲占满率",
                headline: Some("0.0%"),
                description: "画面静止时自动停工，不白烧风扇。",
                tag: Some("省电"),
                chart: BentoSparkChart::Bar(BarChartProps {
                    title: None,
                    unit: Some("%"),
                    bars: &bars,
                    height_px: 88.0,
                    accent: None,
                }),
            },
        )
        .into_div();
        assert_eq!(s.children.len(), 3);
    }
}
