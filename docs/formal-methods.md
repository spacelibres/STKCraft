> **Last reviewed:** 2026-12-30 · **Last updated:** 2026-12-30 · **Change:** minor · **Target:** Ansys STK 13.1.0（2026 R1 基线）

# 形式化方法：Lean 4 + mathlib4（Formal Methods）

STKCraft 的数学分两层：**运行时数值实现**（纯 Rust，`stkcraft-mathlib`）与**形式化规范/证明**（Lean 4 + [mathlib4](https://github.com/leanprover-community/mathlib4)，`stkcraft-formal`）。mathlib4 是形式化数学库，不是数值库，也没有可被 Rust 直接调用的运行时——把它当“数学依赖”嵌入产品会带来 GB 级工具链、分钟级构建和不可控的运行时，因此只作为**开发期证明层**。

## 历史时间轴回放

历史响应的文件摘要可以核对原件。证明输入更新后，旧的访问上下文不再适用于新的任务。保留原件，使用原始工程、同一 OEM、地球定向数据和原查询重新求解。不要改写历史响应或把旧的来源序号带入新请求。

同一站点的视线条件与最低仰角条件可分别生成两条轨道。来源按端点和上下文摘要排序，摘要改变时两条轨道可能互换序号。比较时先要求保存的视图和筛选条件一致，再在每份结果内按端点和上下文摘要将来源与轨道一一对应。只有比较副本按轨道顺序核对各层的时长、边沿、差集操作数和偏移来源。下载、MCP 与 Lean 仍使用重算的原始字节。

以下离线用例需要事先保留的固定输入。工程目录由 `STKCRAFT_P2AZ_DIR` 指定，轨道和每日地球定向文件分别由 `STKCRAFT_ISS_OEM_XML` 和 `STKCRAFT_IERS_A` 指定。网页回放还需要 `STKCRAFT_ISS_CIO_PROJECT`、`STKCRAFT_CIO_DIR`、`STKCRAFT_ISS_TIMELINE` 和 `STKCRAFT_WEB_CHECK`。按原归档批次设置 `STKCRAFT_P2XX_DIR`，XX 取 AT、AW、AY、BF、BI、BM、BP、BR、BS、BW 和 BX。各测试保留独立的原件或批次摘要。缺少输入时不得用示例替代。

```text
cargo test --release --locked --offline -p stkcraft-engine --lib param_spec_tests:: -- --include-ignored
cargo test --release --locked --offline -p stkcraft-web --lib -- --include-ignored
cargo test --release --locked --offline -p xtask proofs:: -- --include-ignored
```

xtask 测试检查命题生成以及 Rust 和 MCP 的一致性。Lean 需要单独运行，输入当前响应及独立留存的摘要。上述分组用例使用 `cargo xtask lean --groups at-least 5143532409668 <file> <sha256>`，阈值单位为 TAI 纳秒。

## P2eq

[固定来源](https://github.com/spacelibres/STKCraft-MathLib4/blob/98e4d3a6730adff2608dee5c23701f6da65f6e12/formal/Stkcraft/Scientific.lean)中，`Stkcraft.orbital_ntc` 假设 RIC 已正交归一，证明平面旋转保长且可逆。若速度在 R、I 的单位分量为 u、v，且 v 为正，N、T 分量为 vR−uI、uR+vI。`Stkcraft.sampled_secants` 证明对二次多项式，左、右时间间隔 l、r 为正时，左右差商的加权和恰等于中心导数。权重为 r/(l+r)、l/(l+r)。采样轨道的误差上界、近径向条件和浮点实现仍待证。

## P2ep

[Relative.lean](https://github.com/spacelibres/STKCraft-MathLib4/blob/e80045bb2a6e006dc37e64057717f832daa65de6/formal/GeoCalc/Relative.lean) 对同一惯性基底下的可微状态求距离平方的导数，要求距离非零。七条命题含正负轴符号、反向观测、局部角速度投影及速率平方分解。核对 `providerPins.formal.relativeSha256` 和 `modules.formal.relative.sourceSha256`。未证明传播器速度等于采样位置的导数，也未证明浮点实现。

## P2eo

[七条轨道命题](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/GeoCalc/Osculating.lean) 在实数域核对角动量平方、偏心率向量平方、能量关系、三种圆锥曲线分类和非抛物线近拱点公式。要求同一中心、时刻和惯性轴，正距离、正 GM 及非零角动量。来源为 [NAIF OSCLTX](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/oscltx_c.html) 和 Vallado 第四版第 2 章。通过 `modules.formal.osculating` 及 `cargo xtask lean` 核对摘要、声明顺序与公理。浮点实现、角度恢复和源数据精度尚未证明。

[GeoCalc 0.2.23](https://github.com/spacelibres/STKCraft-Geocalc/blob/v0.2.23/src/geometry/orbit.rs) 把偏心率距 1 不超过 1e−10 的值归入抛物线。倾角距 0 或 π 小于 1e−10 rad 时按赤道处理。本工程按该版本真近点角分支在 e ≤ 1e−10 时隐去依赖近拱点的角。阈值是数值约定。TT 尺度的测试 GM 取自 [IERS 2010 第 1 章](https://iers-conventions.obspm.fr/content/chapter1/icc1.pdf#page=5)，换算后为 398600.4415 km³/s²，不作默认值。

## 算法证据要求

所有科学算法都必须有数学依据和明确的证明义务。**注册表收录 50 条限定范围的命题和 6 条开普勒单次输出证明，完成 Rust 可执行实现对应证明的算法为 0 个。** 全项目算法总数尚未确定。编译成功、文献引用或单次样例吻合都不足以扩大结论。

1. 先登记公式 ID 和真实的 Rust 入口，说明公开模型、单位、参考系、时间尺度、系数归一化、假设、错误条件和调用位置。宣称具体命令使用某算法前，还要核实命令实际走过的调用路径。
2. 在 [STKCraft-MathLib4 Scientific.lean](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/Stkcraft/Scientific.lean) 写出精确命题、公式 ID、适用范围和剩余义务。公共定义放在 `Basic.lean`。实数域证明只在命题假设下有效，每条登记定理只能对应一个公式。
3. 证明数学模型与可执行路径的关系，包含浮点舍入、异常输入、收敛、条件数和容差。输入来源、观测不确定度、独立计算和可复现参考比较分别记录。不得从测试分类推断误差界。
4. `FormulaSpec.lean` 指向局部定理，`proofStatus` 表示完整算法的状态。当前缺少可执行实现证明格式与校验器，注册表拒绝 `proved`。已有探索性计算仍可用。调用方明确要求只用已证明算法时，遇到未完成的路径必须拒绝。

## 复算与可信边界

### 文本 PCK 选取

P2en 使用 GeoCalc [REVIEW-042](https://github.com/spacelibres/STKCraft-Geocalc/blob/v0.2.23/docs/science/REVIEW-042.md) 的独立文件模式。运行期和本地核验共用最终生效的赋值。批次要求天体编号采用规范有符号整数写法，最终赋值为数值且分量数正确。核验器拒绝负数和负零。正零的编码可以核验，物理查询仍拒绝整个字段。结论限于提供的数字和位模式对，文件归属、Rust 解析与物理有效性分别核对。

P2ei 对 GM 和 RADII 两次查询复用下文的 `ck_scan_miss` 与 `ck_scan_priority`。列表按优先级从高到低排列。只有缺少变量名才算未命中。带来源的值和终止查询的校验错误都算已决结果。两份文件中的两种字段各设五种状态。Rust 测试 `text_pck_checks_all_two_source_definition_combinations` 用由低到高的覆盖规则独立核对全部 625 种组合。两条命题不证明文本解析、算术、单位、浮点实现或物理精度。

[PckConstants.lean](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/GeoCalc/PckConstants.lean) 的 SHA-256 为 `fe64b8c5e76ed4dd32ce612017b2432c4b7f128dbca912d23038c289d871386a`。P2ek 单独固定以下结论。它们不改变 50 个公式的完整证明状态。

- `pck_gm` 和 `pck_radii` 要求解码后的一个 GM 或三个半轴均为正。`pck_wrong_arity` 与 `pck_not_positive` 分别排除项数不符与含非正值的列表。有限值检查由读取器负责。
- `pck_distance` 用共同正分母缩放绝对误差。`pck_nearest` 在严格递增的网格上从左右邻点的距离比较推出内部点的全局最近性。`pck_even_neighbor` 区分相邻自然数的奇偶性。下文的有限网格证明覆盖端点，十进制转浮点实现仍须单独验证。

### 非负有限 binary64

[Binary64.lean](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/GeoCalc/Binary64.lean) · SHA-256 `5f5a44504c8f793f9eebdd87dc8239468179b939b78e9504532288e783949882`

P2el 复用 `Scientific.lean` 的位模式解码器。证明相邻编码间距、严格递增、奇偶性、距离的整数缩放、邻点判据和网格上解的存在唯一性。对自然数 n 和正整数 d 构成的 n/d，`binary64_certificate` 证明通过 `check64` 的位模式是非负有限网格上唯一的最近取偶结果。十个合成用例覆盖两个端点、次正规数及指数交界处的等距取偶。溢出至无穷、十进制文本转换和物理有效性仍需单独验证。

### 十进制字节和 binary64 位模式

[Decimal64.lean](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/GeoCalc/Decimal64.lean) · SHA-256 `08e1433f1f92c9f0b9923fc3cf3a1375e0797a70a3ab208e57d09d23885b1f43`

运行 `cargo xtask lean --pck <文件> <sha256> [<文件> <sha256> ...]`。提供 1 至 8 个独立审查的本地文本内核及不重复的小写 SHA-256。每个文件最多 16 MiB，每批最多 512 个分量。按规范 BODY 键取最后一次赋值，拒绝增量赋值。GM 是单值，单位 km³/s²。RADII 是三个半轴，单位 km，按文件顺序从 0 编号。

依据 [NAIF 文本内核约定](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/kernel.html)取受限语法。Lean 独立解码最多 128 个 ASCII 字节，允许前置正号、可选小数点和 E/e 或 D/d 有符号指数，尾数至少一位数字，指数绝对值最多 400。只有精确零能舍入为零，超过最大有限值的输入不予核验。逐对证明最近取偶。报告绑定文件、数字摘要和位模式，另列整个物理字段的验收结果。任一分量为零时拒绝该字段。文件解析、实现对应关系、单位和来源精度仍需独立审查。

### CK 查询历史

[历史证明源码](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/GeoCalc/CkHistory.lean) 的 LF 字节 SHA-256 为 `42a34e143ee74418805cac2977ad2dfe6bd03939c524d089371293901507dcc9`。通过 `modules.formal.ckHistory` 核对八条命题。按优先级搜索时，首个终态包括报错。仅在求值确定且每次请求前都重置两类历史的前提下，倒序输入才对应倒序输出。缺口端点命题将精确中点分给较早端点。对于导数乘积不变的 1 子型，正的秒每计数因子发生变化会改变非零角速度分量。

验证器要求逐条匹配公理集。缺测命题依赖 propext 与 Quot.sound。优先级、重置和倒序命题只依赖 propext。其余四条还使用 Classical.choice 与 Quot.sound。上述证明不覆盖记录插值、有限精度运算或原生读取器保留的状态。

### CK 时钟窗口

[独立证明源码](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/GeoCalc/CkWindow.lean) 的 SHA-256 为 `58757df42a375b6452028ddca8cfae5d6abd27f7916d412b0cecaaa65f1b5b34`。通过 `modules.formal.ckWindow` 核对。四条实数命题覆盖区间归属、零容差、端点扰动界及同一仿射时钟段内的偏移。不得据此把一个段的速率套用到另一个段。实际命中计数须用原时钟换算。

0.1.8 新增五条命题，覆盖单段仿射反算、有符号偏移分解、共同正单位下的比较、零限值和时钟跳变。Rust 使用共享解码器，将有限 binary64 秒值表示为 2⁻¹⁰⁷⁴ 秒的整数倍。对回算历元和命中历元分别与原始请求比较。`ck_et_units` 只证明解码后的大小关系。位解码、TDT 转换、时钟标定、物理指向和整套程序均不在该证明范围内。

将三个操作数统一表示为 2⁻¹⁰⁷⁴ 个计数的整数倍，仍满足 `ck_et_units` 的正单位前提。选样沿用舍入区间，越界标记使用精确比较。合成 CK1 反例中，请求计数为 ½ − 2⁻⁵⁴，半径为 3½，上端点舍入后命中计数 4。减法舍入掩盖了 2⁻⁵⁴ 个计数的越界，整数比较可检出该差异。整个比较不混用秒和计数。

48 个 CK5 边界样本来自两组正的 binary64 规格化数，各 24 次。按 2⁵⁵ 放大为整数后，计数 260.1625 和 6140.1625 对应的差值分别超出编码容差 0.1 共 819 和 13,107 个单位，均小于对应网格步长 2,048 和 32,768 的一半。三条整数命题证明这两个下端点在各自均匀网格上有唯一最近点。Rust 回归测试将浮点位模式与这些整数对应。一般浮点舍入、记录选择与 Rust 实现对应关系尚未证明。

### 四元数实数恒等式

[Quaternion.lean](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/GeoCalc/Quaternion.lean) 研究缩放后的平方范数、归一化乘积、格拉姆矩阵、行列式、角速度表达式中的公共尺度和非零实数 t 对应的 `(t, −t, t, −t)`。这七条命题使用精确实数运算，没有给出二进制浮点、导数样本、插值或 Rust 实现的误差界。

`cargo xtask mathlib` 按 `modules.formal.quaternionScale` 核对独立源码摘要。运行 `cargo xtask lean` 检查执行前后源码、定理顺序和公理。CK 布局审计结果不能替代本组结果。两组均不改变原有 50 条公式声明。

### DAF 与 CK 整数布局

[MathLib4 的独立输入](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/GeoCalc/CkLayout.lean)以整数控制字段为前提。七条命题覆盖记录定位、分组、固定宽度样本范围、布局总长度、CK2 计数反解及 CK6 小段目录与选取范围。

`cargo xtask mathlib` 核对源码 SHA-256。实际复算使用 `cargo xtask lean`，按 `modules.formal.ckLayout.theorems` 给出的顺序核对所有公理输出。即使传入其他公式证据包，也只使用固定 Git 版本中的 CK 源码。常规 50 条公式证据的条数不变。该审核不保证浮点控制字段解码、Rust 执行或姿态误差。

### 工具链与输入

Lean 4.7.0（提交前缀 `6fce8f7d5cd1`）和 mathlib4 的 `a45ae63747140c1b2cbad9d46f518015c047047a` 版本受 [lean-toolchain](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/lean-toolchain) 与 [lake-manifest.json](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/lake-manifest.json) 约束。两者均为 Apache-2.0，仅限开发验证。产品不链接、打包证明工具。参见[构建说明](../formal/README.md)。

- `cargo xtask lean` 核查编译器和各依赖 Git 版本，把警告视为错误，重新编译本项目模块，导入工程根后逐条执行 `#print axioms`。允许的基础公理限于 `propext`、`Classical.choice` 和 `Quot.sound`。编译器与预备好的依赖缓存属于可信输入，此步骤未从零重建上游库。
- `cargo xtask lean --write-evidence` 同样先执行验证，成功后更新 `crates/mathlib/proof-evidence.json`，须审查差异。SHA-256 绑定统一为 LF 的证明文件、工具链与 Lake 配置、公式构造器、证据定义与测试判据、所属域的 Rust 源文件、去掉自动 Lean 引用后的公式元数据及实际公理清单。摘要不覆盖所有间接调用者，也不能证明命题与 Rust 实现等价。
- `cargo xtask mathlib --check` 离线检查证据、注册表、公开 Rust 函数、待办清单和生成文档。它不执行 Lean，也不验证签名。修改命题或绑定后先重建证据，执行 `cargo xtask mathlib --write-docs`，同步英文表格并执行 `cargo xtask knowledge --write`。只要还欠证明，单独的 `cargo xtask mathlib --strict` 必须失败。共享 CI 工作流保持不变。

## 协方差的半正定性

数学库的 `stats.covariance.psd` 按 [Boyd 与 Vandenberghe 附录 A.5.5](https://web.stanford.edu/~boyd/cvxbook/bv_cvxbook.pdf#page=664) 检验一个实对称块的二次型。取主元 $p$、剩余列 $b$ 和剩余子矩阵 $C$。正主元将检验化为 $pC-bb^T$ 的半正定性。零主元要求 $b=0$ 再检验 $C$。负主元直接失败。

`Stkcraft.covariance_packed64` 的输入是按下三角逐行排列的 21 个 [binary64 原始位串](https://docs.oracle.com/cd/E19957-01/806-3568/ncg_math.html)（表 2-4）。6 × 6 对称矩阵的每个下三角位置恰好对应一个存储项。任何位置的指数字段为 2047 都返回 `none`，即使之前出现负对角元也一样。有限值拆分后可精确重组，带符号系数的绝对值小于 $2^{53}$。

有效指数取指数字段与 1 中的较大值，仅正规数的带符号整数系数包含隐含首位。基准指数取所有非零元素的最小有效指数，没有非零元素时取 1。整数乘以 $2^{\mathrm{base}-1075}$ 可精确还原实数值，包括次正规数和正负零。`Stkcraft.covariance_elimination` 再证明完整主元递归与二次型非负等价。协方差和开普勒证据均绑定共用 Rust 解码器。Lean 可执行模型将下三角逐项更新归约到这个递归。对有限输入，半正定时返回 `some true`，否则返回 `some false`。Rust 的位读取、下标、原位修改、整数库、编译器行为和统计标定仍需单独核验。

## 待完成的盘点

Rust 语法检查覆盖扁平公式模块中的顶层公开自由函数。排除注册表构造器后，50 个入口已登记。任何未绑定的公开公式都会导致检查失败。集合变化必须复核。宏、私有函数、方法和其他 crate 尚需单独分析。

| 待核查模块 | 现有命题外的证明义务 |
|---|---|
| `astro/{propagator,sgp4,sdp4}` | 摄动力模型、传播分支、共振处理、终止条件和状态误差 |
| `time`、`frames`、`ephem` | 历史时差、数据身份、地球定向、旋转链和星历内核插值 |
| `access/search`、`scenario`、`report` | 事件隔离、窄窗口、不连续性和各调用端的可复现性 |
| `formats` 与引擎 | 单位和参考系解释、输入校验、选模和到已审计算法的实际分派 |

## 访问时间界限

设 TAI 边界区间为 `L ≤ M ≤ U`。`access.event.bracket` 给出区间内任意时刻与估计值的最小统一误差界 `max(M − L, U − M)`。只有精确中点到两端的距离相等。Rust 将对外报告的分钟中点通过场景时钟量化。奇数个纳秒无法等分成整数纳秒。

设两个边界区间分别为 `[a,b]`、`[c,d]`，且 `b < c`。`access.window.duration` 给出从两个区间分别取时刻所能得到的最紧时长范围 `[c − b, d − a]`。分析期截断将一端固定为单个时刻。两条实数定理都以对应边界落在区间内为前提。事件是否存在、是否唯一、搜索完整性、时钟舍入、实现对应性和模型误差仍需独立验证。

### 区间累计

`access.interval.accumulate` 以同一 TAI 网格上的有符号整数表示端点偏移，累计时检查无符号加法溢出。Lean 定理 `Stkcraft.interval_accumulation` 证明在内部切分时长度可加。下一正时长区间恰好计入覆盖或空档其中一项时，两项之和保持等于已处理的总长度。Rust 在返回前检查守恒。证明以整数端点有序为前提。量化、排序、对象分组、机器算术和输入窗口的正确性仍待证明。纳秒级时间网格不能说明轨道精度达到纳秒级。

### 单个区间的定宽模型

`Stkcraft.interval_u128` 对全部 `i128` 端点和 `u128` 初始累计值成立。端点是同一 TAI 网格上的纳秒偏移。模型将端点按模 2¹²⁸ 编码，按有符号顺序选择相减方向，证明绝对差可由无符号 128 位表示。累加后用低 128 位与原累计值比较来判断进位。区间为正且数学和小于 2¹²⁸ 时返回宽度和新总量，恰好达到上限也接受。空段、倒序或溢出返回空值。

Rust 入口 `accumulate_interval_ns` 使用 [i128::abs_diff](https://doc.rust-lang.org/std/primitive.i128.html#method.abs_diff) 和 [u128::checked_add](https://doc.rust-lang.org/std/primitive.u128.html#method.checked_add)。`cargo xtask mathlib` 核对签名、计算表达式、返回顺序及[证据文件](../crates/mathlib/interval-machine.json)中的源码、检查器、命题与登记输入摘要。公式、模型或检查器变化时，审阅后用 `cargo xtask lean --write-evidence` 重建，再用 `cargo xtask lean` 复核。公理审计限定为 `propext`、`Classical.choice` 和 `Quot.sound`。

Rust 调用 `stkcraft_mathlib::interval_machine::checked_for` 时传入留存的公式输入摘要。精确查询 `access.interval.accumulate` 可从 `formula.evidence.fixedWidthModel` 读取同一记录。运行时匹配内置记录，源文件核查和 Lean 复核在开发期完成。该模型尚未证明 Rust 原语、诊断副作用或编译结果与模型等价，也未证明端点量化、区间互斥和事件完整性。

### 核查一份时间轴归档

保留 `timeline.compute` 设置 `includeTransitions: true` 后的紧凑 JSON 原始字节和独立留存的 SHA-256。只取结果本体，去掉 MCP 或 HTTP 协议外层，不能重新排版或追加换行。只对同一不可信文件重算摘要只能检查内部一致性。

1. 开启 `access-evidence` 特性，调用 `stkcraft_compute_api::timeline::durations::checked_durations(bytes, expected_sha256)`。Rust 在同一 TAI 网格上核查来源上下文、端点方向、公式引用、查询、分组变化和报告区间。拒绝时返回 `None`。通过核查的空序列有零行。原始场景与过滤条件仍需单独核对，请保留原查询和快照。
2. 本地执行 `cargo xtask lean --timeline <file> <sha256>`，一次传入一到八对文件和小写摘要，摘要不得重复。一项失败则整批拒绝。每份文件最多 32 MiB，来源和派生区间合计最多 128 段，以限制证明生成工作量。只读本地文件，密钥、路径和 JSON 字符串均不进入生成的定理。
3. 核对 `resultSha256`、`sourceSetSha256`、`formulaInputsSha256` 和 `leanSource` 中的具体整数命题。先按 `intervalReport.sources` 顺序列出来源，再列并集、交集、空档与可选的同时可见层。Lean 检查正宽度、顺序、互不重叠、边界、各层整数和及覆盖与空档的时长守恒。命题只覆盖这些数字，提取、分组判定、事件完整性、模型误差和 Rust 精化关系仍待证明。编译器检查定理，审计要求本次实例的公理列表为空。

另行核查的 `Stkcraft.timeline_group` 引理只覆盖一次同时更新和重复投票。用 `knowledge.search` 精确查询 `access.interval.accumulate`，摘要见 `formula.evidence.timelineAudit.finiteSetLemma`。`report.preview` 同样使用区间累计公式，单份预览缺少时间轴的完整来源和分组证据。本地时间轴证书不写入注册表、工程文件或产品二进制。

### 任一轨覆盖与空档的分区

[STK Time Tool](https://help.agi.com/stk/content/stk/timeTool.htm) 的有序区间列表提供并集与两列表差集。此处将所有来源窗口的并集记为 `any`，以整个分析时段减去并集得到 `gaps`。STKCraft 在同一 TAI 历元的纳秒网格上使用左闭右开区间。相接的覆盖段合并，停止时刻本身没有额外时长。无覆盖时整段为空档，连续覆盖时空档为空。该约定描述报告中的整数时段，不能推断几何求解器对瞬时事件的判定。

`stkcraft_mathlib::partition::checked_partition` 对报告生成和归档复核使用相同的检查。传入分析起止偏移以及两轨各自按时间排序的迭代器，每行依次给出 `(i128, i128, u128)` 的开始偏移、结束偏移和宽度，单位均为 ns。时间游标从分析起点出发，每次必须恰有一轨从游标开始。检查正时长、宽度、交替、首尾相接、末端、两轨耗尽和时长守恒。覆盖至多 20,000 行，空档至多 20,001 行。失败返回 `None`，成功给出首段类型、行数及两轨各自总时长。

`Stkcraft.timeline_partition` 对任意长度、首尾相接的正宽度有序区间列表做归纳。它证明两轨总和等于分析域长度，并对任意整数时刻证明域内命中次数之和为一，域外为零。Rust 额外要求分析域非空且同类相邻段已合并。该定理不判断标签是否正确反映来源。

沿用上一节的紧凑原件和独立摘要，执行 `cargo xtask lean --partition <file> <sha256>`。每次一至八份，每份至多 128 条合并后的覆盖与空档记录。超限整体拒绝。逐份核对 `leanSource` 中的有序行、分析域和各轨总量、声明与结果摘要、来源集合、公式摘要及 `formula.evidence.timelineAudit.partition` 的模型和 Rust 源码摘要。五份实例和通用定理使用 `propext`、`Classical.choice`、`Quot.sound`。原 `--timeline` 的空公理要求保持不变。分区证书不覆盖来源分类、端点量化、漏检、物理精度或 Rust 精化。

### 持续时长筛选

[时间轴命令](runtime-and-data-services.md)以窗口起止 TAI 整数偏移之差作为宽度。来源窗口使用检出事件的估计值，合并窗口按完整分组的开启和关闭边界计算。先将缺失的下限和上限分别解释为 0 和 2¹²⁸ − 1。对已经检查为正的宽度，保留同时满足上下界的原始行。筛选后不重排、不补空档。

`Stkcraft.duration_selection` 对任意整数宽度列表和自然数起始编号做归纳，证明输出编号严格递增、每个编号与宽度对恰在原表存在且满足两个包含等号的界限时出现，并证明保留宽度的和与排除越界行所得的累计值相同。产品从 1 编号。运行 `cargo xtask lean` 复核证明与公理。精确查询 `access.interval.accumulate`，在 `formula.evidence.timelineAudit.durationSelection` 核对源码、定理摘要和适用范围。本定理不证明端点量化、来源分类、事件完整性或 Rust 精化关系。

### 首尾选择与覆盖分区

`Stkcraft.ordinal_selection` 复用 `Stkcraft.duration_selection`。对按时长命中的有序列表，证明选中行数等于请求值与命中数的较小者，原编号严格递增且满足时长条件。原列表可以分解成前段、选中段、后段。取前 N 段时前段为空，取后 N 段时后段为空。三段时长之和等于全部时长命中的总和。

`Stkcraft.ordinal_partition` 以首尾衔接、正长度的半开分区和非负时长下限为前提。保留的覆盖与空档时长各自非负且不超过对应的原总时长。计入两轨各自被排除的时长后，总和严格等于分析域长度。每个域内时刻在原分区中仍且只出现一次。该结论不能证明物理事件均已检出。

`cargo xtask lean --timeline <file> <sha256>` 每批接受 1 至 8 份带 `includeTransitions` 的紧凑 JSON，应独立保留原字节摘要。每份来源区间和派生区间合计最多 128 段。包含 `ordinalSelection` 时，先重放整份归档与索引，再对每条轨道用整数时长核对命中数、原编号列表、选中时长总和。报告中逐份标明参与核对的索引。归档内的坐标、轨道预报和事件时刻仍是输入。

`cargo xtask lean` 将 Rust 中的模型与固定版本的 mathlib4 一起核验，并逐项审计公理。`cargo xtask mathlib` 只做离线绑定检查。知识库 `timelineAudit.ordinalSelection` 给出适用范围、源码及模型摘要。Rust 与模型的完整精化仍待证明。

### 跨间隔分组

`Stkcraft.gap_groups` 要求原编号递增，区间有序且互不重叠。模型从右向左将已选行组成非空组，按序展开可精确还原分组前的输入。每个组内分界都满足合并条件，每个组间分界都不满足。原编号有缺口或间隔等于阈值时必定分开。将相邻端点的差逐项消去，得到每组跨度等于所选各段时长之和加上组内间隔之和。

`cargo xtask lean --groups <at-least|at-most> <ns> <file> <sha256>` 沿用 `--timeline` 的文件及行数预算。内核逐轨从整数端点重算归档声明的时长和首尾条件，核对 Rust 给出的组员、首尾、间隔与时长。每份文件的实例公理表必须为空。通用证明使用审计允许的 `propext`、`Classical.choice` 和 `Quot.sound`。证明范围不含原始物理事件或 Rust 编译结果。

归档已有 `gapGrouping` 时必须用 `--groups` 明示原方向和阈值，普通 `--timeline` 拒绝这类文件。Rust 核对各层摘要、父选择和轨道身份，逐组检查归档值与命题使用的数值一致。`outputs[].gapGrouping.contextSha256` 指明受检索引。Lean 独立复算整数命题。JSON 解析、SHA-256、调用意图与快照新鲜度均不在证明范围内。未含分组的归档仍可用 `--groups` 本地计算，此时没有归档分组摘要。

在 `knowledge.search` 精确查询 `access.interval.accumulate`，读取 `formula.evidence.timelineAudit.gapGrouping` 中的源码与模型摘要、分界语义和待核验项。按需生成的实例不增加登记库的已认证输出数或已证明算法数。

### 双轨差集与相接边界

`Stkcraft.pair_difference` 对任意有符号整数时刻证明两个方向的差集分别满足左侧有效且右侧无效、右侧有效且左侧无效。两者互斥。对称差满足其析取，交换两轨不变。Lean 逐个切除排除区间，再按起点排序并连接相接区间。Rust 在原始转换序列上同时维护两轨状态。独立的 `Stkcraft.pair_touch` 对任意 x < y < z 证明 [x,y) 与 [y,z) 交换前后对称差均为 [x,z)，并证明总时长相加。该边界回归不依赖观测样本。

按[双轨查询](runtime-and-data-services.md)保留完整紧凑结果及其独立 SHA-256。执行 `cargo xtask lean --timeline <file> <sha256>`。同时请求了分组的归档仍用精确条件运行 `--groups`。沿用最多 8 份、每份 32 MiB、每份输入来源与原派生轨共 128 段的限制。每个差集输出的段数不超过两条来源段数之和。

核对 `outputs[].difference` 的有序来源、上下文、三个端点列表与总纳秒。实例以整数端点重做两方向差集与对称差，并检验总和，要求实例公理表为空。批次的 `baseScope` 记录原有核验，`differenceScope` 只适用于含差集索引的文件。来源绑定、原始转换引用、摘要和命令意图由 Rust 核查。知识查询入口为 `access.interval.accumulate` 下的 `formula.evidence.timelineAudit.difference`。这些命题不覆盖 Rust 精化、物理模型、量化误差或事件搜索完备性。

## 局部坐标与姿态

`frames.rotation.enu` 沿用 [EPSG 9836](https://epsg.io/9836-method) 的方向约定。`Stkcraft.local_enu` 在两对正余弦满足单位圆条件下证明东西向和南北向的单位长度、正交性及其向量积指向天顶。极点的水平轴依赖给定的经线。输入是位移向量，平移由调用方负责。

`frames.rotation.quaternion` 对应 [NAIF M2Q](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/m2q_c.html)。`Stkcraft.rotation_quaternion` 从单位四元数推出迹和对角元确定的四个候选量分别等于对应分量平方的四倍，且至少一个候选量不小于 1。Rust 另行检查范数和三个基向量重建的九个分量，绝对差上限为 `64 × f64::EPSILON`，无量纲。该阈值只用于数值接口自检。非对角元恢复、舍入误差和实际定向精度仍待独立验证。

## WGS84 反解和参考系

[EPSG 9602](https://epsg.io/9602-method)给出了椭球与地心坐标的几何关系。令 p = hypot(x,y)，q = 1−e²，N 为卯酉圈曲率半径，t = h/N。代入经线平面的两条坐标方程可得

`p²/(1+t)² + q z²/(q+t)² = a²`。

对于非地心位置，左侧在 t > −q 严格递减。`Stkcraft.geodetic_inverse` 证明此分支的乘子至多一个，并证明在精确的纬度不动点上，投影高度能够还原经线平面坐标。迭代最多 12 次，收敛、舍入和近边界判定仍有待证明。赤道面内 0 < p < ae² 时，两个等距的最近点分别位于南北半球。旧迭代在赤道立即停止，给出更远的驻点。现在 `frames.geodetic.inverse` 要求 h > −qN。轴线上低层函数和普通卫星星下点返回约定经度 0。运动学星下点和 LLA 报告保留未定义状态。速度和角速率另有更严的高度限制 h > −qa。

[Capitaine 等人的 P03 公式](https://www.aanda.org/articles/aa/pdf/2003/48/aa4068.pdf#page=16)用于核对岁差角和平均黄赤交角。Lean 将式 39、40 的相关角秒多项式与整数系数嵌套形式逐项等同。Rust 入口的岁差角时间参数为 J2000 起算 TT 秒，黄赤交角与春分点方程使用 TT 儒略世纪。独立整数求值只检验五个整世纪参数，不确定外推精度。

`frames.equinoxes.principal` 只登记经典投影项，其绝对值不超过黄经章动绝对值。未加入互补项。`frames.bias.j2000` 的三个被动旋转保持向量长度。旋转方向与偏置数值还要用[IERS 约定](https://www.iers.org/iers/en/publications/technicalnotes/tn36)和独立矩阵检验。这些定理不能证明 CIO 地球定向链。

## 椭圆开普勒证明

对 0 ≤ e < 1 和任意实数 M，`Stkcraft.kepler_solution` 证明根存在且唯一，位于 [M−e,M+e] 内。正主值分支进一步收紧到 [M,min(π,M+e)]。在同一展开的角度分支上，候选解 x 的残差估计 r 若与 x−e sin(x)−M 相差不超过 δ，角度误差就不超过 (|r|+δ)/(1−e)。当 e 接近 1 时误差放大。舍入后的零残差不能自行提供 δ。

Rust 保留带符号主值，只接受严格落在区间内部的牛顿步，必要时二分。最多迭代 128 次，耗尽则报错。近拱点处 |E| ≤ 0.5 时将 E−sin(E) 展开到 17 次，并用半角公式计算 1−cos(E)。实数交错级数的截断余项至多为 |E|¹⁹/19!，不包含舍入、角度规约或输入误差。条件数问题参见 [Tommasini 与 Olivieri 2022](https://doi.org/10.1051/0004-6361/202141423)。根数术语参照 [STK 公开文档](https://help.agi.com/stk/content/stk/vehSat_coordType_classical.htm)。

`stateContext.sources[].ellipticKernel` 记录经典根数相对状态、TLE 二体、J2/J4 长期项位置和 HPOP 初始化各自的使用范围与公式摘要。逐条与知识包记录核对 ID 和摘要。TLE 平均根数在此路径仍为近似。任务状态服务仍对移动轨道面求导得到长期项速度。SGP4、SDP4、OEM 使用其他计算路径。根数状态摘要还覆盖 Rust 旋转模块，上层调用者仍不在证明范围内。

## 单次输出的证明

[Kepler.lean](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/Stkcraft/Kepler.lean) 核验 [Vallado 等人 AIAA 2006-6753 修订版 3 第 32 页](https://celestrak.org/publications/AIAA/2006-6753/AIAA-2006-6753-Rev3.pdf#page=32) 中 00005 历元的二体方程。Rust 解析公开根数后，取偏心率、平近点角和求出的偏近点角，按以下顺序固定 IEEE 754 binary64 位模式。角度均为弧度。

| 量 | 十六进制位模式 | 精确有理数 |
|---|---|---|
| e | `3fc7cdc1bf5290c7` | 6700156486586567 / 36028797018963968 |
| M | `3fd59679cc8481a5` | 6076424377368997 / 18014398509481984 |
| x | `3fda59d48575d23e` | 7417118701507134 / 18014398509481984 |

Lean 先用 `Real.sin_bound` 包围 sin(x / 3¹¹)，再用 11 次三倍角恒等式和有理数不等式包围 sin(x)。中间值仅作为待检查的候选区间。代入残差界，得到对以上精确输入的唯一实根 E 满足 |x−E| ≤ 10⁻¹⁵ rad。这个界包含此输出相对该实根的全部数值偏差，不依赖运行时正弦函数精度的假设。它不覆盖原始十进制根数到二进制输入的转换、其他输入、状态向量、SGP4 或实际轨道误差。

`cargo xtask lean` 重算 Rust 输出，按二进制指数和尾数生成有理数命题，用 Lean 独立检查命题类型与公理。单次证书纳入开普勒公式摘要。Rust 调用 `stkcraft_mathlib::evidence::kepler_output(e, m, x, max_error_rad)`。MCP 查询 `knowledge.status` 的 `verification.certifiedOutputs` 和精确公式检索的 `evidence.scopedProof.certifiedOutput`。任一位不同、角度分支不同、容差更严或不合法时，均不得复用证明。完整算法继续标为 `unproved`。

## 有符号角度的单次输出核验

[KeplerInterval.lean](https://github.com/spacelibres/STKCraft-MathLib4/blob/1aa3273eb5b232185c843e122853f4c4653af480/formal/Stkcraft/KeplerInterval.lean) 核查了 00005 历元前 40、15 分钟和历元后 15、40、59 分钟的五组 binary64 数值。它们来自二体模型推算，不能当作公开 SGP4 参考输出。每组偏近点角的绝对误差界均为 10⁻¹⁵ rad。引擎测试直接核对有符号求解器的实际输入输出。TLE 历元采用 DDD.dddddddd 原始数字，每个小数末位对应 864,000 ns。若程序修改了历元字段，以修改后的值为准。

Rust 验证工具使用公分母 2ᵖ × 3ⁿ 精确表示输入及输出的绝对值，对正弦下界向下取整、上界向上取整。Lean 检查小角度初始区间、逐次三倍角推导、最终残差不等式和负角对称性。开普勒证书仍在离线生成。验证工具和运行时协方差检查共用 MIT OR Apache-2.0 许可的 num-bigint 及其依赖 num-integer。Rust 位模式解码、编译器、上游缓存、原始数据及模型仍需独立审计。

`cargo xtask lean --kepler 0.1859667 -1.5518685050737107 15` 接受 1 至 16 组参数，每组依次为偏心率、有符号主值平近点角（弧度）、十进制指数 k（1 至 36）。按独立字符串传递参数，避免命令行先行舍入。检查证书中实际的十六进制位模式。要求的绝对误差界为 10⁻ᵏ rad。输入角必须已在 binary64 的 [−π, π] 内。每组最多推导 32 次三倍角。偏心率接近 1 时，除以 1−e 会放大误差界，验证可能无法给出结论。舍入为零或证明不足都不能作为精度依据。整批命题和公理通过后才输出 JSON，内含生成的 Lean 文本与 SHA-256。自定义验证不修改注册表。

只读 MCP 用 `knowledge.search` 精确检索公式 ID，在 `scopedProof.certifiedOutput` 或 `scopedProof.additionalOutputs` 的同一条记录中匹配三个位模式和容差。禁止用相邻时刻或换过周期的角度复用证明。

## 时间及插值的调用路径

- SPK 第 9、13 型读取器使用 J2000 起算的 TDB 秒调用 `centred_window`。奇数窗口选择较近节点，两个浮点距离相等时比较舍入丢失的余项后再判定是否真正等距。依据见 [NAIF SPK 说明](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/req/spk.html)和 [FastTwoSum](https://www.tuhh.de/ti3/paper/rump/RuOgOi08.pdf#page=4)。定理覆盖索引范围和已知精确余项时的排序，余项提取的浮点实现尚待证明。OEM 使用整数 TAI 历元差选择节点。三次 Hermite 辅助函数调用双节点导数插值。
- 公开时间函数采用显式偏移量或等长日的前推公历，日期有效性和年月日反算由 Chrono 处理。[美国海军天文台的整数日号算法](https://aa.usno.navy.mil/faq/JD_formula)用于独立核对公历日期。任务时钟另用整数 TAI、闰秒表和 Chrono 处理 UTC 闰秒标签。这些标量函数不处理闰秒标签或历史历法切换。

## 独立检查

带谐项的垂向恒等式消除了除以纬度正弦的问题。[公开势函数与勒让德多项式](https://faculty.washington.edu/mesbahi/wordpress/wp-content/uploads/2016/12/SDAC_Exercises.pdf#page=49)提供独立的赤道检查。用 ISS 星历位置做势函数差分检验的是数值一致性，无法测量真实重力场或证明传播模型精度。

## AI 调用和复现

Rust 用 `stkcraft_mathlib::evidence::records()` 与 `formulas::registry()`，知识包见 `knowledge/mathlib/registry.json`。只读 MCP 先调用 `knowledge.status`，再用具体公式 ID（如 `orbit.forces.j2j4`）作为 `query` 调用 `knowledge.search`。检查 `formula.source` 与 `formula.evidence`，引用定理原命题、范围、假设、单位、版本、摘要与 `remaining`。每条记录中的 `regression` 是具体 Rust 测试名，`testReferences[].tolerance` 只说明该测试断言的判据。语法检查核实测试存在，执行结果由测试日志提供。证据缺失、来源不明、适用条件未核实或路径未证明时均按未验证处理。不得据此声称达到 STK 精度。

## Revision history

| 日期 | 变更 | 摘要 |
|---|---|---|
| 2026-12-28 | minor | P2dq 核验有限 binary64 字段的缩放选择。 |
| 2026-12-28 | minor | P2dp 核验协方差的完整整数消元递归。 |
| 2026-12-23 | minor | P2bp 记录双向差集、对称差与相接边界证明。 |
| 2026-12-23 | minor | P2bm 按独立参数核对归档分组与命题。 |
| 2026-12-23 | minor | P2bl 记录分组证明、实例边界和知识查询。 |
| 2026-12-23 | minor | P2bi 核验首尾选择及覆盖时长上界。 |
| 2026-12-23 | minor | P2bf 核验持续时长筛选的行号、边界和总和。 |
| 2026-12-23 | minor | P2be 核验覆盖与空档的半开区间分区。 |
| 2026-12-23 | minor | P2bd 记录定宽区间模型、源码核查和 Rust 查询边界。 |
| 2026-12-23 | minor | P2bc 核对固定时间轴归档的 TAI 整数时长。 |
| 2026-12-22 | minor | P2ap 检查 WGS84 反解分支并登记参考系函数。 |
| 2026-12-22 | minor | P2ao 核查有符号角区间，补充时间与插值证明。 |
| 2026-12-22 | minor | P2an 增加开普勒单次输出的精确位模式、误差证明及其使用限制。 |
| 2026-12-22 | minor | P2am 补充椭圆开普勒反解误差界与按状态来源提供的证明引用。 |
| 2026-12-22 | minor | P2al 限定范围证明、Rust 入口、待办清单与 AI 证据 |
| 2026-11-08 | major | 初版：Lean 4/mathlib4 形式化层、证明清单、FormulaSpec 扩展、发布门、许可与边界 |
| 2026-11-08 | minor | 记录 owner 确认：形式化层边界、V0.1.0 证明范围、季度升级策略 |
