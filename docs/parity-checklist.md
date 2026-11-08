# Parity checklist: Ansys STK 13.1.0 菜单/命令目录

> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** major · **Target:** Ansys STK 13.1.0（2026 R1 基线）

本文件是[功能广度](target-app-parity.md#headline)的**目录口径**：STK 有哪些用户可见命令、STKCraft 用哪个命令 id 对应它、V0.1.0 要交付哪 90 条。**本轮的闰秒政策、英文文档、字体/格式与套件注册不新增命令，索引保持 90**（见[本轮为什么不增加命令](#本轮为什么不增加命令保持-90)）。结构与 cadcraft、gridcraft 的同名检查表同构：一个 STK 叶子项在命令注册表里有**同功能**命令才算命中；广度不等于深度，深度与就绪度在 [target-app-parity.md](target-app-parity.md)。

**当前状态：0 / ≈540 命中（0%）。** 仓库处于设计规划书阶段，没有命令注册表，也没有 `cargo xtask parity`；本文件是**手写**的设计期索引，不是生成物。V0.1.0 交付后达到 **≈90 / ≈540 ≈ 17%**（其中 60 条 STK 同功能项、30 条扩展项）。

三点必须先说清楚：

- **540 是估算，待实测。** 它是按公开帮助、公开 release notes 与公开教程推断的目录规模；M0 后用手工黑盒枚举的实测目录替换，并同时更新本文件配额表、Headline 的 17%、[ROADMAP.md](../ROADMAP.md) 与 [target-app-parity.md](target-app-parity.md#headline)。实测前，任何以 540 为分母的数字都继承这个不确定性。
- **90 条是"要交付"，不是"已交付"。** 下表每一条的状态都是 `live 目标`，括号里是里程碑；没有任何一条当前可用。
- **90 条里有 30 条不是 STK 能力。** C11–C17（CCSDS 全族、SPICE 内核、资料库、DeepSeek、mathlib、knowledge/skills、STK 工程导入）里，除 CCSDS/SPICE/STK 导入在 STK 有对应能力外，其余都是 STK 目录里没有的扩展项。按项目口径计入分子、分母仍取 540，对外报 ≈17%；只算 STK 同功能项则是 60/540 ≈11%。引用时必须说明用的是哪一种，见[扩展项](#扩展项stk-无对应)。

## 这份文档是什么

三个用途：

1. **广度的分母与分子。** 分母是 STK 目录（≈540 项），分子是 STKCraft 有同功能 CommandSpec 的项数（V0.1.0 目标 ≈90：60 条 STK 项 + 30 条扩展项）。这是 Headline 里"功能广度 ≈17%"的唯一来源。
2. **实现索引。** 90 条命令按菜单分组，给出点分 id 与里程碑，是 V0.1.0 的"命令清单"，也是 M0–M17 里程碑里"命令注册表"一节的检查表。
3. **缺口清单的上游。** 未命中的 ≈450 项按类别归入[已知的目录缺口](#已知的目录缺口)，再转入 [gaps.md](gaps.md) 的 F 类（功能）条目。

它**不是**：深度评估（一个菜单项"存在"不代表它的参数、可选项、输出深度与 STK 相当）；不是对 STK 菜单的转录（只记录名称与路径，不复制帮助文本、图标、截图）；不是"540 项都会做"的承诺（V0.1.0 明确只做核心系统，见 [roadmap.md](roadmap.md)）。

与 cadcraft、gridcraft 同构的具体含义：同样一张按菜单分组的命中表、同样 full / partial / miss 三档、同样"PR 不改生成文件、maintainer 批量更新"的流程、同一个生成命令 `cargo xtask parity`。差异只有一处，但很重要——那两个仓库的检查表是 `cargo xtask parity` 从命令目录（`catalog.rs`）生成的**实测**文件，而 STKCraft 还没有代码：本文件是**手写**的设计期索引。因此这些表格行不能被读成"已验证的目录"，只能被读成"要按它去验证的清单"；M0 之后的第一次生成会替换整张表，包括行序、分组与百分比。

## 目录定义

目录（catalog）由四类条目组成。分类的意义是：STK 的大量能力不在主菜单里，只在属性对话框里；只数主菜单会低估 STK，也会让我们的命令 id 无处映射。

### 主菜单（menu leaf）

- **定义**：菜单栏展开后最末级可点击项。只有子菜单的父项不计（它本身不可点击）；分隔线、灰色禁用的空项、纯帮助链接不计。
- **记录**：完整路径，用 `>` 分隔，例如 `File > Save As...`、`Tools > Report & Graph Manager...`。路径按 STK 13.1.0 的实际层级记录，不按我们的命令 id 反推。
- **去重**：同一功能在多个菜单出现时，保留最短主路径，其余位置只记别名（不增加分母）。

### 工具栏（toolbar button）

- **定义**：主工具栏、窗口工具栏（3D/2D 窗口内）与时间控制条上的按钮。纯显示开关（如状态栏、工具栏可见性）计入；与主菜单重复的按钮去重，保留主菜单路径并在备注里写"亦有工具栏按钮"。
- **为什么单列**：时间动画（播放/暂停/步进/跳转/循环）在 STK 里主要在底部时间条上，而不是菜单项；只数菜单会漏掉整个时间控制面。

### 上下文菜单（context menu）

- **定义**：对象树、3D 窗口、2D 窗口、时间条上的右键菜单项。按宿主（host）分组记录：`对象树 > Rename` 与 `3D 窗口 > Properties` 属于不同宿主。
- **去重**：同一功能在不同宿主出现只计一次（取对象树宿主，因为它是 STK 工作流的中心）。

### 对象属性对话框（object property dialog）

- **定义**：按对象类型记录的**页签 + 字段组**，不记录每个输入框、每个下拉值。例：`Satellite > Orbit > TLE`、`Satellite > Propagator`、`Sensor > Basic > FOV`、`Scenario > Properties > Time`。
- **为什么算进目录**：STK 的对象建模大部分发生在属性面板里；TLE 导入、传播器选择、视场形状这些"命令级"动作没有独立菜单项。不把属性对话框算进目录，会同时低估 STK 的能力、也无法给 STKCraft 的 `orbit.tle`、`sensor.fov` 这类命令一个对标入口。
- **边界**：只记页签名与字段组名，不记默认值、单位、取值范围——那些属于深度（见 [ui-parity.md](ui-parity.md) 与 [gaps.md](gaps.md)），不进入广度计数。

## STK 13.1.0 目录来源

### 当前口径：公开资料（估算，待实测）

- **版本基线**：Ansys STK 13.1.0（2026 R1 基线），**2026-03-05** 发布，桌面版仅 Windows x64（Linux 只有 STK Engine）。公开 Help 页脚写明 `v 2026 R1（STK 13.1.0）`；其前序版本为 STK 13.0（2025-08-08）与 13.0.1（2025-11-14）。**待核实**：各 SKU 的模块归属与许可差异（以目标版本许可文件与帮助的 Product 页为准）。
- **来源**：Ansys 公开 Help（帮助系统的目录与页面标题）、公开 release notes（13.0 / 13.0.1 / 13.1.0 分节）、公开教程与公开技术博客。只取事实（菜单名、模块名、对象名、版本号、文件扩展名），不取措辞、图标、截图与帮助正文。
- **局限**：公开教程多基于更早版本（STK 10/11 时代），菜单名与层级可能已经变化；公开帮助的目录页只覆盖被文档化的部分。因此本文件里的**每一条 STK 侧名称都标"估算路径"**，没有一条标"已核实"。
- **接口语义来源**：STK DevKit（`help.agi.com/stkdevkit`）的公开文档（Object Model、Connect、PySTK、STK Engine、STK X）用于校准对象路径、命令分组与返回值形态；它是**文档不是代码**，只读语义，不抄文本与示例。DevKit 不含用户可见菜单项，**不进入 540 的分母**。
- **已知的公开事实冲突**：较早的公开教程描述主菜单为 File、Edit、Insert、View、Scenario、Window、RT3、Utilities、Help、Analysis；本项目统一口径与较新资料用 File、Edit、View、Insert、Scenario、Tools、Utilities、Help。**13.1.0 实际是哪一组，待黑盒实测**；本文件的索引表按项目统一口径分组，分组本身不作为 STK 事实。

### 公开 Help 已确认的结构性事实（可引用）

以下事实来自 STK 13.1.0 公开 Help，是目录规模与分类的旁证，可以直接引用；它们**不是**菜单项清单，不能替代黑盒枚举。

- **对象层级**：Satellite、Aircraft、GroundVehicle、Ship、LaunchVehicle、Missile 是独立平台，可带子对象 Antenna、Sensor、Receiver、Transmitter、Radar、Attitude Coverage；Facility、Target、AreaTarget、LineTarget、Place、Planet、Star 是独立对象；Constellation、Chain、CoverageDefinition、FigureOfMerit 是组织/分析对象。这解释了 Insert 的 55 项配额里平台与子对象占大头。
- **时间系统与动画**：时间系统枚举含 UTC、TAI、GPS、TT、TDB；动画模式含 Real Time、Time Step、X Real-Time。时间类条目既在 Scenario 属性里，也在 Time 工具与底部 Timeline View 上，同一功能多入口很常见（按去重规则只计一次）。
- **约束分类**：Basic（AzEl Mask、Elevation Angle 等）、Central Body（日月行星相关、Boresight 日月排除角）、Temporal（Intervals、Local/GMT 时间窗）、Geometry（Altitude、Azimuth、Elevation、Range、Range Rate、Line of Sight、Terrain Mask、3D Tiles Mask、Solar/Lunar）。V0.1.0 只覆盖 Geometry 与 Temporal 的子集，其余进缺口表。
- **FOM 类型**：Access Constraint、Access Duration、Access Separation、Age of Data、Coverage Time、Dilution of Precision、N Asset Coverage、Navigation Accuracy、Number of Accesses、Number of Gaps、Response Time、Revisit Time、Scalar Calculation、Simple Coverage、System Response Time、Time Average Gap。全部属于 V0.2.0 的 Coverage，不进 V0.1.0 命中。
- **导入格式与场景保存**：星历 `.e`、姿态 `.a`、矢量数据 `.vd`（**Vector Data File**，不是"VDF"）、`.int` 时间区间；场景保存为**目录**（主文件 `.sc` + 每对象文件，卫星为 `.sa`），不是单文件；`.vdf` 是 **Visual Data File**（把场景/数据/模型打包给 STK Viewer 或 STK 打开，可加密）。影像 bmp/clds/ecw/img/jp2/jpg/lbl/ntf/pgm/png/ppm/sid/tga/tif；地形与 3D Tiles、glTF；COLLADA 已在 13.0 移除。File/Insert 下的导入入口数量因此可观。
- **UI 结构**：Object Browser（对象树，含图形开关/颜色、剪切复制粘贴、查找）、Timeline View（全局时间条 + 全局时间尺 + 时间分量）、3D/2D Graphics、Access 工具、Report & Graph Manager、Analysis Workbench/VGT。
- **Connect 与渲染**：Connect 默认 TCP 端口 **5001**；13.0.1 起安装不再默认开启 socket 监听（须在 Edit/Preferences/Connect 勾选 Allow Connect）；13.1 增加 TLS/认证选项（证书文件与认证模式等）。13.0 起渲染要求 OpenGL 4.5，不满足可退到软件渲染。

### M0 之后：黑盒枚举（实测）

1. 在空场景中逐层展开主菜单，记录叶子项名称与完整路径；再在标准合成场景（一颗卫星 + 一个地面站 + 一个传感器）中重复，记录只有插入对象后才可用的项。
2. 对对象树、3D 窗口、2D 窗口分别右键，记录上下文菜单项；对时间条记录动画按钮。
3. 选中每类对象，记录属性面板的页签与字段组（只记名称）。
4. 输出只含名称与路径的目录清单，头部记录：STK 版本（About 对话框）、观察日期、Windows 版本、机器标识（本地）。清单由 owner 维护，评审后入库。
5. 与命令注册表比对，生成命中/未命中表（`cargo xtask parity`）。

枚举过程遵守[净室边界](target-app-parity.md#净室与黑盒方法)：不读安装目录内文件内容、不反汇编、不复制截图与文本；截图只存 `plan/stk/screenshots/`，永不入库。

### 抽样配额（估算，用于排优先级）

下表把 ≈540 分配到大类，**是抽样配额而不是事实**：它决定 M0 黑盒枚举先数哪一类、每类至少抽多少条。合计 540 与 Headline 一致。

| 菜单 / 类别 | 估算项数（抽样配额） | 说明 |
|---|---:|---|
| File | 40 | 场景生命周期、导入导出、打印、矢量数据（`.vd`）与 VDF（`.vdf`）设置 |
| Edit | 18 | 剪贴板、撤销、查找、偏好设置 |
| View | 90 | 窗口管理、3D/2D 显示选项、光照/星空/地形/影像开关，条目最多 |
| Insert | 55 | 对象插入（平台、目标、天体、组织、子对象） |
| Scenario | 35 | 场景属性、时间、单位、动画、图形属性 |
| Tools | 150 | Access、Report & Graph Manager、Analysis Workbench、动画、各模块工具入口，条目最多 |
| Utilities | 60 | 消息、数据提供者、组件、单位换算类工具（13.1.0 是否保留该菜单待实测） |
| Help | 12 | 帮助、关于、版本、反馈 |
| 主菜单小计 | **460** | |
| 上下文菜单 | 40 | 对象树、3D/2D 窗口、时间条 |
| 对象属性对话框 | 40 | 按对象类型的页签与字段组 |
| **合计** | **540** | 与 Headline 的 ≈540 一致；实测后替换 |

## 统计口径

### 命中的定义

**命中 = 存在同功能的 CommandSpec，不是同名。** 判定需要三条证据同时成立：

1. **对象与动作可比**：STK 项操作的对象类型与动作（创建/编辑/计算/导出）在 STKCraft 有对应命令；
2. **结果可比**：命令的输出（场景变化、报告、图形、文件）与 STK 项的可见结果属于同一类；
3. **入口可达**：该命令至少能从菜单、命令行、控制通道或 MCP 之一触发；只有引擎内部函数、没有 CommandSpec 的不算。

三档结果：

| 档位 | 含义 | 是否计入分子 |
|---|---|---|
| full hit | 三条证据全部成立，V0.1.0 交付后可用 | 是 |
| partial hit | 命令存在但只覆盖 STK 项的一部分（例如 Access 只有仰角约束，没有 RF 约束） | 否（避免虚高） |
| miss | 没有同功能命令 | 否 |

V0.1.0 的 60 条 STK 项全部按 full hit 设计；30 条扩展项按下面的单独口径处理；partial hit 与 miss 一起进[已知的目录缺口](#已知的目录缺口)。

### 扩展项（STK 无对应）

C11–C17 的 30 条命令（CCSDS 导入/导出、内核加载/检查、资料库导入/索引/检索、AI 问答/建议、mathlib 公式浏览/校验（见 [mathlib.md](mathlib.md)）、knowledge/skills 检索与校验（见 [knowledge-and-skills.md](knowledge-and-skills.md)）、STK 工程导入与保真报告（见 [file-format-parity.md](file-format-parity.md)））大多在 STK 目录里没有对应菜单项——STK 用 Connect/COM 与帮助文档覆盖同类工作，而不是菜单。它们计入分子是**项目口径**：这些是 STKCraft 的用户可见命令面，与 STK 项合并报数便于横向对比；但**分母不扩大到 570**，否则比例会失真。

两种口径都写下来，引用时必须说明用的是哪一种：

- **含扩展项（对外数字）**：90 / 540 ≈17%。
- **仅 STK 同功能项**：60 / 540 ≈11%，这个数字才回答"STK 的菜单我们覆盖了多少"。

命令表里扩展项用 M8/M9/M11/M12/M13/M14 标注（`import.ccsds.*`、`kernel.*`、`standards.*`、`ai.*`、`mathlib.*`、`skills.*`、`knowledge.*`、`import.stkScenario` 等）；M0 后的生成器需要读取 `CommandSpec` 里的同功能对应关系，把扩展项与 STK 项分开统计。

### 本轮为什么不增加命令（保持 90）

本轮新增的交付项都不产生新的用户可见命令，因此索引仍是 90 条、广度仍 ≈17%：

- **闰秒政策**：是时间模块的**数据驱动行为**（版本化表 + 2027-05-20 冻结、TAI−UTC=37 s），用户通过既有的时间/单位界面看到结果，没有新菜单项；它提升数值/时间信任，不改变目录分子。
- **英文正式文档、字体/排版、版本与变更记录**：属于文档与构建/发布要求，不是用户命令；字体来自 craft-fonts（可选输入、OFL），不进本仓库。
- **ArtCraft 套件注册**：是 app 元数据（launcher catalog、桌面入口、文件类型），套件面板是 **UI-only 命令**（`ui.suite`）——按本项目规则，UI-only 命令在获得引擎侧 CommandSpec 前不计入广度分子。
- **形式化证明层**：`stkcraft-formal`（Lean 4 + pinned mathlib4）是开发期证明包，`cargo xtask lean` 是 owner-run 发布门；证明状态 `proofStatus` 由既有的 `mathlib.formula` / `view.formulaBrowser` 只读展示，**没有新增用户命令**，因此不设 `mathlib.proof`，索引保持 90。

若后续给套件面板或时间政策加引擎侧 CommandSpec，再按[命中的定义](#命中的定义)计入，并同步 Headline 与本表。

### 计数规则

- **分母**：目录中的全部叶子项（四类合计 540）。子菜单父项、分隔线、禁用的空项、对话框内部按钮、帮助链接、未装模块的启动项、安装与许可相关项都不计。
- **重复项**：同一功能出现在菜单 + 工具栏 + 右键，只计一次，保留主菜单路径。
- **命令侧**：只有 UI 层入口、没有引擎侧 CommandSpec 的命令（`crates/ui-egui/src/menus.rs` 里的 UI-only 命令）单独标注，**不计入广度分子**，直到它获得引擎侧 CommandSpec。这条与 cadcraft 的口径一致（其 parity 只数引擎命令，UI-only 项单列）。
- **部分命中**：见上表，不进分子；也不做 0.5 加权——半项会让数字不可复算。
- **一条命令对多个 STK 项**：只有当两个 STK 项在 STK 里也是同一动作的不同入口时才允许一抵二（例如菜单项与工具栏按钮），否则视为 partial hit。
- **生成方式**：M0 之前手写（本文件）；M0 之后由 `cargo xtask parity --write` 从注册表生成，CI 用 `--check` 拒绝手改。生成后本文件的"这份文档是什么""目录定义""统计口径"三节仍由人维护，只有命中表与统计表是生成物。

### 误差来源与敏感性

估算目录的误差有三个来源，写下来是为了让 17% 不被过度解读：

- **规模误差**：540 ±15% 直接放大或缩小分母；若实测为 600，90 条命中变成 15%，若实测为 480 则变成 19%。
- **分类误差**：同一功能算"工具栏"还是"主菜单"会影响分类命中率，但不改变总数（去重后一功能一项）。真正改变总数的是"属性对话框算不算目录"——算，分母变大、命中率变低；不算，STK 的能力被系统性低估，我们的 `orbit.tle` 之类命令也就找不到对标入口。
- **覆盖误差**：公开帮助只文档化了一部分菜单；模块未安装时相关菜单可能根本不出现，枚举必须在装有对应模块的环境里做，否则整片菜单域会被漏掉。

结论：M0 实测之前，17% 应读作"约六分之一量级"，不读作精确值。文档保留 ≈ 号与"估算"标注，不给 16.x% 这类假精度；实测后若分母落在 460–620，把本句与 Headline 一起更新。

### 当前计数

| 指标 | 数量 | 说明 |
|---|---:|---|
| 目录叶子项（估算） | ≈540 | 待实测 |
| V0.1.0 初始索引（live 目标） | 90 | 下表；其中 30 条为扩展项 |
| 当前命中 | 0 | 没有命令注册表 |
| V0.1.0 目标命中 | ≈90 | ≈17%（剔除扩展项 ≈11%） |
| 目标未命中 | ≈450 | 见[已知的目录缺口](#已知的目录缺口) |

按类别的目标命中分布（项数为估算配额，命中数为本文件索引的设计值）：

| 菜单 / 类别 | 估算项数 | V0.1.0 命中 | 目标命中率 |
|---|---:|---:|---:|
| File | 40 | 13 | ≈33% |
| Edit | 18 | 6 | ≈33% |
| View | 90 | 12 | ≈13% |
| Insert | 55 | 8 | ≈15% |
| Scenario | 35 | 6 | ≈17% |
| Tools | 150 | 18 | ≈12% |
| Utilities | 60 | 10 | ≈17% |
| Help | 12 | 4 | ≈33% |
| 主菜单小计 | 460 | 77 | ≈17% |
| 上下文菜单 | 40 | 9 | ≈23% |
| 对象属性对话框 | 40 | 4 | ≈10% |
| **合计** | **540** | **90** | **≈17%** |

读法：命中集中在 File/Edit/Insert/Scenario 这类"对象与场景操作"（13 + 6 + 8 + 6 = 33 条），Tools（150 项）命中 18 条——STK 的能力重心在分析工具与模块，不在核心对象编辑；30 条扩展项里有 18 条落在 File/View/Tools/Utilities（CCSDS、内核、资料库、AI、mathlib、knowledge/skills、STK 导入），把命中从"对象操作"推向"数据、助手与系统知识"。V0.1.0 的 17% 是**结构性**的 17%，不是均匀缩小的 17%。

## V0.1.0 初始索引清单

90 条命令，按菜单分组，全部为 `live 目标`：60 条对应 STK 菜单项或属性页（按 full hit 设计），30 条是 STK 无对应或仅有"对应能力"的扩展项（CCSDS/内核/资料库/AI/mathlib/knowledge+skills/STK 工程导入）。命令 id 采用点分命名（[architecture.md](architecture.md) 的命令模型），一经发布不重命名；STK 侧路径是估算，M0 实测后逐条替换路径文本，id 不变。括号里的 M 编号对应 [roadmap.md](roadmap.md) 的里程碑。

| STK 菜单项（估算路径） | STKCraft 命令 id | V0.1.0 状态 |
|---|---|---|
| File > New... | `scenario.new` | live 目标（M1） |
| File > Open... | `scenario.open` | live 目标（M9） |
| File > Open Recent > ... | `scenario.openRecent` | live 目标（M9） |
| File > Save | `scenario.save` | live 目标（M9） |
| File > Save As... | `scenario.saveAs` | live 目标（M9） |
| File > Close | `scenario.close` | live 目标（M1） |
| File > Export > Ephemeris... | `export.ephemeris` | live 目标（M9） |
| File > Import > CCSDS NDM（OPM/OMM/OEM/ADM/TDM/CDM/RDM/PRM） | `import.ccsds.ndm` | live 目标（M8） |
| File > Export > CCSDS NDM（OPM/OMM/OEM/ADM/TDM/NDM-XML） | `export.ccsds.ndm` | live 目标（M8） |
| File > Import > SPICE 内核（SPK/PCK/FK/LSK/CK/meta） | `import.spiceKernel` | live 目标（M8） |
| File > Import > 标准资料（PDF/文本/XML/KVN/JSON） | `standards.import` | live 目标（M11） |
| File > Export > 报告 provenance（文档号/版本/哈希） | `report.provenance` | live 目标（M11） |
| File > Import > STK 场景目录（`.sc`，只读） | `import.stkScenario` | live 目标（M9） |
| Edit > Undo | `edit.undo` | live 目标（M1） |
| Edit > Redo | `edit.redo` | live 目标（M1） |
| Edit > Cut | `edit.cut` | live 目标（M1） |
| Edit > Copy | `edit.copy` | live 目标（M1） |
| Edit > Paste | `edit.paste` | live 目标（M1） |
| Edit > Preferences > ... | `app.preferences` | live 目标（M10） |
| View > 3D Graphics Window | `window.new3d` | live 目标（M6） |
| View > 2D Graphics Window | `window.new2d` | live 目标（M6） |
| View > Duplicate 2D Graphics Window | `window.duplicate2d` | live 目标（M6） |
| View > Toolbars... | `ui.toolbars` | live 目标（M10） |
| View > Status Bar | `ui.statusBar` | live 目标（M10） |
| View > Full Screen | `ui.fullScreen` | live 目标（M10） |
| View > 窗口切换（Window 列表） | `window.activate` | live 目标（M6） |
| View > AI Assistant 面板 | `view.aiAssistant` | live 目标（M12） |
| View > Standards Library 面板 | `view.standardsLibrary` | live 目标（M11） |
| View > Formula Browser 面板（mathlib 出处） | `view.formulaBrowser` | live 目标（M13） |
| View > Knowledge & Skills 面板 | `view.knowledgePanel` | live 目标（M14） |
| View > Object Skill Inspector（对象技能详情） | `view.skillInspector` | live 目标（M14） |
| Insert > New... > Satellite | `object.create.satellite` | live 目标（M3） |
| Insert > New... > Facility | `object.create.facility` | live 目标（M4） |
| Insert > New... > Target | `object.create.target` | live 目标（M4） |
| Insert > New... > Area Target | `object.create.areaTarget` | live 目标（M4） |
| Insert > New... > Planet | `object.create.planet` | live 目标（M2） |
| Insert > New... > Star | `object.create.star` | live 目标（M2） |
| Insert > New... > Sensor（子对象） | `object.create.sensor` | live 目标（M4） |
| Insert > Default（默认对象） | `object.create.default` | live 目标（M4） |
| Scenario > Properties > Basic | `scenario.properties` | live 目标（M1） |
| Scenario > Properties > Time | `scenario.time` | live 目标（M1） |
| Scenario > Properties > Time > 时间系统与格式 | `scenario.timeFormat` | live 目标（M1） |
| Scenario > Properties > Units | `scenario.units` | live 目标（M1） |
| Scenario > Properties > 2D Graphics | `scenario.graphics2d` | live 目标（M6） |
| Scenario > Properties > 3D Graphics | `scenario.graphics3d` | live 目标（M6） |
| Tools > Access... | `access.compute` | live 目标（M5） |
| Tools > Access > Constraints... | `access.constraints` | live 目标（M5） |
| Tools > Access > Report... | `access.report` | live 目标（M5） |
| Tools > Access > Graph... | `access.graph` | live 目标（M7） |
| Tools > Report & Graph Manager... | `report.manager` | live 目标（M7） |
| Tools > CCSDS > 一致性套件（Conformance Suite） | `ccsds.conformance` | live 目标（M8） |
| Tools > CCSDS > 时间码转换/校验 | `ccsds.timecode` | live 目标（M8） |
| Tools > SPICE > 内核信息与校验 | `kernel.inspect` | live 目标（M8） |
| Tools > SPICE > 内核下载/更新（带 SHA-256） | `kernel.download` | live 目标（M8） |
| Tools > Standards Library > 重建索引 | `standards.reindex` | live 目标（M11） |
| Tools > Standards Library > 检索 | `standards.search` | live 目标（M11） |
| Tools > Mathlib > 校验（出处/测试/used_by） | `mathlib.audit` | live 目标（M13） |
| Tools > Knowledge > 检索（命令/schema/公式/skills） | `knowledge.search` | live 目标（M14） |
| Tools > Skills > 生成/校验（xtask skills） | `skills.validate` | live 目标（M14） |
| Tools > Animation... | `time.animate` | live 目标（M1） |
| Animation 工具栏 > Play/Pause | `time.play` | live 目标（M1） |
| Animation 工具栏 > Step Forward | `time.stepForward` | live 目标（M1） |
| Animation 工具栏 > Jump to Time | `time.jump` | live 目标（M1） |
| Utilities > Message Viewer | `ui.messageLog` | live 目标（M10） |
| Utilities > Unit Conversion... | `app.unitConverter` | live 目标（M10） |
| Utilities > Standards Library Manager | `standards.manager` | live 目标（M11） |
| Utilities > Standards Library > 文档详情（哈希/版本/许可） | `standards.documentInfo` | live 目标（M11） |
| Utilities > AI Assistant > 设置（provider/模型/发送范围） | `ai.settings` | live 目标（M12） |
| Utilities > AI Assistant > 提问（资料库 + 场景上下文） | `ai.ask` | live 目标（M12） |
| Utilities > AI Assistant > 建议命令（确认后执行） | `ai.suggestCommand` | live 目标（M12） |
| Utilities > Mathlib > 公式详情（id/出处/LaTeX/used_by） | `mathlib.formula` | live 目标（M13） |
| Utilities > Skills > 技能详情（schema/命令/示例/公式） | `skills.detail` | live 目标（M14） |
| Utilities > STK 工程 > 导入保真报告（逐项） | `import.fidelityReport` | live 目标（M9） |
| Help > Help Topics | `help.topics` | live 目标（M10） |
| Help > About STK | `help.about` | live 目标（M10） |
| Help > Release Notes | `help.whatsNew` | live 目标（M10） |
| Help > AI 隐私与数据边界 | `help.aiPrivacy` | live 目标（M12） |
| 对象树 > Rename | `object.rename` | live 目标（M1） |
| 对象树 > Delete | `object.delete` | live 目标（M1） |
| 对象树 > Clone | `object.clone` | live 目标（M1） |
| 对象树 > Properties... | `object.properties` | live 目标（M1） |
| 对象树 > Report... | `report.object` | live 目标（M7） |
| 对象树 > Access... | `access.compute.selected` | live 目标（M5） |
| 对象树 > Graphics > 2D Graphics Attributes | `object.graphics2d` | live 目标（M6） |
| 对象树 > Graphics > 3D Graphics Attributes | `object.graphics3d` | live 目标（M6） |
| 对象树 > Ask AI（就选中对象提问） | `ai.explainObject` | live 目标（M12） |
| 属性 > Satellite > Orbit > Classical | `orbit.classical` | live 目标（M3） |
| 属性 > Satellite > Orbit > TLE | `orbit.tle` | live 目标（M3） |
| 属性 > Satellite > Propagator | `orbit.propagator` | live 目标（M3） |
| 属性 > Sensor > Basic > FOV | `sensor.fov` | live 目标（M4） |

分组小计：File 13、Edit 6、View 12、Insert 8、Scenario 6、Tools 18、Utilities 10、Help 4、对象右键 9、属性对话框 4，合计 90。与上表"V0.1.0 命中"的按类别分布一致（对象右键 9 + 属性对话框 4 分别对上下文菜单与属性对话框两行）；其中 30 条是扩展项（M8 CCSDS/内核 7 条、M9 工程导入 2 条、M11 资料库 7 条、M12 AI 6 条、M13 mathlib 3 条、M14 knowledge/skills 5 条）。

设计取舍（为什么是这 90 条）：

- **对象与场景优先**：没有 Scenario/Satellite/Facility/Sensor 的创建与属性编辑，后面的传播与访问无处落地。
- **时间控制必须全**：播放、暂停、步进、跳转、循环是任务分析的基本手势；只做"播放"等于不可用。
- **访问工具给全四件**：计算、约束、报告、图表——分析员拿到区间之后第一件事是看表和看图。
- **不收录**：Constellation、Chain、Coverage、Astrogator、RF/雷达、EOIR、导弹/交会、OD 的菜单项一条都不收；它们属于 V0.2.0 起的版本阶梯，提前收录会让"广度"虚高而实际不可用。
- **属性对话框只收 4 条**：经典根数、TLE、传播器选择、传感器视场——覆盖 M3/M4 的关键路径，其余属性页签在 V0.1.0 只做面板内直接编辑，不单列命令。
- **新增 30 条扩展项**：CCSDS 导入/导出与一致性套件（M8）、内核加载/检查/下载（M8）、资料库导入/索引/检索/provenance（M11）、AI 问答/建议（M12）、mathlib 公式浏览/校验（M13）、knowledge/skills 检索与校验（M14）、STK `.sc` 只读导入与保真报告（M9）。其中 STK 导入在 STK 有"对应能力"（就是它自己的文件），其余不在 STK 目录里（见[扩展项](#扩展项stk-无对应)），但都是 V0.1.0 验收门 5–7 的要求，必须出现在命令面里；每一条仍需 CommandSpec + 测试，不允许"有面板没命令"。
- **mathlib 与 skills 只收"可操作"的入口**：公式浏览/校验/详情、技能检索/校验/详情各一条，不在命令表里放"内部 API"；它们的生成与校验由 `cargo xtask mathlib` / `skills` 完成，命令只负责查询与展示。

## 已知的目录缺口

≈450 项 STK 目录项未命中，按类别归并如下。**各类的数字是分类估算，加起来不必精确等于 450**（分类之间有重叠，同一功能可能有多个入口）；M0 实测后以目录 diff 为准，逐类转为 [gaps.md](gaps.md) 的 F 类条目。扩展项（资料库、AI、mathlib、knowledge/skills）不是 STK 目录的一部分，不在这张表里，它们的缺口记在 gaps.md 的 F/E 类。

| 缺口类别 | 估算未命中项数 | 内容 | 目标版本 |
|---|---:|---|---|
| 模块菜单（Astrogator、Coverage、Communications/Radar、EOIR、Missile/Missile Tool Kit、AdvCAT、Scheduler、Chains、ODTK、Aviator、Analyzer、TETK、SOLIS、RF Channel Modeler） | 150–200 | 各模块的完整菜单域与工具窗口 | V0.2.0–V1.0.0 按阶梯 |
| 对象类型（Constellation、Chain、Asset List、Coverage Definition、FOM、Line Target、Place、Satellite Collection、Ground Vehicle、Aircraft、Ship、Launch Vehicle、Missile） | 80–120 | 对象树右键 New 下的条目；公开对象模型**没有 Submarine 类**，水下平台按 Ship/GroundVehicle 近似才是诚实做法 | V0.2.0（Constellation/Chain）、V0.3.0–V0.5.0（其余） |
| 子对象（Transmitter、Receiver、Radar、Antenna、Comm System、Subsystem、Attitude Coverage） | 25–40 | 平台下的通信、设备与姿态覆盖对象 | V0.4.0 |
| 分析工作台（Analysis Workbench、Calculation Objects、Vector Geometry Tool、Component Browser、Data Provider Browser） | 40–60 | 矢量/参数/计算对象的构造与管理，VGT 的坐标链组合 | V0.2.0（Calculation Objects）起 |
| 自动化与集成（Connect、COM Object Model、PySTK/`ansys-stk`、gRPC、Plugin SDK、STK Engine、STK X） | 30–50 | 多数不是菜单项，是接口入口，单列不计入分母 | V0.6.0 |
| 文件与数据（`.vd` 矢量数据、`.vdf` Visual Data File 导出、地形/影像/3D 模型导入、报告与图表样式库、星历 `.e`/`.a`、Snapshot/Video） | 40–60 | File/Insert 下的数据类条目 | V0.2.0–V0.5.0 |
| 视图与显示（多窗口布局保存、地图量测、体积、3D Tiles、云） | 30–50 | View 下的显示深度项 | V0.2.0 起 |
| 高级访问约束（RF/链路、太阳/月球几何、自定义约束） | 15–25 | Tools > Access 的约束列表 | V0.2.0–V0.4.0 |

四条**目录事实待实测**，它们会直接改变分母与分组：

1. **Utilities 菜单在 13.1.0 是否保留。** 早期公开教程列有 Utilities；较新资料未确认。本文件保留该分组并放 10 条（含 8 条扩展项），若实测确认不存在，这些命令要迁到 Edit 或 Tools 分组，Utilities 的 60 项配额并入 Tools。
2. **主菜单集合。** `Tools` 与旧教程的 `Analysis`/`Window`/`RT3` 的关系待核实；实测后重排分组，合计 540 也随之调整。
3. **对象属性对话框的页签结构。** Satellite 的 Orbit/Propagator 页签、Sensor 的 FOV 页签名与层级待实测；本文件的 4 条属性对话框条目是按其功能写的，不是照抄页签名。
4. **`.sc` 场景目录的内部结构。** 目录里的对象文件命名与层级（卫星 `.sa` 等）只能在黑盒下枚举文件名；schema 未公开，本文件与 [file-format-parity.md](file-format-parity.md) 都只做只读导入与失败报错，不声称可以解析。

另有一条**命名纠正**：STK 没有名为 **Search** 或 **ConOps** 的模块（Search 是对象查找/Astrogator search profiles，ConOps 是作战概念分析工作流）。目录与缺口表都不再把它们当模块名使用。

## 维护流程

- **谁改**：目录文件由 owner 在本机黑盒维护；命中表由 `cargo xtask parity` 生成。PR 不改生成文件，只在 PR 描述里点名"影响 parity-checklist 的哪一行"；maintainer 批量更新表格、状态行与修订历史（与 Craft 系列的批处理规则一致，避免并发 PR 冲突）。
- **什么时候改**：STK 版本升级（13.1 → 下一版本）后重跑枚举并 diff；新增 CommandSpec 且 STK 有对应项时，命中数 +1；V0.1.0 验收时把 `live 目标` 改成实测状态；任何口径变更（命中定义、去重规则、分母范围）必须同时改本文件与 [target-app-parity.md](target-app-parity.md#headline)，并在两处修订历史各记一行。
- **数字同步**：本文件的"目标命中 ≈90 / ≈540 ≈ 17%（或仅 STK 项 60 / 540 ≈11%）"与 [target-app-parity.md](target-app-parity.md#headline)、[ROADMAP.md](../ROADMAP.md) 必须一致；改一处必须改三处，并说明用的是哪种口径。
- **不伪造**：未实测的 STK 侧条目保持"估算路径"标注；不把公开教程当 13.1.0 事实；不给 540 编造小数位（写 ≈540，不写 537）。
- **生成物校验**：M0 后 CI 运行 `cargo xtask parity --check`，若注册表与提交的检查表不一致则失败；`--write` 只能在本地运行，生成结果随 PR 提交。

## Revision history
| 日期 | 变更 | 摘要 |
|---|---|---|
| 2026-11-08 | trivial | 第六轮：不新增命令，索引保持 90、广度 ≈17% 不变；在"本轮为什么不增加命令"补形式化层说明（证明状态只读展示，`cargo xtask lean` 为发布门，不设 mathlib.proof） |
| 2026-11-08 | minor | 第五轮：不新增命令，索引保持 90、广度 ≈17% 不变；新增"本轮为什么不增加命令"说明闰秒政策/英文文档/字体格式/套件注册是行为与交付要求，套件面板为 UI-only 命令 |
| 2026-11-08 | major | 第四轮范围更新：广度 ≈90 / ≈540 ≈ 17%（60 条 STK 同功能项 + 30 条扩展项）；新增 C15 工程格式（STK `.sc` 只读导入 + 保真报告）、C16 mathlib（公式浏览/校验/详情）、C17 knowledge+skills（面板/检索/校验/详情）共 10 条命令，按 File/View/Tools/Utilities 分布；里程碑重编号 M8→M9 原生格式、M9→M10 自动化、M10→M11 资料库、M11→M12 AI，新增 M13 mathlib 与 M14 knowledge/skills；缺口 460→450 |
| 2026-11-08 | major | 第三轮范围更新：加入 C11–C14 的 20 条命令（CCSDS 导入/导出、内核加载/检查/下载、资料库导入/索引/检索/provenance、AI 问答/建议）并按 File/View/Tools/Utilities/Help/对象树分布；新增"扩展项"口径与两种报数方式；缺口 480→460；分组计数与索引表同步 |
| 2026-11-08 | minor | 评审修订：目录来源补 STK DevKit（接口语义、不进入分母）与 13.1.0 发布日 2026-03-05；对象类型删 Submarine 并补 Satellite Collection；`.sc` 改为场景目录、补 `.vdf`=Visual Data File 与 `.vd`=Vector Data File；缺口表补 SOLIS/RF Channel Modeler、Attitude Coverage、PySTK/gRPC；540 配额与 60 条命令未变 |
| 2026-11-08 | major | 初版：设计期手写的菜单/命令目录口径——四类目录定义、STK 13.1.0 目录来源与抽样配额（≈540 估算，待实测）、命中统计口径（full/partial/miss）、V0.1.0 的 60 条命令索引（按菜单分组，含里程碑）、目录缺口分类与维护流程 |