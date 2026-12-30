# 地球卫星光照时段

2026-12-30 · P2ey · [English](en/lighting-times.md)

[STK Lighting Times](https://help.agi.com/stkdevkit/Subsystems/dataProviders/Content/htmlStyles/Satellite/Reports/Lighting_Times.htm) 是三类光照时段的接口参考。这里按时间排列区间，另按日照、半影、本影分组。暂未与 STK 做同条件实测。

## 查询和导出

使用已加载工程的只读 `report.preview`。以下示例假设工程有名为 Vanguard 的地球卫星，轨道和太阳星历覆盖历元起的 12 小时。

```json
{"kind":"lighting","target":"Vanguard","fromMinutes":0,"toMinutes":720,"stepSeconds":60,"toleranceSeconds":0.001,"format":"csv"}
```

- Rust 可调用 `Engine::mission_snapshot().lighting_times`。省略起止时间时采用工程分析期。起止值为相对场景历元的 TAI 分钟。最长七天。步长与容差默认继承工程访问设置。
- 默认 `sunSource` 为 `de440s`。宿主需绑定经 SHA-256 核验的 de440s.bsp 和活动的 naif0012.tls。固定值见 [来源定义](../crates/modules/src/propagation/lunisolar.rs)。缺文件、摘要不符、轨道或太阳位置不可用时返回错误。低精度估算须显式指定 `analyticPreview`。
- 读取 `intervals`，以 `sections.sunlight.indices` 等从零开始的下标获取各组区间。`durationNs` 为十进制字符串。每组给出合计。边界显示 UTC，时长按连续 TAI 计算。分析期截断的边界标记为 `clipped`，CSV 的对应半径列留空。
- 保留 `stateContext.lighting` 中的模型、输入摘要、步长、容差和结果摘要。需要文件时，在获准写入的本机对原参数补充 `path` 和 `expectedContextSha256`，调用 `report.generate`。摘要取自上次预览的 `stateContext.lighting.contextSha256`。若复算结果变化，拒绝覆盖。TXT 和 CSV 的来源行以 `#` 开头。

## 计算边界

按 Montenbruck 与 Gill《Satellite Orbits》第 3 章的视圆盘模型，与辐射压计算共享遮挡几何。参见 [STK 辐射压模型说明](https://help.agi.com/stkdevkit/Content/hpop/hpopSRP.htm)。卫星和太阳位置采用同时刻的地心 ICRF 轴。地球球半径采用 WGS84 赤道半径 6378.137 km，太阳名义半径按 IAU 2015 B3 取 695700 km。不含大气、地球扁率、月球遮挡和光行时。

从卫星看，设太阳和地球视半径分别为 a 和 b，中心夹角为 c，单位为弧度。地球在前时，c ≥ a + b 为日照，b ≥ a + c 为本影，其余为半影，含环食。地球在太阳之后时按日照处理。Lean 引理 `Stkcraft.earth_lighting` 仅证明实数角度不等式的关系。星历、浮点运算、事件搜索及物理精度仍需独立验证。

发现步长最多 60 秒。采样点状态不同时对 TAI 纳秒区间二分，日照直接跳至本影时继续寻找中间的半影，反向同理。无法分开相邻边界、超过一百万次求值或一万个区间时返回错误。边界范围和时长上下限以检测到的对应穿越为条件。两端状态相同仍可能漏掉短暂掠食。缩短步长可检查结果是否稳定，容差只约束已检出边界的区间宽度。
