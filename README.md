# Prism-Desk

> **AI-First Pure-GPU Windows Desktop UI Framework** · 面向 AI 辅助开发的原生显卡桌面界面框架

**Prism-Desk** 抛弃浏览器内核，直接基于 **Direct3D 11 + DirectWrite + DirectComposition + Taffy** 构建轻量、高性能、图形上限极高的原生 Windows 桌面应用。

- **AI-First 显式原语（Explicit Primitives）**：拒绝为了迁就手写而设计的隐式魔法与层叠黑盒，全引擎仅维护 6 大正交声明式原子原语（`Div`、`Text`、`TextInput`、`VirtualList`、`ImageSvg`、`ShaderCanvas`），让人类与 AI 都能零歧义生成和魔改复杂界面。
- **零第三方运行时 DLL（Zero 3rd-Party DLLs）**：Release 构建静态预编译着色器字节码（DXBC），零 `d3dcompiler_47.dll`、零 `shcore.dll`、零 `comdlg32.dll`、零 WebView2 常驻内存。
- **事件驱动 0.0% 空闲 CPU**：二阶阻尼弹簧或动画收敛后自动回退 `WaitMessage` 休眠；需要动效时无缝锁步 DXGI VSync。
- **可插拔 HLSL 材质卡带槽（Pluggable HLSL Material Cartridges）**：通过 `Div::material(...)` / `ShaderCanvas::material(...)` 一行挂载自定义像素着色器、实时背景折射、物理场 PDE 或离屏 Compute Pass；开发期支持 `PRISM_SHADER_HOT_RELOAD=1` 实时热重载。
- **按需扩展能力**：通过 Cargo Feature 可选开启 `typst`（纯内存 Typst 文档/公式排版引擎）或 `webview`（按需即开即毁的临时富排版 WebView2 逃生舱）。

---

## 快速开始（Quickstart）

### 方式 1：在外部项目中引入 `prism-desk` 与 `prism-build`

`Cargo.toml`：

```toml
[package]
name = "my-prism-app"
version = "0.1.0"
edition = "2021"

[dependencies]
prism-desk = { git = "https://github.com/capenex/prism-desk", branch = "main" }
# 按需开启可选特性：
# prism-desk = { git = "https://github.com/capenex/prism-desk", branch = "main", features = ["typst"] }

[build-dependencies]
prism-build = { git = "https://github.com/capenex/prism-desk", branch = "main" }

[profile.release]
opt-level = "z"
lto = true
codegen-units = 1
panic = "abort"
strip = true
```

`build.rs`（一行嵌入 PerMonitorV2 高分屏清单，同时支持 MSVC 与 MinGW GNU）：

```rust
fn main() {
    prism_build::embed_windows_manifest_with_name("MyCompany.MyPrismApp");
}
```

`src/main.rs`：

```rust
#![windows_subsystem = "windows"]

use prism_desk::prelude::*;

struct HelloApp {
    clicks: u32,
}

impl PrismApplication for HelloApp {
    fn on_actions(&mut self, actions: &[DispatchedAction], _ctx: &mut UiContext, sink: &mut AppCommandSink) {
        for act in actions {
            match act.action_tag {
                1 => self.clicks += 1,
                2 => sink.window_commands.push(WindowCommand::Close),
                _ => {}
            }
        }
    }

    fn view(&mut self, ctx: &mut UiContext, _metrics: &EngineFrameMetrics) -> Element {
        let pal = ctx.palette();
        col()
            .width_full()
            .height_full()
            .bg(pal.bg_canvas)
            .padding_all(24.0)
            .gap(16.0)
            .child(
                surface_card(&pal)
                    .child(Text::new(format!("Clicks: {}", self.clicks)).size(22.0).bold().color(pal.text_primary))
                    .child(button(ctx, WidgetId::from_label("btn_inc"), 1, "点我 +1", None, ButtonVariant::Primary, false)),
            )
            .into()
    }
}

fn main() {
    let config = WindowConfig {
        title: "Hello Prism-Desk".into(),
        logical_width: 720.0,
        logical_height: 460.0,
        min_logical_width: 560.0,
        min_logical_height: 360.0,
        dark_mode: false,
    };
    let _ = run_app(config, HelloApp { clicks: 0 });
}
```

