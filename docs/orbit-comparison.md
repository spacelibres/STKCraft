# N7 · 轨道状态逐点对测

2026-12-30 · P2ex · [English](en/orbit-comparison.md)

本地验收工具比较同一个地球卫星在指定时刻的地心位置和速度。只接受能独立传播的 TLE 工程。外部参考不装入场景。公开向量回归、同源回放与经人工核验的外部对测必须分开记录。当前没有经核验的 STK 13.1 测量。

## 先固定计划

1. 在仓库外保存获准使用的工程快照和 JSON 规格。核实 TLE、模型及参数、地球常数、坐标约定、时间数据和分析区间。用正整数秒步长等分整个区间。先确定两项严格容差，另存依据。以下是 Vallado 00005 公开回归用的规格，容差只用于该测试。

```json
{
  "reference": "public",
  "objectId": 1,
  "oemObjectId": "1958-002B",
  "propagator": "sgp4",
  "frame": "TEME",
  "timeSystem": "UTC",
  "stepSeconds": 21600,
  "positionLimitKm": 0.0001,
  "velocityLimitKmS": 1e-7
}
```

2. 在查看参考结果前运行第一条命令。独立保存输出的计划 SHA-256 和构建版本。工程或计划的任一字节变化都需要重新审批。文件名占位符请换成实际路径。所有摘要均为原始字节的 64 位小写十六进制 SHA-256。

```text
cargo xtask parity plan PROJECT SPEC NEW_PLAN
cargo xtask parity measure PROJECT PLAN PLAN_SHA OEM OEM_SHA NEW_REPORT
cargo xtask parity verify PROJECT PLAN PLAN_SHA OEM OEM_SHA REPORT REPORT_SHA
```

3. 参考来源填 `public` 或实际使用的完整版本，例如 `stk-13.1.0`。版本由操作者声明。参阅 [Ansys STK ExportDataFile](https://help.agi.com/stkdevkit/SubSystems/connectCmds/Content/cmd_ExportDataFile.htm) 的 CCSDSv2 导出选项。留存来源、模型设置、时间和坐标约定及独立核验的 OEM 摘要。禁止修改原文件来适配检查，禁止提交 STK 生成文件。仅当时间、坐标及模型可比时才可解释结果。
4. 执行第二条命令，独立保存报告摘要。执行第三条命令重新计算并逐字节核对报告。使用同一构建与平台，浮点传播和显示值在不同平台可能不同。输出必须为新文件。出现写入失败时丢弃不完整文件。

## 接受条件

- 项目卫星 ID 和模型须匹配。支持 `sgp4`、`j2`、`j4`、`twobody`。OEM 中的名称须与工程相同，标识符须匹配 `oemObjectId`。中心为地球。仅接受 UTF-8 的 CCSDS OEM 2.0 单段 KVN 或 XML，采用项目的 CCSDS 502.0-B-3 读取器。禁止加速度和额外元数据。
- 坐标标识须完全匹配 `TEME`、`ICRF`、`GCRF` 或 `EME2000`。最后一项对应引擎的 J2000。不得自行重命名坐标轴。TEME 不接受插值声明。其他轴沿用现有 OEM 校验。全部直接比较原始节点，不补点。
- 输入时标为 UTC 或 TAI。按连续 TAI 秒采样，含首尾共 2 至 10,081 点。起止与可用区间必须覆盖相同边界。逐点匹配纳秒，任务接口无法精确往返的时刻会被拒绝。报告中的 `taiNs` 是自 2000-01-01T00:00:00Z 起的 TAI 纳秒数。工程和 OEM 各限 8 MiB，规格和计划各限 8 KiB，报告限 16 MiB。

## 证明和临时文件

运行 `cargo xtask lean` 时，每次验证单独创建编译目录，成功或报错返回时清理。显式导出的证据文件保留。强制终止进程可能留下临时目录。已存在的目录不会被复用或自动删除。不要在编译目录内存放其他数据。

## 读取报告

每行的向量为任务值减参考值，单位分别为 km 和 km/s。将每个有限 binary64 操作数表示为整数乘以 2⁻¹⁰⁷⁴，再进行整数相减与平方求和。两项距离都须严格小于对应正限值。等于限值即失败。最差节点按精确平方和选取，同值取最早者，序号从零开始。显示的差和范数有舍入。Lean 审核 `Stkcraft.module_orbit_residual`，证明共用正比例因子时的判据等价性。范围不涵盖十进制转换、传播器实现或参考来源。

有效输入即使超限也会写出报告，测量和回放均返回非零状态。查看 `failedSamples`、`worstPositionNode`、`worstVelocityNode` 和逐点标志。摘要核对只能绑定文件。始终保留 `referenceAuthenticated=false` 与 `productParity=unverified`。不得外推到区间内部、整类轨道或产品完成率。

`cargo test -p xtask parity::` 使用 Vallado 等人 AIAA 2006-6753 Rev 3 附录 D/E 的 00005 算例在 0 与 360 分钟的 TEME 向量。七天逐小时的 SGP4 和 J2 样本由同一服务生成，仅验证覆盖和缺点拒绝。
