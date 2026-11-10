# STKCraft 版本规划（roadmap）

> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** minor · **Target:** Ansys STK 13.1.0（2026 R1 基线）

> **历史设计基线：** 以下里程碑标签和功能版本阶梯保留 2026-11-08 记录，尚未重新验收。实际执行顺序以[全局规划](project-plan.md)为准，内部迭代依[版本规程](versioning-and-changelog.md)。表中的完成标签不能作为产品验收结论。

本文件是 STKCraft 的版本规划详情：当前焦点、V0.1.0 的 M0–M17 里程碑与 9 条验收门、V0.2.0–V1.0.0 的版本阶梯、进入 Beta 前的检查表与维护规则。一页摘要见 [ROADMAP.md](../ROADMAP.md)；对标见 [target-app-parity.md](target-app-parity.md)；缺口见 [gaps.md](gaps.md)；分层见 [architecture.md](architecture.md)；时间政策见 [leap-seconds.md](leap-seconds.md)；版本/变更见 [versioning-and-changelog.md](versioning-and-changelog.md)；文档见 [documentation.md](documentation.md)；字体排版见 [typography-and-style.md](typography-and-style.md)；套件见 [suite-integration.md](suite-integration.md)；mathlib 与形式化见 [mathlib.md](mathlib.md)、[formal-methods.md](formal-methods.md)；知识包见 [knowledge-and-skills.md](knowledge-and-skills.md)。

工时单位是 **agent-hours**（Opus 5.5 级 agent 校准），一律区间估计；数字是设计期 `target` 或 `estimated`，不是实测。项目处于**设计规划阶段**：没有产品代码，里程碑状态只表示文档与范围是否就绪。


**当前顺序：** [全局规划](project-plan.md)和[设计校准](design-realignment.md)优先于下列历史版本/里程碑排期。批准的消息族范围保留，不推导全标准已完成、当前百分比或保证交付日期；双端验收包含真实 Web/后台工作流。

## 当前焦点

设计评审定稿 → 启动 M0 骨架。两条主线：先定稿，再按 M0–M17 推进。

1. **设计评审定稿（进行中，设计中）。** 交付文档集：本文件、[target-app-parity.md](target-app-parity.md)、[gaps.md](gaps.md)、[architecture.md](architecture.md)、[control-protocol.md](control-protocol.md)、[cli.md](cli.md)、[mcp.md](mcp.md)、[ui-parity.md](ui-parity.md)、[file-format-parity.md](file-format-parity.md)、[hardware-parity.md](hardware-parity.md)、[localization-parity.md](localization-parity.md)、[releasing.md](releasing.md)、[contributors.md](contributors.md)、[parity-checklist.md](parity-checklist.md)、[ccsds-parity.md](ccsds-parity.md)、[ccsds-standards.md](ccsds-standards.md)、[standards-library.md](standards-library.md)、[ai.md](ai.md)、[mathlib.md](mathlib.md)、[formal-methods.md](formal-methods.md)、[knowledge-and-skills.md](knowledge-and-skills.md)、[leap-seconds.md](leap-seconds.md)、[versioning-and-changelog.md](versioning-and-changelog.md)、[documentation.md](documentation.md)、[typography-and-style.md](typography-and-style.md)、[suite-integration.md](suite-integration.md)、[ADR-0001](adr/0001-clean-room-and-open-standards.md)…[ADR-0007](adr/0007-mathlib4-lean.md)。定稿判据：口径一致（功能广度 ≈ 17%，即 ≈ 90/540，其中 STK 同功能项 60/540 ≈ 11%；就绪度 ≈ 30% 即加权 30.1；主流从业者 ≈ 24%；基础用户 ≈ 40%；V0.1.0 剩余 1,260–1,950 agent-hours）；9 条验收门可执行；M0 范围冻结；链接可解析；无未定义术语。
2. **启动 M0 骨架与垂直切片（未开始，设计中）。** 新建场景 → TLE 卫星 → SGP4 → 3D 轨道线与 2D 星下点 → 控制通道截图；M0 冻结 CommandSpec 注册表与 `.stkcraft` 最小容器。

