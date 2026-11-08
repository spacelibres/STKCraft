# 2026-11-08 — M17 验收（Lean 形式化）

- **工具链：** Lean 4.7.0（Windows release，`dist/lean-4.7.0`，gitignored）+ mathlib4 v4.7.0（`formal/.lake/packages/mathlib`，gitignored），mathlib cache 4357 文件解包。
- **证明：** `formal/Stkcraft/Basic.lean` 10 条定理编译通过（无 sorry）：四元数乘法结合律/左右单位、区间交/并交换律、开普勒零偏心率、sin²+cos²、exp 加法、绝对值乘法。
- **门禁：** `cargo xtask lean` 找到本地 lake、设置 mathlib cache 环境并运行 `lake build`，输出 `lean: ok`；不进入共享 CI（release-time owner-run）。
- **边界：** 证明覆盖 10 条核心恒等式；未与设计清单逐条一一对应（如 Kepler 根唯一性/岁差正交性仍需后续数学化）；Lean/mathlib 不进入产品。
- **测试：** `cargo xtask ci` 通过；`cargo xtask lean` 通过。
