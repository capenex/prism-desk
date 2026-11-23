//! 通用便当盒（Bento Grid）展示页 —— 100% 由 `prism_kit::bento` 与 `prism_kit::charts` 拼装

use crate::{StyleShowcaseApp, ACT_BENTO_THEME_TOGGLE, ID_BENTO_THEME_TOGGLE};
use prism_core::{col, row, Align, Div, Justify, Text, UiContext};
use prism_kit::{
    bento_col, bento_metric_card, bento_pill_tag, bento_row, bento_spark_card, kit_icon,
    BarChartProps, BarDatum, BentoCard, BentoMetricProps, BentoSparkChart, BentoSparkProps,
    BentoTone, DesignTheme, KitIcon, LineChartProps, RingGaugeProps,
};
use prism_math::Color;

const IDLE_CPU_SERIES: [f32; 9] = [34.0, 21.0, 12.0, 5.5, 1.8, 0.2, 0.0, 0.0, 0.0];

const SIZE_COMPARE_BARS: [BarDatum<'static>; 4] = [
    BarDatum { label: "Prism", value: 1.1 },
    BarDatum { label: "传统框架", value: 48.0 },
    BarDatum { label: "网页套壳", value: 135.0 },
    BarDatum { label: "重型套件", value: 220.0 },
];

pub fn build_bento_view(app: &StyleShowcaseApp, _ctx: &mut UiContext, theme: &DesignTheme) -> Div {
    // ── 上排 3 张核心主视觉卡（严格按比例 1.65 : 1.55 : 1.15 铺满整行，绝不溢出右边界）──
    let hero_card = build_hero_single_exe_card(theme).span(1.65);

    let idle_card = bento_spark_card(
        theme,
        BentoTone::ContrastDark,
        &BentoSparkProps {
            title: "静止时零耗电",
            headline: Some("0.0%"),
            description: "画面不动时自动停工休眠，风扇安安静静，续航更安心。",
            tag: Some("真休眠"),
            chart: BentoSparkChart::Line(LineChartProps {
                title: None,
                unit: Some("%"),
                values: &IDLE_CPU_SERIES,
                height_px: 108.0,
                accent: Some(Color::from_rgba8(52, 211, 153, 255)),
            }),
        },
    )
    .span(1.55);

    let fps_card = bento_metric_card(
        theme,
        BentoTone::Accent,
        &BentoMetricProps::new(
            "高刷跟手度",
            "144",
            "拖窗口、滚列表、切动效都顺滑不掉帧，高刷屏体验拉满。",
        )
        .unit("FPS")
        .tag("丝滑")
        .icon(KitIcon::Activity)
        .value_size(52.0),
    )
    .span(1.15);

    let top_row = bento_row()
        .flex_grow(1.10)
        .child(hero_card)
        .child(idle_card)
        .child(fps_card);

    // ── 下排 3 张辅助与图表卡（节奏错落 1.25 : 1.65 : 1.55）──
    let palette_card = build_palette_warm_card(theme, app.bento_is_light).span(1.25);

    let size_card = bento_spark_card(
        theme,
        BentoTone::Surface,
        &BentoSparkProps {
            title: "同类桌面程序体积对比",
            headline: Some("省 99%"),
            description: "同样是完整桌面工具，几乎不占硬盘，发群里秒传完。",
            tag: Some("MB"),
            chart: BentoSparkChart::Bar(BarChartProps {
                title: None,
                unit: Some("MB"),
                bars: &SIZE_COMPARE_BARS,
                height_px: 98.0,
                accent: Some(Color::from_rgba8(37, 99, 235, 255)),
            }),
        },
    )
    .span(1.65);

    let summary_card = build_summary_ring_card(theme).span(1.55);

    let bottom_row = bento_row()
        .flex_grow(1.0)
        .child(palette_card)
        .child(size_card)
        .child(summary_card);

    bento_col().flex_grow(1.0).child(top_row).child(bottom_row)
}

