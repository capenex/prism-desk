# Prism-Desk Stage 1 (`v0.2`) 零冲突多 Agent 工作流与对照实验执行规范

> **关联蓝图 ID**：`prism-stage1-v0-2-rendering`  
> **编排器面板同步路径**：`C:\Users\capen\.gemini\antigravity\sidecar_data\swarm-orchestrator\orchestrator\data\blueprints\prism-stage1-v0.2-rendering.json`  
> **仓库归档蓝图路径**：`E:\antigravity\prism-desk\.agents\swarms\stage1-v0.2-rendering.blueprint.json`  
> **基准对照实验**：Exp-001（`v0.1.0-mvp`，基线 Commit `41f84ae`）$\rightarrow$ Exp-002（`v0.2.0-stage1` 核心渲染管线升级）

---

## 一、设计动机：从 Exp-001 病理复盘到零冲突低水位编排

在 `v0.1.0-mvp`（Exp-001）研发周期中，虽然多 Agent 协作成功交付了纯原生 Win32 + D3D11/DirectComposition 引擎基线，但遥测账本暴露出两类典型反模式：

1. **全能型长寿节点导致上下文雪崩**：`engine-fixer`（峰值 **`351.2k`**）与 `mvp-crash-fixer`（峰值 **`279.0k`**）同时承担了「跨多 Crate 源码通读 + 崩溃转储取证 + 核心算法重构 + 整文件覆盖写入 + 多轮实机编译压测」，上下文突破 `200k` 警戒线后不仅推高单轮加权 Token 成本，还加剧了长程注意力稀释。
2. **并行 `workspace:"share"` 的隐式合并雷区**：在 Rust Cargo Workspace 架构下，若两个并行 `share` 分支同时向根 `Cargo.toml` 添加 `windows` 特性（如 `Win32_Graphics_Imaging` 与 DirectWrite 扩展接口），或同时在 `crates/prism-renderer-d3d11/src/lib.rs` 中注册 `pub mod` 与公共类型，下游合并阶段将 **100% 触发 Git 文本冲突与 `Cargo.lock` 漂移**。

为此，Stage 1（`v0.2`：**逐字形缓存 + `Segoe UI Emoji` 彩色字形 + Win32 WIC 原生图片解码 + 零依赖轻量 SVG 光栅化**）正式确立 **5 条量化编排铁律**：

- **铁律 A（单节点上下文红线）**：常规节点软上限 **`<= 100k`**、硬上限 **`<= 120k`**（全流程绝对禁止出现 `> 150k` 节点）；探索与契约节点限制在 **`<= 60k`**。
- **铁律 B（Phase 0 契约前置消解冲突）**：所有涉及 `Cargo.toml`、`Cargo.lock`、跨轨数据契约及 `lib.rs` 模块树挂载的变更，必须在并行扇出前由单节点 `stage1-contract-prep` 一次性落盘提交，并在提交后**立即 `kill` 回收**。
- **铁律 C（并行轨道文件集合严格正交）**：Phase 1 并行 `share` 作者的允许修改文件集合必须满足数学正交 **`Files(Track A) ∩ Files(Track B) = ∅`**。
- **铁律 D（严禁存量源码整篇重写 & 先合入后销毁）**：对 `text_engine.rs`、`batcher.rs` 等存量文件强制采用 `edit_file` 局部补丁；`workspace:"share"` 节点在 `stage1-integrator` 完成 `git merge` 落盘前**绝对禁止 `kill`**（防止隔离工作区连带分支丢失）。
- **铁律 E（只读门禁隔离与脚本化遥测）**：验收官 `stage1-verifier` 严禁修改业务源码或直接用 `read_file` 读取 `.jsonl` 原始对话轨迹，必须通过 `telemetry.mjs` 脚本化提取 `exp-002-v0.2-stage1-telemetry.json`。

---

## 二、Stage 1 (`v0.2`) 架构范围与引擎铁律对齐

所有节点在编码与验收时必须无条件服从 `.agents/rules/engine-iron-laws.md` 的 7 条引擎铁律：

