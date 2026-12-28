> 2026-12-22 · 0.1.116 · 代码基线 117ca79 · 局部实现和后续设计 · [English](en/mission-analysis-design.md)

# STKCraft 任务分析系统设计与对标验收

**用户应能回答三个问题。** 卫星何时满足地面站或传感器的观测条件？改变一个条件后，哪些窗口失效？另一位工程师能否从项目、数据源和计算设置重现交付物？先让这三个答案在界面、报告和自动化入口一致，再把同一套计算用于星座和规划。按[全局规划](project-plan.md)的 P1 到 P4 顺序交付。

## 1. 对标工作流

| 用户动作 | STK 公开行为参考 | STKCraft 的验收条件 |
|---|---|---|
| 建场景，设置任务区间 | [场景时间](https://help.agi.com/stk/content/stk/sc-01.htm)区分历元和分析起止 | 有符号 TAI 偏移。导入、重开、重置播放和默认分析从开始时刻起算。显式传 0 仍指历元 |
| 选站点、卫星、传感器 | [对象约束](https://help.agi.com/stk/Content/stk/ConfigConstraints.htm)涉及对象对双方 | 两端地面遮罩与传感器视场同时满足。显式最小仰角与指向条件保留起点方向 |
| 计算并回看 | [可见性报告与图表](https://help.agi.com/stk/Content/training/L1_AccessReports.htm)关联区间、时间轴和图形 | 时间轴按对象对分轨，支持逐站计算、对齐、选中和跳时。表格、图形与链接报告共用所选结果。边界依据缺失时明确提示。见[分轨验收](superpowers/plans/2026-12-21-mission-foundations.md#p2b-分轨验收) |
| 修改再导出 | [结果更新](https://help.agi.com/stk/13.1.0/Content/stk/AccessBehaviors.htm)涉及重算及报告刷新 | 当前显式提示重算并阻止旧结果导出。后续后台任务通过版本检查后才可自动更新 |
| 规划与覆盖 | [任务序列](https://help.agi.com/stk/Content/training/Astro_AutoSequence.htm)和[覆盖指标](https://help.agi.com/stk/13.1.0/Content/cov/fom.htm) | 先确定状态、区间、质量、缺测语义，再实现任务段与逐点指标。尚未验收 |

上述链接只用来核对行为。STK 13.1.0 数值等价性、速度及全产品完成率均为 **unverified**。本轮没有运行 STK 对照实验。历史 [gaps](gaps.md) 仅提供追踪编号。

## 2. 本次查出的错误及修复证据

| 原行为和后果 | 修复位置 | 可重复反例 |
|---|---|---|
| 以 0 代替场景开始，播放又把短场景扩成 1 分钟 | [Scenario::analysis_minutes](../crates/scenario/src/lib.rs)、[播放](../crates/ui-egui/src/lib.rs)、[加载与导入](../crates/engine/src/commands/scenario.rs)、[CLI](../apps/stkcraft-cli/src/main.rs) | 历元后 30–90 秒的原生文件，提前 60 秒的 .sc 历元，跨历元的 18 秒回放，CLI 省略起点与显式 0 |
| 起点有遮罩，终点被忽略。仅选传感器可能完全不检查孔径 | [access::evaluate](../crates/access/src/lib.rs) | 赤道上空 500 km 的直线轨迹以 7 km/s 向东移动。45° 遮罩下半窗长为 500/7 秒。朝天的 15° 半角锥体为 500·tan(15°)/7 秒。双向均在 0.01 秒容差内，朝北传感器无窗口 |
| 椭球遮挡用地心最近点，在中纬度漏判近切线。矩形天顶跟踪丢失轴上目标 | 同文件的 los_clear 与 rect_fov_ok | WGS84 子午面参数纬度 45° 切线向内、外偏约 10 m，反转端点保持判断。正对视轴时两个角均为零 |
| 面板写死 60 s / 1 s，报告按另一套参数重算，改对象会借用旧窗口 | [求解请求](../crates/engine/src/commands/access.rs)、[面板](../crates/ui-egui/src/panels/access.rs)、[交付](../crates/ui-egui/src/panels/report.rs) | 37 s / 0.01 s 下逐窗比较命令与界面，预览和保存的 CSV 相同。改约束、换对象、从控制面重建同名场景或改采样设置后拒用旧结果 |
| 文件精度固定为千分之一分钟，小窗口两端可能相同。零行被当作求解失败 | [报告](../crates/report/src/lib.rs)、[图表命令](../crates/engine/src/commands/report.rs) | 0.00001 分钟的窗口保留两个不同端点。零窗口输出表头，空图拒写。逆序、重叠、非正时长或时长溢出均报错 |
| 内核逐帧装入，LSK 与 SPK 之间出现短暂空闲。验证状态变化后缓存可能过期 | [加载队列](../crates/ui-egui/src/managed_kernels.rs)、[场景修订](../crates/engine/src/lib.rs)、[OEM](../crates/engine/src/commands/oem.rs) | 有排队文件时延后启动请求。撤回 GM 或 OEM 由不可用变成可用时修订标识改变。仅移动播放时刻保留窗口 |

运行 `cargo test --workspace mission_pair` 可重放主反例。其他保护见 `gm_snapshot_policy_tests`、`oem_import_tests` 和 `managed_kernels::tests`。测试输入是独立构造的几何与本项目示例。

## 3. 数据流与生命周期

1. **场景持有事实。** 格式 14 保存对象及场景内编号、来源绑定、历元、分析区间、步长和容差。时间层先做整数纳秒差，再转换成接口所需的分钟。地面位置、角度和距离经过现有坐标与单位接口。相机不参与计算。
2. **引擎生成请求。** access.compute 用 startMinutes / stopMinutes，报告与图表用 fromMinutes / toMinutes。省略时采用同一场景区间。步长和容差以秒计。命令允许覆盖，界面使用场景值。一个请求最多 64 项附加约束。
3. **求解器消费同一次任务快照。** 两端在地球 ECEF 下求值。先查区间边界，再采样和二分。含首尾及细化共最多一百万次求值，每个网格单元最多细分 64 层，最多一万个窗口。失败时丢弃部分结果。显式 los 使用 WGS84 椭球。未开启时没有自动星间遮挡。地形、光行时和像差均未计入。采样间隙内可能漏掉短事件，二分容差只约束已发现的边界。
4. **界面绑定一次结果。** AccessRun 持有 SceneRevision、有序对象对、启用的条件、窗口和总时长。场景身份、修订、内核、EOP、已发布 GM 或 OEM 可用性变化会使旧结果不可用。仅隐藏端点会隐藏相应连线。修改后需要重算。成功但零窗口仍可生成报告，缺源或求解失败不产生可用结果。
5. **交付复用窗口。** 报告默认使用当前窗口，取消勾选可独立输入对象对。预览、文件和图表访问同一份窗口，写入前再次检查。上限 10000 行。外部直接传入 windows 仅校验形状、顺序和数值，无法证明来源。CSV/TXT 仍缺完整配置，不能只靠导出表重现任务。

## 4. 架构与分阶段验收

| 优先级与范围 | 已观察到的边界 | 设计决策及通过条件 |
|---|---|---|
| P1a 对象与引用 · F1/F4/FF1 | 格式 14 中，传感器挂载和跟踪引用以 ID 连接。命令按名称输入并返回编号。目前覆盖卫星、设施、目标和传感器 | 拒绝重复编号、循环、悬空引用和不兼容版本。检查改名、改指、删除、撤销分支与重开，见[身份验证记录](superpowers/plans/2026-12-21-mission-foundations.md)。原生侧栏选择与可见性仍使用名称 |
| P1b 状态与传播 · F2/F3/N2/N3 | OrbitSource 区分 TLE、根数、SPK、OEM。不同来源有不同坐标、时标和覆盖限制 | 以对象、属主、历元、坐标轴、原点、模型、数据摘要及 EOP 构成状态查询。逐历元对照公开向量。中途缺源必须给出失败时间，禁止跨缺口插值或更换模型 |
| P1b 访问 · F5/N4/F17–19 | 地球几何，支持自适应与固定网格，记录最终边界区间和不可见侧的全部未通过条件。视轴与参考方向重合时离轴矩形滚转角未定义 | [独立比对](superpowers/plans/2026-12-21-mission-foundations.md)和解析测试覆盖短脉冲、相切、指向突变、跨日和采样缺源。仍需检查其他极值和覆盖空洞。显式定义滚转来源后再扩展多边形与地形 |
| P1b/P3 交换 · FF5/FF21/FF27 | [科学交换](scientific-data-exchange.md)区分工程文件、科学消息、只读内核 | 按 CCSDS 502.0-B-3、505.0-B-3 与 301.0-B-4 为每个支持方向列消息子集、单位、参考框架和损失字段。合法但未支持、非法和缺数据分别测试。禁止把 .sc 回写当作验收 |
| P2 后台 · H/P/S | [P2a](superpowers/plans/2026-12-21-mission-foundations.md#p2a-实测记录) 已在原生面板和控制通道对访问、报告、图表实施单任务准入、锁外执行、取消、修订与导出保护。无队列。已测本机提交、求解、取消、双连接响应和进程工作集 | 按[运行时设计](runtime-and-data-services.md)继续测量首帧和端到端取消延迟。普通命令行和 WASM 仍同步。跨进程恢复、幂等任务和工作进程隔离尚未实现 |
| P2 工作区 · F6/U1/U3/U4/U8/L | 已支持分轨比较、[命名视图及工程重放](superpowers/plans/2026-12-21-mission-foundations.md#p2c-重放验收)和[对象分轨联动](superpowers/plans/2026-12-21-mission-foundations.md#p2d-联动验收)。多轨歧义需显式选轨。[共享回放选区](superpowers/plans/2026-12-21-mission-foundations.md#p2i-选区与回放验收)支持标记、吸附、跳转和循环，不改变分析时段。[分轨事件导航](superpowers/plans/2026-12-21-mission-foundations.md#p2j-导航验收)按当前轨或可见来源跳边界，提供独立单步和双向回放。[分轨独显](superpowers/plans/2026-12-21-mission-foundations.md#p2m-独显验收)临时隔离选中来源。显示全部可恢复所有来源，分析输入和报告保持原样 | 对象树选择同步属性、二维、三维与时间轴。分析窗显示对象、范围、单位、来源、就绪或失败原因。用中文和英文、浅深主题、键盘、缩放和无 GPU 分别走一遍选择、跳时、导出 |
| P2 交付 · F7/U6 | 已用[组合区间表](superpowers/plans/2026-12-21-mission-foundations.md#p2e-组合验收)统一时间轴、命名视图重算和缺口 CSV。[站心 AER](superpowers/plans/2026-12-21-mission-foundations.md#p2f-aer-验收) 统一数值行、分轨和图表。[轨道状态](superpowers/plans/2026-12-21-mission-foundations.md#p2g-轨道报告验收)按指定秒间隔或默认十等分统一分轨、表格与图表。[访问报告](superpowers/plans/2026-12-21-mission-foundations.md#p2h-访问报告验收)把窗口与缺口按完整范围分轨，关联导出复算并核对每个端点。外部列表本身不能证明来源 | 让报告、图表、批处理读取同一个带单位的数值表。关联输入快照、算法版本、配置、质量和哈希。清单只提供文本表。旧 Rust 绘图入口只知道窗口外包络，需完整时段的调用方应使用数值表。比较机器值、图元与重新读入结果，禁止用显示舍入值求解 |
| P2 自动化与知识 · E1/KN/SK/SL/AI | [MCP](mcp.md) 开放 23 项，指定只读时为 16 项，提供[任务分析 Skill](../.agents/skills/stkcraft/SKILL.md)。已跨入口核对已存分轨、区间报告、站点 CSV 和引擎错误类别。[参数声明](../crates/engine/src/params.rs)检查顶层键 | 已核对[只读挂载](standards-library.md)、PDF 物理页、[逐次授权](ai.md)及无密钥、未授权时的拒绝。命令形态回答只显示为文本。外部服务与远程桥接尚未验证 |
| P3 任务规划 · F9/F10 | 单次传播结果不足以表达任务事件与机动 | 先做初值、传播段、事件停止、瞬时机动、再传播与约束评估。无机动时回归基础轨迹，机动时检查位置连续、速度增量和燃料约束，保存重放逐段核对 |
| P4 分析扩展 · F8/F11–16 | 单对象对结果尚不足以证明区域覆盖、调度或链路质量 | 先做单点单星与访问相等，再做多星区间并集、重数、最大间隙和路径交集。无数据与零覆盖分开。通信、雷达、成像、定轨与交会分别建立模型、适用域及独立算例 |

同向端点重复时，轨头用已存的色槽编号 `L1` 至 `L8` 区分固定轨，`L0` 表示未固定的当前结果。编号随轨换序，移除后可复用。普通轨空间足够时显示完整的显式最低仰角（度）。窄轨或紧凑模式可悬停查看全部条件。

### 视轴与矩形视场

参考 [STK 指向约定](https://help.agi.com/stk/Content/stk/sn-orientation.htm)与[矩形定义](https://help.agi.com/stk/Content/stk/sn-01.htm)。本库明确采用当地水平系，未假定真实星体姿态或各专业模块的轴映射。令 A 为自北向东的方位，E 为地平以上仰角。以东、北、天分量表达视轴 f = (sin A cos E, cos A cos E, sin E)，宽度轴 w = (cos A, −sin A, 0)，高度轴 h = w × f。地球天向取 WGS84 大地法向。跟踪时 w 取 f × 天的单位方向，模长不大于 64 倍双精度机器精度时视为缺失。此阈值只处理浮点退化。

以视线在 w、h、f 上的投影分别计算两个平面夹角，含边界。有限正向矩形要求两个半角均小于 90°。旧工程中更宽的角度仍按独立投影角约束计算，三维只画视轴并提示。显示线长只作方向示意，不代表量程。隐藏跟踪目标或挂载物时，视图和导出图一并隐藏相关传感器，指向计算仍使用完整的任务状态。时间轴保留每条轨的色标，以外框标识活动片段，片段内的秒数使用整个计算窗口。

### 星载传感器状态

OEM 星载传感器采用中心挂载，保留独立的 `objectId`。挂载卫星提供 `positionSourceId`、位置、速度、属主和插值依据。`object.state` 和轨道报告只查位置状态，不需要计算指向。连续分析核对挂载卫星的可用区段，访问计算还核对跟踪目标。即使网格全部命中有效节点，也不能跨过不支持的区间。

行为参照 [STK 中心挂载](https://help.agi.com/stk/content/stk/snLocation.htm)与[跟踪指向](https://help.agi.com/stk/Content/stk/referenceFramesSensorPointing.htm)。在时间轴上选择星载传感器后，ICRF 报告仍以该传感器为目标。[验收记录](superpowers/plans/2026-12-21-mission-foundations.md#p2u-验收记录)列出独立比对与限制。

### 固定地面站的 AER 变化率

依据 [STK AER Data](https://help.agi.com/stk/subsystems/dataproviders/Content/html/dataProviders/AER_Data.htm) 的站心方向和三个变化率字段设计接口。选择站点到卫星的访问轨，点击“AER 变化率”，时间轴显示方位、仰角、距离的三条变化率轨。点击采样点或表格行使用原始时间跳转。切换站点、重算或更改采样间隔会使旧预览失效。

- 公式 `access.aer.localRates` 由 [ESA Navipedia 的 ENU 关系式 6–11](https://gssc.esa.int/navipedia/index.php/Transformations_between_ECEF_and_ENU_coordinates) 求导。取目标减站点的 ECEF 位置和速度，转入地理东、北、天方向。固定站基底在 ECEF 中不动。角速度使用度每 TAI 秒，距离变化率用千米每 TAI 秒，远离为正。几何模型不含折射、光行时、光行差。
- 水平投影与距离之比不超过 16 倍双精度机器 epsilon 时，两项角速度缺省，保留距离变化率。曲线跨缺值或窗口间隙断开。60 秒是默认显示采样间隔，可能错过短时峰值。变化率来自同历元相对状态，与图表折线斜率无关。
- Rust 库使用 `stkcraft_report::aer::sample` 的 `Table::rate_rows()` 和 `chart_series`。[MCP 只读预览](mcp.md#站心-aer-变化率)、导出报告和图表由相同求解器与时间网格提供数据。验证范围见 [P2q](superpowers/plans/2026-12-21-mission-foundations.md#p2q-验收)。

### 按窗口汇总站心仰角和斜距

参照 [STK AERSummary](https://help.agi.com/stk/SubSystems/dataProviders/Content/htmlStyles/Access/Reports/AERSummary.htm) 的统计项目。时间轴选原始地面站分轨，点击“AER 汇总”。每个窗口显示四条分立的极值事件轨。单击圆点或报告中的事件行按原始 TAI 时刻跳转。切换轨道、参数或输入后需重新计算。Rust 调用 `stkcraft_report::aer::summarize`，使用同一求解结果中的请求、窗口和状态解析器。自动化入口见 [MCP](mcp.md#按过站窗口汇总-aer)。

- 每窗从头到尾等分，初始步长不超过搜索步长与请求采样间隔的较小值。时间均值按窗内积分除以实际时长求取。比较一个 [Simpson 积分](https://dlmf.nist.gov/3.5.ii)区间和两个半区间的均值，任一差值超过 1e-7° 或 1e-6 km 就继续细分。最多细分 24 层。这是算法细分判据，无法保证观测精度。
- 比较端点、四分点、中点和变化率变号区间的二分探测值。变号区间细化至 1 毫秒与访问时间容差的较小值，最多 64 步。遇到零变化率或垂直奇点时保留该点。相等时取最早时刻。有限扫描可能遗漏两个探测点之间的多次反转。保留访问边界计算值，禁止钳到地平线。
- 一次请求最多 10,000 窗、1,000,000 次成对状态求值。时刻无法在 TAI 纳秒精度区分、缺失状态或达到工作上限仍未收敛时失败。默认 60 秒几何报告与变化率报告不变。算法和误差为本库定义，[P2r 验收](superpowers/plans/2026-12-21-mission-foundations.md#p2r-验收)只验证数值一致性。

### 地球定向日表与分轨时间轴

在“工具 → SPICE 内核 → IERS · finals2000A”中输入本地文件路径和经独立可信途径核对的 SHA-256，检查预测授权。摘要只能核对文件字节是否一致，不能证明发布者身份。原生 CLI 脚本和控制通道使用同一组命令。

- `eop.load` 要求 `path` 和 `sha256`。首次绑定默认 `allowPredicted=false`。变更已绑定的摘要或策略须明确传 `replace=true`。原样重绑沿用已保存策略。成功后从 `scenario.info` 返回的 `eop.coverage` 核对起止，覆盖含有数据的日节点，包括预测部分。不自动下载，覆盖外不外推。
- `eop.at` 接受 `epoch` 的 UTC 字符串或自场景历元起的 TAI `minutes`，同时省略则读取游标。返回 UT1−UTC 秒、两项极移角秒及两类预测标志。按实际经过的 TAI 时长线性插值 UT1−TAI 和极移。没有引入日长、日内潮汐和天极偏移。坐标变换沿用原截断章动和速度模型。需要中心差分的状态还需前后各 0.5 秒的覆盖。
- 只读参考轨与访问轨共用缩放和时间尺。I 表示两项均标 I，P 表示至少一项用到预测。未授权的预测段不可用于求解。精确节点仅看本节点标志。独显访问时保留参考轨。`stateContext.dailyEop.sha256` 是文件摘要，另一个 `eopSha256` 还区分模型、策略和可用状态。调用方提供的未验证窗口不继承这些来源。
- 按 [IERS Conventions 第 5 章式 5.1](https://iers-conventions.obspm.fr/content/chapter5/icc5.pdf) 区分天球方向、地球自转和极移。在当前未引入天极偏移的模型中，纯天球轴转换、地固站点间几何不取日表。地球固定轴与天球轴之间的状态转换要取日表。含传感器时还要检查跟踪目标。[STK 地球定向设置](https://help.agi.com/stk/content/stk/sc-earthdata.htm) 仅用于核对工作流。这里缺少必需数据就报错，禁止补零或外推。
- `stateContext.dailyEop` 分开给出文件绑定状态 `loaded` 和计算依赖 `used`。未使用日表时不返回预测标志。使用时，`supportStartTai` 和 `supportStopTai` 覆盖首尾外扩各 0.5 秒的闭区间，极移和 UT1 分别检查。区间产品保守检查整个时段，包括采样点间的日节点。CSV 和 TXT 注释以自 2000-01-01T00:00:00 UTC 起的 TAI 秒记录此范围。日表参考轨和 `eop.at` 表示时刻质量，速度可能用到相邻的预测值。更新后需重算带日表的上下文摘要。
- 工程沿用 schema 14，可选 `finals2000a` 仅含摘要和策略。重开后，依赖日表的计算需先显式绑定相同字节。旧读取器拒绝含此字段的工程。若有意改用常量，给 `eop.set` 传齐三个分量，并另存以保留原工程。

外部数据与比较边界见 [P2n 验收](superpowers/plans/2026-12-21-mission-foundations.md#p2n-验收)。

### 画面时刻与来源

[STK 的场景定向设置](https://help.agi.com/stk/content/stk/sc-earthdata.htm)提供 EOP 数据源选择、加载和覆盖信息。STKCraft 对固定日表执行显式重绑与摘要校验，超出覆盖即报错。Rust 的 `Scenario::orientation_at` 返回同一次求值使用的参数、TAI 时刻与质量标记。`OrientationAt::record` 生成[可复核字段](mcp.md#复核场景图)。地图、轨道图和地球视图标明日表时刻与 I/P，精度仍为 `unverified`。

场景 PNG 随图写入该记录。原生窗口截屏与独立报表图表不属于此接口。交互画面可显示有提示的部分结果，场景导出要求当前可见对象都能定位，明确隐藏的对象除外。轨迹中其他时刻的断点、视锥裁剪、遮挡与曲线细化上限独立处理。见 [P2s 验收](superpowers/plans/2026-12-21-mission-foundations.md#p2s-验收)。

## 5. 复现实验和对标记录

用同一个引擎会话依次运行以下 JSON 行。实际结果随输入和算法版本保存，禁止只存汇总数。

```jsonl
{"method":"scenario.demo"}
{"method":"access.compute","params":{"from":"Goldstone","to":"ISS (ZARYA)","constraints":[{"type":"minElevation","minElevationDeg":10}]}}
{"method":"report.generate","params":{"kind":"access","from":"Goldstone","to":"ISS (ZARYA)","constraints":[{"type":"minElevation","minElevationDeg":10}],"format":"csv"}}
```

0.1.116 示例使用 30 s 步长、0.5 s 容差和 zero_default 地球定向参数。28 个窗口的起止与时长逐行核对 CSV，最大差为零，合计 146.5390625 分钟。这仅验证内部一致性。

在访问面板展开“步长”，修改数值并点“应用采样设置”。场景接受一次可撤销的 `access.settings` 修改。再点计算，报告才会使用新结果。要复现下表固定网格基线，在上述第二条命令的 params 中加入 `"searchMode":"fixed","stepSeconds":300,"toleranceSeconds":0.05`，依次替换步长。保持其他输入不变，按正时长交叠逐窗匹配。

| 步长 (s) | 窗口数 | 合计 (min) | 相对 5 s 未检出 | 已匹配边界最大绝对差 (s) |
|---:|---:|---:|---:|---:|
| 300 | 26 | 139.879761 | 2 | 0.0354 |
| 120 | 28 | 146.541504 | 0 | 0.0244 |
| 60 | 28 | 146.541504 | 0 | 0.0244 |
| 30 | 28 | 146.541504 | 0 | 0.0244 |
| 10 | 28 | 146.544922 | 0 | 0.0000 |
| 5 | 28 | 146.544922 | 0 | 0.0000 |

**采样和容差控制不同的误差。** 300 s 步长下，已检出窗口的边界差很小，但仍少了两个窗口。先缩小步长核对事件数，再调容差核对边界。5 s 仅为同一求解器的内部参照，仍可能漏检。

**自适应探测。** 省略 `searchMode` 或设为 `adaptive` 时，[access-v2](../crates/access/src/search.rs) 将网格单元对半细分到不超过 60 秒。该值是探测间隔的工程上限。两端可见性相同时，若距离平方的导数变号或未通过的条件变化（含距离带两侧），继续探测至请求容差。可见性变号时二分细化，报告边界区间的中点。只命中一个可见点时追加两侧检查。孤立点不能证明存在正时长窗口。两种模式都保留已观测到的间隙，即使间隙短于容差。

最高仰角和最小斜距通常发生在不同时刻。任一端为地球固定站或站载传感器时，把相对速度转到与视线相同的 ENU 基底。在两端可见性相同且 `access.aer.localRates` 的仰角变化率严格变号时，按相同预算和时间限制细分。垂直奇点没有角速度，移动端的局部垂线还需要单独的基底导数。自适应 `access-v2` 的 `elevationSubdivisions` 是 `subdivisions` 中仅由固定地面端仰角变化率变号触发的次数。旧版自适应结果需重算后再传 `expectedContextSha256`。固定模式保留 `access-v1`。

参照 [STK 的 AER 采样约定](https://help.agi.com/stk/Content/stk/tools-01.htm)，每次过站至少取三个样本。几何和速率采样保留首尾。若无内部网格点，补取 TAI 中点。三个时刻无法区分则失败。检查 `stateContext.aer.minimumSamplesPerWindow`（3）。中点未必是峰值。

**历史 access-v1 记录。** 300 秒步长、0.05 秒容差时，自适应搜索得到 28 段，最大探测间隔为 37.5 秒，求值 19779 次，固定模式求值 2693 次。此组[独立比对](superpowers/plans/2026-12-21-mission-foundations.md)的最大边界差为 0.018114 秒。更窄的脉冲、一个区间内多次变化或两次探测间的数据空洞仍可能漏检。应针对实际约束减小步长检查收敛。

对照时固定两端的历元、时间制、TLE、地球模型、EOP、遮罩、光行时设置、采样与容差。分别记录窗口数、缺失或额外窗口、对应起止偏差、总时长差及不可比原因。匹配按时间交叠检查一对多和多对一，禁止简单按序号相减。公开资料不能证明数值一致。实测按[对标规程](target-app-parity.md)留证，仓库只保留合成输入和允许的测量摘要。

合计值已计入[近地 SGP4 阻力项修正](superpowers/plans/2026-12-21-mission-foundations.md)。对比窗口边界前请重算旧版结果。

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-12-22 | minor | 记录传感器轴定义及矩形视场约束 |
| 2026-12-22 | minor | 记录 OEM 传感器挂载、轨迹来源和 MCP 权限 |
| 2026-12-22 | minor | 说明自适应仰角转向与每个 AER 窗口至少三点 |
| 2026-12-22 | minor | 核对项目渲染、PNG 和 MCP 的画面时刻地球定向 |
| 2026-12-22 | minor | 逐窗站心极值、时间加权均值和事件时刻 |
| 2026-12-22 | minor | 补充站心 AER 变化率、正方向、单位及奇异点处理 |
| 2026-12-22 | minor | 注明日表实际参与情况、速度覆盖和摘要重算 |
| 2026-12-22 | minor | 记录地球定向日表、参考轨与重新绑定策略 |
| 2026-12-22 | minor | 记录访问分轨临时独显与显隐恢复验收 |
| 2026-12-21 | major | 记录任务分析、工程身份、独立反例、事件搜索和分层验收设计及本机分析与多轨时间轴、命名视图重放、对象选择联动和多轨缺口的验收情况，补充只读工程跨入口重算、引用核验和 AI 授权 |
