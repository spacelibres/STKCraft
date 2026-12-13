> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** minor · **Target:** Ansys STK 13.1.0（2026 R1 基线）

# ADR 0002：CCSDS-first 与自研 NAIF 内核读取

- **状态：** 已接受（2026-11-08）
- **日期：** 2026-11-08
- **范围：** 全部版本；CCSDS NDM 全族与 NAIF 内核读取均自 V0.1.0
- **相关：** [architecture.md](../architecture.md)、[ccsds-parity.md](../ccsds-parity.md)、[ccsds-standards.md](../ccsds-standards.md)、[file-format-parity.md](../file-format-parity.md)、[ADR 0001](0001-clean-room-and-open-standards.md)


**2026-11-09 修订：** 自研纯 Rust 读取器与依赖排除决定继续有效；科学交换、数据就绪和部署以[设计校准](../design-realignment.md)、[科学交换](../scientific-data-exchange.md)和[运行时合同](../runtime-and-data-services.md)为准。原版本标签是历史目标，不是完成声明。本修订不引入依赖或扩大数据再分发授权。

## 背景

本轮用户提供了四类可直接用于设计的资料：本地 CCSDS 规范库（`docs/ccsds_standards/`，496 份 PDF、245 个文档号、255 系列、524.9 MiB）、STK DevKit 公开文档（Object Model、Connect、PySTK、STK Engine、STK X）、NAIF/NASA SPICE Toolkit 与公开内核、nyx-space 与 ANISE/hifitime 等 Rust 生态库。它们分别回答了三个问题：外部数据交换按什么规范、星历与坐标怎么读业界标准内核、哪些现成库可以用。

三个问题里，前两个是能力问题，第三个是许可与工程约束问题。Craft 的房子规则要求净室、许可白名单、"永不崩溃且禁止 unsafe"；STKCraft 以 MIT OR Apache-2.0 发布，必须保证每个依赖都能再分发、每个数值都能被独立验证。任何看起来"能省时间"的现成库，只要越过这三条，就不能进依赖集合。

已核实的许可与事实如下（写作依据，不构成法律意见）：

| 组件 | 许可/规则 | 对本项目的含义 |
|---|---|---|
| nyx-space | AGPL-3.0（premium 能力另有商业双许可） | 不得作为依赖；按房子规则不读其源码；最多以黑盒方式跑合成用例做 oracle |
| hifitime | MPL-2.0 | 不在许可白名单；不作依赖；时间语义只作参考，日历运算仍走 `chrono` |
| ANISE | MPL-2.0；支持 BSP/SPK、BPC/PCK，文本内核需转换为 `.pca`/`.lka`；不支持 CK/DSK/IK/EK | 不作依赖；只作内核格式与行为的参考 |
| NASA SPICE Toolkit / CSPICE | NAIF 规则：商用允许、不收费；**未修改 toolkit 的再分发需 NAIF 书面许可**；不是 OSI 开源；C 库 | 不链接、不捆绑；仅 owner-run 黑盒 oracle 与公开文档来源 |
| SPICE 内核数据 | NAIF 分发，可下载、可再分发（未修改保留署名；修改后须换名并注明修改者） | 元数据与下载清单可入库；二进制内核入 corpus/下载，不入主仓库 |
| STK DevKit | 公开文档（`help.agi.com/stkdevkit`） | 只用于接口语义对标；不复制帮助文本、示例或头文件 |


此前 V0.1.0 的互操作设计以"OEM + CSV + TLE"为主，格式少但各自为政：CSV 是自定义列定义，OEM 只覆盖星历，姿态与观测没有标准出口。用户提供的 CCSDS 规范库改变了这个前提——既然行业标准已经完整覆盖轨道、姿态、跟踪、交会与时间码，继续维护自定义格式只会增加解析器、测试与迁移成本，并让"可被独立工具解析"变成一句无法验证的话。CCSDS-first 因此不是"多支持几个扩展名"，而是把外部交换的数据模型统一到一套公开规范上。
因此本 ADR 要固定三件事：外部数据交换的规范基线、内核读取的实现路线、依赖与许可边界。它同时解释为什么"直接用某个库"被否决。

## 决策

### 1. CCSDS-first：外部导航数据以 NDM 族为规范基线

