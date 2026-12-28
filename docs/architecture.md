> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** major · **Target:** Ansys STK 13.1.0（2026 R1 基线）

# STKCraft 架构（Architecture）

本文保留 V0.1.0 架构设计合同。仓库已有可运行实现，但不能据此宣布全部目标已交付。[全局规划](project-plan.md)记录当前核查的实现边界、偏差与迁移顺序；下文规模、性能和精度仍是历史 estimated/target，未经测量不能改称 measured。已实现的统一渲染路径见 ADR 0008。

本文与接口文档配套：控制通道见 [control-protocol.md](control-protocol.md)，命令行见 [cli.md](cli.md)，MCP 见 [mcp.md](mcp.md)，文件格式见 [file-format-parity.md](file-format-parity.md)，用户资料库见 [standards-library.md](standards-library.md)，AI 助手见 [ai.md](ai.md)。

V0.1.0 在原有 C1–C10 之上增加 **C11 适用 CCSDS 科学交换、C12 NAIF/SPICE 内核、C13 用户资料库、C14 DeepSeek 接入、C15 数学公式库 mathlib、C16 知识包与对象 skills、C17 STK 工程格式只读导入、C18 时间政策（闰秒冻结/表驱动）、C19 ArtCraft 套件注册与互联**；同时交付英文正式文档、版本/变更记录/字体规则，以及 **M17 Lean 4/mathlib4 形式化层**（开发期证明工具，不进入产品运行时）。对应地，V0.1.0 剩余工时为 **1,260–1,950 agent-hours**、全对标剩余 **3,840–5,890**，功能广度 ≈17%（≈90/540；其中与 STK 同功能项约 60/540 ≈11%），就绪度 ≈30%（30.1）。

外部数据交换遵循 **CCSDS-first**：NDM 族（ODM 502.0-B-3、ADM 504.0-B-2、TDM 503.0-B-2、NDM/XML 505.0-B-3、CDM 508.0-B-1、RDM 508.1-B-1、PRM 509.0-B-1、时间码 301.0-B-4）统一经 `formats::ccsds` 读写；NAIF/SPICE 内核经 `ephem::kernel` 自研读取。依据、许可与替代方案见 [ADR 0002](adr/0002-ccsds-first-and-spice-kernels.md)；规范库索引与采纳矩阵见 [ccsds-standards.md](ccsds-standards.md) 与 [ccsds-parity.md](ccsds-parity.md)。

全库研究地图见[CCSDS 分析指南](ccsds-library-guide.md)与[逐系列用途目录](ccsds-document-catalog.md)：496 份 PDF 对应 245 个实际编号、255 个编号颜色系列。范围审查不证明现行性或实现符合性；科学消息、任务服务、链路协议、元数据和归档分层处理，不因资料齐备扩大交付承诺。


**当前纠偏基线：** [设计校准](design-realignment.md)记录 A01–A12 冲突；当前执行以已确认的科学交换和运行时合同为准。下文版本标签与估算表保留为历史目标，不是现行实现或符合性声明。


**合并更新，2026-11-10（代码 331dcba）：** 已整合代码使用整数纳秒 `Epoch`/`TimeSpan` 和原生 schema 11，拒绝旧 schema；部分数值路径仍保留 `TaiSeconds(f64)`，全链路时间统一未完成。下文 schema 8/9 及纯浮点现状记录属于早期快照，不覆盖[当前时间计划](time-system-plan.md)。本次整合不改应用源码。

## 双端前端与统一计算后台

用户于 2026-11-09 确认：Web 与独立程序必须调用同一计算后台契约，重计算离开前端交互线程，前端负责显示与仿真结果播放。完整的部署、接口、NAIF 数据、任务和验收合同见[主程序运行时设计](runtime-and-data-services.md)。这是当前架构方向，不是已实现远端服务或完整浏览器程序的声明。

- **本机和远端共用科学核心。** 独立程序默认运行本机后台并可离线使用；Web 默认连接显式配置的 Rust 后台。两端都可连接受支持的远端部署，离线 Web Worker 作为受限配置另行验收。
- **计算、数据和分发分开。** Engine 与 time/frames/ephem/astro/access/report 执行科学计算；NAIF 数据服务取得并校验所需字节；分发端保存不可变原件和块。远端计算后台复用同一科学核心，不把科学选择交给下载器。
- **前端消费状态。** 相机、拾取、GPU 渲染和显示插值留在前端，轨道传播、访问求解、姿态与科学报告在后台。显示插值不能反向成为科学输入。
- **状态一致性。** 每项任务固定场景修订、请求身份、数据快照、时间/frame/origin 和模型版本；旧异步结果不得覆盖新场景。准备屏障完成后才运行求解，内部不临时联网。
- **统一接口与生命周期。** LocalClient 与 HTTPS/WSS RemoteClient 共用命令/任务/产物合同；现有 control/MCP 是适配器。一次性 CLI 等待本机任务完成，远端 detach、重连和持久产物必须独立实现并声明。

下文保留历史目标与模块说明；涉及默认解析星历、可选 NAIF 或 Web 无内核的旧设计，以本节、更新后的 NAIF/WASM 小节和运行时合同为准。当前具体实现偏差仍须按证据迁移。

## 设计原则

**2026-11-09 用户确认的交换约束：** 所有模型的科学数据交换采用适用 CCSDS 蓝皮书的原生定义、格式和官方 schema；不另造平行科学标准或默认 Protobuf/DYN 式中间层。NAIF 原件保留其自身格式，计算与显示是标准语义的软件实现。标准映射缺口、服务/实现信息和符合性边界见[科学数据交换](scientific-data-exchange.md)，本约束不构成全族已经实现的声明。

1. **净室（clean room）。** 只依据公开规范、公开测试向量与对 STK 的黑盒观察实现；不读取、不反汇编、不复制 STK 的代码、资源、字符串与帮助文本。规则见 [ADR 0001](adr/0001-clean-room-and-open-standards.md)。
2. **分层与可替换 UI。** 计算与文档模型不依赖任何 GUI 库；`ui-egui` 是最上层的可替换外壳（swappable shell）。无头模式不是降级模式，而是同一条引擎路径。
3. **一切皆命令（everything is a command）。** 每个用户可见动作注册为一条 `CommandSpec`；菜单、快捷键、命令行、CLI、控制通道与 MCP 走同一张命令表，行为一致。
4. **科学上下文明确。** 计算视图采用具名历元的 TAI、ICRF km/km/s 与弧度；输入解析、时标/框架/单位转换和输出也有科学边界，不仅发生在显示层。保留原消息的 frame/origin、单位、表示及关联信息；缓存计算视图不替代原件。
5. **永不崩溃。** 生产代码禁止 `unwrap`、`expect`、`panic!` 与 `unsafe`；输入视为敌意数据；引擎边界用 `catch_unwind` 兜底。该规则优先于功能开发。
6. **公开规范优先（CCSDS-first）。** 外部轨道/姿态/跟踪数据以 CCSDS NDM 族为规范基线，星历/时间/坐标追溯到 IERS、IAU、WGS84 与 NAIF 公开文档；实现与测试只用规范语义与自写向量，绝不复制标准正文。
7. **文件自描述、可迁移。** 原生格式带整数 `schemaVersion` 与显式迁移链；读不了的文件干净报错，不猜测、不丢数据。
8. **Agent 原生。** 无头计算、结构化输出、确定性算法、显式资源上限，从第一行设计就按"被程序驱动"来设计。
9. **AI 是可选助手。** AI 只做检索、解释与建议；默认关闭、默认不外发任何内容、绝不自动执行命令或修改场景。关闭 AI 后，资料库、CCSDS、内核与全部数值计算照常工作。

## 分层与 crate

V0.1.0 的 crate 名与层次固定，依赖方向是合同目标；`cargo xtask layers` 已检查全部 21 个真实 workspace 包及声明依赖（审查 D01/D02）。总规模约 **150–237 kLOC（estimated，不含形式化层）**。

| 层 | crate | 职责 | V0.1.0 预估规模（kLOC，estimated） |
|---|---|---|---:|
| L0 | `time` | TAI/UTC/GPS/TT/TDB 时间系统、版本化闰秒政策表（CGPM-2026：2027-05-20 后冻结、偏移 37 s）、历元、时长与时间区间、时间格式（ISO 8601、UTCG、JD、MJD、场景秒）；历法运算经 `chrono` | 4–6 |
| L0 | `math` | 向量/矩阵/四元数、单位与角度、插值（含 Chebyshev 与三次 Hermite）、数值积分（RK4/RKF45/DP8）、求根（Brent/二分）、区间运算、复数与特殊函数 | 5–8 |
| L0 | `frames` | 参考系与转换链（ICRF/GCRF/ITRF/TOD/MOD/TEME/天体固连/站心 NED/ENU/本体）、IAU 2006/2000A 岁差章动、极移、GMST/GAST、WGS84 大地坐标与椭球几何 | 7–11 |
| L0 | `ephem` | 天体常数（WGS84、EGM2008 子集、GM）、解析星历（VSOP87/ELP2000 级）、EOP 表读取与插值、天体固连姿态（IAU WGCCRE）；`kernel` 子模块：自研 NAIF 内核读取（SPK 2/3/9/13、BPC/文本 PCK、FK/LSK/CK/meta-kernel；DSK 不做，V1.0 前评估），内核为只读数据源，输出内部 ICRF 状态 | 13–18 |
| L0 | `astro` | 轨道状态与根数、TwoBody/J2/J4、SGP4/SDP4、数值传播与力模型、事件检测（升降交点、近远地点、地影、访问事件）、轨道几何与星下点 | 12–18 |
| L0/L1 | `mathlib`（发布名 `stkcraft-mathlib`） | 公共公式库：FormulaSpec 注册表（id、符号/LaTeX、出处、假设、单位、used_by、测试、限制、`lean` 引用与 `proofStatus`）、按域参考实现（数值方法/时间/坐标/轨道/访问几何/传感器/覆盖 FOM/统计）、`xtask mathlib` 出处与测试门禁；纯 Rust，可提升到 craft-libs | 12–18 |
| L1 | `scenario` | 文档模型：Scenario、对象树、对象类型与属性 schema、单位制、时间段、校验、序列化与迁移钩子 | 7–10 |
| L1 | `access` | 约束求值、自适应采样与事件细化、区间求解器、访问对象、访问报告数据 | 5–8 |
| L2 | `render` | wgpu 3D 场景图（地球、轨道、星下点、传感器、访问连线、星空、光照）、2D 地图、相机、拾取、无头渲染；允许 wgpu，禁止 egui | 10–15 |
| L2 | `report` | 报告模板与表格、CSV/TXT 写出、图表序列与 SVG/PNG 生成 | 4–6 |
| L2 | `knowledge` | 系统知识包：命令目录（CommandSpec）、对象 schema、mathlib 注册表、skills 注册表、时间政策与套件 apps 目录、文档索引；生成版本化 JSON 与可检索索引；人类检索与 AI 共用的单一事实源；生成在构建期，运行期只读 | 6–9 |
| L3 | `formats` | `.stkcraft` 容器（原生、schema 迁移、原子写）、TLE/OEM/SP3/CSV 读写、`.sc` 场景目录只读导入（保真分级 A–D、未知项报告、不写回）、XFDU 导出评估；`ccsds` 子模块：NDM 全族（ODM/ADM/TDM/CDM/RDM/PRM/NDM-XML/时间码）schema 驱动读写与错误定位 | 12–17 |
| L3 | `standards` | 用户资料库：PDF/文本/XML/KVN/JSON Schema 导入、SHA-256、元数据、文本抽取、倒排索引（redb）、来源/许可/版本 provenance、检索接口；只读、local-first、默认不外发 | 8–12 |
| L3 | `ai-api` | Provider/config/consent/RAG 契约，不含 HTTP 实现；引擎可注入的服务端口 | — |
| L3 | `engine` | Session、命令注册表、命令语言、时间控制器、撤销/重做、选择、校验、后台计算作业、无头执行 | 12–18 |
| L4 | `automation` | 控制通道服务器、MCP server、CLI 桥、脚本执行；只依赖 `engine` 及以下，不依赖 `ui-egui` | 5–8 |
| L4 | `ai` | AI 助手：provider 抽象（`craft-ai-core` 契约）、DeepSeek 客户端、RAG 检索（standards + 场景摘要）、引用组装、命令建议、consent 与作业；默认关闭，不自动执行，不依赖 `ui-egui` | 7–11 |
| L4 | `suite` | ArtCraft 套件集成：launcher catalog 注册、桌面入口/文件类型、安装探测、跨应用只读发现、`Launch{app,args}` 与共享 store 适配；只允许用户显式启动，不自动安装，不自动运行 | 4–6 |
| L5 | `ui-egui` | egui 外壳：Object Browser、属性面板、3D/2D 窗口、时间条、访问/报告/图表、菜单与快捷键、主题、i18n | 15–22 |
| app | `stkcraft` | 桌面应用（eframe/wgpu），组装 engine + render + ui-egui；ArtCraft 套件注册（launcher catalog、桌面入口、文件类型、`Launch{app,args}`） | 2–4 |
| app | `stkcraft-cli` | `run/info/new/export/report/convert/mcp/version` | 2–3 |
| app | `stkcraft-web` | Rust/WASM 前端，经统一计算客户端调用后台；离线 Worker 为单独验收的能力子集，无原始 TCP 服务端 | 1–2 |
| tool | `xtask` | `ci`、`layers`、`parity`、`assets`、`version`、`stats`、`i18n-report`、`lean`（owner-run 发布门） | 2–3 |
| tool | `formal/`（`stkcraft-formal`） | Lean 4 + pinned mathlib4 形式化包：定义与证明 10–15 个核心恒等式；`cargo xtask lean` 在发布前 owner-run；不链接、不进产品二进制、不计 kLOC | — |
| **合计** | | | **≈ 150–237** |

