# CCSDS 本地规范库索引（CCSDS Standards Library Index）

> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** major · **Status:** read-only local snapshot; current official editions not exhaustively checked

本库包含 496 份 PDF，而非 496 份独立现行标准。2026-11-09 对全部文件、42,245 页和 SHA-256 完成只读盘点，并按封面修正归属。完整说明见[全库分析指南](ccsds-library-guide.md)，逐项用途见[245 文档号／255 系列目录](ccsds-document-catalog.md)，全部修订可在[逐文件 CSV](ccsds-corpus-files.csv)和[审计 JSON](ccsds-corpus-audit.json)中筛选。PDF 正文只在本地查阅，不提交、不进入发布包或 CI 缓存。

## 统计

| 指标 | 数值 | 口径 |
|---|---:|---|
| PDF | 496 | 与既有散列清单全部一致 |
| 文档号 | 245 | 从封面确认，文件名只作线索 |
| 编号＋颜色系列 | 255 | 同号不同色分别登记 |
| 三位数字系列 | 132 | 如 500、502，不是工作组数 |
| 字节／体积 | 550,388,221／524.9 MiB | 十进制约 550.4 MB |
| 页／有可提取文本的页 | 42,245／42,139 | 不等于逐页条款认证 |
| 明确历史声明 | 254 份 PDF | 其余 242 份不自动认定现行 |
| 独立勘误／内部草稿／译本 | 46／3／3 | 分类可重叠，不按独立新标准计数 |
| 解析错误／散列完全重复 | 0／0 | 两份扫描历史文件未做完整 OCR |

| 数字段 | 文档号数 | PDF 份数 |
|---|---:|---:|
| 100s | 36 | 94 |
| 200s | 15 | 43 |
| 300s | 28 | 56 |
| 400s | 10 | 40 |
| 500s | 30 | 59 |
| 600s | 29 | 43 |
| 700s | 38 | 60 |
| 800s | 22 | 26 |
| 900s | 37 | 75 |
| **合计** | **245** | **496** |

## 管理规则

1. **只读。** 不修改、改名、移动或删除原 PDF；不复制标准正文、表格、图和示例进代码、注释或文档。只记录书目信息、条款引用、自写语义摘要和合成测试。
2. **分开三类清单。** 本文/目录是研究地图，[ccsds-parity.md](ccsds-parity.md)是采纳与验收范围，代码和实际测试才是实现证据。索引不凭颜色、文件数量或 CI 通过认证符合性。
3. **固定身份。** 记录正式编号、颜色、issue、修订、所选选项和 SHA-256；保留原文件名。401.0 的复合建议书另固定所用建议条目；不能只拼文件名。
4. **独立处理角色。** 历史版、内部草稿、译本、独立勘误和已并入勘误的整本 PDF 分开；没有历史声明不等于现行。阅读入口不是官方最新版选择。
5. **本地快照。** 496 文件均已映射；245/255 不是官网全出版物数量。定期核对官方版本、撤回和适用范围；本轮官网全目录返回 429，未反复重试，全部现行性仍待核验。
6. **再分发边界。** 默认本机只读使用，不把标准原件放进 git、发布包或 CI 缓存；授权范围外的再分发须由 owner 审查。
7. **交换边界。** 科学交换直接采用适用 CCSDS 蓝皮书及官方 schema，NAIF 原始内核保留原格式；见[科学数据交换](scientific-data-exchange.md)。XFDU 是封装，不是 STKCraft 工程模型。
8. **变更闭环。** 新增/替换文件时复核来源、封面、适用性、修订和勘误，重算清单/统计并同步采纳矩阵；没有证据不写“最新”“已支持”或“完全符合”。
9. **时间与检索。** 标准时间码、所选时标和仓库[时间政策](leap-seconds.md)分开记录；标准库读取和 AI 边界遵循[用户资料库](standards-library.md)，不把政策当成标准已修订。

