//! Track A leaf: Built-in sample documents (showcase, RFC, math notes).

pub struct SampleDocSpec {
    pub id: &'static str,
    pub title: &'static str,
    pub content: &'static str,
}

pub fn builtin_samples() -> &'static [SampleDocSpec] {
    &[
        SampleDocSpec {
            id: "showcase",
            title: "全功能排版与公式展示.md",
            content: "# Lumina MD · Prism-Desk 纯 GPU Markdown 阅读器\n\n\
> 「排版不是为了装饰文字，而是为了构建一条让思想无障碍流动的清晰通道。」\n\n\
## 1. 架构特性\n\n\
- [x] 纯 GPU 主窗口零 WebView2 常驻（0.0% 静止 CPU）\n\
- [x] 4 套经典阅读主题实时弹簧切换\n\
- [ ] 按需弹出独立精读窗（用完即焚 Reaper）\n\n\
> [!TIP]\n\
> 点击右上角「富排版精读」即可在独立无边框窗中完整渲染 KaTeX 公式与 GFM 表格。\n\n\
## 2. 数学公式与代码\n\n\
$$\n\\mathcal{L}(\\theta) = \\mathbb{E}[ -\\log p_\\theta(y \\mid x) ] + \\frac{\\lambda}{2} \\|\\theta\\|_2^2\n$$\n\n\
```rust\nfn main() {\n    println!(\"Lumina MD on Prism-Desk\");\n}\n```\n",
        },
        SampleDocSpec {
            id: "rfc",
            title: "系统架构 RFC.md",
            content: "# RFC-001：Lumina MD 混搭隔离架构\n\n\
## 背景\n\n主窗口严格遵守 6 大原子原语冻结令，不内嵌子 HWND。\n\n\
## 设计指标\n\n\
| 指标 | 目标值 | 说明 |\n| :--- | :--- | :--- |\n| 常驻内存 | < 18 MB | 纯 GPU 态 |\n| 帧预算 | <= 1.5 ms | 144Hz 滚动 |\n",
        },
    ]
}

pub fn default_sample_doc() -> &'static SampleDocSpec {
    &builtin_samples()[0]
}