| 维度 | Stage 1 (`v0.2`) 升级内容 | 不可逾越的架构铁律与量化 SLA |
| :--- | :--- | :--- |
| **单向依赖红线** | WIC 解码与 DirectWrite 逐字形/彩色字形全部封装于 L1 `prism-renderer-d3d11` | `prism-math` / `prism-core` / `prism-kit` / `apps/*` **0 `windows` 依赖、0 原生句柄泄漏** |
| **原子原语冻结** | 升级原语 2 `Text` 底层缓存效率与原语 5 `ImageSvg`（接入编码图片与内联 SVG） | 严守 **6 大正交原子原语冻结令**，严禁引入 HTML/CSS 富文本流式混排 |
| **逐字形缓存与 Emoji** | 从整行字符串光栅重构为 `(font_face_id, font_size_tenths, glyph_id, subpixel_bin, is_color)` 逐字形缓存 + `Segoe UI Emoji` 彩色字形 | **10,000+ 字符占 `2048x2048` Atlas `< 5%`**；动态跳变遥测数字热身后 **0 新增纹理分配** |
| **WIC 位图与轻量 SVG** | 纯 Win32 `IWICImagingFactory` 解码 PNG/JPEG/WebP/BMP/ICO 为 Premultiplied RGBA8 + 零外部依赖轻量 SVG 路径光栅器 | `objdump -p` 验证 **0 第三方 C/C++ DLL**；半透明边缘在线性预乘空间零黑边 |
| **包体、合批与休眠** | 全窗口文字、彩色 Emoji、WIC 位图与光栅化 SVG 统一汇入共享 Atlas Instanced 管线 | Release 单文件目标 **`<= 1.2 MB`**（硬红线 **`<= 3.0 MB`**）；常规帧 **`DrawCalls <= 4`**；静止 **`0.0%` CPU** |

---

## 三、零冲突 5 阶段 DAG 拓扑（Mermaid 视图）

```mermaid
flowchart LR
    Coord["Coordinator<br/>总指挥·阶段闸门<br/>inherit | < 50k"]
    Prep["Phase 0: stage1-contract-prep<br/>Cargo特性 + 契约桩 + 空模块挂载<br/>inherit | <= 60k (提交后立即 kill)"]

    subgraph ParallelShare["Phase 1: 正交双轨并行开发 · Files(A) ∩ Files(B) = ∅"]
        direction TB
        TrackA["Track A: glyph-cache-author<br/>逐字形缓存 + Segoe UI Emoji + Shader<br/>share | <= 120k"]
        TrackB["Track B: wic-svg-author<br/>Win32 WIC 解码 + 轻量 SVG 光栅器<br/>share | <= 120k"]
    end

    Integ["Phase 2: stage1-integrator<br/>双轨零冲突 Merge + Atlas/Batcher/MVP 串联<br/>merge (inherit) | <= 100k"]
    Verif["Phase 3: stage1-verifier<br/>七重门禁实测 + Exp-002 对照遥测<br/>verifier (inherit) | <= 80k"]

    Coord -->|"1. 派发契约预置"| Prep
    Prep -->|"2a. 基线 Commit 就绪·扇出"| TrackA
    Prep -->|"2b. 基线 Commit 就绪·扇出"| TrackB
    TrackA -->|"3a. 分支 Commit 交接"| Integ
    TrackB -->|"3b. 分支 Commit 交接"| Integ
    Integ -->|"4. 释放进程锁编译·集成提测"| Verif
    Verif -.->|"门禁未过打回修复 (maxLoops=2)"| Integ
```

> [!IMPORTANT]
> **生命周期关键闸门**：
> 1. `stage1-contract-prep` 完成基线 Commit 后由 `coordinator` **立即 `kill`**，确保 Phase 1 启动时主工作区 `git status` 100% 干净；
> 2. `glyph-cache-author` 与 `wic-svg-author` 使用 `workspace:"share"`，必须在 **`stage1-integrator` 完成 `git merge` 将两路提交合入主分支之后**，方可由 `coordinator` 执行 `kill` 清理隔离工作区！

---

## 四、节点职责、跨轨契约与文件独占矩阵

### 4.1 关键工程巧思：如何让 Track B 不碰 `lib.rs` 也能原生跑 `cargo test`？

在 Rust 中，若新建的 `wic_image.rs` 与 `svg_raster.rs` 未在 `crates/prism-renderer-d3d11/src/lib.rs` 中声明 `pub mod`，Track B 在隔离工作区执行 `cargo test -p prism-renderer-d3d11` 将无法编译新模块；反之若让 Track B 自行修改 `lib.rs`，又可能与上下游产生改动重叠。

