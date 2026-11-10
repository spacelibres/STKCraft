# STKCraft roadmap

**Stage: foundation unification（基础统一）** · next: 可执行验收门、统一身份/属主与任务状态服务。已有可运行实现；全产品验收尚未完成，原 M0–M17 勾选不能代表发布就绪。

> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** major · **Target:** Ansys STK 13.1.0（2026 R1 基线）


当前纠偏与代码交接见[设计校准](docs/design-realignment.md)。科学交换/运行时合同约束当前工作，旧 M0–M17 表和百分比保留为历史目标，本轮不新增完成率或工时结论。

## 当前执行顺序

基础设计的逐项缺陷、修复与反例见[设计审查](docs/design-review.md)。原生保存保护、分层约束、AI 依赖注入和真实 WASM/skills 门已实现；下一步继续统一任务状态。

按用户确认的[全局规划](docs/project-plan.md)执行：P0 版本文档与验收门 → P1 身份/属主/状态 → P2 命令与显示收口 → P3 飞船规划 → P4 扩展。版本遵循[三段规则](docs/versioning-and-changelog.md)，每个已验证内部迭代升 PATCH 并更新 [CHANGELOG](CHANGELOG.md)。以下估计、里程碑与百分比保留为 2026-11-08 设计基线，待逐项复核，不作为当前完成率、剩余工时或发布声明。

STKCraft 对标 **Ansys STK**（Systems Tool Kit）：场景—轨道—传感器—访问—覆盖—报告的分析闭环、
可核查的数值精度，以及 STK 的对象模型与工作流。同时做 STK 没有的事：开放格式、跨平台原生
（macOS/Windows/Linux/FreeBSD/Web）、Agent 原生自动化（MCP、控制通道、CLI）、免费
（MIT OR Apache-2.0）。

本页是一页摘要；权威评估在 [docs/target-app-parity.md](docs/target-app-parity.md)，工作清单在
[docs/gaps.md](docs/gaps.md)，里程碑细节在 [docs/roadmap.md](docs/roadmap.md)，界面/文件/硬件/本地化
分别在 [ui-parity](docs/ui-parity.md)、[file-format-parity](docs/file-format-parity.md)、
[hardware-parity](docs/hardware-parity.md)、[localization-parity](docs/localization-parity.md)、
[ccsds-parity](docs/ccsds-parity.md)（CCSDS 采纳矩阵）与 [ccsds-standards](docs/ccsds-standards.md)（本地规范库索引）。

## Headline numbers（V0.1.0 目标，target）