**依赖方向。** 下层不能依赖上层；同层依赖必须无环。L0 的基础链是 math/time→frames→ephem→astro，mathlib 的有来源公式保持与 scenario/UI 独立。L2 knowledge 接收调用方传入的描述数据，不能为了发现命令反向导入 L3 engine。L3 ai-api 提供 provider/config/consent/RAG 契约，L3 engine 仅依赖契约，L4 ai 实现 HTTP，由应用装配入口明确注册工厂。真实 Cargo metadata 检查所有 normal/dev/build/target 与改名依赖；未知 workspace 包不能静默漏检。L5 以下禁止 GUI 依赖，仅 render 可使用 wgpu。Cargo 拒绝依赖环。已核对边界见[设计审查](design-review.md)，状态服务迁移见[全局规划](project-plan.md)。

## 依赖与许可

依赖选择先过 Craft 许可白名单，再看是否必要；新依赖必须在变更说明里写用途、许可证与替代方案。V0.1.0 的计划依赖如下（许可证以 SPDX 为准，最终以构建清单审计为准）：

| 依赖 | 用途 | 许可 | 状态 |
|---|---|---|---|
| `chrono` | 历法与时间格式化（内部时间仍是 TAI 秒） | MIT OR Apache-2.0 | 允许 |
| `nalgebra` | 向量/矩阵/四元数 | Apache-2.0 | 允许 |
| `serde` / `serde_json` | 项目文件与协议序列化 | MIT OR Apache-2.0 | 允许 |
| `wgpu` | 3D/2D 渲染与无头渲染 | MIT OR Apache-2.0 | 允许 |
| `egui` / `eframe`（Craft fork） | UI 外壳 | MIT OR Apache-2.0 | 允许 |
| `quick-xml` 类 XML 解析 | NDM/XML 505.0-B-3 读取 | MIT | 候选，需审计 |
| `craft-pdf`（共享） | 资料库 PDF 文本抽取（扫描件无文本层时报错，不做 OCR） | MIT OR Apache-2.0 | 允许（新增） |
| `craft-ai-core`（共享） | AI provider/job/consent 契约 | MIT OR Apache-2.0 | 允许（新增） |
| `redb` | 资料库元数据与索引的嵌入式存储 | MIT OR Apache-2.0 | 允许（新增） |
| `ureq` 或 `reqwest` + rustls | HTTPS 客户端：AI provider 与内核下载 | MIT OR Apache-2.0 | 二选一，需审计 |
| `sha2` | 资料/内核/下载的 SHA-256 | MIT OR Apache-2.0 | 允许（新增） |
| `flate2` | 压缩数据解压（PDF 与容器） | MIT OR Apache-2.0 | 允许（已有） |
| `criterion` 等 | 仅开发期基准/测试 | MIT OR Apache-2.0 | 允许（dev-dependency） |

**不是依赖、也不链接：**

| 组件 | 许可/性质 | 处理 |
|---|---|---|
| CSPICE / NASA SPICE Toolkit | NAIF 规则：商用免费，但未修改 toolkit 的再分发需 NAIF 书面许可；非 OSI 开源；C 库 | 不链接、不捆绑；仅 owner-run 黑盒 oracle 与公开文档来源 |
| ANISE | MPL-2.0 | 不作依赖；只作内核格式与行为的参考 |
| hifitime | MPL-2.0 | 不作依赖；时间语义只作参考，日历仍走 `chrono` |
| nyx-space | AGPL-3.0（premium 另售商业许可） | 不作依赖；不读其源码；最多以黑盒方式跑合成用例做 oracle |
| NAIF 内核数据 | 数据（非代码），按原始提供者的许可/项目限制逐项核验 | 不入主仓库；必需基础资源与按需任务资源均固定 SHA-256/署名/许可；历史 [ADR 0002](adr/0002-ccsds-first-and-spice-kernels.md) 的可选部署假设由运行时合同更新 |
| SQLite / 任何 C 数据库 | 不是纯 Rust，引入 C 依赖 | 不用；元数据用 `redb` |
| 云向量库 / 托管 RAG 服务 | 会把资料外发，且引入网络依赖 | 不用；检索在本地用倒排索引 |
| 其他大模型 provider | 需要各自的许可与数据边界评审 | V0.1.0 不交付；接口可扩展，另立 ADR |

MPL-2.0 与 AGPL-3.0 一律不在依赖集合内：前者不在 Craft 白名单，后者与 MIT OR Apache-2.0 分发不兼容。CSPICE 的 C FFI 需要 `unsafe`，违反本仓库"禁止 unsafe"的硬规则；这也是自研 `ephem::kernel` 的直接原因。

**mathlib 与 knowledge 不新增外部依赖。** 两者都是纯 Rust：mathlib 只依赖 `time`/`math`/`serde`（LaTeX 以字符串保存，不引入排版引擎）；knowledge 只依赖 `serde` 与构建期生成的注册表数据，索引在进程内构建（V0.1.0 不引入搜索数据库）。公式出处与 skills 都是版本化 JSON，随源码分发，不联网抓取。

**Lean 4 / mathlib4 是开发期证明工具，不是产品依赖。** 两者均 Apache-2.0（在白名单内），但**不链接、不捆绑、不进入产品二进制**；`formal/` 是 Lean 4 包，pin 住 mathlib4 的 commit，只用于定义与证明核心恒等式。工具链（elan/lake）与 mathlib4 构建体积/时间都很大（GB 级缓存、分钟到小时级），因此不进入共享 CI，只作为发布前 owner-run 门（见「形式化层」）。`formal/` 的 Lean 源文件属于仓库代码（非 Rust），按 ADR 例外说明记录，不违反「native app 只用 Rust」的产品约束。

## V0.1.0 范围（C1–C19）

V0.1.0 是"核心系统 + 适用 CCSDS 科学交换 + NAIF/SPICE 内核 + 用户资料库 + DeepSeek 接入 + 公式库/知识包 + STK 工程只读导入 + 时间政策 + ArtCraft 套件注册"的版本。原 C1–C10 保持，新增 C11–C19；CCSDS、内核、STK 工程导入、时间政策与套件注册都在 V0.1.0 验收范围内。

| 编号 | 能力 | V0.1.0 交付内容 |
|---|---|---|
| C1–C10 | 核心系统（原范围） | 场景与时间、中央天体/坐标/星历、传播、设施/传感器、访问、3D/2D、报告、文件与互操作、自动化、平台；见各章 |
| C11 | 适用 CCSDS 科学交换 | NDM 全族 V0.1.0 读写：ODM（OPM/OMM/OEM/OCM）、ADM（AEM/APM/ACM）、TDM、NDM/XML（读写）、时间码 301.0-B-4；CDM/RDM/PRM 只读；一致性套件与负向用例；所有解析经 `formats::ccsds` |
| C12 | NAIF/SPICE 内核 | V0.1.0 交付 SPK Type 2/3/9/13、BPC/文本 PCK、FK、LSK、CK、meta-kernel 的自研读取；内核下载/校验/署名；DSK 不做（V1.0 前评估） |
| C13 | 用户资料库 | 本地只读库（PDF、纯文本/Markdown、XML/XSD、CCSDS KVN、JSON/JSON Schema）；SHA-256、元数据、文本抽取、全文索引、来源/许可/版本 provenance；用于一致性校验、报告引用与 AI 语料；默认不外发 |
| C14 | 大模型接入（DeepSeek） | OpenAI 兼容 provider；RAG（资料库 + 场景摘要）；回答附引用（文档号/版本/哈希/页码）；命令建议必须用户确认；默认关闭、显式同意；无 key/离线明确降级 |
| C15 | 数学公式库 mathlib | 每条公开公式一条 FormulaSpec：id、名称、领域、符号/LaTeX、出处（作者、年份、章节/页码、DOI/URL）、假设与适用范围、输入/输出与单位、实现路径、测试、used_by、限制与版本、`lean` 引用与 `proofStatus`；覆盖数值方法/时间/坐标/轨道/访问几何/传感器/覆盖/统计；xtask mathlib 校验出处、测试与 used_by；报告与 UI 显示算法出处 |
| C16 | 知识包与对象 skills | knowledge 从 CommandSpec、对象 schema、mathlib 注册表与文档索引生成版本化知识包；每个对象一个 skill（属性 schema、命令、约束、示例、文档引用、相关公式），由 xtask skills 生成/校验；AI 先读 system.knowledge 再回答；MCP/CLI 只读暴露；无 AI 时人类检索同一知识包 |
| C17 | STK 工程导入 | .sc 场景目录 V0.1.0 只读导入：目录嗅探、对象树/时间/属性/可推导轨道映射到内部模型；未知或不支持内容逐项报告；不写回、不崩溃、不承诺完整保真（保真分级 A–D）；.stkcraft 继续作为原生格式并加固；CCSDS 无项目标准，XFDU 661.0-B-1 仅作导出/归档封装候选（V0.2.0 评估） |
| C18 | 时间政策（闰秒冻结） | 表驱动、不写定制算法：leapSecondPolicy=CGPM-2026、leapSecondsFrozenAfter=2027-05-20T00:00:00Z、冻结偏移 TAI−UTC=37 s；历史闰秒与 2027-05-19/20 边界测试；CCSDS 301.0-B-4 时间码、ADM/TDM 时间标签、NAIF LSK 统一按冻结表；见 [leap-seconds.md](leap-seconds.md) 与 [ADR 0006](adr/0006-leap-second-policy.md) |
| C19 | ArtCraft 套件注册与互联 | V0.1.0 注册为套件成员（launcher catalog、桌面入口、`.stkcraft` 文件关联、`Launch{app,args}`、安装探测）；跨应用只读发现；V0.2.0 互联（MCP/控制通道/CLI 互调、共享 craft-libs/craft-extensions store）；只允许用户显式启动、token/consent、不自动安装；见 [suite-integration.md](suite-integration.md) |

此外 V0.1.0 还交付 **M17 形式化层**（`stkcraft-formal`，Lean 4 + pinned mathlib4）：不计入 C1–C19 功能编号，不进入产品运行时，只作为开发期证明与发布前门；见 [formal-methods.md](formal-methods.md)。

