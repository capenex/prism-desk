# Prism-Desk Stage 2 (`v0.3`) 异构零冗余工作流 v2 规范与模型复盘

- **文档版本**：`workflow-v2`（Stage 2 `v0.3` 系统集成与组件人机工程）
- **蓝图定义**：[stage2-v0.3-system-io.blueprint.json](file:///E:/antigravity/prism-desk/.agents/swarms/stage2-v0.3-system-io.blueprint.json)（同步注册至 Orchestrator 活跃编排面板 `prism-stage2-v0.3-system-io.json`）
- **基线依据**：[exp-001-v0.1-mvp-postmortem.md](file:///E:/antigravity/prism-desk/docs/experiments/exp-001-v0.1-mvp-postmortem.md)（18 节点）与 [exp-002-v0.2-stage1-comparison.md](file:///E:/antigravity/prism-desk/docs/experiments/exp-002-v0.2-stage1-comparison.md)（5 节点 + 全会话 26 节点遥测复盘）

---

## 一、已清理冗余节点与退役蓝图清单

为消除常驻轮询税负与历史残余编排干扰，本轮已完成以下清理：

1. **终止 4 个历史驻留 `self` 子代理**：清理早期遗留的后台驻留辅助代理，释放会话并发槽位与调度噪音。
2. **永久裁撤常驻 `monitor`（及 `narrator`）节点**：全会话实测中，基于短周期定时器的常驻 `monitor` 节点累计唤醒 **148 轮**、触发 **14 次掉缓（Cache Drop）**，总计白白消耗 **`3,734,879 wTok`（`3.73M wTok`）**。工作流 v2 蓝图**严禁**挂载 `monitor` 或 `narrator`，改由 Coordinator 事件驱动 + 下游节点 Lazy Spawn 彻底消除空转轮询税。
3. **移除已完工退役的 Stage 1 旧蓝图**：从活跃编排面板与仓库 `.agents/swarms/` 移除 `prism-stage1-v0.2-rendering.json` 与 `stage1-v0.2-rendering.blueprint.json`（保留 `repolens-*.json` 不受影响）。

---

## 二、全会话实测模型表现复盘

基于 Exp-001 与 Exp-002 全会话 26 个节点的真实遥测数据，各模型与思考档位呈现出显著的成本-效率分化：

| 模型 / 档位 | 典型实测角色 | 单轮效率与上下文表现 | 掉缓（Cache Drop）敏感度 | 成本比与适用结论 |
| :--- | :--- | :--- | :--- | :--- |
| **`gemini-4-carbon-medium`** | `stage1-integrator`、`stage1-contract-prep`、各 Track Author | 核心编码稳健；若单轮小步 `edit_file`（`4k~5k` output）+ 热 `target/` 编译（如 `stage1-integrator` 55 轮），命中率可达 **`97.21%`（0 次掉缓）**；但一旦跨三层塞入 UI 展区则上下文飙升至 **`258.9k`**。 | 对长耗时冷编译与超大单轮写入（`22k~35k` tokens）高度敏感（`glyph-cache-author` 4 次掉缓多付 `~650k` 原价 Input）。 | 适合常规中重度编码与窄边界合流，但**必须**拆分跨层任务并限制单轮输出 `<= 6k`。 |
| **`gemini-4-hydrogen-medium`** | `stage1-verifier`（Exp-002 七重门禁） | **12 轮**即完成全部门禁，峰值上下文仅 **`48.9k`**（对比 Exp-001 同类门禁 `201.2k` **-75.7%**），注意力评分高达 **`0.8206`**。 | 极低；仅在预挂载后休眠 **26 分钟**唤醒时出现 1 次 `19.9k` 冷掉缓（Lazy Spawn 可归零）。 | 总消耗 **`150.0k wTok`**，对比 Exp-001 门禁（`1,439.9k wTok`）**降本 `89.6%`**，是只读审计与门禁验收的黄金档位。 |
| **`gemini-4-hydrogen-low`** | 常驻 `monitor`（定时巡检反模式） | 虽单价低，但被短周期定时器高频唤醒 **148 轮**，反复读板造成上下文膨胀与注意力退化。 | **14 次掉缓**，累计吞噬 **`3,734,879 wTok`**。 | **反面教材**：确定性脚本/定时巡检严禁使用常驻对话代理；仅适合一次性确定性短任务。 |

**核心纪律固化（v2 四条铁律）**：
1. **单轮写入硬约束 `<= 6k` output**：严禁单次 `write_file`/`edit_file` 吐出 `> 8k` tokens 大块，保持云端 KV 缓存温热。
2. **下游一律 Lazy Spawn**：`stage2-engine-integrator`、`stage2-mvp-showcase`、`stage2-verifier` 均按需拉起，消灭休眠唤醒冷掉缓。
3. **拆分 `258.9k` 臃肿集成节点**：拆分为 `stage2-engine-integrator`（Phase 2A 仅做内核合流）与 `stage2-mvp-showcase`（Phase 2B 独占 `apps/prism-mvp`），全员软上限 `<= 100k`、硬红线 `<= 120k`。
4. **Phase 0 阅后即焚**：`stage2-contract-prep` 提交基线后立即 `kill`。

---

## 三、Stage 2 异构模型重排矩阵与双配额池负载均衡策略

当前配额水位参考：**Gemini 4 池 `70%`**、**独立 Claude Opus 5.5 池 `85%`**。工作流 v2 通过显式异构绑定实现双池负载均衡与能力-成本精准匹配：

| 节点名 | 阶段 | 绑定模型 | Workspace | 上下文上限 | 选型与思考档位理由 |
| :--- | :--- | :--- | :--- | :---: | :--- |
| `coordinator` | 总控 | `gemini-4-carbon-medium` | `inherit` | `< 50k` | 阶段闸门与 Lazy Spawn 调度，需稳定遵循状态机且保持极窄上下文。 |
| `stage2-contract-prep` | Phase 0 | `gemini-4-hydrogen-high` | `inherit` | `<= 60k` | 高思考档位快速探测 Win32 Shell/COM 特性与锁定纯数据契约，速度快且成本低，提交即 `kill`。 |
| `win32-system-author` | Phase 1A | `gemini-4-carbon-high` | `share` | `<= 110k` | 独占 `crates/prism-platform-win32`，以 `carbon-high` 窄上下文一锤定音攻克 `Shell_NotifyIconW`、STA COM 剪贴板与 `IDropTarget` 生命周期。 |
| `core-kit-author` | Phase 1B | `claude-opus-5-5-medium` | `share` | `<= 110k` | 独占 `crates/prism-core` + `crates/prism-kit`，启用独立 `Claude Opus 5.5` 配额池（`85%` 水位）分担 Gemini 压力，并发挥其纯 Rust API 人机工程与无状态组件设计优势。 |
| `webview-rpc-author` | Phase 1C | `gemini-4-carbon-medium` | `share` | `<= 90k` | 独占 `crates/prism-webview-bridge`，协议与状态机边界清晰，`carbon-medium` 性价比最优；三路 Crate 级物理正交，交集为 `∅`。 |
| `stage2-engine-integrator` | Phase 2A | `gemini-4-carbon-medium` | `inherit` | `<= 100k` | 仅负责三路 `git merge` 与内核契约接线 + `cargo test --workspace`，复用热 `target/`，严禁触碰 `apps/prism-mvp`。 |
| `stage2-mvp-showcase` | Phase 2B | `gemini-4-hydrogen-high` | `inherit` | `<= 90k` | 独占 `apps/prism-mvp` 升级 Stage 2 交互展区并构建 Release `.exe`，`hydrogen-high` 兼具推理精度与高速生成。 |
| `stage2-verifier` | Phase 3 | `gemini-4-hydrogen-medium` | `inherit` | `<= 60k` | 复用 Exp-002 实测降本 `89.6%` 的黄金门禁档位，Lazy Spawn 拉起执行七重门禁与 `Exp-003` 遥测采集。 |

### Stage 2 异构零冗余 DAG 拓扑

```mermaid
flowchart LR
    C["coordinator<br/>(carbon-medium, <50k)"] -->|depend| P0["stage2-contract-prep<br/>Phase 0 (hydrogen-high, <=60k)"]
    P0 -->|fanout| TA["win32-system-author<br/>Phase 1A · share<br/>(carbon-high, <=110k)"]
    P0 -->|fanout| TB["core-kit-author<br/>Phase 1B · share<br/>(claude-opus-5-5-medium, <=110k)"]
    P0 -->|fanout| TC["webview-rpc-author<br/>Phase 1C · share<br/>(carbon-medium, <=90k)"]
    TA -->|handoff| P2A["stage2-engine-integrator<br/>Phase 2A · merge<br/>(carbon-medium, <=100k)"]
    TB -->|handoff| P2A
    TC -->|handoff| P2A
    P2A -->|handoff · Lazy Spawn| P2B["stage2-mvp-showcase<br/>Phase 2B · apps/prism-mvp<br/>(hydrogen-high, <=90k)"]
    P2B -->|handoff · Lazy Spawn| P3["stage2-verifier<br/>Phase 3 · 7-Gate + Exp-003<br/>(hydrogen-medium, <=60k)"]
    P3 -.->|feedback_loop · max 2| P2B
```