> 当前已有可运行实现；下列为保留的历史 **V0.1.0 交付目标**，未经重新测量。后续按证据替换，并在
> [docs/target-app-parity.md](docs/target-app-parity.md#目标与测量方法)记录方法。

| Number | Value | Kind |
|---|---|---|
| **功能广度**（STK 菜单/命令目录命中率） | **≈ 17%**（≈ 90 / 540；仅 STK 同功能项 60/540 ≈11%） | target；目录先按公开文档估算，M0 起黑盒实测 STK 校准 |
| **功能深度**（13 个领域加权，features 维度） | **≈ 24%**（24.25） | target（[领域表](#features)） |
| **就绪度（ready for real work）** | **≈ 30%**（加权 30.1） | target（[维度表](#by-dimension)） |
| **主流从业者**（mission analyst） | **≈ 24%** | target：核心工作流 ≈ 38.5% × 0.85 交互 × 0.85 数值 × 0.88 文件交换 |
| **基础用户**（essentials） | **≈ 40%** | target：核心功能 ≈ 55% × 0.90 启动 × 0.90 可发现性 × 0.90 打开他人文件 |
| **V0.1.0 剩余** | **1,260–1,950 agent-hours** | target；70% 可并行 → 约 395–610 h 墙钟 |
| **全对标剩余** | **3,840–5,890 agent-hours** | target；约 65% 可并行 → 约 1,200–1,840 h 墙钟 |

"agent-hours"按 Opus 5.5 级 agent 校准，口径与 Craft 姊妹项目一致（[校准](docs/target-app-parity.md#剩余工时与校准)）。

为什么 V0.1.0 是约三成：STK 的 Astrogator、Coverage、RF/通信与 Radar、EOIR、导弹与
OD 合计约占加权功能的 32%，V0.1.0 明确不做（[范围](docs/roadmap.md#不在-v010)）；但 CCSDS 全族、SPICE 内核、用户资料库与 DeepSeek 让核心系统的可核查面明显变大。
核心系统先把"建场景→建对象→传播→访问→可视化→报告→保存→自动化"做成可信的闭环。

## By dimension

| Dimension | Weight | V0.1.0 target | Kind | Doc |
|---|---:|---:|---|---|
| Features（13 领域加权） | 40% | 24% | target | [target-app-parity](docs/target-app-parity.md) |
| 数值保真/精度（mathlib 出处、mathlib4 证明、闰秒政策） | 12% | 35% | target，未实测 | [target-app-parity](docs/target-app-parity.md) |
| UI/UX 保真（字体/排版统一） | 10% | 23% | target | [ui-parity](docs/ui-parity.md) |
| 文件与互操作（含 STK 导入） | 12% | 40% | target | [file-format-parity](docs/file-format-parity.md) |
| 稳定性与正确性 | 9% | 25% | target | [gaps](docs/gaps.md#稳定性) |
| 性能 | 5% | 25% | target | [hardware-parity](docs/hardware-parity.md) |
| 生态与自动化（skills/knowledge/套件） | 5% | 55% | target | [gaps](docs/gaps.md#生态与自动化) |
| 平台 | 3% | 60% | target | [hardware-parity](docs/hardware-parity.md#平台矩阵) |
| 本地化 | 2% | 3% | target | [localization-parity](docs/localization-parity.md) |
| AI 功能（知识包+skills） | 2% | 55% | target | [docs/ai.md](docs/ai.md) |
| **加权合计** | **100%** | **≈ 30%（30.1）** | target | |

## Features

工时按 [M0–M17 里程碑](#v010-milestones)统一计，不在本表重复，避免两种分解相加被误读。

| Area | Weight | V0.1.0 target | Doc |
|---|---:|---:|---|
| 场景、时间与单位 | 6% | 55% | [gaps](docs/gaps.md#功能) |
| 中央天体、坐标系与星历 | 7% | 30% | [gaps](docs/gaps.md#功能) |
| 卫星建模与轨道传播 | 14% | 35% | [gaps](docs/gaps.md#功能) |
| 地面设施、目标与传感器 | 8% | 30% | [gaps](docs/gaps.md#功能) |
| 访问与约束 | 12% | 35% | [gaps](docs/gaps.md#功能) |
| 3D/2D 可视化 | 10% | 30% | [gaps](docs/gaps.md#功能) |
| 报告、图表与计算对象 | 7% | 25% | [gaps](docs/gaps.md#功能) |
| 覆盖（Coverage） | 6% | 0% | [roadmap](docs/roadmap.md#版本阶梯) |
| Astrogator 机动与目标求解 | 10% | 0% | [roadmap](docs/roadmap.md#版本阶梯) |
| RF/通信与雷达 | 8% | 0% | [roadmap](docs/roadmap.md#版本阶梯) |
| EOIR/传感器产品 | 4% | 0% | [roadmap](docs/roadmap.md#版本阶梯) |
| 导弹/ConOps/交会与碰撞 | 4% | 0% | [roadmap](docs/roadmap.md#版本阶梯) |
| 自动化与生态（含 AI/资料库/skills） | 4% | 65% | [gaps](docs/gaps.md#生态与自动化) |
| **Features 维度** | **100%** | **≈ 24%**（24.25） | |

## Languages

STK 13.1.0 的界面语言以英文为主（公开资料未给出完整语言包清单，待安装后核实）。STKCraft 的
源语言是英语，V0.1.0 交付英文界面与简体中文（zh-Hans）首批翻译；其余语言不承诺。

| Language | Status | UI translated |
|---|---|---:|
| English | source language, full | 100% |
| Simplified Chinese (zh-Hans) | V0.1.0 首批 | target ≈ 60% 核心路径 |
| 其他语言 | none | 0% |

机制与逐语言细则见 [localization-parity.md](docs/localization-parity.md)。

## V0.1.0 milestones

净估计：已扣除共享 crate（craft-libs、craft-common-actions）复用与并行/设计期降级约 30%；
逐行相加 = **1,260–1,950**。下表状态是历史规划标签，不是当前实现状态。

| # | Milestone | Status | Estimate (agent-hours) |
|---|---|---|---:|
| M0 | 骨架与垂直切片：workspace、xtask、CI、命令注册表、UI 壳、场景+卫星+SGP4+3D/2D+截图 | 设计中 | 40–60 |
| M1 | 场景、时间（含 CGPM-2026 闰秒政策）与对象模型：时间系统/格式、场景、对象树、单位、撤销 | 未开始 | 63–87 |
| M2 | 天体、坐标系、星历与 EOP：帧链、IAU 2006/2000A、解析星历 | 未开始 | 75–110 |
| M3 | 传播：TwoBody/J2/J4/SGP4/数值 HPOP、事件、星下点、精度回归 | 未开始 | 80–125 |
| M4 | 设施、目标与传感器：几何、视场、指向 | 未开始 | 40–65 |
| M5 | 访问：约束、区间求解、报告表、图表 | 未开始 | 55–90 |
| M6 | 3D/2D 可视化：地球、轨道、视场、访问、相机、拾取 | 未开始 | 75–110 |
| M7 | 报告与图表：模板、CSV/TXT、SVG/PNG | 未开始 | 30–47 |
| M8 | **CCSDS NDM 全族 + NAIF/SPICE 内核 + 一致性测试**：NDM 全读写、CDM/RDM/PRM 读、时间码；SPK/BPC/PCK/FK/LSK/CK/meta；负向用例 | 未开始 | 155–235 |
| M9 | **STK 工程格式与自有格式**：`.sc` 目录只读导入（对象树/时间/属性/可推导轨道、未知项报告、不写回）；`.stkcraft` 加固 | 未开始 | 45–70 |
| M10 | 自动化、UI 壳收尾与发布：控制通道/CLI/MCP、i18n、打包、签名 | 未开始 | 85–135 |
| M11 | **用户资料库**：格式/元数据/哈希/全文索引/provenance/许可标记，只读 local-first | 未开始 | 100–155 |
| M12 | **AI/DeepSeek**：provider、RAG、引用、命令建议（需确认）、consent、离线降级 | 未开始 | 110–173 |
| M13 | **mathlib**：公式注册表（出处/假设/单位/测试/used_by）+ 实现，公共库 | 未开始 | 65–105 |
| M14 | **knowledge + 对象 skills**：系统知识包、12 个 skill、AI 先读知识包 | 未开始 | 70–105 |
| M15 | **英文正式文档**：全量翻译 + 人工审校 + CI 两套齐全 | 未开始 | 82–128 |
| M16 | **版本/变更记录/字体/统一格式 + 套件注册**：版本规则、release notes、craft-fonts、格式检查、launcher catalog | 未开始 | 30–50 |
| M17 | **mathlib4/Lean 4 形式化层**：`stkcraft-formal`、pinned mathlib4、10–15 个核心恒等式证明、`cargo xtask lean` 发布门、FormulaSpec `lean`/`proofStatus` | 未开始 | 60–100 |
| | **V0.1.0 合计** | | **1,260–1,950** |

通过 [V0.1.0 验收门](docs/roadmap.md#v010-核心系统验收门)（**9 条**核心工作流端到端，Windows/macOS/Linux）
后发布 V0.1.0。里程碑详情、出口判据、并行计划见 [docs/roadmap.md](docs/roadmap.md#v010-核心系统里程碑)。

## Upcoming

按优先级排序；工时与出口判据见 [docs/roadmap.md](docs/roadmap.md)。

1. **设计评审定稿**：本文档集评审通过，冻结 V0.1.0 范围与数字口径（2–4 h）。
2. **M0 骨架**：workspace + xtask（ci/layers/assets/parity）+ CI + UI 壳 + 垂直切片（40–60 h）。
3. **时间与坐标地基**：M1/M2，先把 TAI/UTC、CGPM-2026 闰秒政策、帧链和解析星历做对（138–197 h）。
4. **传播核心**：M3，SGP4 用公开测试集验证，数值 HPOP 建力模型与积分器（75–120 h）。
5. **访问引擎**：M5，约束与区间求解决定用户能不能用它干活（50–85 h）。
6. **3D/2D 与报告**：M6/M7，先求正确再求好看（100–152 h）。
7. **工程格式与自动化**：M9/M10，`.sc` 只读导入与保真报告、`.stkcraft` 加固、CLI/MCP 全流程无头（130–205 h）。
8. **V0.2.0 覆盖、计算对象、AI 与套件互联**：Coverage 网格与 FOM、Calculation Objects、资料库/AI 检索质量与评估、XFDU 导出封装评估、ArtCraft launcher/扩展 store/跨应用编排（≈ 480–680 h）。

## Progress log

| Date | Entry |
|---|---|
| 2026-11-08 | M15 完成：docs/en 37 篇英文文档（含 ADR、架构、协议、CLI、MCP、mathlib/knowledge/AI、roadmap/gaps 等）+ 索引 + 断链修复；新增 `cargo xtask docs` 门禁并纳入 ci。 |
| 2026-11-08 | M17 完成：Lean 4.7 + mathlib4 v4.7.0 本地工具链，10 条核心恒等式证明编译通过（无 sorry）；`cargo xtask lean` 门禁；M0–M17 全部里程碑完成。 |
| 2026-11-08 | M14 完成：engine knowledge.status/list/search/skill/system（50 命令/12 skills/18 公式/docs 索引）、xtask knowledge gate、CLI/MCP/UI Knowledge；M16 完成：desktop/MIME/AppStream/Info.plist/WiX/launcher catalog（未接线/未签名）。 |
| 2026-11-08 | M12 完成：DeepSeek provider（ureq/Bearer/超时/离线/consent/RAG 引用）接入 engine ai.ask（http/mock），本地 mock HTTP 测试不泄漏 key；M13 完成：18 条公式实现 public、mathlib gate/docs 纳入 ci。 |
| 2026-11-08 | M11 完成：standards crate（PDF/文本/XML/JSON、SHA-256、检索、PDF 无文本层跳过）、standards.mount/status/search/get、CLI standards；测试 formats/standards/engine/cli 全绿。 |
| 2026-11-08 | M10 完成：MCP stdio server（9 工具）、命令面板/Ctrl+K、zh-Hans/en、About/状态栏、无签名 Windows/Linux 打包脚本（dry-run 通过）。 |
| 2026-11-08 | M8 完成：CCSDS NDM KVN（OPM/OMM/OEM/ADM/TDM/CDM/RDM/PRM）+ NDM/XML（OPM/OMM/TDM/CDM/AEM/APM/ACM/PRM）、SPICE DAF/SPK 2/3/9/13/PCK type2/3/CK/LSK/FK/SCLK/meta、engine kernel.*；新增 mathlib（18 公式）、standards（只读索引）、ai（provider 骨架）。 |
| 2026-11-08 | M9 完成：.sc 只读导入（报告/保真/未知项）、engine scenario.import.sc、UI 导入面板；M8 已实现 NDM KVN/XML OPM/OMM、SPK/PCK/CK/meta、engine kernel 命令；200+ 测试、ci 通过。 |
| 2026-11-08 | M7 完成：report crate（Orbit/Access/Object、TXT/CSV、SVG/PNG）、engine report.generate/report.chart、CLI report 子命令、UI Report 面板与预览/导出。 |
| 2026-11-08 | M6 完成：程序化星空、昼夜终止线、相机缩放/平移/预设、2D 轨迹增强、PNG 导出；M7 report crate+engine/CLI 报告；M8 OPM/OMM/OEM KVN；阶段提交。 |
| 2026-11-08 | M5 完成：access crate 确定性采样+二分、elevation/range/LOS/cone/rect/tracking、SensorFov/Boresight/elevationMask 集成；AccessSettings + schema v6、access.settings/access.compute、访问面板与连线、控制/CLI 测试；170+ 测试、xtask ci 通过。 |
| 2026-11-08 | M4 完成：SensorFov cone/rect + Boresight fixed/tracking、Facility/Target elevationMask/color、schema v5 + v1–v4 迁移、sensor.set/facility.set/target.set/object.info、FOV/跟踪渲染与属性编辑、access crate 骨架（M5）；160+ 测试、xtask ci 通过。 |
| 2026-11-08 | M3 完成：SGP4/SDP4 完整、TwoBody/J2/J4、HPOP EGM96 8x8+J3、阻力/光压/日月三体、RK4/RKF45、subpoint；schema v4、propagator.set/object.subpoint、UI 传播器选择与星下点；120+ 测试、xtask ci 通过。 |
| 2026-11-08 | M2 完成：Frame/J2000/GCRF/ITRF/TOD/MOD/TEME/NED/ENU、IAU 2006/2000A 最小岁差章动、EOP 解析、日月/行星低阶星历；scenario/engine 天体/显示帧/EOP/object.state + schema v3 + v1/v2 迁移；UI 选择器、日月标记；100+ 测试、xtask ci 通过。 |
| 2026-11-08 | M1 完成：时间 TT/GPS/TDB/格式/政策版本（修复 2027-05-20 冻结常量）、对象树 Satellite/Facility/Target/Sensor、单位与时间格式、undo/redo、.stkcraft v2 + v1 迁移、UI 分组树/属性/标记、控制通道与 CLI M1 测试；80+ 测试、xtask ci 通过。 |
| 2026-11-08 | M0 完成：`cargo xtask ci` 通过（60+ 测试，含 SGP4 Vallado 00005、控制通道 5、CLI 8、scenario/engine 22）；离屏截图 1280×800；分支 `m0-vertical-slice` 两次提交。 |
| 2026-11-08 | M0 启动：Rust workspace/xtask/CI、time+math+frames+astro(TLE/两体)、scenario+engine、render+egui 壳、automation+CLI、离屏截图；`cargo xtask ci` 通过。SGP4/对象树/UI 相机/控制通道测试分派给多 agent。 |
| 2026-11-08 | owner 确认三点并冻结 V0.1.0：mathlib4/Lean 4 只作形式化层（不嵌入运行时）；V0.1.0 只证 10–15 条核心恒等式；mathlib4/Lean 按季度单独 PR 升级。设计阶段结束，下一步 M0。 |
| 2026-11-08 | 用户指令：数学库采用 mathlib4（Lean 4）作为形式化层。V0.1.0 增加 M17（`stkcraft-formal`、pinned mathlib4、10–15 条核心恒等式证明、证明发布门），扩为 **1,260–1,950**（M0–M17，9 条验收门），全量 **3,840–5,890**；数值保真维度 33%→35%，就绪度 ≈30.1%；新增 [formal-methods](docs/formal-methods.md)、[ADR-0007](docs/adr/0007-mathlib4-lean.md)。 |
| 2026-11-08 | 用户指令：闰秒 2027-05-20 取消（CGPM-2026）、英文正式文档、按 ArtCraft 规则做 changelog/字体/统一格式、与 ArtCraft 套件互联。V0.1.0 扩为 **1,260–1,950**（M0–M17，9 条验收门），全量 **3,840–5,890**；对标分数更新为广度 ≈17%、就绪度 ≈30%、主流 ≈24%、基础 ≈40%；新增 [leap-seconds](docs/leap-seconds.md)、[versioning-and-changelog](docs/versioning-and-changelog.md)、[documentation](docs/documentation.md)、[typography-and-style](docs/typography-and-style.md)、[suite-integration](docs/suite-integration.md)、[ADR-0006](docs/adr/0006-leap-second-policy.md)。 |
| 2026-11-08 | 用户指令：能读 STK 工程格式、自有工程格式、mathlib 公式出处库、knowledge 与每对象一 skill、AI 先读懂系统。V0.1.0 扩为 **1,260–1,950**（M0–M17，9 条验收门），全量 **3,840–5,890**；对标分数更新为广度 ≈17%（90/540）、就绪度 ≈29%、主流 ≈24%、基础 ≈39%；新增 [mathlib](docs/mathlib.md)、[knowledge-and-skills](docs/knowledge-and-skills.md)、[ADR-0004](docs/adr/0004-project-formats.md)、[ADR-0005](docs/adr/0005-mathlib-and-skills.md)。 |
| 2026-11-08 | 用户指令：CCSDS 全族与 SPICE 内核必须进 V0.1.0，并新增用户资料库与 DeepSeek 接入。该轮把 V0.1.0 扩到当时口径（6 条验收门）；该口径已被 2026-11-08 第四轮取代（见上一条）。当时新增 [standards-library](docs/standards-library.md)、[ai](docs/ai.md)、[ADR-0003](docs/adr/0003-standards-library-and-deepseek.md)。 |
| 2026-11-08 | 引入 CCSDS-first 规范基线：本地 CCSDS 规范库（496 份、244 个文档号）建立索引与 SHA-256 校验和；新增 [ccsds-parity](docs/ccsds-parity.md)、[ccsds-standards](docs/ccsds-standards.md) 与 [ADR-0002](docs/adr/0002-ccsds-first-and-spice-kernels.md)；当时把 M8/M9 调整为 55–86 / 75–112；该口径已被 2026-11-08 第三轮取代（见上一条）。 |
| 2026-11-08 | 设计基线建立：V0.1.0 核心系统范围、十维度/十三领域权重、初版里程碑、对标口径与净室规则写入文档集。对标分数无变化（当前实现为 0，全部为 target）。仍不支持：Coverage、Astrogator、RF/通信与 Radar、EOIR、Missile/ConOps、OD、Chains、STK Connect/COM/Python API、SPICE 星历、地形/影像库。 |

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-09 | major | 按全库研究校准有效合同，区分目标/代码快照/双端后台/科学验收；偏移证据见 design-realignment |
| 2026-11-09 | minor | 统一用户版本/CHANGELOG 规则与基础优先的当前状态边界；保留原设计记录 |
| 2026-11-08 | minor | owner 确认形式化层边界、V0.1.0 证明范围与季度升级策略；V0.1.0 范围冻结 |
| 2026-11-08 | major | 数学库采用 mathlib4/Lean 4 作为形式化层；数字重算（1,260–1,950、3,840–5,890、数值 35%、30.1），M0–M17，9 条验收门 |
| 2026-11-08 | major | 加入闰秒新政策、英文正式文档、版本/changelog/字体/格式、ArtCraft 套件注册；数字重算（17/24/30/24/40，1,260–1,950，3,840–5,890），M0–M17，9 条验收门 |
| 2026-11-08 | major | 加入 mathlib、knowledge/对象 skills、STK `.sc` 只读导入与自有 `.stkcraft`；数字重算（17/24/29/24/39，1,260–1,950，3,840–5,890），M0–M17，9 条验收门 |
| 2026-11-08 | major | 按用户指令把 CCSDS 全族、SPICE 内核、用户资料库、DeepSeek 接入整体移入 V0.1.0；该轮数字与里程碑口径已被第四轮取代 |
| 2026-11-08 | minor | 引入 CCSDS/NAIF 规范基线（本地规范库索引、ccsds-parity、ADR-0002），调整 M8/M9 与 V0.2.0 增量；分数不变 |
| 2026-11-08 | major | 初版：阶段 design，V0.1.0 核心系统目标与数字，初版里程碑，Languages，Upcoming |