**解决方案**：在 **Phase 0（`stage1-contract-prep`）** 一次性完成以下三件事并固化为基线 Commit：
1. 在根 `Cargo.toml` 的 `[workspace.dependencies.windows]` 中开启 `"Win32_Graphics_Imaging"`（经 `cargo check` 验证 `IWICImagingFactory`、`IWICStream`、`IWICFormatConverter` 与 DirectWrite 彩色字形接口全部就绪）；
2. 新建 `crates/prism-renderer-d3d11/src/stage1_contract.rs`，冻结两轨共享的纯数据契约：
   - `GlyphCacheKey { font_face_id: u32, font_size_tenths: u16, glyph_id: u16, subpixel_bin: u8, is_color: bool }`（`to_atlas_key()` 带高位命名空间掩码 `0x8000_0000_0000_0000`，彻底杜绝与位图/SVG `cache_key` 哈希碰撞）；
   - `AtlasSamplingMode`（`GrayscaleMask = 0`、`StraightRgba = 1`、`PremultipliedRgba = 2`）：显式对齐 `textured_glyph.hlsl` 的 `input.params.x` 与 WIC/SVG 的 `Premultiplied RGBA8` 输出，**防止 Shader 对已预乘纹素二次乘 `tex.a` 导致图标半透明边缘发黑**；
   - `PositionedGlyph`、`DecodedPremulImage` 与 `SvgRasterSpec`；
3. 预创建 3 行文档注释桩文件 `src/wic_image.rs` 与 `src/svg_raster.rs`，并在 `src/lib.rs` 顶部写入 `pub mod stage1_contract; pub mod wic_image; pub mod svg_raster;`。如此一来，Phase 1 双轨在各自 `share` 分支中均拥有完整可编译可单测的 Cargo 环境，且改动文件集 100% 正交！

### 4.2 全流程文件独占矩阵（Ownership & Exclusivity Matrix）

| 阶段 | 节点名称 (`name`) | 角色 / 工作区 | 峰值上下文红线 | 唯一允许写入的文件集合 | 严禁触碰边界 |
| :--- | :--- | :--- | :---: | :--- | :--- |
| **Coordinator** | `coordinator` | `coordinator` / `inherit` | **`< 50k`** | *无（纯看板调度与阶段闸门控制）* | 全部业务源码与配置文件 |
| **Phase 0** | `stage1-contract-prep` | `worker` / `inherit` | **`<= 60k`** | `Cargo.toml`、`Cargo.lock`、`crates/prism-renderer-d3d11/Cargo.toml`、`crates/prism-renderer-d3d11/src/{lib.rs, stage1_contract.rs, wic_image.rs(桩), svg_raster.rs(桩)}` | `text_engine.rs`、`textured_glyph.hlsl`、`atlas.rs`、`batcher.rs`、`prism-core`、`apps/*` |
| **Phase 1 · Track A** | `glyph-cache-author` | `worker` / `share` | **`<= 120k`** | `crates/prism-renderer-d3d11/src/text_engine.rs`、`crates/prism-renderer-d3d11/shaders/textured_glyph.hlsl` | `Cargo.toml`、`lib.rs`、`stage1_contract.rs`、`wic_image.rs`、`svg_raster.rs`、`atlas.rs`、`batcher.rs` |
| **Phase 1 · Track B** | `wic-svg-author` | `worker` / `share` | **`<= 120k`** | `crates/prism-renderer-d3d11/src/wic_image.rs`、`crates/prism-renderer-d3d11/src/svg_raster.rs` | `Cargo.toml`、`lib.rs`、`stage1_contract.rs`、`text_engine.rs`、`textured_glyph.hlsl`、`atlas.rs`、`batcher.rs` |
| **Phase 2** | `stage1-integrator` | `merge` / `inherit` | **`<= 100k`** | 双轨 `git merge` + `crates/prism-renderer-d3d11/src/{atlas.rs, batcher.rs, lib.rs}`、`crates/prism-core/src/primitives/image_svg.rs`、`apps/prism-mvp/src/main.rs` | 除非修复集成接口签名，否则不重写 Track A/B 核心算法；严禁跨层泄露 `windows` 类型 |
| **Phase 3** | `stage1-verifier` | `verifier` / `inherit` | **`<= 80k`** | 仅实验遥测产物：`docs/experiments/exp-002-v0.2-stage1-telemetry.json`（及脚本临时抓图 `scripts/mvp_capture.png`） | **严禁修改任何 `.rs` / `.hlsl` / `Cargo.toml` 或抢锁重编** |

