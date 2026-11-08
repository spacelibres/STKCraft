# 2026-11-08 — M1 验收（场景/时间/对象模型）

- **时间：** TT（TAI+32.184 s）、GPS（epoch 1980-01-06，TAI−GPS=19 s）、TDB 最小周期项；
  ISO 8601/UTCG/JD/MJD 格式；LeapSecondPolicy{id,version}；修复 FROZEN_AFTER_UNIX 为 2027-05-20（1_810_771_200）并断言。
- **对象：** Satellite/Facility/Target/Sensor、对象树与父子 Sensor、全名唯一/上限/范围校验；
  DisplaySettings（km/mi/nm、ISO/UTCG/JD/MJD）；.stkcraft schema v2 + v1 自动迁移、policy 记录。
- **引擎：** object.create.facility/target/sensor、object.rename/remove（级联 Sensor）、units.set、time.format、edit.undo/redo（快照栈 50）、scenario.save/load v2；M0 命令兼容。
- **UI：** 按类型分组对象树、属性面板、Facility/Target/Sensor 地面标记/视场、单位/时间格式下拉、undo/redo、保存/加载；UI 动作统一经 engine 命令。
- **测试：** cargo xtask ci 通过（约 80 个测试）；新增 app 级 M1 验收（对象/单位/时间格式/undo/redo/v2 往返）、控制通道 5 个 M1 测试、CLI 2 个 M1 测试。
- **已知边界：** Sensor 仅 halfAngle+az/el（FOV 几何 M4）；TDB 为毫秒级最小模型；v1 只读迁移、保存一律 v2；GUI 真实窗口截图仍受无显示会话限制（离屏 PNG 已覆盖）。
