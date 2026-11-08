# 2026-11-08 — M2 验收（天体/帧链/星历）

- **帧：** Frame{ICRF,J2000,GCRF,ECEF/ITRF/Fixed,TOD,MOD,TEME,NED,ENU}；IAU 2006 截断岁差 + 4 项 IAU 2000A 章动；GMST/GAST；EOP{ut1MinusUtcS,xp,yp,source,version} 与 IERS 容错解析；TEME↔ICRF、ICRF↔ITRF、站心 NED/ENU。
- **星历：** Sun/Moon（Meeus 低精度）、水星…海王星（J2000 平根数 + Kepler，减地球位置），以地球为原点 ICRF km；越界/非法时间报错。
- **场景/引擎：** CentralBody{Earth,Sun,Moon}、displayFrame、EOP；object.state(name,frame,minutes)；schema v3 + v1/v2 迁移；命令 body.set/frame.set/eop.set/object.state；场景信息带摘要。
- **UI：** 中心天体/显示帧选择器、日月方向标记、按帧投影、EOP 摘要。
- **测试：** cargo xtask ci 通过（100+ 测试：frames 14、ephem 5、scenario 16、engine 19、automation 13、CLI 11、render 6、ui 9 等）。
- **边界：** J2000 未建模 frame bias；岁差章动 arcsec 目标、未与 IERS/JPL/STK 实测；星历低精度、无光行差/光行时/摄动；EOP 单点不插值；render 预览用零 EOP；太阳/月亮居中视图未做。