**正交性校验**：
$$\text{Files}(\text{Track A}) \cap \text{Files}(\text{Track B}) = \{\text{text\_engine.rs}, \text{textured\_glyph.hlsl}\} \cap \{\text{wic\_image.rs}, \text{svg\_raster.rs}\} = \varnothing$$

---

## 五、各阶段关键执行动作与防踩坑清单

### Phase 0：`stage1-contract-prep`
- 将 `D:\ds workspace\tools\w64devkit\bin` 注入当前命令会话 `$env:PATH`。
- 验证 `windows = "0.62.2"` 下 `Win32_Graphics_Imaging` 与 `Win32_Graphics_DirectWrite`（`IDWriteFactory2` / `IDWriteFactory4` / `IDWriteGlyphRunAnalysis`）编译探针通过，确保零新增第三方重型依赖。
- 提交 `chore(stage1): lock v0.2 Cargo features and rendering contracts` 后立即汇报 `@coordinator` 并被 `kill`。

### Phase 1 Track A：`glyph-cache-author`
- 保留或兼容现有文本测量接口，重构字形光栅通路为 `IDWriteTextLayout` 字形运行拆解 + 单字形最小包围盒缓存（`GlyphCacheKey`）。
- 针对 Emoji 码位区间挂载 `Segoe UI Emoji`，通过 `TranslateColorGlyphRun` 拆解多层彩色矢量字形（或 RGBA 彩色字形层）并直接写入同一 `GlyphTextureAtlas`。
- 更新 `textured_glyph.hlsl` 支持 `params.x` 三态采样（`0.0` 灰阶覆盖率 + 字干感知 Gamma 补偿；`1.0` Straight sRGB RGBA；`2.0` Premultiplied sRGB RGBA 精确转线性预乘）。
- 单测硬指标：10,000+ 字符在 `2048x2048` Atlas 占用率 `< 5%`；1,000 帧动态数字刷新热身后 `0` 新增 Atlas 分配。

### Phase 1 Track B：`wic-svg-author`
- `wic_image.rs`：纯 COM 调用 `CLSID_WICImagingFactory`（妥善处理线程已处于 STA/MTA 的 `RPC_E_CHANGED_MODE` 状态），支持内存切片 `&[u8]` 与路径解码 PNG / JPEG / WebP / BMP / ICO，经 `IWICFormatConverter` 统一产出标准 `Premultiplied RGBA8`（若底层为 `32bppPBGRA` 则原位交换 B/R 通道）。
- `svg_raster.rs`：零第三方 C/C++ DLL 实现轻量图标级 SVG 解析与超采样抗锯齿光栅器（支持 `viewBox`、`<path d="M/L/H/V/C/Q/S/T/A/Z">`、`<rect>`、`<circle>`、`<polyline>`、`<line>`、`fill`、`stroke`、`stroke-width` 与 `currentColor` / `tint_override`），输出 `DecodedPremulImage`。
- 单测覆盖损坏字节流防崩溃、半透明像素预乘不变量 `rgb <= a`、多倍率（`1.0x / 1.5x / 2.0x`）SVG 矢量边缘平滑度。

### Phase 2：`stage1-integrator`
- 先在主工作区合入 Track A 与 Track B 分支，确认 0 冲突落盘后供 `@coordinator` 安全回收两个 `share` 节点。
- 串联 `atlas.rs`、`batcher.rs`、`lib.rs`、`prism-core/src/primitives/image_svg.rs` 及 `apps/prism-mvp/src/main.rs` Stage 1 验收展示舱。
- **防文件锁死命令**：每次执行 `cargo build --release` 前必须先执行：
  ```powershell
  Stop-Process -Name prism-mvp -Force -ErrorAction SilentlyContinue
  ```
- 编译与全量单测通过后直接 `@stage1-verifier`（点对点交接，不唤醒 `@coordinator`）。

### Phase 3：`stage1-verifier`
- 依次执行静态依赖边界检查、`cargo test --workspace`、`objdump -p` 零第三方 DLL 校验、`.exe` 体积核查（目标 `<= 1.2 MB`，红线 `<= 3.0 MB`）、`scripts/verify_mvp.ps1` 实机五大门禁（静止 `0.0%` CPU、WARP 软光栅兜底、`PrintWindow(2)` 抓图目视核验）、`DrawCalls <= 4` 与 `F12` 图集 `< 5%` 核验。
- 调用 `E:/antigravity/swarm_orchestrator/sidecars/orchestrator/lib/telemetry.mjs` 导出 `docs/experiments/exp-002-v0.2-stage1-telemetry.json`，输出 Exp-001 vs Exp-002 对照结论并 `@coordinator` 收口。

