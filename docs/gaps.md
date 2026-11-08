# STKCraft 缺口清单

> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** minor · **Target:** Ansys STK 13.1.0（2026 R1 基线）

本文件是 STKCraft 对 **Ansys STK 13.1.0（2026 R1 基线）** 的**全部已知缺口清单**，一行一个缺口，按编号与优先级排列；它同时是工作清单：agent 从这里挑活，先做各节靠前的行，再看[优先级前 20](#优先级前-20)。当前是设计规划阶段，实现为 0。V0.1.0 范围在既有全部范围之上增加 **mathlib4/Lean 4 形式化层（双层数学：Rust 数值运行时 + Lean 证明）**；所有工时、精度与性能数字都是 **estimated / target**。

## 怎么读这份清单

### 与 target-app-parity.md 的关系

[target-app-parity.md](target-app-parity.md) 回答“现在离 STK 多远”：十维度权重、十三领域深度、受众折扣、工时校准与测量方法都在那里。本文件只把差距拆成可执行的行，两者共用同一套 headline：功能广度 ≈ 17%（≈ 90 / 540）、功能深度 ≈ 24%、就绪度 ≈ 30%（加权 30.1）、主流从业者 ≈ 24%、基础用户 ≈ 40%、V0.1.0 剩余 1,260–1,950、全量 3,840–5,890 agent-hours。

- 本文件每行工时相加 = **1,260–1,950**（V0.1.0）与 **3,840–5,890**（全量），与 headline **精确相等**；行内已折减。
- 细节分工：文件与互操作看 [file-format-parity.md](file-format-parity.md)；时间政策看 [leap-seconds.md](leap-seconds.md)；公式与形式化看 [mathlib.md](mathlib.md) 与 [formal-methods.md](formal-methods.md)；知识/技能看 [knowledge-and-skills.md](knowledge-and-skills.md)；版本/changelog 看 [versioning-and-changelog.md](versioning-and-changelog.md)；英文文档看 [documentation.md](documentation.md)；字体/排版看 [typography-and-style.md](typography-and-style.md)；套件互联看 [suite-integration.md](suite-integration.md)；资料库看 [standards-library.md](standards-library.md)；AI 看 [ai.md](ai.md)。
- 版本主题与里程碑看 [roadmap.md](roadmap.md)；目标版本按版本主题分配：V0.1.0 现有全部范围 + 时间政策 + 英文正式文档 + 版本/字体/格式 + 套件注册 + **形式化层（M17）**；V0.2.0 Coverage/Calculation Objects/AI/skills 深化 + ArtCraft 套件互联 + 形式化扩展；V0.3.0 Astrogator-lite；V0.4.0 RF/Radar；V0.5.0 EOIR/Missile/OD/交会；V0.6.0 STK 互操作深化；V1.0.0 全对标。

### 编号体系

前缀表示类别，编号永久保留、不重排、不复用；关闭的行保留编号并标 `done`。本轮在 `数学库` 节追加 ML12–ML18（不新增前缀）。

| 前缀 | 类别 | 锚点 | 说明 |
|---|---|---|---|
| F | 功能 | [功能](#功能) | 分析能力、对象类型、时间政策 |
| FF | 文件格式 | [文件格式](#文件格式) | `.stkcraft`、STK `.sc` 导入、CCSDS NDM 族、NAIF 内核、XFDU 评估 |
| N | 数值保真 | [数值保真](#数值保真) | 精度、基准、oracle、CCSDS 一致性、mathlib 出处/证明 |
| ML | 数学库/形式化 | [数学库](#数学库) | FormulaSpec、出处门禁、测试、used_by、Lean 证明与工具链 |
| KN | 知识包 | [知识与技能](#知识与技能) | CommandSpec/对象 schema/mathlib/skills 索引 |
| SK | 对象技能 | [知识与技能](#知识与技能) | 每个对象一个 skill，由命令与 schema 生成 |
| U | UI/UX | [UI/UX](#uiux) | 界面、交互、无障碍、公式/知识/技能/套件面板 |
| S | 稳定性 | [稳定性](#稳定性) | 崩溃、门禁、安全、敌对输入 |
| H | 性能 | [性能](#性能) | 基准、吞吐、内存、PDF/索引/AI/导入性能 |
| P | 平台 | [平台](#平台) | 四平台、Web、打包、GPU、launcher/文件关联 |
| E | 生态与自动化 | [生态与自动化](#生态与自动化) | 命令、通道、CLI、MCP、版本/changelog、套件、内核数据 |
| SL | 资料库 | [资料库](#资料库) | 用户标准资料库 |
| L | 本地化 | [本地化](#本地化) | i18n、英文正式文档、字体/排版 |
| AI | AI 功能 | [AI 功能](#ai-功能) | DeepSeek、RAG、consent、降级、AI 安全 |

### 工时口径（agent-hours）

单位是 **agent-hours**（Opus 5.5 级 agent 校准），范围给区间；墙钟按 [ROADMAP.md](../ROADMAP.md) 的并行假设折算（V0.1.0 约 395–610 h；全量约 1,200–1,840 h）。

V0.1.0 的净估计在上一轮基础上加入 **M17 形式化层 60–100**，取 **1,260–1,950**；本文件把 1,260–1,950 拆到 V0.1.0 行内（**已折减，不要再乘 0.7**），逐行相加 = 1,260–1,950；后续净 = 2,580–3,940，全量逐行相加 = 3,840–5,890。行级分组与 [target-app-parity.md](target-app-parity.md) 的子系统表不同，行级小计不可跨表相加。

### 状态字段

| 状态 | 含义 | 何时改变 |
|---|---|---|
| `open` | 缺口成立，处理范围或验收方式未定（通常要等实测/oracle） | 有结论后改 `planned` 或 `done` |
| `planned` | 已排入目标版本，按行执行 | 完成并验证后改 `done` |
| `wontfix` | 明确不做，理由写在“影响”列；工时计 0 | 需 owner 决策才能改 |

`done` 只在缺口真正关闭后使用（有测试或测量证据）；设计阶段没有 `done` 行。`wontfix` 行保留，说明“想过、为什么不做”。

## 工时汇总

| 章节 | V0.1.0（agent-hours） | 全量（agent-hours） | 行数 |
|---|---:|---:|---:|
| [功能](#功能) | 328–482 | 1673–2451 | 25 |
| [文件格式](#文件格式) | 218–340 | 459–727 | 39 |
| [数值保真](#数值保真) | 52–86 | 173–276 | 18 |
| [数学库](#数学库) | 125–205 | 131–211 | 18 |
| [知识与技能](#知识与技能) | 70–105 | 76–111 | 11 |
| [UI/UX](#uiux) | 49–79 | 147–228 | 11 |
| [稳定性](#稳定性) | 33–49 | 67–103 | 12 |
| [性能](#性能) | 24–36 | 111–178 | 13 |
| [平台](#平台) | 16–26 | 52–83 | 8 |
| [生态与自动化](#生态与自动化) | 50–80 | 445–710 | 19 |
| [资料库](#资料库) | 99–150 | 119–182 | 11 |
| [本地化](#本地化) | 101–162 | 209–342 | 14 |
| [AI 功能](#ai-功能) | 95–150 | 178–288 | 19 |
| **合计** | **1,260–1,950** | **3,840–5,890** | **218** |

口径：V0.1.0 列只统计目标版本为 V0.1.0 的行；全量列统计该节所有行。两列合计逐行相加精确等于 headline；发布前若用实测替换，应同时更新本表、[target-app-parity.md](target-app-parity.md) 与 [ROADMAP.md](../ROADMAP.md)。

## 功能

功能维度占 40% 权重，V0.1.0 目标 24%。F1–F7 对应 [roadmap.md](roadmap.md) 的 M1–M7；F25 是时间政策（闰秒冻结 2027-05-20、37 s、历史/边界测试）。误称已修正：STK 无 “Search” 模块、ConOps 是工作流不是模块、公开对象模型无 Submarine；Aviator 为 13.0 引入。

| ID | 缺口 | 影响 | 依据/证据 | 工时（agent-hours） | 目标版本 | 状态 |
|---|---|---|---|---|---|---|
| F1 | 场景、对象树、时间系统与单位模型未实现（无 Scenario、无对象树、无 TAI/UTC/GPS、无时间格式；STK 13.1 另有 TT/TDB） | 一切功能的地基；缺它无法建场景、无法保存 | V0.1.0 范围 C1（[roadmap.md](roadmap.md)）；[architecture.md](architecture.md)；crate `time`/`scenario` | 34–49 | V0.1.0 | open |
| F2 | 中央天体、帧链（ICRF/J2000/Fixed/TOD/TEME/ITRFYYYY/B1950/MeanEarth 等）、IAU 2006/2000A 岁差章动、EOP 与解析星历（VSOP87/ELP2000）未实现 | 轨道、传感器、访问的坐标全错 | V0.1.0 范围 C2（[roadmap.md](roadmap.md)）；IERS/IAU 公开规范；crate `frames`/`ephem` | 52–83 | V0.1.0 | open |
| F3 | 轨道传播器（TwoBody/J2/J4/SGP4/数值 HPOP）与星下点未实现 | 用户核心输出；没有传播就没有任务分析 | V0.1.0 范围 C3（[roadmap.md](roadmap.md)）；Vallado SGP4 公开论文；crate `astro` | 65–91 | V0.1.0 | open |
| F4 | 设施、目标、传感器几何与指向未实现（大地坐标、椭球高度、视场、视轴） | 无法建地面站与传感器，访问无从谈起 | V0.1.0 范围 C4（[roadmap.md](roadmap.md)）；WGS84 公开规范；crate `scenario` | 35–50 | V0.1.0 | open |
| F5 | 访问引擎与约束集未实现（仰角/方位/距离/距离变化率/视线/太阳高度角/地影/时间窗，对应 STK 的 Basic/Central Body/Temporal/Geometry 四类约束） | STK 最常用的分析动作；缺它只剩轨道查看器 | V0.1.0 范围 C5（[roadmap.md](roadmap.md#v010-核心系统验收门)）；crate `access` | 48–69 | V0.1.0 | open |
| F6 | 3D/2D 可视化未实现（地球、星空、轨道、星下点、视场、访问链路、相机、2D 地图） | 看不到结果，任务分析员无法核对 | V0.1.0 范围 C6（[roadmap.md](roadmap.md)）；[ui-parity.md](ui-parity.md)；crate `render`/`ui-egui` | 57–84 | V0.1.0 | open |
| F7 | 报告与图表未实现（对象/轨道/访问报告、TXT/CSV、SVG/PNG 图表） | 交付物不能出报告，工作流不闭环 | V0.1.0 范围 C7（[roadmap.md](roadmap.md#v010-核心系统验收门)）；crate `report` | 26–37 | V0.1.0 | open |
| F24 | TDB 时间系统与格式未做（STK 13.1 有 UTC/TAI/GPS/TT/TDB；CCSDS 时间码与内核 LSK 会用到 TDB） | 与深空/精密时间用户的时间系统不一致 | STK 13.1 Help: AgECCSDSTimeSystem；[architecture.md](architecture.md)；V0.1.0 | 3–7 | V0.1.0 | open |
| F25 | 无时间政策实现（闰秒冻结：leapSecondPolicy=CGPM-2026、leapSecondsFrozenAfter=2027-05-20、冻结偏移 37 s；历史 27 次闰秒与 2027-05-19/20 边界、之后无 23:59:60；CCSDS 时间码/ADM/TDM/NAIF LSK 同一张表） | 2027-05-20 后仍按旧逻辑找闰秒会错；时间标签不可信 | [leap-seconds.md](leap-seconds.md)、[ADR-0006](adr/0006-leap-second-policy.md)；V0.1.0 | 8–12 | V0.1.0 | open |
| F8 | 无 Coverage（覆盖定义、网格/区域、FOM；STK 13.1 有访问时长、重数、间隙、DOP、导航精度等 16 类 FOM） | STK 的第二大分析支柱；任务设计离不开覆盖 | [roadmap.md](roadmap.md#版本阶梯)；V0.2.0 | 152–215 | V0.2.0 | planned |
| F10 | 无 Calculation Objects（Analysis Workbench）与 VGT 矢量几何工具（参数集、派生量、坐标链组合） | 无法做派生量与自定义分析，报告能力受限 | STK DevKit 公开文档（Object Model / Analysis Workbench）；V0.2.0 | 102–150 | V0.2.0 | planned |
| F16 | 无多星协同（星座、SatelliteCollection、批量对象与批量访问） | 星座任务分析效率低 | STK 13.1 公开对象模型；V0.2.0 | 30–48 | V0.2.0 | planned |
| F18 | 姿态模型简化（无预计算姿态、自旋/章动、指向偏差、姿态文件驱动） | 传感器指向与真实卫星不一致 | STK DevKit 公开文档；[file-format-parity.md](file-format-parity.md#ccsds-ndm-族矩阵)；V0.2.0 | 38–62 | V0.2.0 | planned |
| F19 | 传感器视场类型有限（仅圆锥/矩形；无自定义多边形、SAR、EOIR 视场） | 复杂载荷无法建模 | STK DevKit 公开文档（SensorPattern）；V0.2.0 | 25–42 | V0.2.0 | planned |
| F20 | 无深空任务级星历产品与验证（SPK 内核读取之外：行星历表、航天器星历产品、插值策略） | 深空任务精度与可复现性无证据 | NAIF 公开文档；V0.2.0 | 40–65 | V0.2.0 | planned |
| F9 | 无 Astrogator（机动序列、目标求解、微分修正、优化） | 轨道设计与任务规划的核心 | [roadmap.md](roadmap.md#版本阶梯)；V0.3.0 | 164–250 | V0.3.0 | planned |
| F11 | 无 RF/通信与 Radar（发射机/接收机/天线、链路预算、干扰、雷达方程与探测） | 通信与雷达用户无法迁移 | [roadmap.md](roadmap.md#版本阶梯)；V0.4.0 | 153–252 | V0.4.0 | planned |
| F12 | 无 EOIR（红外传感器、辐射度、背景与探测） | 光电/红外任务分析缺失 | [roadmap.md](roadmap.md#版本阶梯)；V0.5.0 | 80–120 | V0.5.0 | planned |
| F13 | 无 Missile/MTK 与交会碰撞（AdvCAT）分析；ConOps 是分析工作流而不是独立模块 | 导弹与安全分析用户无法迁移 | STK 能力清单（MTK/AdvCAT；无 ConOps 模块）；V0.5.0 | 103–135 | V0.5.0 | planned |
| F14 | 无 OD 定轨（批处理/序贯滤波、残差、协方差） | 观测数据无法变成轨道 | [roadmap.md](roadmap.md#版本阶梯)；V0.5.0 | 103–135 | V0.5.0 | planned |
| F15 | 无 Chains 与 Scheduler（链式访问、调度与资源分配） | 多跳链路与任务调度场景缺失 | [roadmap.md](roadmap.md#版本阶梯)；V1.0.0 | 120–155 | V1.0.0 | planned |
| F17 | 访问无地形遮挡，只有椭球视线遮挡 | 真实地形下可见性判断错误 | [file-format-parity.md](file-format-parity.md#保真度矩阵)；V1.0.0 | 35–55 | V1.0.0 | planned |
| F21 | 无 3D 模型导入与自定义模型（glTF/OBJ） | 可视化像“符号”而不是场景 | [file-format-parity.md](file-format-parity.md#保真度矩阵)；V1.0.0 | 35–55 | V1.0.0 | planned |
| F22 | 无 Aviator 与 Aircraft/GroundVehicle/Ship/LaunchVehicle/Missile 等载具对象（公开对象模型无 Submarine） | 航空与多域场景无法建模 | STK 能力清单与对象模型（无 Submarine）；V1.0.0 | 110–150 | V1.0.0 | planned |
| F23 | 无 TETK、Scheduler、MTK 等专用工具（Analyzer 自 13.0 起弃用；公开目录无 STK Search 模块） | 测试评估与任务调度用户无法迁移 | STK 能力清单（无 Search；Analyzer 弃用）；V1.0.0 | 55–80 | V1.0.0 | planned |

## 文件格式

文件与互操作维度占 12% 权重，V0.1.0 目标 40%：CCSDS NDM 全族读写、SPICE 内核全族、STK `.sc` 只读导入、`.stkcraft` 加固；CCSDS 无工程标准，XFDU（661.0-B-1）仅 V0.2 导出封装候选。详见 [file-format-parity.md](file-format-parity.md)。

| ID | 缺口 | 影响 | 依据/证据 | 工时（agent-hours） | 目标版本 | 状态 |
|---|---|---|---|---|---|---|
| FF1 | 原生 `.stkcraft` 容器/schema/迁移/原子写入加固未实现（版本化 JSON、schema 迁移链、staging+fsync 原子替换） | 没有自己的项目格式；崩溃/断电可能丢场景 | [architecture.md](architecture.md)；[file-format-parity.md](file-format-parity.md#原生格式-stkcraftv010-加固) | 20–28 | V0.1.0 | open |
| FF2 | TLE（2LE/3LE）读取未实现（校验、历元、异常与拒绝规则） | 最常见的外部轨道数据进不来 | [architecture.md](architecture.md)；公开 TLE 格式与 SGP4 论文 | 6–8 | V0.1.0 | open |
| FF3 | CCSDS OEM 读/写未实现（v2.0/v3.0、UTC、位置/速度、协方差读） | 与外部星历工具的交换断了 | CCSDS 502.0-B-3；[ccsds-parity.md](ccsds-parity.md) | 7–10 | V0.1.0 | open |
| FF4 | CSV 星历读/写未实现（列集、时间格式、单位） | 最通用的交换格式缺失 | [file-format-parity.md](file-format-parity.md#数值格式与单位规则) | 4–7 | V0.1.0 | open |
| FF5 | STK `.sc` 场景目录嗅探与主文件识别未实现（主文件 + 按对象文件如 `.sa` + Workbook；无公开 schema） | 无法带入既有 STK 场景 | [file-format-parity.md](file-format-parity.md#stk-sc-导入v010) | 8–12 | V0.1.0 | open |
| FF6 | 报告 CSV/TXT 导出未实现 | 报告只能看不能交付 | V0.1.0 范围 C7（[roadmap.md](roadmap.md)）；crate `report` | 2–4 | V0.1.0 | open |
| FF7 | 无文件语料与往返一致性测试（只有自造样本） | 保真度无法证明 | [file-format-parity.md](file-format-parity.md#语料计划) | 4–6 | V0.1.0 | planned |
| FF8 | CCSDS OMM 读取未实现（平均根数、TEME、SGP4 理论） | 无法从 OMM 批量建星 | CCSDS 502.0-B-3；V0.1.0 | 5–8 | V0.1.0 | planned |
| FF9 | CCSDS OPM 读/写未实现（单点轨道参数） | 与飞行动力学系统交换参数不方便 | CCSDS 502.0-B-3；V0.1.0 | 8–12 | V0.1.0 | planned |
| FF11 | CCSDS ADM 未实现（AEM/APM/ACM 读与写，504.0-B-2） | 姿态数据无法交换；传感器指向依赖手工 | CCSDS 504.0-B-2；V0.1.0 | 16–26 | V0.1.0 | planned |
| FF19 | CCSDS NDM/XML 读取未实现（505.0-B-3） | XML 形态的 NDM 进不来 | CCSDS 505.0-B-3；V0.1.0 | 5–8 | V0.1.0 | planned |
| FF20 | CCSDS NDM/XML 写入未实现（505.0-B-3） | 无法把结果以 XML NDM 交付 | CCSDS 505.0-B-3；V0.1.0 | 6–10 | V0.1.0 | planned |
| FF21 | CCSDS 时间码（301.0-B-4）读写未实现（ASCII Time Code A/B、UTC/TAI/GPS/TT/TDB 映射） | 时间标签无法与 CCSDS 系统交换 | CCSDS 301.0-B-4；V0.1.0 | 8–12 | V0.1.0 | planned |
| FF23 | CCSDS TDM 读/写未实现（503.0-B-2：测距/测速/跟踪数据） | 跟踪数据交换与 OD 前置缺失 | CCSDS 503.0-B-2；V0.1.0 | 8–12 | V0.1.0 | planned |
| FF24 | CCSDS CDM 读取未实现（508.0-B-1：交会数据消息） | 交会/碰撞数据无法交换 | CCSDS 508.0-B-1；V0.1.0 | 8–14 | V0.1.0 | planned |
| FF25 | CCSDS RDM 读取未实现（508.1-B-1：再入数据消息） | 再入/寿命分析数据无法交换 | CCSDS 508.1-B-1；V0.1.0 | 5–9 | V0.1.0 | planned |
| FF26 | CCSDS PRM 读取未实现（509.0-B-1：指向请求消息） | 指向请求不能与地面/载荷系统交换 | CCSDS 509.0-B-1；V0.1.0 | 5–8 | V0.1.0 | planned |
| FF27 | 无 NDM 一致性测试套件（全族自造样本、逐字段断言、负向用例；不复制标准原文） | CCSDS 合规无法证明 | [ccsds-parity.md](ccsds-parity.md)；[file-format-parity.md](file-format-parity.md#语料计划)；V0.1.0 | 8–12 | V0.1.0 | planned |
| FF28 | NAIF SPK 内核读取未实现（Type 2/3 Chebyshev、9/13 Lagrange/Hermite） | 深空/高精度星历只能靠解析级数 | NAIF SPK 公开文档；[file-format-parity.md](file-format-parity.md#naifspice-内核矩阵)；V0.1.0 | 22–34 | V0.1.0 | planned |
| FF29 | NAIF PCK/BPC 与文本 PCK 读取未实现（天体定向/形状/常数） | 行星/月球指向与固连系缺数据源 | NAIF PCK 公开文档；V0.1.0 | 8–12 | V0.1.0 | planned |
| FF30 | NAIF FK/LSK/meta-kernel 组装未实现（参考系、闰秒/时标、内核优先级） | 内核链无法组装；时标/参考系语义不完整 | NAIF FK/LSK 公开文档；V0.1.0 | 8–12 | V0.1.0 | planned |
| FF31 | NAIF CK 读取未实现（指向/姿态） | 高精度姿态只能靠预计算姿态文件 | NAIF CK 公开文档；V0.1.0 | 10–16 | V0.1.0 | planned |
| FF36 | `.sc` 对象树、时间、属性与可推导轨道导入未实现（属性→内部对象；轨道能推导则推导，不能则标记） | STK 工程文件进不来；迁移只能靠人工重建 | [adr/0004-project-formats.md](adr/0004-project-formats.md)；[file-format-parity.md](file-format-parity.md#stk-sc-导入v010)；V0.1.0 | 22–34 | V0.1.0 | planned |
| FF37 | `.sc` 未知/不支持内容逐项报告与保真分级未实现（缺失资源、未知对象、未识别文件；只读、不写回、不崩溃） | 导入结果不可信；用户不知道丢了什么 | [adr/0004-project-formats.md](adr/0004-project-formats.md)；V0.1.0 | 12–18 | V0.1.0 | planned |
| FF38 | `.sc` 目录外资源引用/Workbook/隐私处理未实现（路径不执行、不联网、报告不打印完整路径） | 导入他人场景可能带出本机路径或缺失资源 | [file-format-parity.md](file-format-parity.md#stk-sc-导入v010)；V0.1.0 | 3–8 | V0.1.0 | planned |
| FF10 | SP3-d 读/写未实现（GPS/精密星历、位置与钟差） | 精密定轨与导航用户无法使用 | IGS SP3-d 公开规范；V0.2.0 | 10–16 | V0.2.0 | planned |
| FF12 | STK 外部关键字文件（`.e`/`.a`/`.vd`/`.int`）读取未实现 | STK 用户的大量既有数据进不来 | STK DevKit/公开帮助（External Files）；V0.2.0 | 14–22 | V0.2.0 | planned |
| FF16 | 报告/图表样式库不支持（STK 样式存于场景/样式库，公开资料未发现独立 `.report`/`.graph` 文件） | 报告模板不能复用与共享 | STK 接口事实（未发现 `.report`）；V0.2.0 | 6–10 | V0.2.0 | planned |
| FF17 | CSV/星历变体与时间格式、区域格式支持有限 | 第三方 CSV 需要手工清洗 | [file-format-parity.md](file-format-parity.md#数值格式与单位规则)；V0.2.0 | 4–8 | V0.2.0 | planned |
| FF22 | CCSDS 时间码深化（二进制变体、CAL/区间组合、跨系统边界） | 部分地面系统只接受二进制时间码 | CCSDS 301.0-B-4；V0.2.0 | 2–3 | V0.2.0 | planned |
| FF34 | NDM 深化与交叉验证（XML Schema 校验、第三方解析器对照、非典型 message） | 全族“能读”不等于“读对” | [ccsds-parity.md](ccsds-parity.md)；V0.2.0 | 10–16 | V0.2.0 | planned |
| FF35 | 内核深化（SPK 其余类型评估、缓存与性能、损坏内核 fuzz） | 内核读取的覆盖与稳定性不足 | NAIF 公开文档；V0.2.0 | 10–16 | V0.2.0 | planned |
| FF39 | 无 XFDU（CCSDS 661.0-B-1）导出/归档封装候选评估；CCSDS 无工程/项目标准，XFDU 不替代 `.stkcraft` | 归档/交换封装候选未验证 | CCSDS 661.0-B-1；[ccsds-parity.md](ccsds-parity.md)；V0.2.0 | 8 | V0.2.0 | planned |
| FF13 | STK `.sc` 导入深化（Workbook/资源引用/写回评估；不承诺完整保真） | 深度互操作承诺不可给；V0.1.0 只做只读实验 | [file-format-parity.md](file-format-parity.md#stk-sc-导入v010)；V0.6.0 再评估 | 60–100 | V0.6.0 | open |
| FF14 | 地形/影像格式未实现（STK 影像清单；地形与 3D Tiles；AGI 地形 `.pdtt/.pdttx` 私有） | 真实地形遮挡与地表可视化无法实现 | 公开栅格规范；V1.0.0 | 75–120 | V1.0.0 | planned |
| FF15 | 无 3D 模型格式支持（glTF/OBJ；COLLADA、`.mdl` 已移除/弃用） | 场景只能是程序化几何 | 公开规范（glTF 2.0）；V1.0.0 | 30–48 | V1.0.0 | planned |
| FF18 | 项目文件加密/签名与完整性策略未定 | 涉密/分发场景缺保护 | [file-format-parity.md](file-format-parity.md#大小上限与敌对输入)；V1.0.0 | 12–20 | V1.0.0 | planned |
| FF32 | 不做 STK `.vdf`（Visual Data File，STK Viewer 打包） | 无公开规范；评审交付用 OEM/CSV/截图替代 | [file-format-parity.md](file-format-parity.md#vdf-与-vd-不是一回事) | 0（不做） | — | wontfix |
| FF33 | 不做 NAIF DSK（形貌内核） | V1.0 边界之外；地形走公开栅格与 3D Tiles | NAIF DSK 文档；产品范围决策 | 0（不做） | — | wontfix |

## 数值保真

数值保真占 12% 权重，V0.1.0 目标 **35%**：传播/坐标/访问基准、CCSDS/内核一致性、mathlib 出处与测试，以及 **Lean 形式化证明提升可审计性**（核心 FormulaSpec 标记 proved/unproved，不声称 SGP4/HPOP 全算法已证明）。任何“与 STK/CSPICE 一致”的说法必须先有 owner-run oracle 记录。

| ID | 缺口 | 影响 | 依据/证据 | 工时（agent-hours） | 目标版本 | 状态 |
|---|---|---|---|---|---|---|
| N1 | 传播器精度未实测（TwoBody <1e-9 km/天、J2 <1e-6 km/天、SGP4 <1e-6 km 均为 target） | 用户无法判断能不能替代 STK | [architecture.md](architecture.md)；[target-app-parity.md](target-app-parity.md) | 6–10 | V0.1.0 | open |
| N2 | SGP4 未与 Vallado 公开测试集逐例比对 | SGP4 实现级一致无法证明 | Vallado《Revisiting Spacetrack Report #3》测试集；crate `astro` 测试 | 4–6 | V0.1.0 | open |
| N3 | 帧转换未与 IERS/IAU 公开测试值核对（含岁差章动、极移、GMST/GAST） | 坐标误差会传导到访问与显示 | IERS Conventions、IAU 2006/2000A 测试值；crate `frames` | 6–9 | V0.1.0 | open |
| N4 | 访问事件细化容差未定义、未与暴力采样比对 | 区间端点误差不透明 | [architecture.md](architecture.md)；crate `access` | 5–8 | V0.1.0 | open |
| N5 | 解析星历与 STK 默认星历的差异未量化 | 月球/行星场景可能出现公里级系统差 | [target-app-parity.md](target-app-parity.md) | 5–8 | V0.1.0 | open |
| N6 | 数值 HPOP 与 STK 的差未实测（目标 <100 m/天，target, unverified） | 数值传播是“高精度”承诺的核心 | [architecture.md](architecture.md)；[target-app-parity.md](target-app-parity.md) | 5–9 | V0.1.0 | open |
| N14 | SPICE 内核插值未与 CSPICE（owner-run oracle）比对（SPK Type 2/3/9/13、PCK） | 内核“能读”不等于“算对” | NAIF 公开文档；CSPICE 仅 owner-run oracle；[file-format-parity.md](file-format-parity.md#naifspice-内核矩阵) | 5–8 | V0.1.0 | open |
| N15 | NDM 全族未与官方形态样本/第三方解析器比对（OEM/OMM/OPM/ADM/TDM/NDM-XML/CDM/RDM/PRM） | CCSDS 合规无法证明 | [ccsds-parity.md](ccsds-parity.md)；[file-format-parity.md](file-format-parity.md#语料计划) | 4–7 | V0.1.0 | open |
| N16 | CCSDS 时间码边界未测（ASCII A/B、闰秒、UTC/TAI/GPS/TT/TDB、跨日/年） | 时间标签在边界上错位 | CCSDS 301.0-B-4；crate `time`/`formats` | 4–7 | V0.1.0 | open |
| N17 | FK/LSK/PCK 组合后的参考系与时标语义未验证（内核优先级、TDB/TT、天体固连） | 同一 SPK 在不同内核链下结果不同 | NAIF FK/LSK 公开文档；V0.1.0 | 3–6 | V0.1.0 | open |
| N18 | NDM 负向用例与截断/超大消息未覆盖（各消息族的错误路径） | 错误路径崩溃或静默接受脏数据 | [ccsds-parity.md](ccsds-parity.md)；V0.1.0 | 5–8 | V0.1.0 | open |
| N7 | 无 owner-run STK oracle 流程与结果归档 | “与 STK 一致”的说法缺证据；CI 不装 STK | [target-app-parity.md](target-app-parity.md) | 8–12 | V0.2.0 | planned |
| N11 | 积分器精度与步长控制未基准（RK4/RKF45/DP8） | HPOP 的误差不可控 | 公开积分器文献；V0.2.0 | 12–20 | V0.2.0 | planned |
| N13 | 岁差章动/EOP 长周期外推误差未评估 | 2030 年后的场景精度不可知 | IERS 公告；V0.2.0 | 8–14 | V0.2.0 | planned |
| N8 | 重力场仅 8×8（无 EGM2008 高阶） | 低轨长期传播误差大 | 公开 EGM2008 文档；V0.3.0 | 15–24 | V0.3.0 | planned |
| N9 | 大气阻力、太阳光压、第三体、潮汐模型简化 | LEO/深空长期演化与 STK 差异扩大 | 公开模型文档；V0.3.0 | 45–65 | V0.3.0 | planned |
| N10 | 无相对论、固体潮/海潮、板块运动等改正 | 厘米级应用不可用 | IERS Conventions；V1.0.0 | 18–30 | V1.0.0 | planned |
| N12 | 无大地水准面/地形高度模型（仅椭球高） | 地面设施海拔与真实地形不符 | EGM96/EGM2008 公开文档；V1.0.0 | 15–25 | V1.0.0 | planned |

## 数学库

**双层数学**（M13 目标 65–105、M17 目标 60–100；本节合计 125–205）：① 运行时数值实现仍是纯 Rust 的 `stkcraft-mathlib`（可执行、可发布、MIT OR Apache-2.0）；② 形式化层 `stkcraft-formal` 是 Lean 4 包（依赖 **pinned mathlib4 commit**），写定义与证明：旋转/四元数复合、坐标变换恒等式、开普勒方程根唯一性（0≤e<1）、大地坐标/椭球恒等式、区间算术、数值方法基本性质等 **10–15 条**；**不声称证明 SGP4/HPOP 全算法**。FormulaSpec 增加 `lean` 引用（project/module/theorem/mathlibRev）与 `proofStatus`（proved/unproved/not-formalizable）。mathlib4/Lean 4 均为 Apache-2.0，但**不捆绑、不链接**，只作开发期证明工具；`cargo xtask lean` 是**发布前 owner-run 门**（不进共享 CI；CI 只查 `formal/` 清单与公式引用一致性），结果写发布检查表。详见 [mathlib.md](mathlib.md) 与 [formal-methods.md](formal-methods.md)。

| ID | 缺口 | 影响 | 依据/证据 | 工时（agent-hours） | 目标版本 | 状态 |
|---|---|---|---|---|---|---|
| ML1 | 无 mathlib crate 与 FormulaSpec 注册表（id、名称、领域、符号/LaTeX、出处、假设/范围、输入输出与单位、实现路径、测试、used_by、限制、版本） | 公式不可审计，无法证明算法来源 | [mathlib.md](mathlib.md)、[ADR-0005](adr/0005-mathlib-and-skills.md)；V0.1.0 | 9–14 | V0.1.0 | open |
| ML2 | 无出处门禁（书/论文/标准：作者、年份、章节/页码、DOI/URL；缺出处不得合并） | 来源无法核查；有误用/抄袭风险 | [mathlib.md](mathlib.md)；V0.1.0 | 5–8 | V0.1.0 | open |
| ML3 | 无数值方法公式的公开测试向量（积分/求根/插值） | 数值实现正确性无证据 | [mathlib.md](mathlib.md)；V0.1.0 | 8–13 | V0.1.0 | open |
| ML4 | 无时间与时标公式（闰秒/TAI/UTC/GPS/TT/TDB）的出处与测试 | 时间换算错误会污染所有数据 | [mathlib.md](mathlib.md)；V0.1.0 | 6–9 | V0.1.0 | open |
| ML5 | 无坐标与参考系公式（IAU 2006/2000A、IERS、SGP4 TEME）的出处与测试 | 坐标链不可信；与 STK 对不上 | [mathlib.md](mathlib.md)；V0.1.0 | 11–21 | V0.1.0 | open |
| ML6 | 无轨道力学公式（TwoBody/J2/J4/SGP4/HPOP 力模型/事件）注册条目 | 传播实现与文档脱节 | [mathlib.md](mathlib.md)；V0.1.0 | 9–15 | V0.1.0 | open |
| ML7 | 无访问与传感器几何公式（遮挡/仰角/区间细化/视场）条目 | 访问结果无法解释 | [mathlib.md](mathlib.md)；V0.1.0 | 5–8 | V0.1.0 | open |
| ML8 | 无覆盖 FOM 与统计/误差传播公式条目 | 覆盖指标不可审计 | [mathlib.md](mathlib.md)；V0.1.0 | 3–4 | V0.1.0 | open |
| ML9 | 无 `cargo xtask mathlib` 校验与 `docs/mathlib.md` 生成（缺 FormulaSpec/出处/测试/used_by 即失败） | 公式库会漂移；公共库无法发布 | [mathlib.md](mathlib.md)；V0.1.0 | 6–9 | V0.1.0 | open |
| ML10 | 无公式审计展示（报告/UI 显示算法出处） | 用户无法核对公式来源 | [mathlib.md](mathlib.md)；V0.1.0 | 3–4 | V0.1.0 | open |
| ML12 | 无 `stkcraft-formal`（Lean 4 包，依赖 pinned mathlib4 commit；只作规范与证明来源，不进产品二进制） | 形式化层缺失；mathlib4 无法用于证明审计 | [formal-methods.md](formal-methods.md)、[ADR-0007](adr/0007-mathlib4-lean.md)；V0.1.0 | 12–17 | V0.1.0 | open |
| ML13 | 无 10–15 个核心恒等式证明（旋转/四元数复合、坐标变换恒等式、开普勒方程根唯一性 0≤e<1、大地坐标/椭球恒等式、区间算术、数值方法基本性质） | 核心数学性质无机器证明；审计只能靠人读 | [formal-methods.md](formal-methods.md)；V0.1.0 | 18–35 | V0.1.0 | open |
| ML14 | FormulaSpec 缺 `lean` 引用（project/module/theorem/mathlibRev）与 `proofStatus`（proved/unproved/not-formalizable） | 公式与证明脱节；无法区分已证/未证 | [mathlib.md](mathlib.md)、[formal-methods.md](formal-methods.md)；V0.1.0 | 6–9 | V0.1.0 | open |
| ML15 | 无 `cargo xtask lean` 发布前 owner-run 门（`lake build`；不进共享 CI；结果写发布检查表） | 证明构建没有门禁；发布无法声明形式化结果 | [formal-methods.md](formal-methods.md)；V0.1.0 | 7–11 | V0.1.0 | open |
| ML16 | 无 Lean 工具链构建/缓存管理（elan/lake；GB 级缓存、分钟到小时构建；CI 只查 `formal/` 清单与公式引用一致性） | 构建成本不可控；共享 CI 会被拖垮 | [formal-methods.md](formal-methods.md)；V0.1.0 | 8–13 | V0.1.0 | open |
| ML17 | 无 Lean/mathlib4 升级与维护策略（pinned 版本升级、证明破坏修复、许可证记录、构建缓存更新） | 升级会破坏证明；版本漂移不可追溯 | [formal-methods.md](formal-methods.md)；V0.1.0 | 6–9 | V0.1.0 | open |
| ML18 | 无证明状态只读展示与 AI/知识包引用（报告/UI 显示 proved/unproved；诚实边界：不声称 SGP4/HPOP 全算法已证明） | 用户无法看到证明覆盖；容易过度宣称 | [formal-methods.md](formal-methods.md)、[knowledge-and-skills.md](knowledge-and-skills.md)；V0.1.0 | 3–6 | V0.1.0 | open |
| ML11 | 无公式库扩展、覆盖率统计与公共库发布流程 | 公式覆盖不足；无法作为公共库对外 | [mathlib.md](mathlib.md)；V0.2.0 | 6 | V0.2.0 | planned |

## 知识与技能

knowledge/skills（M14 目标 70–105）：版本化只读知识包 + 每个对象一个 skill（由 CommandSpec 与对象 schema 生成/校验），AI 先读知识包；证明状态与公式出处进入知识包引用。详见 [knowledge-and-skills.md](knowledge-and-skills.md)。

| ID | 缺口 | 影响 | 依据/证据 | 工时（agent-hours） | 目标版本 | 状态 |
|---|---|---|---|---|---|---|
| KN1 | 无 knowledge crate 与知识包（CommandSpec 目录、对象 schema、mathlib、skills、架构/标准文档索引；版本化 JSON） | AI 与人类都没有系统地图 | [knowledge-and-skills.md](knowledge-and-skills.md)、[ADR-0005](adr/0005-mathlib-and-skills.md)；V0.1.0 | 9–14 | V0.1.0 | open |
| KN2 | 无可检索索引（AI 与人类共用；离线可用） | 系统知识无法被检索 | [knowledge-and-skills.md](knowledge-and-skills.md)；V0.1.0 | 7–11 | V0.1.0 | open |
| KN3 | 无知识包生成/版本/漂移校验流程 | 知识包与源码不一致 | [knowledge-and-skills.md](knowledge-and-skills.md)；V0.1.0 | 4–6 | V0.1.0 | open |
| KN4 | 无 `system.knowledge` 自描述清单（AI 先读知识包再回答） | AI 无法“读懂系统” | [knowledge-and-skills.md](knowledge-and-skills.md)；V0.1.0 | 4–6 | V0.1.0 | open |
| KN5 | 无知识/技能面板与离线检索 UI 入口 | 无 AI 时人类无法检索同一知识包 | [knowledge-and-skills.md](knowledge-and-skills.md)；V0.1.0 | 4–6 | V0.1.0 | open |
| SK1 | 无 skills 注册表与 `skills/<object>/skill.json`（id、版本、对象类型、属性 schema、命令、约束、示例、文档引用、相关公式） | 每个对象的知识散落在代码里 | [knowledge-and-skills.md](knowledge-and-skills.md)；V0.1.0 | 9–14 | V0.1.0 | open |
| SK2 | 无 xtask skills 生成/校验（由 CommandSpec 与对象 schema 生成，防漂移） | skill 与命令/属性会漂移 | [knowledge-and-skills.md](knowledge-and-skills.md)；V0.1.0 | 7–11 | V0.1.0 | open |
| SK3 | 无 12 个 V0.1.0 对象 skills（Scenario/Satellite/Facility/Target/AreaTarget/Sensor/Constellation/Chain/Access/Coverage 占位/Planet/Star） | 对象级能力无法被 AI/检索消费 | [knowledge-and-skills.md](knowledge-and-skills.md)；V0.1.0 | 12–18 | V0.1.0 | open |
| SK4 | 无 MCP/CLI/控制通道只读暴露 skills | 自动化通道看不到对象能力 | [knowledge-and-skills.md](knowledge-and-skills.md)；V0.1.0 | 7–8 | V0.1.0 | open |
| SK5 | 无 AI 使用 skills 的流程（回答属性/命令/约束/示例/公式出处；生成通过 schema 校验的命令建议） | AI 回答缺依据、建议不可执行 | [knowledge-and-skills.md](knowledge-and-skills.md)、[ai.md](ai.md)；V0.1.0 | 7–11 | V0.1.0 | open |
| KN11 | 无 knowledge/skills 深化（更多对象、检索排序、AI 集成） | 知识面与检索质量不足 | [knowledge-and-skills.md](knowledge-and-skills.md)；V0.2.0 | 6 | V0.2.0 | planned |

## UI/UX

UI/UX 占 10% 权重，V0.1.0 目标 23%：界面地基、资料库/AI 面板、公式/知识/技能/套件面板；证明状态只读展示（可选）计入 U11 或后续。U9 是 `wontfix`（不复制 STK 图标/布局/字符串）。

| ID | 缺口 | 影响 | 依据/证据 | 工时（agent-hours） | 目标版本 | 状态 |
|---|---|---|---|---|---|---|
| U1 | UI 壳与主要面板未实现（Object Browser、Properties、Timeline、3D/2D 窗口、状态栏） | 没有可用的图形界面 | V0.1.0 范围 C6（[roadmap.md](roadmap.md)）；[ui-parity.md](ui-parity.md)；crate `ui-egui` | 31–54 | V0.1.0 | open |
| U2 | 键盘/快捷键/命令搜索未实现（命令面板、上下文菜单） | 高频用户效率低；可发现性差 | [ui-parity.md](ui-parity.md) | 6–7 | V0.1.0 | open |
| U3 | 主题、高 DPI、窗口布局与字体回退未实现 | 4K/多显示器下不可用；中文显示发虚 | [ui-parity.md](ui-parity.md)；craft-fonts 规则 | 3–5 | V0.1.0 | open |
| U11 | 资料库与 AI 助手面板未实现（导入/索引状态/引用/consent/降级提示） | C13/C14 没有可用界面；用户无法配置 | [standards-library.md](standards-library.md)、[ai.md](ai.md)；V0.1.0 | 9–13 | V0.1.0 | open |
| U5 | 无高级属性页与向导（轨道/姿态/约束/传感器逐页编辑） | 对象配置只能靠命令行/JSON | [ui-parity.md](ui-parity.md)；V0.2.0 | 18–28 | V0.2.0 | planned |
| U6 | 无报告/图表管理器 UI（报告模板、图表序列选择） | 报告能力只到预置项 | [ui-parity.md](ui-parity.md)；V0.2.0 | 12–20 | V0.2.0 | planned |
| U7 | 无 Analysis Workbench/计算对象 UI | 派生量与自定义分析不可视化操作 | [ui-parity.md](ui-parity.md)；V0.2.0 | 20–32 | V0.2.0 | planned |
| U8 | 无无障碍支持（AccessKit 树、高对比、全键盘操作） | 键盘与辅助技术用户被挡在外面 | [ui-parity.md](ui-parity.md)；V0.2.0 | 12–18 | V0.2.0 | planned |
| U10 | 3D 交互细节缺失（拾取、相机动画、视图保存/命名视图） | 演示与核对效率低 | [ui-parity.md](ui-parity.md)；V0.2.0 | 12–20 | V0.2.0 | planned |
| U4 | 无多窗口/可停靠工作区（STK 可平铺多个 3D/2D 窗口；布局存 Workbook） | 多视图对比分析效率低 | STK UI 事实（Workbook 布局）；V1.0.0 | 24–31 | V1.0.0 | planned |
| U9 | 不做像素级 UI 一致（菜单逐项、图标、颜色） | 明确不承诺；避免误导与侵权风险 | [AGENTS.md](../AGENTS.md)；净室规则 | 0（不做） | — | wontfix |

## 稳定性

稳定性占 9% 权重，V0.1.0 目标 25%：M0 骨架与质量门、首发“永不崩溃”承诺、资料库/AI/STK 导入敌对输入；S8 是 `wontfix`（wasm 上 `catch_unwind` 不生效）。

| ID | 缺口 | 影响 | 依据/证据 | 工时（agent-hours） | 目标版本 | 状态 |
|---|---|---|---|---|---|---|
| S1 | 无可运行骨架与质量门（workspace、xtask、CI：fmt/clippy/test/assets/layers/wasm/parity） | 没有门禁就没有稳定性；M0 的第一件事 | [roadmap.md](roadmap.md#m0-骨架与垂直切片)；Craft house rules | 7–10 | V0.1.0 | open |
| S2 | 无崩溃纪律与敌对输入测试（项目文件、TLE/OEM/CCSDS、内核、控制通道 JSON、CLI 参数） | 崩溃会丢场景；“永不崩溃”规则需要证据 | [AGENTS.md](../AGENTS.md)；Craft house rules rust 第 1 条 | 5–9 | V0.1.0 | open |
| S3 | 无回归基准与语料库运行（SGP4、IERS、CCSDS 一致性、访问区间、内核） | 改一处坏一处，没人发现 | [file-format-parity.md](file-format-parity.md#语料计划) | 7–10 | V0.1.0 | open |
| S4 | 首发 soak、崩溃恢复与撤销一致性未验证（长时动画、反复保存、异常退出） | 首版最怕“用两天就崩” | [target-app-parity.md](target-app-parity.md)；V0.1.0 验收门 | 7–8 | V0.1.0 | open |
| S5 | 控制通道安全未验证（仅回环、逐请求会话 token（0600）、请求大小/速率限额） | 本机其他进程可驱动应用 | [control-protocol.md](control-protocol.md) | 3–5 | V0.1.0 | open |
| S12 | 无资料库/AI 安全边界（PDF/XML 炸弹、API key 泄露、prompt injection、发送范围失控） | 用户资料与密钥风险；AI 可能被注入 | [standards-library.md](standards-library.md)、[ai.md](ai.md)、[SECURITY.md](../SECURITY.md)；V0.1.0 | 4–7 | V0.1.0 | open |
| S6 | 无自动保存/崩溃恢复（autosave、恢复提示、`.bak`） | 用户丢失未保存工作 | [file-format-parity.md](file-format-parity.md#原生格式-stkcraftv010-加固)；V0.2.0 | 6–10 | V0.2.0 | planned |
| S7 | 无 fuzz/随机命令序列测试（命令参数、undo/redo、保存往返） | 边界路径无人覆盖 | Craft 姊妹项目 `command_sequence_fuzz` 做法；V0.2.0 | 8–12 | V0.2.0 | planned |
| S9 | 无长时运行/内存泄漏基准（1000 星 × 24 h、3D 长动画、内核缓存） | 长时间任务分析会变慢或 OOM | [hardware-parity.md](hardware-parity.md)；V0.2.0 | 6–10 | V0.2.0 | planned |
| S11 | 无内核/NDM 敌对输入与校验测试（损坏 SPK、截断 NDM、错误 SHA-256、超大消息） | 不可信输入会崩解析器或读错数据 | [file-format-parity.md](file-format-parity.md#ccsds-ndm-族矩阵)；V0.2.0 | 4–7 | V0.2.0 | planned |
| S10 | 无审计日志/操作可追溯（谁在何时改了什么；AI 建议与执行记录） | 团队与评审场景缺证据链 | [control-protocol.md](control-protocol.md)、[ai.md](ai.md)；V0.6.0 | 10–15 | V0.6.0 | planned |
| S8 | wasm 上 `catch_unwind` 失效（panic 即中止） | 平台限制，不可修；必须以测试与代码纪律替代 | [AGENTS.md](../AGENTS.md)；wasm 目标现实 | 0（不做） | — | wontfix |

## 性能

性能占 5% 权重，V0.1.0 目标 25%：验收门硬指标与基准框架、PDF/索引、AI 延迟；[hardware-parity.md](hardware-parity.md) 另加 Lean 构建时间/缓存与 launcher 启动基准。

| ID | 缺口 | 影响 | 依据/证据 | 工时（agent-hours） | 目标版本 | 状态 |
|---|---|---|---|---|---|---|
| H1 | 启动 < 2 s 与 1000 星 × 7 天 × 60 s SGP4 传播 < 10 s 未实测（目标值） | 验收门写死的数字没有测量 | [hardware-parity.md](hardware-parity.md) | 5–8 | V0.1.0 | open |
| H2 | 无性能基准框架与回归门（基准表、机器口径） | 性能回归不可见 | [hardware-parity.md](hardware-parity.md) | 5–7 | V0.1.0 | open |
| H12 | PDF 文本抽取与资料库索引性能未基准（大 PDF、万份资料、首次索引/重建） | 资料库导入慢到不可用 | [hardware-parity.md](hardware-parity.md)；[standards-library.md](standards-library.md)；V0.1.0 | 8–12 | V0.1.0 | open |
| H13 | AI 延迟/流式/内存未基准（首 token、长回答、离线判定） | 助手卡顿或内存超限 | [hardware-parity.md](hardware-parity.md)；[ai.md](ai.md)；V0.1.0 | 6–9 | V0.1.0 | open |
| H3 | 访问计算性能未基准（多约束、大场景、长时段） | 访问是交互操作；慢十倍就不可用 | [hardware-parity.md](hardware-parity.md)；V0.2.0 | 12–20 | V0.2.0 | planned |
| H4 | 3D 渲染帧率未验证（60 fps、百万级轨道点、千颗卫星） | 可视化卡顿 | [hardware-parity.md](hardware-parity.md)；V0.2.0 | 12–20 | V0.2.0 | planned |
| H5 | 无并行传播/多线程（1000–10000 星批量） | 批量场景耗时不可接受 | [hardware-parity.md](hardware-parity.md)；V0.2.0 | 15–22 | V0.2.0 | planned |
| H6 | 大项目加载/保存吞吐未基准（100 MB 级、万级对象） | 打开历史项目会卡死 | [hardware-parity.md](hardware-parity.md)；V0.2.0 | 8–14 | V0.2.0 | planned |
| H9 | 无增量/缓存计算（访问结果与传播结果复用） | 重复计算浪费 | [hardware-parity.md](hardware-parity.md)；V0.2.0 | 8–14 | V0.2.0 | planned |
| H10 | SPICE 内核加载/插值性能未基准（如 1 GB SPK 加载 < 2 s、1M 查询/s，target） | 深空场景打开慢 | [hardware-parity.md](hardware-parity.md)；V0.2.0 | 6–10 | V0.2.0 | planned |
| H11 | NDM 大消息解析性能未基准（百万点 OEM/NDM-XML） | 大星历解析卡住 UI | [hardware-parity.md](hardware-parity.md)；V0.2.0 | 4–6 | V0.2.0 | planned |
| H7 | 无内存上限与流式星历读取 | 大星历/长时段会 OOM | [hardware-parity.md](hardware-parity.md)；V0.3.0 | 12–20 | V0.3.0 | planned |
| H8 | wasm 性能未优化（单线程、SIMD、内存上限） | 浏览器里只能“看”，不能算 | [hardware-parity.md](hardware-parity.md)；V0.3.0 | 10–16 | V0.3.0 | planned |

## 平台

平台占 3% 权重，V0.1.0 目标 60%：桌面四平台可运行、Web 可查看；P8 是 launcher/桌面文件关联与安装位置探测（V0.2）。P7 是 `wontfix`（不做移动端）。

| ID | 缺口 | 影响 | 依据/证据 | 工时（agent-hours） | 目标版本 | 状态 |
|---|---|---|---|---|---|---|
| P1 | 四平台桌面（Windows/macOS/Linux/FreeBSD）与 Web 查看构建、打包未实现 | 平台承诺没有产物 | V0.1.0 范围 C10（[roadmap.md](roadmap.md)）；[hardware-parity.md](hardware-parity.md#平台矩阵) | 13–20 | V0.1.0 | open |
| P2 | 签名/公证/分发依赖 owner 账号与证书 | macOS 公证、Windows 签名是发布阻塞项（人工） | [releasing.md](releasing.md) | 3–6 | V0.1.0 | open |
| P3 | 无 Flatpak/FreeBSD ports/包管理器分发（Homebrew、winget、AUR） | 安装门槛高 | [releasing.md](releasing.md)；V0.2.0 | 6–10 | V0.2.0 | planned |
| P4 | 无 ARM64 Windows/FreeBSD 与 CI 运行矩阵覆盖 | 目标平台矩阵有空白 | [hardware-parity.md](hardware-parity.md#平台矩阵)；V0.2.0 | 6–10 | V0.2.0 | planned |
| P5 | 无 GPU 后端兼容矩阵（wgpu：Vulkan/Metal/DX12/GL；STK 13.0 起要求 OpenGL 4.5） | 3D 在部分机器黑屏/崩溃 | [hardware-parity.md](hardware-parity.md)；V0.2.0 | 6–10 | V0.2.0 | planned |
| P6 | Web 端本地文件与大项目持久化受限 | 浏览器里不能当主力工具 | [hardware-parity.md](hardware-parity.md)；V0.2.0 | 8–12 | V0.2.0 | planned |
| P8 | 无 launcher/桌面文件关联与安装位置探测（Info.plist/WiX/MIME、<app>-<version>-<platform>-<arch> 命名与 SHA256SUMS） | 双击/关联/更新路径不可用 | [releasing.md](releasing.md)、[suite-integration.md](suite-integration.md)；V0.2.0 | 10–15 | V0.2.0 | planned |
| P7 | 不做移动端（iOS/Android） | 与 STK 一致；明确不投入 | [roadmap.md](roadmap.md)；产品定位 | 0（不做） | — | wontfix |

## 生态与自动化

生态与自动化占 5% 权重，V0.1.0 目标 55%：命令/通道/CLI/MCP、内核下载、资料库/AI 命令组、版本唯一来源、release notes（PR 生成 + parity delta，无手写 CHANGELOG.md）、launcher 套件注册；V0.2 跨应用调用、共享 store、发布自动化。详见 [versioning-and-changelog.md](versioning-and-changelog.md) 与 [suite-integration.md](suite-integration.md)。

| ID | 缺口 | 影响 | 依据/证据 | 工时（agent-hours） | 目标版本 | 状态 |
|---|---|---|---|---|---|---|
| E1 | 命令注册表、控制通道、CLI、MCP 未实现 | Agent 原生是核心卖点 | V0.1.0 范围 C9（[roadmap.md](roadmap.md)）；[control-protocol.md](control-protocol.md)、[cli.md](cli.md)、[mcp.md](mcp.md) | 18–27 | V0.1.0 | open |
| E11 | 无 NAIF 内核下载/校验/许可清单流程（SHA-256、署名、版本 pin；二进制不入主仓库） | 内核来源不可追溯；许可风险 | NAIF 内核规则；[file-format-parity.md](file-format-parity.md#naifspice-内核矩阵)；V0.1.0 | 4–7 | V0.1.0 | planned |
| E12 | AI/资料库命令组未接入统一命令表与 CLI/MCP（导入、索引、问答、consent） | 自动化通道缺新能力；四条入口不一致 | [standards-library.md](standards-library.md)、[ai.md](ai.md)；V0.1.0 | 8–12 | V0.1.0 | planned |
| E13 | 无版本唯一来源流程（workspace 根 Cargo.toml 的 [workspace.package] version；xtask version/set；About/--version/release 均读它） | 版本号漂移；发布不可复现 | [versioning-and-changelog.md](versioning-and-changelog.md)；V0.1.0 | 7–11 | V0.1.0 | open |
| E14 | 无 release notes 生成（由合并 PR 生成 + `git diff v<prev> v<this> -- docs/parity-checklist.md` 的 parity delta；无手写 CHANGELOG.md） | 发布说明靠手写/机翻，不可审计 | [versioning-and-changelog.md](versioning-and-changelog.md)；V0.1.0 | 5–11 | V0.1.0 | open |
| E15 | 无 ArtCraft launcher 套件注册（catalog id/显示名/品牌色/repo/bundle/former ids、桌面入口、文件类型注册；V0.1.0 注册与只读发现） | STKCraft 不在套件目录里；无法从 launcher 启动/关联文件 | [suite-integration.md](suite-integration.md)；V0.1.0 | 8–12 | V0.1.0 | open |
| E2 | 无脚本语言/批处理脚本（`.script` 式流程） | 重复流程要手工点 | [cli.md](cli.md)；V0.2.0 | 12–20 | V0.2.0 | planned |
| E8 | MCP 工具/资源覆盖面有限（仅 7 个工具、场景树资源） | Agent 驱动能力受限 | [mcp.md](mcp.md)；V0.2.0 | 6–10 | V0.2.0 | planned |
| E9 | 无包管理器/商店分发与自动更新 | 升级路径缺失 | [releasing.md](releasing.md)；V0.2.0 | 8–14 | V0.2.0 | planned |
| E16 | 无跨应用调用（launcher Launch{app,args}、各 app MCP/控制通道/CLI 互调；token/consent、只允许用户显式启动） | 套件内无法互操作；自动调用有安全风险 | [suite-integration.md](suite-integration.md)；V0.2.0 | 14–25 | V0.2.0 | planned |
| E17 | 无共享 craft-libs/craft-extensions store 读取与 Craft Anything 编排（主题/插件/资源、观察—重建） | 套件共享能力缺失 | [suite-integration.md](suite-integration.md)；V0.2.0 | 10–18 | V0.2.0 | planned |
| E18 | 无发布自动化（main 升版本→release 分支→CI 全平台签名→draft GitHub Release；RC 用 X.Y.Z-rc.N + workflow_dispatch） | 发布流程手工、易错 | [versioning-and-changelog.md](versioning-and-changelog.md)；V0.2.0 | 8–14 | V0.2.0 | planned |
| E19 | 无 craft-extensions store 集成（主题/插件/资源 manifest、trust tier、第三方默认关闭） | 扩展生态无法接入 | [suite-integration.md](suite-integration.md)；V0.2.0 | 8–12 | V0.2.0 | planned |
| E3 | 无 STK Connect 兼容层（文本命令、默认 TCP 5001、13.0.1 起默认不监听、13.1 增加 TLS/认证） | 存量 STK 自动化脚本无法迁移 | STK DevKit 公开文档（Connect）；V0.6.0 | 96–130 | V0.6.0 | planned |
| E5 | 无 STK Object Model 语义对标（COM 根对象/路径寻址/事件/单位偏好；以跨平台 API 提供等价语义） | 自动化脚本与工具链无法按对象模型迁移 | STK DevKit 公开文档（Object Model）；V0.6.0 | 35–55 | V0.6.0 | planned |
| E4 | 无完整 Python API（对标 PySTK/`ansys.stk` 0.3.0，MIT，可切 gRPC；V0.6.0 评估、V1.0.0 交付） | Python 用户无法自动化 | STK DevKit 公开文档（PySTK）；V1.0.0 | 58–90 | V1.0.0 | planned |
| E6 | 无插件 SDK（Rust/WASM 插件、自定义传感器/报告） | 生态无法扩展 | 公开插件形态（待核实）；V1.0.0 | 50–105 | V1.0.0 | planned |
| E7 | 无 STK Engine 类宿主/嵌入形态（进程内 API、无头运行时、gRPC 远程计算） | 无头服务与宿主集成能力弱 | STK DevKit 公开文档（Engine/STK X）；V1.0.0 | 50–75 | V1.0.0 | planned |
| E10 | 无 Data Federate/多用户协作与共享场景服务 | 团队协作缺失 | STK 能力清单（产品家族）；V1.0.0 | 40–62 | V1.0.0 | planned |

## 资料库

资料库（C13，M11 目标 100–155）：只读挂载、PDF 抽取（无文本层明确报错、不做 OCR）、多格式、SHA-256/元数据、redb+倒排索引、provenance、许可标记、安全上限、版本绑定；详见 [standards-library.md](standards-library.md)。

| ID | 缺口 | 影响 | 依据/证据 | 工时（agent-hours） | 目标版本 | 状态 |
|---|---|---|---|---|---|---|
| SL1 | 无用户资料库挂载（`~/.stkcraft/standards/` 用户级 + 项目级 `./standards/`；只读，不改用户文件） | 用户无法把自有标准作为校验/引用/AI 语料 | [standards-library.md](standards-library.md)；V0.1.0 | 9–12 | V0.1.0 | open |
| SL2 | 无 PDF 文本抽取（复用 craft-pdf；扫描件无文本层时明确报“无文本层”，不做 OCR） | 资料库最重要的一类输入读不进 | [standards-library.md](standards-library.md)；V0.1.0 | 13–20 | V0.1.0 | open |
| SL3 | 无多格式导入（纯文本/Markdown、XML/XSD、CCSDS KVN、JSON/JSON Schema） | 标准/资料格式多样，入库路径不全 | [standards-library.md](standards-library.md)；V0.1.0 | 10–15 | V0.1.0 | open |
| SL4 | 无入库元数据（SHA-256、文件名、格式、大小、页数、文档号/版本、标题、来源、许可、导入时间、文本层状态） | 无法引用/校验/审计 | [standards-library.md](standards-library.md)；V0.1.0 | 9–14 | V0.1.0 | open |
| SL5 | 无全文索引（元数据用 redb；全文自建倒排，中文按字/词、英文按词；索引可重建） | 资料库检索不可用；AI RAG 无检索基础 | [standards-library.md](standards-library.md)；V0.1.0 | 21–32 | V0.1.0 | open |
| SL6 | 无 provenance（报告/场景引用文档号+版本+SHA-256+页码） | 引用不可核查；不符合“可追溯”要求 | [standards-library.md](standards-library.md)；V0.1.0 | 9–14 | V0.1.0 | open |
| SL7 | 无许可/再分发标记（不可再分发资料不进导出包、不进语料仓库） | 再分发风险 | [standards-library.md](standards-library.md)；V0.1.0 | 5–8 | V0.1.0 | open |
| SL8 | 无资料库安全上限（PDF/XML 大小、页数、解压比、嵌套深度；拒绝目录穿越） | 敌对 PDF/XML 可耗尽资源 | [standards-library.md](standards-library.md)、[SECURITY.md](../SECURITY.md)；V0.1.0 | 8–12 | V0.1.0 | open |
| SL9 | 无一致性/版本绑定（用户声明采用某标准版本，校验场景/报告引用） | 无法证明“按哪版标准做的” | [standards-library.md](standards-library.md)、[ccsds-parity.md](ccsds-parity.md)；V0.1.0 | 7–11 | V0.1.0 | open |
| SL10 | 无资料库管理 UI 与导入流程（库路径、重建索引、删除/重扫、状态） | 用户无法管理资料库 | [standards-library.md](standards-library.md)；V0.1.0 | 8–12 | V0.1.0 | open |
| SL11 | 无资料库深化（OCR、增量索引、去重、跨库检索） | 扫描件与增量更新不可用 | [standards-library.md](standards-library.md)；V0.2.0 | 20–32 | V0.2.0 | planned |

## 本地化

本地化占 2% 权重，V0.1.0 目标 3%（i18n 深度）；英文正式文档是提交/发布交付物（L10–L11），不抬升本地化分数；L12–L13 字体/排版，L14 V0.2 持续维护。详见 [documentation.md](documentation.md) 与 [typography-and-style.md](typography-and-style.md)。

| ID | 缺口 | 影响 | 依据/证据 | 工时（agent-hours） | 目标版本 | 状态 |
|---|---|---|---|---|---|---|
| L1 | i18n 机制未实现（字符串目录、语言切换、日期/数字/单位区域格式） | 以后补语言要重写 UI | [localization-parity.md](localization-parity.md) | 4–7 | V0.1.0 | open |
| L2 | 中文 UI 首批未实现（本地化文档口径：核心 UI 路径 ≈70% 字符串，estimated；V0.1.0 深度目标 3%） | 中文用户可用性 | [localization-parity.md](localization-parity.md) | 3–7 | V0.1.0 | open |
| L9 | 资料库/AI 界面字符串与中文术语未定义（索引、引用、consent、降级提示） | 新面板的中文文案缺失 | [localization-parity.md](localization-parity.md)、[ai.md](ai.md)；V0.1.0 | 2–4 | V0.1.0 | open |
| L10 | 无英文正式文档（全量翻译 + 人工审校；中文工作文档给 owner，提交/发布必须有英文版 docs/en/ 镜像） | 对外提交/发布不可用；审阅者无法阅读 | [documentation.md](documentation.md)；V0.1.0 | 70–110 | V0.1.0 | open |
| L11 | 无中英双文档一致性 CI 门禁（状态行/修订历史/表格/链接两套齐全；机器翻译不得直接发布） | 两种语言会漂移；英文版可能漏内容 | [documentation.md](documentation.md)；V0.1.0 | 11–17 | V0.1.0 | open |
| L12 | 无字体接入（craft-fonts 的 manifest/OFL、CRAFT_FONTS_DIR 可选构建输入、无字体入库、系统回退、CJK 策略） | 中英文排版不可控；字体许可风险 | [typography-and-style.md](typography-and-style.md)、[ATTRIBUTION.md](../ATTRIBUTION.md)；V0.1.0 | 8–12 | V0.1.0 | open |
| L13 | 无统一格式检查（rustfmt max_width=150/use_small_heuristics=Max、clippy、状态行/标题/表格/代码围栏/命名） | 文档与代码风格不一致；评审成本高 | [typography-and-style.md](typography-and-style.md)；V0.1.0 | 3–5 | V0.1.0 | open |
| L3 | 中英双语未覆盖全部界面（核心路径见 L2；非核心按版本补齐，V1.0.0 达 100%） | 中文用户仍是二等公民 | [localization-parity.md](localization-parity.md)；V0.2.0 | 15–25 | V0.2.0 | planned |
| L6 | 无术语表与单位/区域格式规范（小数逗号、千分位、日期顺序） | 不同区域显示不一致 | [localization-parity.md](localization-parity.md)；V0.2.0 | 8–14 | V0.2.0 | planned |
| L7 | CLI/MCP/诊断消息未本地化 | 自动化用户看到英文错误 | [localization-parity.md](localization-parity.md)；V0.2.0 | 6–10 | V0.2.0 | planned |
| L8 | 无 CJK 字体回退与输入法兼容（craft-fonts 之外） | 中文显示方框/候选框错位 | Craft house rules 字体规则；V0.2.0 | 6–10 | V0.2.0 | planned |
| L14 | 无英文文档持续维护（新功能同步翻译、术语表更新、审校人轮值） | 英文版随版本落后 | [documentation.md](documentation.md)；V0.2.0 | 10–16 | V0.2.0 | planned |
| L4 | 其余语言未开始（zh-Hant、ja、ko、de 等；V0.3.0 之后按需求排序，V1.0.0 前补齐） | 国际市场缺失 | [localization-parity.md](localization-parity.md)；V1.0.0 | 45–75 | V1.0.0 | planned |
| L5 | 复杂文字整形与 RTL 未支持（阿拉伯语是否列入 V1.0.0 待评估） | 这些语言的界面不可读 | [localization-parity.md](localization-parity.md)；V1.0.0 | 18–30 | V1.0.0 | planned |

## AI 功能

AI 功能占 2% 权重，V0.1.0 目标 55%：DeepSeek provider、RAG（资料库+场景摘要+knowledge pack/skills+公式出处/证明状态引用）、consent/隐私、离线降级、建议命令需确认、AI 安全；AI5/AI6 是红线（零遥测、不伪造数据）。详见 [ai.md](ai.md)。

| ID | 缺口 | 影响 | 依据/证据 | 工时（agent-hours） | 目标版本 | 状态 |
|---|---|---|---|---|---|---|
| AI1 | Agent 工具描述与提示质量未评估（MCP/CLI 的可发现性） | Agent 能驱动但可能“不会用” | [mcp.md](mcp.md)；[ai.md](ai.md)；V0.1.0 | 3–6 | V0.1.0 | open |
| AI7 | 无 DeepSeek provider（OpenAI 兼容 `/chat/completions`，端点/模型可配置，流式可选，超时/重试/限流；模型与 API 版本待核实） | C14 的第一 provider 缺失 | [ai.md](ai.md)；V0.1.0 | 17–26 | V0.1.0 | open |
| AI8 | 无 RAG 检索（资料库倒排/BM25 + 场景摘要；回答附文档号/版本/哈希/页码） | 助手没有资料依据 | [ai.md](ai.md)、[standards-library.md](standards-library.md)；V0.1.0 | 19–30 | V0.1.0 | open |
| AI9 | 无“无证据就明说”的引用处理（不编造、不把无来源内容当结论） | AI 幻觉进入任务分析 | [ai.md](ai.md)；V0.1.0 | 6–10 | V0.1.0 | open |
| AI10 | 无 consent/隐私（默认关闭、首次启用显式同意发送范围、key 存 settings 0600、日志不含 key、可清除） | 用户资料与密钥风险 | [ai.md](ai.md)、[SECURITY.md](../SECURITY.md)；V0.1.0 | 9–14 | V0.1.0 | open |
| AI11 | 无离线降级（无 key/网络失败→本地检索+明确错误；资料库/校验不依赖 AI） | 离线用户不可用或看到含糊错误 | [ai.md](ai.md)；V0.1.0 | 6–10 | V0.1.0 | open |
| AI12 | 无“建议命令但不自动执行”（CommandSpec id+params 需用户确认，走正常命令路径） | AI 可能静默改场景 | [ai.md](ai.md)；V0.1.0 | 8–11 | V0.1.0 | open |
| AI13 | 无 AI 安全边界（prompt injection、资料库内容与模型输出视为不可信数据、禁止自动联网下载） | 被注入的文档可诱导越权 | [ai.md](ai.md)、[SECURITY.md](../SECURITY.md)；V0.1.0 | 7–11 | V0.1.0 | open |
| AI14 | 无 mock provider 与 prompt/引用/降级测试 | 关键路径无回归；真实 API 不能进 CI | [ai.md](ai.md)；V0.1.0 | 6–9 | V0.1.0 | open |
| AI15 | 无 token/成本/延迟显示与取消 | 长回答不可控 | [ai.md](ai.md)；V0.1.0 | 3–5 | V0.1.0 | open |
| AI16 | DeepSeek 默认模型/端点/版本未核实与固化 | 默认配置可能过期 | [ai.md](ai.md)；V0.1.0 | 2–4 | V0.1.0 | open |
| AI17 | 无 AI 会话历史/上下文裁剪（场景摘要与资料片段的长度控制） | 上下文溢出或费用失控 | [ai.md](ai.md)；V0.1.0 | 4–6 | V0.1.0 | open |
| AI18 | 无资料库问答评测集（引用准确率、无证据拒答率） | RAG 质量无法度量 | [ai.md](ai.md)；V0.1.0 | 5–8 | V0.1.0 | open |
| AI2 | 无助手扩展与其他 provider/多轮对话/报告生成（V0.2 深化） | 非专家用户门槛高 | [ai.md](ai.md)；V0.2.0 | 30–50 | V0.2.0 | planned |
| AI19 | 无资料库+AI 深化（增量索引、更多资料格式、跨库检索） | 资料库只覆盖首批格式 | [ai.md](ai.md)、[standards-library.md](standards-library.md)；V0.2.0 | 10–18 | V0.2.0 | planned |
| AI3 | 无智能报告解读/异常检测（访问异常、轨道告警） | 分析员要手工翻表 | V1.0.0 | 25–42 | V1.0.0 | planned |
| AI4 | 无本地模型集成与隐私边界（离线可用、数据不出机） | 涉密/离线用户不能上云 AI | 模型许可待评估；V1.0.0 | 18–28 | V1.0.0 | planned |
| AI5 | 不做遥测与训练数据上传 | 隐私承诺：默认零遥测；AI 只用本地/显式选择的模型 | [AGENTS.md](../AGENTS.md) | 0（不做） | — | wontfix |
| AI6 | 不生成/伪造轨道或星历数据 | 数值必须可溯源；AI 只能解释与辅助 | [architecture.md](architecture.md) | 0（不做） | — | wontfix |

## 优先级前 20

下表按“缺了它工作流或验收门就跑不通”排序；前 8 项对齐 [ROADMAP.md 的 Upcoming](../ROADMAP.md#upcoming)，之后是 CCSDS/内核、STK 导入、mathlib/形式化、skills、时间政策、英文文档的关键行。

| 排名 | ID | 为什么排这里 | 目标版本 |
|---|---|---|---|
| 1 | S1 | 没有 workspace、xtask 与 CI 门禁，后面每一行都不可验证 | V0.1.0 |
| 2 | F1 | 场景、对象树、时间系统是全部功能的地基 | V0.1.0 |
| 3 | F2 | 坐标系与 EOP 决定所有数字对不对 | V0.1.0 |
| 4 | F3 | 传播是核心输出；SGP4 先行 | V0.1.0 |
| 5 | F25 | 闰秒冻结 2027-05-20 自动生效；时间标签是验收门 8 的一部分 | V0.1.0 |
| 6 | N2 | SGP4 公开测试集是传播的验收尺子 | V0.1.0 |
| 7 | N3 | IERS/IAU 测试值决定帧转换是否可信 | V0.1.0 |
| 8 | F4 | 没有设施与传感器，访问无从谈起 | V0.1.0 |
| 9 | F5 | 访问是 STK 最常用的分析动作 | V0.1.0 |
| 10 | F6 | 看不到结果就无法核对；3D/2D 是工作面 | V0.1.0 |
| 11 | F7 | 报告与图表让分析可交付 | V0.1.0 |
| 12 | FF1 | `.stkcraft` 是原生保存格式，先加固 | V0.1.0 |
| 13 | FF5 | STK `.sc` 目录嗅探是工程格式导入的入口 | V0.1.0 |
| 14 | FF36 | 对象树/时间/属性/可推导轨道导入，M9 主体 | V0.1.0 |
| 15 | FF21 | 时间码是 NDM/导入时间标签的基础（含冻结后无 23:59:60） | V0.1.0 |
| 16 | FF27 | 没有 NDM 一致性套件，CCSDS 合规无法证明 | V0.1.0 |
| 17 | ML9 | `xtask mathlib` 门禁让出处/测试/used_by 可执行 | V0.1.0 |
| 18 | ML13 | 10–15 条核心恒等式证明是形式化层的交付物（M17） | V0.1.0 |
| 19 | ML15 | `xtask lean` 发布门让证明构建可审计；不进共享 CI | V0.1.0 |
| 20 | L10 | 英文正式文档是提交/发布必需；审校不可省 | V0.1.0 |

排序不是排期承诺；排期以 [roadmap.md](roadmap.md) 与 [ROADMAP.md](../ROADMAP.md) 的 Upcoming 为准。

## 待核实

1. **Lean 构建成本与缓存**：mathlib4 构建是 GB 级缓存、分钟到小时级；本地缓存放置、CI 只查清单一致性的边界、发布前 owner-run 门的耗时需实测。
2. **pinned mathlib4 版本升级策略**：升级 Lean/mathlib4 会破坏证明；需要固定的升级窗口、证明修复流程与许可证/署名记录。
3. **10–15 条证明的选取**：核心恒等式优先级（旋转/四元数复合、坐标变换、开普勒根唯一性、大地坐标/椭球、区间算术、数值方法性质）与“可形式化/不可形式化”的判定标准需评审。
4. **FormulaSpec 的 lean/proofStatus 语义**：proved/unproved/not-formalizable 三态如何与文档/报告/知识包同步；缺 lean 引用时是否阻断发布需定。
5. **形式化层的诚实边界**：不证明 SGP4/HPOP 全算法、不声称“全部公式已形式化”；对外措辞需一次确认。
6. **Lean 工具链不捆绑/不链接**：mathlib4/Lean 只作开发期证明工具，产品二进制不含 Lean 运行时；formal/ 的 Lean 源文件属仓库代码（非 Rust），需 ADR 例外说明。
7. **闰秒冻结的落地细节**（CGPM 2026：2027-05-20 起停止插入闰秒、UTC–UT1 允许 3600 s；冻结偏移 37 s）：外部数据源更新节奏、2035 年前例外、负闰秒历史（无）。
8. **英文正式文档的审校资源**：docs/en/ 全量镜像、术语表、审校人轮值；机器翻译不得直接发布。
9. **ArtCraft launcher catalog/protocol、craft-extensions trust tier、craft-fonts manifest/CJK 许可、release notes 生成脚本、跨应用调用安全边界**：按 [suite-integration.md](suite-integration.md) 与 [versioning-and-changelog.md](versioning-and-changelog.md) 核实。
10. **版本阶梯 vs 分版本行合计**：全局 1,260–1,950 / 3,840–5,890 精确；行按归属的版本合计与阶梯不逐版相等，需 planner/Lead 决定是否要求逐版对齐。

以上条目在核实后更新对应行、状态与 [Revision history](#revision-history)，不新增临时性占位条目。

## Revision history
| 日期 | 变更 | 摘要 |
|---|---|---|
| 2026-11-08 | minor | 评审修订（第六轮）：新增 mathlib4/Lean 4 形式化层缺口 ML12–ML18（`stkcraft-formal` Lean 4 包 + pinned mathlib4、10–15 条核心恒等式证明、FormulaSpec 的 lean/proofStatus、`cargo xtask lean` 发布前 owner-run 门、Lean 构建/缓存管理、升级维护、证明状态展示与诚实边界）；数值维度目标 35%；V0.1.0 逐行 1,260–1,950、全量 3,840–5,890；218 行 |
| 2026-11-08 | minor | 第五轮：闰秒冻结政策、英文正式文档、版本/changelog、字体/排版、ArtCraft 套件互联；211 行（旧口径工时已作废） |