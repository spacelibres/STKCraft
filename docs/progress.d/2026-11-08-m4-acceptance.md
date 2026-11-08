# 2026-11-08 — M4 验收（设施/目标/传感器）

- **Sensor：** SensorFov{Cone,Rectangular} + Boresight{Fixed,Tracking}；跟踪目标存在性/类型校验，目标改名同步、删除级联。
- **Facility/Target：** elevationMaskDeg、颜色、lat/lon/height 编辑；schemaVersion=5 并从 v1–v4 迁移（v4 旧 sensor 迁移为 cone+fixed）。
- **命令：** sensor.set/facility.set/target.set/object.info；旧 object.create.sensor 参数兼容；undo/redo。
- **UI/渲染：** 圆锥/四棱锥/2D 扇形、固定/跟踪视轴、属性编辑（pending 后执行，避免锁）。
- **测试：** cargo xtask ci 通过；scenario 28、engine 30、automation 18、CLI 13、render 8、UI 12、access 6 等（160+）。
- **边界：** 2D 矩形 FOV 只按半宽；elevationMask 尚未画遮挡圈；access 尚未接 engine/UI。