---

## 六、Exp-001 (`v0.1`) vs Exp-002 (`v0.2`) 对照实验指标矩阵

Stage 1 不仅是渲染内核升级，更是对「零冲突正交分片 + 低水位生命周期管控」工作流的严格对照实验（Exp-002）：

| 实验观测指标 | Exp-001 基线 (`v0.1-mvp` 冻结实测) | Exp-002 目标 (`v0.2-stage1` 验收准绳) | 改进机制来源 |
| :--- | :--- | :--- | :--- |
| **节点规模与总加权消耗** | `18` 个 Agent / `678` 轮 / `24.48M wTok`（缓存命中率 `93.14%`，较单 Agent 省 `75.45%`） | **精简为 `6` 个高内聚节点（5 层 DAG），协调税 `< 22%`，缓存命中率 `>= 92%`** | 按阶段闸门线性+双轨正交编排，杜绝冗余广播唤醒 |
| **单节点最高峰值上下文** | 终态 `373.9k` (`mvp-crash-fixer` 中期 `279.0k`) / `351.2k` (`engine-fixer`) | **全节点硬红线 `<= 120k`**（目标主集中在 `50k ~ 110k` 健康区） | 拆分契约预置/双轨实现/集成/验收，禁止四合一长寿节点 |
| **超警戒水位 (`>150k`) 节点数** | `2` 个重度膨胀节点 | **`0` 个** | Phase 0 即用即焚 + 存量文件局部 `edit_file` + 禁读 `.jsonl` |
| **并行分支 Git 合并冲突数** | 串行抢锁或存在共享配置碰撞风险 | **`0` 次冲突（100% 自动快进/正交合并）** | Phase 0 预锁 `Cargo.toml` / `stage1_contract.rs` / `lib.rs` 空模块桩 |
| **动态文本图集空间效率** | 整行字符串缓存，动态遥测易高频消耗图集纹素 | **10,000+ 字符占 `2048x2048` `< 5%`**；动态数字 **0 新增分配** | `(font_face_id, size, glyph_id, subpixel_bin)` 逐字形复用 |
| **图像与矢量格式能力** | 仅原始 RGBA 数组与手写几何图标枚举 | **原生 PNG/JPEG/WebP/BMP/ICO + 彩色 Emoji + 轻量 SVG 光栅** | Win32 `IWICImagingFactory` + DirectWrite 彩色层 + 纯 Rust/D2D SVG |
| **Release 单文件体积与依赖** | `< 1.0 MB`，0 第三方 DLL | **目标 `<= 1.2 MB`（红线 `<= 3.0 MB`），0 第三方 C/C++ DLL** | 复用 OS 内置 `windowscodecs.dll` / `dwrite.dll`，零重型外部库 |
| **单帧合批与静止功耗** | 常规帧 `<= 4 DrawCalls`，静止 `0.0%` CPU | **常规帧严格 `<= 4 DrawCalls`，静止 `0.0%` CPU** | 灰阶字形、彩色 Emoji、WIC 位图与光栅 SVG 共享同一 Atlas 批次 |

---

## 七、Swarm Orchestrator 蓝图验证与启动方式

1. **可视化面板直接加载**：打开 Antigravity 右侧 **Swarm Orchestrator** 面板，在顶部蓝图下拉框选择 **「Prism-Desk Stage 1 (v0.2 渲染管线升级)」**（ID：`prism-stage1-v0-2-rendering`，带 `自定义` 徽标），即可查看完整 5 层 Origami Fold DAG 拓扑、节点专属注意力边界与闭环打回连线。
2. **双模式一键编译执行**：
   - **Native Swarm 模式（推荐）**：在编排器面板点击生成 Swarm 调度指令并发送给主会话 `@coordinator`，按 Phase 0 $\rightarrow$ Phase 1 (A/B Share) $\rightarrow$ Phase 2 (Merge) $\rightarrow$ Phase 3 (Verify) 反应式推进；
   - **`run_workflow` 脚本模式**：亦可通过 `/api/compile` 或 `/api/export` 直接编译为分层 `parallel(...)` Python 编排脚本自动执行。
