# 方位角与地面太阳高度角

2026-12-31 · P2fb · [English](en/access-angles.md)

在访问面板展开「角度范围」，为起点或终点勾选条件，输入度数后计算。将结果放到时间轴上，悬停轨道可查看端点和角度。点击窗口让三维视图跳到同一时刻。网页可回放已保存的轨道。公开接口和授权工程共用 Rust 求解器。

## 同时限定两个端点

以下是 `access.compute` 的示例参数。先创建名称匹配的地面站与卫星并绑定内核。示例中，地面站只看正北两侧各 30°，太阳中心需在当地水平面下至少 6°。卫星看向地面站时还要满足自身的方位角限制。全部条件同时满足才会出现窗口，空结果也可能有效。

```json
{
  "from": "Site",
  "to": "ISS (ZARYA)",
  "startMinutes": 0,
  "stopMinutes": 30,
  "constraints": [
    "los",
    {"type":"azimuth","endpoint":"from","minDeg":330,"maxDeg":30},
    {"type":"azimuth","endpoint":"to","maxDeg":180},
    {"type":"sunGroundElevation","endpoint":"from","maxDeg":-6,"sunSource":"de440s"}
  ]
}
```

- 每条条件都需指定 `endpoint` 为 `from` 或 `to`，以及至少一侧界限。界限包含端点。方位角默认范围为 0° 至 360°，下限大于上限时穿过 0°。0° 和 360° 表示同一方向。相同界限只选一个方向，无法定义方位角时判为不满足。
- 地面站、目标及其传感器从大地北向朝东计角。航天器及其传感器以惯性速度在垂直于地心半径的平面上的投影为零，绕指地轴按右手方向增加。先旋转惯性速度向量，再投影。直接使用地固系位置导数会改变零方向。参见 [STK 方位角定义](https://help.agi.com/stk/Content/stk/constraints-07.htm)。
- 地面太阳高度角默认范围为 −90° 至 90°，下限不能高于上限。它是地面端看到的太阳中心相对当地大地水平面的几何仰角，独立于卫星的高度遮罩。航天器端不能使用此条件。参见 [STK 太阳约束](https://help.agi.com/stk/Content/stk/constraints-02.htm)。本功能未实现飞行器局部轨道系中的太阳高度角。
- 默认要求经核验的 DE440s 和 naif0012.tls，缺失时返回错误。明确指定 `analyticPreview` 才使用低精度预览。同一次求解中的[光照条件](lighting-times.md)和太阳高度角共用一个来源。地球遮挡需按需添加 `los`。

## 保存与核验

时间轴使用成对的度数，示例对应 `filters.fromAzimuthDeg=[330,30]`、`filters.toAzimuthDeg=[0,180]`、`filters.lighting.fromGroundElevationDeg=[-90,-6]`、`filters.lighting.sunSource="de440s"` 和 `filters.los=true`。地面站在终点时改用 `filters.lighting.toGroundElevationDeg`。旧工程可继续读取。新字段需要兼容版本。共享方向换算的代码变更刷新了三条公式的输入摘要，旧回放记录若校验不符，应从原工程重新计算。

在 `stateContext.access` 核对有序的 `constraints`、`geometry.angles`、`geometry.lighting` 和事件序号。计数按每次探测的不同端点累计，同一端点重复条件不会重复计算。非重合端点的方位角计入 `azimuthTests`，其中轨道端另计入 `orbitalAzimuthTests`，地面太阳高度角计入 `sunGroundElevationTests`。零计数省略。访问和 AER 报告使用相同约束与 `expectedContextSha256` 防止过期回放。

求解使用同一 TAI 时刻的几何方向，未考虑光行时和折射。相邻样点间按方位角较短弧或太阳高度角区间检查两个边界，发现可能的穿越时细分。步内折返、快速旋转、切触及短于容差的事件仍可能遗漏。Lean 定理 `Stkcraft.angle_access` 只验证实数区间关系，未证明浮点实现、坐标变换或事件搜索完备性。尚未实测与 STK 的数值差异。