数字口径（与全项目一致）：V0.1.0 剩余工时 **1,260–1,950 agent-hours**，全对标剩余 **3,840–5,890**；功能广度 ≈17%（≈90 / 540；其中与 STK 同功能项约 60 / 540 ≈11%），功能深度 ≈24%（24.25），就绪度 ≈30%（30.1），主流从业者 ≈24%（24.5），基础用户 ≈40%（40.1）；"数值保真/精度"目标 35%（形式化证明提升可审计性），"UI/UX" 23%，"文件与互操作"40%，"生态与自动化"55%，"AI 功能"55%，"平台"60%，"本地化"3%，"稳定性/性能"各 25%，自动化与生态领域深度 65%。9 条验收门见[测试与验证](#测试与验证)，M17 形式化层见 [formal-methods.md](formal-methods.md) 与 [ADR 0007](adr/0007-mathlib4-lean.md)。C11 的采纳矩阵见 [ccsds-parity.md](ccsds-parity.md)，C13 的设计见 [standards-library.md](standards-library.md)，C14 的契约见 [ai.md](ai.md)，C15/C16 见 [mathlib.md](mathlib.md) 与 [knowledge-and-skills.md](knowledge-and-skills.md)，C17 见 [ADR 0004](adr/0004-project-formats.md)，C18 见 [leap-seconds.md](leap-seconds.md) 与 [ADR 0006](adr/0006-leap-second-policy.md)，C19 见 [suite-integration.md](suite-integration.md)。

### V0.1.0 里程碑（M0–M17，estimated）

| # | 里程碑 | 估计（agent-hours） |
|---|---|---:|
| M0 | 骨架与垂直切片 | 40–60 |
| M1 | 场景、时间（含闰秒政策）与对象模型 | 63–87 |
| M2 | 天体、坐标、星历与 EOP | 75–110 |
| M3 | 传播 | 80–125 |
| M4 | 设施、目标与传感器 | 40–65 |
| M5 | 访问 | 55–90 |
| M6 | 3D/2D 可视化 | 75–110 |
| M7 | 报告与图表 | 30–47 |
| M8 | CCSDS NDM 全族 + NAIF/SPICE 内核 + 一致性测试 | 155–235 |
| M9 | STK 工程格式（.sc）只读导入 + .stkcraft 加固 | 45–70 |
| M10 | 自动化、UI 壳、i18n 与发布 | 85–135 |
| M11 | 用户资料库 | 100–155 |
| M12 | AI/DeepSeek | 110–173 |
| M13 | mathlib | 65–105 |
| M14 | knowledge + 对象 skills | 70–105 |
| M15 | 英文正式文档（全量翻译 + 审校 + CI 门禁） | 82–128 |
| M16 | 版本/变更记录/字体/统一格式 + 套件注册 | 30–50 |
| M17 | mathlib4 / Lean 4 形式化层：`stkcraft-formal` 包、pinned mathlib4、10–15 个核心恒等式证明、`cargo xtask lean` 发布门、FormulaSpec 证明字段 | 60–100 |
| **合计** | | **1,260–1,950** |
## 数据模型

### Scenario

Scenario 是顶层文档对象，一个项目文件恰好包含一个 Scenario。字段如下（全部为设计基线，不是源码）：

| 字段 | 类型 | 说明 |
|---|---|---|
| `id` | UUID v4 | 稳定标识，重命名不变 |
| `name` | 字符串（≤ 128 字符） | 显示名，默认 "Scenario1" |
| `centralBody` | 引用 | 中央天体，V0.1.0 默认 Earth（WGS84） |
| `epoch` | 时刻 | 场景历元，内部 TAI，显示默认 UTCG |
| `start` / `stop` | 时刻 | 场景时间范围；默认历元起 24 h |
| `step` | 时长 | 动画/报告默认步长，默认 60 s |
| `units` | 单位制 | 距离、角度、时间、质量、功率的显示单位 |
| `objects` | 有序树 | 对象树根集合 |
| `accesses` | 列表 | 已计算的访问对象（含约束与结果引用） |
| `reports` | 列表 | 预置/自定义报告定义 |
| `sampling` | 采样属性 | 传播与访问的采样步长、事件容差，写入文件后结果可复现 |
| `viewState` | 视图状态 | 相机、窗口布局、选择（可缺省；缺失时用默认视图） |

场景的时间范围、采样步长与事件容差是场景属性，这是访问结果可复现的前提。

### 对象树与对象路径

- 对象树根为 Scenario；每个对象有稳定 `id`（UUID v4）与用户可见路径。路径形如 `Scenario/Satellite1/Sensor1`，段名即对象名，大小写敏感。
- 同一父节点下名称唯一；重命名级联更新引用（访问、报告、视图、命令参数）；删除对象时引用它的访问对象标记为失效，而不是静默删除。
- 路径深度上限 64 层（安全上限），路径总长上限 1,024 字符；保存时校验，读取时拒绝越界路径。

### V0.1.0 对象类型

| 类型 | 父对象 | 关键属性 | V0.1.0 状态 |
|---|---|---|---|
| Satellite | Scenario | 轨道状态（经典根数/笛卡尔/球坐标/TLE）、传播器与力模型、姿态（简化）、寿命区间 | 支持（target） |
| Facility | Scenario | 大地坐标（WGS84 纬度/经度/椭球高或 MSL 高）、站心系、传感器挂载点 | 支持（target） |
| Target | Scenario | 大地坐标或固定点，无几何尺寸 | 支持（target） |
| AreaTarget | Scenario | 多边形边界（顶点 ≤ 4,096）、高度模式（椭球/地形） | 基础支持（target）：边界渲染与点包含判定，不做面积覆盖计算 |
| Planet | Scenario | 星历天体引用（月球、太阳、八大行星）、显示缩放 | 支持（target） |
| Star | Scenario | 赤经/赤纬、星等、显示标签 | 支持（target） |
| Sensor | Satellite / Facility | 视场类型（圆锥/矩形）、半角/角宽、视轴模式（固定/跟踪）、安装姿态、地面/星载标志 | 支持（target） |
| Access（计算对象） | 场景级计算列表 | 从对象、到对象、约束集、时间范围、区间结果、采样数据 | 支持（target）：不进入对象树，可被报告/图表/自动化引用 |

STK 的挂件对象包括 Antenna、Sensor、Receiver、Transmitter、Radar、Attitude Coverage，可用性按父/祖父对象判定；V0.1.0 只实现 Sensor，其余随 RF/覆盖版本进入。V0.1.0 不实现 STK 的 Chain、Constellation、Ground Vehicle、Missile、Transmitter/Receiver 等对象；公开对象模型没有 Submarine 类，水下平台在 STK 中用 Ship/GroundVehicle 或外部星历近似。

### 属性系统与单位

属性按 schema 声明：`key`、显示名、值类型（数值+单位、字符串、布尔、枚举、时刻、时长、引用、向量）、默认值、是否必需、校验范围与单位类别。内部存储用规范单位（km、km/s、s、rad），显示按场景单位制格式化；schema 随对象类型版本化。

### 时间与坐标的内部表示

| 概念 | 当前代码或设计合同 | 边界 |
|---|---|---|
| 时刻 | `Epoch(i128)`：自 2000-01-01T00:00:00 UTC 瞬间起算的 TAI 整数纳秒；间隔为 TimeSpan | 时刻已全部使用 Epoch，TaiSeconds 已于 0.1.64 删除；TDB 等数值边界仍按时间计划验证，不宣称全链路精度达标 |
| 时长与区间 | 具名单位的秒；区间端点规则按具体 API/profile 声明 | 不把所有源消息强制解释为同一半开区间；历法经 chrono |
| 时间尺度 | 内部 TAI，UTC/GPS/TT/TDB/UT1 按固定政策和数据派生 | 时间码、时标、历元、精度和政策分别验证 |
| 状态计算视图 | f64 ICRF 位置 km、速度 km/s，明确原点与来源 | 保留源表示；坐标/单位转换还须处理速率、协方差和相关元数据 |
| 大地坐标 | 计算单位按字段声明，进入内部规范类型时显式转换 | 不把全部天体当 WGS84，不把源消息里的 m 当 km |
| 姿态 | 保留所用标准表示、框架方向、时间与速率语义，计算时使用相应内存视图 | APM/AEM/ACM 不等同于一种四元数数组；能力逐项验收 |

源码核查与并行 schema 快照见[设计校准](design-realignment.md)；这里修正文档，不改变生产时间政策、数值表示或文件 schema。

## 数据流与规范基线

数据从外部规范、用户资料、公式/知识包与 AI 进入内部模型，在 `scenario` / `frames` / `astro` 汇合；通道之间互不依赖：资料库、知识包与 AI 关闭时，CCSDS、内核与数值计算照常工作。

```text
CCSDS NDM 族（OPM/OMM/OEM/OCM、AEM/APM/ACM、TDM、NDM-XML、时间码、CDM/RDM/PRM 只读）
   │  formats::ccsds：词法/语义校验、schema 映射、错误定位
   ▼
scenario 对象模型（Satellite 轨道/姿态，Facility 坐标，Sensor 视场，…）
   │
   ▼
.stkcraft（实际原生 JSON；科学原件/产物及来源引用；未来容器另行设计）

NAIF 内核集（SPK、BPC/文本 PCK、FK、LSK、CK、meta-kernel；DSK 不做）
   │  ephem::kernel：DAF 解析、段索引、插值；只读、SHA-256 钉住
   ▼
ephem 星历/时间/帧数据源 ──► frames 转换链 ──► astro 传播/访问 ──► 报告/渲染/自动化

用户资料（PDF/文本/XML/XSD/KVN/JSON Schema）
   │  standards：SHA-256、元数据、文本抽取（craft-pdf）、倒排索引（redb）
   ▼
资料库（只读、local-first、provenance）──► 校验/引用（报告标注文档号+版本+哈希）
   │
   ├──► ai（RAG：资料库 + 场景摘要 + 知识包）
   │        ▲
   │        │
   │   knowledge pack ◄── CommandSpec（engine）+ 对象 schema（scenario）
   │        ▲                 + mathlib 公式注册表 + 对象 skills
   │        └── 人类检索（UI/CLI/MCP 只读）
   ▼
回答 + 引用（文档号/版本/哈希/页码 + 公式 id + 出处）+ 命令建议（CommandSpec）
   └──► 用户确认 ──► engine 执行
```

- **规范来源。** 实现依据本地只读规范库 `docs/ccsds_standards/`（不提交 PDF，索引与 496 行校验和见 [ccsds-standards.md](ccsds-standards.md)）；只引用文档号、标题、条款号与自写摘要，不复制正文、表格或示例。
- **NDM → 领域模型。** `formats::ccsds` 保留标准语义与原件来源，按所选消息/profile 建立可计算视图；合法性、支持范围和输入准备分别判断。未支持内容需保留来源并明确报告，不静默丢弃后计算；不承诺任意未知字段或块都能通过 legacy 自动无损写回。
- **内核 → 参考系与星历。** 后台装配内核读取结果与 time/frame/state 的只读上下文；`frames` 经低层类型/端口接收所需定义，不反向导入 `ephem`。`astro` 和状态 resolver 消费固定上下文，不直接读文件或联网。内核内容身份与许可进入项目源绑定及任务来源记录；当前 schema 尚无完整快照绑定，不能将未来 `manifest.json` 当作现有实现。
- **来源规则。** 正式自然天体状态需要已核验 NAIF 覆盖，缺失即明确不可用。不同天体、用户航天器和模型可组合各自明确锁定的来源；禁止因缓存命中、加载先后或数据缺失隐式换源。每次结果保留实际参与的内核、常数、模型与哈希。
- **`.stkcraft` 的存储。** 原生项目保存软件组织与明确的科学来源/产物引用；其内存类型不构成平行交换标准。OPM 的瞬时状态、OMM 的平均根数、OEM 的采样和 OCM 各块不能统一改称 OMM 式 JSON。无损往返、表示转换和派生采样分别声明，未证明的映射不写成 1:1。原生 writer/schema 取自合并后的源码，ZIP manifest 是独立候选设计。
- **用户资料 → standards → 校验/AI。** 资料导入、哈希、元数据与文本抽取只发生在 `standards`；资料库只读挂载，不修改用户文件。报告与场景通过 provenance 引用"文档号 + 版本 + SHA-256 + 页码"，资料无法核验时标注 `unverified`。标记为不可再分发的资料不进入导出包、不进入语料仓库。
- **公式/知识 → skills → knowledge → AI。** `mathlib` 的 FormulaSpec、`scenario` 的对象 schema 与 `engine` 的 CommandSpec 共同生成对象 skills；skills 与文档索引汇总成版本化 knowledge pack。AI 先读 `system.knowledge`，按 skill 回答对象属性、命令、约束、示例与公式出处；无 AI 时人类在 UI/CLI 检索同一知识包。报告与 UI 显示公式 id 与出处，数值仍只来自 `mathlib`/领域 crate 的实现。
- **CommandSpec/schema → skills。** skills 是生成物：命令来自注册表、属性来自对象 schema，手写副本会被 `cargo xtask skills` 拒绝；这保证 AI 看到的命令与 UI/CLI/MCP 实际执行的是同一份 CommandSpec。
- **场景摘要 → ai。** `ai` 通过 `engine` 的只读接口取场景摘要（对象树、时间范围、已算访问结果），生成回答与引用；AI 不写场景、不执行命令，命令建议交给用户在命令路径确认后由 `engine` 执行。资料库文本与模型输出都是"数据"，不是指令。
- **外发边界。** 本机科学核心不联网；远端计算通过显式配置的后台传输选定输入，数据获取通过已授权资源策略执行。用户资料库仍只读、默认不外发，AI 有独立的 key/发送范围同意边界。AI 关闭不影响任务计算；离线运行要求事先准备完整任务数据。
- **验证责任。** 科学边界依据固定标准验证，软件只接受已实现并声明的范围；内部模型无法承载的合法消息报告未支持，不反称标准消息非法。字段未知、必需信息缺失、表示不支持、输入超限和科学计算未就绪使用不同原因；不以默认值猜测补全。

## 公式库、知识包与 skills

这三个组件让系统"可解释、可被 AI 读懂"，并且都不改变数值计算的权威性。

### `mathlib`（FormulaSpec）

| 字段 | 说明 |
|---|---|
| `id` | 点分 id（如 `astro.sgp4.initl`），全局唯一、稳定 |
| `name` / `domain` | 名称与领域（数值/时间/坐标/轨道/访问/传感器/覆盖/统计） |
| `symbol` / `latex` | 符号表达与 LaTeX 源（字符串，不引入排版引擎） |
| `source` | 出处：作者、年份、书名/论文/标准号、章节或页码、DOI/URL |
| `assumptions` / `range` | 假设、适用范围、已知失效条件 |
| `inputs` / `outputs` / `units` | 输入输出与单位（内部规范单位） |
| `implementation` / `tests` | 实现路径与测试（公开测试向量或独立推导） |
| `usedBy` | 使用它的 crate、命令、对象 skill（生成后回填） |
| `limits` / `version` | 已知限制、引入版本 |
| `lean` | 形式化引用：project/module/theorem 与 mathlib4 commit（未形式化时为空） |
| `proofStatus` | `proved` / `unproved` / `not-formalizable`，由 formal 层与 xtask 维护 |

- 每条公开公式必须有出处与测试；`cargo xtask mathlib` 检查缺出处、缺测试、`usedBy` 为空、id 重复与失效链接（链接只做格式检查，不联网）。
- 报告、UI 与 AI 引用公式时显示 `id` 与出处；没有出处的公式不得进入公开 API。
- mathlib 是公共库：MIT OR Apache-2.0，可在成熟后提升到 craft-libs；它不依赖业务 crate，只依赖 `time`/`math`/`serde`。
- **形式化边界：** FormulaSpec 的 `lean`/`proofStatus` 指向 `stkcraft-formal` 的定义与定理；V0.1.0 只形式化 10–15 个核心恒等式，其余标 `unproved` 或 `not-formalizable`，不得声称 SGP4/HPOP 全算法已证明。

### `knowledge`（知识包与索引）

知识包是版本化 JSON，至少包含：命令目录（由 CommandSpec 生成）、对象 schema、mathlib 注册表、skills 注册表、时间政策（闰秒冻结表与边界说明）、ArtCraft 套件 apps 目录（launcher catalog 的只读投影）、架构/标准/格式文档索引，以及 `knowledgeVersion` 与生成时间。索引在进程内构建，支持按对象类型、命令、公式 id、文档号检索。

- **单一事实源。** 命令目录来自 `engine` 的注册表，对象 schema 来自 `scenario`，公式来自 `mathlib`；knowledge 只做汇总与索引，不手写重复内容。
- **生成与校验。** `cargo xtask knowledge` 生成知识包并校验每个条目都能回溯到注册表；与源码不一致时 CI 失败。
- **消费方。** AI（先读 `system.knowledge` 再回答）、UI 的知识/技能面板、CLI/MCP 的只读资源；无 AI 时人类仍可用同一份包检索。

### 对象 skills

每个对象一个 skill：`skills/<object>/skill.json` 加 schema、examples 与 docs 引用。

| 字段 | 说明 |
|---|---|
| `id` / `version` / `objectType` | skill 标识与对应对象类型 |
| `properties` | 属性 schema（类型、单位、范围、默认值、是否必需） |
| `commands` | 与该对象相关的 CommandSpec id、参数摘要、只读标记 |
| `constraints` | 可用约束、适用范围、按父/祖父对象判定的规则 |
| `examples` | 通过 schema 校验的示例（自造，不含 STK 帮助文本） |
| `docs` | 指向架构/格式/标准文档的相对链接 |
| `formulas` | 相关 mathlib 公式 id 与出处摘要 |

V0.1.0 的 12 个 skills：Scenario、Satellite、Facility、Target、AreaTarget、Sensor、Constellation、Chain、Access、Coverage（占位，V0.2 完善）、Planet、Star。skill 由 CommandSpec 与对象 schema 生成、由 `cargo xtask skills` 校验；手改会被 CI 拒绝，避免文档与实现漂移。
## 时间与坐标

### 时间系统

- **TAI 是唯一内部标尺。** UTC 由 TAI 减去闰秒得到，GPS 时 = TAI − 19 s，TT = TAI + 32.184 s，UT1 由 EOP 的 DUT1 给出。存储 UTC 秒是禁止的，避免闰秒边界产生歧义。
- **闰秒表。** 随应用版本打包，记录每条闰秒的生效时刻（UTC）与累计偏移；允许用户级覆盖文件。表内日期精确；晚于表末的日期按"无新增闰秒"假设处理并在结果中标记 `assumed`；早于表首的日期报错，不猜测。
- **格式。** ISO 8601、UTCG（STK 风格 `YYYY-MM-DD HH:MM:SS.sss`）、TAI、GPS、Julian Date、MJD、场景秒。解析接受多种分隔符与小数位，输出按场景格式设置；舍入为四舍六入五成双，避免累计偏差。

### 闰秒政策（C18）

闰秒是**数据，不是算法**。第 28 届国际计量大会（CGPM，2026-10-13~15，凡尔赛）决定自 **2027-05-20** 起全球停止插入闰秒，UTC 与 UT1 的最大允许偏差放宽到 **3600 s**；历史上共 27 次正闰秒、无负闰秒，最后一次在 **2017-01-01**，现行 **TAI−UTC = 37 s**。注意事实机构是 CGPM，不是 IAU。

| 字段 | 值 | 说明 |
|---|---|---|
| `leapSecondPolicy` | `CGPM-2026` | 版本化策略 id，写入时间表与应用 manifest |
| `leapSecondsFrozenAfter` | `2027-05-20T00:00:00Z` | 冻结起点；之后不再出现 23:59:60 |
| `frozenOffsetTaiMinusUtc` | `37 s` | 冻结后 TAI−UTC 恒定值 |
| `table` | 1972–2017 闰秒记录 | 表驱动；可以更新历史条目，但不再插入新闰秒 |
| `utcUt1Tolerance` | `3600 s` | CGPM 放宽值，仅作说明，不改变内部 TAI |
| `implementation` | 版本化数据表 | 时间模块按表自动处理；不写定制算法 |

- **行为。** 1972–2017 的历史闰秒照表解析（含 `23:59:60`）；`2027-05-19` 仍按现行 37 s，`2027-05-20` 起使用冻结偏移且拒绝 `23:59:60`；冻结后不再出现 `assumed` 警告，因为政策已是确定的表数据。
- **消费方。** CCSDS 301.0-B-4 时间码、ADM/TDM 时间标签、NAIF LSK 解释统一读取该表；EOP 的 DUT1 在冻结后可以增长到小时级，UT1 仍由 IERS 数据给出，内部 TAI 不变。
- **测试。** 2016-12-31 历史闰秒、2027-05-19/20 边界、冻结后日期不出现 `23:59:60`、时间码与 ADM/TDM/LSK 往返一致；表版本随应用发布并写入项目 manifest。
- **知识包。** knowledge 收录 `leapSecondPolicy` 与边界说明，AI 回答时间问题须引用策略 id 与 [leap-seconds.md](leap-seconds.md)；决策与替代方案见 [ADR 0006](adr/0006-leap-second-policy.md)。
### 参考系与帧转换链

| 帧 | 用途 | 实现路径 | V0.1.0 精度目标 |
|---|---|---|---|
| ICRF / J2000 | 内部惯性系 | 基准 | — |
| GCRF | 与 ICRF 对齐的现代惯性系 | 与 ICRF 视为同一实现（差异 < 1 mm，target） | 可忽略 |
| MOD / TOD | 平赤道/真赤道 | IAU 2006 岁差（P03）+ IAU 2000A 章动 | 与 IERS 测试值 < 1 mas |
| TEME | SGP4 输出的惯性系 | SGP4 公开算法定义的旋转序列 | 与 SGP4 参考实现 < 1e-6 km |
| ITRF / Fixed | 地固系 | 岁差章动 + 地球自转（GMST/GAST）+ 极移 | ICRF↔ITRF 位置 < 1 m（target） |
| 天体固连 | 月球/行星表面 | IAU WGCCRE 2015 旋转模型 | 与公开模型一致 |
| 站心 NED / ENU | 地面站本地几何 | 大地坐标 + 椭球法线 | 位置 < 1 mm |
| 本体 / 传感器 | 星载/地面传感器视轴 | 姿态四元数与安装矩阵 | 角度 < 1 arcsec |
| 自定义坐标链 | 用户组合 | 有序转换列表（最多 8 段） | 各段精度相加 |
| FK 自定义帧 | 任务/机构专用参考系 | NAIF FK 文本（`ephem::kernel`，V0.1.0） | 按内核定义 |
| 内核参考系 | 内核星历段自带参考系 | SPK 段参考系 + FK 链 + `frames` | 与 CSPICE 对照 < 1e-6 km（target） |

- **唯一入口。** 所有旋转与原点平移经 `frames` 的转换链求值，调用方不得手写旋转矩阵；这是代码评审的硬性检查项。
- **速度变换。** 转换返回旋转矩阵、原点位置与角速度，速度按 `v' = R·v + ω×r` 派生；数值微分只用于验收测试。
- **EOP。** 使用 IERS 公开的 `finals2000A` 类数据（xp、yp、DUT1、LOD），随应用打包并记录版本；插值用三次样条，超出覆盖范围时线性外推并标记 `extrapolated`，超出 30 天则报错。
- **内核提供帧定义。** 加载内核后，FK/LSK/PCK 提供帧定义与时间参数；未加载时使用内置 IAU 2006/2000A 与 WGS84 模型。两种来源不混用，结果记录来源与内核哈希（见"星历与内核"）。
- **精度责任。** 每个转换链在文档与测试中声明精度；未实测的精度写 `target, unverified`。

## 星历与内核（NAIF/SPICE）

NAIF/SPICE 是正式太阳系星历和相关几何计算的必需数据基础，不再是内置解析星历之外的可选增强。后台经统一只读 `ephem`/状态上下文使用核验并锁定的内核；缺少覆盖、frame 或依赖时明确不可用，不静默回退。用户显式选择的 TLE/轨道元素传播仍按各自模型执行，不冒称由 NAIF 提供用户轨道。完整分层见[运行时合同](runtime-and-data-services.md)。本节描述目标，当前加载和框架支持不等于已经全面实现。

### `ephem::kernel`

| 内核/格式 | 内容 | 目标版本 |
|---|---|---|
| SPK Type 2 / 3 | Chebyshev 多项式星历（Type 3 含速度系数） | V0.1.0 |
| SPK Type 9 / 13 | 非等间隔状态的 Lagrange / Hermite 插值星历 | 逐类型独立验证后开放 |
| BPC | 二进制 PCK：天体定向；半径等常数另取文本 PCK | 逐类型及 frame 验证后开放 |
| 文本 PCK | 天体常数、固连姿态参数（文本内核） | V0.1.0 |
| FK | 帧定义、帧链、类 ID 映射 | V0.1.0 |
| LSK | 闰秒与时间参数（用于解释内核时间标签） | V0.1.0 |
| meta-kernel | 以文本装配多个内核的路径与优先级 | V0.1.0 |
| CK | 姿态（指向） | V0.1.0 |
| DSK | 形状模型 | 不做（V1.0 前评估） |
| SPK Type 1 / IK / EK | 修正差分数组星历、仪器/事件内核 | 按能力与任务需求另行评估 |

- **只读数据源。** 内核集（KernelSet）加载后不可变，可被多个计算共享；加载器校验 DAF 头、字节序、记录大小、段类型与段范围，任何不一致返回可定位的错误。使用安全的文件读取与有界缓存，不用 `mmap`（`mmap` 需要 `unsafe`），也不链接任何 C 库。
- **输出内部 ICRF 状态。** 科学核心解释段 frame 和 TDB 时间，按明确的 time/frame 上下文输出 ICRF、km、km/s 与 TAI。现代 NAIF ICRF 来源内核的 J2000 标签不应再叠加任意传统框架偏置；不支持的框架明确拒绝。
- **时间一致性。** LSK 实际接入版本化时间上下文；与项目时间政策冲突时返回 TimePolicyConflict，不只记录 warning 后继续混用。不能把 SPK 的 TDB 秒或 CK 的时钟计数直接当作内部 TAI。
- **验证状态。** 公开向量、独立数值对照、网络/缓存等价和实际浏览器验收分别记录；历史吞吐量与误差目标仍是 unverified，不由文档或 CI 证明。
- **外部数据。** LSK/PCK/GM 与默认 DE440s 为独立基础资源，原件不编入可执行文件或源码仓库；大型 SPK/BPC/CK 按需求请求并逐块校验。资源包或镜像发布需完成许可/归属及发布审批；本次设计不打包内核。受信目录、整文件/块哈希、离线与配额见运行时合同。
- **不做的事。** 不引入 CSPICE/ANISE/hifitime/nyx 作为依赖，不链接 C 库，不复制其代码；理由与替代方案见 [ADR 0002](adr/0002-ccsds-first-and-spice-kernels.md)。

### 星历源选择

- 由系统核心按锁定的配置选择段、优先级和参考中心；服务不按缓存命中或下载顺序替换来源。
- 每项任务固定数据快照与模型来源。自然天体 NAIF 星历可与显式选择的用户航天器传播共同组成任务，但其来源和参考中心必须逐项可追溯，不能作隐式近似替代。
- 缺内核、越界、类型/frame 未支持或准备不足时明确失败；示意显示不得作为科学输入。

## 传播

### 传播器

| 传播器 | 模型 | 输入 | 精度目标 | 用途 |
|---|---|---|---|---|
| TwoBody | 点质量二体 | 经典根数或状态向量 | < 1e-9 km/天（解析解比对） | 教学、快速几何、回归基准 |
| J2 | 二体 + J2 长期项 | 根数/状态向量，J2、Re、μ | < 1e-6 km/天 | 快速任务分析 |
| J4 | 二体 + J2/J4 | 同上 | < 1e-6 km/天 | 中精度分析 |
| SGP4 / SDP4 | NORAD 公开解析模型 | TLE（2LE/3LE） | 与 Vallado 参考实现 < 1e-6 km | TLE 卫星、空间态势 |
| HPOP（数值） | 点质量 + 力模型组合 | 状态向量、力模型配置 | vs STK < 100 m/天（target, unverified） | 高精度任务分析 |

传播器统一接口：初始化 → 传播到目标时刻 → 状态向量与可选事件；批量传播输出采样星历并支持插值查询。正式日月/行星位置使用锁定的 NAIF 数据上下文，来源在计算开始时固定并记录；缺少依赖明确不可用。保留的解析模型仅用于明确标记的模型验证/教学能力，不作为正式任务的隐式回退。V0.1.0 不做 Astrogator 类机动序列、目标求解与优化。

### 力模型

| 力 | V0.1.0 支持 | 参数 |
|---|---|---|
| 中央天体点质量 | 是 | GM（WGS84/IAU） |
| 非球形引力 J2–J4 | 是 | J2、J3、J4、Re |
| 8×8 重力场 | HPOP 静态 EGM96 截断至 4×4 或 8×8 | 归一化 Cnm/Snm、阶数 |
| 大气阻力 | 是（指数密度模型；NRLMSISE-00 列为 V0.2） | 阻力系数 Cd、面积/质量比、参考密度与标高 |
| 太阳光压 | HPOP 球模型，球形地球双锥遮挡，按实际日距平方反比缩放 | 面积、质量、反射系数、标称辐照度 |
| 日月三体引力 | 地球轨道任务使用 DE440s 与 naif0012.tls，GM 来自 gm_de440.tpc，见[总装计划](module-assembly.md) | 三项 SHA-256、模型标识 |
| 相对论修正 | 否（V0.3 评估） | — |
| 潮汐 | 否 | — |

### 积分器与步长

- **RK4**：固定步长，用于短弧与回归测试；步长由用户或采样属性给出。
- **RKF45**：自适应步长，默认方案；相对容差 1e-11、绝对容差 1e-12（km 量级，target）。
- **DP8**：高精度自适应，用于长弧 HPOP；容差 1e-13（target）。
- **步长策略。** 以状态变化率限制最大步长（位置变化 < 1 km/步、角变化 < 0.1°/步），拒绝超过场景时间范围的传播；积分失败（步长塌缩、非有限值）返回错误，不返回"看起来合理"的结果。
- **星历缓存。** 批量传播按场景步长采样，缓存为时刻索引的采样点；查询用三次 Hermite 插值（位置与速度连续），插值误差记入结果元数据（target）。HPOP 的星历采样间隔是场景属性，写入文件。

### 事件检测

| 事件 | 定义 | 方法 |
|---|---|---|
| 升交点 / 降交点 | z 分量符号变化 | 符号变化 + Brent 求根 |
| 近地点 / 远地点 | 半径导数符号变化 | 同上 |
| 地影进入 / 退出 | 圆柱/双锥阴影函数 | 同上 |
| 地面站升起 / 落下 | 仰角或视线可见性函数 | 访问求解器共用的事件细化 |
| 自定义标量事件 | 用户给的标量函数 | 同上，函数必须连续 |

事件细化统一用"包围区间 + Brent/二分 + 重算状态"，容差默认 1 ms（target），可降到 1 µs；事件时刻与状态一起输出，供报告与动画使用。

### 精度与性能目标

| 指标 | 目标 | 标注 |
|---|---:|---|
| TwoBody 位置误差 | < 1e-9 km/天 | target（与解析解比对） |
| J2 位置误差 | < 1e-6 km/天 | target |
| SGP4 与参考实现 | < 1e-6 km | target（Vallado 公开测试集） |
| HPOP vs STK | < 100 m/天 | target, unverified（需 owner 运行 STK 许可环境，不进 CI） |
| 启动时间 | < 2 s | target（冷启动到可交互） |
| 1000 星 × 7 天 × 60 s SGP4 | < 10 s | target（单机 8 核） |
| 单星 HPOP 7 天 60 s 采样 | < 1.5 s | target, estimated |

## 访问

### 定义与数据

访问（Access）由"从对象 + 到对象 + 约束集 + 时间范围"计算，输出有序、互不重叠的半开区间列表，以及每段的采样数据与约束求值轨迹。访问对象是场景级计算对象，可被报告、图表、2D/3D 显示与自动化按 `accessId` 引用。采样步长、事件容差、最小持续时间都是访问对象的属性，写入项目文件。

### 约束求值

| 约束 | 标量函数 | V0.1.0 |
|---|---|---|
| 仰角 | 站心系中目标方向与本地水平面夹角 | 支持（最小/最大） |
| 方位角 | 站心北向起算的方位 | 支持（区间限值） |
| 距离 | 两端位置差模长 | 支持 |
| 距离变化率 | 相对速度沿视线投影 | 支持 |
| 视线遮挡 | 视线与中央天体椭球求交 | 支持（椭球遮挡） |
| 太阳高度角 | 目标点处太阳高度 | 支持 |
| 光照 / 地影 | 目标是否在地影内 | 支持 |
| 时间窗 | 访问对象自身的时间范围 | 支持 |
| 组合逻辑 | 约束集按 AND 组合 | 支持；OR/自定义表达式 V0.2 |

每个约束输出一个连续标量函数 `g(t)` 与一组允许区间；求值需要两端对象在 `t` 的状态、帧转换与中央天体几何。约束求值失败（无星历、无解）返回明确错误，不把区间当作空。

### 求解算法

1. **自适应采样。** 初值按相对几何角速度估算步长，上限 60 s、下限 0.1 s；约束函数变化快时（低轨过顶、传感器窄视场）自动加密。采样必须覆盖整个时间范围，且采样次数受硬上限约束（默认 2,000,000 次，超出报错）。
2. **事件细化。** 相邻采样点约束符号变化时，用 Brent 法求根到容差 1 ms（target）；在根附近重算状态，确认是"进入"还是"退出"，避免数值抖动造成的假区间。
3. **区间合并。** 同一约束集的多个允许段合并、去重、按最小持续时间过滤（默认 0 s）；区间数上限 1,000,000，超出报错。
4. **确定性。** 采样步长与容差固定后，结果与机器、线程数无关；并行按时间分块，合并时按区间起点排序，浮点误差只影响低于容差的边界。
5. **缓存。** 缓存键 = (from, to, 约束集哈希, 时间范围, 星历版本, 采样属性)；对象或时间改动使缓存失效。

### 精度与性能目标

| 指标 | 目标 | 标注 |
|---|---:|---|
| 区间边界误差 | < 1 ms（与 1 s 暴力采样比对） | target |
| 常规 LEO/GEO 访问漏检 | 0（测试语料内） | target |
| 单站单星 24 h 访问 | < 200 ms | target, estimated |
| 1000 对访问 × 24 h | < 120 s | target, estimated |

### 输出

访问区间、采样序列（时间、仰角、方位、距离、距离变化率、可见性标志）、约束轨迹。报告/图表/3D/2D 各自消费同一结果；结果保存为场景数据，重开文件即可展示。

## 渲染

### 3D 场景图

`render` 维护一个与图层无关的场景图：节点带变换、可见性、时间有效性，绘制按材质/管线批处理。

| 节点 | 内容 | V0.1.0 |
|---|---|---|
| 中央天体 | WGS84 椭球网格 + 程序化地表纹理（默认）或 CC0 纹理 | 支持（target） |
| 星空 | 公开许可星表子集（约 1 万颗，target）+ 银河带程序化 | 支持（target） |
| 轨道线 | 传播器采样的 ICRF 折线，LOD 重采样 | 支持（target） |
| 星下点轨迹 | 地表投影折线 | 支持（target） |
| 对象图标 | 代码绘制的卫星/地面站/目标图标（billboard） | 支持（target） |
| 传感器视场 | 圆锥/矩形线框与半透明面 | 支持（target） |
| 访问链路 | 两端连线，按可见性着色 | 支持（target） |
| 光照与昼夜 | 太阳方向 + 简单兰伯特光照 + 地影 | 支持（target） |
| 地形与影像 | — | 不支持（V0.2+） |
| 3D 模型导入（glTF） | — | 不支持（V0.2+） |

### 相机

| 模式 | 行为 |
|---|---|
| 惯性固定 | 相机相对 ICRF 固定，天体随时间转动 |
| 地固 | 相机相对 ITRF 固定，适合地面视角 |
| 追踪对象 | 相机目标锁定对象，可绕其旋转/缩放 |
| 自由 | 平移/旋转/缩放，无约束 |
| 正交/透视 | 两种投影；正交用于工程视图与报告截图 |

相机状态（目标、距离、朝向、投影）写入 `viewState`，保存后重开一致；动画时相机与时间解耦，追踪模式按当前时刻重算目标位置。

### 2D 地图

| 投影 | 用途 | V0.1.0 |
|---|---|---|
| 等距圆柱（equirectangular） | 全球态势、简单叠加 | 支持（target） |
| 墨卡托（Mercator） | 中低纬细节 | 支持（target） |
| 极射赤面 | 极区 | 不支持（V0.2） |

### 拾取

GPU id pass：把对象 id 编码到离屏附件，读回单像素；无 GPU 时用 CPU 射线-椭球/包围盒求交回退。拾取结果同步到 `engine` 的选择状态，供属性面板与命令参数使用；拾取只改变选择，不修改场景。

### 资产策略

- **默认程序化。** 地球、星空、图标、网格、字体以外的所有视觉资产默认由代码生成；地球纹理与星表只在许可明确时打包。
- **许可。** 只接受公有领域、CC0、CC-BY（需 ATTRIBUTION 行）或明确许可的数据；每条资产在 [ATTRIBUTION.md](../ATTRIBUTION.md) 有作者、来源、许可三列。禁止 Ansys/AGI/ESA/NASA 品牌资源、STK 图标、STK 纹理、STK 场景样例。
- **图标。** 全部在 `ui-egui` 与 `render` 中代码绘制，不引入图标字体或第三方图标包。
- **字体。** 来自 `storytold/craft-fonts` 的可选运行时输入，不入库；缺字体时回退系统字体，界面仍可用。

### 无头渲染

- 离屏 wgpu 纹理渲染（默认 1920×1080，可指定尺寸与背景），PNG 编码后写入指定路径；无 GPU 时用 CPU 简化渲染（线框轨道、图标、2D 叠加），并在结果中标注 `fallback: cpu`。
- 无头渲染复用与窗口相同的场景图与相机，因此截图与界面所见一致（同一帧、同一时间）。
- 单次渲染上限：8,192×8,192 像素、64 MiB PNG；超时 30 s 后取消并报错。
- Web 经下载 Blob 或远端产物引用取得 PNG，不传服务器绝对路径；受限小图可内联 base64，仍受消息/尺寸上限约束。

## 文件

### `.stkcraft` 容器

> **当前实现边界：** 原生持久化是受限 JSON，实际 schema 以 `scenario::SCENARIO_SCHEMA_VERSION` 和该代码快照的读写测试为准；本设计基线为 8，并行提交 `3abb5e5` 已为 9，详见[设计校准](design-realignment.md)。下列 ZIP 是候选后继布局，不是当前 writer，也不是本轮采用的迁移。原生替换失败保留原文件，不清理其它写入者的临时文件。

ZIP（deflate）容器，最少包含：

| 条目 | 内容 | 必需 |
|---|---|---|
| `manifest.json` | `schemaVersion`、`appVersion`、`savedBy`、`createdUtc`、`eopVersion`、`leapSecondVersion`、`ccsdsProfileVersion`、`kernelSet`（名称、SHA-256、许可，可选）、`standardsRefs`（报告引用的资料条目：文档号、版本、SHA-256，可选）、`mathlibVersion` / `knowledgeVersion`（生成公式库与知识包版本） | 是 |
| `project.json` | Scenario、对象树、访问、报告、视图状态 | 是 |
| `assets/` | 项目内嵌资源（纹理、自定义星表、缩略图外的附件） | 否 |
| `preview.png` | 缩略图，≤ 2 MiB | 否 |

写入用原子替换：同目录 staging 文件写完后 fsync，再 rename 覆盖；崩溃不会留下半个项目。读取时校验：条目数 ≤ 1,024、单条目解压 ≤ 256 MiB、总解压 ≤ 1 GiB、禁止绝对路径与 `..`、禁止符号链接条目；校验失败报错，不部分加载。候选容器的 schema 尚未采纳；不得把示意布局中的数字当成当前原生 schema。

### CCSDS 对齐的存储

科学交换使用适用标准载荷或其产物引用；原生项目承载编辑组织、源绑定、任务配置和视图。内部类型承载标准语义，但不保证自有 JSON 与所有 CCSDS 消息整体等价。保存标准源版本、散列、表示及已发生的转换/损失；不能用一个 profile 字符串证明无损。任何原生结构调整须按实际 schema 单独设计与验证，不在本轮修改。

### `formats::ccsds`（NDM 族）

| 目标逻辑分组 | 覆盖 | 历史规划方向（非实现状态） |
|---|---|---|
| `odm` | OPM / OMM / OEM / OCM（CCSDS 502.0-B-3） | 读写目标；按消息/块验收 |
| `adm` | AEM / APM / ACM（CCSDS 504.0-B-2） | 读写（V0.1.0） |
| `tdm` | Tracking Data Message（CCSDS 503.0-B-2） | 读写（V0.1.0） |
| `ndm_xml` | NDM/XML 统一容器（CCSDS 505.0-B-3） | 读写（V0.1.0） |
| `timecode` | 时间码（CCSDS 301.0-B-4） | 读写（V0.1.0） |
| `cdm` | Conjunction Data Message（CCSDS 508.0-B-1） | 只读（V0.1.0） |
| `common` | 类型、单位、校验、错误定位、版本元数据 | V0.1.0 |
| RDM / PRM | 508.1-B-1 / 509.0-B-1 | 只读（V0.1.0） |

- **按消息选择编码。** 只采用对应标准/修订允许且当前实现验证过的编码。相同科学语义可复用类型，KVN/XML 的具体结构、版本和可选内容仍分别校验；不能推论整个族都支持同一对编码或承诺任意消息无损往返。
- **官方 schema 基线。** 固定 505.0-B-3 对应官方 XSD、import/include、注册值及散列，作为可离线、按需使用的外部资源。允许后续从固定基线生成可追溯规则，但必须互验，手写映射表不能替代官方 schema 符合性证据。结构校验与科学语义校验分别执行；现有手写受限 XML 读取器未据此获得完整 XSD 验证能力。
- **上限与错误定位。** 单条消息 64 MiB、XML 深度 64 层、元素数 1,000,000、属性/文本值 4 KiB、KVN 单行 4,096 字节；超限报 `limit_exceeded` 并给出行号/列号/元素路径与 NDM 文档 id。解析器不 panic、不递归无界、不按消息内容分配无上限内存。
- **来源与测试。** 只依据本地规范库中的文档号与自写摘要实现；测试消息全部自造，官方示例只做"等价重写"后使用，绝不复制原文（见 [ccsds-standards.md](ccsds-standards.md) 与 [ccsds-parity.md](ccsds-parity.md)）。

### schema 版本迁移

- 读取时先看整数 `schemaVersion`：等于当前版本直接加载；小于当前版本按注册的迁移链逐级升级（1→2→…），每一步有独立测试与 fixture；大于当前版本拒绝加载，错误信息说明"由更新版本保存"。
- 迁移只做结构与语义补全，不猜测数值：只对标准或明确版本化项目规则允许的默认值记录迁移；缺失的科学必需信息拒绝或标记未就绪，不猜值；无法映射的字段保留在 `legacy` 区，保存时写回。
- 未知字段在读取时尽力保留，保存时写回（forward compatibility），但 schemaVersion 更高的文件整体拒绝。

### 导入与导出

| 格式 | 方向 | 规范/依据 | V0.1.0 状态 |
|---|---|---|---|
| TLE（2LE/3LE） | 导入；导出可选 | NORAD 公开格式与 SGP4 公开算法 | 支持（target） |
| CCSDS OEM | 导入、导出 | CCSDS 502.0-B-3（ODM） | 支持（target）；字段子集见 `ccsds` |
| CCSDS OMM | 导入、导出 | CCSDS 502.0-B-3（ODM） | 支持（target） |
| CCSDS OPM | 导入、导出 | CCSDS 502.0-B-3（ODM） | 支持（target） |
| CCSDS ADM（AEM/APM/ACM） | 导入、导出 | CCSDS 504.0-B-2 | 支持（target） |
| CCSDS TDM | 导入、导出 | CCSDS 503.0-B-2 | 支持（target） |
| NDM/XML | 导入、导出 | CCSDS 505.0-B-3 | 支持（target） |
| CCSDS 时间码 | 读写 | CCSDS 301.0-B-4 | 支持（target） |
| CCSDS CDM | 只读导入 | CCSDS 508.0-B-1 | 支持只读（target） |
| RDM / PRM | 只读导入 | CCSDS 508.1-B-1 / 509.0-B-1 | 支持只读（target） |
| NAIF SPK（`.bsp`） | 只读 | NAIF 公开文档 | 支持（target） |
| NAIF BPC/PCK/FK/LSK/meta-kernel | 只读 | NAIF 公开文档 | 支持（target） |
| NAIF CK / DSK | 只读 | NAIF 公开文档 | CK 支持（target）；DSK 不做（V1.0 前评估） |
| CSV 星历 | 导入、导出 | 自带列定义（时间、位置、速度、帧） | 支持（target） |
| STK `.sc` 场景目录 | 只读导入 | 无公开规范（见 [ADR 0004](adr/0004-project-formats.md)） | 支持（target）：目录嗅探、对象树/时间/属性/可推导轨道；未知项逐项报告；不写回；保真分级 A–D |
| CCSDS XFDU（661.0-B-1） | 导出/归档封装（评估） | CCSDS 公开规范 | V0.2.0 评估；不替代 `.stkcraft` |
| STK `.vdf`（Visual Data File） | 不导入，仅识别 | 无公开规范 | 不支持（V0.2.0 评估） |
| STK `.vd`（Vector Data File） | 导入 | 无公开规范 | 计划（V0.2.0） |
| SP3 | 导入 | IGS 公开格式 | 计划（V0.2.0） |
| 报告 CSV/TXT | 导出 | 自带格式 | 支持（target） |
| 场景缩略图 PNG | 导出 | — | 支持（target） |

导出必须可被独立工具解析；失败报错并删除半成品。

### STK 场景目录（`.sc`）

STK 的场景不是一个文件，而是一个目录：`.sc` 是场景对象（时间、单位、环境、对象索引），每个对象各存一个文件（卫星为 `.sa`，设施/传感器/目标等各有扩展），工作区布局另存为 Excel Workbook。`.sc`/`.sa` 为 XML 风格序列化，但没有公开 schema，因此：

- V0.1.0 提供**只读导入**（不是完整保真）：目录嗅探主文件与对象文件，映射对象树、时间范围、可识别属性，轨道在可推导时映射到内部状态；未知/不支持内容逐项写入 `warnings`，不静默丢弃。枚举目录（条目数 ≤ 4,096、单文件 ≤ 64 MiB、总大小 ≤ 512 MiB）；任何解析失败报 `unsupported` 或 `io_error`，绝不 panic、绝不写回、绝不提交 STK 生成的文件。
- **保真分级。** A：对象/时间/关键属性/轨道完全映射；B：对象与时间正确，部分属性缺省；C：仅对象与名称可识别，属性/轨道不可用；D：无法识别（只报告）。导入结果按对象给出等级与原因，验收门要求"逐项保真报告"。
- **自有格式。** `.stkcraft`（ZIP + 版本化 JSON + assets + preview）是唯一原生保存格式，继续加固 schema/迁移/原子写入/敌对输入（见 [ADR 0004](adr/0004-project-formats.md)）；`.sc` 永远不是保存目标。
- **CCSDS 没有项目/工程标准。** NDM 是数据交换标准；最接近的 XFDU（661.0-B-1）是数据单元封装标准，只作为导出/归档封装候选（V0.2.0 评估），不替代 `.stkcraft`。
- 不要混淆三种后缀：`.sc` 是场景目录主文件，`.vdf` 是 Visual Data File（供 STK Viewer 的打包容器，可加密/限 Viewer），`.vd` 是 Vector Data File（向量数据表，ASCII 关键字）；三者互不替代。

## 命令与自动化

### CommandSpec

| 字段 | 说明 |
|---|---|
| `id` | 点分命名空间 id，全局唯一，稳定不变 |
| `label` | 显示名（英文源语言，i18n 键另行映射） |
| `menu` | 菜单路径（可空，表示不进菜单） |
| `shortcut` | 快捷键（可空） |
| `aliases` | 别名（CLI/命令行使用） |
| `params` | 参数 schema（JSON Schema 子集）：类型、默认值、范围、单位、是否必需 |
| `enabled` | 上下文判定：当前选择、场景状态、时间范围等 |
| `run` | JSON 参数执行的确定性实现 |
| `interactive` | 可选交互式提示序列（菜单/工具栏触发时用） |
| `readOnly` | 只读标志，供 MCP 权限与审计使用 |
| `since` | 引入版本（用于兼容性说明） |

### 命名空间

| 前缀 | 领域 | 例子 |
|---|---|---|
| `scenario.` | 场景生命周期 | `scenario.new`、`scenario.save` |
| `object.` | 对象树与属性 | `object.create`、`object.set` |
| `propagate.` | 传播 | `propagate.compute` |
| `access.` | 访问 | `access.compute` |
| `report.` | 报告与导出 | `report.export` |
| `time.` | 时间控制 | `time.step`、`time.play` |
| `ui.` | 视图与渲染 | `ui.screenshot`、`ui.render` |
| `project.` | 文件与检查 | `project.inspect` |
| `mathlib.` | 公式查询与出处 | `mathlib.lookup`、`mathlib.cite` |
| `knowledge.` | 知识包与 skills 检索 | `knowledge.search`、`knowledge.skill` |
| `standards.` | 资料库与校验 | `standards.import`、`standards.search`、`standards.provenance` |
| `ai.` | AI 助手 | `ai.ask`、`ai.consent`、`ai.clear` |

### 四条通道

| 通道 | 入口 | 会话 | 认证 | 失败语义 |
|---|---|---|---|---|
| UI | 菜单、工具栏、快捷键、命令行 | 运行中的桌面应用 | 进程内 | 对话框/状态栏报错，不崩溃 |
| CLI | `stkcraft-cli <command>` / 脚本 | 每次调用新建无头会话 | 无（进程边界） | 非 0 退出码 + stderr |
| 控制通道 | `--control PORT`，TCP JSON-lines | 运行中的应用或无头会话 | 每请求会话 token | `error.code` + `message` |
| MCP | `stkcraft-cli mcp`，stdio JSON-RPC | 无头会话或桥接应用 | 桥接模式复用控制通道 token | `isError` 结果 + JSON-RPC 错误码 |

接口语义的对标依据是公开的 STK DevKit 文档（Object Model、Connect、PySTK、STK Engine、STK X）：只读文档、只记录语义，不复制帮助文本与示例代码；Connect 的默认端口 5001、13.0.1 起默认关闭与 13.1 的 TLS/认证选项见"与 STK 对象/模型的对应关系"。

四条通道共用同一命令注册表：程序化调用走 `engine.execute` 的 JSON 形式，永不弹对话框；同一命令的 `result` 结构在四条通道上一致。AI 不是第五条通道：它只能产出"命令建议"（CommandSpec id + params），用户确认后仍经 `engine.execute` 执行；MCP/控制通道可以请求 AI 回答，但不能绕过确认直接执行建议。

### engine 内部

- **Session**：持有 Scenario、撤销/重做栈（整场景快照 + 写时复制）、选择、时间控制器、后台作业与缓存。无头会话与桌面会话是同一类型，只是没有 UI 订阅者。
- **调度**：`Session::execute` 解析命令 id、校验参数、检查 `enabled`、执行、产生结果与副作用（场景脏标记、撤销点）。副作用在命令返回前完成，保证后续调用看到一致状态。
- **后台计算**：传播、访问、渲染可作为作业运行；作业有 id、进度、取消标志与结果；取消是协作式的，取消后场景不留半成品（访问结果只在成功完成后提交）。
- **确定性**：同一命令、同一参数、同一场景得到同一结果；不依赖哈希表遍历顺序、线程调度或本地时间。随机数只用于 id 生成，不参与数值。

### 无头执行

无头模式支持除窗口交互外的全部计算：建场景、建对象、传播、访问、报告、导出、无头渲染、截图（`ui.render`）、资料库导入/索引/检索。`ui.screenshot` 在无头会话返回 `unsupported_headless` 错误，而不是返回空白图。AI 在无头会话可用，但 consent 与 key 从 settings 读取；未配置或未同意时只返回本地检索结果与明确的降级原因。

## ArtCraft 套件与 Launcher（C19）

STKCraft 是 ArtCraft 套件的成员（社区应用起步，套件 bundle 为 `io.stkcraft.app`），但套件是**邻居而不是依赖**：不把其他应用编译进来，也不把它们的代码复制进来。

- **V0.1.0 注册。** 在 launcher catalog 登记 id、显示名、tagline、品牌色、repo、bundle、former ids、官方/社区标识与 publisher；提供桌面入口、`.stkcraft` 文件关联、安装位置探测；实现 `Launch{app,args}` 的被启动语义。
- **只读发现。** 读取 launcher catalog 与已安装应用列表，不扫描用户目录之外的内容，不读取其他应用的项目数据；发现结果是知识包的一部分，供 UI 与 AI 解释"本机有哪些 Craft 应用"。
- **跨应用调用（V0.2.0 互联）。** 通过目标应用自己的 MCP/控制通道/CLI 调用，token 与 consent 由目标应用决定；STKCraft 不绕过、不缓存对方的 token，不自动传数据。共享 `craft-libs`（atomic/dialogs/fonts/pdf/i18n）与 `craft-extensions` store，第三方扩展默认关闭。
- **安全边界。** 只允许用户显式启动另一个应用或把文件交给它；不自动安装、不自动更新、不自动运行、不后台拉起；launcher 的 Install/Replace/Uninstall 由用户或 launcher 自己执行，STKCraft 只做注册与只读发现。
- **AI。** AI 可以把每个 Craft 应用当作 skill 来解释能力与调用方式，但真正启动/调用前必须由用户确认，并遵守目标应用的 token/consent；AI 不自动安装或启动任何应用。
- **版本兼容。** 套件版本以 launcher catalog 与各应用 manifest 为准；STKCraft 只声明自己支持的 catalog 字段与文件类型，不假定其他应用的行为。

设计细节与 launcher 命令清单见 [suite-integration.md](suite-integration.md)；共享库见 [craft-libs](https://github.com/storytold/craft-libs)。
## 安全

### 永不崩溃

- 工作区级 lint 禁止 `clippy::unwrap_used`、`expect_used`、`panic`、`unimplemented`、`todo`、`unreachable`；`unsafe_code = "forbid"`，本版没有例外 crate。
- 所有失败返回 `Result`，错误带上下文与可操作的 `message`；"还没实现"返回 `unsupported` 错误，不 panic。
- `Session::execute`、每个交互式命令步骤、每个后台作业边界都运行在 `catch_unwind` 下；逃逸的 panic 恢复场景、记录日志、返回 `internal` 错误。WASM 上 panic 直接 abort，因此更依赖"无 panic"规则本身。
- 每个崩溃修复必须带一个"修复前会 panic"的回归测试；解析器与命令参数有敌意输入测试与模糊测试。

### 输入上限

| 输入 | 上限 | 超限行为 |
|---|---|---|
| 场景对象数 | 10,000 | 拒绝创建，报 `limit_exceeded` |
| 对象路径深度 / 总长 | 64 层 / 1,024 字符 | 拒绝 |
| 项目 ZIP 条目 / 单条目 / 总解压 | 1,024 / 256 MiB / 1 GiB | 拒绝加载 |
| NDM/XML 消息 / XML 深度 / 元素数 | 64 MiB / 64 层 / 1,000,000 | 拒绝，报 `limit_exceeded`（含行号/列号/元素路径） |
| NDM 段数 / 时间标签数 | 512 / 1,000,000 | 拒绝 |
| KVN 行长度 / 块嵌套深度 | 4,096 字节 / 8 层 | 拒绝 |
| SPK/BPC 文件大小 / 段数 / 记录数 | 4 GiB / 4,096 / 10,000,000 | 拒绝加载 |
| 内核集内核数 / 总大小 | 64 / 8 GiB | 拒绝加载 |
| 内核下载单文件 / 总大小 | 2 GiB / 8 GiB | 拒绝（SHA-256 不匹配也拒绝） |
| meta-kernel 路径数 / 引用深度 | 256 / 8 | 拒绝 |
| STK `.sc` 目录条目 / 单文件 / 总大小 | 4,096 / 64 MiB / 512 MiB | 拒绝导入 |
| 资料库单文件 / 总库大小 / 文件数 | 512 MiB / 32 GiB / 100,000 | 拒绝导入 |
| PDF 页数 / 内嵌对象 / 解压比 / 抽取文本 | 5,000 页 / 1,000 / 200:1 / 64 MiB | 拒绝或截断并报告 |
| 资料库索引条目 | 10,000,000 | 拒绝，提示缩小库或分批 |
| AI 请求 / 响应 / 上下文 | 256 KiB / 2 MiB / 32,000 tokens | 截断或拒绝 |
| AI 端点超时 / 重试 | 60 s / 2 次 | 返回错误，可离线降级 |
| TLE 行长度 / OEM 头行数 | 256 字符 / 4,096 行 | 拒绝 |
| 访问区间数（单访问） | 1,000,000 | 拒绝，提示缩小时间范围 |
| 访问采样点（单访问） | 2,000,000 | 同上 |
| 传感器视场顶点 / 多边形顶点 | 64 / 4,096 | 拒绝 |
| 控制通道请求行 / 响应 | 8 MiB / 64 MiB | 关闭连接 / 截断并报错 |
| 星历采样点（单星） | 5,000,000 | 拒绝，提示增大步长 |
| 字符串属性 | 16 KiB | 拒绝 |

所有输入数在进入计算前做有限性（NaN/Inf）与范围检查；计数与偏移用检查算术；递归（对象树、帧链、ZIP 路径、XML 元素、meta-kernel 引用）有深度上限；分配量由输入规模决定时先查上限。NDM 与内核解析器在越界、截断、错误字节序、未知段类型时返回带定位的错误，不 panic；解析器与格式转换各有一组敌意输入与模糊测试。

### 文件与网络

- 桌面本机配置支持离线；远端计算仅向显式配置并授权的后台发送选定输入。基础表和外部资源包固定版本，不静默在线更新。AI provider 请求仍默认关闭并受独立同意边界约束。
- NAIF 资源准备遵守用户选择的源、配额与离线/按需网络策略；授权后可为任务取得缺块，无须每块弹窗。HTTPS 内容先按受信清单、哈希及许可/署名核验，再原子进入受控缓存；激活新版本必须建立新快照，不原地改变运行任务。超限、来源不匹配明确拒绝。内核原件只读，不在应用内修改。详见[运行时合同](runtime-and-data-services.md)。
- 资料库只读挂载：导入/索引不改写用户文件，拒绝目录遍历与符号链接逃逸，不抓取文档里的外部链接，不执行嵌入对象。资料库内容默认不出机器；只有用户显式开启 AI 并同意发送范围后，检索片段才可能随请求发出。
- 控制通道只监听 `127.0.0.1`，每个请求必须带会话 token，token 存放在仅属主可读的 settings 文件里（见 [control-protocol.md](control-protocol.md#安全)）。不提供远程监听、不提供无鉴权模式——这是明确拒绝的设计，不是 V0.1.0 的临时限制。
- MCP 只走 stdio，由父进程隔离；桥接模式复用控制通道 token。

### 资料库与 AI 安全

- **PDF/XML 是不可信输入。** PDF 只做文本层抽取（不做 OCR，扫描件明确报"无文本层"）；页数、内嵌对象、解压比、抽取文本大小都有上限（见上表），流与对象在受限内存内解析，越界即拒绝。NDM/XML 同样有大小、深度与元素数上限；不加载外部实体、不解析 XSD 网络地址、不执行任何嵌入内容。所有解析器不 panic，错误带文件与位置。
- **API key。** DeepSeek key 只存两处：settings 目录下仅属主可读（0600）的文件，或环境变量；写入 UI 时掩码显示，读回不回显。key 不进入日志、不进入项目文件、不进入 MCP/控制通道响应、不进入崩溃报告。提供"一键清除 key 与会话"命令（`ai.clear`），清除后立即回到默认关闭状态。
- **默认关闭与显式同意。** AI 默认关闭；首次启用必须显示"将发送什么"的预览（场景摘要字段清单 + 检索到的资料片段范围 + 目标端点与模型），用户确认后才记录 consent（provider、端点、模型、日期、发送范围）。consent 可随时撤销；撤销后不再发请求。更换端点或模型需要重新确认。
- **不自动执行。** AI 输出里的命令建议只是数据；执行必须由用户在命令路径确认，走正常 `CommandSpec` 校验与撤销栈。AI 不得自动改场景、自动保存、自动下载内核或访问网络之外的服务；工具调用只允许"只读检索"类操作。
- **审计与清理。** 本地记录 AI 请求的元数据（时间、provider、模型、token 数、结果状态、引用的资料 id），不含 key、不含完整 prompt 正文；记录可查看、可清除。资料库的导入记录同样可清除，清除索引不删除用户原文件。
- **许可与再分发。** 用户对资料负责；应用只记录许可标记。标记为"不可再分发"的资料不进入导出包、不进入语料仓库、不进入发布产物。资料库路径与内容不写入项目文件（只在 provenance 中记录哈希与文档号）。
### WASM 差异

| 能力 | 桌面 | WASM | 说明 |
|---|---|---|---|
| 计算入口 | 本机或显式远端后台 | HTTPS/WSS 后台；受限离线 Worker | 同一任务合同，均不在 UI 线程跑重计算 |
| 控制通道/MCP | 本机适配器 | 不直接提供原始 TCP/stdio server，可调用同一后台命令 | 不把浏览器能力限制等同后台限制 |
| 文件 | 本机路径或远端 artifact | 显式上传/下载及 artifact 引用 | 不把客户端绝对路径当服务器路径 |
| 后台执行 | 有界线程/受管工作进程 | 远端 worker；离线配置用 Web Worker | 不预设浏览器共享内存或 future 全部 Send |
| 无头渲染 | 本机/后台离屏任务 | 后台产物可下载，前端继续本地 GPU 显示 | 不默认采用连续视频流 |
| NAIF 内核 | 本机后台的数据服务 | 远端后台的数据服务；离线 Worker 按配额准备 | 不再宣称 Web 必须退回解析星历 |
| 资料库与 AI | 保持现有 local-first、默认关闭和显式同意规则 | 只开放后台已实现且授权的能力 | 不自动上传资料库或把服务密钥交给浏览器 |
| panic 行为 | unwind + 兜底 | abort | 因此 WASM 更依赖静态检查与测试 |

此表是新部署合同，不代表现有 Web 入口、后台或持久任务已经完成。共用 Rust 科学核心、输入快照和验收容差，而非未经验证的跨硬件逐位一致保证。当前 wasm 门只 check render/UI crate；真实浏览器启动、服务调用、CORS、Worker、断线重连和配额行为必须单独验收。

## 双语文档、版本与字体

- **中文是工作语言，英文是发布语言。** 根文档与 `docs/` 以简体中文为主，供 owner 使用；公开提交与发布必须有英文正式版：`docs/en/` 镜像、人工审校、术语表与固定评审人，CI 检查两套文档齐全且状态行/Revision history 同步。机器翻译只能作为草稿，不能直接发布。
- **版本唯一来源。** workspace 根 Cargo.toml 的 `[workspace.package] version` 是唯一版本来源；`cargo xtask version` 打印，`cargo xtask version set X.Y.Z[-pre]` 修改；About、`--version`、release 构建都读它。发布流程：main 升版本 → push 到 release 分支 → CI 构建全平台签名产物 → 创建/更新 draft GitHub Release（名如 `STKCraft v<version>`，RC 用 `X.Y.Z-rc.N`），维护者 publish。
- **变更记录。** 每个内部迭代维护 CHANGELOG.md；release notes 由合并的 PR 生成并附 `git diff v<prev> v<this> -- docs/parity-checklist.md` 的 parity delta；进度日志用 `docs/progress.d/` 片段（RFC-0017）。禁止手写或机器直译发布说明。
- **产物与标识。** 产物命名 `<app>-<version>-<platform>-<arch>.<ext>` + `SHA256SUMS.txt`；app id 按 ArtCraft 规则为 `ai.storyteller.<app>`（STKCraft 的最终 id 以 [versioning-and-changelog.md](versioning-and-changelog.md) 为准），套件 bundle 为 `io.stkcraft.app`；文件类型在 Info.plist/WiX/MIME 注册。
- **字体。** 来自 `storytold/craft-fonts` 的可选运行时输入 `CRAFT_FONTS_DIR`，不是 Cargo 依赖；manifest 记录 family/style/file/scripts/licence/SHA-256/pinned source，许可 OFL-1.1；本仓库不放字体文件，无字体时回退系统字体；CJK 由可选简体中文 manifest 提供。
- **统一格式与代码风格。** 文档用统一状态行、Revision history、量化表格与相对链接；代码格式 `rustfmt max_width=150`、`use_small_heuristics=Max`，clippy 在测试中允许 unwrap、WASM 上禁用会 trap 的时钟 API。细节见 [documentation.md](documentation.md) 与 [typography-and-style.md](typography-and-style.md)。
## 形式化层（Lean 4 / mathlib4，M17）

数学分两层，职责不同：**运行时数值实现**在纯 Rust 的 `stkcraft-mathlib`（可执行、可发布、MIT OR Apache-2.0）；**形式化定义与证明**在 `formal/` 的 `stkcraft-formal`（Lean 4 包，依赖 pinned mathlib4 commit）。形式化层不是数值库，也不进入产品。

| 项 | 内容 |
|---|---|
| 角色 | 规范与证明来源：旋转/四元数复合、坐标变换恒等式、开普勒方程根的唯一性（0≤e<1）、大地坐标/椭球恒等式、区间算术、数值方法基本性质等 |
| 范围 | V0.1.0 只覆盖 **10–15 个核心恒等式**；不声称证明 SGP4/HPOP 全算法 |
| 依赖 | Lean 4 工具链（Apache-2.0，elan/lake）+ mathlib4（Apache-2.0，pinned commit）；不是 Cargo 依赖，不链接产品 |
| 构建 | mathlib4 缓存 GB 级、构建分钟到小时级；只在本机/发布前运行，不进共享 CI |
| 门禁 | `cargo xtask lean`（owner-run）调用 `lake build`，结果写入发布检查表；共享 CI 只检查 `formal/` 清单与 FormulaSpec 的 `lean`/`proofStatus` 引用一致 |
| 产品边界 | 产品二进制不链接 Lean、不捆绑工具链或 mathlib4；`formal/` 的 Lean 源文件属于仓库代码（非 Rust），按 ADR 例外说明记录 |

- **FormulaSpec 对接。** 每条核心公式增加 `lean`（project/module/theorem + mathlibRev）与 `proofStatus`（`proved`/`unproved`/`not-formalizable`）；没有形式化引用的公式必须显式标 `unproved` 或 `not-formalizable`，不得留空冒充已证明。
- **诚实边界。** 形式化证明的成本远高于实现；V0.1.0 只覆盖核心恒等式，SGP4/HPOP/访问几何的完整算法仍靠公开测试向量与数值回归，不宣称"全部公式已形式化"。
- **不写定制算法。** 时间策略、坐标与轨道公式继续由 `time`/`frames`/`astro` 的 Rust 实现执行；Lean 只做定义与证明，不参与运行时计算。
- **许可与升级。** mathlib4/Lean 4 为 Apache-2.0，在允许名单内；记录 pinned commit 与构建结果。升级 mathlib4 需要单独评审并重跑 `cargo xtask lean`；不把工具链放进发布产物。

设计细节见 [formal-methods.md](formal-methods.md)，决策与替代方案见 [ADR 0007](adr/0007-mathlib4-lean.md)。
## 测试与验证

| 层次 | 内容 | 门禁 |
|---|---|---|
| 单元测试 | 每个 crate 的公开行为、错误路径、边界输入 | CI 必过 |
| 属性测试 | 时间/单位往返、帧转换互逆、区间代数、序列化往返 | CI 必过 |
| 数值 oracle | SGP4 Vallado 公开测试集、IERS/IAU 测试值、WGS84 算例、TwoBody 解析解 | CI 必过 |
| CCSDS 一致性 | NDM 族读取/映射、OEM/OMM、时间码、XML 错误定位；自造样本 + 官方示例等价重写 | CI 必过（V0.1.0 起） |
| NAIF 内核回归 | SPK 2/3/9/13、BPC/文本 PCK、FK/LSK/CK/meta-kernel 解析与状态输出；SHA-256 钉住的 fixture | CI 必过（V0.1.0 起） |
| 公式注册表 | `xtask mathlib`：每条公开公式有 FormulaSpec、出处、测试与 usedBy；id 唯一；生成 docs/mathlib.md 一致 | CI 必过 |
| skills | `xtask skills`：skill 由 CommandSpec 与对象 schema 生成、无漂移；12 个 V0.1.0 skills 齐全 | CI 必过 |
| knowledge | `xtask knowledge`：知识包可重建、版本一致、条目可回溯到注册表；检索接口冒烟 | CI 必过 |
| 时间政策 | 闰秒表驱动：2016-12-31、2027-05-19/20、冻结后无 `23:59:60`；CCSDS 时间码/ADM/TDM/LSK 一致 | CI 必过 |
| 英文文档 | `docs/en/` 与中文文档齐全、状态行/Revision history 同步、术语表与人工审校记录 | CI 必过 |
| 版本与变更记录 | `xtask version` 单一来源；release notes 由合并 PR + parity delta 生成；产物命名与 `SHA256SUMS.txt` | 发布门 / CI 检查 |
| 字体与格式 | craft-fonts 可选输入、无字体入库、manifest/SHA-256/OFL；rustfmt/clippy 配置 | CI 必过 |
| 套件注册 | launcher catalog 字段、桌面入口、`.stkcraft` 文件关联、只读发现；不自动安装/启动 | CI 必过 |
| 形式化层（owner-run） | `cargo xtask lean`：pinned mathlib4 上 `lake build` 通过；10–15 个核心恒等式 proved；发布检查表记录构建结果 | 发布前 owner-run，不进共享 CI |
| 形式化清单一致性 | `formal/` 清单与 FormulaSpec 的 `lean`/`proofStatus` 引用一致；产品二进制不含 Lean 运行时 | CI 必过 |
| 资料库 | SHA-256、元数据、文本抽取、索引重建、provenance；损坏 PDF、超大页数、路径遍历、无文本层 | CI 必过 |
| AI（mock） | provider 契约、prompt 组装、引用格式、consent 门控、离线降级；不访问真实网络 | CI 必过 |
| oracle 对照 | CSPICE/nyx 黑盒 owner-run 数值对比；ANISE 仅作格式参考 | 不进 CI，结果记录 [target-app-parity.md](target-app-parity.md) |
| 访问验证 | 与 1 s 暴力采样比对区间边界与漏检 | CI 必过（小语料） |
| 金样测试 | 报告 CSV、OEM 输出、渲染 PNG（小尺寸、容差比较） | CI 必过 |
| 端到端 | 9 条 core gate 工作流，Windows/macOS/Linux | 发布前必过 |
| 模糊测试 | 项目文件、TLE、OEM、CSV、NDM/XML、PDF、控制通道 JSON、AI 响应解析 | 持续运行，语料入库 |
| 性能基准 | 传播、访问、渲染、加载，记录机器与版本 | 每次发布记录 |
| STK 对照 | 数值/行为差异，owner 运行 STK 许可环境 | 不进 CI，结果写入 [target-app-parity.md](target-app-parity.md) |

- **core gate（V0.1.0 验收门，9 条）：** ① 场景→卫星→传播→显示（时间动画正确）；② 设施/传感器→访问→报告/图表；③ 保存→重开→导出（数值与视图一致）；④ Agent/CLI/MCP 无头全流程，四条通道行为一致；⑤ CCSDS/NAIF 互操作（NDM 全族读写往返一致、时间码正确；SPK/PCK/FK/LSK/CK/meta 加载与查询正确；损坏/超限输入干净报错）；⑥ 资料库 + DeepSeek（导入用户标准资料→索引/哈希/版本正确→助手回答引用文档号与哈希；无 key/离线明确降级；AI 不自动执行命令）；⑦ 工程格式 + 公式 + 知识/技能（STK `.sc` 导入给出逐项保真报告；`.stkcraft` 往返一致；mathlib 每个公式有出处/测试/使用点；每个对象 skill 与 CommandSpec 一致，AI 可回答并引用）；⑧ 时间政策 + 双语文档 + 版本/变更记录 + 字体/格式 + 套件注册（2027-05-20 前后测试、无 `23:59:60`；英文正式文档完整且人工审校；release notes 由合并 PR 生成并附 parity delta、每个内部迭代维护 CHANGELOG.md；字体取自 craft-fonts、无字体入库、格式检查通过；launcher catalog/桌面入口/文件类型注册通过）；⑨ 形式化层（`stkcraft-formal` 在 pinned mathlib4 上 `lake build` 通过；10–15 个核心恒等式 proved；核心 FormulaSpec 有 `lean` 引用或显式 `unproved`；产品二进制不含 Lean 运行时；发布检查表记录证明构建结果）。9/9 在 Windows/macOS/Linux 通过才算 V0.1.0；FreeBSD 与 Web 不计入验收门。
- **新增双端验收：** 上述历史 core gate 不能代替 Web/后台验收。交付双端计算能力前必须完成[运行时合同](runtime-and-data-services.md)的浏览器与独立程序实测；FreeBSD 平台支持仍单独验证。
- **命令一致性测试：** 每条命令至少在 UI 路径与 `engine.execute` JSON 路径各有一个测试；参数 schema 往返（默认值、单位、枚举）保持稳定。
- **性能口径：** 基准必须写机器、负载、构建类型与前后对比；未实测的数字在本套文档中一律标 `target` 或 `estimated`。
- **CCSDS 一致性套件：** 每个 NDM 类型都有正向、边界与负向用例；消息全部自造，官方示例只做等价重写，不复制原文；错误必须能定位到行/列/元素路径。一致性级别与采纳矩阵见 [ccsds-parity.md](ccsds-parity.md)。
- **内核回归：** 公开 NAIF 内核裁剪为小型 fixture（放 corpus 仓库并以 SHA-256 固定，不入主仓库），覆盖 Type 2/3/9/13、跨段边界、时间越界、损坏 DAF 与错误字节序；读取结果与 CSPICE 的 owner-run 记录比对。
- **oracle 关系：** CSPICE/nyx 只作 owner-run 黑盒对照，不进 CI；nyx 为 AGPL-3.0，不读其源码；CSPICE 不链接、不捆绑；对照结果与许可约束记录在 [target-app-parity.md](target-app-parity.md) 与 [gaps.md](gaps.md)。
- **资料库测试：** 同一文件重复导入得到相同 SHA-256；索引删除后可完整重建；元数据与 provenance 往返一致；损坏 PDF、无文本层、路径遍历、解压炸弹都被拒绝且不 panic。
- **AI 测试：** 用 mock provider 覆盖流式/非流式、超时、限流、错误码、离线降级；prompt 组装与引用格式用固定快照比对；consent 关闭时断言零网络请求；真实 API 测试只在 owner 环境运行，不进 CI。
- **性能目标（target）：** 1,000 份文档首次索引 < 120 s、检索 P95 < 100 ms、AI 首 token < 5 s（依赖网络）；内存峰值与加载基准见 [hardware-parity.md](hardware-parity.md)。
- **生成物门禁：** `cargo xtask mathlib`、`xtask skills`、`xtask knowledge` 是 CI 的一部分；任何公式/对象/命令改动必须同步注册表与生成物，否则 CI 失败。
- **闰秒边界测试：** 2016-12-31 历史闰秒、2027-05-19/20 冻结边界、冻结后不出现 `23:59:60`；CCSDS 时间码/ADM/TDM/NAIF LSK 使用同一张表。
- **双语发布门：** 中文工作文档与 `docs/en/` 正式文档必须同时存在、状态行与 Revision history 同步、英文经人工审校；CI 只检查完整性，不把机器翻译当审校。
- **版本与变更记录门：** 版本只来自 workspace Cargo.toml；release notes 来自合并 PR + parity delta，必须维护内部迭代 CHANGELOG.md 或机器直译。
- **字体与套件门：** craft-fonts 是可选输入、仓库无字体文件；launcher catalog/桌面入口/文件类型注册检查通过，且不自动安装或启动其他应用。
- **形式化门：** `cargo xtask lean` 是**发布前 owner-run** 门，不进共享 CI（house rule 11；mathlib4 构建成本不适合每次 PR）。CI 只检查 `formal/` 清单、pinned commit 与 FormulaSpec 引用一致；产品构建不链接 Lean，发布检查表记录证明构建结果。
- **形式化诚实性：** 只有 `proofStatus=proved` 的恒等式可以在文档/报告中称"已形式化证明"；`unproved`/`not-formalizable` 必须保留原状态，不得用"证明了核心算法"这类表述。
- **覆盖率目标：** L0/L1 行覆盖 ≥ 70%（target）；解析器与安全关键路径的敌意输入测试不得减少。

## 与 STK 对象/模型的对应关系

### STK 版本与销售打包（事实基线，2026-11）

- 最新版本 **STK 13.1.0**（2026-03-05 发布，Ansys 2026 R1），Help 最后更新 2026-09；上一版 **13.0**（2025-08-08，Ansys 2025 R2），维护版 **13.0.1**（2025-11-14，安装后默认不监听 Connect）。本文档 Target 为 13.1.0（2026 R1 基线）。
- 自 **12.3**（2021-10-20）起，销售打包为 **STK Pro / STK Premium (Air) / STK Premium (Space) / STK Enterprise**；"Professional"与"Integration"是 12.3 之前的旧口径，Integration 曾是独立附加项，不是现行 SKU。
- 公开对象模型**没有 Submarine 类**；水下平台用 Ship/GroundVehicle 或外部星历近似。没有名为"STK Search"或"STK ConOps"的模块——ConOps 是分析概念，不是模块名。
- STK 的有效子对象包括 Antenna、Sensor、Receiver、Transmitter、Radar、Attitude Coverage，其可用性按父/祖父对象判定。
- 场景保存为**目录**：`.sc` 主文件 + 每对象一个文件（卫星为 `.sa`）+ 工作区 Excel Workbook。`.vdf` 是 **Visual Data File**（供 STK Viewer 的打包容器，可加密/限 Viewer）；`.vd` 是 **Vector Data File**（向量数据表）。两者不同，不能混用。
- Connect 默认 TCP 端口 **5001**；13.0.1 起默认不监听，需在 Preferences ▸ Connect 勾选 Allow Connect；13.1 增加 TLS/认证相关选项（AllowExternalConnect、ConnectTls* 等）。
- **PySTK**（PyPI `ansys-stk`，导入名 `ansys.stk`）**0.3.0，MIT**，Python ≥ 3.10，Windows/Linux，默认 Windows automation、可选 gRPC；运行时仍需合法 STK 授权。**STK Engine** 支持 Windows 与 Linux，桌面版仍是 Windows。

下表用于对标与范围控制。"支持程度"是 V0.1.0 目标，不是现状；未列出的 STK 模块按"不支持"处理。

| STK 对象/模块 | STKCraft 类型/状态 | V0.1.0 支持程度 |
|---|---|---|
| Scenario | `Scenario` 文档对象 | 支持（target）：时间、单位、对象树、视图 |
| Satellite | `Satellite` 对象 + 传播器 | 支持（target）：根数/笛卡尔/TLE，TwoBody/J2/J4/SGP4/HPOP |
| Facility | `Facility` 对象 | 支持（target）：大地坐标、站心系 |
| Target | `Target` 对象 | 支持（target） |
| AreaTarget | `AreaTarget` 对象 | 部分（target）：边界与点包含，不做覆盖 |
| Planet | `Planet` 对象 + `ephem` 星历 | 支持（target）：月球、太阳、八大行星；正式状态要求锁定 NAIF 数据及实体中心覆盖 |
| Star | `Star` 对象 | 支持（target） |
| Sensor | `Sensor` 子对象 | 支持（target）：圆锥/矩形、固定/跟踪；Antenna/Receiver/Transmitter/Radar 不在 V0.1.0 |
| Access | `access` 计算对象 | 支持（target）：仰角/方位/距离/距离变化率/视线/太阳/光照/时间窗 |
| Report & Graph | `report` 报告与图表 | 部分（target）：预置对象/轨道/访问报告，TXT/CSV，SVG/PNG 图表 |
| 3D Graphics 窗口 | `render` 3D 视图 | 部分（target）：地球/轨道/星下点/传感器/访问/相机 |
| 2D Graphics 窗口 | `render` 2D 地图 | 部分（target）：等距圆柱/墨卡托 |
| Astrogator（机动、目标求解） | — | 计划（V0.3，Astrogator-lite） |
| Coverage（覆盖、FOM） | — | 计划（V0.2） |
| RF/通信、Radar | — | 计划（V0.4） |
| EOIR | — | 计划（V0.5） |
| Missile（MTK） | — | 计划（V0.5）；ConOps 是分析概念，不是模块 |
| AdvCAT / 交会与碰撞 | — | 计划（V0.5） |
| OD（定轨） | — | 计划（V0.5）；ODTK 是独立产品，不列为 STK 模块 |
| Chains | — | 计划（V0.5 之后） |
| Scheduler | — | 计划（V0.5 之后） |
| Connect / COM / STK Engine | 控制通道 + CLI + MCP | 不复刻 Connect（默认 5001、13.0.1 起默认关闭、13.1 有 TLS/认证选项）；Connect 命令子集兼容 V0.6 评估；COM/STK Engine 明确不做 |
| Python API（PySTK `ansys-stk` 0.3.0，MIT） | — | 不实现；运行仍需 STK 授权，Agent 路径用 MCP/CLI（V0.1.0） |
| SPICE/NAIF 内核（SPK/BPC/PCK/FK/LSK/CK/meta-kernel） | `ephem::kernel`（自研只读） | 支持（target）：SPK 2/3/9/13、BPC/文本 PCK、FK/LSK/CK/meta-kernel；DSK 不做（V1.0 前评估） |
| 地形 / 影像库 | — | 计划（V0.6.0 后评估） |
| 3D 模型导入（glTF） | — | 计划（V1.0.0 前评估） |
| `.vdf`（Visual Data File） | — | 不支持（仅识别，V0.2.0 评估） |
| `.vd`（Vector Data File） | `formats`（V0.2.0 计划） | 不支持（V0.2.0 计划导入导出） |
| `.sc` 场景目录（`.sc` + 每对象 `.sa` 等 + Workbook） | `formats` 只读导入 | 支持只读（target）：目录嗅探、对象树/时间/属性/可推导轨道；未知项报告；保真分级 A–D；不写回 |
| 公式库 / 知识包 / 对象 skills（STK 无对应内置能力） | `mathlib` + `knowledge` | 支持（target）：C15/C16；AI 只读消费、不自动执行 |
| CCSDS NDM 族（OPM/OMM/OEM/OCM/ADM/TDM/NDM-XML/时间码） | `formats::ccsds` | 支持（target）：V0.1.0 全族读写 + CDM/RDM/PRM 只读 |
| 用户资料库 + AI 助手（STK 无对应内置能力） | `standards` + `ai` | 支持（target）：C13/C14；默认关闭、AI 不自动执行 |
| 形式化证明（STK 无对应） | `formal/`（`stkcraft-formal`，Lean 4 + mathlib4） | 支持（target）：M17；开发期证明，不进入产品运行时 |

按项目统一口径，V0.1.0 的**功能广度约 17%（约 90 / 540 项；其中与 STK 同功能项约 60 / 540 ≈11%）**、**就绪度约 30%（加权 30.1）**、主流从业者约 24%、基础用户约 40%；本节表格是这些数字的结构来源之一，完整方法见 [target-app-parity.md](target-app-parity.md) 与 [parity-checklist.md](parity-checklist.md)。

## Revision history

| 日期 | 变更 | 摘要 |
|---|---|---|
| 2026-11-09 | major | 按全库研究校准有效合同，区分目标/代码快照/双端后台/科学验收；偏移证据见 design-realignment |
| 2026-11-09 | major | 确立适用蓝皮书的原生科学交换，排除默认自有二进制/Protobuf 科学格式，保留 NAIF 原件并补 OCM |
| 2026-11-09 | major | 纳入双端统一计算后台与 NAIF 必需数据服务；修订可选内核/解析默认和 Web 无内核的旧合同，接口及部署保持 proposed |
| 2026-11-09 | minor | 统一用户版本/CHANGELOG 规则与基础优先的当前状态边界；保留原设计记录 |
| 2026-11-08 | minor | 新增 M17 形式化层（`stkcraft-formal`，Lean 4 + pinned mathlib4，不链接、不进运行时、发布前 owner-run `cargo xtask lean`）；M0–M17、9 条验收门；数字更新为 1,260–1,950 / 3,840–5,890、数值 35%、就绪度 30.1 |
| 2026-11-08 | minor | 新增 C18 时间政策（CGPM-2026 闰秒冻结/表驱动）与 C19 ArtCraft 套件注册/互联；新增 `suite` crate、双语文档/版本/字体规则、M0–M17 与 9 条验收门；数字更新为 1,260–1,950 / 3,840–5,890、30.1/24/40 |
| 2026-11-08 | minor | 范围更新：新增 C15 mathlib、C16 knowledge/skills、C17 STK 工程只读导入；新增 `mathlib`/`knowledge` crate 与数据流；该轮数字口径已被第五轮取代 |
| 2026-11-08 | minor | 范围更新：C11–C14 进入 V0.1.0（CCSDS 全族、NAIF/SPICE 内核、用户资料库、DeepSeek）；新增 `standards`/`ai` crate、数据流、依赖与安全、WASM 降级；该轮数字已被第四轮取代 |
| 2026-11-08 | minor | 评审修订：CCSDS-first（`formats::ccsds`）、自研 NAIF 内核（`ephem::kernel`）、数据流与依赖许可、解析上限、一致性测试、STK 13.1.0 事实修正 |
| 2026-11-08 | major | 初版：V0.1.0 设计基线架构，分层 crate、数据模型、时间/坐标、传播、访问、渲染、文件、命令、安全、测试与 STK 对应关系 |
