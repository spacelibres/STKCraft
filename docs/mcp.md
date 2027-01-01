> **Last reviewed:** 2026-12-30 · **Last updated:** 2026-12-30 · **Change:** minor · **Target:** Ansys STK 13.1.0（2026 R1 基线）

# STKCraft MCP server

## 工程会话 · 0.1.149

选定修订后使用 `stkcraft_mcp::serve_project`。宿主每次传输都核对授权。可用范围上限为 `PROJECT_QUERIES` 的 13 项只读查询和 `knowledge.status`、`knowledge.list`、`knowledge.search`、`knowledge.skill`、`knowledge.system`。以当次 `tools/list` 为准。请求不可用工具时，包括提交任务，均返回 `-32602`。通用本地会话仍用 `serve`。其中的 `kernel.constants`、`kernel.orientation` 和 `object.subpoint` 对工程会话关闭。

## chain.access

先检查所选工程修订的 `tools/list`。如有授权，普通查询与任务调用均使用 `object.list` 返回的准确链路名。新建和编辑链路仍限本地。以下参数用于合成工程。

```json
{"name":"Relay","durationOrder":"shortest","includeTransitions":true,"sampleStepNs":"300000000000","includeStrandEdges":true,"cursorOffsetNs":"6040000000000"}
```

仅 `name` 必填。指定采样或时刻帧时需提供 `durationOrder`，可选 `longest` 或 `shortest`。纳秒值使用十进制字符串。网格从分析起点开始，游标相对场景历元按 TAI 计。补入路径边界需先指定采样步长。核对 `chain.complete`、`chain.gaps` 和 `chain.strands`，连接编号从 1 起，对应 `view.tracks`。将 `chain.frame` 映射到场景前核对来源、上下文和修订。过期采样路径不画活动连线。工程修订变化后丢弃旧结果。

## constellation.access

