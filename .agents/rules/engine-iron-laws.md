# Prism-Desk 引擎核心开发铁律（Project Iron Laws）

> 本文件提炼自项目总规范 `gpu_engine_project_spec.md`，作为 `prism-desk` 仓库所有代码演进与架构评审不可逾越的强约束红线。

---

## 铁律 1：严格单向依赖红线（防代码腐烂第一定律）

- **唯一合法依赖流向**：
  `prism-math` (L0) $\rightarrow$ `prism-platform-win32` / `prism-renderer-d3d11` (L1) $\rightarrow$ `prism-core` / `prism-webview-bridge` (L2) $\rightarrow$ `prism-kit` (L3) $\rightarrow$ `apps/*`。
- **绝对禁止**：
  1. `prism-math`、`prism-core`、`prism-kit` 与 `apps/*` 中**严禁**引入 `windows` / `windows-sys` 或暴露任何 `HWND`、`WPARAM`、`LPARAM`、`ID3D11*` 等平台原生句柄类型；
  2. `prism-renderer-d3d11` 中**严禁**出现任何上层 UI 控件或交互状态概念（如 `Button`、`TextInput`、`HoverState`），它只接收扁平无状态的 `ScenePrimitiveList` 进行合批绘制；
  3. 严禁使用面向对象深层继承模拟控件，UI 组件一律采用**纯数据状态 + 声明式组合函数**构建。

---

## 铁律 2：「6 大原子原语」冻结令与富内容逃生法则（防重复造浏览器）

- `prism-core/src/primitives/` **永久锁定为 6 个正交原子原语**：
  1. `Div`（Flex 容器 + 圆角/描边/阴影/背景 + 局部鼠标穿透开关 + 交互事件）
  2. `Text`（纯文本排版与省略号截断，严禁富文本流式混排）
  3. `TextInput`（单行纯文本输入、光标选区、剪贴板与底层 IME 候选框实时坐标上报）
  4. `VirtualList`（十万行级零内存抖动虚拟滚动容器）
  5. `ImageSvg`（位图纹理与轻量单/多色矢量图标光栅缓存）
  6. `ShaderCanvas`（底层顶点/实例高频直绘画布，专供实时波形、频谱与监控图）
- 新增业务组件（如按钮、胶囊切换器、开关、卡片、弹窗）必须在 `prism-kit` 或 `apps/*` 中由上述 6 个原语组合实现。
- **超纲即踢原则**：凡需求涉及 HTML/CSS 流式混排、Markdown 正文、LaTeX 公式、跨段自由框选、复杂多维图表或第三方登录页，一律通过 `prism-webview-bridge` 弹出独立窗口解决，**严禁在自研 GPU 核内手写富文本引擎或 HTML 解析器**。

---

## 铁律 3：混搭隔离与“用完即焚”生命周期铁律

- **严禁同窗子 HWND 镶嵌**：禁止将 WebView2 作为子窗口 `HWND` 镶嵌在自研 GPU 主窗口局部区域内，彻底规避 Airspace 遮挡、圆角黑刺、边缘拖拽果冻撕裂与双渲染管线字体发虚。
- **内存归零纪律**：富文档窗口必须以**按需独立顶层窗口 / 独立宿主子进程**拉起；主程序纯 GPU 态保持 **0 WebView 内存占用**，当用户关闭该富内容窗口或触发回收器（Reaper）时，必须彻底销毁相关宿主与子进程，常驻内存回落至纯净水位（`< 18 MB`）。

---

## 铁律 4：编译期双坐标隔离与物理像素网格对齐（消灭跨屏发虚）

- **禁止裸浮点数坐标**：引擎核心严禁使用裸 `f32` 传递尺寸与坐标，必须通过编译期强类型 `LogicalPx(pub f32)`、`PhysicalPx(pub f32)` 与 `ScaleFactor(pub f32)` 严格区分逻辑布局坐标与物理光栅坐标。
- **物理像素整数对齐（Pixel Snapping）**：在布局树转换为 GPU 图元的最终出口，所有矩形边界、1px 描边线宽与文字基线坐标必须结合当前显示器 `ScaleFactor` 对齐至整数物理像素网格（`snap_to_pixel`），确保在 `125% / 150% / 175%` 非整数缩放屏上刀锋般锐利。

