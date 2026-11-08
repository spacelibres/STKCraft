# 2026-11-08 — M11 验收 / M12–M14 阶段

- **M11：** standards crate PDF/文本/XML/JSON 只读索引、SHA-256/元数据/检索/PDF 无文本层 skip；engine standards.mount/status/search/get；CLI standards；16 tests。
- **M12：** ai crate 真实 DeepSeek HTTP provider（ureq/Bearer/超时/离线）、consent、RAG citations；engine ai.status/ask 目前接本地 mock，默认关闭；12 tests。
- **M13：** mathlib gate + docs 生成、xtask mathlib --check 纳入 ci；18 planned；25 tests。
- **M14：** knowledge crate 12 对象 skills/命令目录/检索骨架；9 tests；待接真实 CommandSpec/技能 UI。
- **门：** cargo xtask ci 通过。
