# 2026-11-08 — M5 验收（访问）

- **求解：** 确定性采样 + 二分细化、窗口合并/裁剪、样本上限；elevation/range/LOS/cone/rect/tracking；SensorFov/Boresight/elevationMask 集成。
- **场景/引擎：** AccessSettings(step/tolerance)、schema v6 + v1–v5 迁移、access.settings/access.compute；结果窗口 start/end。
- **UI：** 访问面板（from/to、约束、Compute）、窗口列表、访问连线（仅窗口内）。
- **测试：** cargo xtask ci 通过；scenario 31、engine 35、access 9、automation 21、CLI 14、render 9、UI 13 等（170+）。
- **边界：** 单层采样+二分；LOS 椭球近似、无大气/地形；Sensor 安装滚转未建模；访问结果不写场景文件。
