# STKCraft 六模块总装标准与工程量计划

时间、几何、空间环境、形式化证据、空间安全、私有工程授权共用一份职责、接口和交付清单。[English mirror](en/module-assembly.md)

更新于 2027-01-01 · P2fd

本文是[全局规划](project-plan.md)下跨仓库的唯一分工和验收清单。分项目引用任务编号，维护本领域实现、接口示例和测试向量。工时与完成比例尚未测量。表中每行计一个可独立验收的交付项，不按代码行数或仓库数推算进度。

## 一套入口

桌面与 WASM 共用对象、时间轴、相机和命令语义。界面提交意图，授权宿主校验工程范围并调用 `compute-api` 或引擎。引擎编排场景、资源和结果，`stkcraft-modules` 隔离外部库版本。CLI、MCP 和 Skill 从同一份 `knowledge.status.modules` 读取接入方式。模块发现不会启动程序、传出工程、授予权限或证明计算结果。

| 责任方 | 唯一维护的能力 | 当前调用方式和限制 |
|---|---|---|
| [STKCraft-time](https://github.com/spacelibres/STKCraft-time/tree/6bf24b632d9e8889a73df5fca00e5ee97fa6dd06) | 民用时、闰秒、时间尺度、EOP 时间分量 | MIT 0.2.10。已用独立库的公历日号、UTC ↔ TAI、闰秒数据、偏移查询、跨闰秒 UT1 插值、隐式 ET 正反解和速度导数。主工程保留存档纪元与政策版本 |
| [STKCraft-Geocalc](https://github.com/spacelibres/STKCraft-Geocalc/tree/75281c37ccbb4ba7d0768c25f8be2b7d664b4539) | 向量坐标、天体几何、内核几何求值 | MIT 0.2.23。统一球面方向、WGS84 正逆解、旋转矩阵转四元数、选定星历记录、CK 快照求值和独立文本 PCK 记录。只用时间的工程无需编译几何 |
| [STKCraft-SpaceEnv](https://github.com/spacelibres/STKCraft-SpaceEnv/tree/3598e1e0c0ab8f4e7b79a3b7e34ae9b3c6c11902) | 大气、磁场、辐射模型及系数 | 0.1.65 的许可包含 LGPL，时间依赖固定为 0.1.30。大气、内磁场和历史辐射谱已通过独立 MCP 服务联调，禁止直接链接或跨版本传内部 Epoch |
| [STKCraft-MathLib4](https://github.com/spacelibres/STKCraft-MathLib4/tree/98e4d3a6730adff2608dee5c23701f6da65f6e12) | 公式标识、定理、假设和证据发布 | 0.1.16 固定到已合并提交，仅用于验证。通过 `knowledge.search` 查询限定范围 |
| [spacesafety](https://github.com/spacelibres/spacesafety/tree/b14487f4d30f15d6d4ac223ffbe1abc20d1ca9b5) | 交会筛查、协方差与碰撞风险 | 0.1.237 仅为仓库参考。独立服务。禁止引入源码或直接链接。Rust 在本地逐次提交授权审核，尚未启用网络传输 |
| 私有身份与工程服务 | 注册、验证、账户恢复、授权、工程归属和修订冲突 | 公开端只消费授权结果与允许的工程操作。禁止带入密码实现、用户资料、内部地址或密钥 |

## 跨模块合同

- 持久化以 `EpochParts` 的有符号整数秒和非负纳秒表达连续 TAI，原点为 2000-01-01 UTC 零时。独立库以同日 TAI 零时起算。仅由 `Epoch::to_module/from_module` 在秒字段加减 32，禁止随历元改用当日闰秒偏移。UTC、UT1、TT、TDB 和 ET 必须标明模型。沿用工程 UTC 政策版本和 [UTC 边界](leap-seconds.md)。
- 由已核验的 LSK 构建 `ImplicitEtModel`。ET 和 dET/dTAI 使用同一个不动点。以 ET 秒为单位的速度只乘一次该比例。通过 `modules.time.implicitEt.evidence` 查询对应版本时间库的 MCP，参数仅含模型标识。目录不传送工程数据、不启动服务。
- 外部 LSK 按 [NAIF 赋值语义](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/kernel.html) 处理覆盖与追加。`modules.time.lsk` 声明宿主支持的 UTC 午夜日期和秒差。按文件顺序核对每条生效记录，不排序、不修正不存在的日期。手动加载可供检查，任务计算和受管安装都须验证完整表与政策一致。重排文本后需重新核验原件 SHA-256。
- 状态包含目标、中心天体、参考系、精确时刻、坐标及其单位。默认惯性状态采用 ICRF、km、km/s，速度必须说明对 TAI 或 TDB 求导。角度在库内用弧度。区分地心方向、大地法线与画面坐标。禁止以相机焦点推导物理中心。
- 天体身份由宿主星历目录统一维护。`BodyId::catalog_id` 是工程标识，32 个强类型记录投影到完整目录，跨源以 NAIF 编号核对。显示名称不能决定物理归属。WGS84 参数引用 `stkcraft-math`，天文单位的千米值引用 `stkcraft-ephem`。目录半径不能替代参考椭球或地形采样。
- 宿主只读挂载数据并核对来源、版本、SHA-256、适用区间和预报标志。不同 LSK 字节即使给出相同闰秒也不能共用摘要。外部科学交换走 [CCSDS 约束](scientific-data-exchange.md)。输入缺失、覆盖不足、来源不符、授权不足、计算失败分别返回已有错误或明确的不可用状态。缺失值不能填零。
- 公共库不引入账号实现。服务端在每次受保护读写校验会话、工程、能力和修订，拒绝过期或跨工程请求。静态目录、客户端开关和本机传输认证都不能代替工程授权。此项是交付条件，尚未对所有入口验收。
- 每个迁移项先固定旧合同和失败样例，再由唯一责任方提供 Rust API、来源、单位、范围、测试和证明状态。独立调用核对后切换全部调用点、删除旧路径并锁定版本。回退到上一组已验证依赖，禁止运行中切换物理模型。验证阶段允许双算，业务代码只走一个实现。

## S1 数据出口

受信工程宿主调用 `Engine::handoff_spacesafety`，传入预期场景修订、相对场景纪元的分钟数和两份 `CovarianceInput`。每份输入绑定同一时刻的 `Scenario::state_identity`。下三角 21 项必须保留逐项存在性，已对缺失项补零的 OPM 不能作为完整性证据。

| 只在本地审核 | 允许交接的数据 |
|---|---|
| 已认证工程及授权范围、场景修订、接收方、对象顺序与编号、待交接的确切数值 | 一份工程 TAI 的 `EpochParts`，两组地心 ICRF 位置与速度及各自的协方差 |
| 会话、凭据、标识、名称、文件、TLE、来源和路径均留在本地 | 行序为 X、Y、Z、VX、VY、VZ，单位为 km 与 km/TAI 秒。协方差按 CCSDS ODM 502.0-B-3 下三角顺序排列，各项单位为行列单位的乘积 |

私有宿主实现 `SpaceSafetyHost`，逐次审核整对数据的有效授权。缺项或撤销均拒绝。每次交接消耗一次许可，失败不自动重试。当前仅提供进程内类型接口，未开放远程端点、自动导出、命令或 MCP 发送入口。S2 需另行核验实际接收方、服务协议和数值结果。

### P2cm · 协方差的本地校验

格式库的 `checked_covariance_entries` 只负责 CCSDS 字段存在性、顺序、范围和对称性。引擎将这 21 项交给数学库的 `stats.covariance.psd`，在授权审核前拒绝非半正定矩阵。判定针对实际输入的二进制浮点值。接受奇异半正定矩阵，禁止补零、截断负值或调整对角线。通过此项不表示不确定度已校准。

引擎和支持 `knowledge.status` 的调用方可从返回值的 `modules.safety.covarianceCheck.formula` 查询同一标识。证明边界见[形式化方法](formal-methods.md)。独立服务保留交会与风险模型的唯一实现职责。S2 的服务核验仍依赖 I1。

## P2di · H4 地球轨道日月摄动

- DE440s `hpop.de440s.tt.dualCone.v2` · SPK SHA-256 `c1c7feeab882263fc493a9d5a5b2ddd71b54826cdf65d8d17a76126b260a49f2` · LSK SHA-256 `678e32bdb5a744117a467cd9601cd6b373f0e9bc9bbde1371d5eee39600a039b` · GM SHA-256 `924ddf4fb9ead9fe8a1aa55780bcabde40b09d00065d58226e24b68d8092f140`
- 时间库负责 TAI 到 ET，GeoCalc 负责 SPK 记录求值与角距，星历库读取相对地心的几何位置。轨道库将日月向量旋入每个试算时刻的 TEME，计算差分引力和球形地球双锥阴影下的太阳光压。SpaceEnv 只提供密度。
- 总装清单 `modelPins.lunisolar`、MCP 模型目录和状态来源必须一致。工程宿主在计算前验证 DE440s 和当前 LSK，使用与原文件核对过的 GM 常量。缺失、越界或来源不符时停止。不得自动下载或切换到解析星历。
- 修改约定或参数须更新模型标识，重算状态、报告和回放。独立 Rust 调用的解析预览保留。来源、单位、实测范围和证明边界见[主计划 P2di](superpowers/plans/2026-12-21-mission-foundations.md)。

## P2dh · H4 截断重力场

- EGM96 `egm96.tideFree.itrf.cartesian.v1` · GFC SHA-256 `5247a9e9c316dd2c8f8fd491d53be0e163cb5cb3676b021754240cc9e44cb43b` · 8×8 SHA-256 `6fd4f2fccbf7b67ac8db4c687a1b59e9aab4d65722b27ed326fadf40bb3d5b2c`
- `stkcraft-modules` 管理模型常量、版本与系数。总装清单 `modelPins.egm96` 直接使用 MCP 的模型记录。两种语言任一清单与记录冲突时拒绝导出。变更系数或求值约定时更新模型标识，复算旧轨迹。
- `stkcraft-astro` 独立求解 4×4 和 8×8 的静态引力。积分每一步通过 `stkcraft-frames` 转入地固系求力并旋回 TEME。工程使用所选地球定向策略。独立 `propagate` 使用零 EOP 近似，有定向数据的调用方使用 `propagate_hpop_with_orientation`。
- 只支持半径不小于参考半径的外部场。未知定向和越界请求必须返回错误。已验证范围见[主计划 P2dh](superpowers/plans/2026-12-21-mission-foundations.md)。

## P2dg / P2dj / P2dk · 组件版本控制与科学审核

- 先用 `knowledge.status.assembly` 核对清单的 `schema`、`workspaceVersion`、`planRevision`、`updated`。同一 PR 可以有多次总装修订。每次修订都在两份日志的同一产品版本下记录变更、迁移、验证和限制。首条变更带修订日期。无关的产品更新可沿用已有修订。
- `planChangelog.version` 指向该修订所在版本。按 `zh`、`en` 的仓库相对路径复核两份日志，摘要覆盖整个 UTF-8 文件，计算 SHA-256 前将 CRLF 转换为 LF。摘要不证明内容正确，也不能区分同一修订的全部构建。复现实验另存实际 Git 提交与输入摘要。

- 公开组件的版本、提交和包摘要以 `stkcraft-modules` 为准。两份计划同时改错也会拒绝导出。`providerPins.*.changelog` 指向登记提交的日志。升级和回退记录见[主计划 P2dj](superpowers/plans/2026-12-21-mission-foundations.md)。

- `cargo xtask assembly` 导出 `providerPins`。时间与几何按 Cargo 版本和包摘要核对，环境服务登记接口版本，证明包登记提交及独立摘要。空间安全的 `referenceVersion` 与 `revision` 只表示已查阅的仓库版本，服务 `version` 保持空值。私有版本和变更记录留在私有仓库。发现版本冲突、分支漂移或证据不全时，停止依赖升级并保留上一组已验输入。
- 每次组件变更在责任仓记录版本、变更原因、受影响模型、兼容性、回退方法和实测结果。宿主通过 PR 更新锁定版本、双语变更记录及验收项。保留旧输入、工具版本和参考值，在新旧版本回放相同工程，区分数值变化和接口变化。回退时恢复整组锁文件、组件提交和原始数据，重新检查后再生成派生结果。
- 参数要有来源、版本、单位、参考系、时间尺度和有效范围。没有可靠来源的量标记缺测或未验证，不填入确定性模型。合成测试值只验证边界。STK 对齐须逐项记录同场景黑盒差异，独立检查公式、限定命题、Rust、MCP 和 Skill。未完成的检验不得计入对齐率。
- F2 的 8 份证明输入由独立仓唯一维护。仅 `xtask` 使用固定 Git 修订。首次运行前执行 `cargo fetch --locked`，缓存后可离线核查。只读 MCP 的 `knowledge.status.modules.formal` 返回版本、修订与 `bundleSha256`。详见[核验记录](superpowers/plans/2026-12-21-mission-foundations.md)。

### P2fd · 外部时段文件

`formats::stk_int` 处理 [STK 时段文件](access-time.md) 的语法与时间交换。历元和闰秒由统一时间库解析。引擎只把核过纳秒往返的时段交给访问求解器。原文和附加字段留在调用端。

### P2fc · 访问时段与持续时间

共享模块在同一 TAI 时间轴上归并日程，访问引擎在时段边界取样，回放接口检查时段归属、触发条件和时长。见[时间约束](access-time.md)。

### P2fb · 双端角度约束

地面太阳高度角与方位角共用访问时钟。宿主负责参考轴与已核验星历，模块层统一角度边界，计算接口复核求解证据。见[角度约束](access-angles.md)。

### P2fa · 访问光照约束

由 `access` 在同一时刻计算地面站和卫星的光照。引擎核验太阳来源，`compute-api` 复核探测计数和模型，报告与 MCP 复用同一个访问结果。地面端采用当地几何水平面，卫星端复用球形遮挡模型。见[使用与限制](lighting-times.md)。

### P2ez · 卫星光照回放

`report` 负责[光照时段](lighting-times.md)的复核与定位，桌面和 WASM 共享这一实现。时间轴只投影已校验的结果，不重复求解食边界。工程读取权限和访问区间运算保持原样。

### P2ey · 卫星光照时段

F5 / F7 由传播库统一判断地球遮挡，访问库细分事件，报告库格式化时段。引擎固定卫星和太阳来源。[光照报告](lighting-times.md)记录精度边界与验收方法。

### P2ex · 轨道对测

N7 复用任务状态服务、CCSDS 读取器及二进制浮点精确单位。[对测流程](orbit-comparison.md)区分外部对测与公开基准回归。本地验收工具不增加工程权限。

### P2ew · 已授权工程中的链路回放

网页工作区在菜单中区分已有链路与同名时间轴。选中链路后选择最长或最短时长，可启用定步采样和路径边界，再计算。点击轨道标题可切换或关闭全部活动路径、连续选路和按需生成的采样选路，点击片段可定位到公共播放头。只绘制两端在当前 ECEF 帧均可见的连线。离散采样不代表事件精度。

P2es–P2ev 的本地回放现扩展到已授权工程。13 个只读工程查询已包含 `chain.access`，另有 5 个知识查询。调用前按所选修订与授权范围检查 `tools/list`。链路编辑仍限本地。两端通过 `stkcraft_report::chain::checked_chain_playback` 共同校验分段、时长策略和采样网格，保留 `stkcraft_engine::intervals::checked_chain_playback` 原入口。

### P2ev · 当前时刻的路径显示

计算链路后，点击链路、连续选路或采样路径的行标题，切换场景连线。再次点击当前行标题即可隐藏。收起时间轴后仍跟随播放。轨道重排不改变连接方向和顺序。隐藏和独显仅筛选选路后的连接。隐藏对象、旧修订、空档和过期选择均不提供有效连线。属性面板标记当前连接。地面图在日期变更线切开示意线，不能用线长估计地面距离或信号传播时间。

本地 `chain.access` 可随 `durationOrder` 传入有符号十进制整数字符串 `cursorOffsetNs`，以工程历元为 TAI 纳秒原点。终点可查询，返回空连接。检查 `chain.frame.all`、`continuous` 及启用采样后的 `sampled`。路径号从 1 开始，共用的有向对象 ID 对只列一次。使用前核对回传时刻和当前修订。Rust 调用 `stkcraft_engine::intervals::checked_chain_playback` 核对投影后可复用 `ChainPlayback`，通过 `frame_at_ns` 查询。Rust 路径索引从 0 开始。托管权限不变。

参考 [STK 动态连线](https://help.agi.com/stk/content/chains/chain-02.htm) 与[路径采样](https://help.agi.com/stk/Content/chains/chain_optimalpath.htm)。时间区间和地图接缝引理的范围限于有序区间与实数插值。像素舍入、物理精度、STK 对照和实现细化仍待验证。

### P2eu · 链路采样显示

公共 Rust 报告库新增 `analyze_duration` 和可选的 `StrandGrid`。连续服务结果保留，`DurationRoute` 新增可选的 `sampling` 字段，直接构造或完整解构的 Rust 调用方需适配。本地 `chain.access` 可传 `{"name":"Relay","durationOrder":"shortest","sampleStepNs":"300000000000","includeStrandEdges":true}`。步长为不带前导零的十进制正整数纳秒字符串，范围为 u64。省略步长时保留原响应。桌面端可设 1 到 86400 整秒。两者都限制在合并后 20000 个不同采样点以内。

参照 [STK 路径分析](https://help.agi.com/stk/Content/chains/chain_optimalpath.htm) 保持最近一次采样结果。本实现将分析起点作为动画起点。右端点只关闭最后一个采样区间。开启补边后，合并规则采样点与范围内全部完整路径的窗口起止时刻。原窗口失效后重新选择，即使同一路径恢复也要重新判断。`chain.sampling.samples` 的 `segmentNumber` 从 1 开始，空档为 null。瞬时排名第一的路径可能与当前保持的路径不同。采样摘要绑定选路摘要。

`validNs` 统计所选窗口内有效显示的时长，`missedNs` 为有服务但无有效显示的时长，`expiredNs` 为所选窗口已结束却仍在显示的时长。后两者可能重叠。模型下的可用时段始终读 `chain.complete`。Lean 核验无内部边界的采样单元内，左闭右开窗口的成员关系恒定。引理假定输入端点已给定，未覆盖事件探测、采样点构造和 Rust 实现精化。

### P2et · 按剩余时长选路

本地 `chain.access` 省略 `durationOrder` 时沿用原覆盖报告。用 `{"name":"Relay","durationOrder":"longest"}` 取得选路报告。桌面时间轴默认选最长，也能选择最短 `shortest`，共用 `stkcraft_report::intervals::route_by_duration`。首次接入或当前路径失效时，按各路径当前窗口的剩余时间排序，同值取较小路径号。新路径出现不会抢占。[STK 路径分析](https://help.agi.com/stk/Content/chains/chain_optimalpath.htm) 描述了采样方式。本实现直接使用已求得的 TAI 左闭右开窗口边界决策。

按序读取 `chain.routing.segments`。`rankedStrands` 和 `strandNumber` 对应路径，`windowNumber` 指向该路径的窗口，编号均从 1 开始。只有无间断换路才计入切换次数。用同一链路上下文核对十进制纳秒和选路摘要。Lean 核验剩余时长排序，并在窗口有效、决策合法、瞬时切换的前提下证明最长策略覆盖单个连续区间所需步数最少。链路物理、窗口求解精度、Rust 实现精化及 STK 对测仍待验证。托管权限保持不变。

### P2es · 有向链路

场景层维护连接的端点 ID 和约束。引擎投影同一时间轴，按路径复用报告层区间运算。端到端可用时段读取 `chain.complete`，底层时间轴的 `any` 和 `all` 比较单条连接。连接编号从 1 开始，索引 `view.tracks`，不能用作排序后的来源编号。三条链路命令仅在本地开放。

### P2er · 星座与同时可见性

F4 在 `scenario` 管理有序实体 ID。F5 将成员与对端展开为时间轴轨道，复用 `access.interval.accumulate`。本次没有新增物理模型或 Lean 证明声明。H4 在本地开放 [constellation.access](mcp.md#constellationaccess)，浏览器只筛选已有工程对象，托管工具权限不变。

### P2eq · 轨道坐标与采样变化率

G2 复用地心天底姿态轴和双对象状态。坐标变换归 `frames` 管理，差分归 `mathlib` 管理。F2 在固定证明包中核对两条新增命题。H4 通过 [object.relative](mcp.md#objectrelative) 的 `orbitalFrames` 选择输出，无新增工程权限。

### P2ep · 双对象相对状态

H4 按同一 TAI 采样表和同一快照解算两端。G2 调用 GeoCalc，返回惯性相对向量和赤道坐标。正负极轴及常规方向的距离变化率共用 access.range.rate 投影。F2 固定七条实数命题。仅本地提供 [object.relative](mcp.md#objectrelative)，工程格式不变。

### P2eo · 瞬时经典轨道根数

G2 复用 GeoCalc 0.2.23 的状态反算和数值策略。H4 按工程状态快照逐时刻取位置和速度，统一核对地球属主、惯性轴、TAI 时刻和 GM 绑定。F2 核对 MathLib4 0.1.14 的七条实数命题。只读查询 [object.elements](mcp.md#objectelements) 可回放单点和时间序列。仅本地调用。

### P2en · 运行时与离线核验共用独立文件读取器

G2 由 GeoCalc 0.2.23 提供最终生效的十进制数字和 binary64 值。宿主管理文件摘要、优先级及物理字段选择。F2 直接读取有序记录。H4 通过 `modules.geometry.textPck` 提供读取模式。原生池沿用自己的转换规则，现有 CK 策略不变。详见[本地核验](formal-methods.md)。 一次只读请求可在同一组内核下比较最多 32 个天体。

### P2em · 独立文件的十进制核验

F2 按 `providerPins.formal.decimal64Sha256` 核对六条声明。G2 复用主工程独立文件解析器中最终生效的 GM 和半轴。H4 通过 `modules.formal.decimal64` 说明范围。按[本地核验流程](formal-methods.md)操作，MCP 不接收文件路径。

### P2el · 有限 binary64 网格的舍入判据

F2 先编译已锁定公式包中的位模式解码器，再检查八条 binary64 声明。核对总装清单的 `providerPins.formal.binary64Sha256` 和 MCP 的 `modules.formal.binary64.sourceSha256`。G2 沿用原读取器。H4 分开记录有理数证书、十进制解析和内核精度。见[证明范围](formal-methods.md)。

### P2ek · 天体常数的数学条件

G2 保留现有读取器与来源优先级。F2 校验 [PckConstants.lean](https://github.com/spacelibres/STKCraft-MathLib4/blob/b67fa7d71c3d9affbc12aee6155659f6317b1977/formal/GeoCalc/PckConstants.lean)、七个声明及各自的公理集合。离线清单中的 `providerPins.formal.pckConstantsSha256` 必须与 `knowledge.status` 返回的 `modules.formal.pckConstants.sourceSha256` 相同。H4 按[数学条件](formal-methods.md)核对适用范围。GeoCalc 0.2.22 的隔离接入试验不改变正式依赖。

### P2ej · 限定工程会话可用工具

宿主调用 `stkcraft_mcp::serve_project`，每次传输复核授权和工程修订。工程 MCP 从只读目录中筛选 `PROJECT_QUERIES` 和五项静态知识查询。列举、直接调用和任务提交共用同一份清单。重新协商协议保持原范围。公共能力目录中的命令仍须检查工程会话是否提供。见 [MCP](mcp.md)。

### P2ei · 天体常数共用一个读取器

宿主按首个非空行的独立标识识别文本内核，说明文字不能改变类型。语义依据见 [NAIF 文本内核赋值](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/kernel.html)和[行星常数](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/pck.html)。

- `TextPck` 统一保存数值定义和非数值变量名。文件须有有效数据区赋值。单个文件的摘要不能描述组合变量池，独立装载拒绝追加赋值。底层单文件检查仍支持文件内追加。
- `Engine::body_constants` 与工程 GM 复核共用同一校验入口。GM 须为一个有限正值，单位 km³/s²。三个半轴按原文件顺序取有限正值，单位 km。仅当精确变量名不存在时才查询低优先级文件。两个结果分别携带来源摘要。此接口不推断动力学约定，不绑定重力模型。
- 十进制数转换为最近的 binary64，中点取偶。GeoCalc 0.2.18 的变量池采用另一种转换方式。以 `text_pck_reads_verified_gm_and_axes_in_one_mcp_session` 固定的两份原件核对编号 0 至 1000，得到 62 个正 GM 和 231 个半径分量。半径全部一致。19 个 GM 的差异分别为 1、2、5 个相邻浮点数间隔，各有 16、2、1 例。该分布只描述本次样本，不能用作容差。编号 905 的 GM 为零，校验失败。回放须保留读取方式与来源顺序。
- 在本地查询 `kernel.constants` 前核对 `modules.geometry.textPck`。集合摘要包含顺序。工程工具不能借此装载文件或读取本地常数。见[证明范围](formal-methods.md)和[命令行用法](cli.md)。

### P2eh · 分开核对两种查询历史

G2 对每条请求分别比较全新读取器的首条结果和保留历史的原生顺序结果。GeoCalc 回归样本的 60,198 条输入中，两种对照有 275 处不同。显式独立查询的候选源码在正反两个方向均与首条对照一致，默认模式保持原生顺序结果。跨版本比较有共同代码，不能据此推算物理精度或声称独立原生验证。

F2 固定 [MathLib4 0.1.10](https://github.com/spacelibres/STKCraft-MathLib4/blob/431791aaff4b02b54c952f4a94af7b75faf0172a/formal/GeoCalc/CkHistory.lean) 并逐条核对公理集。H4 仍使用已经发布的 GeoCalc 0.2.18。原生顺序不满足每次重置的前提，须保留 P2eg 结果校验。宿主切换需要单独核验正式包摘要并在来源标识中明确历史策略。

### P2eg · 跨读取历史核对回放结果

P2ef 在相同读取历史下重复请求。独立 Rust 工程使用新读取器，将两类时间请求倒序执行。54,768 次中有 384 次 CK6 角速度不同。这批样本未发现选样、时间或矩阵差异。GeoCalc 保留原生 CK6 跨缺口后的读取历史。保留原始参考数据，同时固定来源和实际结果。

H4 在返回回放结果前检查 `expectedResultSha256`。G2 继续负责选样。结果摘要只核验一致性，不能证明算法正确或顺序无关。见[命令合同](cli.md)。要求此检查的调用方必须拒绝缺少 `replay.resultPin` 的旧目录。

### P2ef · 保留 CK 查询的原始时间输入

T2 统一负责连续时钟正反算，G2 负责选样，F2 复用 MathLib4 0.1.9 的公共单位命题比较精确计数距离，H4 为现有命令生成绑定来源的回放参数。Rust、CLI、MCP 共用[接口定义](cli.md)，不增加读取器，不改工程格式。

固定 CK4–6 样本的 27,384 条非负计数请求均可在原计数域逐条重现。对应的 ET 请求使用实测测试上限，在原历元域回放也逐条一致。切换输入域时，10,168 条计数改变，168 条的命中状态改变。数字仅适用于这批样本。回退到 0.1.127 后应停用新增字段，严格半径验收不能依赖旧标记。

### P2ee · 按 ET 查询 CK

T2 通过绑定的 SCLK 在 J2000 起算的 TDB 秒和连续计数之间转换。G2 继续维护选段优先级和姿态求值。H4 在原有本机命令中调用 `CkSnapshot::pointing_at_et`。调用方只能选一种时间输入。计数容差和 ET 绝对偏差上限相互独立，默认均为零。宿主授权及文件范围保持不变。

F2 核验 MathLib4 0.1.9 新增的五条命题。按序核对时钟窗口的十二个命题和源码摘要。见[命令合同](cli.md)和[证明边界](formal-methods.md)。回退时一并恢复 0.1.126 主工程和 0.1.7 证据。v2 来源摘要和已保存工程不变。

### P2ed · CK 计数容差与输出轴

选择其他惯性输出轴时，原始来源保持不变。宿主通过 GeoCalc 0.2.18 求值，不改时钟，不二次旋转。只允许单一惯性来源在内置惯性轴之间转换。选中与绑定不符的原始轴系时报错。查询不能上传文件或修改绑定。

请重新取得 v2 来源摘要。重叠记录中先查角速度，提供方复用的搜索状态可能改变下一次纯姿态结果。同一仪器兼有带角速度和不带角速度的记录时，两个独立受检读取器使用同一份核验过的原件。每个 CK 原件仍限 32 MiB。装载时需预留一份副本，混合记录保留两个读取器。文件只读取一次。

见 [CLI 合同](cli.md) 和[时钟窗口证据](formal-methods.md)。返回的 ET 与姿态对应同一命中计数。搜索窗口不能用于推断物理指向误差或时钟不确定度。

### P2ec · G2 / T2 / H4 原生仪器姿态查询

宿主通过 `Type1Clock::into_ck_snapshot` 移入已核验时钟，调用一次 `Engine::bind_pointing`。Rust、CLI 和本地 MCP 共用 `kernel.pointing`。GeoCalc 0.2.18 计算原生姿态，时间库解释连续编码计数。宿主不通过仪器号猜测航天器编号，不转换参考系。详见 [CLI](cli.md)。

仅已绑定主机的 `kernel.list` 返回 `pointingSource`。来源摘要按顺序包含域标记、CK、SCLK、可选 LSK 摘要、航天器号、仪器号、原生参考系号、几何和时间包摘要，各字段前置长度。轨道内核有序集摘要不变。同一主机不允许替换来源。描述符数量不能证明某一时刻有姿态。私有工程查询白名单未开放该命令或文件加载。

仅旧五整数三型测试记录使用[四元数短弧插值，Khronos glTF 2.0 附录 C.4](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html#spherical-linear-interpolation)。零夹角采用极限权重。恰好半周时按存储符号选择弧向，精确节点保留归一化后的符号。返回姿态前核验整段时间顺序，角速度缺失时保留空值。此测试格式未完成算法证明或原生 CK 认证。

### P2eb · G2 / F2 四元数证明和实际求值策略

联合查询 `knowledge.status.modules.formal.quaternionScale` 和 `modules.time.spacecraftClock.ck.snapshot`。MathLib4 0.1.6 提供七条实数命题，分别核对源码摘要与公理。GeoCalc 继续固定在注册表的 0.2.18。受检求值发现平方范数为零、非正规数或非有限值时返回错误，不自动重缩放，不保证插值精度，不提升公式证明等级。

### P2ea · G2 / F2 / H4 姿态快照与方向计算

- [CK 原生段](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/ck.html)采用连续编码时钟计数。Rust 调用方提供原始字节、独立可信的 SHA-256 和航天器、仪器、参考系对应关系。用 `Type1Clock::ck_snapshot` 建立只读快照。时钟与闰秒表沿用各自的摘要。快照最大 32 MiB，接受明确标注的大小端 IEEE 文件。文件接口在此范围内对同一文件句柄分块复核，再用相同入口解析。超过上限仅支持小端文件的描述符读取。
- 用 `CkSnapshot::pointing` 查询，容差固定为零个计数。返回的矩阵将参考系分量变换到仪器系。按 [CKGPAV](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/ckgpav_c.html) 的约定，角速度为仪器相对参考系的角速度，单位 rad/s，分量在参考系中表达。需要角速度时排除无速率数据的段。缺测返回空值，文件错误或命中其他参考系返回错误。段端点不能证明连续覆盖。此能力仅供本地 Rust 使用，MCP 提供查询说明。
- `knowledge.status.modules.formal.ckLayout` 标明单独的七条整数定理。总装清单的 `providerPins.formal.ckLayoutSha256` 绑定这份输入。算法认证和 GeoCalc 的 SCI-025 极端四元数问题仍未完成。
- 视锥采用 GeoCalc 归一化和包含等号的横向、轴向分量判据。太阳入射角和遮挡需要同一时刻、同一参考系内的有限非零方向。[VSEP](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/vsep_c.html) 定义向量夹角，宿主另外拒绝零方向。检查 `coneModel`、日月力模型 v2 及包摘要。重新计算涉及这些路径的事件与报告，保留原始工程。

### P2dz · T2 / H4 两行根数历元

1. 按 [CelesTrak 第 1.7、1.8 字段](https://celestrak.org/columns/v04n03/)由宿主时间适配层统一解码首行第 19–32 列。严格模式仍对原始字节核对校验和。两种模式都保留整数左侧的空格填充，拒绝符号、指数、无效年积日和残缺小数。年份先映射到 1957–2056，第 000 日再归入上一年 12 月 31 日。
2. `stkcraft_time::epoch_from_tle` 沿用 1972 年起的任务 UTC 午夜和闰秒政策。名义日分为一亿个刻度，每刻度 864,000 ns，无法表示闰秒。仅在标准刻度可精确还原输入日值时使用整数换算，更细的手动编辑沿用通用年积日转换。更早的日期可用于相对传播，不外推 UTC 偏移。
3. MCP 和 Skill 共用 `modules.time.tleEpoch`。定理 `Stkcraft.module_tle_epoch` 仅覆盖年份窗口与整数刻度算术。解析、日历、浮点、Rust 对应关系及 SGP4 仍在证明范围外。独立回放方法见[实施计划](superpowers/plans/2026-12-21-mission-foundations.md)。

### P2dy · T2 / H4 地球定向日表与预报许可

- [USNO](https://maia.usno.navy.mil/ser7/readme.finals2000A) 为极移和 UT1 分别标记数据质量。STKCraft-time 0.2.10 解码 Bulletin A 的 UT1 数值及标记。时间适配器按原始顺序核对日期，避免提供方排序、去重或跳过缺测后掩盖问题。仅允许末尾出现有日期的空白行。坐标层从相同行读取极移。禁止用 Bulletin B 替代，禁止外推或跨缺测补值。
- 单查 UT1 用 `DailyUt1::from_finals2000a` 与 `window(epoch, allow_predicted)`。恰在午夜时只用当天记录，含最后一天。两日之间同时检查两端，按该 UTC 日实际经过的 TAI 纳秒计算权重。坐标变换用 `Finals2000A::sample`，另核对极移。未明确许可时关闭预报。`Eop::parse_iers` 是不含质量标记的旧版查阅接口。
- MCP 目录 `modules.time.bulletinA` 与 Skill 使用同一规则。`Stkcraft.module_eop_support` 验证非零权重端点的标记及许可条件。`Stkcraft.module_dut1` 验证实数偏移恒等式。两者均不证明数据准确度和 Rust 解码实现。指定已审核的 `STKCRAFT_IERS_A` 原件后，运行 `cargo test --locked -p stkcraft-frames --test finals -- --include-ignored` 复核。

### P2dx · T2 / H4 公历日号与 UTC 显示

- Chrono 校验日期，STKCraft-time 0.2.10 负责公历日期与正午日号双向转换。UTC 显示、EOP 日期、深空 SGP4 和三个 `time.julian.*` 公式共用此入口。TLE 导入和两条传播路径都拒绝平年的第 366 天。年积日的小数舍入越日时，拒绝转成任务历元。
- JD 在正午变更整数部分，UTC 约定无法表示闰秒标签（[NAIF](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/time.html)）。MJD 等于 JD − 2,400,000.5（[USNO](https://maia.usno.navy.mil/information/eo-values)）。九位小数采用项目约定，每步 86,400 ns，就近舍入，中点取偶。普通时刻的显示可以进位到正午或次日。闰秒用 ISO UTC 表达，回放保留 TAI 整纳秒。
- MCP 通过 `knowledge.status` → `modules.time.julian` 查询。三个公式的审计输入绑定共用适配器及两个注册包。宿主定理 `Stkcraft.module_julian` 对整数日号及普通日内时刻证明 43,200 ns 误差界、中点取偶、进位条件及 JD 与 MJD 差值。历法转换、UTC 政策、Rust 对应关系与 SGP4 不在证明范围内。

### P2dw · F2 / S1 证明输入与判定

先由 `knowledge.status.modules.formal` 核对证明来源，再用公式标识查询 `knowledge.search`。`stats.covariance.psd` 须区分非有限输入与有限但非半正定的结果。`sensor.fov.conic` 的半弦角命题仅适用于实数单位方向。两者都须保留未核验的执行环节。不能由定理推断数据质量、服务可用性或外发授权。

### P2dv · H4 / H5 探测工作量核对

在 `stkcraft_modules::access` 中统一搜索标识、采样上限、视线规则和几何计数。引擎输出之前和时间轴读取之时都调用 `stkcraft_compute_api::timeline::evidence::checked_probe_usage`。这个接口只核对搜索与几何关系，完整的事件核验仍调用 `checked_access_events`，并提供独立留存的摘要。

两端预检、内部网格、细分和求精共同消耗预算。末点与终点落在同一 TAI 纳秒时只计一次。重合探测已解析端点和跟踪目标，但没有可测方向。每条视线约束分别计数，多条距离变化率约束共用一次投影。无传感器的卫星可能没有速度方向，记录只能检验显式视场的计数范围与一致性。`Stkcraft.module_probes` 的范围限于布尔序列中每个非重合样本执行固定次数的计数等式。

### P2du · H4 过站与时间轴共用计算记录

引擎和离线回放统一调用 `stkcraft_compute_api::timeline::evidence`。按实际探测计数从内置公式库生成有序的公式标识与输入摘要。自适应搜索和距离变化率筛选都可能使用同一条距离导数，二者同时使用时只列一次。时间边界用 TAI 纳秒记录，只有检测到交叉时才给出交叉半径。

核对单条轨道时，向 `checked_access_events` 提供独立保存的上下文摘要、历元和分析范围。计数与公式不符、旧摘要、重复引用或顺序变化都会使核对失败。保留原始文件，从获授权的工程重算。自校验不能证明数据来源、事件完整性或数值精度。

### P2dt · G2 / H4 统一地平角

过站搜索和 AER 报告、WGS84 速度航向经 `stkcraft_modules::horizontal` 使用同一 GeoCalc 0.2.18 接口。输入仍为东、北、天。只在角度调用时令 X 指北、Y 指东、Z 指天，正方位从北向东，正仰角向上。参考 [ENU 关系式](https://gssc.esa.int/navipedia/index.php/Transformations_between_ECEF_and_ENU_coordinates)和 [AZ/EL 约定](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/recazl_c.html)。不进行额外旋转、光行时或折射修正。

- 沿用视线 16、速度 64 个 binary64 机器精度的水平分量占比下限。它们是数值保护条件。垂线不指定方位，零速度无方向，极点不指定航向。长度单位为 km，速度为 km/s，角度接口用弧度。角速度和径向速度在公式库中计算，极小分量在投影前按二的幂放大。
- 对照 `modules.geometry.localHorizontal` 和结果中 `access.geometry`、`aer.geometry` 或 `lla` 的同名字段。未采样的报告不声称调用。刷新旧的上下文摘要。回放有本地方向采样的过站结果时，模型缺失或不一致会被拒绝，摘要本身无法证明来源。
- 核验输入包括适配器源码与 GeoCalc 包身份。MathLib4 的 `aer_unit`、`planar_rates`、`foot_rates` 分别涉及单位方向、平面速度分解及法向投影运动。反三角函数分支、浮点误差、奇点策略及 STK 一致性仍未获证明。

### P2ds · OPM 原文与状态核对

`Engine::handoff_spacesafety_pair` 接收 `PairInput::Opm` 或 `PairInput::Matrices`。原有 `handoff_spacesafety` 仍是矩阵入口。两条路径共用场景修订、状态求值、协方差半正定检查和逐对授权。原文审核失败时必须停止，不能改走矩阵入口。

- 为两个对象各提供 `OpmInput`。由受信宿主从已审核的来源记录取出各自的 `expected_object_id`、原文 SHA-256 和对应状态身份。不得从待审输入反推预期值。两个外部编号必须不同。摘要覆盖完整 UTF-8 字节，包括换行。摘要本身不证明来源可信。
- 本地精确回放仅接收 OPM 3.0 的 KVN 和 XML 子集。对象编号、场景名称、地心 ICRF 状态及协方差参考系必须相符。用 `formats::timecode` 将 UTC、TAI、TT 或 GPS 历元解析为同一个 TAI 纳秒。位置 km 和速度 km/s 按解析后的数值逐项相等，不拟合、不引入容差。拒绝 TDB、参考系历元及本子集之外的扩展。格式层仍保留 `REF_FRAME_EPOCH`，不能用它替换状态历元。
- 确认前检查两个对象。原文、摘要与外部编号不进入交付数据。MCP 只读公布 `modules.safety.covarianceCheck.opm.review`。本轮不建立独立服务连接，未验证物理误差模型。

### P2dr · OPM 协方差交换

KVN 与 XML 适配器共用 `stkcraft_formats::ccsds` 数值校验。状态与下三角顺序依据 [CCSDS 502.0-B-3 第 3.2.4 节](https://ccsds.org/Pubs/502x0b3e1.pdf)，XML 交换参照 [505.0-B-3](https://ccsds.org/Pubs/505x0b3e2.pdf)。未提供矩阵时保留缺失状态。提供矩阵时须按顺序给齐 21 项，包括实测零。使用前调用 `Opm::covariance_frame()`。显式 `COV_REF_FRAME` 保存在 `extra`，省略时采用状态参考系。标签按原文保留，不执行协方差旋转。

写出使用 X_DOT、Y_DOT、Z_DOT 和相应协方差字段。两种读取器仍识别旧版 VX、VY、VZ 写法，拒绝重复别名。单位按行列分量以 km、s 组合，单位不符或非零下溢时报错。旧版已补零的导出无法证明原始字段是否存在，须核对原件。本子集不验证完整 XML 模式，不授予数据交接权限。对象、状态、参考系及历元仍须单独核对并通过 S1 审核。

### P2dq · 共用 binary64 解码器

F2 与 S1 将协方差和两条开普勒证书路径统一到一个 Rust 解码器，各自保留输入范围。`knowledge.search` 提供从有限字段缩放到整数消元的判据和未证明的执行环节。回退时同时恢复宿主、证明库版本及生成的证据。

### P2dp · 协方差逐阶消元

F2 与 S1 保持同一公式标识。通过 `knowledge.search` 读取新定理并核对固定证据包。数学递归中的每一步整数更新保持判据等价。Rust 执行、实际不确定度和独立服务分别核验。回退时须同时恢复配套宿主、证明库和证据记录。

### P2do · 授权工程的行星星历

H4、H5 在原生宿主通过 `ProjectSources::open_with_planetary_base` 复用托管装载器。宿主在授权后可明确指定本地绝对目录。打开内核前，先按已审核的摄动力模型核对地球目录项的 DE440s 和 naif0012 文件名与 SHA-256。引擎核验文件内容，成套安装或返回错误。工程文档和查询都不能选文件。未选择时沿用原有 `open`。

回放时用 `kernel.list` 返回的有序集合摘要约束每次 `kernel.state`。独立对照的取样与阈值见 [P1b](superpowers/plans/2026-12-21-mission-foundations.md)。各入口共用仅供测试的外部基准读取器 `tests/support/de440.rs`。内核齐备不保证目标与历元在覆盖范围内。

### P2dn · 授权工程查询

H5 各入口用 `stkcraft_compute_api::PROJECT_QUERIES` 限定工程查询范围，取与授权会话的交集，参数定义来自引擎。清单中每项必须只读、服务可用且只读 MCP 提供同一模式。其他本地工具不会自动进入清单。引擎在 MCP 建立任务前拒绝请求时，类别与直接调用一致。任务结束和传输失败分别按各自协议处理。跨服务实测仍待验。

### P2dm · 离线核验组件版本

`cargo xtask assembly` 输出登记信息。用 `cargo xtask assembly --verify <目录>` 核对以下八个本地文件。只在退出成功时使用输出。清单新增 `providerReview`，列出通过核验的文件、限定记录数和未完整证明的算法数。任一输入缺失、变化或不匹配时不输出清单。

- 按 `providerPins` 中五个公开组件的 `changelog` 链接取固定提交的原始文件，保存为 `time.CHANGELOG.md`、`geometry.CHANGELOG.md`、`formal.CHANGELOG.md`、`environment.CHANGELOG.md` 和 `safety.CHANGELOG.md`。每份上限 2 MiB，首个二级标题的首项须为登记的版本号，可加方括号。空间安全使用 `referenceVersion`。与主工程双语日志不同，`changelogSha256` 按原始字节核验，不转换换行。
- 取时间和几何两份 Cargo 原始归档，文件名为 `<package>-<version>.crate`，每份上限 32 MiB。按锁定的归档摘要核验。保留压缩包，不解包、不执行。
- 提供 `scoped-v1.json`。使用已审核的证明包，或独立按 `cargo xtask lean --export-bundle <新文件>` 导出。复用已有的公式与证明范围检查。命令不运行 Lean，不访问网络，也不验证服务部署和授权。私有组件的版本和证据始终留在私有工程。

## P2df · H4 统一 TLE 配置

- `stkcraft_modules::propagation` 维护模型、积分器、HPOP 参数、默认值和校验。`stkcraft-astro` 负责计算。原 Rust 导入路径保留。`HpopOptions.step_seconds` 与 `HpopConfig.step_s` 都用秒，存档字段仍为 `stepSeconds`。
- `OrbitSource::tle_model()` 读取存档设置。`resolved_tle_model()` 提供计算、状态来源、属性面板和命令使用的有效配置。侧栏新选 HPOP 采用工程默认的 4 阶重力、RK4、10 秒。显式配置保持原值。
- 标准名称和配置由 `knowledge.status.modules.geometry.tlePropagation` 导出。二体模型统一输出 `twobody`，解析仍接受 `two_body` 和 `two-body`。工程枚举拼写不变。详见[实施记录 P2df](superpowers/plans/2026-12-21-mission-foundations.md)。

## P2de · H4 的统一 SGP4 传播入口

- `stkcraft-astro` 独立维护近地和深空两条分支。调用 `Sgp4::from_tle` 初始化一次，用 `info()` 查看修正后的平均运动、周期和共振类型。用 `state_km(minutes)` 按任意顺序查询相对于 TLE 历元的分钟数，取得地心 TEME 位置和速度，单位 km 和 km/s。TLE 变化后重新初始化。原 `propagate` 复用相同入口，`Tle::sgp4_position_eci` 仍只接受近地轨道。保留原始类型 4 根数，普通 SGP4 拒绝传播它们。
- WGS-72 初始化统一调用 `stkcraft-mathlib` 的 `orbit.sgp4.initl`。修正后周期达到 225 分钟才使用深空项。日月摄动和共振留在深空模块，阻力和 TEME 状态求值只实现一次。每次共振查询最多计算 10,000 个 720 分钟整步和一个不足整步的余量。超限返回错误。
- `knowledge.status.modules.geometry.sgp4` 给出调用约定。现有定理仅覆盖初始化分母为正。深空历史结果应重算，尤其是共振轨道。数据来源、复现命令与适用范围见[实施记录 P2de](superpowers/plans/2026-12-21-mission-foundations.md)。

## P2db · H4 的带谐项与二阶重力

- `stkcraft-mathlib` 是一阶 J2 长期项与二阶重力的计算入口。`astro` 每次只解析一份 TLE 根数。`j2_secular_rates` 输出升交点赤经、近地点幅角和平近点角的摄动率，单位 rad/s。传播时平近点角变化率另加一次无摄动平均运动。参考 [MIT 12.540 第 5 讲第 14 页](https://ocw.mit.edu/courses/12-540-principles-of-the-global-positioning-system-spring-2012/2e7e22888dd18714ed32cbd3a592c520_MIT12_540S12_lec5.pdf#page=14)。保留原截断 J4 修正。传播器内部返回的瞬时开普勒速度未计入长期角速率导数。
- HPOP 的 2 阶路径调用 `j2j4_acceleration`，传入非归一化 J2，J3 和 J4 为零。输出已包括中心引力，单位 km/s²。沿用 TEME 赤道轴近似。0 阶和 EGM96 的 4、8 阶路径不使用这一入口。
- `knowledge.status.modules.geometry.zonalGravity` 声明可用公式，`stateContext.sources[].zonalGravity` 标明实际配置适用的部分。公式记录不证明截断修正、积分或任务精度。回放条件见[主计划 P2db](superpowers/plans/2026-12-21-mission-foundations.md)。

## P2da · H4 与 G2 的椭圆轨道和参考系

- `Tle::mean_orbit` 由 TLE 平均运动统一得出 rad/s、二体半长轴 km 和周期 min。[TLE 字段定义](https://celestrak.org/NORAD/documentation/tle-fmt.php)中的平均运动以圈/日给出。轨道摘要、二体与长期项传播、近地或深空模型选择共用该入口。拒绝非正、非有限及无法表示的结果。旧浮点 getter 遇错返回 NaN，工程摘要缺项。Rust 新调用方应直接处理 `Result`。
- `Tle::position_eci` 只提取 `propagate(TwoBody)` 的 TEME 位置。两者输入是相对 TLE 纪元的分钟，输出为 km。TLE 的平根数与[生成它的传播模型](https://celestrak.org/columns/v04n05/)有关。此二体诊断不等于 SGP4，SGP4 和 SDP4 的广义方程保留。角度换算成圈后绝对值达到 2⁵²，二体和长期项状态拒绝求值。更小的输入也需要独立精度核验。
- 行星预览保留 [JPL 短期拟合](https://ssd.jpl.nasa.gov/planets/approx_pos.html)的适用区间和 TT 近似。地球行是地月质心，地心预览存在原点偏差。只用根和旋转计算位置，未引入假设的太阳 GM 或开普勒瞬时速度。公用 `frames::active_zxz` 接收矩阵从左到右的三个弧度参数，按列向量从右向左作用。行星轨道、名义 IAU 自转和二进制 PCK 共享这一运算，各自保留参考系、方向和时间参数。黄道到赤道的倾角变换由 `frames` 实施。
- `knowledge.status.modules.geometry.elliptic` 列出宿主的 Rust 提供方。状态证据和目录共用 `ELLIPTIC_STATE_FORMULAS`。行星位置只引用求根和旋转。验收数据和证明边界见[主计划 P2da](superpowers/plans/2026-12-21-mission-foundations.md)。

## P2cz · G2 和 H4 的二进制 PCK 姿态

1. `kernel.load` 的 `expectedKind="binary-pck"` 要求独立的文件 SHA-256。CLI 和 MCP 宿主同时传 `--binary-pck` 与 `--binary-pck-sha256`。只读原始句柄，按 SPK 的上限与分块策略验证，最大 4 GiB。常规内存快照的路径读取上限为 32 MiB。文件名与目录留在宿主。
2. [PCKR02](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/FORTRAN/spicelib/pckr02.html) 对应的 2 型目录由宿主选段和读记录，按文件和段的逆装入顺序查找覆盖给定时刻的参考系类别。最后一个端点仍属于覆盖范围。选中后若基准系不符、内容损坏或类型不支持，不能改用低优先级数据。跳过未覆盖该时刻的段。
3. [PCKE02](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/FORTRAN/spicelib/pcke02.html) 的三组角度系数复用 GeoCalc 0.2.18 的 `spk.records.chebyshev_record`。保留原始 3-1-3 次序、弧度值和对 TDB 秒的导数。仅在构造旋转时按 GeoCalc 的约定去掉第三角的整圈，商的绝对值达到 2⁵² 时拒绝。由 `frames::pck_axes_to_base` 复用 `frames.rotation.perifocal` 的主动 Z-X-Z 矩阵分解和 `frames.rotation.quaternion`。基准系由描述符指定，未假设其为 ICRF。
4. 通过 `knowledge.status.modules.geometry.binaryPck` 发现接口。`kernel.orientation` 中的 `body` 是 PCK 参考系类别编号，`frame` 是基准系编号。四元数为标量在前，从固连系变换到基准系，方向与 [PCKMAT](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/FORTRAN/spicelib/pckmat.html) 相反。`kernel.state` 和 `kernel.orientation` 共用 `expectedKernelSetSha256` 校验。MCP 无文件装载工具，始终去掉路径。
5. [原生 3 型](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/pck.html) 的时段可以不等长，后三组表示体轴角速度。3 型、20 型和大端格式不在本次姿态求值范围。旧版无格式标记的固定长度角度制样例须显式调用 `BinaryPck::parse_legacy_fixed_degrees`。已保存的工程格式不变。旧姿态结果应从原件重算。证明与回放范围见[主计划 P2cz](superpowers/plans/2026-12-21-mission-foundations.md)。

## P2cy · T2、G2 与 H4 的航天器时钟及内核目录

1. `stkcraft_ephem::spice::Type1Clock::load` 接收负的 NAIF 航天器编号、原始 SCLK 字节与独立保存的 SHA-256。每份文本最多 1 MiB。支持一个数据区内多个编号，逐项完整赋值，显式选择 1 型和时间系统。拒绝追加赋值、重复变量和正负号混用。旧 `Sclk` 只供原固定频率格式使用。
2. [NAIF SCLK](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/sclk.html) 的分区、标定段选择与连续编码计数的双向换算交给 STKCraft-time 0.2.10。直接对应 TDB 时只选时钟。对应 TDT 时还需同样固定 LSK，核对 UTC 政策与全部五项参数后采用时间库的 UNITIM 约定。保留 [SCT2E](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/sct2e_c.html) 和 [SCE2C](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/sce2c_c.html) 的浮点边界，不取整。SPK 的隐式 ET 仍使用自己的已声明约定。
3. 原有小端 [CK 描述符](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/ck.html)入口要求已打开的文件和独立来源绑定。保留 ND=2、NI=6、文件顺序、角速度标志、编码计数和 J2000 起算的 TDB 秒。NI=5 测试入口保持独立。P2ea 扩展内存范围内的读取，并接入原生姿态求值。
4. MCP 和 Skill 通过 `knowledge.status.modules.time.spacecraftClock` 描述 Rust 接口，不接收内核内容或路径。端点不表示整段都有姿态数据。未实现原生 CK 指向求值，未新增 Lean 证明。测试输入和复核命令见[主计划 P2cy](superpowers/plans/2026-12-21-mission-foundations.md)。
5. `spacecraftClock.evidence` 指向同版时间库的 `scientific_evidence`。仅传 `{"algorithm":"sclk"}`。根据[时间库的定理](https://github.com/spacelibres/STKCraft-time/blob/6bf24b632d9e8889a73df5fca00e5ee97fa6dd06/formal/TimeProofs.lean#L412-L427)，`sclk_segment` 只证明固定段、非零速率和尺度下的实数逆变换。`sclk_partition` 和 `sclk_radix` 只涉及整数分区及正进制的商余关系。分段选择、浮点舍入和整条转换仍需另验。`certified` 保持 `false`。

## G2 几何接口

- 保留已打开并核验的文件句柄，只向 GeoCalc 传入选定记录或窗口。宿主负责覆盖、段优先级和轴系。2、3 型采用 GeoCalc 的 `ChebyshevSelection` 并严格检查段覆盖。9、13 型采用 `window_start`。偶数窗口命中节点取前一个区间，奇数窗口等距取较晚节点。按完整文件逐位核对。拒绝外推、畸形目录和非有限结果。
- WGS84 轴长来自 stkcraft-math。将库返回的经度、纬度、高度转换为宿主纬度、经度、高度顺序。求解前排除不唯一的赤道法线。证明摘要纳入 GeoCalc 版本和包校验值。
- [P2ce](superpowers/plans/2026-12-21-mission-foundations.md) 记录回放条件。SCI-027 保持开放。没有数据外发。
- [P2ci](superpowers/plans/2026-12-21-mission-foundations.md) 将站点正算统一到 GeoCalc。天体目录 `BodyId::surface_axes_km` 同时为渲染和状态服务提供赤道、极半径。地球使用 WGS84。其他天体有参考椭球时采用该椭球，否则显式使用目录球体。输入经度从 +X 向 +Y 增大，纬度沿法线定义，高度为沿法线的有符号千米数。未引入地形或任意三轴椭球。
- 场景库和引擎调用 `Scenario::surface_state_body_fixed`。站点、目标和站载传感器的天体固定速度为零。没有旋转模型的天体仍不能输出该状态。`stateContext.sources[].surfaceReference` 记录模型、轴长和正算公式的证据摘要。`object.subpoint` 直接读存储值时，其投影公式列表保持为空。

## E1 与 E2 大气服务

1. 宿主在本地核对授权接收方和含内置系数的 SpaceEnv 程序 SHA-256。在同一会话读取 `spaceenv_workflow` 与 `spaceenv_capabilities`，交给 `stkcraft_modules::atmosphere::SpaceEnv::discover`。版本、工具与状态必须匹配。摘要由宿主独立核对，不能靠服务自报。发现结果不授予访问权。
2. `Engine::hpop_with_spaceenv` 只读试算地球 TLE 卫星。使用最新工程修订、目标状态标识和显式 EOP。目标以场景纪元为准，积分从 TLE 历元出发，可能早于场景起点。宿主对每个试算位置提供可追溯的驱动数据，按修订、对象、确切输入、服务、有效期和剩余次数逐次授权。重复时刻、拒步和反向传播同样审核。仅允许传出所选工具名和数值参数，工程信息、摘要、凭据和原始状态保留在本地。
3. NRLMSISE-00 使用 WGS84 大地高 0–1000 km、经纬度弧度、UTC 年积日与当日秒数、当地视太阳时、昨日实测 F10.7、居中 81 日均值和 Ap。禁止把平太阳时当作视太阳时。不能表示闰秒时拒绝取样。阻力只取含异常氧的 GTD7D。US1976 子集单独使用宿主确认基准的几何高度 0–70 km。两个模型请求高度单位都是米。详见[模型定义](https://github.com/spacelibres/STKCraft-SpaceEnv/blob/3598e1e0c0ab8f4e7b79a3b7e34ae9b3c6c11902/docs/MODELS.md)。
4. 采用地固无风假设。由 `frames` 一次性求出 ITRF 相对速度，物理加速度按向量转回 TEME。模型、输入回显或密度不符均停止。离线重放逐项匹配请求，并核对覆盖程序、模型、EOP、轨道输入、驱动来源、预报标记、顺序取样和输出状态的 SHA-256。摘要不能代替原始证据。
5. `drag:true` 使用旧指数剖面和球形高度。所有工程内的阻力计算都采用场景定向策略，积分区间两端各需额外半秒。独立 `propagate` 使用零 EOP 近似。既有工程仍可读取，启用阻力或 RKF45 的结果需重算。真实 MCP 联调与限制见 [P2cf](superpowers/plans/2026-12-21-mission-foundations.md)。生产宿主授权、跨端重放和独立精度检验分别由 I1、H5、H6 验收。

### P2dl · E2 历史观测驱动

- GFZ `nrlmsise00.gfz.observed.v1` · Fobs / Ap / ap
- 宿主按独立核对的 SHA-256 将 [GFZ JSON](https://kp.gfz.de/en/data) 交给 `GfzArchive::open`，每份最多 2 MiB。接口不读路径、不联网。仅用昨日 Fobs 与以当日为中心的连续 81 个 UTC 日观测值，单位 sfu。缺日、调整值、无效值都不能补入。窗口需要后续 40 天数据，限历史回放。
- 日模式用当日正式 Ap。历史模式还需当前及此前 19 个连续的正式三小时 ap，按 UTC 左闭右开分箱。保留当前及前三档，另求滞后 12–33 和 36–57 小时各八档均值。不插值，不用预报补齐。模型说明、来源与复现见 [P2dl](superpowers/plans/2026-12-21-mission-foundations.md)。
- `Stage::gfz_forcing` 仅在本地组装输入。宿主须为同一试算时刻提供太阳视格林尼治时角、西正弧度、来源摘要和预报标志。继续逐次授权，选择的文件和太阳来源写入回放摘要。总装清单 `modelPins.gfz` 仅登记输入规范。普通轨道状态的 `dragDensityModel` 保留 `unverified` 标记。

### E1 登记输入与授权取样

`knowledge.status.modules.environment.samples` 公布共用入口和物理边界。实际可用性由用户选定的独立服务决定。接入遵循 [SpaceEnv MCP 接口](https://github.com/spacelibres/STKCraft-SpaceEnv/blob/3598e1e0c0ab8f4e7b79a3b7e34ae9b3c6c11902/docs/MCP.md)。

1. 宿主用独立可信清单校验服务程序与数据文件。调用 `Dataset::discover`，传入程序摘要、选定的产品、登记 ID、文件 SHA-256 和同一会话的发现结果。拒绝跨类重名、工具缺失、范围畸形或摘要冲突。回复需再次匹配登记信息。
2. 受信宿主调用 `Engine::sample_spaceenv`。每次本地核对账户、工程修订、接收方、输入、回显策略和授权期限，许可消费一次。服务只收到工具名、登记 ID 和模型所需参数。工程名、对象名、凭据、文件路径、状态来源和内部 TAI 历元均留在本地。
3. `Sample::Magnetic` 和 `object.subpoint` 共用取值路径。地面对象直接读原坐标，轨道对象使用任务快照、显式 EOP 和 WGS84 逆解。缺少经度或历元时拒绝。年积日从 1 起算，十进制年份从 1 月 1 日零时起算。输出为大地北、东、下三个分量及总场强，单位 T，仅含内场。
4. 默认逐值精确匹配。只有宿主显式选用 `FieldEcho::AdjacentBinary64` 并审核后，才允许磁场连续输入的 JSON 回显与原输入相差一个相邻 binary64 值。不得跨越年份、极点或模型范围，不得移动零值。原请求保留在 `request.arguments()`，实际输入保留在 `InternalField.evaluated`。该选项不影响大气和辐射。
5. `Sample::Spectrum` 单独提供来源摘要、历史 L、B/B₀ 和 MeV 阈值。不得用地心距、现代 B/Bmin 或 IGRF 替代。按图谱真实能量节点和服务上限检查，每次最多 256 项。微分谱的两个端点必须均在图谱内。逐项保留顺序、同一能量的重复项及缺测。无地理反演、剂量或当前观测含义。核验记录见 [P2cg](superpowers/plans/2026-12-21-mission-foundations.md)。

## F2 可移植证明包

1. 证明提供方负责 `formal/` 下的 8 个固定输入及 `Stkcraft/Scientific.lean` 的限定命题。使用已审查的源码和固定 Lake 缓存执行 `cargo xtask lean --export-bundle target/scoped.json`。只允许写新文件。导出前完整运行 Lean 审计并匹配已有证据，输出 SHA-256 后另行保存摘要。
2. 交换格式 `stkcraft.mathlib4.scoped.v1` 使用键排序的紧凑 UTF-8 JSON，末尾一个 LF，上限 512 KiB。`sources` 按固定名称保存统一为 LF 的文本和逐文件 SHA-256。`claims` 按声明顺序保存公式 ID、定理名、命题、适用范围、未证明事项与公理。Lean 版本和 mathlib 修订适用于全包。
3. 使用方执行 `cargo xtask mathlib --check-bundle <文件> <已审查的摘要>`。检查器只读数据，不解包到文件系统、不执行 Lean。除核对整包摘要外，还要求命题逐项匹配，并以包内来源重新计算主工程已有的 Rust 绑定。公式实现、回归测试、依赖、常量、具体输出证书和时间轴核验由宿主维护。常规离线检查使用固定版本的独立包。
4. 通过 `knowledge.search` 查询单项证明范围。离线匹配和证明包均不能证明整套算法。变更命题必须另行审查、重跑证明并更新相应证据。导入不能重写注册表或授予提供方权限。

### P2cr · 从独立仓库复核证明

1. 证明库维护 8 个输入、限定命题及生成的 JSON。固定的 `stkcraft-mathlib4` 0.1.0向 Rust 核验工具提供 `SCOPED_V1_JSON` 和 `SCOPED_V1_SHA256`。调用方独立保存审查过的摘要。数值计算不依赖这个包。
2. 主工程执行 `cargo xtask lean --provider <仓库目录> --export-bundle <新文件>`。编译前复用离线导入检查，按已有宿主记录逐项核对。外部模式禁止 `--write-evidence`。只在新的目录中编译规范化后的源码快照。宿主没有本地缓存时，`STKCRAFT_LAKE_PACKAGES` 指向操作者准备的固定版本依赖目录，使用绝对路径。禁止从证据包加载构建脚本、库或缓存路径。
3. 与已审查的 JSON 核对后，在不含本地证明源码的副本重复 F2 离线检查。具体输出证书在主工程单独核验。版本控制见 P2dg。见[验收记录](superpowers/plans/2026-12-21-mission-foundations.md)。

### P2cx · F2 打包核验

独立 Rust 工程离线读取本地 0.1.0 候选包中的 `SCOPED_V1_JSON`，核对独立保存的摘要。用 P2cr 命令从独立仓库重新执行 Lean 4.7.0 审计。48 条限定命题和 6 份具体输出证书通过。重新导出的 76,230 字节与打包内容逐字节相同，SHA-256 为 `0f8676560e56509fe2c27192c164180d52b19ecf91fe0420b7822e1d0aeb359d`。增加一个字节后校验失败。此项不扩大证明范围，不改变发布状态。

### P2cs · 历史时间轴与当前证据

同一条时间轴分别核对归档文件、工程修订、数据来源、公式绑定与输出上下文。旧文件即使通过文件摘要检查，也不能凭此沿用失效的公式绑定。保留原件，从获授权的工程与核验过的数据重算。差集和偏移使用新计算的来源集合摘要。对照时间窗口、成员、筛选和累计值，单独检查新旧证据差异。P2ct 将归档与工程摘要、数据绑定和科学结果比对集中到 `tests/support/timeline_replay.rs`，供引擎和证明工具测试共用。只有证明工具使用 `xtask/src/proofs/archives.rs` 对接只读 MCP。见[验收记录](superpowers/plans/2026-12-21-mission-foundations.md)。

## P2cj · H4 调用点清单

按能力查找主工程中的调用位置。迁移前先在对应行核对输入、执行方和宿主保留的约束。下表只覆盖已逐项检查的路径。H4 仍需完成跨端旧工程回放和线上授权验收。

| 领域 | 主工程调用位置 | 宿主保留职责与禁止重复的工作 |
|---|---|---|
| 时间 | `crates/time/src/epoch.rs`、`lsk.rs`、`spice_model.rs`、`crates/frames/src/finals.rs`、`crates/ephem/src/spice/clock.rs` | 保留工程纪元、日表来源和预报开关。通过 `LskLeap::from_delta_at`、`DailyUt1`、`Type1Clock` 和 `SpiceTimeModel` 使用时间库。禁止为不同终端复制月份解析、闰秒表、UT1 插值或 ET 迭代 |
| 几何 | `crates/ephem/src/spice.rs` 的 `evaluate_record`、`evaluate_states`，`BinaryPck::orientation_at`、`frames::pck_axes_to_base`、`crates/mathlib/src/formulas/frames.rs`，`Scenario::surface_state_body_fixed`、`BodyState::from_translation` | 保留分段覆盖、来源轴系、天体归属和旋转检查。GeoCalc 求值选定记录、转换坐标和提取四元数。渲染中的方向查询走 `latitudinal_km`，不可代替法线纬度 |
| 环境 | `Engine::sample_spaceenv`、`Engine::hpop_with_spaceenv`、`crates/astro/src/propagator.rs` | 宿主按试算点授权并积分。环境服务维护模型与系数。无驱动数据时禁止把本地近似作为服务结果 |
| 形式化 | `xtask/src/proofs.rs` 的 `bind_audit` 与 `cargo xtask mathlib --check-bundle` | 宿主绑定 Rust 实现、依赖和具体输出。界面和 MCP 只读知识包中的证明范围 |
| 空间安全 | `crates/engine/src/safety.rs` 的 `Engine::handoff_spacesafety` | 宿主生成并审核成对状态与协方差。授权一次有效。S2 验收前维持本地交接，无远程发送或重复传播 |
| 工程 | `apps/stkcraft-server/src/service.rs` 的 `Service::route`、`Scenario::from_json_bytes` / `ProjectSources::open` | 私有宿主在进入只读计算前核对访问权和修订。场景库解析工程。禁止在界面、工具或计算库中另建账号验证和存储实现 |

**I1 与 I2 的本地验收**。同一 Rust 接口处理工程列表和保存回执，仅返回工程标识、名称、修订号。外部文件引用须与记录的摘要占位符一致。文件内容使用前仍须另行核验。临时账户回放中，归档 ISS 工程经网页改名后，用桌面端共用读取接口打开第 3 版，分析起点不变。另测过期修订、跨账户拒绝、撤销和含外来文件路径的输入。本地路由测试未覆盖实际安装包、生产登录或公网传输。

## P2cl · 跨端工程装载

1. 工程交换时对副本调用 `Scenario::detach_source_paths`。接收方拒绝带真实路径或不一致占位符的文档。OEM 和 GM 占位符只标识数据，不能从当前目录读取。
2. 宿主核对授权与修订后独立选择本机数据。`Engine::from_project_snapshot` 支持单颗 OEM 卫星和一份每日 EOP，多星需采用 P2cp 的显式清单。这两个兼容入口保留未绑定的 GM。GM 和 CIO 采用 P2cq 入口。缺测不改模型、摘要或预报策略。
3. 归档 ISS 的本地验收使用同一修订，比对网页、桌面只读接口与 MCP 的五项结果。见[验收记录](superpowers/plans/2026-12-21-mission-foundations.md)。生产身份、打包应用和全链路仍按下表验收。

## P2dc · 跨端读取同一修订

- 官方网页、桌面、Rust 和 MCP 选择工程时同时固定工程编号与修订号。已经选定工程的调用只核验该修订，不为检查权限返回全部工程名。工程列表只在进入选择流程和明确刷新时读取。凭据、会话校验与持久化均由私有服务维护。
- 切换修订必须重新取得计算快照。旧修订的任务票据、结果与未保存的编辑不得自动套用到新版。下载链接缺少修订时应重新从工程页获取。工作区按工程计入并发限制，重复修改同一工程不会额外占用名额。
- 宿主必须在读取前与输出前核验当前权限。详见[本机回归](superpowers/plans/2026-12-21-mission-foundations.md)。线上授权仍待验收。

## P2cn · 工程修订与本地交接

1. 已保存的工程用正整数修订号。文本只接受无符号、无前导零的十进制表示。新建请求可以使用 `0`。工程视图、计算、写回和桌面下载使用同一规则。重复或不一致的下载修订号不能选定工程。
2. 私有宿主从当前账户的指定工程修订重新打开快照。协方差必须绑定这一次装载的状态。审核只针对当前接收方、两个有序对象、同一 TAI 时刻的 ICRF 状态与两份完整协方差。会话撤销、修订变化、工程删除或放弃审核都不能交付。
3. 本地 Rust 调用只返回 `EarthIcrfPair` 的数值。确认界面、正式身份服务、远程接收方和交会结果分别验收。本次没有增加网络发送入口。不得把本地审核结果缓存成未来的网络授权。

## P2co · G2 姿态和地方坐标

- 解析星历与 SPK 各自提供平移状态。`BodyState::from_translation` 统一装配姿态和名义自转，缺少定向模型就返回错误。地球使用 `EarthRotation::Equinox` 默认 EOP，实测 EOP 仍需显式传给坐标框架。
- `stkcraft-frames` 提供统一入口。局部坐标由 `enu_matrix` 生成，NED 按北、东、负天排列。旋转矩阵左乘列向量。`rotation_quaternion` 调用 GeoCalc，检查单位长度和三根基轴，拒绝不合格的矩阵。通用矩阵运算和四元数乘法由 `stkcraft-math` 维护。
- AI 读取 `modules.geometry.attitude` 和 `modules.geometry.localAxes` 后按公式编号查询[证明范围](formal-methods.md)。姿态按 wxyz 输出，标量非负。半周附近允许整体变号。旧 `compose` 数组仍是 xyzw，禁止直接互传。

## P2cp · H4 多来源装载

1. 经授权的 Rust 宿主调用 `Engine::from_project_sources(scene, ProjectOems::BySha256(&files), eop)`。每条记录是小写 SHA-256 和本机绝对路径。程序不从对象名称、顺序、工程文档或工具请求推断路径。旧入口委托给同一装载器，单个未标识的路径不用于多颗 OEM 卫星。
2. 场景库维护摘要格式和 `MAX_OEM_SOURCES` 上限。清单最多 16 条，重复摘要、无效路径格式或超限在读文件前拒绝。只访问工程引用的条目。按完整来源身份核验，插值策略不同的对象不共享解算结果。相同身份只读一次。缺失、内容变化或身份错配只影响依赖该来源的对象。
3. 路径仅保存在会话中。重新核验、改名及撤销重做都不改变已选来源。宿主选定的 OEM 和每日 EOP 路径受保存与导出保护。换工程时清空。客户端不获得文件选择权限。

## P2cq · H4 会话数据与核验

1. Rust 宿主在授权后把 OEM、每日 EOP、文本 PCK 清单和可选的本机 CIO 目录交给 `ProjectSources::open`。两个旧接口都委托给它。路径只留在会话中，保存与导出受保护，换工程即清除。工程、命令和 MCP 请求都不能授予文件访问权。
2. 场景库限定最多 32 条 GM 绑定和 4 份 PCK。用小写 SHA-256 选择文件。一次核验中同一路径只读一次，检查摘要、天体变量和以 km³/s² 表示的 binary64 位模式。结果绑定到含动力学约定的完整身份、文档修订及引擎会话。后台报表只复用当前有效的核验结果。TDB 尺度的根数状态仍不可用。
3. 仅当工程选择 CIO 时才结合每日文件装载三张固定摘要的 IERS 表。复用坐标框架的表装载器和 `eop.load`。数据缺失或无效时保留原策略，停止依赖它的计算，不改用其他模型或推测观测值。见[回放范围](superpowers/plans/2026-12-21-mission-foundations.md)。

## P2cu · H4 工程打开与日表恢复

1. 本机受信文件由 `Engine::open_native_project` 打开。桌面、CLI 渲染与报告、MCP 启动和计算服务共用该入口。只有宿主可以在启动时附加本地日表。工程路径不能无损表示为 UTF-8 时拒绝打开。用户显式编辑仍走 `eop.load`。
2. 指定日表时先隔离装载。按工程记录的 SHA-256、地球自转模型和预报策略核验，全部成功才切换工程。失败保留先前会话和历史。成功只更新一次场景修订，撤销栈为空。日表路径由会话保护，源文件内容变化后也不准覆盖。调用方重新读取快照，不推算修订号。
3. 网络工程和其他脱离路径的快照仍由获授权的宿主使用 `ProjectSources::open`。两者共用 `restore_project_eop`。快照在缺表时保留与日表无关的计算能力。不得将上传内容直接交给原生文件入口，也不得通过工具参数获取本机数据路径。

## P2cv 与 P2cw · 环境服务本地回放

- **E1**。通过已登记的独立 SpaceEnv 进程核对内磁场与历史辐射谱，保留谱中的缺测值。每次取样都核对工程授权和确切的请求参数。
- **E2 与 H4**。使用 ISS 历史 TLE、固定的地球定向日表及 P2cf 测试驱动，执行十秒 RK4 试算。四次密度请求分别审核。两个中点时刻相同，高度不同。服务关闭后，桌面会话对同一修订重新授权，离线读取网页会话的内存记录。请求顺序、来源摘要与最终状态一致。改变输入、切换工程或使用过期修订均被拒绝。
- **边界**。测试回调提供确认。固定驱动不能反映实测活动。这一验收只覆盖本地宿主行为。线上登录、操作者审核、跨机器回放和独立精度检验仍待完成。

## 工程量与顺序

共 18 个交付项，按 6 个领域各 2 项和总装 6 项管理。同一编号只在此表登记一次。按前置关系列序，条件未满足时保留现有已验证路径。已接入只覆盖表中列明的能力。

责任方沿用 `knowledge.status.modules` 的键名。同一编号只有一个责任方，`host` 表示由主工程总装。运行 `cargo test -p xtask --bin xtask module_assembly` 核对两种语言的编号、归属和前置顺序。

用 `cargo xtask assembly` 从本次构建的中英文表直接导出一份 UTF-8 JSON。六个子工程按 `id` 引用任务，按 `owner` 筛选分工。清单版本为 `stkcraft.assembly.v1`，`workspaceVersion`、`planRevision` 和 `updated` 分别标识工程版本、计划修订和日期。`items` 按表格顺序列出直接前置项 `requires`、双语交付条件 `deliverable` 与状态 `status`。`itemCount` 和 `countsByOwner` 只统计交付项数。状态是文字记录，不得推断工时、完成率或实际授权。只消费命令成功退出后的完整输出。

H4 依赖 H3 的独立 Cargo 调用验证。每条前置关系只能引用更早的行，所有交付项最终必须汇入 H6。中英文修订、编号、归属或依赖不一致时停止导出。说明和证据仍须人工复核。

| 编号 | 责任方 | 前置 | 唯一交付物及退出条件 | 状态 |
|---|---|---|---|---|
| H1 | host | 无 | 模块入口及 Cargo 分层检查，拒绝别名、平台与开发依赖绕过入口 | 已接入。P2dk 核对总装修订与双语历史，P2dm 离线核验组件证据 |
| H2 | host | H1 | 引擎、只读 MCP 与 Skill 读同一静态目录，私有项不返回用户资料 | 已接入 |
| T1 | time | H1 | 移除手写闰秒表和 UTC 双向算法，遍历历史转换，检查纪元、闰秒与越界 | 已接入 |
| G1 | geometry | H1 | 删除相机和非地球传感器重复球面转换，验证极点、零向量和非法输入 | 已接入 |
| F1 | formal | T1 | 整数纪元换算的定义域、纳秒余数、双向恢复及溢出边界，执行 Lean 公理审计 | 已核验 Stkcraft.module_epoch |
| H3 | host | T1、G1 | 外部 Cargo 客户端以固定 LSK 和 DE440s 核对状态、时间与方向 | 已回放 |
| T2 | time | T1、F1 | 逐项迁移 `time/spice_model.rs`、`frames/finals.rs` 的同义能力。验证 ET 正反解、导数、EOP 缺测和预报，验证前保留不同模型 | UT1、隐式 ET 与外部 LSK 日期已接入并回放。见 P2ck。P2cy 已接入 1 型 SCLK。P2dx 统一公历日号与年积日检查。P2dy 统一 Bulletin A 的 UT1 解码与预报检查。P2dz 统一两行根数历元解码与十进制刻度 P2ee 核验 ET 请求和两项历元限值。 P2ef 核验原始请求回放。 |
| G2 | geometry | G1、T2 | 迁移 `ephem/spice.rs` 求值与 `frames` 同义坐标变换。保留文件校验、分块读取、轴系约束，逐个类型比对位置速度 | 已接入四种 SPK、WGS84、天体站点与姿态。选窗见 P2ce，站点见 P2ci，定向见 P2co。P2cz 核验二进制 PCK 2 型。P2ea 接入 CK 快照和受检方向  P2ed 核对时钟窗口与输出轴。 P2ef 核验原始请求回放。 P2eg 检查角速度差异。 P2eh 审核读取历史前提。 P2ei 统一读取文本常数。 |
| E1 | environment | H2、T1 | 由授权宿主发现环境服务，验证工具、系数摘要、坐标、输入历元与模型范围，拒绝缺项 | 大气、两份磁场系数和四份图谱的本地服务已核验。P2cv 通过逐次审核。线上鉴权见 I1 |
| E2 | environment | E1、G2 | 为 `astro/propagator.rs` 提供指定模型的密度样本，分开验证阻力单位、相对速度、缺测与重放，禁止把旧指数近似标成 NRLMSISE | P2cf 核验大气接口。P2cw 完成本机跨会话逐次审核与离线回放。P2dl 验证 GFZ 观测驱动 |
| S1 | safety | H1 | 定义独立服务边界。复用任务状态和 CCSDS 协方差顺序，拒绝不完整、不匹配或未获授权的数据对 | 已验证本地合同。P2dr 核验两种 OPM 编码的完整性。P2ds 核对两份原文与同一任务快照 |
| F2 | formal | F1 | 独立证明仓发布可固定的证据包后，按公式 ID、源码摘要和公理集导入，移除本地同一定理副本 | P2dg 接入固定的 0.1.0 证据包，已移除重复证明输入。P2dp 接入 0.1.1 协方差递归命题。P2dq 接入 0.1.2 有限字段缩放证明。P2ea 单独核验 0.1.5 的 CK 整数定理。P2eb 核验 0.1.6 独立四元数实数命题  P2ed 核对时钟窗口与输出轴。 P2ee 核验 ET 请求和两项历元限值。 P2ef 核验原始请求回放。 P2eh 审核读取历史前提。 P2ei 复用两条有序查找命题。 |
| I1 | identity | H2 | 两端共用官方登录和工程授权，在私有服务验证拒绝、吊销、越权和最小返回字段 | P2dc 已核验本地拒绝、撤销和单工程核验的空响应，线上待验 |
| I2 | identity | I1 | 共用工程列表、打开、保存、修订前提、冲突响应和跨端恢复，验证跨账户隔离 | 已核验本地隔离、冲突和重开，P2cn 统一修订号规则，P2dc 核验跨端下载及连续切换修订，线上待验 |
| S2 | safety | S1、G2、I1 | 私有宿主核对服务与传输，验证协方差半正定性，按独立参考值核验交会时间、错失距离与碰撞概率。禁止另起轨道传播 | P2cm 已验证半正定性，P2cn 已核对本地逐次审核。服务与结果核验等待 I1 |
| H4 | host | H3、T2、G2、I1 | 宿主只保留工程编排和数据装载，清点调用点，移除重复模型并回放旧工程 | P2cj 清点六条路径，P2cl 和 P2cp 统一单源及多源快照装载，P2co 统一姿态装配。P2cq 接入 GM 与 CIO。P2ct 通过 Rust 和 MCP 回放两份工程。P2cu 统一原生工程打开与日表恢复。P2cw 完成大气试算回放。P2cy 统一 DAF 目录。P2cz 统一位置和姿态的内核集合校验。P2da 统一 TLE 诊断与解析轨道几何。P2db 统一 J2 长期项和二阶重力。P2de 统一 SGP4 并修正深空共振。P2df 统一传播配置与回读。P2dh 修复 4 阶与 8 阶重力，统一模型版本。P2di 统一日月摄动、光压和输入摘要。P2dt 统一地平角。等待 I1 与完整回放。P2ef 核验原始请求回放。 P2eg 检查角速度差异。 P2eh 审核读取历史前提。 P2ei 统一只读常数查询。 |
| H5 | host | H4、E2、S2、I2 | 桌面、网页、CLI、MCP 对同一授权工程回放，逐值比对输入来源、结果和失败语义 | 等待前置 |
| H6 | host | H5、F2 | 固定兼容版本、迁移和回退清单，完成分层、CI、证明、许可和独立科学验收 | 等待前置 |

## 检查入口

- `cargo xtask layers` 检查直接 Cargo 依赖方向。它不能识别手写的等价算法，移除重复公式仍需逐项评审。
- `cargo test --manifest-path crates/time/Cargo.toml` 选择本地同名时间适配器。`cargo test -p stkcraft-modules --no-default-features` 检查最小依赖。
- `cargo xtask ci` 检查宿主、WASM 和知识包。`cargo xtask lean` 单独复核指定定理。未量测的 STK 一致性和未证明的整套算法保持未验证。
