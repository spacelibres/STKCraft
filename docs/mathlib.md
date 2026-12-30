> **Last reviewed:** 2026-12-27 · **Last updated:** 2026-12-27 · **Change:** minor · **Target:** Ansys STK 13.1.0（2026 R1 基线）

# STKCraft 数学公式库（mathlib）

STKCraft 的数学分两层：**运行时公共库 `stkcraft-mathlib`**（纯 Rust，MIT OR Apache-2.0，可复用、可发布）与**形式化层 `stkcraft-formal`**（Lean 4 + [mathlib4](https://github.com/leanprover-community/mathlib4)，只做定义与证明，不进产品）。`stkcraft-mathlib` 把任务分析中已纳入目录的算法登记为一条可审计的 `FormulaSpec`，记录算法出处、假设、单位、实现路径、测试向量与使用点；核心恒等式另由形式化层给出 `lean` 证明引用与 `proofStatus`。V0.1.0 的 mathlib 属于 **M13（65–105 agent-hours）**，形式化层属于 **M17（60–100 agent-hours）**，当前 50 条公式已实现并标为 `public`；目录区块由注册表生成，所有精度与性能数字仍是 `target` 或 `estimated`，没有一项是 `measured`。

数字口径：V0.1.0 剩余 **1,260–1,950 agent-hours**，全对标剩余 **3,840–5,890**；「数值保真/精度」维度权重 12%、V0.1.0 目标 35%（含形式化证明对可审计性的提升）。大盘数字与测量方法见 [target-app-parity.md](target-app-parity.md)，里程碑与排期见 [roadmap.md](roadmap.md)。

相关文档：形式化层见 [formal-methods.md](formal-methods.md)；crate 分层与依赖见 [architecture.md](architecture.md)；AI 如何引用公式见 [ai.md](ai.md)；公式注册表如何进入知识包见 [knowledge-and-skills.md](knowledge-and-skills.md)；规范库的文档号、版本与哈希见 [ccsds-standards.md](ccsds-standards.md)；发布与依赖边界见 [releasing.md](releasing.md)；缺口与工时见 [gaps.md](gaps.md)；决策与替代方案见 [ADR 0005](adr/0005-mathlib-and-skills.md) 与 [ADR 0007](adr/0007-mathlib4-lean.md)。

## 定位

### 公共库

- **独立 crate，可复用。** 运行时库的发布名是 `stkcraft-mathlib`（路径 `crates/mathlib`），位于 L0，纯 Rust，`unsafe_code = "forbid"`，无 C 依赖、无平台绑定，可编译到 WASM；直接依赖 `chrono`、`serde`、`serde_json`、`thiserror` 与 `stkcraft-trace`（LaTeX 以字符串保存，不引入排版引擎）；MIT OR Apache-2.0 双许可，SPDX 标识与仓库根许可文件一致。
- **形式化层不参与编译。** `formal/` 的 Lean 4 包（`stkcraft-formal`，依赖 pinned mathlib4）只用于证明与审计；不链接进任何 crate，不进入安装包，不要求用户安装 Lean。
- **不依赖应用内部类型。** 不依赖 `scenario`、`engine`、`ui-egui`；输入输出只用标量、数组与显式单位，方便其它 Craft 应用或外部项目直接使用。
- **可提升到 craft-libs。** API 稳定、文档与测试达标后，按 [releasing.md](releasing.md) 的流程提升为 Craft 共享库；提升不改变公式语义与 id。
- **与 `math` 分工。** `math` 提供向量/矩阵/四元数、角度与单位等数值原语；`mathlib` 提供带出处的公式实现与注册表，不复制 `math` 的原语，也不让公式实现散落在调用方。
- **唯一实现。** 每个 FormulaSpec 的 `implementation` 指向 mathlib 内的唯一实现路径；同一公式不允许在 `frames`、`astro`、`access` 各写一份。V0.1.0 按域把已有公式迁入 mathlib：纯标量、几何与数值部分迁入或改为调用 mathlib，领域编排（对象、时间区间、访问求解）留在原 crate；迁移期同一公式只有一个 mathlib 实现，原 crate 改为调用，不保留副本。迁移不改变 id 与出处。

### 可审计

审计要回答四个问题，缺一不可：

1. **这个结果用的是什么算法？** 结果元数据带公式 id 列表。
2. **算法出处是哪本书、哪篇论文、哪份标准的哪一页？** 由 FormulaSpec 的 `source` 结构与文末固定引用格式给出。
3. **实现是否符合出处？** 由测试向量、容差与独立验证记录回答。
4. **谁在用？** 由 `used_by` 反向索引到 crate、命令、对象、报告与 skill。

由此得到三条硬规则：

- 公式 id 是稳定标识，不因重构、搬家、文档改名而变化；语义变化另立新 id。
- 没有出处、没有测试、没有 `used_by` 的公式不能进入公开注册表（见[测试与门禁](#测试与门禁)）。
- 报告、UI、AI 引用公式时只引用注册表里的名字与出处，不临场编造。

### 非目标

- 不做符号计算或计算机代数系统，不做公式推导自动化。
- 不与 nalgebra 等通用数值库竞争；线性代数原语复用 `math`。
- 不做轨道优化、机动求解、机器学习算法的注册（后续版本单独立项）。
- 不收录标准正文、表格、示例消息与原书排版；只记录引用信息与自写摘要。
- 不承诺「公式即标准」：`derived` 类公式明确标注为独立推导，不写成标准规定。

### 规模与状态

| 项 | V0.1.0 目标 | 标注 |
|---|---|---:|
| mathlib 里程碑 | M13 65–105 agent-hours | estimated |
| 形式化层（Lean 4/mathlib4） | M17 60–100 agent-hours；10–15 条核心恒等式 | estimated |
| 公开公式（public） | 数值方法、时间、坐标与参考系、轨道力学、访问几何、传感器几何、统计七个域各有注册与测试；数量以 M13 计划为准 | target |
| 规则公式（planned） | 覆盖 FOM 等后续版本公式，只登记 spec，不宣称可用 | target |
| 当前实现 | 50 条公式为 `public`（纯 Rust 实现）；50 条限定命题通过 Lean，完整算法尚未证明 | measured |

## 目录与产物

mathlib 的仓库布局与产物固定如下（均为设计基线）：

| 路径 | 内容 | 维护方式 |
|---|---|---|
| `crates/mathlib/src/registry/` | `FormulaSpec` 类型、注册表、id 与领域校验 | 手写 |
| `crates/mathlib/src/formulas/<domain>/` | 公式实现，或转发到唯一实现路径 | 手写 |
| `crates/mathlib/tests/vectors/` | 测试向量数据与来源说明，每份向量有出处与许可记录 | 手写 + 公开数据 |
| `crates/mathlib/tests/` | 公式测试、属性测试、容差断言 | 手写 |
| `formal/` | Lean 4 形式化包（`stkcraft-formal`），pinned mathlib4 | 手写证明，不计入产品 kLOC |
| `crates/mathlib/` 版本记录 | 版本、公式新增/弃用、行为变化记录在内部迭代 CHANGELOG.md | 每轮维护 |
| `docs/mathlib.md` | 本文；公式目录区块由 `cargo xtask mathlib --write-docs` 生成 | 混合 |
| `knowledge/mathlib/` | 生成的知识包注册表（见 [knowledge-and-skills.md](knowledge-and-skills.md)） | 生成 |

`docs/mathlib.md` 和 `docs/en/mathlib.md` 的公式表由同一注册表生成。仅标题和表头按语言区分。`cargo xtask mathlib --write-docs` 同步两份文件，`--check` 逐项核对，保留表格之外的手写章节。

## 访问几何的证明范围

`access.visibility.lineOfSight` 将地固向量的 z 分量除以 1−f，在闭线段上求最小半径。若半径小于给定赤道半径，视线受阻。相切和地表向外的射线可见，穿过内部的地表弦受阻。重合端点无法确定方向。访问引擎沿用缩放半径上的 10⁻⁶ km 余量，用 WGS84 赤道半径减去该值作为阈值。这是计算约定，不能代替地形或折射模型。`segment_clamped_minimum` 证明正二次项下的投影截断规则。

`sensor.fov.conic` 用归一化方向的叉积模与点积经 atan2 求角，含边界，不人为扩展零角孔径。`Stkcraft.cone_half_chord` 按点积符号选取单位方向之差或之和，从半弦恢复以弧度表示的实数夹角。该定理提供几何参照。浮点误差、姿态模型和事件搜索完整性仍需独立验证。Rust 的 `AccessSolution.geometry` 记录实际求解工作量。按字段构造此结构的调用方需提供 `GeometryUsage`。

## FormulaSpec 字段表

每个公开公式是一条 `FormulaSpec`。字段与 JSON 类型如下，`schemaVersion` 当前为 1；新增字段只能加可选字段，破坏性变更提升 `schemaVersion` 并随 mathlib 主版本发布。

| 字段 | 类型 | 必需 | 说明 | 示例 |
|---|---|---|---|---|
| `id` | string | 是 | 点分小写，`<domain>.<topic>.<name>`；全局唯一、永不复用 | `astro.sgp4.initl` |
| `name` | string | 是 | 显示名，英文源语言并带 i18n key | `SGP4 initialization (initl)` |
| `domain` | enum | 是 | `num` / `time` / `frames` / `orbit` / `access` / `sensor` / `coverage` / `stats` | `orbit` |
| `status` | enum | 是 | `public`（已实现且过门禁）/ `planned`（有 spec 未实现）/ `deprecated` | `public` |
| `symbols` | string[] | 是 | 符号表，与公式中的变量一一对应 | `["T", "mu", "R"]` |
| `latex` | string | 是 | 公式的 LaTeX 形式；必须是自己的等价写法，不复制原书排版 | `r(t) = ...` |
| `source` | object | 是 | 结构化出处，字段见[出处规范](#出处规范) | `{kind: "paper", ...}` |
| `assumptions` | string[] | 是 | 成立前提；不满足时结果不可用 | `["二体 + J2 长期项", "忽略大气"]` |
| `scope` | object | 是 | 适用范围与失效条件：高度、时间跨度、精度带 | `{validity: "LEO/MEO", invalid: "深空"}` |
| `inputs` | array | 是 | 每个输入的名称、类型、单位、范围、含义 | `[{name: "t", unit: "s"}]` |
| `outputs` | array | 是 | 输出名称、类型、单位、坐标系、含义 | `[{name: "state", unit: "km,km/s"}]` |
| `implementation` | object | 是 | mathlib 内唯一实现路径与可见性 | `{crate: "mathlib", module: "formulas::orbit::sgp4", item: "initl"}` |
| `tests` | array | 是 | 测试 id、向量类型、容差、数据来源 | `[{id: "...", vector: "published"}]` |
| `used_by` | string[] | 是 | crate、命令、对象、报告、skill；每条都必须解析到真实目标 | `["astro::sgp4", "propagate.compute", "skill.satellite"]` |
| `limitations` | string[] | 是 | 已知限制：数值稳定性、失效域、来源版本差异 | `["TLE 龄期 > 30 天误差增大"]` |
| `accuracy` | object | 否 | 精度声明与验证状态；未实测写 `target` | `{value: 1e-6, unit: "km", state: "target"}` |
| `since` | string | 是 | 引入版本（mathlib 版本号） | `0.1.0` |
| `schemaVersion` | integer | 是 | FormulaSpec 结构版本 | `1` |
| `deprecated` | object | 否 | 弃用信息：版本与替代 id | `{in: "0.3.0", by: "astro.sgp4.initl.v2"}` |
| `lean` | object | 核心公式必需 | 形式化引用：project/module/theorem/mathlibRev | `{project: "stkcraft-formal", module: "Stkcraft.Frames", theorem: "chain_assoc", mathlibRev: "<commit>"}` |
| `proofStatus` | enum | 核心公式必需 | `proved` / `unproved` / `not-formalizable`；未证明不得声称已证明 | `proved` |

### 形式化证明字段

已登记的 50 条公式各有一条限定范围的定理引用，完整算法的 `proofStatus` 均为 `unproved`。排除目录构造器后，公式模块顶层的公开自由函数均已独立登记。全项目总数尚未确定。不得仅按测试类别填入数值容差。验证命令、可信输入和 AI 引用规则见[形式化方法](formal-methods.md)。

### 完整示例（`astro.sgp4.initl`）

下表展示一个字段填满的条目。它当前是 `planned`：示例只示范填写方式，V0.1.0 实现并通过门禁后把 `status` 改为 `public`。

| 字段 | 示例值 | 说明 |
|---|---|---|
| `id` | `astro.sgp4.initl` | 领域 `astro`（对应 `orbit` 域）、主题 `sgp4`、动作 `initl` |
| `name` | SGP4 初始化（INITL） | 输入 TLE 平均根数，输出 SGP4 内部常数与初始状态 |
| `domain` | `orbit` | 轨道力学 |
| `status` | `planned` | 尚未实现；示例，待实现 |
| `symbols` | `a, e, i, Ω, ω, M, n, B*, T` | TLE 根数与 SGP4 内部量 |
| `latex` | 自写等价形式：由 `n`、`e`、`i` 推出 `a`、`β`、`δ` 等中间量 | 不复制原书排版与编号 |
| `source` | Hoots & Roehrich 1980, Spacetrack Report No. 3, §2；Vallado, Crawford, Hujsak & Kelso 2006, AIAA 2006-6753, §3, DOI 10.2514/6.2006-6753 | 两个出处并列：原始 NORAD 算法与公开修订 |
| `assumptions` | 假定 TLE 平均根数有效；忽略短周期项；`B*` 已由 TLE 给出 | 不适用于自行给定的瞬根数 |
| `scope` | 近地（周期 < 225 min）TLE 卫星；深空（周期 ≥ 225 min）由独立的 SDP4 公式处理，后续登记 | TLE 龄期不是适用范围的一部分，但影响精度 |
| `inputs` | TLE 两行（或 3LE）、`whichconst`（WGS72/WGS84 选择） | 输入是敌意数据，必须校验与限幅 |
| `outputs` | 初始化常数、初始状态（TEME，km、km/s）、平均运动修正量 | 输出帧固定为 TEME |
| `implementation` | `mathlib::formulas::orbit::sgp4::initl` | mathlib 内唯一实现；`astro::sgp4` 调用它，不保留副本 |
| `tests` | `mathlib::tests::sgp4_initl_reference`（公开测试集）、`mathlib::tests::sgp4_initl_property`（往返/边界） | 容差与向量来源都要记录 |
| `used_by` | `astro::sgp4`、命令 `propagate.compute`、对象 `Satellite`、skill `skill.satellite`、报告“轨道” | 实现后由 xtask 校验可解析 |
| `limitations` | 依赖 WGS72/WGS84 常数选择；TLE 质量差时误差不可控；不处理深空周期分支 | 深空由独立公式处理 |
| `accuracy` | 与公开参考实现位置差 < 1e-6 km | target（Vallado 测试集），未实测 |
| `since` | `0.1.0` | V0.1.0 引入 |
| `schemaVersion` | `1` | 当前结构版本 |

## 公式目录（按域）

以下目录区块用于固定格式与验收口径，**当前 50 条均为 `public`**；实现与测试在 `crates/mathlib/src/formulas/`，出处与测试向量见注册表。区块由注册表生成，手写文本只解释分组与选择理由。

`access`、`sensor`、`coverage` 三个域包含纯几何定义，没有「原始论文」可引，出处登记为 `kind=derived` 加规范依据（WGS84/IERS/IAU 的具体条款）与验证方式；这不是「无出处」，规则见[出处规范](#出处规范)。

<!-- generated:mathlib-catalog:start -->

### 数值方法

| id | 名称 | 出处 | used_by | 状态 | 证明 |
|---|---|---|---|---|---|
| num.difference.sampled | Sampled rate on an unequal grid | Quadratic Lagrange interpolation differentiated at zero with nodes -l,0,r. Forward and backward boundary secants as in STK Relative Motion, Range Rate Numerical. https://help.agi.com/stk/Subsystems/dataProviders/Content/html/dataProviders/Relative_Motion.htm | crate:stkcraft-frames, command:object.relative | public | scoped: Stkcraft.sampled_secants / algorithm: unproved |
| num.integrate.rk4 | Classical fourth-order Runge-Kutta step | Hairer, Norsett & Wanner 1993, Solving Ordinary Differential Equations I (2nd ed.), §II.1 | crate:stkcraft-astro, command:propagate.compute | public | scoped: Stkcraft.rk4_linear / algorithm: unproved |
| num.interp.cubic | Two-node cubic Hermite interpolation | Burden and Faires 2011, Numerical Analysis (9th ed.), section 3.4 | Rust API: num::hermite | public | scoped: Stkcraft.cubic_reproduction / algorithm: unproved |
| num.interp.hermite | Hermite interpolation through values and first derivatives (divided differences on doubled nodes) | Burden & Faires 2011, Numerical Analysis (9th ed.), §3.4 | crate:stkcraft-ephem, crate:stkcraft-formats, command:kernel.state | public | scoped: Stkcraft.hermite_endpoints / algorithm: unproved |
| num.interp.lagrange | Lagrange interpolation through a centred window of nodes | Burden & Faires 2011, Numerical Analysis (9th ed.), §3.1 | crate:stkcraft-ephem, crate:stkcraft-formats, command:kernel.state | public | scoped: Stkcraft.affine_interpolation / algorithm: unproved |
| num.interp.window | Centred interpolation window | NAIF SPK Required Reading, types 8, 9, 12 and 13, window selection https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/spk.html | crate:stkcraft-ephem, command:kernel.state | public | scoped: Stkcraft.centred_nodes / algorithm: unproved |
| num.root.brent | Brent root finder with bisection fallback | Brent 1973, Algorithms for Minimization without Derivatives, ch. 4 | crate:stkcraft-access, command:access.compute | public | scoped: Stkcraft.midpoint_bracket / algorithm: unproved |

### 时间

| id | 名称 | 出处 | used_by | 状态 | 证明 |
|---|---|---|---|---|---|
| time.julian.calendar | Julian date to proleptic Gregorian calendar | Explanatory Supplement to the Astronomical Almanac (3rd ed., 2013), ch. 2 | Rust API: time::calendar_from_julian_date | public | scoped: Stkcraft.jd_ordinal / algorithm: unproved |
| time.julian.date | Proleptic Gregorian calendar to Julian date | Explanatory Supplement to the Astronomical Almanac (3rd ed., 2013), ch. 2 | Rust API: time::julian_date | public | scoped: Stkcraft.jd_midnight / algorithm: unproved |
| time.julian.mjd | Modified Julian date | Explanatory Supplement to the Astronomical Almanac (3rd ed., 2013), ch. 2 | Rust API: time::mjd_from_julian_date | public | scoped: Stkcraft.mjd_offset / algorithm: unproved |
| time.leap.taiMinusUtc | Cumulative leap-second offset and UTC/TAI conversion | IERS Bulletin C (latest issue), p. 1; IERS Conventions (2010), ch. 2 https://datacenter.iers.org/data/latestVersion/bulletinC.txt | Rust API: time::tai_minus_utc | public | scoped: Stkcraft.leap_unique / algorithm: unproved |
| time.scale.tai | TAI time scale and the SI second | IERS Conventions (2010), ch. 2 (time scales) | Rust API: time::tai_from_utc | public | scoped: Stkcraft.tai_inverse / algorithm: unproved |
| time.scale.taiFromTt | TAI from terrestrial time | IAU 1991 Resolution A4, Recommendation IV. IERS Conventions (2010), ch. 2 | Rust API: time::tai_from_tt | public | scoped: Stkcraft.inverse_tt / algorithm: unproved |
| time.scale.tt | Terrestrial Time TT = TAI + 32.184 s | IAU 1991 Resolution A4; IERS Conventions (2010), ch. 2 (cross-check) | Rust API: time::tt_from_tai | public | scoped: Stkcraft.tt_offset / algorithm: unproved |
| time.scale.utc | UTC scalar for a supplied TAI minus UTC offset | IERS Conventions (2010), ch. 2, time scales | Rust API: time::utc_from_tai | public | scoped: Stkcraft.utc_segment / algorithm: unproved |

### 坐标与参考系

| id | 名称 | 出处 | used_by | 状态 | 证明 |
|---|---|---|---|---|---|
| frames.bias.j2000 | Frame bias from ICRF to mean J2000 axes | IERS Conventions 2010, Technical Note 36, sec. 5.4.4, frame bias https://iers-conventions.obspm.fr/content/chapter5/icc5.pdf | formulas::frames::teme_to_icrf, crate:stkcraft-frames | public | scoped: Stkcraft.frame_bias_length / algorithm: unproved |
| frames.cio.iers2010 | Celestial to terrestrial orientation via the CIO | IERS Conventions (2010), Technical Note 36, chapter 5, sections 5.2–5.5 https://iers-conventions.obspm.fr/content/chapter5/icc5.pdf | crate:stkcraft-frames, command:eop.at | public | scoped: Stkcraft.pole_coefficient / algorithm: unproved |
| frames.equinoxes.principal | Classical equation of the equinoxes, principal term | Classical term only, IERS Conventions 2010, Technical Note 36, chapter 5. Mean obliquity from P03. https://iers-conventions.obspm.fr/content/chapter5/icc5.pdf | formulas::frames::teme_to_icrf, crate:stkcraft-frames | public | scoped: Stkcraft.equinox_projection / algorithm: unproved |
| frames.geodetic.inverse | WGS84 ECEF to geodetic coordinates | Resolve the meridian and normal components of EPSG 9602 for WGS84, using the GeoCalc nearest ellipsoid point. https://epsg.io/9602-method | crate:stkcraft-frames, command:object.subpoint, command:report.preview | public | scoped: Stkcraft.geodetic_inverse / algorithm: unproved |
| frames.geodetic.motion | WGS84 rates, Earth-fixed velocity heading and subpoint speed | Differentiate EPSG method 9602 in the WGS84 geodetic east, north and up basis. Project the normal foot to h=0. https://epsg.io/9602-method | crate:stkcraft-frames, command:object.subpoint, command:report.preview, command:report.generate | public | scoped: Stkcraft.foot_rates / algorithm: unproved |
| frames.geodetic.spheroid | Geodetic site to owner-fixed Cartesian position | EPSG method 9602 forward equations with the chosen body's axes. NAIF GEOREC, Detailed Input and Particulars, positive X toward positive Y. https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/georec_c.html | formulas::frames::geodetic_to_ecef, crate:stkcraft-scenario, command:object.state | public | scoped: Stkcraft.spheroid_site / algorithm: unproved |
| frames.geodetic.wgs84 | WGS84 geodetic to ECEF | NIMA TR8350.2 (3rd ed., 2000), §4; WGS84 ellipsoid definition | crate:stkcraft-frames, crate:stkcraft-scenario, command:object.create | public | scoped: Stkcraft.normal_foot / algorithm: unproved |
| frames.nutation.truncated | Low-accuracy nutation (four leading terms) | Meeus 1998, Astronomical Algorithms (2nd ed.), ch. 22 (low-accuracy nutation) | crate:stkcraft-frames, command:propagate.compute | public | scoped: Stkcraft.longitude_bound / algorithm: unproved |
| frames.obliquity.iau2006 | P03 mean obliquity | Capitaine, Wallace & Chapront 2003, A&A 412, p. 581, eq. 39 DOI 10.1051/0004-6361:20031527 | formulas::frames::equation_of_equinoxes, crate:stkcraft-frames | public | scoped: Stkcraft.p03_obliquity / algorithm: unproved |
| frames.precession.angles | P03 equatorial precession angles | Capitaine, Wallace & Chapront 2003, A&A 412, p. 582, eq. 40 DOI 10.1051/0004-6361:20031527 | formulas::frames::precession_iau2006, crate:stkcraft-frames | public | scoped: Stkcraft.p03_angles / algorithm: unproved |
| frames.precession.iau2006 | IAU 2006 (P03) precession matrix | Capitaine, Wallace & Chapront 2003, A&A 412:567-586, §3 DOI 10.1051/0004-6361:20031527 | crate:stkcraft-frames, command:propagate.compute | public | scoped: Stkcraft.passive_length / algorithm: unproved |
| frames.rotation.compose | Quaternion composition is associative | Shoemake 1985, Computer Graphics 19(3):245-254, §2 DOI 10.1145/325165.325242 | crate:stkcraft-frames, crate:stkcraft-render | public | scoped: Stkcraft.hamilton_associative / algorithm: unproved |
| frames.rotation.enu | Local east, north and up basis | IOGP Guidance Note 7-2, EPSG method 9836, geocentric to topocentric conversion https://epsg.io/9836-method | crate:stkcraft-frames, crate:stkcraft-ephem | public | scoped: Stkcraft.local_enu / algorithm: unproved |
| frames.rotation.orbital | RIC and NTC orbital axes | STK Help, Relative Motion, primary ephemeris and orbital frame definitions. In-plane orthogonal change of basis. https://help.agi.com/stk/Subsystems/dataProviders/Content/html/dataProviders/Relative_Motion.htm | crate:stkcraft-frames, command:object.relative | public | scoped: Stkcraft.orbital_ntc / algorithm: unproved |
| frames.rotation.perifocal | Perifocal to reference axes | Vallado 2013, Fundamentals of Astrodynamics and Applications (4th ed.), ch. 2, perifocal rotation | formulas::orbit::elements_to_state, crate:stkcraft-frames | public | scoped: Stkcraft.perifocal_norm / algorithm: unproved |
| frames.rotation.quaternion | Rotation matrix to a scalar-first unit quaternion | NAIF SPICE M2Q, Particulars, matrix and quaternion relationship https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/m2q_c.html | crate:stkcraft-frames, crate:stkcraft-ephem | public | scoped: Stkcraft.rotation_quaternion / algorithm: unproved |
| frames.teme.icrf | TEME to ICRF rotation | Vallado, Crawford, Hujsak & Kelso 2006, AIAA 2006-6753 DOI 10.2514/6.2006-6753 | crate:stkcraft-astro, command:propagate.compute | public | scoped: Stkcraft.equinox_inverse / algorithm: unproved |

### 轨道力学

| id | 名称 | 出处 | used_by | 状态 | 证明 |
|---|---|---|---|---|---|
| orbit.forces.j2j4 | Central and unnormalized J2-J4 zonal gravity acceleration | Montenbruck & Gill 2000, Satellite Orbits, ch. 3 DOI 10.1007/978-3-642-58351-3 | test:zonal_equator_retains_the_odd_gradient, test:j2_acceleration_matches_equatorial_formula | public | scoped: Stkcraft.zonal_vertical / algorithm: unproved |
| orbit.j2.secular | J2 secular drift of RAAN, argument of perigee and mean anomaly | Vallado 2013, ch. 9; Montenbruck & Gill 2000, ch. 3 | test:j2_rates_have_published_signs | public | scoped: Stkcraft.j2_inclination / algorithm: unproved |
| orbit.sgp4.initl | SGP4 initialization (INITL) | Hoots & Roehrich 1980, Spacetrack Report No. 3, §2; Vallado et al. 2006, AIAA 2006-6753, §3 DOI 10.2514/6.2006-6753 | test:sgp4_initl_matches_first_order_constants | public | scoped: Stkcraft.init_denominator / algorithm: unproved |
| orbit.twobody.elements | Cartesian state from classical elliptic elements | Vallado 2013, Fundamentals of Astrodynamics and Applications (4th ed.), ch. 2, classical elements to state | crate:stkcraft-astro, crate:stkcraft-scenario, command:object.state, command:propagate.track | public | scoped: Stkcraft.elliptic_state / algorithm: unproved |
| orbit.twobody.kepler | Elliptic Kepler equation solution | Vallado 2013, Fundamentals of Astrodynamics and Applications (4th ed.), ch. 2 | formulas::orbit::elements_to_state, crate:stkcraft-astro, crate:stkcraft-scenario | public | scoped: Stkcraft.kepler_solution / algorithm: unproved |
| orbit.twobody.mean | True to mean anomaly at epoch | Vallado 2013, Fundamentals of Astrodynamics and Applications (4th ed.), ch. 2, anomaly conversion | crate:stkcraft-scenario, command:object.state | public | scoped: Stkcraft.epoch_anomaly / algorithm: unproved |

### 访问几何

| id | 名称 | 出处 | used_by | 状态 | 证明 |
|---|---|---|---|---|---|
| access.aer.localHorizontal | Geometric azimuth, elevation and slant range from local ENU | ESA Navipedia, Transformations between ECEF and ENU coordinates, eqs. 6–10, quadrant-aware inversion https://gssc.esa.int/navipedia/index.php/Transformations_between_ECEF_and_ENU_coordinates | crate:stkcraft-report, command:report.generate, command:report.chart | public | scoped: Stkcraft.aer_unit / algorithm: unproved |
| access.aer.localRates | Geometric azimuth, elevation and range rates from a fixed ground site | Differentiation of ESA Navipedia, Transformations between ECEF and ENU coordinates, eqs. 6–11, fixed geodetic observer https://gssc.esa.int/navipedia/index.php/Transformations_between_ECEF_and_ENU_coordinates | crate:stkcraft-report, crate:stkcraft-access, command:access.compute, command:timeline.compute, command:report.preview, command:report.generate, command:report.chart | public | scoped: Stkcraft.planar_rates / algorithm: unproved |
| access.event.bracket | Conditional event time radius in an ordered TAI bracket | Ordered interval endpoint distances, derived in Stkcraft.Scientific.event_bracket_radius | crate:stkcraft-access, command:access.compute, command:timeline.compute, command:report.preview | public | scoped: Stkcraft.event_bracket_radius / algorithm: unproved |
| access.interval.accumulate | Add a disjoint TAI interval to elapsed duration | Additivity of integer differences, derived in Stkcraft.interval_accumulation | crate:stkcraft-report, command:timeline.compute, command:report.preview | public | scoped: Stkcraft.interval_accumulation / algorithm: unproved |
| access.range.rate | Signed geometric range rate | Derivative of Euclidean distance. STK Help, Basic Constraints, Range Rate. https://help.agi.com/stk/Content/stk/constraints-01.htm | crate:stkcraft-access, crate:stkcraft-report, command:access.compute, command:timeline.compute, command:report.preview | public | scoped: Stkcraft.radial_rate / algorithm: unproved |
| access.visibility.lineOfSight | Line-of-sight visibility against the central-body ellipsoid | Independent derivation from WGS84 ellipsoid geometry (NIMA TR8350.2) and the line-ellipsoid intersection condition; validated against analytic sphere cases | crate:stkcraft-access, command:access.compute, command:timeline.compute, command:report.preview | public | scoped: Stkcraft.segment_clamped_minimum / algorithm: unproved |
| access.window.duration | Conditional duration bounds for an access window | Ordered interval difference, derived in Stkcraft.Scientific.window_duration_bounds | crate:stkcraft-access, command:access.compute, command:timeline.compute, command:report.preview | public | scoped: Stkcraft.window_duration_bounds / algorithm: unproved |

### 传感器几何

| id | 名称 | 出处 | used_by | 状态 | 证明 |
|---|---|---|---|---|---|
| sensor.fov.conic | Simple conic field-of-view test | Cone half-angle definition with unit directions. JPL NAIF, VSEP, Particulars, https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/vsep_c.html | crate:stkcraft-access, command:access.compute, command:timeline.compute, command:report.preview | public | scoped: Stkcraft.cone_half_chord / algorithm: unproved |
| sensor.fov.rectangular | Rectangular field of view in the local pointing basis | STK Help, Sensor Definition, Rectangular. Independent projection onto the two aperture planes. https://help.agi.com/stk/Content/stk/sn-01.htm | crate:stkcraft-access, command:access.compute | public | scoped: Stkcraft.side_planes / algorithm: unproved |
| sensor.pointing.nadir | Geocentric nadir with transverse velocity constraint | STK Help, Vehicle Attitude Profiles, Nadir alignment with ECI or ECF velocity. Independent orthonormal basis construction. https://help.agi.com/stk/Content/stk/referenceframesvehicle.htm | crate:stkcraft-frames, command:sensor.pointing, command:access.compute | public | scoped: Stkcraft.nadir_normal / algorithm: unproved |

### 统计与误差传播

| id | 名称 | 出处 | used_by | 状态 | 证明 |
|---|---|---|---|---|---|
| stats.covariance.psd | Exact positive semidefiniteness of a state covariance | Boyd and Vandenberghe, Convex Optimization (2004), Appendix A.5.5, Schur complement. Binary64 fields per Oracle Numerical Computation Guide, Table 2-4. https://web.stanford.edu/~boyd/cvxbook/bv_cvxbook.pdf#page=664 | crate:stkcraft-engine | public | scoped: Stkcraft.covariance_packed64 / algorithm: unproved |
| stats.mean.sample | Sample arithmetic mean | Standard definition of the arithmetic mean; validation by hand-computed unit vectors | crate:stkcraft-report | public | scoped: Stkcraft.mean_unique / algorithm: unproved |

<!-- generated:mathlib-catalog:end -->

## 出处规范

### `source` 结构

`source` 是结构化对象，不用一段自由文本；字段如下。

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `kind` | enum | 是 | `book` / `paper` / `standard` / `derived` |
| `authors` | string[] | 条件是 | 书/论文必填：`姓, 名首字母`；标准填发布组织 |
| `year` | integer | 是 | 出版或发布年份 |
| `title` | string | 是 | 书/论文/标准标题；标准写文档号与完整名称之一 |
| `edition` | string | 否 | 版次，如 `2nd ed.` |
| `publisher` / `journal` | string | 条件是 | 出版社或期刊名 |
| `volume` / `issue` / `pages` | string | 否 | 期刊卷期与页码 |
| `chapter` / `section` | string | 是 | 能定位到公式的章节/条款；书到章，论文到节，标准到条 |
| `formulaNumber` | string | 否 | 原文公式编号（如 `(3.42)`），仅用于定位，不复制公式排版 |
| `doi` | string | 否 | 优先于 URL；必须可解析 |
| `url` | string | 否 | 稳定页面；DOI 缺失时必需 |
| `archivedUrl` | string | 否 | 稳定副本（如机构存档）；不指向会失效的临时链接 |
| `retrievedAt` | string | 是 | 访问日期（ISO 8601 日期） |
| `revision` | string | 否 | 标准/文档版本，如 `B-3`、`2010` |
| `localSha256` | string | 否 | 本地规范库文件的 SHA-256，用于版本核验（见 [ccsds-standards.md](ccsds-standards.md)） |
| `note` | string | 否 | 版本差异、勘误与替代说明 |

### 规则

1. **定位到页，不停在书名。** 章节/条款必须能直接找到公式；只写「某书」视为出处不完整。
2. **DOI 优先，URL 要稳定。** DOI 可解析时写 DOI；否则写出版方或机构存档的稳定 URL，并记录访问日期。
3. **标准只写编号与位置。** 引用标准写「文档号 + 版本 + 条款 + 页码」，不复制正文、表格、示例（见[不复制原文的边界](#不复制原文的边界)）。
4. **出处版本化。** 同一算法的出处更新（新版标准、勘误、修订论文）不覆盖旧记录，保留 `revision` 与 `retrievedAt`；数值行为受影响时按[版本与发布策略](#版本与发布策略)处理。
5. **`derived` 受控。** 仅用于没有原始算法文献的纯几何/定义类公式；必须同时给出规范依据（WGS84、IERS、IAU 的具体条款）与验证方式（暴力采样、独立实现、守恒量）。不得把 `derived` 写成「标准规定」。
6. **禁止来源。** 不引用 GPL/LGPL/AGPL 实现源码，不读、不抄、不翻译；不引用 STK 安装目录内的文件内容、帮助原文与示例；不引用未公开的厂内文档或盗版 PDF。
7. **oracle 不是出处。** STK、nyx-space 等只做 owner 环境的黑盒对照，结果留档供复核，不作为出处、不进 CI、不写成「与 STK 一致」。
8. **测试向量同样有出处。** 公开测试集写出版方与版本；自写向量写生成脚本说明与验证方式；每份向量记录许可与来源。
9. **出处不完整即门禁失败。** 缺少 `kind`、`chapter`、`year`、DOI/URL（`derived` 缺规范依据）的条目不能标 `public`。
10. **复核责任。** 每次 mathlib minor 发布前抽查不少于 10% 的公开公式，逐条核对出处可定位、测试通过、`used_by` 未失效；抽查记录写入发布说明。

### 不复制原文的边界

| 可以写 | 不可以写 |
|---|---|
| 算法名称、作者、年份、章节、DOI/URL | 标准正文段落、表格、图、示例消息、帮助文本 |
| 用自己语言写的语义摘要与变量定义 | 大段逐句翻译论文或教材 |
| 用自己的符号与排版重写的等价公式 | 原书公式排版、编号体系、插图 |
| 输入输出、单位、假设、适用范围、已知限制 | 第三方实现代码、注释、测试数据（含 GPL/AGPL 源码） |
| 测试目的、向量来源、容差与验证结论 | 用户数据、内部文档、STK 场景样例 |

固定引用格式（报告、UI、AI 共用）：

- 书：`Hairer, Nørsett & Wanner 1993, Solving ODEs I (2nd ed.), §II.1, DOI 10.1007/978-3-540-78862-1`
- 论文：`Vallado, Crawford, Hujsak & Kelso 2006, AIAA 2006-6753, §3, DOI 10.2514/6.2006-6753`
- 标准：`CCSDS 502.0-B-3, §5.2, p.31`（只引编号与位置，不引正文）
- 独立推导：`derived；规范依据 NIMA TR8350.2 §4；验证见 <测试 id>`

数学公式本身是方法而不是表达：可以用自己的符号与排版写出等价形式，并注明「据某出处重写」；不得扫描、摘录、重排原文。

## 测试与门禁

### 测试向量类型

| 类型 | 要求 | 例子 | 进 CI |
|---|---|---|---|
| `published` | 公开测试集，记录出版方/版本/许可 | IERS/IAU 测试值、Vallado SGP4 测试集 | 是 |
| `independent` | 用独立推导或第二种方法算出的结果，容差明确 | 二体解析解、几何暴力重算 | 是 |
| `property` | 属性测试：往返、单调、量纲、边界 | 根数↔状态往返、UTC↔TAI 往返 | 是 |
| `bruteforce` | 高密度采样对照 | 访问区间边界对 1 s 采样 | 是（小规模） |
| `conservation` | 守恒量/不变量 | 二体能量、动量 | 是 |
| `oracle` | 外部工具黑盒对照 | STK/nyx-space 合成用例 | 否（owner 环境留档） |

每个公开公式至少要有 `published` 或 `independent` 向量；只有 `oracle` 不算通过。容差必须在 `tests` 中写明，并与 `accuracy` 声明一致。

### 门禁：`cargo xtask mathlib`

| 用法 | 行为 |
|---|---|
| `cargo xtask mathlib --check` | 默认；校验注册表、测试、`used_by`、文档同步；失败非 0 退出 |
| `cargo xtask mathlib --report` | 输出公开/planned/弃用数量、各域覆盖、缺失项清单（JSON 与文本） |
| `cargo xtask mathlib --write-docs` | 重新生成 `docs/mathlib.md` 的目录区块；不手改生成物 |

`cargo xtask ci` 调用 `--check`；失败阻塞合并。检查项如下。

| 检查 | 要求 | 失败示例 |
|---|---|---|
| ML-01 | id 唯一、点分小写、领域前缀合法、永不复用 | 两个条目同为 `astro.sgp4.initl` |
| ML-02 | 必需字段齐全且非空 | 缺 `source.chapter` |
| ML-03 | 出处可定位：书/论文到章节，标准到条款页码，DOI/URL 可解析 | 只写「Vallado 的书」 |
| ML-04 | `tests` 引用的测试存在且通过；每个公开公式至少一个有效向量 | 测试 id 拼错、测试被删 |
| ML-05 | `used_by` 非空，且每个目标都能解析到真实 crate/命令/对象/skill/报告 | 引用了已删除的命令 `propagate.old` |
| ML-06 | `implementation` 指向唯一存在的实现；同一公式无第二份实现注册 | 两个条目指向不同实现且语义相同 |
| ML-07 | `docs/mathlib.md` 目录区块与注册表一致（`--check` 无 diff） | 改了注册表没重新生成 |
| ML-08 | 无禁止来源；生成文档与 spec 不含标准正文/大段翻译（来源黑名单 + 字段长度上限） | 摘要里粘贴标准段落 |
| ML-09 | `planned` 不计入公开数量，不强制 `used_by`/测试；`deprecated` 必须写替代 id | planned 条目伪造 used_by |
| ML-10 | `accuracy` 与测试容差一致；未实测标 `target` | 声明 1e-9 但测试容差 1e-3 |
| ML-11 | `since` 合法；跨版本变更记录在 CHANGELOG | 新公式没有 since |
| ML-12 | FormulaSpec `schemaVersion` 合法；未知枚举值拒绝 | 写了 `domain: math` |

门禁失败不允许「先合后补」；确需例外时由 owner 批准、在 ADR 记录并进入 [gaps.md](gaps.md)，且例外条目不得标 `public`。

## 报告与 UI 的算法出处

### 报告

每份报告末尾生成「算法与出处」区块，列出本报告用到的全部公式及其出处。示例：

| 报告/视图 | 算法 | 公式 id | 出处 |
|---|---|---|---|
| 轨道报告（SGP4） | SGP4 初始化与传播 | `astro.sgp4.initl`、`astro.sgp4.propagate` | Vallado et al. 2006, §3, DOI 10.2514/6.2006-6753 |
| 轨道报告（HPOP） | 积分器与力模型 | `num.integrate.rkf45`、`astro.forces.j2j4` 等 | Hairer et al. 1993, §II.1；Montenbruck & Gill 2000, ch. 3 |
| 访问报告 | 仰角、遮挡、区间细化 | `access.elevation`、`access.lineOfSight.occlusion`、`access.interval.refine` | derived + NIMA TR8350.2 §4；Brent 1973, ch. 4 |
| 时间列 | 闰秒与时间标尺 | `time.leap.taiMinusUtc` | IERS Bulletin C（最新一期） |
| 覆盖报告（V0.2） | 覆盖重数、间隙 | `coverage.multiplicity`、`coverage.gap` | derived；验证方式见 spec |

- **机器可读 provenance。** JSON 报告与导出文件的元数据带 `formulaIds`、`sourceIds`、`mathlibVersion`、`registrySha256`、`tolerance`、`eopVersion`、`leapSecondVersion`。
- **未验证标记。** 精度未实测或出处为 `derived` 时，报告标 `target` 或 `unverified`，不写成确定结论。
- **不虚构引用。** 框架代码、模板或用户自定义列没有公式登记时显示「无登记公式」，不得编造出处。

### UI

- **公式浏览器。** 按 id、名称、领域、`used_by` 搜索；详情页显示全部 FormulaSpec 字段与原文引用格式；只读。
- **上下文入口。** 对象属性面板（传播器、坐标系、传感器视场）显示「算法」链接；报告预览显示「算法与出处」区块。
- **状态徽标。** `public` 显示「已审计」，`planned` 显示「计划中」，`deprecated` 显示「已弃用」并给替代 id，`derived` 显示「独立推导」。
- **离线可用。** 公式数据来自本地注册表与知识包，不依赖网络与 AI。

### 只读接口

公式注册表通过只读接口暴露：命令语义为 `mathlib.lookup`（按 id、领域、`used_by` 检索与读取）与 `mathlib.cite`（生成固定引用格式）；MCP 资源为 `stkcraft://mathlib/{id}` 与 `stkcraft://mathlib`。传输、鉴权与错误码由 [control-protocol.md](control-protocol.md) 与 [mcp.md](mcp.md) 维护；本文件只定义读取语义与返回字段（FormulaSpec 的公开子集：id、name、domain、source、assumptions、used_by、limitations），不定义写入接口。

## 与 knowledge / AI 的接口

公式注册表是知识包的一个段（见 [knowledge-and-skills.md](knowledge-and-skills.md)）：

- **收录范围。** `public` 条目的公开字段；`planned` 只收录 id 与名称，标注不可用；`deprecated` 收录 id 与替代关系。
- **检索键。** id、名称、领域、符号、作者/年份、`used_by`、报告/命令反查。
- **返回字段。** id、name、domain、source 摘要、assumptions、used_by、limitations、版本；完整 FormulaSpec 由 `mathlib.lookup` 返回，引用字符串由 `mathlib.cite` 生成。

| 使用方 | 接口 | 行为 |
|---|---|---|
| 人类（UI/CLI） | 知识面板 `mathlib.*`、`stkcraft-cli knowledge formula <id>` | 检索、查看出处与使用点；只读 |
| AI | `system.knowledge` → `knowledge.search` → `mathlib.lookup` → `mathlib.cite` | 引用公式 id + 出处 + 假设；不推导未登记的公式 |
| 报告 | 报告元数据 `formulaIds` | 生成「算法与出处」区块 |
| 对象 skill | `skill.json` 的 `formulas` | 列出该对象相关公式与角色 |
| 审计 | `used_by` 反向索引 | 给定命令/报告字段反查公式 |

**AI 规则。**

- 解释数值结果时必须引用公式 id 与出处；不得用模型记忆补全出处。
- 问「某算法怎么算」时，先返回 FormulaSpec 的假设与适用范围；无登记时直说「知识包中没有该公式」，可提示已登记的相关公式。
- 不得生成新公式、修改注册表或声称某公式「符合标准」；数值只来自命令执行结果。
- 引用格式与报告一致：`[formula astro.sgp4.initl · Vallado et al. 2006 · §3]`；同时引用资料库文档时并列两种格式。
- 离线、无 key 时公式检索照常可用；AI 只是可选解释层。

## 版本与发布策略

### 版本

| 变更类型 | 版本影响 | 处理 |
|---|---|---|
| 新增公式 | minor | 新增 id、测试、`used_by`、文档 |
| 同一算法修实现缺陷且数值变化 | patch 或 minor | 记录 CHANGELOG；精度声明与报告标记同步更新 |
| 出处更新（同一算法、同一语义） | patch | 更新 `source.revision`/`retrievedAt`，保留旧记录 |
| 算法替换或语义变化 | major | 新 id；旧 id 标 `deprecated` 并给替代 |
| FormulaSpec 结构变化 | major + `schemaVersion` | 迁移链与兼容读取 |
| 公开 API 破坏性变化 | major | 按 semver；下游按 CHANGELOG 迁移 |

- 公式 id 永不复用；弃用条目至少保留两个 minor 版本后才可移除，移除记录在 CHANGELOG。
- `mathlib` 版本与注册表哈希记入项目 manifest 与报告 provenance，保证「同场景、同版本、同算法」可复现。
- 与 app 版本解耦：V0.1.0 应用使用 `mathlib 0.1.x`；应用发布说明写明所用 mathlib 版本与公式数量。

### 发布与提升

- **V0.1.0 阶段。** `mathlib` 作为工作区内部 crate（0.x），不发布 crates.io；API 可调整但必须走 CHANGELOG 与版本号。
- **发布条件。** 1.0 前不承诺 API 稳定性；1.0 时公开 API 冻结并按 semver 维护。
- **提升到 craft-libs 的条件：** 只依赖许可白名单内 crate；不依赖 STKCraft 内部类型；公开 API 文档完整；测试与向量可复现；跨平台与 WASM 构建通过；双许可文件与 SPDX 头齐全；包内无标准正文、用户数据、内核数据；有 CHANGELOG 与 MSRV 声明。
- **发布清单：** `cargo publish --dry-run` 通过；文档在 docs.rs 可构建；包内文件清单人工核对；数据表（闰秒表、EOP、星表）的许可与署名写入 [ATTRIBUTION.md](../ATTRIBUTION.md) 或数据文件头；发布说明列出公式数量与新增/弃用。
- **下游使用。** 其它 Craft 应用通过 crates.io 或 git 依赖使用，不复制源码；使用方在报告中保留 mathlib 版本与出处。

## 与其它文档的关系

- [architecture.md](architecture.md)：crate 分层、依赖方向、输入上限；`mathlib` 的 L0/L1 位置与 `math`/`frames`/`astro`/`access` 的分工以架构为准。
- [knowledge-and-skills.md](knowledge-and-skills.md)：公式注册表如何进入知识包、如何被 AI 检索与引用、对象 skill 如何列公式。
- [ai.md](ai.md)：AI 的 provider、consent、引用规则；本文定义公式引用格式与「不编造出处」的边界。
- [ccsds-standards.md](ccsds-standards.md)：标准出处的文档号、版本与本地文件哈希来源；本文不复制标准正文。
- [releasing.md](releasing.md)：公共库发布、依赖许可、发布清单；本文的 mathlib 提升条件与之衔接。
- [gaps.md](gaps.md) 与 [roadmap.md](roadmap.md)：M13 的工时、缺口与交付顺序；本文数字与此一致。
- [ADR 0005](adr/0005-mathlib-and-skills.md)：mathlib 作为公共库与出处门禁、knowledge/skills 单一事实源的决策、理由与替代方案。
- [formal-methods.md](formal-methods.md) 与 [ADR 0007](adr/0007-mathlib4-lean.md)：mathlib4/Lean 4 形式化层的角色、范围、工具链与不链接/不捆绑边界。

## Revision history

| 日期 | 变更 | 摘要 |
|---|---|---|
| 2026-12-22 | minor | P2ar 统一视线和圆锥计算，更新定理范围和调用证据。 |
| 2026-12-22 | minor | P2ap 登记反解、岁差角、黄赤交角、春分点投影与偏置。 |
| 2026-12-22 | minor | P2ao 增加时间与插值条目，区分 36 条限定命题和 6 条单次输出证明。 |
| 2026-12-22 | minor | P2am 登记 30 条局部命题，核查共享椭圆状态计算路径。 |
| 2026-12-22 | minor | P2al 区分局部定理与完整算法，核查 Rust 入口并修复 J3 赤道极限。 |
| 2026-12-22 | minor | 登记 WGS84 变化率、地固速度航向和星下点速率，共 27 条。 |
| 2026-12-22 | minor | 登记 CIO 地固系旋转和公开矩阵验证，目录共 26 条。 |
| 2026-12-22 | minor | 登记共时视线距离变化率及端点交换不变性，目录共 25 条。 |
| 2026-12-22 | minor | 登记地心下视与横向速度约束，目录共 24 条。 |
| 2026-12-22 | minor | 登记矩形视场投影角与四平面边界测试，目录共 23 条。 |
| 2026-12-22 | minor | 登记站心几何变化率、奇异点处理和差分复核，目录共 22 条。 |
| 2026-12-21 | minor | 增加站心 AER 公式、出处、适用域、退化处理和测试，目录共 21 条 |
| 2026-11-09 | minor | 统一用户版本/CHANGELOG 规则与基础优先的当前状态边界；保留原设计记录 |
| 2026-11-08 | major | 初版：mathlib 公共库定位、FormulaSpec 字段表与完整示例、八个域的示例公式目录（全部示例，待实现）、出处规范与不复制原文边界、`cargo xtask mathlib` 门禁（ML-01–ML-12）、报告/UI 出处显示、知识包与 AI 引用接口、版本与发布/提升策略 |
| 2026-11-08 | major | 采用 mathlib4/Lean 4 形式化层：运行时库更名 `stkcraft-mathlib`、FormulaSpec 增 `lean`/`proofStatus`、新增形式化字段说明与 M17、数字更新为 1,260–1,950 / 3,840–5,890、数值 35% |
