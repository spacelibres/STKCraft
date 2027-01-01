<h1 align="center">STKCraft</h1>

<p align="center">
  纯 Rust 航天任务分析库与工作台<br>
  <a href="docs/en/README.md">English</a> · <a href="#任务工作台">界面实拍</a> · <a href="#架构">架构</a> · <a href="#agentmcp-与-cli">MCP 与 CLI</a> · <a href="CHANGELOG.md">变更记录</a>
</p>

[![三维地球、国际空间站轨道和马德里地面站](docs/screenshots/zh-earth.png)](docs/screenshots/zh-earth.png)

## 任务工作台

**三维场景与分层时间轴**　同一条时间线串联场景时段、地球定向数据与两座地面站的过站窗口。红色游标标记当前时刻。收起浮窗即可查看完整轨道。

[![三维场景上的浮动时间轴，分别显示地球定向数据、Goldstone 和 Madrid 到 ISS 的过站窗口](docs/screenshots/zh-timeline.png)](docs/screenshots/zh-timeline.png)

**星座成员**　在场景树选中 Ground Network，勾选 Goldstone 和 Madrid。两站可以一起参与可见性计算，挂载的传感器可单独选择。

[![星座属性浮窗中选中两座地面站，左侧场景树和中间地球轨道仍可见](docs/screenshots/zh-constellation.png)](docs/screenshots/zh-constellation.png)

**多跳链路** 在时间轴固定有向视线轨道，输入名称并点击“将轨道存为链路”。选择最长或最短剩余时间，再用时钟图标打开采样。蓝色轨道显示完整路径的可用时段，下面两轨分别显示按窗口边界和按采样时刻选择的路径。红色斜线标出原窗口到期后仍在显示的部分。

[![3D 场景中两段 ISS 连线与属性面板标记和时间轴采样路径同步，点击轨道标题可切换显示](docs/screenshots/zh-chain.png)](docs/screenshots/zh-chain.png)

**网页回放** 打开已授权工程，选择保存的链路并计算。点击结果轨标题可切换地球上的连线，点击片段可跳到对应时刻。收起浮动时间轴后，三维场景继续运行。下图采自本地测试会话。

[![网页工作区中 ISS 与两座地面站的实时连线，以及完整链路、连续选路和 300 秒采样轨](docs/screenshots/web-chain.png)](docs/screenshots/web-chain.png)

**卫星光照** 选中地球卫星，点击太阳图标。点击日照、半影或本影片段，三维视图会跳到片段内部。图中使用历史 ISS 轨道样例和 DE440s。详见[数据来源与精度限制](docs/lighting-times.md)。

| 桌面 · 日照 | 网页 · 本影 |
| :--- | :--- |
| [![ISS 在三维轨道上的位置和当前日照时段](docs/screenshots/zh-lighting.png)](docs/screenshots/zh-lighting.png) | [![选中本影片段后，卫星标签和浮动时间轴指向同一时刻](docs/screenshots/web-lighting.png)](docs/screenshots/web-lighting.png) |

**光照约束** 同一组 ISS → GPS 对象保存为三条轨道，从上到下分别筛选 ISS 日照、半影和本影。示例单独演示光照条件，未启用视线遮挡。

[![浮动时间轴上同一对对象的三种光照条件与窗口](docs/screenshots/web-lighting-access.png)](docs/screenshots/web-lighting-access.png)

**[方位角范围](docs/access-angles.md)** 三条轨道使用同一组历史 ISS → GPS 样例。从上到下，ISS 端的方位角范围分别为 90° 至 270°、270° 经 0° 至 90°、320° 经 0° 至 40°。点击蓝色窗口即可同步三维视图。为单独观察角度条件，示例关闭了地球遮挡判断。

[![浮动时间轴选中航天器方位角窗口并同步三维视图](docs/screenshots/web-angles.png)](docs/screenshots/web-angles.png)

**[双端时间约束](docs/access-time.md)** 绿色轨道展示 ISS 端的 4 段可用时段。黄色轨道扣除 GPS 端停机后得到 8 段，蓝色轨道保留其中至少 30 分钟的 5 段。点击蓝色片段，三维视图同步到第 46 分钟。日程为演示输入，使用默认零地球定向参数，未启用地球遮挡。

[![端点日程和持续时间筛选结果叠加在三维视图上](docs/screenshots/web-access-time.png)](docs/screenshots/web-access-time.png)

