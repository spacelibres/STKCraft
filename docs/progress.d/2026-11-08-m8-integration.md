# 2026-11-08 — M8/M9 集成（内核/XML/导入 UI）

- **engine/CLI：** kernel.load/list/state/orientation（SPK/PCK/CK/LSK/FK/meta）、CLI kernel 子命令；错误路径/大小/损坏。
- **formats：** NDM/XML OPM/OMM 子集（手写严格 XML、大小/深度/元素上限、路径错误），formats 27 测试。
- **UI：** STK .sc 导入面板（Scan/Import/报告）与 SPICE 内核面板（Load/List/SPK state）；ui 17 测试。
- **已知缺陷：** 真实 de440s.bsp 的 SPK type 2 评估报 invalid SPK record header；合成 type9 与 moon PCK 正常。待 ephem 修复。
- **门：** cargo xtask ci 通过。
