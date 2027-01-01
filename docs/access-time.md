# 双端时间约束

2026-12-31 · P2fc · [English](en/access-time.md)

在访问面板展开**时间约束**。选择起点或终点，添加包含时段、排除时段或持续时间。计算后加入浮动时间轴。悬停查看条件，点击片段同步三维视图。网页端可回放已保存轨道。工程保存 `filters.temporal`，重开后按当前修订重新求解。

## 复现 60 毫秒停机

运行 `scenario.sample` 后将以下参数交给 `access.compute`。这个例子只检验时间筛选，未启用地球遮挡。实际任务应添加所需的视线、仰角等几何条件。

```json
{
  "from": "ISS (ZARYA)",
  "to": "GPS BIIR-5",
  "startMinutes": 0,
  "stopMinutes": 2,
  "stepSeconds": 120,
  "toleranceSeconds": 1,
  "searchMode": "fixed",
  "constraints": [
    {"type":"intervals","endpoint":"from","action":"include","windowsMinutes":[[1,1.5],[0.1,0.6],[0.5,1]]},
    {"type":"intervals","endpoint":"to","action":"exclude","windowsMinutes":[[0.2,0.201],[0.8,1]]},
    {"type":"duration","endpoint":"from","minSeconds":6,"maxSeconds":30}
  ]
}
```

起点合并后允许 [0.1, 1.5) 分钟。终点两段停机把它切成三段，估计时长依次为 6、35.94 和 30 秒。上限排除中间一段。去掉最后一条条件，即可看到 120 秒步长内的 60 毫秒间隙。

## 时间与边界

- 两端共用场景历元。分钟偏移可为负，转换到 TAI 纳秒后必须严格递增。每一对时刻左闭右开。每个列表先合并相交或相接的时段，`exclude` 在分析域内取补集。所有列表取交，同一时刻的变化一起处理。单次求解最多 8 条时间条件，每个列表 1 至 128 对。
- 每段独立按估计持续时间筛选。上下限单位为秒，包含边界，至少提供一个非负值。缺省的限值直接省略。对临界任务还应检查事件的 `duration.minNs` 和 `maxNs`。
- `stateContext.access.temporal` 记录模型、初始状态和域内有效切换次数。已知切换保留原始条件序号，`cause=timeInterval`，TAI 括区宽度和半径均为零。分析起止裁剪优先，半径为空。几何交叉仍有数值括区。`timing.crossings` 包含时间切换。
- 固定与自适应搜索均在分界处求值。相同 TAI 刻度复用已有采样，额外探测计入 `search.refinements`。停机期间仍须满足整个分析域的传播和数据覆盖要求。已知时段不能保证检测到所有短暂几何事件。
- 生成访问或 AER 报告时传入相同范围、条件、步长和对应的 `expectedContextSha256`。重放会复核完整括区和持续时间。Rust 调用方需处理 `AccessConstraint::Temporal`，复用 `TrackFilters` 时显式克隆。旧工程默认无时间筛选。

## 验证范围

对照 [Ansys STK 时间约束](https://help.agi.com/stk/Content/stk/constraints-03.htm) 的时段和持续时间语义。当前不支持光行时导致的两端时钟差、每日重复或外部时段文件。Lean 定理 `Stkcraft.access_temporal` 检查整数区间的交、差和时长界等价性。浮点到纳秒转换、搜索实现与整体算法尚未完成形式证明，STK 数值对测仍待开展。
