# 2026-11-08 — 客户端 v4：ArtCraft 视觉与天文视图

- **ArtCraft 规范：** theme.rs 采用 cadcraft Tokens（chrome #3b4453、panel #3c4452、accent #3d8bfd 等）、ArtCraft spacing、DARK/LIGHT/System；UI 字体优先系统 UI/CJK，CRAFT_FONTS_DIR 时嵌入 Inter Regular/Bold + Noto Sans CJK SC（build.rs 读 manifest，不提交字体）；About 显示字体来源。
- **天文视图：** render 按 CentralBody Earth/Moon/Sun 分派；真实相对位置（不再 normalized×2.8R 假位置）；地球视图 Sun/Moon 屏外边缘箭头+真实距离；月球视图地球 361061 km；太阳视图 1.35 AU、地球轨道、行星真实距离；真实半径球体；Camera 指数缩放 ×1.4、clamp。
- **UI 接线：** `--body earth|moon|sun`（Sun 显示为“太阳·太阳系”）、中心体选择覆盖、缩放按钮/滚轮指数、选中不再自动放大。
- **验证：** `cargo xtask ci` 通过（无 CRAFT_FONTS_DIR 构建）；render 20 tests、ui 29 tests；截图 dist/v8-earth.png、v8-sun.png、v8-moon.png、v8-zh.png。
- **边界：** ephem 为低精度解析星历（非 SPK）；太阳/月球球体在取景下可能亚像素；标签引线/密集标签仍待优化。
