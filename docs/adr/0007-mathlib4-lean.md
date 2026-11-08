> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** minor · **Target:** Ansys STK 13.1.0（2026 R1 基线）

# ADR 0007：以 mathlib4/Lean 4 作为形式化层，而非运行时数学库

- **状态：** 已接受（2026-11-08）；owner 已确认三点（形式化层边界、V0.1.0 只证 10–15 条、mathlib4/Lean 季度升级）
- **日期：** 2026-11-08
- **范围：** V0.1.0 起（证明范围逐步扩大）
- **相关：** [formal-methods.md](../formal-methods.md)、[mathlib.md](../mathlib.md)、[architecture.md](../architecture.md)、[gaps.md](../gaps.md)

## 背景

项目需要“每个公式都有出处、可审计”。此前方案是自建 Rust 公式注册表（`FormulaSpec`）加测试向量；用户要求采用 [mathlib4](https://github.com/leanprover-community/mathlib4)（Lean 4 形式化数学库）。

事实：mathlib4 是定理证明库，不是数值库；没有 SGP4/HPOP/访问几何，也没有稳定的 Rust ABI。把 Lean 运行时嵌入产品会带来 GB 级工具链、漫长构建、wasm 不可用与新的安全面；把公式“自动抽取成 Rust”也不可行。

## 决策

1. **双层数学。** 运行时数值层是 Rust 的 `stkcraft-mathlib`（可执行、可发布、MIT OR Apache-2.0）；形式化层是 `stkcraft-formal`（Lean 4 + pinned mathlib4，Apache-2.0），只做定义与证明。
2. **mathlib4 不进产品。** 不链接、不捆绑、不要求用户安装 Lean；产品二进制不含 Lean 运行时或 `.olean`；wasm 不受影响。
3. **FormulaSpec 增加证明引用。** `lean`（project/module/theorem/mathlibRev）与 `proofStatus`（proved/unproved/not-formalizable）；核心公式缺证明状态即校验失败。
4. **证明范围诚实。** V0.1.0 只证明 10–15 条核心恒等式（旋转/四元数、坐标链、开普勒根唯一性、椭球/大地坐标、区间算术等）；不声称证明 SGP4/HPOP 全算法。
5. **证明门不进共享 CI。** house rule 11 要求 CI 只调 craft-common-actions；Lean 构建作为发布前 owner-run 门（`cargo xtask lean`），结果写入发布检查表；CI 只做 `formal/` 清单与引用一致性轻量检查。
6. **许可与归属。** mathlib4/Lean Apache-2.0（allowlist 内）；只通过 lake 拉取 pinned commit，不复制源码；`formal/` 的原创证明随仓库以 Apache-2.0 发布。

## 后果

- **正确性/可审计性**：核心恒等式有机器检查的证明；报告、知识包、AI 可显示 `proved/unproved`。
- **成本**：M17 60–100 h（包、pinned 工具链、10–15 条证明、xtask、文档）；构建缓存 GB 级；mathlib4 升级需单独 PR。
- **范围边界**：数值精度仍需公开基准与 STK oracle；证明不等于数值实现正确。
- **维护**：pinned mathlib4，升级窗口固定；证明破坏优先修复，不阻塞功能发布（除非核心恒等式失败）。

## 替代方案

- **A. 把 Lean 运行时嵌入 Rust（FFI）**：否决。体积/构建/ABI/wasm/安全面都不可接受，且无稳定嵌入 API。
- **B. 自动抽取 Lean 到 Rust**：否决。对数值算法无成熟通道，生成代码不可审计，性能不可控。
- **C. 用 Lean 取代 Rust 数值层**：否决。证明库不是数值库，无法承担实时轨道计算。
- **D. mathlib4 作为 Cargo/构建依赖**：否决。它不是 Rust crate，工具链过重，违反“产品纯 Rust”。
- **E. 只保留自建 FormulaSpec，不用 mathlib4**：否决。用户明确要求采用 mathlib4；且形式化对核心恒等式有真实价值。

## 确认记录

2026-11-08 owner 确认：① mathlib4/Lean 4 只作形式化层，不嵌入产品运行时；② V0.1.0 只证明 10–15 条核心恒等式，不承诺 SGP4/HPOP 全算法；③ pinned mathlib4/Lean 由维护者按季度以单独 PR 升级。V0.1.0 范围据此冻结。

## 参考

- mathlib4（leanprover-community），Apache-2.0；Lean 4，Apache-2.0。
- [formal-methods.md](../formal-methods.md)、[mathlib.md](../mathlib.md)、[docs/adr/0005-mathlib-and-skills.md](0005-mathlib-and-skills.md)。
- Craft house rules：Rust only for native apps；CI stays shared。

## Revision history

| 日期 | 变更 | 摘要 |
|---|---|---|
| 2026-11-08 | major | 初版：双层数学、mathlib4 只作证明层、FormulaSpec 证明字段、发布门与替代方案 |
| 2026-11-08 | minor | owner 确认边界、证明范围与季度升级，V0.1.0 范围冻结 |