## 适用标准

下表保留既有 17 项批准的实现/参考规划，不因全库研究扩张交付承诺。原“最新修订”列改为本地选读基线；书名由前置页纠正，实际修订与勘误须按审计清单固定。V0.1.0 等列为历史目标标签，不能当成已经交付或已符合的证明；当前顺序以[全局规划](project-plan.md)为准。NDM 中 OCM 属于 502.0，不能遗漏。更广的拟议用途见[分析指南](ccsds-library-guide.md)。

| 文档号 | 本地选读基线 | 标题 | 日期 | STKCraft 模块 | 目标版本 | 一致性级别 |
|---|---|---|---|---|---|---|
| 301.0 | B-4 | TIME CODE FORMATS | November 2010 | time + formats::ccsds::timecode | V0.1.0 | C2/C3 |
| 500.0 | G-4 | NAVIGATION DATA— DEFINITIONS AND CONVENTIONS | November 2019 | docs/ccsds-parity | 参考（不排期） | C1 |
| 500.1 | G-2 | DELTA-DOR— TECHNICAL CHARACTERISTICS AND PERFORMANCE | November 2019 | docs/ccsds-parity | 参考（不排期） | C1 |
| 500.2 | G-3 | NAVIGATION DATA MESSAGES OVERVIEW | March 2023 | docs/ccsds-parity | 参考（不排期） | C1 |
| 502.0 | B-3 | ORBIT DATA MESSAGES | April 2023 | formats::ccsds::odm | V0.1.0 | C3 |
| 503.0 | B-2 | TRACKING DATA MESSAGE | June 2020 | formats::ccsds::tdm | V0.1.0 | C3 |
| 504.0 | B-2 | ATTITUDE DATA MESSAGES | January 2024 | formats::ccsds::adm | V0.1.0 | C3 |
| 505.0 | B-3 | XML SPECIFICATION FOR NAVIGATION DATA MESSAGES | May 2023 | formats::ccsds::ndm_xml | V0.1.0 | C2/C3 |
| 508.0 | B-1 | CONJUNCTION DATA MESSAGE | June 2013 | formats::ccsds::cdm | V0.1.0 | C2 |
| 508.1 | B-1 | RE-ENTRY DATA MESSAGE | November 2019 | formats::ccsds::rdm | V0.1.0 | C2 |
| 509.0 | B-1 | POINTING REQUEST MESSAGE | February 2018 | formats::ccsds::prm | V0.1.0 | C2 |
| 661.0 | B-1 | XML FORMATTED DATA UNIT (XFDU) STRUCTURE AND CONSTRUCTION RULES | September 2008 | 导出/归档封装参考（无代码） | V0.2.0 评估 | C1 |
| 401.0 | B（文件修订提示 32） | RADIO FREQUENCY AND MODULATION SYSTEMS— PART 1 EARTH STATIONS AND SPACECRAFT | October 2021 | RF/通信参考 | V0.4.0 | C1 |
| 414.1 | B-3 | PSEUDO-NOISE (PN) RANGING SYSTEMS | January 2022 | RF/通信参考 | V0.4.0 | C1 |
| 506.1 | B-1 | DELTA-DOR RAW DATA EXCHANGE FORMAT | June 2013 | OD 参考 | V0.5.0 | C1 |
| 431.1 | B-1 | VARIABLE CODED MODULATION PROTOCOL | February 2021 | RF/通信参考 | V0.4.0 | C1 |
| 320.0 | M-7 | CCSDS SPACECRAFT IDENTIFICATION FIELD CODE ASSIGNMENT CONTROL PROCEDURES | November 2017 | 场景元数据 | 参考（不排期） | C1 |

## 全量目录