设计阶段只写文档、不写代码、不构建、不发布、不做性能实测；与 STK 的对比来自公开文档与黑盒计划，M0 起由 owner 本机按 [hardware-parity.md](hardware-parity.md#测量方法) 做 oracle 并记录。

本轮范围（2026-11-08）：新增**mathlib4 / Lean 4 形式化层**。mathlib4 是 Lean 4 的形式化数学库（Apache-2.0），不是数值库，也不提供 Rust 可调用的稳定运行时；因此采用双层数学：运行时数值实现仍在纯 Rust 的 `stkcraft-mathlib`（可执行、可发布、MIT OR Apache-2.0），形式化层 `stkcraft-formal`（Lean 4 包、pinned mathlib4 commit）写定义与证明，覆盖旋转/四元数复合、坐标变换恒等式、开普勒方程根唯一性（0≤e<1）、大地坐标/椭球恒等式、区间算术、数值方法基本性质等 10–15 个核心恒等式；**不声称证明 SGP4/HPOP 全算法**。FormulaSpec 增加 `lean` 引用（project/module/theorem/mathlibRev）与 `proofStatus`（proved / unproved / not-formalizable）。Lean 构建不进共享 CI，作为发布前 owner-run 门 `cargo xtask lean`；产品二进制不含 Lean 运行时。上一轮的时间政策、英文正式文档、版本/变更记录/字体/格式与 ArtCraft 套件注册继续有效。验收门由 8 条扩为 9 条，V0.1.0 工时上调为 **1,260–1,950**。STK 事实修正继续有效：13.1.0 发布日 2026-03-05、产品家族 STK Pro / STK Premium / STK Enterprise、`.sc` 是场景文件夹、`.vdf` 是 Visual Data File 而 Vector Data File 是 `.vd`、Connect 默认 5001。

优先级顺序：M0 → M1/M2 → M3 → M4/M5 → M6/M7/M8 → M9/M13/M14/M17 → M11/M12 → M15/M16 → M10。M1（含时间政策）与 M2 可并行；M3 依赖时间/坐标接口；M4/M5 在轨道状态接口后并行；M6/M7 消费访问结果；M8 在 M1/M3 稳定后启动；M9 依赖 M1–M3；M13（Rust mathlib）从 M0 起可独立开工；M17（形式化层）依赖 M13 的定义与 FormulaSpec，可与 M14 并行；M14 依赖 M13 与 CommandSpec；M11 独立，M12 依赖 M11+M14；M15/M16 依赖内容与版本信息；M10 收尾并演练 9 条验收门。按 70% 并行估算，1,260–1,950 agent-hours 对应约 **395–610 h 墙钟**（estimated，5–8 个 agent 加集成者）。

## V0.1.0 核心系统里程碑

范围是 C1–C14 加上 mathlib、knowledge/skills、STK 工程导入、时间政策、英文正式文档、版本/字体/格式、套件注册与形式化层。下表为净估计（已扣除共享 crate 复用与并行/设计期降级约 30%）；状态区分实现记录与完整验收；代码或资料存在不代表出口判据已全部满足。

| 里程碑 | 范围 | 状态 | 估计（agent-hours） | 出口判据 |
|---|---|---|---:|---|
| M0 骨架与垂直切片 | workspace 分层 crate；xtask 的 ci/layers/wasm/assets/parity/version/mathlib/skills；CommandSpec；空壳 UI；控制通道/CLI/MCP 骨架；`.stkcraft` 最小读写；垂直切片：场景 → TLE 卫星 → SGP4 → 3D 轨道线与 2D 星下点 → 截图 | 有实现/资料记录；完整验收待核 | 40–60 | `cargo xtask ci` 全绿；四平台启动 < 2 s；垂直切片可截图；parity 目录首次生成 |
| M1 场景、时间（含闰秒政策）与对象模型 | 场景新建/打开/保存；历元、起止、步长、单位制；UTC/TAI/GPS/TT 与闰秒；版本化表 + 冻结标记（CGPM-2026，2027-05-20，37 s）；时间格式；时间控制；对象树与撤销 | 有实现/资料记录；完整验收待核 | 63–87 | 历史闰秒与 2027-05-19/20 边界通过；冻结后无 23:59:60；对象树与属性面板可用 |
| M2 天体、坐标系与星历 | 地球/月球/太阳/八大行星；ICRF/J2000、GCRF、ITRF/Fixed、TOD、MOD、TEME、固连、站心 NED/ENU、本体、自定义链；IAU 2006/2000A、EOP、GMST/GAST；坐标互转；VSOP87/ELP2000 解析星历 | 有实现/资料记录；完整验收待核 | 75–110 | 与 IERS/IAU 公开测试值比对通过；坐标链可组合并记录精度 |
| M3 传播 | TwoBody、J2、J4、SGP4/SDP4、数值 HPOP（点质量 + J2–J4/8×8 重力场、阻力、光压、日月三体；RK4/RKF45/DP）；星下点；SGP4 参考测试集与数值回归 | 有实现/资料记录；完整验收待核 | 80–125 | SGP4 与 Vallado 测试集一致；TwoBody/J2 误差在项目精度口径内；1,000 颗 × 7 天 × 60 s < 10 s |
| M4 设施、目标与传感器 | Facility（大地坐标、椭球/地形高度）、Target、AreaTarget（基础）；Sensor（圆锥/矩形视场、视轴固定/跟踪、地面/星载）；视场几何与覆盖轮廓；克隆与校验 | 有实现/资料记录；完整验收待核 | 40–65 | 设施/目标/传感器可创建并保存；视场几何与独立计算一致 |
| M5 访问 | 自适应采样 + 事件细化；约束：仰角、方位角、距离、距离变化率、视线、太阳高度角、光照/地影、时间窗；区间对象与报告表；访问图表；2D/3D 链路 | 有实现/资料记录；完整验收待核 | 55–90 | 区间边界与 0.1 s 暴力采样一致；容差写入场景；报告/图表可导出 |
| M6 3D/2D 可视化 | wgpu 地球、程序化/公有领域纹理、星空；轨道线、星下点、图标（代码绘制）、视场、访问连线、昼夜；相机；2D 地图；时间条与拾取 | 有实现/资料记录；完整验收待核 | 75–110 | 100 条轨道 ≥ 60 fps、1,000 条 ≥ 30 fps（target）；拾取与相机测试通过 |
| M7 报告与图表 | 对象/轨道/访问报告（TXT/CSV）；模板与列选择；时间序列图表（SVG/PNG）；UI/CLI/MCP 共用命令；预置报告集；标注 provenance、公式出处、证明状态与时间政策版本 | 有实现/资料记录；完整验收待核 | 30–47 | 报告数值与访问/传播结果一致；导出可重新导入；引用可追溯 |
| M8 CCSDS NDM 全面、NAIF/SPICE 内核与一致性测试 | NDM 全族读写（OPM/OMM/OEM、ADM、TDM、NDM/XML、时间码），CDM/RDM/PRM 只读；一致性套件与负向用例；SPK 2/3/9/13、BPC/文本 PCK、FK、LSK、CK、meta-kernel 读取；内核清单、SHA-256 与署名 | 有实现/资料记录；完整验收待核 | 155–235 | NDM 全族往返一致、时间码正确；内核加载/查询正确；损坏/超限干净报错；套件通过 |
| M9 STK 工程格式与 `.stkcraft` 加固 | `.sc` 场景文件夹只读导入：目录嗅探、对象树/时间/属性、可推导轨道；保真分级与未知项逐项报告；不写回、不崩溃；`.stkcraft` schema 迁移、原子写、敌对输入上限；XFDU 记为 V0.2 候选 | 有实现/资料记录；完整验收待核 | 45–70 | `.sc` 导入产出逐项保真报告；`.stkcraft` 往返一致；损坏/敌对输入干净报错；确认不写回 |
| M10 自动化、UI 壳、i18n 与发布 | 控制通道（token）、CLI、MCP、无头计算；UI 壳收尾；i18n 与 zh-Hans 首批；四平台打包、Web 查看、签名/公证；发布脚本与文档 | 有实现/资料记录；完整验收待核 | 85–135 | 9 条验收门全过；三平台安装包可安装/卸载；CI 走共享工作流 |
| M11 用户资料库 | 本地只读库；PDF 文本抽取（扫描件无文本层报告）、文本/Markdown、XML/XSD、KVN、JSON Schema；SHA-256/元数据/来源/许可/版本；`redb` + 倒排索引；资料库面板；默认不外发 | 有实现/资料记录；完整验收待核 | 100–155 | 哈希/版本/许可正确；索引可重建；只读不改用户文件；不可再分发标记生效；检索 p95 达标 |
| M12 AI/DeepSeek | `ai` crate；DeepSeek（OpenAI 兼容 HTTP，流式可选）；基于资料库、场景摘要、公式、证明状态、skills、时间政策与套件 apps 的 RAG；回答附文档号/版本/哈希/页码与公式 id；命令建议需确认、不自动执行；默认关闭、显式同意、key 0600、日志不含 key | 有实现/资料记录；完整验收待核 | 110–173 | 可问答并附引用；无 key/离线明确降级；AI 不自动执行；key/日志安全测试通过；mock 覆盖 |
| M13 mathlib（`stkcraft-mathlib`） | 纯 Rust 公共库；FormulaSpec（id、符号/LaTeX、出处、假设与范围、单位、实现路径、测试、used_by、`lean` 引用、`proofStatus`）；覆盖数值/时间/坐标/轨道/访问/传感器/覆盖/统计；`cargo xtask mathlib` 校验并生成 `docs/mathlib.md`；报告/UI 可审计 | 有实现/资料记录；完整验收待核 | 65–105 | 每个公开公式有 FormulaSpec、出处、测试与 used_by；mathlib 校验 CI 通过；目录无漂移 |
| M14 knowledge + 对象 skills | `knowledge` 包：命令目录、对象 schema、mathlib、时间政策、skills、套件 apps、文档索引；12 个对象 skills 由 CommandSpec/schema 生成校验；MCP 只读；离线可检索 | 有实现/资料记录；完整验收待核 | 70–105 | 12 个 skills 与 CommandSpec/schema 一致；知识包可检索；AI 可引用公式、证明状态、时间政策与 skill；离线可用 |
| M15 英文正式文档 | docs/en/ 镜像正式文档；术语表统一；人工审校与评审人；CI 检查中英两套齐全、无缺页、状态行/修订历史同步；机器翻译不得直接发布 | 有实现/资料记录；完整验收待核 | 82–128 | 英文文档 100% 覆盖且人工审校；CI 文档检查通过；术语一致 |
| M16 版本/变更记录/字体/格式 + 套件注册 | 版本唯一来源与 xtask version；release 分支/draft/RC；release notes 由合并 PR 生成 + parity delta；每个内部迭代维护 CHANGELOG.md；craft-fonts（CRAFT_FONTS_DIR、manifest、OFL、不入库、系统回退）；统一格式；launcher catalog、桌面入口、文件类型注册 | 有实现/资料记录；完整验收待核 | 30–50 | 版本与 release notes 规则可执行；双语 CHANGELOG.md；字体 manifest 校验通过；launcher 注册与只读发现通过 |
| M17 mathlib4 / Lean 4 形式化层 | `stkcraft-formal` 包（Lean 4，pinned mathlib4 commit）；10 至 15 个核心恒等式：旋转/四元数复合、坐标变换、开普勒方程根唯一性（0≤e<1）、大地坐标/椭球、区间算术、数值方法基本性质；FormulaSpec 的 `lean`/`proofStatus`；`cargo xtask lean` 发布前 owner-run 门；证明清单与升级策略 | 有实现/资料记录；完整验收待核 | 60–100 | `lake build` 在 pinned mathlib4 上通过；10 至 15 个恒等式 proved；核心 FormulaSpec 有 `lean` 引用或显式 unproved；产品二进制不含 Lean 运行时；发布检查表记录证明结果 |
| **合计** | | | **1,260–1,950** | 逐行相加：低 1,260，高 1,950 |

上表合计 1,260–1,950（逐行相加：低 1,260，高 1,950）。不含 owner 人工时间：STK 黑盒/oracle、签名密钥、DeepSeek 账号、英文审校、Lean/mathlib4 首次构建都不计时。里程碑重叠（M8 星历与 M2、M12 检索与 M14、M15 文档与各内容、M17 定义与 M13）按主归属只计一次。

### M0 骨架与垂直切片

M0 纵向切一刀：UI、传播、文件格式各做垂直切片所需最小实现，证明分层与命令模型能跑通。范围：工作区与分层 crate；xtask 的 ci/layers/wasm/assets/parity/version 与 mathlib/skills 占位；CommandSpec；空壳 UI；控制通道/CLI/MCP 骨架；`.stkcraft` 最小容器；垂直切片 = 场景 → TLE 卫星 → SGP4 → 3D 轨道线 + 2D 星下点 → 控制通道截图。M0 冻结命令 id 与容器 schema v1。

### 并行计划与依赖

- 第 1 波：M0 与 M1/M2 接口；M0 后 M1、M2 并行；M13 独立开工。
- 第 2 波：M3 与 M4 并行；M5 等 M3/M4；M9 等 M3。
- 第 3 波：M6/M7 并行；M8 在 M1/M3 稳定后启动；M17 依赖 M13 定义，可与 M14 并行。
- 第 4 波：M11 独立，M12 依赖 M11+M14；M15/M16 依赖内容与版本信息；M10 收尾并演练 9 门。

关键风险：M1 的闰秒政策必须表驱动、测试到 2027 边界；M2 的岁差章动/EOP 是精度地基；M8 的 NDM 全族与内核覆盖是最大范围风险；M9 的 `.sc` 无公开 schema，只能黑盒观察；M13 的出处与测试决定 mathlib 可信度；M17 的形式化成本高、只做核心恒等式，证明不了 SGP4/HPOP 全算法；M14 生成/校验不严会 drift；M11 的 PDF 与敌对输入是安全风险；M12 的隐私与网络；M15 的英文审校是人力瓶颈；M16 的字体/套件注册涉及外部规则；3D 驱动与 WASM 内存是平台风险。

## V0.1.0 核心系统验收门

V0.1.0 只看 9 条端到端工作流在 Windows、macOS、Linux 三平台全部通过（FreeBSD 与 Web 不计入）；标准不得放宽：

| 编号 | 工作流 | 通过标准 |
|---|---|---|
| 1 | 场景 → 卫星 → 传播 → 显示 | 新建场景，创建卫星（根数/TLE），TwoBody/J2/SGP4 传播 7 天，3D/2D 显示轨道与星下点，时间动画正确 |
| 2 | 设施/传感器 → 访问 → 报告/图表 | 创建地面设施与传感器，定义仰角/视线约束，计算访问区间，生成报告与图表，2D/3D 显示链路 |
| 3 | 保存 → 重开 → 导出 | 保存 `.stkcraft`，重开一致（对象、时间、访问结果、视图）；导出 OEM/CSV；数值不变 |
| 4 | Agent/CLI/MCP 无头全流程 | 无头 CLI 与 MCP 完成工作流 1–3；控制通道可截图、检查场景；同一命令在 UI/CLI/MCP/控制通道行为一致 |
| 5 | CCSDS/NAIF 互操作 | NDM 全族读写往返一致、时间码正确；SPK/PCK/FK/LSK/CK/meta 加载与查询正确；损坏/超限输入干净报错 |
| 6 | 资料库 + DeepSeek | 导入用户标准资料 → 索引/哈希/版本正确 → AI 回答引用文档号与哈希；无 key/离线明确降级；AI 不自动执行命令 |
| 7 | 工程格式 + 公式 + 知识/技能 | STK `.sc` 导入给出逐项保真报告；`.stkcraft` 往返一致；mathlib 每个公式有出处/测试/使用点；每个对象 skill 与 CommandSpec 一致，AI 可回答并引用 |
| 8 | 时间政策、双语文档、版本/字体/套件 | 闰秒政策自动生效（2027-05-20 前后测试、无 23:59:60）；英文正式文档完整且人工审校；release notes 由合并 PR 生成并附 parity delta（每个内部迭代维护 CHANGELOG.md）；字体取自 craft-fonts（无字体入库）、格式检查通过；launcher catalog/桌面入口/文件类型注册通过 |
| 9 | 形式化层 | `stkcraft-formal` 在 pinned mathlib4 上 `lake build` 通过；10–15 个核心恒等式 proved；每条核心 FormulaSpec 有 `lean` 引用或显式 `unproved`；产品二进制不含 Lean 运行时；发布检查表记录证明构建结果 |

整体通过标准：9/9 在三平台通过；无 panic/崩溃；SGP4 与参考实现一致；启动 < 2 s；1,000 颗 × 7 天 × 60 s SGP4 传播 < 10 s（8 核）；NDM 往返、内核查询、资料库索引、AI 降级、mathlib 校验与 skills 一致性、闰秒边界、英文文档与套件注册、形式化证明均通过。

证据要求：每条工作流保留命令输出、截图（含版本与 commit）、CI 链接与日期；"看起来正常"不是证据。功能广度仍 ≈ 17%（≈ 90/540，STK 同功能项 60/540 ≈ 11%），就绪度 ≈ 30%（30.1），主流从业者 ≈ 24%，基础用户 ≈ 40%。发布说明必须写清这些数字与缺口。

验收执行：owner 或集成者在干净虚拟机上按顺序执行并录制；失败即阻断发布。跨平台差异单独记录；"通过"指同一版本、commit、场景语料、资料库样本、mathlib 版本、证明清单与文档版本。

## 不在 V0.1.0

以下能力不在 V0.1.0 范围内，不实现、不在验收门中、不占用 1,260–1,950 工时；按版本阶梯安排。

| 能力 | 计划版本 | 备注 |
|---|---|---|
| Astrogator（机动序列、目标求解、优化） | V0.3.0 | Astrogator-lite 先做最小可用集 |
| Coverage（网格覆盖、FOM） | V0.2.0 | 与计算对象（Analysis Workbench）同版；含形式化扩展 |
| XFDU 导出/归档封装 | V0.2.0 评估 | CCSDS 661.0-B-1 是数据单元封装，不是工程模型；不替代 `.stkcraft` |
| ArtCraft 套件跨应用调用（Launch args、互调、共享扩展 store） | V0.2.0 | V0.1.0 只做 catalog/桌面入口/文件类型只读注册 |
| RF/通信与 Radar | V0.4.0 | 含链路几何与干扰 |
| EOIR、Missile、AdvCAT、OD | V0.5.0 | CDM 完整读写同版 |
| CDM/RDM/PRM 写入与深化 | V0.5.0 / V0.6.0 | V0.1.0 只读；CDM 在 V0.5，RDM/PRM 在 V0.6 |
| STK `.sc` 完整导入/导出与写回 | V0.6.0 | V0.1.0 只读、保真分级、不写回；V0.6 才谈深化 |
| STK Connect、PySTK 兼容、Engine/COM | V0.6.0 | 只做公开命令子集；PySTK 兼容另行评估 |
| Chains、Scheduler、Data Federate | V0.5.0 之后 | 依赖访问与资源模型 |
| 插件 SDK、Python API | V1.0.0 前评估 | 净室与许可边界优先 |
| DSK 与高精度星历产品 | V1.0.0 前评估 | SPK/BPC/PCK/FK/LSK/CK 在 V0.1.0 |
| 地形/影像库、3D 模型导入 | V1.0.0 前评估 | 资产许可与体积约束 |
| 其他语言的正式文档与全量本地化 | V0.3.0 起逐版 | V0.1.0 只有中英双文档与 zh-Hans UI 首批 |
| 嵌入 Lean 运行时 / 把 Lean 作为产品依赖 | 不采用 | Lean/mathlib4 只作开发期证明工具，不打包、不链接 |
| SGP4/HPOP 全算法形式化证明 | 不承诺 | V0.1.0 只证明 10–15 个核心恒等式，其余标 unproved |
| 其他大模型 provider（非 DeepSeek） | V0.2.0 后评估 | V0.1.0 只交付 DeepSeek 接入 |

## 测量方法

V0.1.0 的“达标”必须可测量，不能靠观感：

| 手段 | 用途 | 当前状态 |
|---|---|---|
| `cargo xtask parity` | 对照 STK 菜单/命令目录，生成 [parity-checklist.md](parity-checklist.md) 命中统计（广度 ≈ 17%；STK 同功能项 60/540 ≈ 11% 另列） | **M0 前不存在** |
| 数值回归 | SGP4（Vallado）、坐标（IERS/IAU）、TwoBody/J2 与解析解、访问区间与暴力采样；随 `cargo xtask ci` | M0 起建立；当前无代码 |
| 闰秒边界测试 | 历史闰秒、2027-05-19/20、冻结后无 23:59:60；UTC/TAI/GPS/TT；CCSDS 时间码/ADM/TDM/NAIF LSK 一致 | M1 起建立；当前不存在 |
| mathlib 回归 | 每个 FormulaSpec 的公开测试向量/独立推导；`cargo xtask mathlib` 校验出处/测试/used_by | M13 前不存在 |
| 形式化证明检查 | `cargo xtask lean`（owner-run，不进共享 CI）在 pinned mathlib4 上跑 `lake build`；核对 10–15 个 proved、FormulaSpec 的 `lean`/`proofStatus` 与证明清单一致；CI 只查引用/清单一致性 | M17 前不存在 |
| CCSDS 一致性套件 | OPM/OMM/OEM、ADM、TDM、NDM/XML、时间码与 CDM/RDM/PRM 只读：自造样本 + 官方示例等价重写 | M0 起随 CI 建立；当前不存在 |
| 内核读取回归 | SPK 2/3/9/13、BPC/文本 PCK、FK/LSK/CK/meta：加载、插值、边界、错误输入；记录 SHA-256 | M0 起建立；当前不存在 |
| STK 导入保真 | `.sc` 导入：对象树/时间/属性/轨道覆盖与未知项报告；保真分级与不写回检查 | M9 前不存在 |
| skills 校验 | `cargo xtask skills` 由 CommandSpec/schema 生成并比对，12 个 skills 无漂移；MCP 只读 | M14 前不存在 |
| 资料库索引基准 | 1,000 页 PDF 索引时间、索引体积、检索 p95、索引重建与损坏输入 | M11 前不存在 |
| AI 评估 | mock provider 下 RAG 引用正确率、无 key/离线降级、命令建议需确认、key/日志安全；真实请求只在 owner 环境 | M12 前不存在；模型与端点待核实 |
| 英文文档检查 | docs/en 与中文一一对应、状态行/修订历史同步、术语一致；CI 检查缺页与死链（`cargo xtask docs`） | M15 前不存在 |
| changelog 生成检查 | release notes 由合并 PR + `docs/progress.d/` 片段生成，附 parity delta；每个内部迭代维护 CHANGELOG.md；模板字段齐全 | M16 前不存在 |
| 字体与格式检查 | craft-fonts manifest 的 family/style/scripts/licence/SHA-256；无字体回退系统字体；状态行/表格/命名检查 | M16 前不存在 |
| launcher 启动基准 | launcher catalog 加载、Detect、Launch{app,args}、文件类型注册与只读发现 | M16 前不存在 |
| 无头 benchmark | 传播颗/秒、访问对象对/秒、帧率、加载与内存；JSON 记录 commit/硬件/场景 | **M0 前不存在** |
| 截图对照 | `ui.screenshot` / `ui.render` 输出 PNG，与 owner 本机 STK 13.1.0 同场景截图人工对照；STK 截图只存 `plan/stk/screenshots/` | 依赖 M0 截图命令 |
| STK owner-run oracle | owner 在本机用 STK 13.1.0（Connect 自动化）跑同一场景，记录数值/时间/内存差异；不在 CI | 待 owner 安装与许可 |

诚实声明：**这些命令与 harness 在 M0 前都不存在**——没有可运行程序，没有 `cargo xtask parity`/`mathlib`/`skills`/`docs`/`lean`，没有 benchmark harness，也没有可执行的数值回归、闰秒边界、CCSDS 一致性、内核回归、STK 导入保真、资料库索引、AI 评估、英文文档/changelog/字体/launcher 检查与 Lean 证明；等价于 Craft 姊妹项目的 “No cargo xtask parity or bench yet”。M0 后才可运行；此前所有数字（17%、30.1%、1,260–1,950 等）一律是 `target`。结果写入 [target-app-parity.md](target-app-parity.md) 与 [hardware-parity.md](hardware-parity.md) 状态列，原始 JSON 与证明记录归档 corpus 或 `formal/` 清单。

## 版本阶梯

V0.1.0 之后按主题分版本，每版独立交付并保持文件格式迁移。估计是 V0.1.0 **之后**的**增量**：低 480+340+290+520+410+540 = **2,580**，高 680+480+430+760+640+950 = **3,940**；加 V0.1.0 的 1,260–1,950，低 **3,840**、高 **5,890**。版本号遵循 [releasing.md](releasing.md) 与 [versioning-and-changelog.md](versioning-and-changelog.md)。

| 版本 | 主题 | 范围 | 估计（agent-hours） | 依赖与风险 |
|---|---|---|---|---:|
| V0.2.0 | Coverage、Calculation Objects、AI/skills 深化、ArtCraft 套件互联与形式化扩展 | 覆盖网格/区间/FOM；Analysis Workbench 计算对象；AI RAG 质量与 skills 扩展；XFDU 导出评估；launcher Launch{app,args}、跨应用 MCP/控制通道互调、共享 craft-extensions store（token/consent，只允许用户显式启动）；形式化层扩展更多恒等式 | 480–680 | 依赖 M5/M7 与 M11–M17；套件协议与形式化成本是主要风险 |
| V0.3.0 | Astrogator-lite | 机动序列（冲量/有限推力）、目标求解、分段传播与状态机、脚本化计算对象最小集 | 340–480 | 依赖 M3；求解器收敛与机动约束建模 |
| V0.4.0 | RF/Radar | 发射机/接收机/天线、链路预算、链路几何与干扰、雷达方程与检测概率、2D/3D 显示 | 290–430 | 依赖 M4/M5；缺少标准链路参数语料 |
| V0.5.0 | EOIR/Missile/OD/CDM | EOIR 产品与图像；Missile 简化弹道；OD 批处理/序贯；AdvCAT 交会与碰撞；CDM 完整读写 | 520–760 | 依赖 M3/M5；OD 与协方差需要数值基准 |
| V0.6.0 | STK 互操作深化、Connect、PySTK 与 RDM/PRM | `.sc` 导入深化/导出评估；Connect 命令子集；PySTK 兼容评估；RDM/PRM 读写 | 410–640 | 依赖 M8/M9；Connect 语义与版本差异 |
| V1.0.0 | 全对标补齐 | 13 个领域补齐、插件 SDK、地形/影像库、全部语言与正式文档、稳定性与性能达标、长期兼容承诺、DSK 与高精度星历 | 540–950 | 依赖前六个版本；最大不确定性在 OD、Conjunction 与插件生态 |
| **合计（V0.1.0 之后）** | | | **2,580–3,940** | 加 V0.1.0 1,260–1,950 后全量 3,840–5,890 |

"全对标"的诚实定义：13 个领域都有可用实现、公开 STK 功能目录主要项命中率 ≥ 70%、核心工作流与 9 条验收门保持通过；不承诺 100% 逐项复制，也不承诺覆盖第三方插件、行业专用模块与全部数据源。

每版出口：更新 [parity-checklist.md](parity-checklist.md) 命中数；在 [target-app-parity.md](target-app-parity.md) 记录实测或 target；更新本文件 Revision history；通过 `docs/progress.d/` 片段更新 [ROADMAP.md](../ROADMAP.md) 进度日志；英文正式文档与中文同步更新。文件格式迁移在下一个 MINOR 前完成；mathlib 公式、证明清单、skills、时间政策与套件版本随 MINOR 记录。

## Beta 检查表

Beta 沿用 Craft 系列：就绪度 ≈ 75%，主流工作流可用，打开/保存他人文件可靠，剩余问题是已知缺陷与边缘功能。按新阶梯，Beta 目标定在 **V0.6.0**（暂定）。理由：V0.1.0 就绪度仅 ≈ 30%；V0.2 补覆盖/计算对象与套件互联，V0.3 补 Astrogator，V0.4 补 RF/Radar，V0.5 补 EOIR/Missile/OD/CDM；V0.6 才补齐 STK 互操作深化、Connect、PySTK 与 RDM/PRM。V0.4/V0.5 仍缺互操作，达不到"打开/保存他人文件可靠"。

| 检查项 | 状态 | 估计（agent-hours） | 关联 |
|---|---|---:|---|
| 数值基准：SGP4、HPOP、坐标、访问与 STK oracle 对齐 | 未开始 | 40–70 | hardware-parity、target-app-parity |
| CCSDS 全族与内核：读写/查询回归、负向用例、版本迁移 | 未开始 | 40–65 | ccsds-parity、gaps |
| `.sc` 导入保真：常见对象、未知项报告、损坏输入、不写回 | 未开始 | 30–50 | file-format-parity、ADR-0004 |
| mathlib 与 skills：出处/测试/used_by、12 个 skills 无漂移 | 未开始 | 20–35 | mathlib、knowledge-and-skills |
| 形式化层：pinned mathlib4 构建、10–15 个恒等式、FormulaSpec 证明字段一致 | 未开始 | 15–25 | formal-methods、ADR-0007 |
| 时间政策：闰秒边界、CCSDS/NAIF 时间标签、无 23:59:60 | 未开始 | 15–25 | leap-seconds、ADR-0006 |
| 英文正式文档：全量镜像、术语一致、人工审校、CI 齐全 | 未开始 | 30–50 | documentation |
| 字体/格式/版本：craft-fonts manifest、无字体回退、release notes 规则 | 未开始 | 15–25 | typography-and-style、versioning-and-changelog |
| 套件注册：launcher catalog、桌面入口、文件类型、只读发现 | 未开始 | 15–25 | suite-integration |
| 访问引擎：多约束组合、事件细化收敛、性能 | 未开始 | 40–70 | gaps、hardware-parity |
| 3D 渲染：1,000 轨道 60 fps、拾取、无头渲染 | 未开始 | 30–50 | hardware-parity |
| 资料库与 AI：索引重建、损坏 PDF、无 key/离线降级、key 安全 | 未开始 | 25–40 | standards-library、ai、releasing |
| 文件鲁棒性：损坏 ZIP/超大文件/恶意输入 fuzz 与回归 | 未开始 | 25–40 | file-format-parity |
| 四平台安装包与 Web 查看；FreeBSD pkg；升级/卸载 | 未开始 | 25–45 | releasing |
| 本地化：zh-Hans 覆盖核心 UI 路径，缺键回退英文 | 未开始 | 20–35 | localization-parity |
| 稳定性：无 panic、CI fuzz、长时间 soak | 未开始 | 25–40 | gaps |
| 性能基准：各项达到 target 或记录差距 | 未开始 | 30–50 | hardware-parity |
| 报告/图表：自定义报告与图表导出稳定、可重复 | 未开始 | 20–35 | gaps |
| **合计** | | **500–835** | 约 70% 可并行，墙钟约 150–240 h |

进入 Beta 还需承诺清单：V1.0.0 范围、文件格式兼容策略、支持平台、安全响应时限、资料库/AI 数据处理说明、mathlib 公共库版本、时间政策版本、英文文档维护方式、形式化证明维护策略；写入 [README.md](../README.md) 与 [SECURITY.md](../SECURITY.md)。Beta 检查表不是发布门；它是 V0.6.0 发布门的一部分。

## 与 ROADMAP.md 的关系

- [ROADMAP.md](../ROADMAP.md) 是一页摘要：状态行、一句话目标、Headline 数字（≈17%、≈30%、≈24%、≈40%、1,260–1,950、3,840–5,890）、十维度与十三领域表、V0.1.0 里程碑一句话清单、Upcoming、进度日志、Revision history。
- 本文件是详情：里程碑范围与出口判据、9 条验收门、版本阶梯、Beta 检查表、并行计划与依赖。冲突时数字以 [target-app-parity.md](target-app-parity.md) 为准，范围以 V0.1.0 核心系统与新增能力定义为准。
- ROADMAP 的 `## 进度日志` 只由 `docs/progress.d/` 片段合并（RFC-0017）；本文件 `## Revision history` 只在范围/状态/估计变化时追加。
- 工时口径：ROADMAP 与本文均采用净估计，逐行合计 1,260–1,950；原始子系统估计见 [target-app-parity.md](target-app-parity.md#剩余工时与校准)。
- 更新责任：本文件由 planner 维护；状态由集成者合并后批量更新。每季度或 MINOR 后复核：偏差 > 30% 时改估计并写原因。

## Revision history
| 日期 | 变更 | 摘要 |
|---|---|---|
| 2026-11-09 | major | 按全库研究校准有效合同，区分目标/代码快照/双端后台/科学验收；偏移证据见 design-realignment |
| 2026-11-09 | minor | 统一用户版本/CHANGELOG 规则与基础优先的当前状态边界；保留原设计记录 |
| 2026-11-08 | minor | 第六轮设计更新：新增 M17 mathlib4/Lean 4 形式化层（60–100），M0–M17 合计 1,260–1,950；验收门扩为 9 条（第 9 条形式化层）；V0.1.0 后 2,580–3,940、全量 3,840–5,890；测量方法补形式化证明检查；README/文档清单加 formal-methods.md、ADR-0007 |
| 2026-11-08 | minor | 第五轮设计更新：加入时间政策、英文正式文档、版本/变更记录/字体/格式、ArtCraft 套件注册；M0–M17（1,260–1,950）；9 条验收门；V0.2 480–680；阶梯 2,580–3,940 |
| 2026-11-08 | minor | 第四轮设计更新：加入 mathlib、knowledge/skills、STK `.sc` 只读导入；M0–M14（1,080–1,660）；7 条验收门；V0.2 420–580 |
| 2026-11-08 | minor | 第三轮设计更新：加入 C11–C14（CCSDS 全族、SPICE 内核、资料库、DeepSeek）；M0–M11（900–1,380）；6 条验收门 |
| 2026-11-08 | major | 评审修订：STK 基线改为 13.1.0（2026 R1）；V0.2 改为 Coverage 与计算对象；新增测量方法节 |
| 2026-11-08 | major | 初版：设计阶段状态、M0–M9、V0.1.0 验收门、版本阶梯、Beta 检查表 |
