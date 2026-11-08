# 2026-11-08 — M9 验收（STK 工程格式 / .stkcraft）

- **M9：** formats::stk_sc 只读扫描 .sc 目录（主文件/对象文件/未知项/保真 A–D/路径逃逸/上限）；engine scenario.import.sc 报告与导入；UI 导入面板（Scan/Import/报告）。
- **.stkcraft：** v1–v6 迁移、原子写、schema 校验、敌对输入上限（M1–M5 累计）。
- **测试：** formats 27、engine 47、ui 17 等；cargo xtask ci 通过；合成 fixture 导入。
- **M8 状态：** NDM KVN（OPM/OMM/OEM/ADM/TDM/CDM/RDM/PRM）、XML OPM/OMM、SPK 2/3/9/13、二进制 PCK type2、CK type2/3、LSK/FK/meta、engine kernel.*；真实 de440s SPK 修复；CK 真实 SCLK、XML 全族仍待补。
- **边界：** .sc 格式无公开 schema，导入为 best-effort、保真分级、不写回。