fn build_hero_single_exe_card(theme: &DesignTheme) -> BentoCard {
    let card = BentoCard::new(theme, BentoTone::Surface).justify(Justify::SpaceBetween);
    let pal = card.palette();

    let header = row()
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .child(Text::new("单个程序直接开").size(15.0).semibold().color(pal.title))
        .child(bento_pill_tag("轻装上阵", pal.tag_bg, pal.tag_fg, Some(KitIcon::Sparkles)));

    let big_num = row()
        .align(Align::End)
        .gap(8.0)
        .child(Text::new("1.1").mono().size(58.0).color(pal.value))
        .child(
            Div::new()
                .padding_xy(0.0, 9.0)
                .child(Text::new("MB · 免安装单文件").size(15.0).semibold().color(pal.accent)),
        );

    let desc = Text::new("不用装任何运行库，也不用折腾配置，发给同事或朋友双击就能立刻打开使用。")
        .size(13.5)
        .color(pal.muted)
        .wrap();

    let badge_bg = if theme.is_light {
        Color::from_rgba8(241, 245, 249, 255)
    } else {
        Color::from_rgba8(255, 255, 255, 18)
    };
    let badges = row()
        .gap(8.0)
        .align(Align::Center)
        .child(bento_pill_tag("双击即开", badge_bg, pal.title, Some(KitIcon::Check)))
        .child(bento_pill_tag("零依赖环境", badge_bg, pal.title, Some(KitIcon::Check)))
        .child(bento_pill_tag("秒启不卡顿", badge_bg, pal.title, Some(KitIcon::Check)));

    card.child(header).child(big_num).child(desc).child(badges)
}

fn build_palette_warm_card(theme: &DesignTheme, is_light: bool) -> BentoCard {
    let card = BentoCard::new(theme, BentoTone::Warm).justify(Justify::SpaceBetween);
    let pal = card.palette();

    let header = row()
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .child(Text::new("明暗皮肤随心切").size(14.0).semibold().color(pal.title))
        .child(
            bento_pill_tag(
                if is_light { "当前浅色" } else { "当前深色" },
                pal.tag_bg,
                pal.tag_fg,
                Some(if is_light { KitIcon::Sun } else { KitIcon::Moon }),
            )
            .on_click(ID_BENTO_THEME_TOGGLE, ACT_BENTO_THEME_TOGGLE),
        );

    // 4 块圆角色盘质感样本，直观呈现 5 种 BentoTone 搭配
    let swatches = row()
        .gap(8.0)
        .align(Align::Stretch)
        .child(swatch_chip("纯白", Color::WHITE, Color::from_rgba8(15, 23, 42, 255)))
        .child(swatch_chip("黑曜", Color::from_rgba8(18, 22, 33, 255), Color::WHITE))
        .child(swatch_chip("钴蓝", Color::from_rgba8(37, 99, 235, 255), Color::WHITE))
        .child(swatch_chip(
            "暖杏",
            Color::from_rgba8(251, 146, 60, 255),
            Color::WHITE,
        ));

    let desc = Text::new("自带黑白反差、强调蓝与暖色点缀，点右上角胶囊可随时试看深浅两套风格。")
        .size(12.5)
        .color(pal.muted)
        .wrap();

    card.child(header).child(swatches).child(desc)
}

fn swatch_chip(label: &str, bg: Color, fg: Color) -> Div {
    col()
        .width(0.0)
        .min_width(0.0)
        .flex_grow(1.0)
        .height(54.0)
        .align(Align::Center)
        .justify(Justify::Center)
        .radius(13.0)
        .bg(bg)
        .border(1.0, Color::from_rgba8(15, 23, 42, 24))
        .child(Text::new(label).size(12.0).semibold().color(fg))
}

fn build_summary_ring_card(theme: &DesignTheme) -> BentoCard {
    let card = BentoCard::new(theme, BentoTone::Subtle).justify(Justify::SpaceBetween);
    let pal = card.palette();

    let header = row()
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .child(Text::new("页面拼装效率").size(14.0).semibold().color(pal.title))
        .child(bento_pill_tag("即拿即用", pal.tag_bg, pal.tag_fg, None));

    let gauge_box = col()
        .width(114.0)
        .height(114.0)
        .flex_shrink(0.0)
        .child(prism_kit::ring_gauge(
            theme,
            &RingGaugeProps {
                title: None,
                subtitle: "开箱可用",
                ratio: 0.96,
                size_px: 112.0,
                thickness_px: 10.0,
                accent: Some(Color::from_rgba8(37, 99, 235, 255)),
            },
        ));

    let bullet_list = col()
        .width(0.0)
        .min_width(0.0)
        .flex_grow(1.0)
        .justify(Justify::Center)
        .gap(10.0)
        .child(check_line("统一 22px 大圆角与 14px 槽宽", pal.title, pal.accent))
        .child(check_line("数字、折线、柱状图直接套用", pal.title, pal.accent))
        .child(check_line("自动换行避让，缩放始终工整", pal.title, pal.accent));

    let body = row()
        .flex_grow(1.0)
        .align(Align::Center)
        .gap(14.0)
        .child(gauge_box)
        .child(bullet_list);

    card.child(header).child(body)
}

fn check_line(text: &str, fg: Color, accent: Color) -> Div {
    row()
        .align(Align::Center)
        .gap(7.0)
        .child(kit_icon(KitIcon::Check, 13.0, accent))
        .child(Text::new(text).size(12.5).color(fg).wrap())
}
