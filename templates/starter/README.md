# Prism-Desk Starter Template

最小化的独立 Prism-Desk 桌面应用启动模板，开箱即带：

- 无边框自定义标题栏（拖拽区、双主题切换胶囊、最小化/最大化/关闭按钮）
- `prism-build` 一行嵌入 Windows PerMonitorV2 高分屏清单（兼容 MSVC 与 MinGW GNU）
- 二阶阻尼弹簧控件（`button`、`spring_switch`）与状态胶囊（`status_badge`）
- 一行挂载可插拔 HLSL 全息材质卡带（`MaterialAttachment::new(MaterialId::DEMO_HOLO)`）
- 命令行离屏截图验收入口（`--headless-png <output.png> [--dark]`）

## 在本仓库内直接运行

```powershell
cd templates/starter
cargo run --release
```

生成离屏视觉快照：

```powershell
cargo build --release
.\target\release\prism-starter.exe --headless-png preview.png
```

## 复制到外部独立仓库使用

1. 将整个 `templates/starter/` 目录复制到你的新项目路径。
2. 编辑 `Cargo.toml`，将本地路径依赖切换为 Git 依赖：

```toml
[dependencies]
prism-desk = { git = "https://github.com/capenex/prism-desk", branch = "main" }

[build-dependencies]
prism-build = { git = "https://github.com/capenex/prism-desk", branch = "main" }
```

3. 执行 `cargo run --release` 即可产出免依赖单文件 Windows 可执行程序。
