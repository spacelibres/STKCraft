> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** major · **Target:** Ansys STK 13.1.0（2026 R1 基线）

# 文档语言与正式版本（Documentation）

项目文档有两套用途不同的文本：**中文工作文档**给项目所有者与中文评审使用；**英文正式文档**在提交正式版本时对外发布。两者语义一致，但不是逐字机器翻译；英文版必须人工审校后才算交付。

## 两套文档

| 套件 | 位置 | 读者 | 状态 |
|---|---|---|---|
| 中文工作文档 | 根 `docs/`（本仓库现有文档） | owner、中文评审、设计讨论 | 设计的当前事实源；随设计更新 |
| 英文正式文档 | `docs/en/` 镜像（同名文件） | 外部评审、正式提交、公开仓库读者 | 发布门；必须完整、人工审校、与中文版同步 |

- 两套文档的**文件名、章节顺序、表格结构**一致，便于逐节对照；`docs/en/README.md` 给出索引。
- 英文版的状态行与修订历史与中文版同步（`Last reviewed`/`Last updated`/`Change`/`Target`），但内容按英文读者重写，不逐字直译。
- 代码、命令 id、协议字段、crate 名、公式 id、文档号（如 `CCSDS 502.0-B-3`）在英文版中保持原样。
- 中文是工作语言；英文是**发布语言**。V0.1.0 的发布门（第 8 条）要求两套齐全。

## 翻译流程

1. **冻结**：设计评审定稿后，中文版进入 `docs/en/` 翻译；翻译期间中文版只做勘误，不做结构性改动。
2. **术语**：使用统一术语表（UTF/TAI/UTC、场景=Scenario、访问=Access、约束=Constraint、传播器=Propagator、核心系统=Core System……）；术语表在 `docs/localization-parity.md` 维护，英文版必须一致。
3. **人工审校**：至少一名非作者的审校者逐节核对语义、数字、链接与命令；机器翻译只能作为草稿。
4. **同步**：中文版更新时，英文版在同一 PR 或下一发布批次内同步；状态行与修订历史一起更新。
5. **CI 门禁**：`cargo xtask docs`（M9 起）检查：两套文件一一对应、无空文件、状态行格式、内部链接可解析、无未完成占位；缺页或死链直接失败。
6. **发布**：`release` 分支上的英文文档必须完整；发布说明附“docs: zh + en”。

## 范围与优先级

- V0.1.0 发布前必须英文化的文档：README、ROADMAP、AGENTS、SECURITY、NOTICE、ATTRIBUTION，以及 `docs/` 下全部设计文档（architecture、roadmap、target-app-parity、gaps、file-format、ccsds 两篇、mathlib、knowledge、ai、standards-library、suite、typography、versioning、documentation、releasing、localization、ui、parity、contributors、ADR 0001–0006）。
- 不翻译：代码注释（英文写作）、command id、协议字段、错误码、示例中的中文说明可保留并加英文括注。
- 英文版不是营销材料：保持 Craft 文档的诚实、量化、`measured/estimated/target` 标注。

## 与版本、CHANGELOG 的关系

- 文档版本随发布批次走；状态行记录本轮变更级别。
- Release notes 的 Docs 分组列出文档新增/更新；英文文档缺失不能发布。
- 中文工作文档的修订不单独生成 changelog 条目，除非影响发布交付。

## 待核实

- 英文审校人手与轮值安排。
- `cargo xtask docs` 的具体实现（M9 设计）。
- 是否在公开仓库同时保留两套（默认是：中文工作 + 英文正式）。

## Revision history

| 日期 | 变更 | 摘要 |
|---|---|---|
| 2026-11-08 | major | 初版：中文工作 / 英文正式两套、翻译流程、审校、CI 门禁与发布要求 |