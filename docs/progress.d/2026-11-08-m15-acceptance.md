# 2026-11-08 — M15 验收（英文文档）

- **docs/en：** 37 篇英文文档（README/ROADMAP/AGENTS/SECURITY、architecture、roadmap、target、gaps、ui/hardware/localization、ccsds 两篇、mathlib、knowledge、standards、ai、protocol/cli/mcp、suite、releasing、formal、typography、versioning、documentation、contributors、progress.d、7 篇 ADR）。
- **门禁：** `cargo xtask docs` 检查 37 个中文文档均有英文对应，已纳入 `cargo xtask ci`；`docs/en/README.md` 索引与断链修复完成。
- **边界：** 人工审校签收未做（机器翻译+人工审校流程已在 docs/documentation 定义）；英文文档保留英文标识符/命令/字段。
- **测试：** `cargo xtask ci` 通过（docs: ok 37）。