<details>
<summary>在窗口面板导出当前图层的 STK 时段文件</summary>

点击表格上方的下载图标，得到蓝色图层的 5 段 UTCG 时段。桌面访问面板可把同一个 `.int` 文件读为包含或排除条件。见[文件时间基准](docs/access-time.md#stk-时段文件)。

[![当前图层的时段下载、窗口边界与三维时钟](docs/screenshots/web-intervals.png)](docs/screenshots/web-intervals.png)

</details>

| 地面轨迹 | 土星系统 |
| :--- | :--- |
| [![世界地图上显示卫星星下点轨迹与地面站位置](docs/screenshots/zh-ground-track.png)](docs/screenshots/zh-ground-track.png) | [![以土星为中心查看行星环和多颗卫星轨道](docs/screenshots/zh-saturn.png)](docs/screenshots/zh-saturn.png) |
| **可见性分析** | **轨道报告** |
| [![Goldstone 至 ISS 的约束条件、窗口起止时刻和持续时间](docs/screenshots/zh-access.png)](docs/screenshots/zh-access.png) | [![ISS 轨道报告预览，按 TAI 分钟列出 ICRF 坐标，单位为千米](docs/screenshots/zh-orbit-report.png)](docs/screenshots/zh-orbit-report.png) |

图中两个合成地面站 West 和 East 都位于北纬 30°、高 0 km，分别位于东经 10° 和 11°。为展示切换，选取从历元后第 96 到 210 个 TAI 分钟的区间，起点时 ISS 和 GPS BIIR-5 两条路径同时可用。最短策略切换 1 次，最长策略 0 次，覆盖时长相同。空档后重连不计为切换。

截图用 300 秒步长放大采样差异。点击步长右侧的“补入所有路径边界”，采样点从 23 个增至 27 个，本例的漏显和过期显示均归零。此操作只改进已求窗口的显示，不改变轨道模型或原始连接的 1 秒求解容差。

点击任一截图查看原图。桌面与网页截图均使用历史轨道根数。星座、链路、光照和方位角示例使用默认的零地球定向参数。其余截图采用 IERS Bulletin A 预报值。画面用于展示操作流程，任务精度及与 Ansys STK 的一致性仍待独立验证。[素材署名](ATTRIBUTION.md#readme-screenshots)

### 工程与版本

各模块通过 PR 合入各自的 `main`。开发和集成从 `main` 开始，按[总装清单](docs/module-assembly.md)锁定依赖版本与证据。工作分支只用于评审，合并后核对提交再清理。版本与回退规则见[版本管理](docs/versioning-and-changelog.md)。

[全局规划](docs/project-plan.md) · [设计校准](docs/design-realignment.md) · [科学交换](docs/scientific-data-exchange.md) · [统一后台](docs/runtime-and-data-services.md) · [文档索引](#设计规划书文档索引)

> [!IMPORTANT]
> 项目处于基础统一阶段。下面的能力表和百分比是设计目标。已验证的范围以[变更记录](CHANGELOG.md)为准。桌面端与 Web 共用计算接口，离线 Web 的能力范围单独验收。

## 为什么 STKCraft

- **对标的是工作流，不是截图。** 基准是 **Ansys STK 13.1.0（2026 R1 基线）**。STK 的价值在场景—轨道—传感器—访问—覆盖—报告的闭环，
  以及在关键任务上可核查的数值精度。STKCraft 以同一套对象模型（Scenario、Satellite、
  Facility、Sensor、Access……）重建这条闭环，并用公开规范和可复现的测试证明精度，
  而不是宣称"看起来一样"。
- **CCSDS 全面、标准可插。** V0.1.0 就交付 CCSDS NDM 全族读写、时间码、NAIF/SPICE 内核，以及**用户资料库**：把自有标准/规范资料导入后，成为校验依据与 AI 检索语料，报告标注文档号、版本与哈希。
  STK 的 `.sc` 是闭源场景目录，V0.1.0 只做实验性只读导入，且失败必须干净报错。
- **跨平台。** STK 桌面版只运行在 Windows；STKCraft 原生运行于 macOS、Windows、Linux 和 FreeBSD，
  同一个引擎可编译为 WASM，在浏览器里查看场景。
- **为 Agent 设计。** 每个用户可见动作都是一条 `CommandSpec`：菜单、快捷键、命令行、CLI、
  控制通道和 MCP 走同一张命令表。Agent 可以建场景、传播轨道、算访问、导报告、截图核对，
  全过程无头运行。
- **工程格式互通。** V0.1.0 只读导入 STK 的 `.sc` 场景目录（对象树/时间/属性/可推导轨道，未知项逐项报告），原生工程格式是我们自己的 `.stkcraft`；CCSDS 没有工程/项目标准，只有消息与封装标准（NDM / XFDU），我们照此采纳与说明。
- **公式可审计、系统可被 AI 读懂。** `stkcraft-mathlib` 里每个公式都有出处（书/论文/标准：章节页码/DOI）、假设、单位、测试与 used_by；核心恒等式另由 **mathlib4/Lean 4** 形式化证明（`stkcraft-formal`，Apache-2.0，只作证明层、不进产品）；`knowledge` 把命令目录、对象 schema、公式与 skills 组成自描述知识包，AI 先读它再回答。
- **大模型可换，默认离线。** 首接 **DeepSeek**：基于资料库与场景上下文做 RAG 问答、给出可引用的命令建议；默认关闭，需显式配置 API key 与同意发送范围，AI 从不自动执行命令。
- **时间政策自动跟进。** 第 28 届 CGPM 决定 2027-05-20 起停止闰秒；STKCraft 用版本化表自动冻结（TAI−UTC=37 s），不写定制算法，2027 前后边界都有测试。
- **与 ArtCraft 套件无缝连接。** 注册 ArtCraft Launcher catalog/桌面入口/文件类型，通过各 app 的 MCP/控制通道与共享 craft-libs 互调；中文是工作语言，正式版本另提供完整英文文档。
- **免费且可审计。** MIT OR Apache-2.0，无账号、无订阅、无遥测；净室实现，不复制 STK 的代码、资源、字符串或数据。

## V0.1.0 核心系统

V0.1.0 是**核心系统版本**：把"建场景—建对象—传播—访问—可视化—报告—保存—自动化"跑通，并**在这一版就完成 CCSDS 全族、SPICE 内核、用户资料库、DeepSeek、mathlib（含 mathlib4/Lean 形式化层）、knowledge/skills、STK 工程格式导入、闰秒新政策、英文正式文档、版本/字体/格式统一与 ArtCraft 套件注册**；Astrogator、Coverage、RF 等模块仍留后续版本。完整范围见 [docs/roadmap.md](docs/roadmap.md#v010-核心系统里程碑)。

| 能力 | V0.1.0 交付内容 |
|---|---|
| 场景与时间 | 历元/起止时间/步长；UTC/TAI/GPS 与闰秒，TT 最小换算（TDB 在 V0.2）；**2027-05-20 起自动按 CGPM-2026 政策冻结闰秒（不再写新算法）**；ISO 8601、UTCG、JD、MJD；播放/步进/跳转/循环 |
| 天体、坐标与星历 | 地球/月球/太阳/行星；ICRF/J2000、ITRF、TOD/MOD、TEME、站心 NED/ENU、自定义坐标链；IERS EOP 与 IAU 2006/2000A |
| 轨道传播 | TwoBody、J2、J4、SGP4（TLE）、数值 HPOP（J2–J4/8×8 重力场、阻力、光压、日月三体）；星下点 |
| 设施、目标与传感器 | Facility、Target、AreaTarget（基础）、Sensor（圆锥/矩形视场，固定/跟踪视轴） |
| 访问 | 仰角/方位/距离/距离变化率/视线/太阳高度角/地影/时间窗约束；区间报告与图表；2D/3D 链路 |
| 3D/2D 可视化 | 地球、星空、轨道、星下点、传感器视场、访问连线、昼夜；地固/惯性相机；2D 地图与地面轨迹 |
| 报告与输出 | 对象/轨道/访问报告（TXT/CSV）；时间序列图表（SVG/PNG） |
| 文件与互操作 | 原生 `.stkcraft`（版本化容器、迁移、原子写）；TLE/CSV 导入；报告导出；**STK `.sc` 场景目录只读导入**（未知项报告、不写回） |
| mathlib（公共库） | `stkcraft-mathlib`（Rust 运行时）：公式注册表 id/符号/出处/假设/单位/测试/used_by；**`stkcraft-formal`（Lean 4 + mathlib4）**：核心恒等式的定义与证明，FormulaSpec 增加 `lean`/`proofStatus`；mathlib4 只作形式化层，不进产品 |
| knowledge + 对象 skills | 系统知识包（命令目录/对象 schema/mathlib/skills）；每个对象一个 `skill.json`（属性/命令/约束/示例/公式），AI 先读知识包 |
| CCSDS 全面合规 | NDM 全族读写（OPM/OMM/OEM、AEM/APM/ACM、TDM、NDM/XML）、CDM/RDM/PRM 读、301.0-B-4 时间码、一致性套件与负向用例 |
| NAIF/SPICE 内核 | 自研读取 SPK 2/3/9/13、BPC/文本 PCK、FK、LSK、CK、meta-kernel；内核下载/校验/署名 |
| 用户资料库 | 导入 PDF/文本/XML/KVN/JSON Schema；SHA-256、元数据、全文索引、provenance；local-first、只读、默认不外发 |
| 大模型（DeepSeek） | RAG 问答（引用文档号/版本/哈希）、命令建议需用户确认；默认关闭、可离线降级 |
| 自动化 | 命令注册表；本地控制通道（token 鉴权）；CLI；MCP server（含 skills/知识资源）；无头计算 |
| 时间与版本合规 | CGPM-2026 闰秒冻结、表驱动、边界测试；版本唯一来源 + release 分支 + 合并 PR 生成 release notes（每个内部迭代维护 CHANGELOG） |
| 英文正式文档 | 中文工作文档 + `docs/en/` 英文镜像，发布前人工审校，CI 检查两套齐全 |
| 字体与统一格式 | craft-fonts 可选输入（OFL，无字体入库）、字号/等宽数字/图标/品牌色、文档与代码格式（rustfmt/clippy） |
| ArtCraft 套件 | launcher catalog/桌面入口/文件类型注册；只读发现与用户触发的跨应用调用（MCP/控制通道），V0.2 深化 |

**不在 V0.1.0**：Astrogator（机动/目标求解）、Coverage、RF/通信与 Radar、EOIR、Missile、
交会与碰撞、OD 定轨、完整 Chains 功能、STK Engine/COM/Python API、地形/影像库、插件 SDK、
STK Connect 兼容、全语言本地化（DSK 形貌内核也留后续）。版本阶梯见 [docs/roadmap.md](docs/roadmap.md#版本阶梯)。

## 对标数字（目标）

本表是**设计期目标**，不是实测。V0.1.0 交付后按实测替换，并把方法记录在
[docs/target-app-parity.md](docs/target-app-parity.md)。

| 指标 | V0.1.0 目标 | 口径 |
|---|---:|---|
| 功能广度（STK 菜单/命令目录命中率） | **≈ 17%**（≈ 90 / 540 项；仅 STK 同功能项 60/540 ≈11%） | 黑盒实测 STK 目录；M0 前按公开文档估算 |
| 就绪度（ready for real work） | **≈ 30%**（30.1） | 十个维度加权，[方法](docs/target-app-parity.md) |
| 主流从业者（任务分析员） | **≈ 24%** | 核心工作流深度 × 交互/数值/文件交换折扣 |
| 基础用户 | **≈ 40%** | 核心功能 ≈ 55% × 启动/可发现性/打开他人文件折扣 |
| V0.1.0 剩余 | **1,260–1,950 agent-hours** | 70% 可并行 → 约 395–610 h 墙钟 |
| 全对标剩余 | **3,840–5,890 agent-hours** | 约 65% 可并行 → 约 1,200–1,840 h 墙钟 |

为什么是约三成：STK 的 Astrogator、覆盖、RF/雷达、EOIR、导弹与 OD 加起来约占加权功能
的 32%，V0.1.0 明确不做；但 CCSDS/SPICE/资料库/AI/mathlib/知识系统、闰秒新政策、英文正式文档与套件互联让核心系统的可核查面明显变大。把核心闭环做扎实，比把 20 个模块都做成演示更有价值。

## 架构

纯 Rust，分层 crate，UI 可替换：

```text
L0  math / time / frames / ephem / astro    数学基础、时间、坐标、星历（含 SPICE 内核）、轨道力学
L0/L1 mathlib                                公式注册表（出处/假设/单位/测试/used_by）
     formal（Lean 4 + mathlib4）              核心恒等式的定义与证明（不进入产品二进制）
L1  scenario / access                        对象模型、约束与访问区间
L2  render / report                          3D/2D 渲染、报告与图表
L2/L3 knowledge                              系统知识包、对象 skills、检索
L3  formats（CCSDS NDM）/ standards / engine   标准消息、用户资料库、项目文件、命令注册表
L4  automation / mcp / ai / suite            控制通道、CLI、MCP、DeepSeek/RAG、launcher/跨应用
L5  ui-egui                                  egui 壳（可替换）
    apps                                     stkcraft / stkcraft-cli / stkcraft-web
```

分层由 `cargo xtask layers` 强制；L5 以下不依赖 egui。完整设计见
[docs/architecture.md](docs/architecture.md)。

## Agent、MCP 与 CLI

同一个命令注册表，三条通道：

- **控制通道**：`stkcraft --control PORT`，JSON-lines，仅回环 + token 鉴权。
  协议见 [docs/control-protocol.md](docs/control-protocol.md)。
- **CLI**：`stkcraft-cli run --script ...`、`info`、`export`、`report`、`convert`、`mcp`。
  见 [docs/cli.md](docs/cli.md)。
- 通过 `stkcraft-cli mcp --read-only --project mission.stkcraft` 启动本机 [MCP 服务](docs/mcp.md)。其他 Rust 工程可直接调用 `stkcraft_mcp::serve`。仓库的 [`$stkcraft` 技能](.agents/skills/stkcraft/SKILL.md)指导输入核查、分轨重算和报告复核。

示例（设计目标，V0.1.0 实现）：

```json
{"id":1,"token":"<token>","method":"scenario.new","params":{"name":"demo","start":"2026-01-01T00:00:00Z","stop":"2026-01-08T00:00:00Z"}}
{"id":2,"token":"<token>","method":"object.create","params":{"type":"satellite","name":"Sat1","props":{"propagator":"SGP4","tle":["1 25544U ...","2 25544 ..."]}}}
{"id":3,"token":"<token>","method":"access.compute","params":{"from":"Scenario/Facility1","to":"Scenario/Sat1","constraints":{"minElevationDeg":10}}}
{"id":4,"token":"<token>","method":"ui.screenshot","params":{"path":"shot.png"}}
```

每条请求都带会话 token：`--control PORT` 启动时在 settings 目录写入 `control-token-<port>.txt`
（仅属主可读 0600），客户端读取后放进 `token` 字段；缺失或错误回 `unauthorized` 并断开连接。

## 设计规划书文档索引

| 文档 | 内容 |
|---|---|
| [ROADMAP.md](ROADMAP.md) | 一页摘要：阶段、对标数字、V0.1.0 里程碑、后续工作 |
| [docs/roadmap.md](docs/roadmap.md) | 里程碑 M0–M17、9 条验收门、V0.2.0–V1.0.0 版本阶梯、Beta 检查表 |
| [docs/architecture.md](docs/architecture.md) | 分层、数据模型、时间/坐标、传播、访问、渲染、文件、自动化、安全 |
| [docs/build-storage.md](docs/build-storage.md) | 构建缓存、空间控制及按需调试 |
| [docs/target-app-parity.md](docs/target-app-parity.md) | 对标方法与权重、十维度、十三领域、受众模型、工时校准 |
| [docs/parity-checklist.md](docs/parity-checklist.md) | STK 菜单/命令目录口径与 V0.1.0 命中清单（M0 起自动生成） |
| [docs/ui-parity.md](docs/ui-parity.md) | 界面布局与交互对照：对象浏览器、3D/2D 窗口、时间条、访问工具、报告 |
| [docs/gaps.md](docs/gaps.md) | 全部已知缺口，按编号与优先级排列，是工作清单 |
| [docs/file-format-parity.md](docs/file-format-parity.md) | 原生格式、CCSDS NDM 族、NAIF/SPICE 内核、`.sc` 策略、矩阵与语料计划 |
| [docs/ccsds-parity.md](docs/ccsds-parity.md) | CCSDS 采纳矩阵与一致性计划：NDM/ADM/TDM/CDM、时间码、测试与版本对应 |
| [docs/ccsds-standards.md](docs/ccsds-standards.md) | 本地 CCSDS 规范库索引：496 份文档、244 个文档号、SHA-256 校验和 |
| [docs/leap-seconds.md](docs/leap-seconds.md) | 闰秒政策：CGPM-2026、2027-05-20 冻结、表驱动与边界测试 |
| [docs/versioning-and-changelog.md](docs/versioning-and-changelog.md) | 用户确定的内部/中期/大版本规程，每轮 CHANGELOG 与独立发布流程 |
| [docs/project-plan.md](docs/project-plan.md) | 基础优先的职责、已知偏差、迁移/淘汰顺序与验收 |
| [docs/design-review.md](docs/design-review.md) | 设计/路线缺陷、修复、反例证据与剩余验收 |
| [CHANGELOG.md](CHANGELOG.md) | 已验证内部迭代记录与限制 |
| [docs/documentation.md](docs/documentation.md) | 中文工作文档 + 英文正式文档（docs/en）与翻译审校流程 |
| [docs/typography-and-style.md](docs/typography-and-style.md) | craft-fonts、字号/等宽数字、图标/品牌色、文档与代码统一格式 |
| [docs/suite-integration.md](docs/suite-integration.md) | ArtCraft 套件互联：launcher catalog、跨应用 MCP/控制通道、安全边界 |
| [docs/mathlib.md](docs/mathlib.md) | 数学公式公共库：FormulaSpec、出处规范、测试与 used_by、发布策略 |
| [docs/formal-methods.md](docs/formal-methods.md) | mathlib4/Lean 4 形式化层：核心恒等式、证明门、许可与诚实边界 |
| [docs/knowledge-and-skills.md](docs/knowledge-and-skills.md) | 系统知识包与对象 skills：每个对象一个 skill，AI 先读知识包 |
| [docs/standards-library.md](docs/standards-library.md) | 用户资料库：格式、元数据、索引、provenance、安全与许可 |
| [docs/ai.md](docs/ai.md) | 大模型接入：DeepSeek provider、RAG、工具、隐私、离线降级与评估 |
| [docs/hardware-parity.md](docs/hardware-parity.md) | 性能基准、平台矩阵、测试方法 |
| [docs/localization-parity.md](docs/localization-parity.md) | 语言矩阵、i18n 机制、术语表 |
| [docs/control-protocol.md](docs/control-protocol.md) | 本地控制通道协议 |
| [docs/cli.md](docs/cli.md) | 命令行与脚本 |
| [docs/mcp.md](docs/mcp.md) | MCP server 工具与资源 |
| [docs/releasing.md](docs/releasing.md) | 版本号、产物、签名、CI、发布检查表 |
| [docs/contributors.md](docs/contributors.md) | 贡献者记录机制 |
| [docs/adr/0001-clean-room-and-open-standards.md](docs/adr/0001-clean-room-and-open-standards.md) | 净室边界与公开规范决策 |
| [docs/adr/0002-ccsds-first-and-spice-kernels.md](docs/adr/0002-ccsds-first-and-spice-kernels.md) | CCSDS-first、自研 SPICE 内核读取与依赖许可决策 |
| [docs/adr/0003-standards-library-and-deepseek.md](docs/adr/0003-standards-library-and-deepseek.md) | 用户资料库与 DeepSeek 接入决策 |
| [docs/adr/0004-project-formats.md](docs/adr/0004-project-formats.md) | STK `.sc` 只读导入、自有 `.stkcraft`、CCSDS 无项目标准与 XFDU 边界 |
| [docs/adr/0005-mathlib-and-skills.md](docs/adr/0005-mathlib-and-skills.md) | mathlib 出处门禁与 knowledge/skills 单一事实源 |
| [docs/adr/0006-leap-second-policy.md](docs/adr/0006-leap-second-policy.md) | 闰秒冻结与表驱动时间政策 |
| [docs/adr/0007-mathlib4-lean.md](docs/adr/0007-mathlib4-lean.md) | mathlib4 只作形式化层、不进运行时 |
| [AGENTS.md](AGENTS.md) | 工程规则（Craft house rules + STKCraft 专有规则） |

## 标准符合性

STKCraft 严格采用 [storytold](https://github.com/storytold) Craft 系列的标准：

- **工程规则**：`AGENTS.md` 内嵌 craft-contrib 的 house-rules core 与 rust 两个原文块（带来源
  与哈希标记），仓库自有规则只能更严。见 [AGENTS.md](AGENTS.md)。
- **文档结构**：与 cadcraft、gridcraft、deckcraft 等姊妹项目同构——`README.md`、`ROADMAP.md`、
  `docs/{architecture,target-app-parity,parity-checklist,gaps,roadmap,ui-parity,file-format-parity,
  hardware-parity,localization-parity,ccsds-parity,ccsds-standards,mathlib,knowledge-and-skills,control-protocol,cli,mcp,releasing,contributors}.md`、`docs/adr/`。
- **文档约定**：每篇文档在标题后首行状态行（Last reviewed / Last updated / Change / Target）、末节 `## Revision history`、量化的 measured/estimated/target 标注、
  诚实的缺口语言；进度日志按 RFC-0017 用 `docs/progress.d/` 片段维护。
- [地球卫星光照时段](docs/lighting-times.md)提供日照、半影和本影的 UTC 起止、TAI 时长和边界范围。
- [轨道对测](docs/orbit-comparison.md)由验收者本地执行。先固定计划，再测量和回放。公开样本不计入 STK 实测。
- `cargo xtask ci` 检查格式、Clippy、测试、资产、依赖分层、文档、知识包和 WASM。CI 统一调用
  `storytold/craft-common-actions`。
- **技术栈**：纯 Rust、egui（storytold fork）、wgpu、chrono；无 Tauri/Electron/webview。
- **规范基线**：**CCSDS-first**——导航/姿态/跟踪数据以 CCSDS NDM 族为准（本地规范库 496 份，见 [docs/ccsds-standards.md](docs/ccsds-standards.md)）；星历与坐标内核按 NAIF/SPICE 格式自研读取（本地样例内核 `kernels/naif/` 6.17 GB，不入 git）；STK DevKit 仅作接口语义对标。
- **净室与许可**：STK 只做黑盒观察；规范来自 CCSDS/IERS/IAU/WGS84/SGP4 公开文档；资产只允许
  原创、公共领域或 CC0/CC-BY 并登记在 [ATTRIBUTION.md](ATTRIBUTION.md)；许可白名单见 AGENTS.md。

## 路线图

- **V0.1.0 核心系统**（当前设计目标）：场景/时间/坐标/传播/设施与传感器/访问/3D·2D/报告/文件/自动化 + CCSDS 全族 + SPICE 内核 + 用户资料库 + DeepSeek + mathlib + knowledge/skills + STK 工程导入 + 闰秒政策 + 英文正式文档 + 字体/格式 + 套件注册。
- **V0.2.0**：覆盖（Coverage）与计算对象（Calculation Objects），资料库/AI/skills 深化，形式化证明扩展，XFDU 导出封装评估，ArtCraft 套件互联（launcher/扩展 store/跨应用编排）。
- **V0.3.0**：Astrogator-lite（机动序列、目标求解）与 NAIF CK 姿态内核。
- **V0.4.0**：RF/通信链路与 Radar。
- **V0.5.0**：EOIR、导弹/ConOps、交会与碰撞、OD 定轨。
- **V0.6.0**：STK 互操作（`.sc` 完整导入、Connect 兼容层、Python API）。
- **V1.0.0**：全对标（含 Chains、Scheduler、Engine/插件 SDK、全语言）。

详见 [docs/roadmap.md](docs/roadmap.md) 与 [ROADMAP.md](ROADMAP.md)。

## 许可与致谢

MIT OR Apache-2.0。STKCraft 与 Ansys、AGI 无隶属、赞助或背书关系；Ansys STK、STK、Systems
Tool Kit 是 Ansys, Inc. 或其子公司的商标，仅用于说明本项目的对标对象。见 [NOTICE](NOTICE)。

CCSDS 规范文档仅作本地设计依据，不随软件分发；NASA SPICE/CSPICE、ANISE、nyx-space、hifitime 均不是本项目的依赖（许可见 [NOTICE](NOTICE) 与 [docs/adr/0002](docs/adr/0002-ccsds-first-and-spice-kernels.md)）。

设计文档的结构与工程规则来自 [storytold](https://github.com/storytold) 的 Craft 系列开源项目
（cadcraft、gridcraft、deckcraft、wordcraft、filmcraft、vectorcraft、photocraft、pdfcraft、
effectcraft、designcraft、texturecraft 等），在此致谢；STKCraft 只采用其公开的文档与工程标准，
不复制其应用代码。
