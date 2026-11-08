# 2026-11-08 — M8 SPICE 补全 + M9 STK 导入

- **SPICE：** DAF/SPK 2/3/9/13、文本 PCK/LSK/FK/meta-kernel、二进制 PCK type2、CK type2/3；本地 de440s.bsp 与 moon_pa_de440_200625.bpc ignored smoke 通过；CK 真实文件/SCLK 未验证。
- **M9：** formats::stk_sc 扫描 .sc 目录（主文件/对象文件/未知项/保真 A–D、只读、上限、路径逃逸）；engine scenario.import.sc 报告/导入；合成 fixture 测试通过。
- **测试：** formats 22、engine 43、ephem 14+2 ignored；cargo xtask ci 通过。
- **未做：** XML NDM、完整 CK/SCLK、SPICE 与 engine/UI 的加载/查询命令、M9 UI 导入菜单。
