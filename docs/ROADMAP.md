# Prism-Desk 阶段存档与后续路线图

> **当前存档基线**：`main` · `v1.20.0-b3-typst-prod`  
> **最高纲领**：参见根目录 [AGENTS.md](../AGENTS.md)（面向 AI 辅助开发的原生显卡桌面界面框架，舍弃迁就人类手写的黑盒包袱，专攻高上限图形细节）。

---

## 已打穿的基线能力（v1.0 – v1.20.0）

- **纯 GPU 渲染底座**：D3D11 + DirectWrite + DirectComposition + Taffy，Release 零第三方 DLL，高刷流畅，静止 `0.0%` Idle CPU。
- **可插拔材质 & 转场卡带槽（`v1.14.0` / `v1.16.0`）**：`MaterialId` + `MaterialAttachment` + `Div::material` / `ShaderCanvas::material` + 统一全屏转场卡槽（0.00 px 零位移），支持 Debug 热重载与 Release 离线 DXBC 预编译。
- **卡槽第二期：通用离屏双缓冲画板 & Compute 通道（`v1.17.0` · 里程碑 A 完成）**：
  - `OffscreenSurfaceId` 统一绑定 `t3`/`t4`；支持 `ps_4_0` 懒加载 `RGBA16F` Ping-Pong 物理模拟（`shaders/passes/*.hlsl`）与 `FL_11_0` 守卫的 `cs_5_0` Compute Shader + 持久 `u1 RWStructuredBuffer`（`shaders/compute/*.hlsl`）；空闲自动释放（0 VRAM / 0 DC），支持 Debug 热重载与 0-DLL Release。
- **原生系统级桌面交互（`v1.18.0` · 里程碑 B1 完成）**：
  - 修复 Windows IMM32 `CFS_EXCLUDE` 候选框坐标覆盖并补齐离焦自动撤销预编辑（`WindowCommand::CancelIme`）；
  - `Tab` / `Shift+Tab` 双向键盘焦点环（放行 `Ctrl+Tab`）+ `Enter`/`Space` 激活 + 显式快捷键路由器 `ShortcutTable<A>`（输入态防裸键误触）；
  - 开箱即用 `WM_DROPFILES` 文件拖入（RAII `DragFinish` 守卫 + DPI 逻辑坐标转换）。
- **显式业务控件与虚拟化大数据组件（`v1.19.0` · 里程碑 B2 完成）**：
  - `prism-kit` 补齐 `Dropdown`（自动翻转 + `VirtualList`）、虚拟化 `TreeView` 目录树、虚拟化 `DataTable` 排序数据表，以及 `Modal` / `Toast` / `Tooltip` 统一 `&DesignTheme` 封装（浮层严守 `liquid_lens = 0` 防文字透穿）。
- **`prism-typst` 实用化收官（`v1.20.0` · 里程碑 B3 完成）**：
  - 独立可选包 `crates/prism-typst`（Apache-2.0 纯 Rust `typst 0.15.1`，热增量重排 `~3.3 ms`，彻底摆脱 WebView）；
  - 长文档自动竖向切片（`TypstTiledDocument` + `visible_tiles` 视口剔除，彻底绕开 `2048 px` 图集上限、跨片零缝隙）+ 递归 `Frame` 字形坐标映射与跨行/跨公式鼠标划词复制（`TypstSelectionState`）。
- **视觉实验室**：液态光追与 2D 流体/液桥、`style_showcase` 四合一展厅（便当盒 / 3D 体积光极光 + 15k 太阳风 + WASAPI 声波 / 宣纸水墨 / 3D 磁流体）。

---

## 待推进事项

### 里程碑 C（原第 1 项）：AI 视觉自检闭环 & 设计参考蓝本（Template-as-Skill）
- **状态**：待用户明确“设计参考蓝本”的具体呈现形态与使用方式后再立项推进。

### 里程碑 D（原第 4 项）：顶层 `README.md` 开源/作品集门面收口
- **状态**：所有核心底座（A + B1 + B2 + B3）已全部就绪，随时可启动。
