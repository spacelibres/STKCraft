# 地球卫星光照时段

2026-12-30 · P2fa · [English](en/lighting-times.md)

[STK Lighting Times](https://help.agi.com/stkdevkit/Subsystems/dataProviders/Content/htmlStyles/Satellite/Reports/Lighting_Times.htm) 是三类光照时段的接口参考。这里按时间排列区间，另按日照、半影、本影分组。暂未与 STK 做同条件实测。

## 用光照筛选访问窗口

需要地面站处于黑夜、卫星受日照且两者间视线无遮挡时，在桌面可见性面板选择起点本影、终点日照并勾选视线。横线表示这一端不限光照。固定轨道并保存时间轴视图后，网页和桌面均可重新计算。悬停轨道查看端点、条件和太阳来源。独立光照图层只跟随播放时刻，不会改写访问条件。

以下 `access.compute` 参数假设工程中已有地面站 Site 和卫星 Satellite。

```json
{
  "from": "Site",
  "to": "Satellite",
  "constraints": [
    "los",
    {"type": "lighting", "endpoint": "from", "condition": "umbra"},
    {"type": "lighting", "endpoint": "to", "condition": "directSun"}
  ]
}
```

六种选择参照 [STK 光照约束枚举](https://help.agi.com/stkdevkit/Content/DocX/STKObjects~Enumerations~AgECnstrLighting_EN.html)。单一状态用 `directSun`、`penumbra`、`umbra`。接受两种状态之一时用 `penumbraOrDirectSun`、`penumbraOrUmbra`、`umbraOrDirectSun`。列表中各项必须同时成立。传感器取安装点。保存的轨道用 `filters.lighting` 对象表示，至少指定 `from` 或 `to` 之一，并共用一个 `sunSource`。默认 `de440s`，仅显式选择 `analyticPreview` 时使用低精度解析太阳。旧客户端可能拒绝含新字段的工程。

地面点使用当地大地法线与几何水平面，太阳中心仰角 h 和视半径 a 均用弧度。h ≥ a 时为日照，h ≤ −a 时为本影，其他为半影。这里忽略地形、折射与高度导致的地平线下沉。站点对目标的最低仰角仍是独立条件。卫星模型见下文。两端使用同一 TAI 时刻，太阳方向由 ICRF 按场景地球定向转换至 ECEF。`Stkcraft.lighting_access` 只证明实数判定关系。

按 `stateContext.access.geometry.lighting` 核对模型和内核。每次探测仅对每个受约束端点分类一次，次数记为 `lightingTests`。固定或自适应搜索遇到日照和本影直接切换时会继续细分。访问搜索沿用自己的步长，不能保证发现采样点之间完整发生的短事件。查看窗口的约束序号和交越范围，缩短步长复核。

## 在三维场景中回放

选中地球卫星，在桌面时间轴或网页三维工具栏点击太阳图标。默认要求已核验的 DE440s 与 naif0012.tls。只有主动点击警告图标才会使用标有 ≈ 的低精度解析预览。网页无需预先保存访问轨道。关闭光照轨保留当前时刻，原有访问与链路分析结果保持不变。

三条轨道共享同一根时间游标。悬停查看区间详情，点击时跳到起点上界与终点下界的中间。当前高亮使用估计边界，含起点、不含终点。极短的半影保留最小可见宽度，测量时请查报告的 TAI 时长和边界范围。地球纹理明暗仅供定位，卫星光照以报告为准。

工程、地球定向或内核发生变化后，请重新计算。两个客户端都用 `LightingPlayback::checked` 校验对象、历元、时段、来源、区间与摘要。摘要只检查数据一致性，工程授权由会话负责。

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