- **规范族。** 外部轨道、姿态、跟踪与交会数据一律走 CCSDS NDM 族：ODM（CCSDS 502.0-B-3，覆盖 OPM/OMM/OEM/OCM）、ADM（504.0-B-2，覆盖 AEM/APM/ACM）、TDM（503.0-B-2）、NDM/XML（505.0-B-3）、CDM（508.0-B-1，批准范围为只读）、RDM（508.1-B-1）、PRM（509.0-B-1）、时间码（301.0-B-4）；参考 Green Books 500.0-G-4、500.1-G-2、500.2-G-3。RF/OD 相关的 401.0-B-32、414.1-B-3、431.1-B-1、506.1-B-1 只作后续版本的参考，不进入 V0.1.0。
- **唯一入口。** 全部解析与序列化在 `formats::ccsds` 内完成，调用方不得写临时解析器。子模块按消息族划分：`odm`、`adm`、`tdm`、`cdm`、`ndm_xml`、`timecode`、`common`；KVN 文本与 XML 解析为同一内部类型，写回时按调用方要求选择编码。
- **内部对齐。** 计算类型复用标准语义，不再把原生 JSON 定义成 CCSDS 的 1:1 等价模型。OPM 瞬时状态、OMM 平均根数、OEM 采样与 OCM 各块分开；保留原件引用、版本、字段及转换/损失。原生组织/schema 按真实源码和显式迁移管理。
- **本地规范库。** `docs/ccsds_standards/` 是只读参考库，不提交 PDF 本体；提交索引与校验和（[ccsds-standards.md](../ccsds-standards.md)、`ccsds-standards.sha256`）与采纳矩阵（[ccsds-parity.md](../ccsds-parity.md)）。实现只依据文档号、标题、条款号与自写摘要；禁止把标准正文、表格或示例整段复制进代码与文档。
- **版本管理。** 固定所选文档/颜色/issue/修订、官方 schema/注册值及散列；高 issue 或没有历史声明不能证明现行。全部官网版本逐项核验仍待完成。C0–C4 是内部规划深度，不是官方认证。
- **V0.1.0 范围。** NDM 全族读写：ODM（OPM/OMM/OEM/OCM）、ADM（AEM/APM/ACM）、TDM、NDM/XML（读写）、时间码 301.0-B-4；CDM/RDM/PRM 只读；一致性套件与负向用例。"文件与互操作"维度目标为 36%，新增的是完整 NDM 读写与一致性证据，而不只是只读导入。

### 2. 自研 `ephem::kernel`：NAIF 内核的只读读取器

- **格式范围（V0.1.0）。** SPK Type 2/3（Chebyshev）、Type 9/13（Lagrange/Hermite，13 为可不等间隔 Hermite）、BPC 与文本 PCK、FK、LSK、CK、meta-kernel。DSK 不做（V1.0 前评估）；IK/EK 不计划。所有格式依据 NAIF 公开文档（含 SPK/BPC/PCK/FK/LSK 的 required reading）实现，不读 CSPICE 或 ANISE 的源码。
- **只读数据源。** 内核加载后形成不可变的 KernelSet，可被多个计算共享；解析器校验 DAF 头、字节序、记录大小、段类型与时间覆盖，任何不一致返回可定位错误。使用安全文件读取与有界缓存，不用 `mmap`（需要 `unsafe`），不链接 C 库。
- **输出内部表示。** 按内核类型解释时标与框架。SPK 历元使用 J2000 起算的 TDB 秒，CK 时间需要 SCLK；经固定 time/frame 上下文转换到计算视图并保留来源。内部时刻 `Epoch`（整数纳秒 TAI）有独立的已声明零点，LSK 是时间转换输入，不是所有内核时间标签的通用解析器；政策冲突明确报告。
- **数据管理。** NAIF 是选定正式自然星历/几何的数据基础；计算前准备所需固定基础/任务资源，覆盖不足明确报告，不静默替换为解析星历。原件外部只读保存；先使用本地原件/整件缓存，精细分块按测量需求演进。本段不授予整库再分发许可，来源限制与发布审批仍分别核对。
- **一致性目标。** 与 CSPICE 的 owner-run 黑盒对照位置差 < 1e-6 km（target, unverified）；与源内核的插值误差写进结果元数据；加载与查询基准见 [hardware-parity.md](../hardware-parity.md)（1 GB SPK 加载 < 2 s、单核 100 万查询/s 为 target）。

### 3. 依赖与许可边界