### 方式 2：运行内置独立模板与演示应用

```powershell
# 运行独立 Starter 模板
cargo run --release --manifest-path templates/starter/Cargo.toml

# 运行综合 GPU 引擎验收台（prism-mvp）
cargo run -p prism-mvp --release

# 运行 Prism-Kit 风格与视觉特效实验室（含液态玻璃、磁流体、极光、宣纸等）
cargo run -p prism-kit --example style_showcase --release
```

---

## AI-First 开发指南

本仓库随附一份面向各类 Coding Agent 的精炼规范文档：**[`PRISM_AI_GUIDE.md`](./PRISM_AI_GUIDE.md)**。

将 `PRISM_AI_GUIDE.md` 作为上下文规则或系统提示喂给 **Claude Code / Cursor / Antigravity / Windsurf** 等 AI 助手，即可让 AI 准确掌握：

- `prism_desk::prelude::*` 显式布局原语与无歧义组件组合范式
- `PrismApplication` 生命周期、弹簧动画与 `0.0%` 空闲休眠纪律
- `prism-build` 高分屏清单配置与零 DLL 发布门禁
- 自定义 HLSL 材质卡带（`#include "../material_prelude.hlsli"`）与离屏无头 PNG 视觉自验工作流

---

## Workspace Crates 总览

| Crate | 层级 | 职责说明 |
| :--- | :--- | :--- |
| `crates/prism-desk` | Facade | 面向外部应用的统一门面 crate，提供 `prelude` 与可选 `typst` / `webview` features |
| `crates/prism-build` | Build Helper | 零外部依赖的 Windows PerMonitorV2 清单嵌入构建辅助库（MSVC / MinGW GNU 通用） |
| `crates/prism-math` | L0 | 逻辑/物理像素类型、色彩空间转换、圆角/边距几何与二阶阻尼弹簧 |
| `crates/prism-platform-win32` | L1 | Win32 无边框窗口、DirectComposition 合成、IME、剪贴板、托盘、热键与 WASAPI 音频捕获 |
| `crates/prism-renderer-d3d11` | L1 | Direct3D 11 批处理渲染器、DirectWrite 文本引擎、图集缓存、可插拔 HLSL 材质槽与离屏渲染 |
| `crates/prism-core` | L2 | Taffy Flexbox 布局管线、6 大声明式原子原语、交互状态机、快捷键表与无头 PNG 验收驱动 |
| `crates/prism-kit` | L3 | 北欧冷雾 / 墨夜纯读设计系统、标准组件配方、数据表/树/图表及高级视觉特效实验室 |
| `crates/prism-typst` | Optional | 基于 Typst 的纯内存矢量/光栅学术公式与文档排版桥接（通过 `prism-desk` `typst` feature 启用） |
| `crates/prism-webview-bridge` | Optional | 零常驻、按需即开即毁的 WebView2 逃生舱窗口桥接（通过 `prism-desk` `webview` feature 启用） |
| `templates/starter` | Template | 可直接复制出仓库独立使用的最小化启动工程模板 |
| `apps/*` | Showcases | 内置参考应用：`prism-mvp`（验收台）、`lumina-md`（Markdown 阅读器）、`prism-agent`、`prism-spotlight` |

---

## 环境要求（Requirements）

- **操作系统**：Windows 10 (1809+) 或 Windows 11（x86_64）
- **Rust 工具链**：Rust 1.80+（支持 `x86_64-pc-windows-msvc` 或 `x86_64-pc-windows-gnu`）
  - **MSVC**：标准 Visual Studio Build Tools 即可，无需额外安装 DirectX SDK。
  - **MinGW GNU**：使用 w64devkit 或 MSYS2 MinGW64，并确保 `windres.exe` 位于 `PATH`（或通过 `WINDRES` 环境变量指定）。

---

## License

本项目基于 [MIT License](./LICENSE) 开源。
