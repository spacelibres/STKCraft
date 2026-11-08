# 2026-11-08 — M3 验收（轨道传播）

- **传播器：** SGP4（近地，Vallado 向量）、完整 SDP4（dscom/dsinit/dspace/dpper，04632/06251 公开向量）、TwoBody/J2/J4 解析、HPOP。
- **HPOP：** EGM96 截断 8x8 归一化 C/S + J3、degree 2/4/8、分段指数大气阻力、球面光压/地影、日月三体（低精度星历）、RK4 与 RKF45 自适应；Cd/Cr/面积/质量可配置。
- **场景/引擎：** Satellite.propagator + hpop 配置、schema v4 + v1–v3 迁移、propagator.set、object.subpoint、object.state 带速度；UI 传播器选择与星下点。
- **测试：** cargo xtask ci 通过；astro 33、scenario 26、engine 23、automation 15、CLI 12、render 7、UI 10 等；RKF45 与 RK4 对照、阻力/光压/8x8 收敛、subpoint 范围。
- **边界：** EGM96 为 8x8 截断、未与外部重力场/STK/JPL 实测；SDP4 仅 2 条深空向量；阻力/光压为工程简化；HPOP 初值为 TLE 两体状态而非精密定轨。