- **依赖白名单。** 只引入 Craft 许可白名单内的依赖：`chrono`（MIT OR Apache-2.0）、`nalgebra`（Apache-2.0）、`serde`/`serde_json`（MIT OR Apache-2.0）、`wgpu`（MIT OR Apache-2.0）、`egui`/`eframe`（Craft fork，MIT OR Apache-2.0）、用于 XML 的 MIT 许可解析库（候选，需审计）。新依赖必须在变更说明里写用途、许可证与替代方案，并在 NOTICE/ATTRIBUTION 留痕。
- **明确不依赖。** ANISE（MPL-2.0）、hifitime（MPL-2.0）、nyx-space（AGPL-3.0）不在白名单；CSPICE 为 C 库且受 NAIF 再分发规则约束，链接它需要 `unsafe`。MPL/AGPL/专有依赖一律不引入；确需引入时必须由 owner 决策、另立 ADR 并更新 NOTICE——默认是"不"。
- **禁止 unsafe。** 工作区 `unsafe_code = "forbid"`。CSPICE 的 FFI 直接违反这条规则，因此不是"以后再评估"，而是当前设计上排除；自研读取器是这条规则的直接产物。
- **oracle 政策。** CSPICE 与 nyx 只作 owner-run 黑盒对照（运行后比数值），不进 CI；nyx 为 AGPL，不读源码、不链接；ANISE 只作格式参考。对照结果、环境与限制记录在 [target-app-parity.md](../target-app-parity.md)，不写成"已测量"。

### 4. 与净室和公开规范的关系

CCSDS 标准、NAIF 文档、IERS/IAU 文档都是公开规范，可以作为实现依据；STK DevKit 只用于接口语义对标。二者都只允许"读规范、写自己的实现与测试消息"：不复制正文、表格、示例、头文件或帮助文本。测试消息全部自造；官方示例只在"等价重写"后使用。这条边界与 [ADR 0001](0001-clean-room-and-open-standards.md) 一致，本 ADR 只补充"规范从哪里来、数据怎么读"。

### 5. 实施顺序与验证门

- **顺序。** V0.1.0：时间码（301.0-B-4）→ NDM/XML 读写骨架（505.0-B-3）→ OMM/OPM/OEM 读写（502.0-B-3）→ ADM（AEM/APM/ACM）与 TDM → 一致性框架与负向用例 → SPK 2/3/9/13 → BPC/文本 PCK/FK/LSK/CK/meta-kernel → 内核下载与校验；CDM/RDM/PRM 只读。DSK 不做（V1.0 前评估）。
- **一致性级别。** 采纳矩阵使用 C0–C4：C0 不适用；C1 语法可读；C2 语义正确映射到内部模型；C3 双向往返一致；C4 与官方或独立工具结果一致。V0.1.0 的目标是 NDM 全族读写 C3、时间码 C3、CDM/RDM/PRM 只读 C2、内核读取以"与 CSPICE owner-run 对照一致"作为 C4 的证据来源。
- **先测试后实现。** 每个格式先写自造测试消息与负向用例，再写解析器；错误必须能定位到行/列/元素路径；不支持的可选块跳过并记 `warning`，必需的块缺失则整条消息失败——不允许"半解析后继续"。
- **门禁。** CCSDS 一致性套件与内核回归进入 CI；owner-run 对照（CSPICE/nyx）不进 CI，但每次对照都要记录版本、内核哈希与差异。没有这些证据，不得在文档中写"已符合"或"已测量"。

## 后果

- **工时。** V0.1.0 的 M8 为 **155–235 agent-hours**，V0.1.0 合计 **1,260–1,950**；V0.2.0 增量 **420–580**；V0.1.0 之后阶梯合计 **2,520–3,840**；全量 **3,840–5,890**。headline 数字（广度 ≈17%（90/540）、就绪度 ≈29%、主流 ≈24%、基础 ≈39%）以第四轮口径为准。
- **测试资产。** 需要 CCSDS 一致性套件（自造正向/边界/负向消息）、NAIF 内核回归 fixture（公开内核裁剪后放 corpus，以 SHA-256 固定）、NDM 大消息解析基准与内核加载/查询基准。这些资产比 V0.1.0 原计划多，但可复用、可审计。
- **维护负担。** 每季度核对 CCSDS 修订；内核版本要钉住哈希并在项目 manifest 记录；NDM/XML schema 演进与 DAF 变体需要持续回归；CSPICE/nyx 对照依赖 owner 的许可环境，不能自动化。
- **风险。** 自研 DAF/SPK/BPC 解析的工作量与边界条件（跨段、越界、损坏文件）是主要技术风险；NDM/XML 的元素级错误定位需要额外设计；内核体积可能达到 GB 级，必须给内存与加载时间上限。缓解方式是把解析器拆小、用敌意输入与模糊测试、把 fixture 放入 corpus，而不是在主仓库放大二进制。
- **正向后果。** 数据交换不再依赖自定义格式；星历可以接入业界公开内核；全部实现留在纯 Rust、可跨平台（含 WASM 的内置星历路径），且没有新增不可再分发的依赖。

