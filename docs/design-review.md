# 设计与路线审查：基础一致性

> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** major · **Scope:** architecture, roadmap, persistence, AI boundaries and verification

本次沿文档合同核对实际定义、Cargo 依赖、保存路径、自动化入口及路线状态，执行反例测试后修复。审查不是对全部算法精度、全平台或 STK 对标完成度的认证。当前执行顺序继续是[全局规划](project-plan.md)的基础优先路线。


标准、数据来源、后台与并行代码交接的本轮全局校准见[design-realignment.md](design-realignment.md)。本篇保留原基础审查及当时验证范围，不能据其修复项推导完整 CCSDS 或双端能力已经验收。

## 缺陷、原因与修复

| ID / 严重度 | 缺陷及证据 | 修复与状态 |
|---|---|---|
| D01 / 高 | layers 检查读取不存在的 `math/Cargo.toml` 等路径并跳过，未覆盖全部包、workspace/target/dev/build 依赖 | **已修复**：从真实 manifest 注册 21 个 workspace 包，解析 Cargo metadata 的全部声明边；未知/缺少成员拒绝通过；别名不隐藏原包；禁止下层 GUI 及 render 以外的 GPU 依赖 |
| D02 / 高 | L3 engine 创建 L4 HttpProvider，设计分层无法兑现；原 HTTP 测试也放在下层引擎 | **已修复**：新增 L3 `ai-api` 契约，AI 保持 L4 实现；GUI/CLI 注入工厂，engine 无默认网络实现；HTTP 集成测试迁入 L4；默认关闭、consent、key 隐私和离线错误保留 |
| D03 / 高 | 架构要求 L0 只互相依赖 math，同时又要求 frames/time/ephem/astro 协作；还让 L2 knowledge 依赖 L3 engine，形成不可实现的方向合同 | **已修复设计**：L0 明确为 math/time→frames→ephem→astro 的无环基础链；knowledge 消费上层传入的描述数据，不能反向依赖 engine；same-layer 服务契约允许，但不允许环 |
| D04 / 严重 | `Scenario::save_to_path` 首次替换失败后删除旧工程再重试；二次失败可能丢失唯一有效文件，违反原子保存合同 | **已修复**：只调用平台替换操作，失败返回错误，不删除旧目标；故障注入先复现原文件丢失，再验证修复后原内容不变；同路径正常覆盖测试保留 |
| D05 / 中 | 设计把 `.stkcraft` ZIP/manifest/project 当作已有格式，实际 writer 是受限 JSON，schema 已演进；直接切到 ZIP 会破坏旧工程 | **已修复设计**：明确当前 JSON 与未来 ZIP 合同的边界；保留旧 JSON 读取；ZIP 实现须独立设计、格式识别和迁移验收，本轮不改项目格式 |
| D06 / 中 | M0–M17 名称写“完成”，状态列又是“未开始”；完成标签混淆实现、人工审校、性能和跨平台验收 | **已修复文档**：移除混合完成标签；标注实现记录与待核验收；历史工时不是当前剩余工时，阶段验收不能由勾选推导 |
| D07 / 高 | CI 没有执行 WASM 和知识/skills 漂移检查，工具入口还写 unavailable；绿色不能覆盖设计声称的验收 | **已修复已有检查入口**：真实 WASM 编译和生成知识包/skills 检查纳入 xtask ci；有漂移必须先由生成器重建；STK 数值 parity 仍明确不可用，不能伪造评分 |
| D08 / 中 | 文档状态只有 implemented/target 的泛化说明，容易把低精度导航星历、目录身份及示意银河用于任务级计算 | **明确限制与验收**：目录/物理能力/精确状态分别定义；低精度解析、示意贴图、内核覆盖和不可用状态须区分；见剩余业务迁移 |

## 修正后的依赖合同

```mermaid
flowchart BT
    F[frames] --> T[math / time]
    E[ephem] --> F
    A[astro] --> E
    S[scenario / access] --> A
    R[render / report] --> S
    K[knowledge: description data]
    API[ai-api: L3 contracts] --> ST[standards: L3]
    EN[engine: L3] --> API
    EN --> K
    AI[ai: L4 implementations] --> API
    APP[GUI / CLI composition] --> EN
    APP --> AI
```

这是关键方向摘要，不列所有允许的边；完整约束由真实 workspace metadata 检查，Cargo 检查依赖环。AI 工厂注册本身不联网；未注入的 engine 即使选择 HTTP，也必须返回明确不可用消息。浏览器继续没有原生 HTTP provider 能力，不伪装可用。

## 数据与精度核查

- TAI、UTC、旋转坐标和 EOP 仍是不同输入；时间政策不替代地球定向数据。
- 重新核对 [BIPM 第 28 届 CGPM 第 5 号决议](https://www.bipm.org/en/cgpm-2026/resolution-5)：连续 UTC 的 2027-05-20 日期与 3600 s 上限符合现有政策；[IERS Bulletin C 72](https://datacenter.iers.org/data/html/bulletinc-072.html)确认 2026 年底不加闰秒，现行偏移为 37 s。本轮没有凭旧资料把日期改回 2035，也没有更改时间数值模型。
- `ephem` 注释明确现有解析星历为低精度；架构表中的 VSOP87/ELP2000/完整 IAU 精度仍是目标。目录中的近似轨道不能构成任务精度声明。
- 旧工程 schema、时间政策 ID 和属主必须可追溯；本轮不借修复分层改变已保存轨道、单位或中央天体。

## 验证与剩余范围

反例覆盖：不存在的 crate 路径、反向 normal/dev/build/target 依赖、改名 GUI 包、未知/缺少 workspace 包、未注入 HTTP 服务，以及保存提交失败和临时文件所有权冲突。HTTP 使用本地合成服务器验证 consent、响应、离线及密钥不出现在错误/结果中，不调用真实模型。

本轮完整 `cargo xtask ci` 为 550 项通过、7 项忽略；真实 WASM、知识/skills 漂移、21 包分层、文档镜像及 CHANGELOG 检查通过。原生 GUI/CLI 构建通过，均报告 0.1.7。审查同时扫描了本地 Markdown 文件链接，未发现缺失的文件目标；这不等于完成所有章节锚点或全文语义证明。

以下属于尚未完成的业务迁移，不能由本轮修复推导已完成：

1. G05：0.1.9–0.1.18 已让分析、二维地图和三维入口消费显式状态，并移除旧软件三维构建器。跨入口一致性、SPK 轨迹采样、完整来源/精度标识和属主链仍待验收；合成测试不构成实测任务精度声明。
2. G06：天体身份、导航节点和目录能力仍需统一；遵从用户要求，不保留仅用于兼容有问题旧代码的路径。不能仅改类型名就宣称统一。
3. 0.1.18 已移除旧软件三维 API，二维地图保留独立的状态解析入口。ZIP 容器、发布签名、全平台实机和 STK oracle 均有独立验收，尚未交付。

这些工作按 P1/P2 推进，先通过状态一致性与文件迁移门，再增加飞船规划模型。每轮仍遵守 PATCH、双语 CHANGELOG、实际验证与同一提交的规程。

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-09 | major | 逐项审查基础设计与路线；修复真实依赖检查、AI 依赖倒置、保存失败丢文件路径及缺失检查入口，明确格式与剩余业务迁移 |
