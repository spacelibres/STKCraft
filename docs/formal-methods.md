> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** minor · **Target:** Ansys STK 13.1.0（2026 R1 基线）

# 形式化方法：Lean 4 + mathlib4（Formal Methods）

STKCraft 的数学分两层：**运行时数值实现**（纯 Rust，`stkcraft-mathlib`）与**形式化规范/证明**（Lean 4 + [mathlib4](https://github.com/leanprover-community/mathlib4)，`stkcraft-formal`）。mathlib4 是形式化数学库，不是数值库，也没有可被 Rust 直接调用的运行时——把它当“数学依赖”嵌入产品会带来 GB 级工具链、分钟级构建和不可控的运行时，因此只作为**开发期证明层**。

## 为什么用 mathlib4、但不链接它

- **能提供什么**：实分析、线性代数、四元数/旋转、区间算术、数论与序结构等形式化定义与定理；可让“公式出处”从文献引用升级为**机器检查的定理**。
- **不能提供什么**：SGP4、HPOP、访问几何、坐标系实现等航天算法，也没有稳定的 Rust ABI；它不是数值计算库。
- **结论**：运行时仍用 Rust；mathlib4 用于核心恒等式的定义与证明，以及 FormulaSpec 的 `lean` 引用。产品二进制不链接 Lean、不捆绑工具链、不要求用户安装 Lean。

## 形式化工程结构

```text
formal/                    # Lean 4 包（stkcraft-formal），Apache-2.0
  lakefile.toml            # 依赖 pinned mathlib4 commit
  lean-toolchain           # Lean 版本，固定
  Stkcraft/
    Frames.lean            # 旋转/四元数/坐标变换恒等式
    Orbit.lean             # 开普勒方程、根唯一性等
    Geodesy.lean           # 椭球/大地坐标恒等式
    Interval.lean          # 区间算术与访问区间性质
    Registry.lean          # 公式 id ↔ 定理名映射（供 xtask 生成）
```

- `lake build` 在安装 Lean/elan 的机器上构建；mathlib4 以 commit 固定（记录在 `formal/lakefile.toml` 与本文），升级单独 PR。
- 证明产物与 `stkcraft-mathlib` 的 FormulaSpec 通过 id 对齐：`cargo xtask lean` 读取 `Registry.lean` 生成/校验 `lean` 字段。

## V0.1.0 的证明范围（10–15 条核心恒等式）

| 公式 id | 内容 | 形式 | 状态 |
|---|---|---|---|
| `math.quat.compose` | 四元数复合与旋转复合一致 | 恒等式 | proved（目标） |
| `math.dcm.orthonormal` | 方向余弦矩阵正交、行列式 +1 | 恒等式 | proved（目标） |
| `frames.chain.assoc` | 坐标链复合结合律 | 恒等式 | proved（目标） |
| `astro.kepler.unique` | 开普勒方程在 0≤e<1 时根唯一 | 存在唯一性 | proved（目标） |
| `astro.kepler.monotone` | M → E 单调 | 单调性 | proved（目标） |
| `geodesy.ellipsoid.norm` | 椭球面法向与大地纬度关系 | 恒等式 | proved（目标） |
| `geodesy.ecef.geodetic` | ECEF↔大地坐标互逆（非极点） | 互逆 | proved（目标） |
| `math.interval.intersect` | 区间交/并的结合与交换 | 代数律 | proved（目标） |
| `access.interval.order` | 访问区间有序、不重叠 | 序性质 | proved（目标） |
| `math.series.trunc` | 截断级数误差界（用于星历插值） | 误差界 | 目标 |
| 其余（SGP4/HPOP 数值算法） | 不在形式化范围 | — | unproved / not-formalizable |

“proved（目标）”表示 V0.1.0 要交付的证明，不是当前已证明；未证明的公式必须在 FormulaSpec 标 `unproved`，不得声称全部形式化。

## FormulaSpec 扩展

`FormulaSpec` 在原有字段（id、名称、领域、符号/LaTeX、出处、假设、单位、实现、测试、used_by）之上增加：

| 字段 | 类型 | 说明 |
|---|---|---|
| `lean.project` | 字符串 | 固定 `stkcraft-formal` |
| `lean.module` | 字符串 | 如 `Stkcraft.Frames` |
| `lean.theorem` | 字符串 | 如 `chain_assoc` |
| `lean.mathlibRev` | 字符串 | pinned mathlib4 commit |
| `proofStatus` | 枚举 | `proved` / `unproved` / `not-formalizable` |

`cargo xtask mathlib` 检查：核心公式缺 `lean` 或 `proofStatus` 失败；`cargo xtask lean` 在 owner 机器构建证明并核对 Registry 与 FormulaSpec 一致。

## 工具链与发布门

- 工具链：Lean 4 + elan + lake；mathlib4 缓存可达 GB 级，首次构建慢，后续增量。
- **不进共享 CI**（house rule 11 要求 CI 只调 craft-common-actions），作为**发布前 owner-run 门**：`cargo xtask lean` 输出构建结果与定理清单，记录在发布检查表。CI 只做轻量检查：`formal/` 清单、Registry 与 FormulaSpec 的引用一致性。
- 发布产物不含 Lean、mathlib4、`.olean` 或工具链；`formal/` 源文件随仓库发布（Apache-2.0）。

## 许可与归属

- mathlib4、Lean 4：Apache-2.0（Craft allowlist 内）；`formal/` 内的定义/证明为原创，除非注明引用 mathlib4 定理。
- 不复制 mathlib4 源码；依赖通过 lake 拉取并 pinned commit。`NOTICE` 记录用途与版本。

## 与 AI / 知识包

- 知识包 `mathlib.formulas[]` 增加 `lean`/`proofStatus`；AI 回答公式时必须引用公式 id、出处与证明状态（proved/unproved）。
- AI 不得把 `unproved` 说成已证明；不得声称 SGP4/HPOP 已被形式化。

## 已确认决策（2026-11-08）

- mathlib4/Lean 4 **只作形式化层**，不嵌入产品运行时；产品保持纯 Rust。
- V0.1.0 **只证 10–15 条核心恒等式**，不承诺 SGP4/HPOP 全算法。
- pinned mathlib4/Lean 由维护者**按季度**以单独 PR 升级；升级窗口与证明修复记录在发布检查表。

## 风险与边界

- 证明成本高、mathlib4 API 演进快、构建环境重；缓解：V0.1.0 只覆盖核心恒等式，pinned commit，证明单独 PR，不阻塞功能。
- 形式化证明不等于数值实现正确：数值精度仍以公开基准与 STK oracle 为准。
- 不提供 Lean 运行时/FFI；若未来要嵌入 Lean，需新的 ADR 与安全评审。

## 待核实

- mathlib4 当前版本与 Lean 版本（以 lakefile/lean-toolchain 为准）。
- 10–15 条恒等式中哪些在 mathlib4 已有可直接复用的定理、哪些需自写。
- Lean 构建时间/缓存的实测数据（V0.1.0 目标）。

## Revision history

| 日期 | 变更 | 摘要 |
|---|---|---|
| 2026-11-08 | major | 初版：Lean 4/mathlib4 形式化层、证明清单、FormulaSpec 扩展、发布门、许可与边界 |
| 2026-11-08 | minor | 记录 owner 确认：形式化层边界、V0.1.0 证明范围、季度升级策略 |