# CCSDS 本地规范库索引（CCSDS Standards Library Index）

> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** major · **Target:** Ansys STK 13.1.0（2026 R1 基线）

本文是 `docs/ccsds_standards/` 本地规范库的索引、统计与管理规则。规范库**只读、不入 git**；入库的是本文、[`ccsds-standards.sha256`](ccsds-standards.sha256)（496 行校验和）与采纳矩阵 [`ccsds-parity.md`](ccsds-parity.md)。本文统计由本地库目录与校验和清单（生成日期 2026-11-08）经只读脚本计算，244 个文档号总表同源生成，不手工抄录；PDF 标题是首页启发式提取结果，不是 CCSDS 官方书目，个别不完整或混排的标题按原样保留。这些标准在代码中的落点见 [`architecture.md`](architecture.md)，与 STK 文件格式的对照见 [`file-format-parity.md`](file-format-parity.md)，用户自有资料库见 [`standards-library.md`](standards-library.md)。NDM 族在 V0.1.0 全族交付，V0.2.0 起只做深化与验证。统计数字是对本地目录、数据源与校验和清单的实测计数（2026-11-08），不是估计；与产品实现有关的状态仍是 **target / estimated**。

## 统计

| 指标 | 数值 | 口径 |
|---|---|---|
| PDF 文件 | **496 份** | `docs/ccsds_standards/` 内 `.pdf` 文件数，与 SHA-256 清单的 496 行一致 |
| 文档号 | **244 个** | 三位系列号加子号，如 `502.0`、`922.27` |
| 文档系列 | 131 个 | 100–999 范围内的三位系列号 |
| 总体积 | **524.9 MB** | 550,388,221 字节，按 1 MiB = 1,048,576 字节计（十进制为 550.4 MB） |
| 已映射 PDF | 493 份 | 244 个文档号的修订份数之和；另 3 份未映射，见[缺口](#缺口与补库流程) |
| 现行 / Historical | 194 / 50 | `historical` 为真的文档号数；历史文档保留在库内供引用 |
| 颜色代码分布 | B 101、G 75、M 42、O 15、Y 11 | 文档号数；字母是 CCSDS 文档颜色代码 |

**100–999 系列分布**（按三位系列号的首位分段的文档号数；PDF 份数只统计已映射文件）：

| 系列段 | 文档号数 | PDF 份数（已映射） |
|---|---:|---:|
| 100s | 35 | 93 |
| 200s | 16 | 43 |
| 300s | 27 | 55 |
| 400s | 10 | 40 |
| 500s | 30 | 59 |
| 600s | 29 | 43 |
| 700s | 38 | 60 |
| 800s | 22 | 26 |
| 900s | 37 | 74 |
| **合计** | **244** | **493** |

另有 3 份 PDF（`141x10.pdf`、`356xb1.pdf`、`912X1R1.99h.pdf`）在数据源中未映射到文档号，未计入上表的段分布；连同它们，目录内 PDF 合计 496 份。文档号最集中的三位系列是 350（11 个）、131（8 个）、130/720/910（各 6 个）。

## 管理规则

1. **只读。** 任何流程不得修改、重命名、移动或删除库内 PDF；引用时只读打开。标准正文、表格、图和示例不得整段复制进代码、注释、测试或文档，只允许引用文档号、标题、条款号与自写摘要；测试样本的写法见 [ccsds-parity.md](ccsds-parity.md)。
2. **不入 git。** `docs/ccsds_standards/`、本地临时目录与内核目录已在 `.gitignore` 中排除；PDF、扫描件与压缩包不进入仓库、发布包或 CI 缓存。
3. **索引与校验和入库。** 入库三件套是本文（索引与统计）、[`ccsds-standards.sha256`](ccsds-standards.sha256)（496 行 SHA-256）与 [`ccsds-parity.md`](ccsds-parity.md)（采纳矩阵）。库变化时三者同步更新，缺一不算完成。
4. **季度核对官网。** 从 M0 起每季度对照 CCSDS 官网公开出版物目录，核对目标文档号的最新修订、发布日期与废止状态；发现新修订、新文档或本地缺号，按[缺口与补库流程](#缺口与补库流程)登记。官网目录是正本，本地库只是快照。
5. **缺号登记。** 任何无法确认归属、标题缺失、修订落后或官方新增的条目，先登记再补库；不得在总表里推测文档号或补写标题。未映射文件保持采集原名，映射关系由数据源维护。
6. **再分发保守。** CCSDS 文档的再分发条件不在仓库内声明；默认只在本机与 CI 只读使用，不随发布包分发。若未来需要分发，须由 owner 复核版权与许可并在 `NOTICE` 说明。
7. **引用边界。** 代码与文档只引用公开文档号；不使用 STK 帮助原文或标准示例原文；STK 的文件格式帮助只作黑盒语义参考，见 [file-format-parity.md](file-format-parity.md)。
8. **版本口径。** NDM 族在 V0.1.0 全族交付；索引、校验和与总表不随版本变化，但“目标版本”列必须与 [ccsds-parity.md](ccsds-parity.md) 一致，禁止把 V0.1.0 范围内的 NDM 标准标成后续版本，也禁止用“以后版本再做”替代首发合规。**CCSDS 没有工程/项目标准**：NDM 是消息标准，XFDU（661.0）只是数据单元封装候选；不得把 661.0 或任何 NDM 文档当作工程模型，不得据此替换 `.stkcraft`，也不得宣称存在“CCSDS 项目格式”。
9. **时间口径。** CCSDS 时间码与 ADM/TDM 时间标签按版本化闰秒表处理：CGPM 2026 决定自 **2027-05-20（UTC）** 起不再插入闰秒，**TAI−UTC 冻结在 37 s**；历史 27 次正闰秒与 2016-12-31 23:59:60 仍可解析，冻结后的 23:59:60 拒绝；**不写定制闰秒算法**，时间模块按表自动处理。细则见 [leap-seconds.md](leap-seconds.md#结论摘要)。

## 适用标准

下表是 17 份与 STKCraft 直接相关的标准，取自同一份本地库生成清单的适用性映射；最新修订、标题与日期来自同一数据源的 244 个文档号（标题为首页启发式提取，保留原样）。目标版本写“参考（不排期）”表示只作设计参考、不产生实现；一致性级别 C0–C4 的定义见 [ccsds-parity.md](ccsds-parity.md#一致性级别-c0c4)。NDM 实现类 8 份（301.0、502.0、503.0、504.0、505.0、508.0、508.1、509.0）的读写动作全部在 V0.1.0 交付，V0.2.0 起只做深化与验证；RF/OD 参考文档保持 V0.4.0/V0.5.0 的参考状态，不进入交付承诺；661.0（XFDU）只作 V0.2.0 导出/归档封装候选，不是工程/项目标准。

| 文档号 | 最新修订 | 标题 | 日期 | STKCraft 模块 | 目标版本 | 一致性级别 |
|---|---|---|---|---|---|---|
| 301.0 | B-4 | TIME CODE FORMATS | November 2010 | time + formats::ccsds::timecode | V0.1.0 | C2/C3 |
| 500.0 | G-4 | NAVIGATION DATA— DEFINITIONS AND CONVENTIONS | November 2019 | docs/ccsds-parity | 参考（不排期） | C1 |
| 500.1 | G-2 | TECHNICAL CHARACTERISTICS AND PERFORMANCE | November 2019 | docs/ccsds-parity | 参考（不排期） | C1 |
| 500.2 | G-3 | MESSAGES OVERVIEW | March 2023 | docs/ccsds-parity | 参考（不排期） | C1 |
| 502.0 | B-3 | ORBIT DATA MESSAGES | April 2023 | formats::ccsds::odm | V0.1.0 | C3 |
| 503.0 | B-2 | TRACKING DATA MESSAGE | June 2020 | formats::ccsds::tdm | V0.1.0 | C3 |
| 504.0 | B-2 | ATTITUDE DATA MESSAGES | January 2024 | formats::ccsds::adm | V0.1.0 | C3 |
| 505.0 | B-3 | FOR NAVIGATION DATA MESSAGES | May 2023 | formats::ccsds::ndm_xml | V0.1.0 | C2/C3 |
| 508.0 | B-1 | CONJUNCTION DATA MESSAGE | June 2013 | formats::ccsds::cdm | V0.1.0 | C2 |
| 508.1 | B-1 | RE-ENTRY DATA MESSAGE | November 2019 | formats::ccsds::rdm | V0.1.0 | C2 |
| 509.0 | B-1 | POINTING REQUEST MESSAGE | February 2018 | formats::ccsds::prm | V0.1.0 | C2 |
| 661.0 | B-1 | UNIT (XFDU) STRUCTURE AND CONSTRUCTION RULES | September 2008 | 导出/归档封装参考（无代码） | V0.2.0 评估 | C1 |
| 401.0 | B-32 | MODULATION SYSTEMS— EARTH STATIONS AND SPACECRAFT | October 2021 | RF/通信参考 | V0.4.0 | C1 |
| 414.1 | B-3 | PSEUDO-NOISE (PN) RANGING SYSTEMS | January 2022 | RF/通信参考 | V0.4.0 | C1 |
| 506.1 | B-1 | DELTA-DOR RAW DATA EXCHANGE | June 2013 | OD 参考 | V0.5.0 | C1 |
| 431.0 | B-1 | MODULATION PROTOCOL | February 2021 | RF/通信参考 | V0.4.0 | C1 |
| 320.0 | M-7 | CODE ASSIGNMENT CONTROL PROCEDURES | November 2017 | 场景元数据 | 参考（不排期） | C1 |

- 完整文档号 = 文档号 + “-” + 最新修订，例如 `502.0-B-3`、`320.0-M-7`。
- 500.0、500.1、500.2 是 NDM 族的 Green Books，320.0 是 SANA 代码分配程序；四者在 244 个文档号中均为参考，不产生代码模块。
- 401.0、414.1、431.0（RF/通信）与 506.1（OD / Delta-DOR）分别在 V0.4.0、V0.5.0 只作语义参考；C1 不实现文件读写。
- 661.0（XFDU）是**数据单元封装标准**，不是工程/项目标准；只作 V0.2.0 导出/归档封装候选（C1），不实现读写，也不替代 `.stkcraft`。完整标题为 XML Formatted Data Unit (XFDU)；表中标题保留首页提取片段。
- 301.0-B-4 时间码的闰秒处理按 CGPM-2026 冻结表：2027-05-20 起不再插入闰秒、TAI−UTC=37 s；历史闰秒（含 2016-12-31 23:59:60）仍可解析，冻结后的 23:59:60 拒绝；ADM/TDM 时间标签与 NAIF LSK 同表，见 [leap-seconds.md](leap-seconds.md#对-ccsds-时间码与-ndm-时间标签的影响)。字段层核对：301.0-B-4 的 ASCII A/B（3.5.1）允许闰秒秒值，Annex A 的二进制 CCS 表写 0–60 或 58（正/负闰秒）；**标准本身未修订**，冻结后拒绝 `23:59:60` 是运行时政策，不是字段范围改变。
- 301.0、502.0 等 NDM 实现标准不再有“V0.2.0 才做”的缺口；V0.2.0 的 CCSDS 工作是可选字段、跨版本、oracle 与 C4 条款矩阵的深化与验证，见 [ccsds-parity.md](ccsds-parity.md#版本对应)。

## 244 个文档号总表

下表由只读脚本读取本地库生成清单后生成（2026-11-08），按文档号数值升序排列，共 244 行；脚本不随仓库提交。`最新修订` 只写颜色字母与修订号（如 `B-3`）；`修订份数` 是该文档号在库内的 PDF 份数，含历史修订。`Historical` = 是 表示 CCSDS 将该文档号标为历史（已废止或被取代，保留供参考）。表内修订份数合计 493；加上 3 份未映射 PDF 才是目录总数 496，差异见[缺口](#缺口与补库流程)。

| 文档号 | 最新修订 | 标题 | 日期 | Historical | 修订份数 |
|---|---|---|---|---|---:|
| 100.0 | G-1 | TELEMETRY SUMMARY OF CONCEPT AND RATIONALE | December 1987 | 是 | 1 |
| 101.0 | B-6 | DATA SYSTEM STANDARDS TELEMETRY CHANNEL CODING | October 2002 | 是 | 5 |
| 102.0 | B-5 | TELEMETRY | November 2000 | 是 | 3 |
| 103.0 | B-2 | PACKET TELEMETRY SERVICE SPECIFICATION | June 2001 | 是 | 2 |
| 120.0 | G-4 | LOSSLESS DATA COMPRESSION | November 2021 | — | 4 |
| 120.1 | G-3 | IMAGE DATA COMPRESSION | November 2021 | — | 3 |
| 120.2 | G-2 | HYPERSPECTRAL IMAGE COMPRESSION | December 2022 | — | 2 |
| 120.3 | G-1 | HYPERSPECTRAL IMAGE COMPRESSION | March 2019 | — | 1 |
| 121.0 | B-3 | LOSSLESS DATA COMPRESSION | August 2020 | — | 5 |
| 122.0 | B-2 | IMAGE DATA COMPRESSION | September 2017 | — | 5 |
| 122.1 | B-1 | HYPERSPECTRAL IMAGE COMPRESSION | September 2017 | — | 1 |
| 123.0 | B-2 | Distribution Control Number: TC 19-18 | February 2019 | — | 5 |
| 124.0 | B-1 | OF FIXED-LENGTH HOUSEKEEPING DATA | February 2023 | — | 1 |
| 130.0 | G-4 | COMMUNICATIONS PROTOCOLS | April 2023 | — | 4 |
| 130.1 | G-3 | AND CHANNEL CODING— SUMMARY OF CONCEPT AND RATIONALE | June 2020 | — | 3 |
| 130.11 | G-2 | OF DEFINITION AND PERFORMANCE | May 2023 | — | 2 |
| 130.12 | G-2 | IMPLEMENTATION, AND PERFORMANCE | June 2023 | — | 2 |
| 130.2 | G-3 | OF CONCEPT AND RATIONALE | September 2015 | — | 3 |
| 130.3 | G-1 | SPACE PACKET PROTOCOLS | April 2023 | — | 1 |
| 131.0 | B-4 | TM SYNCHRONIZATION AND CHANNEL CODING | April 2022 | 是 | 4 |
| 131.1 | O-2 | NEAR-EARTH AND DEEP SPACE APPLICATIONS | September 2007 | 是 | 2 |
| 131.2 | B-1 | SCHEME FOR HIGH RATE TELEMETRY APPLICATIONS | March 2012 | 是 | 3 |
| 131.21 | O-1 | CONVOLUTIONAL CODES— EXTENSION (SCCC-X) | May 2021 | — | 2 |
| 131.3 | B-2 | PROTOCOLS OVER ETSI DVB-S2 STANDARD | April 2022 | — | 2 |
| 131.31 | O-1 | PROTOCOLS OVER ETSI DVB-S2X STANDARD | September 2021 | — | 2 |
| 131.4 | M-1 | TM CHANNEL CODING PROFILES | July 2011 | 是 | 1 |
| 131.5 | O-1 | EARTH AND DEEP-SPACE COMMUNICATIONS | November 2014 | — | 2 |
| 132.0 | B-3 | TM SPACE DATA LINK PROTOCOL | October 2021 | — | 4 |
| 133.0 | B-2 | SPACE PACKET PROTOCOL | June 2020 | — | 4 |
| 133.1 | B-3 | （标题未提取，待人工补录） | May 2020 | — | 4 |
| 135.0 | B-4 | SPACE LINK IDENTIFIERS | October 2009 | 是 | 5 |
| 140.1 | G-2 | AND ATMOSPHERIC CHARACTERIZATION DATA | March 2024 | — | 2 |
| 141.1 | M-1 | FORECASTING FOR OPTICAL LINK OPERATIONS | January 2022 | — | 1 |
| 141.11 | O-1 | COMMUNICATION— 1064 NM | December 2018 | — | 1 |
| 142.10 | O-1 | PRODUCT CODE FOR OPTICAL COMMUNICATION | October 2023 | — | 1 |
| 200.0 | G-6 | TELECOMMAND SUMMARY OF CONCEPT AND RATIONALE | January 1987 | — | 1 |
| 201.0 | B-3 | DATA SYSTEM STANDARDS TELECOMMAND CHANNEL SERVICE | June 2000 | 是 | 2 |
| 202.0 | B-3 | DATA SYSTEM STANDARDS TELECOMMAND DATA ROUTING SERVICE | June 2001 | 是 | 2 |
| 202.1 | B-2 | TELECOMMAND PART 2.1 COMMAND OPERATION PROCEDURES | June 2001 | 是 | 2 |
| 203.0 | B-2 | TELECOMMAND DATA MANAGEMENT SERVICE ARCHITECTURAL SPECIFICATION | June 2001 | 是 | 2 |
| 210.0 | G-2 | ARCHITECTURE, AND SCENARIOS | December 2013 | — | 2 |
| 211.0 | B-6 | LINK PROTOCOL— DATA LINK LAYER | July 2020 | — | 6 |
| 211.1 | B-4 | LINK PROTOCOL— PHYSICAL LAYER | December 2013 | — | 4 |
| 211.2 | B-3 | PROTOCOL—CODING AND SYNCHRONIZATION SUBLAYER | October 2019 | — | 3 |
| 230.0 | G-1 | SUMMARY OF CONCEPT AND RATIONALE | June 2006 | 是 | 1 |
| 230.1 | G-3 | SUMMARY OF CONCEPT AND RATIONALE | October 2021 | — | 2 |
| 230.2 | G-1 | NEXT GENERATION | July 2014 | — | 1 |
| 231.0 | B-3 | TC SYNCHRONIZATION AND CHANNEL CODING | September 2017 | 是 | 5 |
| 231.1 | O-1 | SYNCHRONIZATION AND CHANNEL CODING | April 2015 | 是 | 1 |
| 232.0 | B-4 | TC SPACE DATA LINK PROTOCOL | October 2021 | — | 6 |
| 232.1 | B-2 | OPERATION PROCEDURE-1 | September 2010 | — | 3 |
| 301.0 | B-4 | TIME CODE FORMATS | November 2010 | — | 3 |
| 311.0 | M-2 | ARCHITECTURE FOR SPACE DATA SYSTEMS | December 2024 | — | 2 |
| 312.0 | G-1 | SPACE INFORMATION MANAGEMENT | March 2013 | — | 1 |
| 313.0 | Y-3 | AUTHORITY (SANA)—ROLE, RESPONSIBILITIES, POLICIES, AND PROCEDURES | October 2020 | — | 3 |
| 313.1 | Y-2 | MANAGEMENT POLICY | October 2020 | — | 2 |
| 313.2 | Y-2 | PROCEDURES FOR SANA REGISTRY SPECIFICATION | October 2020 | — | 2 |
| 315.1 | Y-1 | NAMESPACE | October 2020 | — | 1 |
| 320.0 | M-7 | CODE ASSIGNMENT CONTROL PROCEDURES | November 2017 | — | 10 |
| 350.0 | G-3 | THE APPLICATION OF SECURITY TO | March 2019 | — | 3 |
| 350.1 | G-3 | AGAINST SPACE MISSIONS | February 2022 | — | 3 |
| 350.11 | G-1 | PROCEDURES—SUMMARY OF CONCEPT AND RATIONALE | July 2024 | — | 1 |
| 350.2 | G-1 | （标题未提取，待人工补录） | March 2008 | 是 | 1 |
| 350.3 | G-1 | （标题未提取，待人工补录） | March 2008 | 是 | 1 |
| 350.4 | G-2 | SECURE SYSTEM INTERCONNECTION | April 2019 | — | 2 |
| 350.5 | G-2 | SUMMARY OF CONCEPT AND RATIONALE | January 2024 | — | 2 |
| 350.6 | G-1 | KEY MANAGEMENT CONCEPT | November 2011 | — | 1 |
| 350.7 | G-2 | FOR MISSION PLANNERS | April 2019 | — | 2 |
| 350.8 | M-3 | INFORMATION SECURITY GLOSSARY OF TERMS | February 2024 | — | 3 |
| 350.9 | G-2 | CRYPTOGRAPHIC ALGORITHMS | July 2023 | — | 2 |
| 351.0 | M-1 | ARCHITECTURE FOR SPACE DATA SYSTEMS | November 2012 | — | 1 |
| 352.0 | B-2 | CRYPTOGRAPHIC ALGORITHMS | August 2019 | — | 2 |
| 354.0 | M-1 | SYMMETRIC KEY MANAGEMENT | December 2023 | — | 1 |
| 355.0 | B-2 | SPACE DATA LINK SECURITY PROTOCOL | July 2022 | — | 2 |
| 355.1 | B-1 | SPACE DATA LINK SECURITY PROTOCOL— EXTENDED PROCEDURES | February 2020 | — | 1 |
| 357.0 | B-1 | AUTHENTICATION CREDENTIALS | July 2019 | — | 1 |
| 357.1 | O-1 | CERTIFICATION AUTHORITY | December 2024 | — | 1 |
| 371.0 | G-1 | SUPPORT LAYER ARCHITECTURE | November 2020 | — | 1 |
| 401.0 | B-32 | MODULATION SYSTEMS— EARTH STATIONS AND SPACECRAFT | October 2021 | — | 25 |
| 411.0 | G-3 | RADIO FREQUENCY AND MODULATION SYSTEMS EARTH STATIONS | May 1997 | 是 | 1 |
| 412.0 | G-1 | MODULATION SYSTEMS SPACECRAFT-EARTH STATION COMPATIBILITY TEST PROCEDURES | May 1992 | 是 | 1 |
| 413.0 | G-3 | SUMMARY OF DEFINITION, IMPLEMENTATION, AND PERFORMANCE | February 2018 | — | 3 |
| 413.1 | G-2 | GMSK TELEMETRY AND PN RANGING | November 2021 | — | 1 |
| 414.0 | G-2 | PSEUDO-NOISE (PN) RANGING SYSTEMS | February 2014 | — | 2 |
| 414.1 | B-3 | PSEUDO-NOISE (PN) RANGING SYSTEMS | January 2022 | — | 3 |
| 415.0 | G-1 | CDMA LINK VIA DATA RELAY SATELLITE | April 2013 | — | 1 |
| 415.1 | B-1 | CDMA LINK VIA DATA RELAY SATELLITE | September 2011 | — | 1 |
| 431.0 | B-1 | MODULATION PROTOCOL | February 2021 | — | 2 |
| 500.0 | G-4 | NAVIGATION DATA— DEFINITIONS AND CONVENTIONS | November 2019 | — | 4 |
| 500.1 | G-2 | TECHNICAL CHARACTERISTICS AND PERFORMANCE | November 2019 | — | 2 |
| 500.2 | G-3 | MESSAGES OVERVIEW | March 2023 | — | 3 |
| 501.0 | B-1 | DATA SYSTEM STANDARDS RADIO METRIC ORBIT DATA | January 1987 | 是 | 1 |
| 502.0 | B-3 | ORBIT DATA MESSAGES | April 2023 | — | 4 |
| 502.1 | Y-1 | ORBIT DATA MESSAGES V2.0 TEST PLAN/REPORT | May 2010 | — | 1 |
| 503.0 | B-2 | TRACKING DATA MESSAGE | June 2020 | — | 4 |
| 504.0 | B-2 | ATTITUDE DATA MESSAGES | January 2024 | — | 3 |
| 505.0 | B-3 | FOR NAVIGATION DATA MESSAGES | May 2023 | — | 3 |
| 506.0 | M-2 | (DELTA-DOR) OPERATIONS | February 2018 | — | 2 |
| 506.1 | B-1 | DELTA-DOR RAW DATA EXCHANGE | June 2013 | — | 1 |
| 506.3 | M-1 | CATALOG UPDATE PROCEDURE | February 2018 | — | 1 |
| 508.0 | B-1 | CONJUNCTION DATA MESSAGE | June 2013 | — | 4 |
| 508.1 | B-1 | RE-ENTRY DATA MESSAGE | November 2019 | — | 2 |
| 509.0 | B-1 | POINTING REQUEST MESSAGE | February 2018 | — | 3 |
| 520.0 | G-3 | MISSION OPERATIONS SERVICES CONCEPT | December 2010 | — | 3 |
| 520.1 | M-1 | MISSION OPERATIONS REFERENCE MODEL | July 2010 | — | 1 |
| 521.0 | B-3 | MESSAGE ABSTRACTION LAYER | March 2024 | — | 3 |
| 521.1 | B-1 | MISSION OPERATIONS COMMON OBJECT | February 2014 | — | 1 |
| 522.0 | B-1 | MISSION OPERATIONS— COMMON SERVICES | May 2020 | — | 1 |
| 522.1 | B-1 | MONITOR & CONTROL SERVICES | October 2017 | — | 1 |
| 523.1 | M-1 | ABSTRACTION LAYER— JAVA API | April 2013 | — | 1 |
| 523.2 | M-1 | MESSAGE ABSTRACTION LAYER—C++ API | December 2018 | — | 1 |
| 524.1 | B-1 | TRANSPORT BINDING AND BINARY ENCODING | August 2015 | — | 1 |
| 524.2 | B-1 | TRANSPORT AND SPLIT BINARY ENCODING | November 2017 | — | 1 |
| 524.3 | B-1 | TRANSPORT AND XML ENCODING | June 2018 | — | 1 |
| 524.4 | B-1 | LAYER BINDING TO ZMTP TRANSPORT | October 2019 | — | 1 |
| 529.0 | G-1 | MISSION PLANNING AND SCHEDULING | June 2018 | — | 1 |
| 540.0 | G-1 | TELEROBOTIC OPERATIONS | November 2016 | — | 1 |
| 551.1 | O-2 | ОРАНЖЕВАЯ КНИГА АВГУСТ 2020 г. ЭКСПЕРИМЕНТАЛЬНАЯ СПЕЦИФИКАЦИЯ CCSDS. ФОРМИРОВАНИЕ ОБОБЩЕННЫХ ДАННЫХ |  | — | 3 |
| 610.0 | G-5 | （标题未提取，待人工补录） | February 1987 | — | 1 |
| 611.0 | Y-1 | METHODOLOGY FOR DEVELOPMENT OF RECOMMENDATIONS | June 1998 | 是 | 1 |
| 620.0 | B-2 | May 1992 | May 1992 | — | 1 |
| 621.0 | G-1 | REPORT CONCERNING SPACE DATA SYSTEM STANDARDS May 1992 | May 1992 | — | 1 |
| 622.0 | B-1 | DATA UNITS — REFERENCING ENVIRONMENT | May 1997 | — | 1 |
| 630.0 | B-1 | DATA UNITS — CONTROL AUTHORITY PROCEDURES | June 1993 | — | 1 |
| 631.0 | G-2 | REPORT CONCERNING SPACE DATA SYSTEM STANDARDS November 1994 | November 1994 | — | 1 |
| 632.0 | B-1 | November 1994 | November 1994 | — | 1 |
| 641.0 | B-2 | LANGUAGE SPECIFICATION (CCSD0006 and CCSD0008) | June 2000 | — | 3 |
| 642.1 | G-1 | LANGUAGE USAGE IN INFORMATION INTERCHANGE TUTORIAL | October 1989 | — | 1 |
| 643.0 | B-1 | November 1992 | November 1992 | — | 1 |
| 644.0 | B-3 | SPECIFICATION (CCSD0010) | June 2010 | — | 3 |
| 645.0 | G-1 | THE DATA DESCRIPTION LANGUAGE EAST— A TUTORIAL | May 1997 | — | 1 |
| 646.0 | G-1 | THE DATA DESCRIPTION LANGUAGE EAST— LIST OF CONVENTIONS | May 1997 | — | 1 |
| 647.1 | B-1 | SPECIFICATION LANGUAGE (DEDSL)— ABSTRACT SYNTAX (CCSD0011) | June 2001 | — | 1 |
| 647.2 | B-1 | (CCSD0012) 647.2-B-1 June 2001 | June 2001 | — | 1 |
| 647.3 | B-1 | SPECIFICATION LANGUAGE (DEDSL)— XML/DTD SYNTAX (CCSD0013) | January 2002 | — | 1 |
| 647.4 | O-1 | LANGUAGE (DEDSL)— XML/XSD SYNTAX | May 2018 | — | 1 |
| 650.0 | M-3 | AN OPEN ARCHIVAL INFORMATION SYSTEM | December 2024 | — | 5 |
| 651.0 | M-1 | Producer-Archive Interface Methodology Abstract Standard | May 2004 | — | 1 |
| 651.1 | B-1 | INTERFACE SPECIFICATION (PAIS) | February 2014 | — | 1 |
| 651.2 | G-1 | SPECIFICATION (PAIS)— A TUTORIAL | September 2016 | — | 1 |
| 652.0 | M-2 | TRUSTWORTHY DIGITAL REPOSITORIES | December 2024 | — | 2 |
| 652.1 | M-3 | CANDIDATE TRUSTWORTHY DIGITAL REPOSITORIES | December 2024 | — | 3 |
| 653.0 | M-1 | INFORMATION PREPARATION TO ENABLE LONG-TERM USE | December 2024 | — | 1 |
| 660.0 | B-2 | XML TELEMETRIC AND COMMAND EXCHANGE— VERSION 1.2 | February 2020 | — | 3 |
| 660.1 | G-2 | (XTCE)—ELEMENT DESCRIPTION | August 2021 | — | 2 |
| 660.2 | G-2 | AND COMMAND EXCHANGE (XTCE) | February 2021 | — | 1 |
| 661.0 | B-1 | UNIT (XFDU) STRUCTURE AND CONSTRUCTION RULES | September 2008 | — | 1 |
| 700.0 | G-3 | NETWORKS AND DATA LINKS: SUMMARY OF CONCEPT, RATIONALE, AND PERFORMANCE | November 1992 | — | 1 |
| 700.1 | G-1 | OVERVIEW OF THE UNIFIED SPACE DATA LINK PROTOCOL | June 2020 | — | 1 |
| 701.0 | B-3 | ADVANCED ORBITING SYSTEMS, NETWORKS AND DATA LINKS: ARCHITECTURAL SPECIFICATION | June 2001 | 是 | 2 |
| 702.1 | B-1 | IP OVER CCSDS SPACE LINKS | September 2012 | — | 3 |
| 704.0 | B-1 | NETWORKS AND DATA LINKS: AUDIO, VIDEO, AND STILL-IMAGE COMMUNICATIONS SERVICES | May 1994 | 是 | 1 |
| 705.1 | B-1 | ADVANCED ORBITING SYSTEMS, NETWORKS AND DATA LINKS: ABSTRACT DATA TYPE LIBRARY | May 1994 | 是 | 1 |
| 705.2 | B-1 | NETWORKS AND DATA LINKS: FORMAL SPECIFICATION OF THE PATH SERVICE AND PROTOCOL | May 1994 | 是 | 1 |
| 705.3 | B-1 | NETWORKS AND DATA LINKS: FORMAL SPECIFICATION OF THE VCLC SERVICE AND PROTOCOL | May 1994 | 是 | 1 |
| 705.4 | B-1 | NETWORKS AND DATA LINKS: FORMAL SPECIFICATION OF THE VCA SERVICE AND PROTOCOL | May 1994 | 是 | 1 |
| 706.1 | G-2 | MOTION IMAGERY AND APPLICATIONS | May 2015 | 是 | 2 |
| 706.2 | G-2 | COMMUNICATIONS | December 2018 | — | 2 |
| 713.0 | B-1 | PROTOCOL SPECIFICATION (SCPS)— NETWORK PROTOCOL (SCPS-NP) | May 1999 | 是 | 1 |
| 713.5 | B-1 | PROTOCOL SPECIFICATION (SCPS)— SECURITY PROTOCOL (SCPS-SP) | May 1999 | 是 | 2 |
| 714.0 | B-2 | TRANSPORT PROTOCOL (SCPS-TP) | October 2006 | — | 3 |
| 717.0 | B-1 | PROTOCOL SPECIFICATION (SCPS)— FILE PROTOCOL (SCPS-FP) | May 1999 | 是 | 1 |
| 720.1 | G-4 | PART 1: INTRODUCTION AND OVERVIEW | May 2021 | — | 3 |
| 720.2 | G-4 | PART 2: IMPLEMENTERS GUIDE | May 2021 | — | 3 |
| 720.3 | G-1 | INTEROPERABILITY TESTING FINAL REPORT | September 2007 | — | 1 |
| 720.4 | Y-1 | NOTEBOOK OF COMMON INTER-AGENCY TESTS FOR CORE PROCEDURES | September 2007 | — | 1 |
| 720.5 | Y-1 | NOTEBOOK OF COMMON INTER-AGENCY TESTS FOR EXTENDED PROCEDURES | September 2007 | — | 1 |
| 720.6 | Y-1 | NOTEBOOK OF COMMON INTER- AGENCY TESTS FOR STORE AND FORWARD OVERLAY (SFO) | September 2007 | — | 1 |
| 727.0 | B-5 | PROTOCOL (CFDP) Recommended Standard | July 2020 | — | 5 |
| 730.0 | G-1 | DATA SYSTEM STANDARDS Next Generation Space Internet (NGSI) | April 2003 | 是 | 1 |
| 730.1 | G-1 | INTERNETWORK (SSI) ARCHITECTURE | July 2014 | — | 1 |
| 730.2 | G-1 | STREAMING SERVICES OVER BUNDLE PROTOCOL | September 2018 | — | 1 |
| 732.0 | B-3 | AOS SPACE DATA LINK PROTOCOL | September 2015 | 是 | 4 |
| 732.1 | B-3 | SPACE DATA LINK PROTOCOL | June 2024 | — | 2 |
| 732.5 | O-1 | Internet (NGSI)—End-to-End Resource Provisioning for Orbiting Missions | April 2003 | 是 | 1 |
| 733.0 | O-1 | Internet (NGSI)— Supporting Spacecraft IP Mobility | April 2003 | 是 | 1 |
| 733.5 | O-1 | Internet (NGSI)—End-to-End Security for Space Mission Communications | April 2003 | 是 | 1 |
| 734.0 | G-1 | REQUIREMENTS FOR DTN IN SPACE | August 2010 | — | 1 |
| 734.2 | B-1 | PROTOCOL SPECIFICATION | September 2015 | — | 1 |
| 734.3 | B-1 | SCHEDULE-AWARE BUNDLE ROUTING | July 2019 | — | 1 |
| 735.0 | G-1 | ASYNCHRONOUS MESSAGE SERVICE | December 2012 | — | 1 |
| 735.1 | B-1 | ASYNCHRONOUS MESSAGE SERVICE | September 2011 | — | 1 |
| 740.0 | G-1 | PROTOCOL PROFILES— PURPOSE AND RATIONALE | July 2008 | 是 | 1 |
| 766.1 | B-3 | DIGITAL MOTION IMAGERY | April 2021 | — | 3 |
| 766.2 | B-1 | VOICE AND AUDIO COMMUNICATIONS | November 2017 | — | 1 |
| 850.0 | G-2 | ONBOARD INTERFACE SERVICES | December 2013 | — | 2 |
| 851.0 | M-1 | SUBNETWORK PACKET SERVICE | December 2009 | — | 1 |
| 852.0 | M-1 | SUBNETWORK MEMORY ACCESS SERVICE | December 2009 | — | 1 |
| 853.0 | M-1 | SUBNETWORK SYNCHRONISATION SERVICE | December 2009 | — | 1 |
| 854.0 | M-1 | SUBNETWORK DEVICE DISCOVERY SERVICE | December 2009 | — | 1 |
| 855.0 | M-1 | SUBNETWORK TEST SERVICE | December 2009 | — | 1 |
| 870.0 | G-1 | FOR ONBOARD DEVICES AND COMPONENTS | March 2024 | — | 1 |
| 870.10 | Y-1 | MO SERVICES AND SOIS ELECTRONIC DATASHEETS | December 2021 | — | 1 |
| 871.0 | M-1 | DEVICE ACCESS SERVICE | March 2013 | 是 | 1 |
| 871.1 | M-1 | DEVICE DATA POOLING SERVICE | November 2012 | 是 | 1 |
| 871.2 | M-1 | DEVICE VIRTUALIZATION SERVICE | March 2014 | 是 | 1 |
| 871.3 | M-1 | DEVICE ENUMERATION SERVICE | October 2014 | 是 | 1 |
| 872.0 | M-1 | INTERFACE SERVICES— TIME ACCESS SERVICE | January 2011 | 是 | 1 |
| 873.0 | M-1 | FILE AND PACKET STORE SERVICES | September 2012 | 是 | 1 |
| 875.0 | M-1 | MESSAGE TRANSFER SERVICE | November 2012 | 是 | 1 |
| 876.0 | B-1 | XML SPECIFICATION FOR ELECTRONIC DATA SHEETS | April 2019 | — | 1 |
| 876.1 | M-1 | DICTIONARY OF TERMS FOR ELECTRONIC DATA SHEETS | March 2024 | — | 1 |
| 880.0 | G-3 | OVERVIEW FOR SPACE MISSION OPERATIONS | May 2017 | — | 3 |
| 881.0 | M-1 | RFID-BASED INVENTORY MANAGEMENT SYSTEMS | May 2012 | — | 1 |
| 881.1 | B-1 | RFID TAG ENCODING SPECIFICATION | October 2017 | — | 1 |
| 882.0 | M-1 | COMMUNICATIONS FOR SPACECRAFT MONITORING AND CONTROL | May 2013 | — | 1 |
| 883.0 | B-2 | PROXIMITY NETWORK COMMUNICATIONS | May 2024 | — | 2 |
| 901.0 | G-1 | ARCHITECTURE DESCRIPTION DOCUMENT | November 2013 | — | 1 |
| 901.1 | M-1 | ARCHITECTURE REQUIREMENTS DOCUMENT | May 2015 | — | 1 |
| 901.3 | M-1 | FUNCTIONAL RESOURCE MODEL | February 2024 | — | 1 |
| 901.31 | Y-1 | FUNCTIONAL RESOURCE REGISTRY AT SANA | May 2024 | — | 1 |
| 902.0 | G-1 | SUPPORT—SERVICE MANAGEMENT—CONCEPT | September 2014 | — | 1 |
| 902.1 | B-1 | SIMPLE SCHEDULE FORMAT SPECIFICATION | May 2018 | — | 2 |
| 902.13 | M-1 | ABSTRACT EVENT DEFINITION | February 2021 | — | 2 |
| 902.2 | B-1 | COMMUNICATIONS PLANNING INFORMATION FORMAT | March 2022 | — | 1 |
| 910.0 | G-2 | SPACE LINK EXTENSION SERVICES— EXECUTIVE SUMMARY | March 2006 | 是 | 2 |
| 910.11 | B-1 | SERVICE MANAGEMENT— SERVICE SPECIFICATION | August 2009 | 是 | 1 |
| 910.14 | G-1 | SERVICE MANAGEMENT— OPERATIONS CONCEPT | May 2011 | 是 | 1 |
| 910.2 | G-1 | REPORT CONCERNING SPACE DATA SYSTEMS STANDARDS November 1994 | November 1994 | — | 1 |
| 910.3 | G-3 | SPACE LINK EXTENSION SERVICES Informational Report | March 2006 | — | 2 |
| 910.4 | B-2 | PART 1: SPACE LINK EXTENSION SERVICES Recommended Standard | October 2005 | 是 | 2 |
| 911.1 | B-5 | RETURN ALL FRAMES SERVICE SPECIFICATION | July 2023 | — | 6 |
| 911.2 | B-4 | RETURN CHANNEL FRAMES SERVICE SPECIFICATION | July 2023 | — | 5 |
| 911.5 | B-4 | CONTROL FIELDS SERVICE SPECIFICATION | July 2023 | — | 4 |
| 912.1 | B-5 | FORWARD CLTU SERVICE SPECIFICATION | July 2023 | — | 6 |
| 912.11 | O-1 | ENHANCED FORWARD CLTU SERVICE SPECIFICATION | July 2012 | — | 1 |
| 912.3 | B-3 | FORWARD SPACE PACKET SERVICE SPECIFICATION | August 2016 | 是 | 3 |
| 913.1 | B-2 | PROTOCOL FOR TRANSFER SERVICES | September 2015 | — | 2 |
| 914.0 | M-2 | INTERFACE FOR TRANSFER SERVICES—CORE SPECIFICATION | September 2015 | — | 3 |
| 914.1 | G-1 | SUMMARY OF CONCEPT AND RATIONALE Informational Report | January 2006 | — | 1 |
| 914.2 | G-2 | FOR TRANSFER SERVICES— APPLICATION PROGRAMMER’S GUIDE | October 2008 | — | 2 |
| 915.1 | M-2 | INTERFACE FOR RETURN ALL FRAMES SERVICE | September 2015 | — | 2 |
| 915.2 | M-2 | INTERFACE FOR RETURN CHANNEL FRAMES SERVICE | September 2015 | — | 2 |
| 915.5 | M-2 | OPERATIONAL CONTROL FIELDS SERVICE | September 2015 | — | 2 |
| 916.1 | M-2 | INTERFACE FOR THE FORWARD CLTU SERVICE | September 2015 | — | 2 |
| 916.3 | M-2 | INTERFACE FOR THE FORWARD SPACE PACKET SERVICE | September 2015 | — | 2 |
| 920.0 | G-1 | SPECIFICATION FRAMEWORK CONCEPT | May 2023 | — | 1 |
| 921.1 | B-2 | SPECIFICATION FRAMEWORK | February 2021 | — | 2 |
| 921.2 | M-1 | CROSS SUPPORT TRANSFER SERVICES | March 2019 | — | 2 |
| 922.1 | B-2 | MONITORED DATA SERVICE | September 2022 | — | 2 |
| 922.2 | B-2 | TRANSFER SERVICE— TRACKING DATA SERVICE | February 2023 | — | 2 |
| 922.27 | O-1 | RETURN CFDP PDU SERVICE | May 2023 | — | 1 |
| 922.3 | B-1 | FORWARD FRAME SERVICE | April 2021 | — | 1 |
| 927.1 | B-1 | GENERIC FILE TRANSFER | November 2021 | — | 1 |

表注：

- 颜色字母：B=Blue、G=Green、M=Magenta、O=Orange、Y=Yellow，是 CCSDS 文档的颜色代码；本表不据此推断内容等级。
- 133.1、350.2、350.3、610.0 四个文档号的标题在首页提取为空，表中写“（标题未提取，待人工补录）”，不补写。
- 部分标题是首页片段而非完整题名（例如 123.0、124.0、130.1、500.0、500.1、505.0），按原样保留，下一轮人工核对；标题列不是官方书目，引用时以 PDF 封面为准。
- 数据源不提供单份 PDF 的体积，总表不列单份大小；总体积见[统计](#统计)。

## 缺口与补库流程

### 当前登记

| 编号 | 类型 | 对象 | 现状 | 处理 |
|---|---|---|---|---|
| G-1 | 未映射 PDF | `141x10.pdf` | 文件名无法可靠判定文档号，未计入总表 | 人工打开首页核对文档号与修订，补入数据源与总表后重算 SHA-256 |
| G-2 | 未映射 PDF | `356xb1.pdf` | 未确认归属，未计入总表 | 同上；确认前不改名 |
| G-3 | 未映射 PDF | `912X1R1.99h.pdf` | 未确认归属（大小写混合名），未计入总表 | 同上；确认前不改名 |
| G-4 | 标题缺失 | 133.1、350.2、350.3、610.0 | 首页标题启发式提取为空 | 人工补录，并在数据源标注“人工补录” |
| G-5 | 标题不完整或混排 | 123.0、124.0、130.1、141.11、211.0、211.1、211.2、313.0、350.11、355.1、401.0、500.0、500.1、505.0 等 | 首页片段被当作标题（如 123.0 显示的是分发控制号） | 保留原样；下一轮逐条核对官方目录 |
| G-6 | 官方新修订或新文档 | 每季度核对发现 | 本地库可能落后于官网 | 按下方流程补库；旧修订保留并标历史 |
| G-7 | 历史补库记录 | `502.0-B-3`（April 2023，221 页） | 2026-11-08 补下，已进入总表与 SHA-256 | 已关闭 |

### 补库流程

1. **发现。** 来源只有三类：季度核对 CCSDS 官网、用户提供的官方 PDF、代码审查中确认缺失的文档号。不从第三方镜像补库，不使用 STK 安装目录中的任何文件。
2. **登记。** 先在本节登记缺口编号、对象、期望文档号与修订；未知的不填。登记后才可以开始获取。
3. **获取。** 从 CCSDS 官网公开出版物页下载对应文档号的最新修订；记录来源 URL、下载日期、页数与文件大小。保留采集时的原文件名，不因命名规则不符而改名。
4. **校验。** 打开 PDF 核对封面文档号、修订号、日期与页数；计算 SHA-256。文件名无法判定归属的，先作为未映射文件进入 G-1–G-3 类登记，不猜文档号。
5. **入库。** 只读放入 `docs/ccsds_standards/`；同步更新本地库生成清单（文档号、最新修订、标题、日期、历史标记、修订份数、文件清单）与 `docs/ccsds-standards.sha256`。
6. **重算。** 用完整清单重新生成 `docs/ccsds-standards.sha256`，再重新生成本文统计与总表；核对 496 / 244 / 524.9 MB 口径，数字变化必须在 Revision history 写清原因与日期。
7. **复核。** 维护者抽查新增文件的封面与校验和，并确认总表行数、适用标准表与采纳矩阵没有互相矛盾；若适用标准变化，同步更新 [ccsds-parity.md](ccsds-parity.md)。
8. **提交。** 只提交本文、SHA-256 清单与采纳矩阵的变更，PDF 不提交；提交信息写明新增或替换的文档号与修订号。
9. **历史保留。** 官方修订不删除旧修订：旧 PDF 留在库内，文档号在总表中只显示最新修订，`修订份数` 计入旧修订；文档号被整体废止时按官网标 Historical。

## 校验和说明

- **文件与来源。** [`ccsds-standards.sha256`](ccsds-standards.sha256) 是本地库校验和清单的逐字节复制（39,660 字节，496 行加末尾一个换行），不含表头、注释或空行；复制时不重排行序。
- **格式。** 每行是：64 位小写十六进制 SHA-256、两个空格、文件名。文件名相对于 `docs/ccsds_standards/`，不含目录分隔符；换行为 LF，文件末尾恰好一个换行。
- **覆盖。** 496 份 PDF 全部覆盖，包括 3 份未映射文件；因此清单 496 行大于总表的 493 份已映射修订，这是预期的，不是缺行。
- **验证。** 在 `docs/ccsds_standards/` 目录执行 `sha256sum -c ../ccsds-standards.sha256` 可核对 Linux/macOS；Windows 可对单个文件用 `Get-FileHash -Algorithm SHA256` 与清单中的值比对（清单格式不直接适用于 `Get-FileHash`）。
- **变更规则。** 任何 PDF 新增、替换或删除都必须重算整表并更新本文件；不得手工增删或编辑行。只改文件名也会使校验失败。
- **局限。** 校验和只证明磁盘文件与清单一致，不证明文件来自 CCSDS 官方，也不证明内容未被改写后重算。正本以 CCSDS 官网当期发布为准；本库是快照。

## Revision history
| 日期 | 变更 | 摘要 |
|---|---|---|
| 2026-11-08 | major | 第五轮：管理规则补“时间口径”——301.0-B-4 时间码与 ADM/TDM 时间标签按 CGPM-2026 冻结表处理，2027-05-20 起不再插入闰秒、TAI−UTC=37 s；历史闰秒仍可解析、冻结后的 23:59:60 拒绝；补字段层核对（标准未修订）与 `leap-seconds.md` 具体节链接；NDM 全族 V0.1.0 结论不变 |
| 2026-11-08 | major | 第四轮：记录 CCSDS 没有工程/项目标准；适用标准表补 661.0（XFDU）参考行（V0.2.0 评估，C1，不实现读写）；版本口径补“NDM 是消息标准、XFDU 只是封装候选、不替代 `.stkcraft`”；NDM 全族 V0.1.0 结论不变 |
| 2026-11-08 | major | 第三轮：NDM 全族（301.0、502.0、503.0、504.0、505.0、508.0、508.1、509.0）目标版本统一为 V0.1.0，V0.2.0 起只做深化与验证；RF/OD 参考文档保持 V0.4.0/V0.5.0 参考；新增版本口径管理规则与用户资料库互链 |
| 2026-11-08 | major | 初版：496 份 PDF / 244 个文档号 / 524.9 MB 统计与 100–999 系列分布；只读、不入 git、季度核对、缺号登记等管理规则；16 份适用标准表；244 个文档号总表（脚本从本地库生成清单生成）；缺口与补库流程；496 行 SHA-256 校验和说明 |