- **对其它文档的联动。** 本 ADR 生效后，[file-format-parity.md](../file-format-parity.md) 的 NDM/内核矩阵、[gaps.md](../gaps.md) 的 FF/N/E 行、[roadmap.md](../roadmap.md) 的 M8/M9 与 V0.2 范围、[hardware-parity.md](../hardware-parity.md) 的内核基准、[releasing.md](../releasing.md) 的内核清单必须在同一轮更新；数字以 update-brief 为准，不各自加总。
**判定标准。** 之后任何"直接用现成库"的提议，都要先回答三个问题：许可证能否随 MIT OR Apache-2.0 再分发、是否引入 `unsafe`/C FFI、格式覆盖与失败回退是否可控。三个问题里有一个否定，就按本 ADR 的边界处理；需要例外时另立 ADR 并更新 NOTICE，而不是在依赖清单里悄悄加一行。

## 替代方案

**A. 把 ANISE 作为依赖读取内核。** 否决。理由：MPL-2.0 不在 Craft 许可白名单；它不支持 CK/DSK/IK/EK，文本内核需要先转换，等于把兼容性交给第三方的转换器；格式支持随上游演进，STKCraft 无法独立修复；引入它还让"内核读取"这一核心能力依赖外部项目。可以读它的公开接口与行为作为参考，但不链接、不复制。

**B. 通过 FFI 链接 CSPICE。** 否决。理由：C 库 + FFI 需要 `unsafe`，违反工作区禁令；NAIF 规则要求未修改 toolkit 的再分发取得书面许可，且 SPICE 不是 OSI 开源；CSPICE 无法在 WASM 上运行，破坏平台矩阵；把它作为运行时依赖会让"开源、可审计、跨平台"三个目标同时受损。CSPICE 只保留为 owner-run oracle。

**C. 依赖 nyx-space 做传播/星历。** 否决。理由：AGPL-3.0 与 MIT OR Apache-2.0 分发不兼容，网络使用条款还会波及宿主应用；房子规则要求不读 AGPL 源码，而"只链接不阅读"仍把 AGPL 变成依赖；premium 能力另有商业许可。nyx 只作黑盒对照，用来发现数值差异，不作为实现来源。

**D. 依赖 hifitime 处理时间。** 否决。理由：MPL-2.0 不在白名单；房子规则明确时间走 `chrono`；两套 TAI/UTC 语义并存会增加不一致风险。内部仍用 TAI 秒 + 版本化闰秒表，hifitime 只作语义参考。

**E. 继续用 TLE/OEM 加自定义格式，不引入 NDM 族。** 否决。理由：失去与 CCSDS 生态的互操作与一致性证据；自定义格式无法用公开测试套件验证；本轮的本地规范库正是为了消除这种"自说自话"。

**F. 把规范 PDF 或官方示例文本提交进仓库。** 否决。理由：524.9 MB 的体积与再分发策略不允许；标准文本受版权保护；只提交索引、校验和与自写摘要，正文留在本地只读库。

## 参考

- CCSDS 官方网站与标准目录：<https://public.ccsds.org/>
- CCSDS 502.0-B-3（Orbit Data Messages，April 2023）：<https://public.ccsds.org/Pubs/502x0b3e1.pdf>
- CCSDS 301.0-B-4（Time Code Formats）：<https://public.ccsds.org/Pubs/301x0b4e1.pdf>
- NAIF 使用规则（再分发与许可）：<https://naif.jpl.nasa.gov/naif/rules.html>
- NAIF SPICE Toolkit 文档：<https://naif.jpl.nasa.gov/naif/toolkit.html>
- NAIF 公开内核与数据：<https://naif.jpl.nasa.gov/naif/data.html>
- SPK required reading：<https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/spk.html>
- nyx-space（AGPL-3.0）：<https://github.com/nyx-space/nyx>
- ANISE（MPL-2.0）：<https://github.com/anise-toolkit/anise>
- hifitime（MPL-2.0）：<https://github.com/nyx-space/hifitime>
- STK DevKit（公开接口文档）：<https://help.agi.com/stkdevkit/>
- IERS 与 IAU 公开文档：<https://www.iers.org/>、<https://www.iausofa.org/>
- Craft house rules：<https://github.com/storytold/craft-contrib>

## Revision history

| 日期 | 变更 | 摘要 |
|---|---|---|
| 2026-11-09 | major | 按全库研究校准有效合同，区分目标/代码快照/双端后台/科学验收；偏移证据见 design-realignment |
| 2026-11-08 | minor | 范围更新：CCSDS 全族与 NAIF/SPICE 内核（含 CK）提前到 V0.1.0；工时口径随后由第四轮更新为 1,260–1,950 / 3,840–5,890 |
| 2026-11-08 | major | 初版：CCSDS-first、自研 NAIF 内核读取、依赖与许可边界、后果与替代方案 |
