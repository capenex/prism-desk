# Prism-Desk 仓库级精神纲领与工程宪章

## 一、项目定位与最高精神纲领

**Prism-Desk** 是**面向 AI 辅助开发**的原生显卡桌面界面框架——抛弃浏览器内核转向纯 GPU 渲染（Direct3D 11 + DirectWrite + DirectComposition + Taffy），兼具轻量与高性能，**专攻开发图形细节更丰富的桌面应用**。

所有设计、编码与重构必须贯彻以下四条纲领：

1. **舍弃“迁就人类手写”的包袱，换取 AI 的高自由度与高上限**
   - 不为了减少人类打字量去引入隐式黑盒魔法（如隐式层叠继承、隐式响应式魔法、过度封装的阉割属性）；代码优先追求**显式、透明、无歧义、可预测**。
   - 把传统框架因“人类难手写”而藏起来的显卡重武器（自定义 HLSL 着色器、物理场 PDE、多通道离屏渲染、Compute Shader 粒子、实时跨层光学折射）直接敞开给应用层与 AI，追求游戏级图形上限，绝不退化成低上限的 Vibe Coding 玩具壳。
2. **轻量务实，不盲目死磕极限 1 MB**
   - 保持单文件轻巧即可（`1 MB` 与 `10 MB` 在实际交付中无本质区别），不再为抠几百 KB 自我阉割基础能力；继续严守 **Release 零第三方 DLL**（`0 d3dcompiler_47.dll` / `0 shcore.dll` / `0 comdlg32.dll`）、毫秒冷启动与静止 **`0.0%` Idle CPU**。
3. **新特效一律走「可插拔材质卡槽」，不再往核心渲染器硬焊**
   - 扩展新视觉特效时，优先编写独立 HLSL 材质卡带（`crates/prism-renderer-d3d11/shaders/materials/*.hlsl` 或外置 DXBC 字节码注入），通过 `Div::material(...)` / `ShaderCanvas::material(...)` 挂载；开发期用 Debug 热重载（`PRISM_SHADER_HOT_RELOAD=1`）迭代，发布期离线预编译为零 DLL 字节码。
   - 严禁继续往 `shaders/sdf_primitive.hlsl` 或 `WidgetFxMode` 枚举堆砌特定业务特效。
4. **底层纯粹，设计模板以「AI Skill / 参考蓝本」形态解耦**
   - 引擎与基础原语保持极简纯粹，不内置僵硬的黑盒整页模板；
   - 自动整页排版与审美收口交由 AI 完成，通用设计模板定位为**面向 AI 的参考蓝本（Skill）**：当用户未细说样式时，AI 参照蓝本用底层显式原语白盒拼出经得起推敲的整页界面，后续任意魔改零阻力。

---

## 二、架构层级铁律（Iron Laws）

- **L0 `prism-math`**：纯几何/色彩/物理像素与逻辑像素类型，零平台依赖。
- **L1 `prism-platform-win32` / `prism-renderer-d3d11`**：Win32/WASAPI/DComp 与 D3D11/DirectWrite 渲染底座；**严禁出现 UI 控件概念**（如 `Div`、按钮、主题语义）。
- **L2 `prism-core`**：显式布局引擎（Taffy）、基础图元、事件/焦点/合成器与无头截图驱动；**严禁直接依赖 `windows` 或 `ID3D11*` 类型**。
- **L3 `prism-kit` & `apps/*`**：语义设计系统、高级视觉实验室与桌面应用。

---

## 三、开发与提交红线

- **工具链**：支持 Windows `x86_64-pc-windows-msvc` 与 `x86_64-pc-windows-gnu`（MinGW-w64 / w64devkit）；GNU 工具链下请确保 `windres.exe` 与 `objdump.exe` 位于 `PATH` 中，或通过 `WINDRES` 环境变量指定路径。
- **反臃肿红线**：常规单源文件目标 `<= 450` 行、硬上限 `<= 650` 行；严禁循环依赖与同包叶模块网状互引；非测试代码 `0 .unwrap()`。
- **零 DLL 与无头验收**：
  - 提交前必过 `cargo clippy --workspace --lib -- -D warnings`、`cargo test --workspace`；
  - 涉及渲染或 UI 变更必须产出实机/无头 PNG 并经人工或主控 `read_file` 执行 UX Veto 验收；
  - Release 二进制 `objdump -p` 导入表必保 `0 d3dcompiler_47.dll`、`0 shcore.dll`、`0 comdlg32.dll`；
  - 严禁将 `*.mp4` 演示视频提交进仓库。