旧 244 行的启发式标题表已由[245 文档号用途目录及 255 系列明细](ccsds-document-catalog.md)替代。每个系列有用途、边界和本地阅读入口；[CSV](ccsds-corpus-files.csv)保留全部 496 文件及 SHA、角色、页数和用途，[JSON](ccsds-corpus-audit.json)另列身份依据、提取覆盖和审计限制。两者不包含标准正文。旧表中的“现行／Historical”文档号二分也已撤回，改为逐文件记录正面历史证据。

## 缺口与补库流程

| 事项 | 本轮处理／未完成事项 |
|---|---|
| 141x10、356xb1 未映射 | 已由封面确认 141.10-O-1、356.0-B-1 |
| 912X1R1.99h 未映射 | 已归 912.1，标记未授权内部草稿 |
| 错误文件名编号 | 230x0 实为 230.1；431x0 两文件实为 431.1 |
| 标题不全 | 目录改用重新提取/核对的前置页书名；500.1 已明确 Delta-DOR 用途 |
| 扫描件 | 两份历史文件封面目视确认，正文未完整 OCR |
| 现行性与新文档 | 官网逐项比对尚未完成；不据此自动下载、替换或删历史版 |

补库步骤为：登记缺口和期望编号 → 确认官方来源及权限 → 获取并保留原名 → 核对封面/版本/勘误 → 计算 SHA → 更新全部元数据/统计/适用性 → 复核后提交派生记录。只采用已批准范围，不因资料已下载就宣布支持相应协议；PDF 仍不入 git。当前是 496/245/255 的定日快照，未来数字变化需解释原因，不能写成永远不变的校验常量。

## 校验和说明

[`ccsds-standards.sha256`](ccsds-standards.sha256)保留原顺序和内容：496 行，64 位小写十六进制散列、两个空格、相对文件名；LF 换行、末尾一个换行。496/496 文件与清单一致；没有未映射文件。JSON 还记录该清单文件自身的 SHA-256，以固定本次审计依据。

Linux/macOS 可在本地语料目录执行 `sha256sum -c ../ccsds-standards.sha256`；Windows 可对指定文件执行 `Get-FileHash -Algorithm SHA256` 后与清单比对。文件字节或名称变化都需更新记录。散列一致不证明官方来源或最新状态，正本仍以官方发布为准。

## Revision history
| 日期 | 变更 | 摘要 |
|---|---|---|
| 2026-11-09 | major | 重审 496 文件，修正 245 编号／255 系列，替换启发式标题和现行性推断，连接全库用途目录与审计元数据 |
| 2026-11-08 | major | 第五轮：管理规则补“时间口径”——301.0-B-4 时间码与 ADM/TDM 时间标签按 CGPM-2026 冻结表处理，2027-05-20 起不再插入闰秒、TAI−UTC=37 s；历史闰秒仍可解析、冻结后的 23:59:60 拒绝；补字段层核对（标准未修订）与 `leap-seconds.md` 具体节链接；NDM 全族 V0.1.0 结论不变 |
| 2026-11-08 | major | 第四轮：记录 CCSDS 没有工程/项目标准；适用标准表补 661.0（XFDU）参考行（V0.2.0 评估，C1，不实现读写）；版本口径补“NDM 是消息标准、XFDU 只是封装候选、不替代 `.stkcraft`”；NDM 全族 V0.1.0 结论不变 |
| 2026-11-08 | major | 第三轮：NDM 全族（301.0、502.0、503.0、504.0、505.0、508.0、508.1、509.0）目标版本统一为 V0.1.0，V0.2.0 起只做深化与验证；RF/OD 参考文档保持 V0.4.0/V0.5.0 参考；新增版本口径管理规则与用户资料库互链 |
| 2026-11-08 | major | 初版：496 份 PDF / 244 个文档号 / 524.9 MB 统计与 100–999 系列分布；只读、不入 git、季度核对、缺号登记等管理规则；16 份适用标准表；244 个文档号总表（脚本从本地库生成清单生成）；缺口与补库流程；496 行 SHA-256 校验和说明 |