---

## 铁律 5：帧预算、按需休眠与极致包体硬指标（量化 SLA）

1. **事件驱动零空转**：无输入事件且所有弹簧动画均已收敛（`is_settled() == true`）时，主消息泵必须通过 `WaitMessage` 完全阻塞挂起，**静止状态下 CPU 与 GPU 占用率必须严格为 `0.0%`**。
2. **合批红线与帧耗时预算**：常规桌面界面单帧 GPU DrawCall **不得超过 4 次**；主线程单帧（事件处理 + Flexbox 布局 + 图元生成）耗时预算 **≤ 1.5 ms**。
3. **二进制瘦身红线**：Release 单文件免依赖 `.exe` 体积必须严格控制在 **`≤ 3.0 MB`**（目标 `< 2.5 MB`）。严禁引入 `wgpu`、全量 `tokio`、`regex` 大词表等重型传递依赖。

---

## 铁律 6：Windows 真实野生环境五大出厂门禁

1. **设备丢失自愈**：遭遇 `DXGI_ERROR_DEVICE_REMOVED` / `DXGI_ERROR_DEVICE_RESET` 时自动重建 D3D11 设备、交换链与字形图集并无缝恢复画面；
2. **软光栅兜底**：硬件显卡不可用或设置 `PRISM_FORCE_WARP=1` 时自动降级至 `D3D_DRIVER_TYPE_WARP` 且全部 Shader 与透明合成正常工作；
3. **Win10 / Win11 双路径一致**：Win11 启用原生 DWM 圆角与阴影，Win10 降级路径下通过透明合成 + SDF 自绘圆角阴影实现无黑框一致体验；
4. **跨屏动态热拖拽**：响应 `WM_DPICHANGED` 动态更新 `ScaleFactor`，窗口尺寸平滑过渡且 DirectWrite 字形按新物理像素密度即时重栅格化；
5. **真实中文输入法跟随**：接管 `WM_IME_STARTCOMPOSITION` / `WM_IME_COMPOSITION` / `WM_CHAR`，调用 `ImmSetCompositionWindow` 将候选词框精准锚定在当前输入框光标正下方。

---

## 铁律 7：物理动效与色彩美学基线

- **全弹簧速度继承**：交互过渡默认采用二阶阻尼弹簧求解器驱动；动画中途打断、反向切换或高频连点时必须平滑继承当前瞬时速度 `velocity`，严禁坐标跳变。
- **线性空间混色与克制审美**：Shader 内半透明混合、柔和阴影衰减与颜色插值一律在 **Linear RGB + Premultiplied Alpha** 空间内计算后再输出；界面严格遵循 `ui-aesthetic-baseline`（内置 `nordic-frost` 与 `ink-night` 双主题，优先现代黑体 `Noto Sans SC` / `HarmonyOS Sans SC` / `MiSans`，拒绝强毛玻璃与高饱和霓虹光污染）。

---

## 铁律 8：模块正交、零循环依赖与单文件行数红线

- **零循环依赖（Crate 级与模块级双层 DAG）**：
  - Crate 间严守单向 DAG：`prism-math` $\rightarrow$ `prism-platform-win32` / `prism-renderer-d3d11` $\rightarrow$ `prism-core` $\rightarrow$ `prism-kit` $\rightarrow$ `apps/*`（`prism-webview-bridge` 作为 L2 独立旁路，仅依赖 `prism-math` 与 `prism-platform-win32`）。
  - **同 Crate 内子模块同样严守单向分层**：底层纯数据/契约模块 $\rightarrow$ 独立功能叶模块 $\rightarrow$ 顶层 `lib.rs` / `mod.rs` 门面组装；**兄弟叶模块之间严禁相互 `use` 形成网状或循环耦合**。
- **严禁上帝文件（单文件行数硬红线）**：
  - 自 Stage 2 起，所有新增或拆分后的 `.rs` 源文件**业务代码目标 `<= 450` 行，含单测总行数硬红线 `<= 650` 行**。
  - 单一模块职责膨胀时必须按正交子域拆分为独立小文件，严禁堆砌上千行大文件。
