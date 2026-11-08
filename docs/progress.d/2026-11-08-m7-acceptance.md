# 2026-11-08 — M7 验收（报告与图表）

- **report crate：** Orbit（11 采样位置/速度）、Access（窗口/时长）、Object（清单）；TXT（tab 清理）/CSV（RFC 转义）；SVG（轴/刻度/折线/窗口块）与 PNG（无字体线条）图表；行数/尺寸上限与错误。
- **engine/CLI：** report.generate（kind/target/时间/format/path）、report.chart（svg/png/path/尺寸）；access 报告可传 windows 或先 compute；CLI report 子命令；路径逃逸/尺寸越界错误。
- **UI：** Report 面板（kind/target/format、Generate 预览、Save、Chart SVG/PNG、状态栏）。
- **测试：** cargo xtask ci（M6/M7 阶段）通过；report 7、engine 39、CLI 18、UI 15 等。
- **边界：** 预览纯文本、图表不内联；PNG 无文字；access 报告内部重算窗口。
