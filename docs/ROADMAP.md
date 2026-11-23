# Prism-Desk 阶段存档与后续路线图

> **当前存档基线**：`main` · `v1.16.0-transition-cartridges`（`b483481`）  
> **最高纲领**：参见根目录 [AGENTS.md](../AGENTS.md)（面向 AI 辅助开发的原生显卡桌面界面框架，舍弃迁就人类手写的黑盒包袱，专攻高上限图形细节）。

---

## 已打穿的基线能力（v1.0 – v1.16.0）

- **纯 GPU 渲染底座**：D3D11 + DirectWrite + DirectComposition + Taffy，Release 零第三方 DLL，高刷流畅，静止 `0.0%` Idle CPU。
- **可插拔材质 & 转场卡带槽（`v1.14.0` / `v1.16.0`）**：`MaterialId` + `MaterialAttachment` + `Div::material` / `ShaderCanvas::material` + 统一全屏转场卡槽（0.00 px 零位移），支持 Debug 热重载与 Release 离线 DXBC 预编译。
- **重度富文本与公式可选包（`v1.15.0`）**：独立 `crates/prism-typst`（Apache-2.0 纯 Rust `typst 0.15.1`，热增量重排 `~3.3 ms`，可与 GPU 光学折射同帧融合，彻底摆脱 WebView）。
- **视觉实验室**：液态光追与 2D 流体/液桥、`style_showcase` 四合一展厅（便当盒 / 3D 体积光极光 + 15k 太阳风 + WASAPI 声波 / 宣纸水墨 / 3D 磁流体）。

---

## 下一阶段施工队列（按确认顺序推进）

### 里程碑 A（原第 2 项）：卡槽第二期 — 通用离屏双缓冲画板 & Compute 通道
- **目标**：把“需要记住上一帧物理状态”的 2D 模拟（双缓冲 Ping-Pong 纹理）与万级粒子/通用物理计算（Compute Shader `cs_5_0`）也抽成通用可插拔卡槽，将计算结果纹理直接绑定到材质卡带的扩展纹理槽（`t3+`），让火焰、烟雾、雪花、定制粒子场全部零改引擎底层。
- **硬底线**：不破坏现有 `fluid_sim` / `solar_wind`，未启用时 `0` 显存/算力开销，Release 照旧 `0` 第三方 DLL，WARP/FL11 优雅降级。

### 里程碑 B（原第 3 项）：常规桌面交互地基与 `prism-typst` 实用化
- **B1 · 系统级交互补齐**：Windows 原生中文 IME 输入法候选框跟随光标、Tab 焦点环与全局/局部快捷键路由、文件拖入窗口（`WM_DROPFILES`）。
- **B2 · 显式基础业务件与高性能列表**：补齐 `Dropdown`、`Tooltip`、`Toast`、`Modal`、`TreeView` 与增强版虚拟滚动列表/数据表（坚持显式透明原语风格）。
- **B3 · `prism-typst` 实用化**：长文档自动竖向切片（绕开 `2048 px` 图集上限）+ Typst Frame 文字坐标映射支持鼠标划词复制。

---

## 暂挂待对齐事项

### 里程碑 C（原第 1 项）：AI 视觉自检闭环 & 设计参考蓝本（Template-as-Skill）
- **状态**：待用户明确“设计参考蓝本”的具体呈现形态与使用方式后再立项推进。

### 里程碑 D（原第 4 项）：顶层 `README.md` 开源/作品集门面收口
- **状态**：待 A、B 阶段核心能力收齐后统一打磨。