参照 STK 13.1 的[星座定义](https://help.agi.com/stk/13.1.0/Content/chains/constellation-01.htm)和[约束](https://help.agi.com/stk/13.1.0/Content/chains/constellation-02.htm)。本版支持显式成员和单个对端的有向访问，尚无嵌套、按属主分组或多跳链路。与 STK 实机的一致性待验证。

在本地工程先读取 `object.list`。成员取卫星、设施、目标或传感器的真实 `objectId`，挂载传感器须单独加入。以下合成示例假定站点 ID 为 2 和 3，卫星 ID 为 1。调用前核实工具是否开放，写操作先取得确认。托管端只读工具清单保持不变。

```json
{"method":"object.create.constellation","params":{"name":"Sites","memberIds":[2,3]}}
```

```json
{"method":"constellation.access","params":{"name":"Sites","anchorId":1,"role":"from","restriction":"atLeast","minimumObjects":2,"filters":{"los":true,"minElevationDeg":5.0}}}
```

`constellation.set` 按名称一次替换有序的 `memberIds`。每个工程最多 256 个星座，每个星座可保存 0–1024 个不同的实体成员，同时受工程对象总数限制。重命名保留关系，删除实体时移除相应引用，删除星座保留成员。星座自身没有状态向量或属主天体。含可选 `constellations` 字段的 schema 14 工程会被旧版拒绝。

一次查询将 1–8 名成员展开为临时轨道，统一应用 `filters`。`role: "from"` 表示成员指向对端，`"to"` 表示对端指向成员。`any` 要求至少一个成员可见，`all` 要求全部成员同时可见。仅 `atLeast` 需要且允许提供 `minimumObjects`，取值为 1 至成员数。核对返回的 ID 和 `intervalReport.coincidence`。查询不保存视图。另用 `timeline.set` 保存的轨道是当时的快照，不会随成员编辑自动更新。

显式 `filters.minElevationDeg` 在访问起点按 WGS84 椭球法线计算。若要对各站施加最低仰角，把地面站编入星座，令 `role` 为 `from`。反向时显式条件会施加在卫星端。站点本身的仰角遮罩无论方向均生效。

## object.relative

本地受信任的工程使用 `stkcraft-cli mcp --read-only --project <file>`。内置示例可以这样查询。

```json
{"from":"GPS BIIR-5","to":"ISS (ZARYA)","frame":"icrf","timesMinutes":[0,1.5,3]}
```

以目标 to 减去观测端 from。两端都需属于地球，可选 icrf（默认）、gcrf 或 j2000。minutes 默认为当前游标，也可改用 1 至 64 个严格递增的 timesMinutes，单位为相对场景历元的 TAI 分钟。任一时刻状态不可用或两端重合时拒绝整批请求。stateContext 记录两个来源和共同历元。传感器继承父对象的位置。

对照 [STK 相对运动](https://help.agi.com/stk/Subsystems/dataProviders/Content/html/dataProviders/Relative_Motion.htm)的几何量。相对位置用 km，速度及距离变化率用 km/s，远离为正。赤经从 +X 朝 +Y 量取，赤纬相对 XY 平面，单位 rad。角速度用 rad/s。速度投影可能和传播轨迹差分不一致。极轴处赤经和两项角速度均为空。不修正光时、折射、光行差，不判定可见性。受限账户工程不开放此工具。

### 主星轨道坐标

```json
{"from":"ISS (ZARYA)","to":"GPS BIIR-5","orbitalFrames":true,"timesMinutes":[0,1,3]}
```

指定地球卫星为 `from`。在请求的每个历元，以主星地心位置、惯性速度构造正交基。径向 R 指向外，法向 C 沿位置叉乘速度，顺轨 I 为 C 叉乘 R。切向 T 沿速度，外法向 N 为 T 叉乘 C。主星静止、近径向或任一步未解算时整批拒绝。

- `orbital.ric` 和 `orbital.ntc` 中的 `positionKm` 与 `inertialVelocityDiffKmS` 是同一相对位置和惯性速度差的投影。轴序见响应的 `orbitalFrames`。`timeDifferenceS` 等于顺轨位移除以主星惯性速率，保留正负号。
- `orbital.sampledRates` 使用输入网格实际的 TAI 间隔，单位秒。内点使用不等步长二次插值的中心导数，端点使用相邻两点的差商。单点返回 null。`ricKmS`、`ntcKmS` 对逐时刻坐标求差，`speedRelativeToRicKmS` 取前者的长度。
- `sampledRates.rangeRateKmS` 对距离求差，`rangeRateDotKmS2` 对外层速度投影 `rangeRateKmS` 求差。数值结果依赖采样间距和输入模型。未推断瞬时解析旋转系速度。

## object.elements

对照 [STK 的经典根数数据提供器](https://help.agi.com/stk/Subsystems/dataProviders/Content/html/dataProviders/Classical_Elements.htm)。原生宿主先通过 `kernel.bind_gm` 绑定已知来源、摘要和尺度的 `BODY399_GM`，再保存工程。仅在受信任的本地工程上用 `stkcraft-cli mcp --read-only --project <file>`。选定修订的受限工程会话未开放此命令。工具不会接收路径或手填 GM。

```json
{"name":"ISS (ZARYA)","frame":"icrf","timesMinutes":[0,2,7]}
```

- `minutes` 为单个时刻，省略时取当前游标。也可改用 `timesMinutes`，提供 1 至 64 个相对于场景历元的 TAI 分钟值。换算到纳秒后必须严格递增。默认 ICRF，也支持 GCRF、J2000。任一点失败时拒绝整批。
- `samples` 保留每行的 `epochTai`、`positionKm`、`velocityKmS` 和 `stateContext`。检查 `gmSource` 的文件摘要、位模式、单位和 `geocentricTtScaled` 声明。它只说明反算采用的引力参数。原传播器和插值来源见各行状态。不能把结果写回为 TLE 平均根数。
- 距离单位 km，速度 km/s，角度 rad，周期 s。赤道轨道的升交点赤经、赤道或近圆轨道的近拱点幅角、近圆轨道的真近点角和平近点角留空。原始状态仍可用。近拱点半径以地心为原点。开轨道没有周期。双曲线使用无量纲 `hyperbolicMeanAnomaly`，抛物线使用 `barkerParameter`。见[适用范围](formal-methods.md#p2eo)。

## 已验证范围 · 0.1.116

使用 `stkcraft-cli mcp` 在本地重开工程、重算多轨时间轴和预览报告。只读会话示例采用启动时指定的工程。

MCP 和[只读 HTTPS 服务](runtime-and-data-services.md#已实现的只读-https-接口)各自持有会话。不能跨进程复用任务编号。两者均省略 GM 绑定路径与本地诊断、OEM 文件名和内核路径。用内容摘要核对来源。日表原件摘要取自 `eop.sha256` 或 `dailyEop.sha256`，`eopSha256` 另含模型、许可和载入状态。

已由所有者启用 `--web-dir` 时，Rust/WASM 浏览器客户端和原生 HTTPS 客户端共用同一后台快照、请求编号和任务名额。`stkcraft://skills/stkcraft` 提供对应工作流。浏览器不启动 stdio MCP。对照 `timeline.compute` 时核对视图、时间尺度、来源摘要与完整结果，界面排序及隐藏状态只影响显示。

[WSS 任务通知](runtime-and-data-services.md#只读-wss-任务通知)仅属于 HTTPS 计算会话。MCP 的 `tasks/get`、`tasks/result` 与 `tasks/cancel` 继续使用该 stdio 连接分配的任务 ID。不要将 WSS 事件序号、状态求值次数或 HTTPS 请求号当作 MCP 任务 ID。

```sh
stkcraft-cli mcp --project mission.stkcraft --read-only
```

本机 stdio 服务启动时加载用户指定的工程。省略 `--project` 启动空会话。无法加载工程时退出。工程能打开但引用的星历不可用时，仍可查询视图定义，依赖该星历的计算会失败。客户端不能更换工程路径。

- `--read-only` 在列举和执行时使用同一份清单。未绑定 CK 快照时，可执行 20 个已声明参数的只读命令。省略此选项时开放 31 个命令，另外 11 个为 `scenario.sample`、`scenario.new`、`scenario.set`、`object.create.satellite`、`object.create.facility`、`object.create.sensor`、`sensor.set`、`access.settings`、`timeline.set`、`timeline.remove` 和可写文件的 `report.generate`。只读限制作用于命令效果，应用仍可写诊断日志。绑定 CK 快照后两种模式均增加 kernel.pointing。
- 对已有地球卫星调用 `report.preview`，传入 `kind=lighting` 和 `target`。默认要求宿主绑定 DE440s 和 naif0012.tls。按[光照时段](lighting-times.md)核对来源、半影和采样限制。
- 同时要求可见性和光照时，在 `access.compute` 的 `constraints` 中为各端点添加 `lighting` 条件。核对 `stateContext.access.geometry.lighting` 和交越约束序号。参见[双端条件示例](lighting-times.md)。
- [时间约束](access-time.md)用 `intervals` 为每个端点指定相对历元的 TAI 分钟区间。`duration` 按秒筛选切分后的窗口。重放时核对 `access.temporal`、条件编号和时长界。
- [访问角度范围](access-angles.md)可用 `azimuth` 或 `sunGroundElevation`，明确端点与以度表示的闭区间。回放前检查 `stateContext.access.geometry.angles` 和太阳来源。
- 当前工具名就是命令 ID。调用 `timeline.list` 获取名称，向 `timeline.compute` 传入已保存的 `name`。返回 `view`、按保存顺序重算的 `tracks` 和 `intervalReport`。隐藏仅改变显示，仍参加该视图的集合运算。需要单站结果时用 `access.compute`。将同一对象对、约束和 `stateContext.access.contextSha256` 作为 `expectedContextSha256` 传给 `report.preview`，可检查窗口是否仍与当前计算一致。预览拒绝 `path`，包括空值。
- 本机支持 2025-11-25。所有目标支持 2025-06-18、2025-03-26 与旧版 2024-11-05。未知版本协商到 2025-06-18，未指定版本沿用旧版。所有成功结果均含 JSON 文本，2025-11-25 和 2025-06-18 的对象结果另有 `structuredContent`。新版参数错误用 `-32602`，引擎错误类别在 `error.data.class`。执行失败用 `isError=true`，内容 JSON 含 `class`。旧版引擎失败保持 `-32603`。请求上限 8 MiB，编码后的响应上限 64 MiB。超限分别返回 `-32600` 和 `-32603`。

### 可复核的 SPK 查询

由宿主执行 `stkcraft-cli mcp --read-only --kernels kernels/naif --kernel-focus earth` 选择本机 NAIF 目录。两个选项成对使用。服务在接收请求前核验所选文件，缺失或冲突时退出。MCP 工具不能指定目录或加载文件。

1. 用 `{"summary":true}` 调用 `kernel.list`，按从低到高的优先级逐项核对来源、类型、字节数和 SHA-256。确认符合预期清单后记下 `loadedKernelSetSha256`。
2. 调用 `kernel.state`，给出 NAIF 编号 `target` 和 `center`、自 J2000 起的 TDB 秒 `et`，并将确认过的集合摘要传入 `expectedKernelSetSha256`。地球相对太阳系质心的编号分别为 399 和 0。位置用 km，速度用 km/TDB 秒。
3. 集合变化返回 `stale_analysis`，重新核对清单后再计算。即使省略可选字段，这两个 MCP 工具也会移除来源路径。集合匹配不能证明分段覆盖、坐标约定或精度。

### TLE 传播器配置

查 `knowledge.status` 中的 `modules.geometry.tlePropagation`。用 `models` 核对模型名称，`hpop.defaults` 只在选择 HPOP 后生效。`hpop.projectStepSeconds` 是工程步长闭区间，单位秒。

只读会话用 `object.list` 的 `objects[]` 或 `scenario.info` 的 `propagators[]` 获取有效配置。HPOP 省略选项时返回默认值，其他模型的 `hpop` 字段为空。对照状态前先确认积分器、实际配置步长、重力阶数和各力开关。普通 `drag` 使用本地近似，独立大气取样需另行授权。

检查 `stateContext.sources[].dragDensityModel`。旧剖面为 `unverified`。核对 `knowledge.status.modules.environment.drag.gfz` 和 `modelPins.gfz` 后，获授权的 Rust 宿主可用 `Stage::gfz_forcing` 组装历史驱动。只读 MCP 不能装载驱动、选择本地服务或授权传输。

### SGP4 初始化证据

先查 `knowledge.status` 返回的 `modules.geometry.sgp4`。在只读工程中用 `object.state` 查询卫星。命令的 `minutes` 从场景历元起算，Rust 传播器的分钟数从 TLE 历元起算。对照参考向量时指定 `frame: "teme"` 并先对齐历元。

当 `stateContext.sources[]` 的 `model` 为 `sgp4` 时，核对 `sgp4Initialization` 的 `gravity=WGS72` 和 `scope=initl`。以 `{"query":"orbit.sgp4.initl"}` 调用 `knowledge.search`，比对返回的 `formula.evidence.scopedProof.inputsSha256` 与该来源的 `sgp4Initialization.formula.inputsSha256`。摘要标识证明输入，轨道数据另有来源摘要。完整算法仍为 `unproved`。不能用 `object.list` 的原始周期判定近地或深空分支。`sgp4Xp=false` 表示不支持 SGP4-XP。若 TLE 第一行第 63 列为 4，普通 SGP4 查询失败，不返回坐标。

### 提交与版本核对

先把 `knowledge.status.assembly` 的四个字段与 `cargo xtask assembly` 的同名字段比对。相同的产品版本可能包含多次总装修订。按[总装标准](module-assembly.md)核对 `planChangelog`。不一致时停止引用该清单的验证记录。

从 `knowledge.status.modules` 比对 `cargo xtask assembly` 的 `providerPins`，核对提交、版本、包摘要以及 `changelog` 链接所指的修订。空间安全的 `referenceVersion` 仅表示参考仓库，不能认定服务已部署。私有身份服务只公开绑定方式。

`knowledge.status.modules` 的五个公开组件返回 `changelog` 和 `changelogSha256`。摘要针对固定提交的原始字节。只有维护者本地执行 `cargo xtask assembly --verify <目录>` 成功后，导出才包含 `providerReview`。MCP 不接受此目录，也不返回审核成功状态。

### HPOP 日月引力与太阳光压

启用 `srp` 或 `thirdBody` 时，比对 `knowledge.status` 的 `modules.geometry.tlePropagation.hpop.lunisolar`、总装导出的 `modelPins.lunisolar` 和 `object.state` 的 `stateContext.sources[].lunisolar`。核对 `id`、`spkSha256`、`lskSha256`、`gmSha256` 以及状态中的两个开关。DE440s 与当前 naif0012.tls 由宿主装载。GM 摘要标识内置数值的来源。只读 MCP 不接受内核路径。缺失时报告不可用。模型目录只说明支持的能力，完整算法仍为 `unproved`。

### 4 阶与 8 阶地球重力

核对 `knowledge.status.modules.geometry.tlePropagation.hpop.egm96` 和 `cargo xtask assembly` 的 `modelPins.egm96`。在 `stateContext.sources[].harmonicGravity` 对照模型标识、阶次和系数摘要。中心引力已计入。即使输出 TEME，也要检查 `eopSource`、`eopSha256` 和从 TLE 历元开始的日表覆盖。零 EOP 仅为近似。旧结果需重新传播。投影恒等式的证明不能用于认证完整算法。

### 带谐项证据

对照 `knowledge.status.modules.geometry.zonalGravity` 与 `object.state` 的 `stateContext.sources[].zonalGravity`。用 `formula.id` 查询 `knowledge.search` 并核对 `formula.inputsSha256`。`secularJ2` 只标识 J2 长期项，`j2PartOfTruncatedJ4` 只标识截断 J4 中的 J2 部分，`centralAndJ2` 只标识 HPOP 2 阶配置中的中心引力和 J2。其他阶次不返回该字段。所有范围的 `algorithmStatus` 均为 `unproved`。

### 椭圆轨道诊断与预览

先查 `knowledge.status.modules.geometry.elliptic`。对 TLE 对象，`object.list` 的 `orbit.semiMajorAxisKm` 和 `orbit.periodMinutes` 来自平均运动。缺少摘要时先检查来源。任务传播器与实际证据以状态查询的 `stateContext` 为准。Rust 快捷接口 `position_eci` 返回二体近似的 TEME 位置。行星拟合采用 TT 近似，地球原点用地月质心代替。精密任务须另行核对 SPK 的中心、坐标系和覆盖范围。

### 文本 PCK 天体常数

P2en 将 `modules.geometry.textPck` 的 `provider`、`profile`、`evidence` 和 `review` 分别对应到 GeoCalc、`TextPck::parse_standalone`、`TextPck::constant_records` 和 REVIEW-042。独立的本地探针可核对有效字段的数字摘要，不执行 Lean。`geoCalcBitwiseEquivalent` 为假指原生池。工程和文件操作权限不变。

比较地球、火星和月球时，先用 `summary=true` 调用 `kernel.list`。把返回的 `loadedKernelSetSha256` 传给 `kernel.constants` 的 `expectedKernelSetSha256`，指定 `body=399`、`compareWith=[499,301]`，可选 `requireComplete=true`。主天体的返回结构保持兼容。`comparison.rows` 从主天体开始，按请求顺序列出各天体的单位、独立来源摘要和 `missing` 缺项。最终生效的字段无效、编号重复或摘要过期时整批拒绝。严格模式还会拒绝缺项。32 个天体是软件工作量上限。`allFieldsPresent` 只表示字段齐全。参照 [STK 中心天体配置](https://help.agi.com/stkdevkit/Content/stk/referenceFramesSettings.htm)，天体 GM 和系统 GM 分开查询。不会自动选择重力模型或时间约定。

每个有效字段在 `components` 中提供有序记录。按 X、Y、Z 顺序标记三轴，保留两个赤道方向各自的半径，参照 [STK 椭球属性](https://help.agi.com/stkdevkit/Content/DocX/STKObjects~IAgStkCentralBodyEllipsoid.html)。按每行天体编号、字段、从零开始的分量序号、单位、文件摘要、数字摘要和 `binary64` 对照独立核验的 `lean --pck` 报告。命令返回 `leanChecked=false`，不传输原始数字文本，也不执行证明。

用 `knowledge.status` 读取 `modules.geometry.textPck`。其中 `proof` 只涉及来源顺序。按 `valueProof` 查找 `modules.formal.pckConstants`，将 `sourceSha256` 与离线装配记录核对。七条数学结论有[明确前提](formal-methods.md)，不能作为文件认证、十进制转换证明或轨道精度保证。

沿 `gridProof` 查询 `modules.formal.binary64`。检查总装来源摘要和导入的公式包摘要后再引用八条声明。范围从正零到最大有限正值。一次成功核验证明一对有理数和位模式的对应关系，未覆盖溢出、十进制文本提取和 Rust 实现。

从 `modules.formal.decimal64` 读取逐值核验范围和上限，对照总装的 `decimal64Sha256`。只由本地操作者运行 `cargo xtask lean --pck`，禁止通过 MCP 传送路径或内核。零值编码正确时仍拒绝该物理字段。

用 `{"summary":true}` 调用 `kernel.list`。将返回的 `loadedKernelSetSha256` 作为 `expectedKernelSetSha256`，与 NAIF 整数编号 `body` 一起交给 `kernel.constants`。文件由[本地宿主](cli.md)预先选择。调用方不能传路径。此工具未进入工程查询白名单。

分别核对 `gm` 和 `radii`。两项各带自己的 `source.sha256`、值和单位。变量缺失时对应项为 null。最高优先级定义无效会终止整个请求。遇到 `stale_analysis` 应重新核对文件清单及顺序。见[选取规则与边界](module-assembly.md)。

### 二进制 PCK 姿态查询

用 `stkcraft-cli mcp --read-only --binary-pck <file> --binary-pck-sha256 <digest>` 启动宿主。两个参数须成对提供。使用独立核定的 SHA-256。若文件不符，在接收请求前退出。MCP 无权选择文件。

先以 `summary=true` 查询 `kernel.list` 并核对有序摘要。调用 `kernel.orientation` 时把该摘要放入 `expectedKernelSetSha256`。用 `body` 指定 PCK 参考系类别编号，用 `frame` 指定基准系编号，用 `et` 指定自 J2000 起的 TDB 秒。省略 `instrument`，该参数会选择旧版 CK 样例。集合变化返回 `stale_analysis`。与结果一起保存 `kernelSha256`。参考系类别与天体中心的编号须区分。方向、单位和 2 型适用范围见 [P2cz](module-assembly.md)。

### 同一端点与至少 N 个对象同时可见

先用 `timeline.list` 检查每轨的 `fromId`、`toId` 和筛选条件。所有轨必须共用同一 `fromId` 或同一 `toId`。向只读 `timeline.compute` 同时传入视图名 `name`、公共端点编号 `anchorId` 和整数 `minimumObjects`。最低取 1，最高为另一端不同对象 ID 的数量。参数缺一、方向混合、自连接或越界均报错。原有只传 `name` 的查询不变。

- `intervalReport.algorithm` 为 `interval-set-tai-v2`。以十进制整数字符串读取 `spanNs`、`sources[].totalNs`、各组的 `totalNs` 及每窗的 `startOffsetNs`、`endOffsetNs`、`durationNs`。有符号偏移相对 `epochTai`。按有向端点编号和求解摘要匹配来源，不依赖显示顺序。用 `knowledge.search` 查 `access.interval.accumulate`，核对 `timing.formula`。
- 分别量化各分钟偏移。相同端点成组处理。相接区间在并集中合并，瞬间接触不计同时可见时长。不同偏移量化到同一纳秒时拒绝比较。时长相同时取最早的最长区间。校验 `any.totalNs + gaps.totalNs = spanNs`。逐轨总量相加会重复计算重叠，秒字段仅作显示。
- 同时可见轨采用 `distinct-counterparts-tai-v2`。升级后重新计算两类摘要。CSV 保留原列位置，末尾追加起止偏移、时长、该组总时长、分析期跨度和公式输入摘要。三组区间 CSV 再追加算法名。导入电子表格时按文本保留整数列。
- `intervalReport.coincidence` 给出 `anchorRole`、排序去重后的 `memberIds`、门槛、正时长窗口、总秒数和最长窗口编号。起止为相对场景历元的 TAI 分钟。隐藏轨参加计算。同一对象多条筛选轨取并集，传感器与其父对象分别计数。
- 对照 [STK 的星座约束](https://help.agi.com/stk/Content/chains/constellation-02.htm)，本功能限定于单跳。它只组合成功求出的窗口，不能证明站网实测可用或发现全部短时事件。保留 `accuracy=unverified`。
- `sourceSetSha256` 标识原始计算集合。`coincidence.contextSha256` 还绑定方向、成员、公共端点、门槛和算法版本。预览单轨报告时仍使用该轨 `stateContext.access.contextSha256`。
- 在时间轴点“组合分轨”，当公共端点唯一且至少有两个不同成员时，会出现“同时可见”轨。选中后用 −1 和 +1 调整最少对象数，悬停端点查看成员。复制 CSV 只导出该轨，零窗口时保留一行查询信息并将事件列留空。其他组合轨仍导出原有三类结果。门槛仅在当前会话生效。
- 其他 Rust 工程可直接调用 `stkcraft_engine::intervals::compare_members` 或 `stkcraft_report::intervals::combine_at_least`。报表库调用者负责保证所有输入同历元、同范围、同方向，且已完成求解。

### 后台分析任务

本机引擎在建立任务前拒绝请求时，保留原 JSON-RPC 错误码并补充 `error.data.class`。协议错误和任务登记上限可以没有该字段。只有提交成功才有任务编号。与直接调用对照时按类别判断，避免依赖错误文字。

未完成发布的任务会占用分析名额，期间同步求解按协商版本的错误约定返回 `analysis_busy`。即使后台计算已结束，也应先用原任务句柄取得结果。`scenario.info` 等轻量命令仍可调用。允许的操作以 `tools/list` 为准，本机 CLI 的能力清单可能含特权命令。

旧任务尚未发布时，新任务申请返回 `-32001`，即使工作线程已经结束。只有用原任务 ID 调用 `tasks/get` 或 `tasks/result` 才能发布该计算结果。在此之前仍可通过 `tasks/cancel` 取消。被拒绝的申请既不能代为发布，也不会提前清除保留期内的结果。已保存的视图发生变化时，即使场景修订号相同，待发布的 `timeline.compute` 结果也可能失效。请随任务保留查询、视图和来源摘要。视图改变后，不可用先前发布的结果覆盖当前数据。

本机 stdio 和原生 Rust `serve` 支持 [MCP 2025-11-25 的实验性任务](https://modelcontextprotocol.io/specification/2025-11-25/basic/utilities/tasks)。初始化时显式请求该版本。先检查 `capabilities.tasks.requests.tools.call`，再从 `tools/list` 确认 `execution.taskSupport` 为 `optional`。目前仅限 `propagate.track`、`access.compute`、`timeline.compute` 和 `report.preview`，在只读和可写会话中的清单相同。省略 `task` 保持同步调用。旧协议与 WASM 均不声明此能力。

例如，在已经打开 ISS 工程的会话中发送以下一行。步长使用 TAI 秒，任务保留时间使用毫秒。

```json
{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"propagate.track","arguments":{"name":"ISS","frame":"ecef","sampleSeconds":37},"task":{"ttl":60000}}}
```

1. 保存回复中的 `result.task.taskId`，后续每次请求使用新的 JSON-RPC 请求编号，`params.taskId` 传回服务器生成的字符串。任务由 `working` 开始。按 `pollInterval` 用 `tasks/get` 查询。状态求值计数只表示已开始的调用，不表示完成比例。计算期间可发送 `ping` 或读取场景。
2. `tasks/result` 等待终态。同一条 stdio 流串行处理请求，等待期间不能再通过该流中断求解。如需保持交互，请先轮询。结果含 `_meta` 的 `io.modelcontextprotocol/related-task`，协议错误在 `error.data._meta` 关联任务。检查 JSON-RPC 错误与 `isError`。保留期内可重复取回。
3. 在发布前调用 `tasks/cancel` 使任务进入 `cancelled`。工作线程在检查点退出。已算完但未发布的回复也可取消。发布前若场景或来源失效，任务进入 `failed`，结果标明 `stale_analysis`。发布后的 `completed`、`failed`、`cancelled` 保持不变。编辑场景后应重算，旧结果仍对应当时的输入。
4. 每个引擎一个后台任务名额，不排队。最多保留 32 个任务，已编码结果合计上限 128 MiB，接收下一项前为其留出 64 MiB。忙碌或容量不足返回 `-32001`。默认寿命 60000 毫秒，非负整数请求值限制在 1000 至 300000 毫秒。以回复中的 `ttl` 为准，从创建时单调计时。求解器在状态调用前检查到期，下一次请求清理过期记录。过期、无效编号和取消终态任务均返回 `-32602`。
5. 任务只属于当前连接。断开或重新初始化会丢弃这些记录并请求取消仍在运行的任务。stdio 没有独立用户认证，不开放 `tasks/list`。请将随机任务编号视为私有信息，每个调用者使用自己的连接。不要将单个会话共享给不同用户。

### 设置分析时段

先读 `scenario.info`。经授权后，可写会话用 `scenario.set` 编辑内存中的场景。下例选择 P2x ISS 分析区间，仅适用于该历元和该时段已获确认的场景。

```json
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"scenario.set","arguments":{"epoch":"2026-12-18T12:00:00Z","startUtc":"2026-12-18T15:53:00Z","stopUtc":"2026-12-18T16:11:00Z"}}}
```

该时段从历元后第 233 分钟至第 251 分钟，游标定位到第 233 分钟。也可成对传 `startTai`、`stopTai` 或 `startMinutes`、`stopMinutes`。以 [控制协议](control-protocol.md) 的时间定义为准。重读精确 TAI 起止，重算受影响视图，再预览报告。只读会话可使用各查询允许的临时范围。

### 按距离变化率分轨

同一 TAI 时刻在地固系计算相对速度沿视线的投影。正数表示远离，负数表示接近，单位 km/s。访问和报告可传 `"constraints":[{"type":"rangeRate","maxKmS":0},"los"]` 筛选接近段，视线遮挡单独指定。下界 `minKmS` 与上界 `maxKmS` 至少给一个，必须有限、非逆序，包含等号。轨道 `filters` 对应用 `minRangeRateKmS`、`maxRangeRateKmS`。零值有效，省略未用的限值。

可写会话中，经用户授权后再编辑。先用 `timeline.list` 读取已有定义，从 `object.list` 取得对象编号。`timeline.set` 以名称创建或完整替换一个视图，保留希望继续使用的行和显示设置。仅在明确要求删除时用 `timeline.remove`。这些操作只改变会话内存。`access.settings` 修改全场景的采样步长和边界细化容差，均为 TAI 秒。随后用 `timeline.compute` 重算，按每轨 `stateContext.access.constraints` 与 `contextSha256` 预览报告。只读会话可以重算已保存的视图。

## 跨平台接入

在仓库根目录执行 `cargo build --locked --release -p stkcraft-cli`。将客户端的 `command` 设为 `target/release` 下可执行文件的绝对路径。Windows 的文件名是 `stkcraft-cli.exe`，其他原生平台为 `stkcraft-cli`。参数逐项传给进程，含空格的路径保持为一个参数。以下是支持 `mcpServers` 的宿主的配置示例。换成实际路径，或在 PATH 中使用已构建的程序。

```json
{
  "mcpServers": {
    "stkcraft": {
      "command": "stkcraft-cli",
      "args": ["mcp", "--read-only", "--project", "mission.stkcraft"]
    }
  }
}
```

如果工程保存了日表摘要，在 `args` 末尾追加 `"--eop-file", "finals2000A.all"`，使用实际快照路径。启动时重用引擎的摘要校验并沿用预测许可。未固定日表的工程拒绝此参数。文件不匹配时进程在接收请求前退出。不传文件仍可检查视图，所需日表未加载时相关计算会报错。客户端不能调用 `eop.load`，也不能换表或开启预测。用 `eop.at` 检查指定时刻的极移和 UT1 标志，用 `object.state` 指定对象、时刻和参考系。一个时刻的质量标志不能代表整个区间。

### 核对对象能力

调用 `knowledge.skill`，参数为 `{"id":"Facility","includeSchemas":true}`。先检查状态，只有可用类型才列出操作。每项命令的 `inputSchema` 直接来自引擎，必填条件按具体命令读取，条件依赖还要看约束。对象属性汇总了多个操作的输入。仅调用与当前 `tools/list` 交集中的获准方法，目录本身不授予执行权限。

可编辑实例包含卫星、设施、目标、传感器、星座和链路。场景是容器，可见性是计算。区域目标为规划项。覆盖、行星和恒星为占位项。天体目录和星空显示不提供对应实例的编辑能力。传感器状态继承挂载对象，星下点查询支持场址与地球卫星。场址高度为相对于属主参考椭球的 km。可见性时间偏移为 TAI 分钟，步长与细化容差为秒。实际实例属性由引擎 `object.info` 提供，需核对当前入口是否开放。

### 核对地固系姿态

`eop.at` 的可选参数 `rotation` 取 `mission` 或 `compare`。省略时保持原有返回。时间参数 `minutes` 为历元后 TAI 分钟，也可以只给 `epoch`。先查 `{"minutes":0,"rotation":"mission"}`，检查 `earthFixed.comparisonAvailable`。常量、零默认及预测标志沿用原有地球定向记录。确认数据质量后再解释差异。

- `earthFixed.mission` 取工程指定的旋转。分别读两组结果的 `model`。旧工程默认使用 P03 岁差、四项近似章动和视恒星时。矩阵 `icrfToFixed` 按行存储，左乘地心 ICRF 列向量。`poleRaRad` 和 `poleDecRad` 是地固 Z 轴在地心惯性系的赤经、赤纬，含极移。`rotationFromNodeRad` 绕地固 Z 正向，从惯性 Z 叉乘地固 Z 所得的节点量到地固 X。共极时赤经和节点角为空。
- `compare` 增加 `earthFixed.comparison` 和主旋转角 `earthFixed.separationRad`。CIO 一侧使用 IERS 2010 第 5 章的 IAU 2006/2000A_R06 截断级数，限定 J2000.0 前后各一 TT 儒略世纪并受 UTC 数据可用性约束。`cipX`、`cipY` 是无量纲方向余弦。CIO、TIO 定位角与地球旋转角均为弧度。两条路径采用同一 UT1 和极移，未加入观测 dX、dY、日内潮汐或地固框架实现间的改正。夹角只反映模型差异。在 CIO 工程里，对照项为 P03。查询本身不改变任务模型。
- [STK 的 Earth Fixed Frame](https://help.agi.com/stk/12.9.0/Subsystems/dataProviders/Content/html/dataProviders/Earth_Fixed_Frame.htm) 另列 J2000 与 ICRF 的轴系差。本接口的 `separationRad` 比较同一输入轴系下的两种地固旋转。请将这两项分开报告。
- 宿主可在 `stkcraft`、`stkcraft-cli mcp` 或 `stkcraft-server` 启动时传 `--iers-cio-dir <目录>`。Rust 可调用 `Engine::bind_cio_directory` 或向 `Engine::bind_cio_tables` 提供按表序排列的字节。后者也适用于 WASM。命令不能指定文件。程序不会下载数据。缺表时对照请求和 CIO 工程的 `--eop-file` 绑定失败，目录内文件异常时启动失败。重新绑定失败保留原有已验证表。
- [IERS 数值文件快照](https://github.com/CS-SI/Orekit/tree/13.1/src/main/resources/assets/org/orekit/IERS-conventions/2010)按原始字节核验，每份上限 192 KiB。请保留行尾与空格，文件不随库分发。

| 文件 / File | SHA-256 |
| --- | --- |
| `tab5.2a.txt` | `19549252df9eb77c8237dbf5b749de82b7fd7713a8b60b35371538cd36b6aa1d` |
| `tab5.2b.txt` | `1f17a3a6ad0b468705b3323bfe72d0320ce996798ec7cba0cdde4405d88f14d9` |
| `tab5.2d.txt` | `fe94c83e1ef6f92b15b3f007779ae70c0984c06ee45d5511b4c821ee9a0ecded` |

在 `object.state`、`access.compute`、`report.preview` 和 `timeline.compute` 的各轨结果中，查看 `stateContext.dailyEop`。配置了日表时，`loaded` 表示已绑定文件，`used` 表示本次计算依赖日表。地固站间几何和纯天球轴转换可以返回 `used=false`，此时预测字段缺省。跨地固和天球轴的状态需用日表，跟踪卫星的传感器也可能引入此依赖。若 `used=true`，检查 `supportStartTai` 至 `supportStopTai` 的极移和 UT1 预测标志。两个时刻按 `seconds` 和 `nanoseconds` 存储，以 2000-01-01T00:00:00 UTC 为原点。中心差分将分析区间向两端各扩展 0.5 秒。升级后重新计算带日表的结果，再向预览传入新的 `expectedContextSha256`。

[stdio 传输](https://modelcontextprotocol.io/specification/2025-06-18/basic/transports)按行收发 UTF-8 JSON，日志与协议流分离。单行超过 8 MiB 时丢弃到行尾，超过 16 MiB 时终止会话以限制工作量。浏览器 WASM 不启动本机子进程，需要由宿主提供通信通道。

### 复核场景图

调用 `eop.at`，传入与[项目渲染](cli.md)相同的 `minutes`。检查 PNG 的 `STKCraft.EOP` 文本块或控制通道 `ui.screenshot` 返回的 `result.orientation`。在 MCP 结果中核对同名字段。保留原有 `eop` 和 `epochUtc`。只读 MCP 无写图权限。

- `epochTai` 的秒和纳秒、`eopSource`、`xpArcsec`、`ypArcsec`、`ut1MinusUtcS` 与 `accuracy`。
- 使用日表时，`dailyEop` 给出产品、公告、插值模型、SHA-256 和许可，`quality` 给出 UTC 修正儒略日节点、极移与 UT1 预测标记。常量或零默认时两项均为空。
- 此记录只描述画面时刻的地球定向。图片可能经工具转码或修改，缺少记录时无法用图片复核。对象位置和轨迹仍须核对各自输入。

### 中心挂载传感器

`sensor.pointing` 是只读查询。传入传感器 `name` 和可选的历元后 TAI `minutes`，缺省使用播放头。返回 `epochTai`、`axesModel` 以及地固系无量纲单位向量 `boresight`、`width`、`height`。后两者满足 height × width = boresight。跟踪目标与视轴共线时无需横滚即可判断轴上可见性。跟踪垂直于当地水平面且无方位参考时，`rollDefined=false`，横纵向量均为 null，无法确定的偏轴矩形约束会报错。重合目标没有方向，查询失败。状态和视场仅支持地球属主的这条查询路径。

固定与跟踪使用 `local-az-el-v1`。地球卫星的中心挂载可在 `object.create.sensor` 或 `sensor.set` 中把 `boresight` 设为下表中的模式，省略目标和角度。两者的 `axesModel` 均为 `geocentric-nadir-velocity-v1`。

| 模式 | 位置求导所在系 | 高轴 +X |
|---|---|---|
| `nadirEci` | `icrf` | 惯性速度向垂直于地心半径的平面投影 |
| `nadirEcf` | `ecef` | 地固坐标速度在同一平面的投影，包含地球自转影响 |

视轴 +Z 指向地心，宽轴 +Y 为 +Z × +X。方向归一化。零半径、零速度及径向运动无法定义这套轴。输出向量始终在 ECEF 中表达。检查 `stateContext.pointing.boresight` 中的 `velocityFrame` 和 `velocityTimeScale`（TAI）。两种下视均为计算模型，不代表实测姿态。固定仰角 −90° 沿当地椭球法线向下。修改后须重算窗口。

`stateContext.pointing` 标明视场与指向输入，`sources[0]` 标明传感器和挂载位置来源，跟踪时 `sources[1]` 标明目标，含实际 OEM 样本依据。方位从北向东，固定正下视也用给定方位定宽度轴。指向查询不判断遮挡和站址限制。使用 `access.compute` 计算窗口。含传感器或显式矩形的旧访问摘要须重算。

OEM 星载传感器采用中心挂载，保留独立的 `objectId`。挂载卫星提供 `positionSourceId`、位置、速度、属主和插值依据。`object.state` 和轨道报告只查位置状态，不需要计算指向。连续分析核对挂载卫星的可用区段，访问计算还核对跟踪目标。即使网格全部命中有效节点，也不能跨过不支持的区间。

在已授权的可写会话中，用 `object.create.sensor` 创建，用 `sensor.set` 改视场或指向。从 `object.list` 选择 `parent`。跟踪时将 `boresight` 设为 `tracking`，传入真实 `target`。保存分析时记录指向和视场定义。改指后重算访问。上述操作只改变内存，原项目文件保持不变。

### WGS84 位置与速度航向

只读会话中调用 `object.subpoint`，传入 `{"name":"ISS","minutes":720,"kinematics":true}` 查询单点。调用 `report.preview`，传入 `{"kind":"lla","target":"ISS","format":"csv","sampleSeconds":240}` 查询分析期序列。传感器查询宿主位置时须开启 `kinematics:true`。先检查 `stateContext.lla` 与预报标志，再解释地固速度方向和 WGS84 法线垂足。接口与界面共用[单位、数据源限制和导出检查](runtime-and-data-services.md)。

先读 `epochTai`、`longitudeDefined` 和 `stateContext.geodetic`。按 `formulas` 中的 ID 调用 `knowledge.search`，逐项与 `formula.evidence.scopedProof` 的 `formulaId`、`inputsSha256` 比对。对象 Skill 列出可能用到的公式，实际投影以此次返回为准。摘要不符或证据缺失时按未验证处理。`unproved` 表示完整算法尚未获证。

### 笛卡尔轨迹

只读 `propagate.track` 通过 `sampleSeconds` 选择位置与速度序列。适用于地球上的站点和目标、地球中心 OEM、TLE 及其中心挂载传感器。省略边界时使用场景分析时段。要检查分轨的一段窗口，把 `windows[i].startMinutes` 和 `endMinutes` 分别传给 `fromMinutes` 和 `toMinutes`。两个边界都是相对场景历元的有符号 TAI 分钟。请求不会移动回放游标。

```json
{"name":"ISS","frame":"ecef","fromMinutes":233,"toMinutes":251,"sampleSeconds":37}
```

- 采用地心原点，默认 `icrf`，也可指定 `j2000`、`gcrf`、`ecef`、`itrf`、`fixed`、`tod`、`mod`、`teme`。每个点返回 `minutes`、精确 `epochTai`、`positionKm` 与 `velocityKmS`。速度是所选坐标系中位置对 TAI 秒的导数。显示单位不影响这两个向量。
- 与 `report.preview` 的 `orbit` 共用网格。允许 1 纳秒至 86400 秒步长，正跨度最多 7 天，两端计入 10000 点上限。STKCraft 保留不足一步的尾段，示例得到 31 点，最后一步为 7 秒。拼接时按 `epochTai` 去掉重复端点。无法精确表示默认边界、时刻不递增或数据缺失时整次失败。
- 检查 `stateContext.track`、`sources` 和 `dailyEop`。每个 OEM 点的 `oemSample` 记录从零开始的段号、窗口起点、长度以及插值来源。单节点表示直接取样。未声明插值且未明确选择模型时，连续轨迹会失败，即使步长恰好落在节点上。
- 兼容模式只传 `name` 和可选的 `minutes`、`step`，后二者均为 TAI 分钟。它从场景历元开始按显示单位给出 ICRF 位置，末步不补齐，见 `stateContext.track.lastSampleMinutes` 和 `positionUnit`。两种参数不能混用。

### 访问计算的证据

- `access.compute` 与 `timeline.compute` 的每条轨道分别返回 `stateContext.access.geometry`。其中 `formulas` 仅列实际调用的大地坐标反解、局部角度、变化率、视线或传感器几何。按 ID 查询 `knowledge.search` 并核对 `inputsSha256`。求解摘要包含这组证据。固定与自适应模式的旧摘要均须重算，重算后使用每条轨道自己的 `contextSha256`。
- `stationRateTests` 是固定站端的自适应探测次数。此过程内部也计算距离变化率。`rangeRateFilterTests` 才是为显式距离变化率筛选求值的次数，同一采样点的多条限制复用一次求值。重合端点记录在 `coincidentProbes`，跳过方向与视线判断。传感器以实际指向模式为准。
- `stateContext.aer.geometry` 单列报告采样。角度、速率和汇总使用相同的站心几何，空窗口没有报告公式。外部提供的窗口不生成求解证据。导出注释 `phase=access` 与 `phase=aer` 区分阶段。
- `search.completeness` 仍是 `unverified`。容差只约束已发现的交叉区间。分析边界截断不代表发生穿越，孤立切触无法证明正持续时间。公式证据不涵盖有限采样的漏检率。

### 短时过站

检查 `stateContext.access.timing` 的 `access-bracket-tai-v1`。访问摘要包含事件与证明引用。固定、自适应两种旧结果都需重算后再传 `expectedContextSha256`。每个事件包含以下信息。

- `start.tai` 和 `stop.tai` 分别列出两个采样端点与估计值的 TAI 时刻。以十进制整数解析 `widthNs` 和 `radiusNs`。`widthSeconds` 保留原浮点分钟差换算的秒数。`radiusNs` 取舍入后到较远端点的距离。分析期截断时为 null，导出注释写作 `clip`。
- `duration` 内的 `estimateNs`、`minNs`、`maxNs` 均为十进制字符串。截断端固定。上下界以对应切换落在各自区间内为前提，无法约束漏检或物理误差。
- 用 `knowledge.search` 核对 `timing.formulas`。探测到切换时引用 `access.event.bracket`，解出窗口时引用 `access.window.duration`，无窗口时两者均不引用。求解生成的访问和 AER 导出保留时间依据与逐窗注释。读取数值列时跳过 `#` 开头的行。

自适应 `access-v2` 的 `elevationSubdivisions` 是 `subdivisions` 中仅由固定地面端仰角变化率变号触发的次数。旧版自适应结果需重算后再传 `expectedContextSha256`。固定模式保留 `access-v1`。

几何和速率采样保留首尾。若无内部网格点，补取 TAI 中点。三个时刻无法区分则失败。检查 `stateContext.aer.minimumSamplesPerWindow`（3）。中点未必是峰值。

### 站心 AER 变化率

从 `timeline.compute` 的目标分轨取得 `from`、`to` 和 `stateContext.access.contextSha256`。沿用该轨的约束、采样搜索设置与分析区间，向 `report.preview` 传入 `kind: "aer"`、`series: "rates"` 及 `expectedContextSha256`。只读预览不接受文件路径。默认间隔为 60 个 TAI 秒。每个窗口单独从起点开始采样，包含精确终点。时间列 `minutes` 是相对场景历元的 TAI 分钟。

| samples 字段 | 单位 | 含义 |
|---|---|---|
| `azimuthRateDegS` | °/s | 从北顺时针为正 |
| `elevationRateDegS` | °/s | 仰角增加为正 |
| `rangeRateKmS` | km/s | 远离为正，接近为负 |

几何模型限定于地球固定站、地面目标或站载传感器作为起点。天顶和天底两个角速度返回 `null`，CSV 和 TXT 对应列留空。零距离拒绝计算。省略 `series` 或传入 `"geometry"` 可读取原几何量。两组数值使用相同的访问摘要。不可把几何距离变化率当成多普勒测量。

### 按过站窗口汇总 AER

沿用上一节的对象、访问约束、时段和摘要，将 `report.preview` 的 `series` 设为 `"summary"`。返回 `summaries`，一窗一行。零窗口返回空数组。缺源、过时摘要、无效输入和超出预算会使整次请求失败。写入会话可用 `report.generate` 生成 CSV 或 TXT。`report.chart` 不接受此模式。

| 字段 | 含义 |
|---|---|
| `window`、`startMinutes`、`stopMinutes` | 从 1 开始的序号和两个访问边界。所有 Minutes 字段均为自场景历元起的 TAI 分钟 |
| `minElevationDeg`、`maxElevationDeg`、`meanElevationDeg` | 仰角最小值、最大值及时间加权均值，单位为度 |
| `minRangeKm`、`maxRangeKm`、`meanRangeKm` | 斜距最小值、最大值及时间加权均值，单位为千米 |
| `minElevationMinutes`、`maxElevationMinutes`、`minRangeMinutes`、`maxRangeMinutes` | 四个极值分别发生的时刻，不能合并为同一事件 |

`sampleSeconds` 在此模式下限制初始积分步长。检查 `stateContext.aer` 中的 `maxPanelSeconds`、`refinementSeconds` 和 `evaluations`。只有检测到的变号区间受细化宽度约束。有限采样仍可能遗漏极值。参见[实现边界](mission-analysis-design.md#按窗口汇总站心仰角和斜距)。

### Rust 库

在已加载场景和数据源的引擎上，可以通过同一个快照直接取得有类型的状态。传入 `None` 使用场景分析时段。

```rust
use stkcraft_engine::{CartesianTrack, Engine, EngineError, Frame};

fn interval(engine: &Engine, name: &str, bounds: Option<(f64, f64)>) -> Result<CartesianTrack, EngineError> {
    engine.mission_snapshot().cartesian_track(name, Frame::Ecef, bounds, 37.0)
}
```

其他工程可用 Cargo 路径或 Git 依赖引用 `stkcraft-engine` 和 `stkcraft-mcp`。直接计算时调用 `Engine::execute`。需要协议时，向 [serve](../crates/mcp/src/lib.rs) 传入已经加载数据的同一个引擎、权限、输入流和输出流。函数阻塞到 EOF，返回已发送的响应数。调用方负责流的生命周期、超时和写权限。写入响应失败时已执行的命令不会自动回滚。

```rust
use stkcraft_mcp::{Access, serve};
use stkcraft_engine::Engine;

fn session(engine: &mut Engine) -> std::io::Result<usize> {
    serve(engine, Access::ReadOnly, std::io::stdin().lock(), std::io::stdout().lock())
}
```

### Skill 与资源

[仓库工作流](../.agents/skills/stkcraft/SKILL.md)可由 [Codex](https://learn.chatgpt.com/docs/build-skills) 在仓库中发现。输入 `$stkcraft 检查已保存的时间轴，按站点复算窗口并标明预测值`。跨项目使用可将整个 `stkcraft` 技能目录复制到用户级 `.agents/skills/`。这不会自动配置 MCP 服务器。

通过 [MCP 资源接口](https://modelcontextprotocol.io/specification/2025-06-18/server/resources)调用 `resources/list` 和 `resources/read`。返回的 15 个只读资源包括系统页 `stkcraft://knowledge/system`、工作流 `stkcraft://skills/stkcraft`、索引 `stkcraft://skills/index` 和 12 个由知识包生成的对象卡，例如 `stkcraft://skills/skill.satellite`。仅接受清单中的精确 URI。对象卡描述引擎能力，当前可调用的工具以 `tools/list` 为准。详见[重放记录](superpowers/plans/2026-12-21-mission-foundations.md)。下文保留尚未实现的设计目标，包括桥接模式、工具前缀和远程接口。

## 设计基线

`stkcraft-cli mcp` 把 STKCraft 的命令注册表暴露为 MCP（Model Context Protocol）server，让 Agent 在一次会话里建场景、传播轨道、算访问、出报告、截图核对。本文是 V0.1.0 设计基线，不是已实现代码；行为、schema 与上限都是 `target`。控制通道见 [control-protocol.md](control-protocol.md)，命令行见 [cli.md](cli.md)，命令模型见 [architecture.md](architecture.md#命令与自动化)。

MCP server 是"投影"而不是第二套实现：每个工具最终转换成一条命令或一个控制通道方法，参数与结果沿用同一 schema。因此 MCP 与 CLI、控制通道的行为差异只在传输与生命周期。

## 设计约定

MCP 是"给 Agent 用的窄接口"，不是第二个 API 面。由此有几条固定约定：

- **工具是命令的包装，不是新语义。** 每个工具的输入都映射到一条已注册命令或一个控制通道方法；工具的默认值与命令默认值相同。工具名以 `stkcraft_` 前缀避免与同客户端上的其他 server 冲突，一个工具只做一件事，不用一个巨型 `do` 工具覆盖全部操作。
- **结果是一条文本内容。** `tools/call` 的返回统一为 `content: [{type: "text", text: "<JSON>"}]`，文本是结果的 JSON 序列化。这样既保留结构化字段，又兼容只显示文本的客户端；错误时 `isError: true`，文本开头是控制通道错误码（如 `invalid_params: ...`），便于日志检索。
- **参数用显式字段。** 时间参数接受 ISO 8601 或 UTCG 字符串，也可给 `{"tai": 秒}`；角度字段以 `Deg` 结尾，距离以 km 为单位（`Meters` 结尾的字段除外）；枚举值大小写固定。不接受"猜单位"，歧义一律 `-32602`。
- **大小有界。** 列表与采样默认分页或截断，并在结果里给出 `truncated` 与总数；Agent 应先 `list`/`get` 再决定是否拉全量，而不是一次请求整个星历。
- **写操作可归因。** 每个写工具的结果带 `path` 或 `id` 与 `dirty` 状态，Agent 可据此判断是否需要保存。
- **版本显式。** `initialize` 的 `serverInfo` 与 `resources/read stkcraft://commands` 暴露 `apiVersion`、`schemaVersion` 与命令目录；客户端据此选择工具，而不是假定所有版本行为相同。

这些约定与 CLI 的 `--json` 字段、控制通道的 `result` 字段一致，因此同一段 Agent 逻辑可以在三种传输间切换。

## 传输

| 项 | V0.1.0 规格 |
|---|---|
| 传输 | stdio：stdin 读请求、stdout 写响应；stderr 只写日志 |
| 协议 | JSON-RPC 2.0；每条消息一个 JSON 对象，一行一条（换行分隔），UTF-8 |
| MCP 版本 | 本机 `2025-11-25`，各端共用 `2025-06-18`、`2025-03-26`、`2024-11-05`。未识别版本协商到 `2025-06-18`。 |
| 消息上限 | 请求 8 MiB，响应 64 MiB；超出回 JSON-RPC `-32603` 并在 stderr 记录 |
| 生命周期 | `initialize` → `notifications/initialized` → 正常请求；`shutdown` → `exit` |
| 能力 | `tools`、`resources`，本机可按上文协商 `tasks` |
| 并发 | 同一会话内请求串行处理（引擎是单写者）；不同进程互不影响 |
| 超时 | headless 模式不设单请求超时；bridge 模式受控制通道 60 s 单请求超时约束 |

模式有两种：

| 模式 | 启动方式 | 驱动对象 | 认证 |
|---|---|---|---|
| headless | `stkcraft-cli mcp --project mission.stkcraft`（不给 `--project` 则空会话） | 进程内的无头会话 | 无（进程边界） |
| bridge | `stkcraft-cli mcp --bridge 127.0.0.1:9876` | 已用 `--control 9876` 启动的桌面应用 | 自动读取控制通道 token 文件，也可用 `--token-file` |

两种模式的工具、参数与结果一致；bridge 模式多出的语义是"操作已打开的应用"——界面会随命令更新，`stkcraft_screenshot` 抓的是真实窗口。启动失败（文件打不开、端口连不上、token 读不到）在 stderr 说明原因并以非 0 退出，不会以半可用状态开始服务。

server 在 `initialize` 的 `serverInfo` 中报告 `name: "stkcraft"`、`version`、`apiVersion`、`schemaVersion`、EOP 与闰秒表版本，客户端可据此判断能力。

## 工具

20 个工具覆盖会话、对象、传播、访问、报告、截图、通用命令、用户资料库、AI 助手、知识包、公式库与对象 skills。所有工具的输入都是 JSON 对象；未知字段是 JSON-RPC `-32602` 错误并列出可接受字段（严格参数，避免拼写错误被忽略）。资料库工具只读或只改索引（不改用户文件）；AI 工具默认关闭、必须事先同意，且只返回回答与建议，不执行命令。

| 工具 | 用途 | 只读 |
|---|---|---|
| `stkcraft_scenario` | 新建/打开/保存/查看场景 | `new`/`open`/`save` 为写，`info`/`inspect` 为读 |
| `stkcraft_object` | 对象树增删改查 | `create`/`set`/`delete` 为写，`list`/`get` 为读 |
| `stkcraft_propagate` | 计算星历 | 读（不改场景） |
| `stkcraft_access` | 计算访问区间 | 读；`store: true` 写入场景时为写 |
| `stkcraft_report` | 生成报告表格 | 读 |
| `stkcraft_screenshot` | 窗口截图或无头渲染 | 读（不修改场景，可能写文件） |
| `stkcraft_execute` | 执行任意命令 | 取决于命令的 `readOnly` 标志 |
| `stkcraft_standards_import` | 导入用户资料（PDF/文本/XML/KVN/JSON Schema） | 写（仅索引与元数据，不改用户文件） |
| `stkcraft_standards_list` | 列出资料库条目元数据 | 读 |
| `stkcraft_standards_search` | 本地全文检索 | 读 |
| `stkcraft_standards_get` | 取单个条目的元数据/文本块 | 读 |
| `stkcraft_standards_provenance` | 生成/校验引用（文档号+版本+哈希+页码） | 读 |
| `stkcraft_ai_status` | AI 状态、consent、用量与限额 | 读 |
| `stkcraft_ai_ask` | 基于资料库与场景摘要提问 | 读场景；会访问网络（openWorldHint: true） |
| `stkcraft_knowledge_search` | 在系统知识包中检索命令/对象/skill/公式/文档 | 读（无副作用、不联网） |
| `stkcraft_knowledge_get` | 取知识包单个条目 | 读（无副作用） |
| `stkcraft_mathlib_lookup` | 按 formulaId 查 FormulaSpec 与出处 | 读（不执行公式） |
| `stkcraft_mathlib_cite` | 生成/校验公式引用 | 读（无副作用） |
| `stkcraft_skill_list` | 列出对象 skills | 读（无副作用） |
| `stkcraft_skill_get` | 取对象 skill 详情 | 读（无副作用） |

### stkcraft_scenario

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `action` | 枚举 `new`/`open`/`save`/`info`/`inspect` | 是 | 动作 |
| `name` | 字符串（≤ 128） | `new` 可选 | 场景名 |
| `path` | 字符串 | `open`/`save` 需要 | `.stkcraft` 路径；`save` 缺省用当前路径 |
| `epoch` / `start` / `stop` | 时间字符串 | 可选 | 时间设置 |
| `step` | 数字（秒） | 可选 | 步长 |
| `centralBody` | 字符串 | 可选 | 默认 Earth |
| `includeView` | 布尔 | 可选 | `inspect` 是否包含视图状态 |

返回：`scenario`（名称、中央天体、时间范围、步长、对象数、`dirty`）、`objects`（树，`inspect` 时含属性摘要）、`warnings`。写动作返回 `path` 与 `savedAtTai`（`save`）。

示例：

```json
{"name":"stkcraft_scenario","arguments":{"action":"new","name":"demo","epoch":"2026-11-08T00:00:00Z","stop":"2026-11-09T00:00:00Z","step":60}}
```

### stkcraft_object

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `action` | 枚举 `create`/`list`/`get`/`set`/`delete` | 是 | 动作 |
| `type` | 枚举 `satellite`/`facility`/`target`/`areaTarget`/`planet`/`star`/`sensor` | `create` 需要 | 对象类型 |
| `name` | 字符串 | `create` 需要 | 同级唯一 |
| `parent` | 路径 | 可选 | 缺省为 Scenario；创建 Sensor 时必填 |
| `path` | 路径 | `get`/`set`/`delete` 需要 | 形如 `Scenario/Sat1/Sensor1` |
| `props` | 对象 | 可选 | 属性，按对象 schema 校验（轨道、大地坐标、视场等） |
| `recursive` / `limit` | 布尔 / 整数 | 可选 | `list` 用；`limit` 默认 1,000、上限 10,000 |
| `cascade` | 布尔 | 可选 | `delete` 是否级联删除子对象，默认 false |

返回：`object`（`path`、`type`、`id`、`props`）或 `objects` 列表、`count`。示例：

```json
{"name":"stkcraft_object","arguments":{"action":"create","type":"satellite","name":"Sat1","props":{"propagator":"SGP4","tle":["1 25544U ...","2 25544 ..."]}}}
```

### stkcraft_propagate

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `object` | 路径 | 是 | 目标对象（卫星） |
| `propagator` | 枚举 `TwoBody`/`J2`/`J4`/`SGP4`/`HPOP` | 否 | 缺省用对象自身配置 |
| `start` / `stop` | 时间字符串 | 否 | 缺省取场景范围 |
| `stepSec` | 数字 | 否 | 采样步长，缺省用场景步长 |
| `frame` | 枚举 `ICRF`/`ITRF` | 否 | 输出帧，默认 ICRF |
| `forces` | 对象 | 否 | HPOP 力模型：`drag`、`srp`、`thirdBody`、`gravityDegree` |
| `includeSamples` | 布尔 | 否 | 是否内联采样数组；默认只给首末状态与统计 |

返回：`ephemeris`（`object`、`frame`、`start`、`stop`、`step`、`sampleCount`、`first`/`last` 状态、`samples`（可选））、`metadata`（传播器、力模型、积分器、容差）。采样数上限 5,000,000，内联返回上限 100,000 点，超出建议改用 `stkcraft_execute` 调导出命令。

示例（不内联采样）：

```json
{"name":"stkcraft_propagate","arguments":{"object":"Scenario/Sat1","propagator":"HPOP","start":"2026-11-08T00:00:00Z","stop":"2026-11-09T00:00:00Z","stepSec":60,"forces":{"drag":true,"srp":true,"thirdBody":true,"gravityDegree":8},"includeSamples":false}}
```

### stkcraft_access

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `from` / `to` | 路径 | 是 | 两端对象 |
| `constraints` | 对象 | 是 | `minElevationDeg`、`maxElevationDeg`、`maxRangeKm`、`maxRangeRateKmS`、`minSolarElevationDeg`、`los`（布尔，椭球遮挡） |
| `start` / `stop` | 时间字符串 | 否 | 缺省取场景范围 |
| `sampling` | 对象 | 否 | `stepSec`（默认 30）、`eventToleranceMs`（默认 1） |
| `store` | 布尔 | 否 | 是否把结果写入场景（默认 false） |

返回：`access`（`id`、`intervalCount`、`totalDurationSec`、`intervals` 数组，每项 `start`/`stop`）、`metadata`（帧、约束集、EOP 版本、求解器）。`store: true` 时返回的 `id` 可在后续报告与资源中引用。示例：

```json
{"name":"stkcraft_access","arguments":{"from":"Scenario/GroundStation","to":"Scenario/Sat1","constraints":{"minElevationDeg":10,"los":true},"start":"2026-11-08T00:00:00Z","stop":"2026-11-09T00:00:00Z","store":true}}
```

### stkcraft_report

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `type` | 枚举 `object`/`orbit`/`access` | 是 | 报告类型 |
| `target` | 路径 | `object`/`orbit` 需要 | 对象 |
| `accessId` | 字符串 | `access` 需要其一 | 引用已保存访问 |
| `from` / `to` / `constraints` | 同 `stkcraft_access` | `access` 另一路径 | 现算访问再出报告 |
| `format` | 枚举 `json`/`csv`/`txt` | 否 | 默认 `json` |
| `rowLimit` | 整数 | 否 | 默认 10,000、上限 100,000 |

返回：`report`（`id`、`columns`、`rows`、`rowCount`、`truncated`）；`format: csv` 时 `rows` 为 CSV 文本。`stkcraft_report` 只在内存生成，不写文件；需要文件时用 `stkcraft_execute` 调 `report.export`。

示例：

```json
{"name":"stkcraft_report","arguments":{"type":"orbit","target":"Scenario/Sat1","format":"csv","rowLimit":5000}}
```

### stkcraft_screenshot

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `mode` | 枚举 `window`/`render` | 否 | 默认 `window`；headless 模式只支持 `render` |
| `path` | 字符串 | 否 | PNG 输出路径；省略时内联返回 base64 |
| `width` / `height` | 整数 | 否 | 渲染尺寸，默认 1600×900，上限 8192×8192 |
| `time` | 时间字符串 | 否 | 渲染时刻，缺省当前时间 |
| `camera` | 字符串 | 否 | 相机预设或对象路径（追踪） |
| `background` | 枚举 `dark`/`white`/`#rrggbb` | 否 | 背景 |

返回：`path`、`width`、`height`、`bytes`、`fallback`（`gpu`/`cpu`）；无 `path` 时返回 `pngBase64`。示例：

```json
{"name":"stkcraft_screenshot","arguments":{"mode":"render","path":"C:/tmp/stkcraft-3d.png","width":1920,"height":1080,"time":"2026-11-08T06:00:00Z"}}
```

### stkcraft_execute

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `command` | 字符串 | 是 | 命令 id（`engine.commands` 返回的任何 id） |
| `params` | 对象 | 否 | 命令参数，原样交给命令 schema 校验 |
| `wait` | 布尔 | 否 | 长命令是否等待完成，默认 true |

返回：`command`、`result`（命令结果）。这是覆盖所有 UI/自动化命令的通用入口，例如时间控制、报告导出、场景保存；等价于控制通道的 `engine.execute`。示例：

```json
{"name":"stkcraft_execute","arguments":{"command":"time.set","params":{"utc":"2026-11-08T06:00:00Z"}}}
```

### stkcraft_standards_import

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `path` | 字符串 | 是 | 绝对路径（目录或单文件），只读挂载，不改原文件 |
| `recursive` | 布尔 | 否 | 目录递归，默认 true |
| `limit` | 整数 | 否 | 单次 ≤ 200 个文件、≤ 512 MiB，超出回 `limit_exceeded` |
| `tags` | 字符串数组 | 否 | 用户标签，写入元数据 |

返回：`imported`、`skipped`（`[{path, reason}]`）、`errors`、`libraryVersion`、`durationMs`。扫描件 PDF 回 `no-text-layer` 并跳过，不做 OCR。示例：`{"name":"stkcraft_standards_import","arguments":{"path":"/home/user/standards","recursive":true}}`。

### stkcraft_standards_list

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `type` | 枚举 `pdf`/`text`/`xml`/`kvn`/`json` | 否 | 格式过滤 |
| `tags` | 字符串数组 | 否 | 标签过滤 |
| `limit` / `cursor` | 整数 / 字符串 | 否 | `limit` 默认 50、上限 200；`cursor` 用于翻页 |

返回：`documents`（docId、title、docNumber、version、format、bytes、pages、sha256、license、textLayer、importedAt）、`nextCursor`、`count`。只返回元数据，不返回正文。

### stkcraft_standards_search

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `query` | 字符串（≤ 512） | 是 | 检索词；中英文混合按本地分词 |
| `topK` | 整数 | 否 | 默认 8、上限 20 |
| `filters` | 对象 | 否 | `type`、`docNumber`、`version`、`license` |

返回：`hits`（docId、score、snippet ≤ 512 字符、page、version、sha256）、`tookMs`。检索只读本地索引，不联网、不外发。

### stkcraft_standards_get

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `documentId` | 字符串 | 是 | 资料库 docId |
| `includeText` | 布尔 | 否 | 默认 false；为 true 时返回文本块（总 ≤ 64 KiB） |
| `pageFrom` / `pageTo` | 整数 | 否 | 页码范围（PDF） |

返回：`document`（元数据）、`chunks`（`[{page, text}]`，仅 includeText 时）、`provenance`。

### stkcraft_standards_provenance

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `documentId` | 字符串 | 二选一 | 资料条目 |
| `reportId` | 字符串 | 二选一 | 已生成的报告 |

返回：`refs`（`[{documentId, docNumber, version, page, sha256, license}]`）。引用在 MCP 结果与报告中的统一格式：

```text
[doc 502.0-B-3 v3, p.41, sha256:ab12cd34ef56]
```

文档不存在回 `isError` `not_found`；文档被替换导致哈希不匹配回 `citation_missing`，不冒充有效引用。

### stkcraft_ai_status

无参数。返回：`enabled`、`consented`、`provider`、`endpointHost`、`model`、`usage`（requestsToday、tokensMonth、costEstimate）、`limits`、`lastError`。不返回 key，不返回完整端点路径。AI 默认关闭，因此新会话通常返回 `enabled: false`。

### stkcraft_ai_ask

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `question` | 字符串（1–4,000） | 是 | 问题 |
| `includeScene` | 布尔 | 否 | 是否附带场景摘要，默认 false |
| `documentIds` | 字符串数组 | 否 | 限定检索的资料条目（≤ 16） |
| `topK` | 整数 | 否 | 检索片段数，默认 4、上限 8 |
| `maxTokens` | 整数 | 否 | 输出上限，默认 800、上限 2,000 |

返回：`answer`（≤ 32 KiB）、`citations`（文档号、版本、页码、SHA-256、标题）、`suggestions`（命令建议：`command`、`params`、`reason`、`citations`）、`usage`、`degraded`。

- **consent 前置。** 未同意时返回 `isError` `consent_required`，并提示用本机 UI/CLI 完成同意（MCP 不提供同意工具，避免 Agent 自行扩权）。
- **只建议不执行。** `suggestions` 是数据，客户端必须让用户确认后自行调用 `stkcraft_execute`；server 不会因为建议而执行任何命令、改场景或下载。
- **离线/无 key。** 返回 `isError` `provider_offline`，`content` 里附 `localHits`（本地检索结果）供降级展示；资料库与数值工具不受影响。
- **引用格式。** 与 `stkcraft_standards_provenance` 相同；无证据时回答必须写明"资料库中没有找到依据"，不编造引用。

### stkcraft_knowledge_search

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `query` | 字符串（≤ 512） | 是 | 检索词 |
| `section` | 枚举 `commands`/`objects`/`skills`/`formulas`/`docs` | 否 | 限定知识包分区 |
| `topK` | 整数 | 否 | 默认 10、上限 50 |

返回：`hits`（kind、id、title、snippet、version）、`stale`（知识包版本与二进制不一致时为 true）、`knowledgeVersion`。本地只读检索，不联网、无副作用。

### stkcraft_knowledge_get

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `kind` | 枚举 `command`/`object`/`skill`/`formula`/`doc` | 是 | 条目类型 |
| `id` | 字符串 | 是 | 条目 id（命令 id、对象类型、skill id、formula id、文档号） |

返回：`entry`（详情、相关链接、version）、`stale`。不存在回 `isError` `not_found`。

### stkcraft_mathlib_lookup

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `formulaId` | 字符串 | 是 | 点分公式 id，如 `orbit.sgp4.initl` |

返回：`formula`（symbol、latex、inputs/outputs、units、assumptions、source、tests、usedBy、limits、version）。只读注册表，不执行公式、不做数值计算。示例：`{"name":"stkcraft_mathlib_lookup","arguments":{"formulaId":"orbit.sgp4.initl"}}`。

### stkcraft_mathlib_cite

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `formulaId` | 字符串 | 是 | 公式 id |

返回：`citations`（formulaId、source、version）。公式存在但无出处回 `isError` `citation_missing`；id 不存在回 `not_found`。

### stkcraft_skill_list

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `objectType` | 字符串 | 否 | 按对象类型过滤 |
| `limit` / `cursor` | 整数 / 字符串 | 否 | 默认 50、上限 100；分页 |

返回：`skills`（id、version、objectType、commandCount）、`count`。

### stkcraft_skill_get

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `skillId` | 字符串 | 二选一 | skill id |
| `objectType` | 字符串 | 二选一 | 对象类型（如 `Satellite`） |

返回：`skill`（properties、commands、constraints、examples、docs、formulas）、`version`。不存在回 `not_found`。

以上六个工具全部只读、无副作用、不联网（`openWorldHint: false`），AI 关闭时同样可用；它们是 AI 回答前"先读系统知识"的公开入口。

**工具注解。** 每个工具都带 `title` 与 MCP 的四个提示（`stkcraft_standards_import` 的 `destructiveHint` 为 false，它只改索引）：`readOnlyHint`（只读工具为 true）、`destructiveHint`（`object.delete`、`scenario.new` 等会覆盖状态的动作为 true）、`idempotentHint`（`info`/`get`/`list` 为 true）、`openWorldHint`（除 `stkcraft_ai_ask` 为 true 外全部为 false）；知识包/公式/skills 工具全部 `readOnlyHint: true` 且无副作用。客户端可据此让只读工具免确认执行。

**严格参数。** 未知参数是 `-32602` 错误，消息列出可接受字段；参数类型、范围、单位按命令 schema 校验。工具执行失败不是 JSON-RPC 错误，而是带 `isError: true` 的 `content` 文本结果，含错误码与可操作信息，会话保持可用；只有协议层问题才用 JSON-RPC 错误码：`-32700` 解析失败（不退出服务）、`-32600` 非法请求、`-32601` 方法不存在、`-32602` 参数非法、`-32603` 内部错误（panic 已被兜底）。

## 资源

资源提供"读快照"，不替代工具。URI 方案为 `stkcraft://`：

| URI | 内容 | MIME | 说明 |
|---|---|---|---|
| `stkcraft://scenario` | 场景摘要与完整对象树 | `application/json` | 等价于 `stkcraft_scenario` 的 `inspect`，只读 |
| `stkcraft://scenario/objects` | 扁平对象列表（路径、类型、id、属性摘要） | `application/json` | 便于 Agent 扫描路径 |
| `stkcraft://report/access/{accessId}` | 已保存访问的区间表 | `text/csv` | 行号、起止 UTC、持续秒数 |
| `stkcraft://commands` | 命令目录（id、label、menu、shortcut、params、enabled、readOnly） | `application/json` | 等价于 `engine.commands` |
| `stkcraft://standards` | 资料库条目元数据（docId、标题、文档号、版本、SHA-256、许可标记、页数、导入时间） | `application/json` | 只读；不含正文；支持 `?type=` 过滤 |
| `stkcraft://standards/{docId}` | 单个条目的元数据与 provenance（引用字段、文本层状态、页数） | `application/json` | 只读；`docId` 不存在回 `-32602` 并列出可用 id |
| `stkcraft://ai/status` | AI 状态（enabled、consented、provider、model、usage、limits） | `application/json` | 只读；不返回 key |
| `stkcraft://knowledge/system` | 知识包元信息与分区计数（knowledgeVersion、generatedAt、commands/objects/skills/formulas/documents） | `application/json` | 只读；供 AI 先读系统知识 |
| `stkcraft://skills/{object}` | 对象 skill（properties、commands、constraints、examples、formulas） | `application/json` | 只读；对象不存在回 `-32602` 并列出可用对象 |
| `stkcraft://mathlib/{formulaId}` | FormulaSpec 与出处（source、tests、usedBy） | `application/json` | 只读；无出处时 `citation_missing` 标注 |

资源列表与读取结果带 `ttlMs` 与 `cacheScope` 提示（会话级缓存，写命令后失效）。资源只读：不存在 `resources/write`，修改一律走工具。读一个不存在的 `accessId` 回 `-32602` 并在消息中列出可用 id。

## 会话与状态

**headless 模式**是一个独立进程：启动时打开 `--project`（或新建空场景），场景常驻内存，写操作立即生效，退出时未保存的修改丢失。它没有 UI，`stkcraft_screenshot` 只支持 `render` 模式；`stkcraft_execute` 里调用 `ui.screenshot` 会得到 `unsupported` 错误。

**bridge 模式**连接已运行的应用：工具看到的场景就是用户眼前的场景，写操作在返回前同步到界面（选择、时间、相机随之更新），`stkcraft_screenshot` 抓真实窗口。应用退出或断开时，后续工具调用返回 `isError`，server 保持运行但每个请求都失败并说明连接已断；重新启动应用后需要重启 bridge，token 也随应用重启而更换。

**场景替换。** `stkcraft_scenario {action:"new"}` 在 headless 会话里直接替换当前场景，并在结果中报告被丢弃的未保存修改（`discardedDirty: true`）；bridge 模式同样不弹对话框，语义一致。程序化调用不询问，这是"永不弹对话框"规则的直接结果。

**保存。** 只有 `stkcraft_scenario {action:"save"}` 或 `stkcraft_execute` 调 `scenario.save` 会写盘；没有自动保存、没有后台快照。保存是原子的，失败返回 `io_error`，磁盘上的旧文件保持完整。

**缓存与失效。** 资源读取带 `ttlMs`（默认 1,000 ms）与 `cacheScope: "session"`；任何写命令使会话版本号加一，资源与 `stkcraft://commands` 的 `enabled` 状态随之失效。客户端可在写操作后立即重读，不必等待超时。

**并发。** server 内请求串行处理，引擎是单写者；长计算（HPOP、大访问集）期间不会出现两个写命令交错。多个 MCP 客户端连接同一个 headless server 不在 V0.1.0 支持范围内：一个 server 对应一个 stdio 会话，需要并行就给每个客户端一个进程。

**重连。** 进程重启后没有会话恢复：客户端重新 `initialize`，重新读 `stkcraft://scenario` 或调 `stkcraft_scenario {action:"inspect"}` 获取状态。场景本身在磁盘上，不会因为 MCP 会话结束而丢失。

## 示例会话

一次完整的 Agent 会话（节选，省略 `jsonrpc` 与 `id` 的冗余字段；实际每条一行）：

```json
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"agent","version":"1.0"}}}
{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-06-18","capabilities":{"tools":{"listChanged":false},"resources":{"subscribe":false,"listChanged":false}},"serverInfo":{"name":"stkcraft","version":"0.1.0","apiVersion":2,"schemaVersion":1}}}
```

建场景：

```json
{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"stkcraft_scenario","arguments":{"action":"new","name":"demo","epoch":"2026-11-08T00:00:00Z","stop":"2026-11-09T00:00:00Z","step":60}}}
{"jsonrpc":"2.0","id":2,"result":{"content":[{"type":"text","text":"{\"scenario\":{\"name\":\"demo\",\"objectCount\":0,\"step\":60}}"}],"isError":false}}
```

加地面站与卫星：

```json
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"stkcraft_object","arguments":{"action":"create","type":"facility","name":"GroundStation","props":{"latitudeDeg":51.5,"longitudeDeg":-0.1,"altitudeM":0}}}}
{"jsonrpc":"2.0","id":3,"result":{"content":[{"type":"text","text":"{\"object\":{\"path\":\"Scenario/GroundStation\",\"type\":\"facility\"}}"}],"isError":false}}
```

算访问并出报告：

```json
{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"stkcraft_access","arguments":{"from":"Scenario/GroundStation","to":"Scenario/Sat1","constraints":{"minElevationDeg":10},"store":true}}}
{"jsonrpc":"2.0","id":4,"result":{"content":[{"type":"text","text":"{\"access\":{\"id\":\"acc-0001\",\"intervalCount\":5,\"totalDurationSec\":1873.4}}"}],"isError":false}}
{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"stkcraft_report","arguments":{"type":"access","accessId":"acc-0001","format":"json","rowLimit":1000}}}
{"jsonrpc":"2.0","id":5,"result":{"content":[{"type":"text","text":"{\"report\":{\"id\":\"rep-0001\",\"columns\":[\"#\",\"Start (UTCG)\",\"Stop (UTCG)\",\"Duration (s)\"],\"rowCount\":5,\"truncated\":false}}"}],"isError":false}}
```

截图与资源读取：

```json
{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"stkcraft_screenshot","arguments":{"mode":"render","path":"C:/tmp/access.png","width":1600,"height":900,"time":"2026-11-08T06:00:00Z"}}}
{"jsonrpc":"2.0","id":6,"result":{"content":[{"type":"text","text":"{\"path\":\"C:/tmp/access.png\",\"width\":1600,\"height\":900,\"bytes\":612004,\"fallback\":\"gpu\"}"}],"isError":false}}
{"jsonrpc":"2.0","id":7,"method":"resources/read","params":{"uri":"stkcraft://scenario"}}
{"jsonrpc":"2.0","id":7,"result":{"contents":[{"uri":"stkcraft://scenario","mimeType":"application/json","text":"{\"scenario\":{...},\"objects":[...]}"}]}}
```

资料库与 AI（用户已在本机完成 AI consent，MCP 不提供同意工具）：

```json
{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"stkcraft_standards_search","arguments":{"query":"OEM time system","topK":3}}}
{"jsonrpc":"2.0","id":8,"result":{"content":[{"type":"text","text":"{\"hits\":[{\"docId\":\"doc-0007\",\"score\":12.4,\"page\":41,\"version\":\"3\",\"sha256\":\"ab12cd34ef56\"}],\"tookMs\":23}"}],"isError":false}}
{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"stkcraft_ai_status","arguments":{}}}
{"jsonrpc":"2.0","id":9,"result":{"content":[{"type":"text","text":"{\"enabled\":true,\"consented\":true,\"provider\":\"deepseek\",\"model\":\"deepseek-chat\"}"}],"isError":false}}
{"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"stkcraft_ai_ask","arguments":{"question":"OEM 的时间标签用哪个时间系统？","topK":4,"maxTokens":800}}}
{"jsonrpc":"2.0","id":10,"result":{"content":[{"type":"text","text":"{\"answer\":\"OEM 使用 CCSDS 时间码……\",\"citations\":[{\"documentId\":\"doc-0007\",\"docNumber\":\"502.0-B-3\",\"version\":\"3\",\"page\":41,\"sha256\":\"ab12cd34ef56\"}],\"suggestions\":[{\"command\":\"report.export\",\"params\":{\"format\":\"csv\"},\"reason\":\"导出表格核对\"}],\"usage\":{\"promptTokens\":2100,\"completionTokens\":180}}"}],"isError":false}}
```

若未同意，`stkcraft_ai_ask` 返回 `isError` 且文本以 `consent_required` 开头；若离线或无 key，则返回 `provider_offline` 并附 `localHits`。`suggestions` 只是建议，执行必须由用户确认后另行调用 `stkcraft_execute`。

典型循环：`resources/read stkcraft://scenario` 或 `stkcraft_scenario inspect` → 拿到路径 → 改对象/算访问 → `stkcraft_report` → `stkcraft_screenshot` 看结果 → 不对就撤回或改参数。写操作在 headless 模式立即生效，在 bridge 模式同步到界面。

## 安全与权限

威胁模型：server 以启动它的用户权限运行，stdin 的客户端被视为可信（通常是 Agent 宿主进程）；不可信客户端不应被授予该 stdio。风险主要是误用而非远程攻击——写工具会修改用户文件、写路径不限制目录、`stkcraft_execute` 能触发任何命令。因此 `--read-only`、工具注解与审计日志三者配合使用，而不是依赖调用方自律。

- **本地 stdio。** server 不监听网络，只通过父进程给它的 stdin/stdout 通信；生命周期由父进程控制，父进程退出即结束。没有网络攻击面。
- **只读与写工具区分。** 每个工具与命令都带只读标志；`--read-only` 启动时，写工具（`scenario.new/open/save`、`object.create/set/delete`、`access store:true`、`stkcraft_execute` 中非只读命令、写文件的 `stkcraft_screenshot`）回 `isError`，内容说明"server started read-only"。客户端也可依赖工具注解在调用前确认。
- **bridge 模式认证。** 与控制通道同一 token：server 从 settings 目录读 token 文件，每个请求带上；token 不写入日志、不出现在任何结果中。读不到 token 时 bridge 启动失败，而不是降级为无鉴权。
- **审计日志。** 每次 `tools/call` 追加一行到 settings 目录的 `mcp-audit.log`：时间、工具名、参数键（不含值）、结果（ok/error 码）、耗时、会话模式；上限 10 MiB、轮转 3 份。日志不含 token 与文件内容。
- **路径与权限。** headless 与 bridge 都以启动用户的权限运行；文件路径参数由调用者给出，V0.1.0 不限制目录（这是已记录缺口，列入 [gaps.md](gaps.md)），因此不应把 server 暴露给不可信客户端。bridge 模式下文件由桌面应用写，受同样的用户权限约束。
- **资源上限。** 单消息 8 MiB、响应 64 MiB、采样内联 100,000 点、报告 100,000 行、截图 8192×8192；超限回 `isError` 或 JSON-RPC 错误，不崩溃、不 OOM。
- **取消。** `notifications/cancelled` 尽力取消正在执行的工具：计算类工具在下一个检查点停止，场景不留半成品；取消后的响应不再发送。
- **AI 与资料库边界。** AI 默认关闭；`stkcraft_ai_ask` 要求事先由用户在本机完成 consent（通过 UI/CLI/控制通道，MCP 不提供同意工具），否则返回 `consent_required`；key 不通过 MCP 传输、不出现在工具参数或结果中。资料库工具只改索引与元数据，不改用户原文件；`stkcraft_standards_import` 拒绝目录遍历与超大文件。`stkcraft_ai_ask` 是唯一会访问网络的工具（`openWorldHint: true`），审计日志只记工具名与参数键，不记 prompt/回答正文，不含 key。
- **无隐藏能力。** 没有 sampling、文件系统浏览、shell 执行或网络访问工具；`stkcraft_execute` 只能调用命令注册表里的命令。

## 测试与离线

- **mock provider。** CI 用测试构建注入的 mock provider 覆盖流式/非流式、超时、429、5xx、结构错误与网络失败；断言没有真实网络请求。真实 DeepSeek 只在 owner 环境手动跑，不进 CI。
- **schema 与引用。** 每个工具都有严格参数测试（未知字段回 -32602）；引用格式用固定快照比对；哈希不匹配的引用必须显示 `citation_missing`。
- **consent 门控。** 未同意时 `stkcraft_ai_ask` 必须返回 `consent_required` 且零外发；MCP 不能自行授予 consent。
- **离线语义。** 断网时 `stkcraft_standards_*` 全部可用；`stkcraft_ai_ask` 回 `provider_offline` 并附 `localHits`；`stkcraft_ai_status` 报 `lastError`。
- **资料库回归。** 索引删除后可重建；重复导入得到相同 SHA-256；目录遍历、超大文件、无文本层 PDF 都被拒绝或跳过且不 panic。
- **只读服务器。** `--read-only` 拒绝 `stkcraft_standards_import` 等写操作，但允许检索、读取与 `stkcraft_ai_ask`（它不改本地场景；是否外发仍由 consent 决定）。
- **审计。** 每次 `tools/call` 记工具名与参数键，不记 prompt/回答正文，不含 key。

## 与 CLI、控制通道的关系

| MCP 工具 | headless 等价 | bridge 等价 |
|---|---|---|
| `stkcraft_scenario` | `scenario.*` 命令 / `project.inspect` | 同左，经 `engine.execute` |
| `stkcraft_object` | `object.*` | `object.*` |
| `stkcraft_propagate` | `propagator.compute` | `propagator.compute` |
| `stkcraft_access` | `access.compute` | `access.compute` |
| `stkcraft_report` | `report.compute`/`report.export` | 同左 |
| `stkcraft_screenshot` | `ui.render` | `ui.screenshot`/`ui.render` |
| `stkcraft_standards_import` | `standards.import` | `standards.import` |
| `stkcraft_standards_list` | `standards.list` | `standards.list` |
| `stkcraft_standards_search` | `standards.search` | `standards.search` |
| `stkcraft_standards_get` | `standards.get` | `standards.get` |
| `stkcraft_standards_provenance` | `standards.provenance` | `standards.provenance` |
| `stkcraft_ai_status` | `ai.status` | `ai.status` |
| `stkcraft_ai_ask` | `ai.ask` | `ai.ask` |
| `stkcraft_knowledge_search` | `knowledge.search` | `knowledge.search` |
| `stkcraft_knowledge_get` | `knowledge.get` | `knowledge.get` |
| `stkcraft_mathlib_lookup` | `mathlib.lookup` | `mathlib.lookup` |
| `stkcraft_mathlib_cite` | `mathlib.cite` | `mathlib.cite` |
| `stkcraft_skill_list` | `skills.list` | `skills.list` |
| `stkcraft_skill_get` | `skills.get` | `skills.get` |
| `stkcraft_execute` | `engine.execute` | `engine.execute` |

三者关系：CLI 是"一次进程跑一批命令"，MCP 是"一个会话接收多次工具调用"，控制通道是"长期运行的应用接受 JSON 行"。CLI 的 `mcp` 子命令提供 MCP 传输；MCP 的 bridge 模式提供控制通道客户端。命令注册表只有一份，因此工具的 `result` 字段与同名命令、同名控制方法一致；工具失败时把控制通道的 `error.code` 原样放在内容的开头，便于日志比对。

## Revision history
| 日期 | 变更 | 摘要 |
|---|---|---|
| 2026-12-23 | minor | 明确任务发布、并发申请和已保存视图变更的处理。 |
| 2026-12-22 | minor | 区分求解与报告的几何证据，说明摘要迁移。 |
| 2026-12-22 | minor | 增加只读星下点查询和 LLA 报告预览。 |
| 2026-12-22 | minor | 加入地固系姿态查询、参考级数绑定及差异说明。 |
| 2026-12-22 | minor | 区分计算服务事件与 MCP 任务控制。 |
| 2026-12-22 | minor | 说明浏览器与原生 HTTPS 共用任务名额及 MCP 边界。 |
| 2026-12-22 | minor | 区分 MCP 与 HTTPS 的会话、来源摘要和省略字段。 |
| 2026-12-22 | minor | 记录本机计算接口、命令能力与共用的任务限制。 |
| 2026-12-22 | minor | 说明原生托管星历选择、来源顺序和查询校验。 |
| 2026-12-22 | minor | 说明共用端点的多对象可见性、重复筛选轨和查询标识。 |
| 2026-12-22 | minor | 记录本机分析任务的取消、结果取回和轨迹计算名额。 |
| 2026-12-22 | minor | 说明分轨时段笛卡尔状态及旧轨迹接口。 |
| 2026-12-22 | minor | 可写 MCP 支持场景时段编辑，保留只读边界。 |
| 2026-12-22 | minor | 开放内存视图编辑与采样设置，说明距离变化率分轨。 |
| 2026-12-22 | minor | 区分地心下视的惯性与地固速度约束 |
| 2026-12-22 | minor | 记录传感器轴定义及矩形视场约束 |
| 2026-12-22 | minor | 记录 OEM 传感器挂载、轨迹来源和 MCP 权限 |
| 2026-12-22 | minor | 说明自适应仰角转向与每个 AER 窗口至少三点 |
| 2026-12-22 | minor | 核对项目渲染、PNG 和 MCP 的画面时刻地球定向 |
| 2026-12-22 | minor | 逐窗站心极值、时间加权均值和事件时刻 |
| 2026-12-22 | minor | 补充站心 AER 变化率、正方向、单位及奇异点处理 |
| 2026-12-22 | minor | 注明日表实际参与情况、速度覆盖和摘要重算 |
| 2026-12-22 | minor | 增加 Rust 流式嵌入、日表重绑、状态查询及工作流发现 |
| 2026-12-21 | minor | 区分已验证接口与目标，记录工程启动、只读分轨与预览、按协议版本返回结果及验证边界 |
| 2026-11-08 | minor | 新增 6 个只读知识工具（stkcraft_knowledge_search/get、mathlib_lookup/cite、skill_list/get）与 3 个资源；全部 openWorldHint=false、无副作用，AI 关闭可用 |
| 2026-11-08 | minor | 新增 7 个资料库/AI 工具（stkcraft_standards_*、stkcraft_ai_ask/status）、资料库与 AI 资源、consent 前置与默认关闭规则、apiVersion 2 |
| 2026-11-08 | major | 初版：MCP 传输与版本、7 个工具、资源、示例会话、安全与权限、与 CLI/控制通道的关系 |
