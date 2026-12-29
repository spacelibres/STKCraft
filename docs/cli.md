> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-12-29 · **Change:** minor · **Target:** Ansys STK 13.1.0（2026 R1 基线）

# STKCraft 命令行（CLI）

## 文本行星常数 · 0.1.131

使用 `stkcraft-cli mcp --read-only --text-pck <文件> --text-pck-sha256 <摘要>` 启动。多份文件按优先级从低到高重复这两个参数。每份摘要来自独立核定的清单。数量不匹配、类型错误或内容变化都会阻止会话启动。每份文件需要独立 KPL/PCK 标识行和数据区。宿主拒绝追加赋值，单文件上限为 16 MiB。[只读命令](mcp.md)分别返回 GM 和半径的来源。装载文件不会给轨道绑定 GM。

## 原生 CK 姿态 · 0.1.129

单次查询使用 `stkcraft-cli pointing`，会话使用 `stkcraft-cli mcp --read-only`。两者都由主机提供 `--ck SHA256:PATH --sclk SHA256:PATH --spacecraft ID --instrument ID --frame ID`。每个文件分别使用独立来源核准的原始摘要。TDT 时钟另需 `--clock-lsk SHA256:PATH`，TDB 不传。CK 上限 32 MiB，文本内核每份上限 1 MiB。文件只在主机本地选择。

请选择一种时间输入。连续计数用 `--encoded-ticks TICKS` 或 `encodedTicks`。从 J2000 起算的 TDB 秒用 `--request-et-tdb-seconds ET` 或 `requestEtTdbSeconds`，按 [SCE2C](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/sce2c_c.html) 保留小数计数。角速度可选 `--require-rates` 或 `requireRates`。MCP 先核对 `kernel.list` 的 `pointingSource`，把其中的 `sha256` 作为 `expectedSourceSha256` 传给 `kernel.pointing`。主机未绑定时不提供此工具。

只有 ET 输入可用 `--max-et-offset-seconds` 或 `maxEtOffsetSeconds`，默认零秒。时钟回算和实际命中历元与原始请求的绝对偏差均须小于或等于上限。比较针对有限 binary64 数值的精确表示。`toleranceTicks` 仍单独决定搜索窗口。超限返回错误，不能自动放宽任一上限。

`clockEtTdbSeconds` 表示 `encodedTicks` 的回算历元。`clockRoundTripSeconds` 和 `etOffsetSeconds` 分别表示回算历元和命中历元减请求历元的有符号秒差，回报值可能舍入。缺测时保留时钟结果，`etOffsetSeconds` 和 `etTdbSeconds` 为空。v2 来源摘要保持不变。

回放时，把 `replayParams` 原样作为 Rust 或 MCP 的 `kernel.pointing` 参数。保留 binary64 精度、来源摘要、坐标轴、角速度选项、容差和原始时间输入。ET 请求还保留偏差上限。来源不符时拒绝执行。回放参数不包含宿主路径，也不授予权限。

请保留 `replayParams` 中的 `expectedResultSha256`。CLI 重复原命令时附加 `--expected-result-sha256 HEX`。初次查询无须结果摘要。摘要绑定规范化的来源、原始时间输入和限值、时钟转换、命中计数、矩阵、角速度与缺测状态，不授予权限。请求或结果不一致时返回 `stale_analysis`，不返回新的姿态。遇到差异应停止回放，不得移除摘要或放宽限值。GeoCalc 0.2.18 的原生 CK6 读取器在跨缺口选段后可能保留舍入的时钟速率。即使来源和命中计数相同，查询顺序变化也可能改变角速度。

计数请求即使缺测也会返回 `tickProjection`。其中的 `etTdbSeconds` 属于请求计数，顶层同名字段属于命中计数。`roundTripTicks` 是投影历元的连续反算结果，无法反算时为空。仅当逆算有效且数值等于原计数时，`ticksPreserved` 才为真。计数变化也可能命中同一条记录，不能据此推断覆盖范围。Rust 对应接口为 `CkSnapshot::pointing_at_ticks`。

方向与角速度约定见 [CKGP](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/ckgp_c.html) 和 [CKGPAV](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/ckgpav_c.html)。查询采用连续编码时钟。命中时返回[相对 J2000 的 TDB 秒](https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/C/cspice/sct2e_c.html)、参考系分量到仪器系分量的旋转矩阵，按需返回参考系中的角速度，单位 rad/s。缺测返回 `found=false`。时钟、参考系或来源校验失败时返回错误。`kernel.orientation` 的仪器模式只适用于旧测试记录，三型角速度现返回空值。

可选的 `--tolerance-ticks`（`toleranceTicks`）指定有限、非负的编码计数半径。精确查询保留默认值零。使用容差可能选中优先级更高但距离更远的段。`--output-frame`（`outputFrame`）默认使用绑定轴系。转换要求来源为单一惯性轴系，目标为内置惯性轴系 1–21。矩阵将输出轴系分量转换到仪器系，角速度在输出轴系表达。

按计数请求时，精确回放必须保留原始连续计数。转成 binary64 历元再反算可能跨过姿态覆盖边界。即使 ET 限值为零，也无法恢复丢失的计数精度。

`encodedTicks` 是请求计数。姿态和 ET 取自实际命中计数 `matchedTicks`。`tickOffset` 为命中减请求。`windowTicks` 是按 binary64 舍入两端的闭区间。若两计数的精确距离超出半径，即使显示的偏差刚好等于半径，`deltaExceedsTolerance` 为真。需要严格差值限制时应拒绝被标记的结果。未命中时实际计数、偏移、边界标记、ET、矩阵和角速度均为空。旧版来源摘要须从 `kernel.list` 重新取得。

## 本机计算能力 · 0.1.116

`stkcraft-cli info --compute` 输出一个 JSON 对象，包含 `protocolVersion`、`softwareVersion`、限制和每个命令的 `effect`、`task`、`inputSchema`。这份清单面向受信任的本机 Rust 客户端，MCP 权限以会话的 `tools/list` 为准。原有 `info` 保留文本输出。`run` 依次等待各命令完成。报告导出使用共用的暂存与发布检查。详见[本机任务语义](runtime-and-data-services.md#6-统一客户端与传输)。

## 原生星历选择 · 0.1.116

`mcp`、`run`、`report`、`render`、`kernel` 可成对传入 `--kernels <目录> --kernel-focus <天体标识>`，同时省略则保留原有行为。焦点仅选择文件，不修改场景中心天体。例如 `stkcraft-cli kernel --kernels kernels/naif --kernel-focus earth --list` 核验行星基础星历和时间模型后列出本地来源。参见[资源加载](resource-loading.md)和 [MCP](mcp.md)。

## 已实现的项目渲染 · 0.1.116

用 `stkcraft-cli render --project` 在给定时刻渲染已存项目，将 PNG 中的地球定向记录与只读 MCP 的 `eop.at` 结果核对。

```text
stkcraft-cli render --project mission.stkcraft --eop-file finals2000A.all --minutes 4 --out epoch.png
```

文件名为占位符。用实际项目、原始快照和未占用的目标路径。项目已固定日表时显式提供同摘要文件，继承保存的预测许可。常量和零默认项目省略 `--eop-file`。不指定 `--project` 仍渲染内置示例。`--minutes` 从项目历元起算，以 TAI 分钟为单位，默认 0。原生 3D 渲染需要可用的 GPU 适配器。导出宽高各限 1 至 8192 像素。

IERS CIO 工程的 render 和 report 同时提供 `--iers-cio-dir` 和 `--eop-file`。原件摘要见 [MCP](mcp.md)。可信本地主机可在 `eop.load` 中将 `rotationModel` 设为 `iers2010-5.2abd-v1` 或 `p03-meeus4-gast-v1`。不填时保留已保存的模型。替换已固定的策略须显式指定 `replace: true`。`eop.set` 设置手工常量时会清除日表并回到 P03。变更后重新计算。

项目模式下成功输出的最后一行是 JSON。与 PNG 的 `STKCraft.EOP` 文本块和 [MCP 单时刻查询](mcp.md#复核场景图)逐字段核对。日表缺源、摘要不符、预测被禁、越界和当前可见对象状态缺失时拒绝出图。目标文件已存在也会拒绝，避免覆盖项目、数据源及其硬链接。

## 设计基线

`stkcraft-cli` 是 STKCraft 的无头命令行：不打开窗口，直接在进程内执行与桌面应用相同的命令注册表，适合脚本、CI、批量计算与 Agent 调用。本文是 V0.1.0 设计基线，不是已实现代码；所有行为、上限与退出码都是 `target`。控制通道见 [control-protocol.md](control-protocol.md)，MCP 见 [mcp.md](mcp.md)，命令模型见 [architecture.md](architecture.md#命令与自动化)。

CLI 与桌面应用共享引擎、格式与数值实现，因此同一个场景在两边得到相同结果；差异只在会话生命周期与输出形式。

## 安装与调用形式

`stkcraft-cli` 随桌面安装包一起安装，不单独发布：

| 平台 | 默认位置 |
|---|---|
| Windows | `%LOCALAPPDATA%/Programs/STKCraft/stkcraft-cli.exe`（全用户安装时在 Program Files 下），不在 PATH |
| macOS | 随桌面应用分发，或独立的 `stkcraft-cli-<version>-macos-<arch>.zip` 资产 |
| Linux（deb/rpm/AppImage） | `/usr/bin/stkcraft-cli`，在 PATH |
| FreeBSD | 与 Linux 相同布局（port/pkg 或官方压缩包） |

调用形式：

```text
stkcraft-cli <command> [options]
stkcraft-cli help [command]
stkcraft-cli --version
```

全局选项（可放在命令前后）：

| 选项 | 作用 |
|---|---|
| `--project PATH` | 打开已有 `.stkcraft` 作为会话起点；`run` 与桌面控制通道等价于 `scenario.open` |
| `--save` | 结束时保存回 `--project` 路径（原子写） |
| `--save-as PATH` | 结束时另存到新路径 |
| `--json` | 机器可读输出：每条结果一行 JSON，不打印人类摘要 |
| `--quiet` | 只输出结果与错误，不打印进度与提示 |
| `--log-level error/warn/info/debug` | 日志级别，默认 `warn`；日志只写 stderr |
| `--data-dir DIR` | 覆盖用户数据目录（用于隔离测试；不影响 settings 中的控制通道 token） |
| `--config-dir DIR` | 覆盖 settings 目录（例如把 CLI 指向一个临时配置目录） |

规则：所有选项可放在命令名之前或之后；未知命令、未知选项、缺少必需参数一律以退出码 2 结束，并在 stderr 给出用法提示。`stkcraft-cli help`、`--help`、`-h` 打印参考后以 0 退出。

## 运行模型

每次调用 `stkcraft-cli` 都创建一个新的无头会话（headless session）：它与桌面会话是同一类型，只是没有 UI 订阅者，也不与正在运行的桌面实例共享内存。因此 CLI 不依赖应用是否打开，也不会"接着上次的状态"继续——需要延续状态就显式给 `--project`。

- **会话生命周期。** 打开或新建场景 → 执行命令/脚本 → 可选保存 → 退出。中途失败时，已完成命令的效果保留在内存中，但不会自动写盘；`--save` 是显式动作，CLI 从不后台自动保存。
- **文件锁。** 带 `--save`/`--save-as` 且覆盖 `--project` 时，CLI 在项目文件旁持有一个 OS 文件锁，从读取前持有到退出：并发的第二个 CLI 会等待并在 stderr 说明，拿到锁后基于第一个 CLI 保存后的内容继续，避免互相覆盖。锁在进程崩溃时由操作系统释放，残留的锁文件无害。桌面应用与 MCP 会话不参与这把锁（它们在自己的进程里持有场景），因此不要让 CLI 与桌面同时保存同一个文件。
- **环境变量。** `STKCRAFT_CONFIG_DIR`（settings，含 MCP 审计日志与控制通道 token）、`STKCRAFT_DATA_DIR`（用户数据：星表缓存、EOP 覆盖表）、`STKCRAFT_LOG`（日志级别，等价于 `--log-level`）。显式命令行选项优先于环境变量。
- **可重复性。** 同一个项目文件、同一条命令、同一应用版本得到同一数值结果；时间戳、耗时与随机 id 是输出中唯一不确定的字段。这使 CLI 适合在 CI 里做金样比较。
- **资源预算。** CLI 不套用控制通道的 60 s 单请求超时，但受内存与输入上限约束（对象数、采样点数、渲染尺寸）；超限以 `limit_exceeded` 与退出码 5 失败。Ctrl-C 触发协作取消：当前命令被取消、半成品文件删除、退出码 130。
- **线程与确定性。** 传播与访问可使用多线程，但结果与线程数无关；`--threads N` 只影响速度（默认取可用核心数，上限 64）。

## 命令表

| 命令 | 用途 | 主要参数与 flag | 输出 |
|---|---|---|---|
| `run` | 运行脚本或无头会话命令 | `--script FILE`（`-` 表示 stdin）、`--keep-going`、`--export PATH`、`--control PORT`、`--stop-on-warning` | 每条命令一行 JSON（`--json`）或人类摘要 |
| `info` | 读取场景/文件摘要 | `--json`、`--detailed`、`--tree-depth N` | 场景名、历元、时间范围、对象数、访问数、schema/EOP 版本 |
| `new` | 新建空场景 | `--output PATH`、`--name`、`--central-body`、`--epoch`、`--start`、`--stop`、`--step` | 新文件路径与摘要 |
| `export` | 导出星历/表格 | `--project PATH`、`--object PATH`、`--format oem/csv/tle`、`--output PATH`、`--start`、`--stop`、`--step`、`--frame` | 输出路径、字节数、采样点数 |
| `report` | 生成报告和图表 | `--scenario PATH`、`--kind object/orbit/access/aer`、`--target`、`--from`、`--to`、`--constraints-json`、`--search-mode`、`--step-seconds`、`--tolerance-seconds`、`--expected-context-sha256`、`--sample-seconds`、`--format txt/csv`、`--chart svg/png`、`--series position/velocity`、`--out PATH` | 报告正文或写入状态 |
| `convert` | 格式转换 | `--input PATH`、`--output PATH`、`--to stkcraft/oem/csv/tle`、`--name`、`--allow-experimental` | 输出路径与转换摘要 |
| `mcp` | 启动 MCP server | `--project PATH` 或 `--bridge HOST:PORT`、`--token-file PATH`、`--read-only` | stdio 上的 JSON-RPC；日志走 stderr |
| `version` | 版本与能力 | `--json` | 应用版本、apiVersion、schemaVersion、EOP/闰秒表版本、构建目标 |
| `knowledge` | 知识包检索/读取 | `search QUERY`、`get KIND ID`、`status`；`--section`、`--top-k`、`--json` | 知识包版本、条目、命中（只读、不联网） |
| `mathlib` | 公式注册表查询与引用 | `lookup FORMULA_ID`、`cite FORMULA_ID`；`--json` | FormulaSpec 与出处引用（只读） |
| `skills` | 对象 skills 清单/详情/校验 | `list`、`get OBJECT_TYPE`、`validate [SKILL_ID]`；`--json` | skill 清单、详情、一致性校验（只读） |

### run

`run` 是 CLI 的核心：打开（或新建）一个无头会话，按脚本逐行执行命令，最后可选保存。

- `--script FILE` 与 `--script -` 二选一；不给脚本时从 stdin 读取。脚本格式见下节。
- 默认遇到第一条失败命令就停止并返回失败；`--keep-going` 继续执行后续行，但只要有一行失败，最终退出码仍为 1（结果中列出失败行）。
- `--export PATH` 是 `ui.render` 的快捷方式：在脚本结束后用当前场景最后一帧渲染 PNG 到该路径；脚本里显式写 `ui.render` 也可以，两者等价。
- `--control PORT` 在无头会话上开启控制通道（同一协议、同一 token 规则，见 [control-protocol.md](control-protocol.md)），用于"无窗口但可被驱动"的调试场景。
- 每条命令的结果是一行 JSON：`{"line": 3, "command": "object.create", "ok": true, "result": {...}}`；失败时 `ok: false` 并带 `error: {code, message}`。人类模式打印等价的摘要与错误。
- `--save` / `--save-as` 在脚本成功（或 `--keep-going` 下的部分成功）后原子保存；保存失败返回 1，不静默丢弃修改。

### info

`stkcraft-cli info mission.stkcraft` 读取文件并打印摘要：场景名、历元、起止时间、步长、单位制、对象树（按 `--tree-depth`，默认 2）、访问对象列表、报告定义、`schemaVersion`、EOP 版本、闰秒表版本，以及读取时产生的警告（例如 `.sc` 实验性导入跳过的字段）。`--json` 输出与 `scenario.info` 相同的结构，便于脚本消费。`--detailed` 附带每个对象的轨道/传播器摘要与上次访问结果的区间数（不重算）。

### new

`stkcraft-cli new --output base.stkcraft --name demo --epoch 2026-11-08T00:00:00Z --start 2026-11-08T00:00:00Z --stop 2026-11-09T00:00:00Z --step 60` 创建最小可打开的场景文件：一个 Scenario、空对象树、默认视图。时间参数缺省时用历元起 24 小时、步长 60 s；`--central-body` 默认 Earth，V0.1.0 支持 Earth、Moon 与行星名。输出已存在时默认拒绝覆盖，`--overwrite` 显式允许（原子替换）。

### export

导出一个对象的星历或表格：

- `--format oem` 写 CCSDS OEM（公开规范 502.0-B-3 的字段子集）；`--format csv` 写自带列定义的 CSV（时间、位置、速度、帧）；`--format tle` 仅在对象由 TLE 传播且时间在 TLE 有效窗口内时可用，否则返回 `unsupported`。
- `--start`、`--stop`、`--step` 缺省取场景时间范围与步长；`--step` 必须为正，且采样点数不超过 5,000,000（超出回 `limit_exceeded`）。
- `--frame` 默认 ICRF；写 OEM 时同时写清坐标系与时间系统，保证独立工具可解析。
- 输出失败（磁盘满、权限、路径不存在）返回 `io_error` 与退出码 1，并删除半成品文件。

### report

用 `--scenario` 打开工程。省略时加载内置示例。省略 `--start-minutes` 或 `--stop-minutes` 时采用场景对应的分析边界。时间为相对场景历元的有符号 TAI 分钟。用 `--out` 指定文件，文本报告也可直接输出到标准输出。

- `--kind orbit --target NAME` 提供地心 ICRF 位置和速度。默认十等分，`--sample-seconds` 改为等秒采样，另保留终点。共计不超过 10000 行。用 `--chart svg` 或 `--chart png` 导出图表，`--series position`（默认）或 `--series velocity` 分别表示三个位置或速度分量。需提供 `--out`，宽 320–4096、高 200–4096 像素。
- `--kind access` 与 `--kind aer` 用 `--from` 和 `--to` 指定有向对象对。AER 仅从地球站点及其挂载传感器观测，默认每个窗口每 60 秒采样并保留终点。可用 `--sample-seconds` 调整。访问搜索步长单独设置。
- 两种报告的搜索参数为 `--step-seconds`、`--tolerance-seconds`、`--search-mode adaptive|fixed` 和 `--constraints-json`（与 `access.compute` 相同的 JSON 数组，最多 64 KiB）。用 `--expected-context-sha256` 指定已有访问计算的上下文摘要。若输入变化或端点缺源，导出失败。访问窗口与缺口按完整分析范围分轨，起止和时长列为 TAI 分钟，面板时长为秒。
- `--kind object` 用于对象清单，仅支持文本和 CSV，指定 `--chart` 会报错。`--format txt` 和 `--format csv` 为 UTF-8。读 CSV 前跳过以 `#` 开头的元数据。图表及报告的来源限制见[控制协议](control-protocol.md)。

### convert

`convert` 处理"文件到文件"的转换，不进入交互：

- `--to stkcraft`：TLE（2LE/3LE）、OEM、CSV 星历导入为新场景；TLE 生成 Satellite 对象并绑定 SGP4，OEM/CSV 生成 Satellite 的采样星历并绑定插值传播器。`--name` 指定对象名，缺省取文件名。
- `--to oem` / `--to csv`：从场景导出（等价于 `export` 的对应格式）。
- `--to tle`：仅对 TLE 来源对象做往返写回，不做根数到 TLE 的拟合（V0.1.0 不做）。
- `.sc` 输入是实验性只读转换：必须加 `--allow-experimental`，失败时返回 `unsupported` 并说明原因，绝不 panic；成功时把可识别的对象、时间范围与视图导入新场景，无法识别的字段在结果 `warnings` 中列出。

### standards

`standards` 维护本地只读资料库（默认 ~/.stkcraft/standards/，可用 `--data-dir` 覆盖；项目级目录由配置指定）。它只读挂载，导入/索引不修改用户文件。

| 子命令 | 参数 | 行为与输出 |
|---|---|---|
| `standards import PATH` | `--recursive`（默认开）、`--tags T`（可重复）、`--limit N`（单次 ≤ 200 个文件） | 计算 SHA-256、抽取文本（PDF 仅文本层，扫描件报"无文本层"并跳过）、写元数据与索引；输出 imported/skipped/errors |
| `standards list` | `--type pdf/text/xml/kvn/json`、`--limit N`、`--cursor C` | 元数据列表（docId、标题、文档号、版本、SHA-256、许可标记、页数） |
| `standards search QUERY` | `--top-k N`（≤ 20）、`--type`、`--doc-number`、`--version` | 本地倒排 + BM25 命中（docId、score、snippet、page、sha256）；无命中退出码 0、结果为空 |
| `standards index` | `--rebuild`、`--verify` | 重建索引或校验哈希；`--verify` 发现哈希不匹配时逐条报告并以 1 退出 |

退出码：成功 0；文件不可读 3；格式/平台不支持 4；批大小超限 5；部分文件跳过不算失败（在结果里列出），索引写入失败为 1。

### ai

`ai` 是 AI 助手的命令行入口。AI **默认关闭**；`ai ask` 前必须先 `ai consent --enable --yes` 且本机有 key。key 只从环境变量 `STKCRAFT_AI_API_KEY` 或 settings 文件读取；CLI 也支持 `--key-stdin` 从 stdin 读入（不进入 argv、不写入 shell 历史），任何日志与输出都不回显 key。

| 子命令 | 参数 | 行为与输出 |
|---|---|---|
| `ai status` | `--json` | enabled/consented/provider/model/usage/limits/lastError；不显示 key |
| `ai consent` | `--enable`/`--disable`、`--provider deepseek`、`--endpoint URL`、`--model NAME`、`--scope scene,library`、`--yes`、`--key-stdin` | 写入/撤销 consent；首次必须 `--yes` 确认发送范围；不接受把 key 写进 argv |
| `ai ask QUESTION` | `--include-scene`、`--doc ID`（可重复，≤ 16）、`--top-k N`、`--max-tokens N`、`--json` | 输出 answer、citations（文档号/版本/页码/SHA-256）、suggestions（命令建议，**不执行**）与 usage；非交互、非流式 |

无 key / 断网 / 未同意：`ai ask` 以退出码 6 结束，stderr 说明原因，并在 `--json` 输出的 `localHits` 中给出本地检索结果供人工参考；`standards` 与其余数值命令不受影响。建议命令只能由用户复制到 `run` 或 UI 确认执行，CLI 不会自动执行建议。

### knowledge

`knowledge` 读取系统知识包（knowledge crate 生成的版本化 JSON），不需要 AI、不联网，全部只读。

| 子命令 | 参数 | 输出 |
|---|---|---|
| `knowledge status` | `--json` | knowledgeVersion、generatedAt、counts（commands/objects/skills/formulas/documents）、consistent |
| `knowledge search QUERY` | `--section commands/objects/skills/formulas/docs`、`--top-k N`（≤ 50） | 命中列表（kind、id、title、snippet、version）；无命中退出码 0、结果为空 |
| `knowledge get KIND ID` | kind 为 command/object/skill/formula/doc；ID 为对应 id | 条目详情、相关链接与版本；不存在退出码 3 |

退出码：0 成功（含空结果）；3 条目不存在；5 超限；知识包与二进制版本不一致时输出 stale 警告但退出码仍为 0（数据可读，仅供参考）。

### mathlib

`mathlib` 只读查询 FormulaSpec，不执行公式、不做数值计算。

| 子命令 | 参数 | 输出 |
|---|---|---|
| `mathlib lookup FORMULA_ID` | `--json` | symbol/LaTeX、inputs/outputs、units、assumptions、source、tests、usedBy、limits、version |
| `mathlib cite FORMULA_ID` | `--json` | 引用文本（formulaId + source + version），可直接用于报告 |

退出码：0 成功；3 formulaId 不存在；1 公式存在但缺少出处（citation_missing，属一致性缺陷）；5 超限。

### skills

`skills` 只读对象 skill 清单、详情与一致性校验；校验只报告漂移，不重新生成。

| 子命令 | 参数 | 输出 |
|---|---|---|
| `skills list` | `--object-type T`、`--limit N`、`--json` | skill 清单（id、version、objectType、commandCount） |
| `skills get OBJECT_TYPE` | `--json` | 属性 schema、命令、约束、示例、文档引用、相关公式 |
| `skills validate [SKILL_ID]` | 缺省校验全部 | valid、drift（字段 diff）、checkedAt；有漂移以 1 退出 |

退出码：0 成功；1 校验发现漂移；3 objectType/skill 不存在；5 超限。无 AI 时同样可用。

### mcp / version

`mcp` 的完整行为、工具与资源见 [mcp.md](mcp.md)；CLI 只负责进程生命周期、stdio 传输与 `--bridge` 的连接（桥接模式自动读取控制通道 token 文件，也可用 `--token-file` 显式指定）。`version` 打印应用版本、协议 `apiVersion`、文件 `schemaVersion`、EOP 与闰秒表版本、构建目标（OS/arch）与是否启用 WASM 后端；`--json` 时字段固定，供脚本判断兼容性。

## 脚本输入格式

脚本是 UTF-8 文本，逐行执行：

- 空行与只含空白的行为无操作。
- 以 `#` 开头的行是注释；行内 `#` 只有出现在行首或空白之后才算注释开始，否则视为值的一部分（例如颜色 `#ff8800`）。
- 其余每行是一条命令：先是命令 id（与 `engine.commands` 返回的 id 一致），随后是零个或多个 `key=value` 参数，以空白分隔。
- `value` 按 JSON 解析：`10`、`1.5`、`true`、`null`、`"text"`、`[1,2]`、`{"tai":0}` 都是合法值；解析失败则当作未加引号的字符串（含空格时用双引号包裹）。
- 点分键嵌套对象：`sampling.stepSec=30` 等价于 `{"sampling":{"stepSec":30}}`；同一对象里重复键以后出现者为准。
- 不支持多行命令、变量、循环与条件；需要逻辑时用多条脚本或外部脚本生成器。单脚本最多 100,000 行、每行 ≤ 64 KiB、文件 ≤ 16 MiB，超限以 `limit_exceeded` 失败。

示例脚本（`build.txt`）：

```text
# 建场景并加入地面站与卫星
scenario.new name="demo" epoch="2026-11-08T00:00:00Z" stop="2026-11-09T00:00:00Z" step=60
object.create type=facility name=GroundStation props.latitudeDeg=51.5 props.longitudeDeg=-0.1
object.create type=satellite name=Sat1 props.propagator=SGP4 props.tle=["1 25544U 98067A   26200.50000000  .00016717  00000-0  30777-3 0  9993","2 25544  51.6400 208.9163 0006700  30.0000 330.0000 15.49800000400000"]
access.compute from="Scenario/GroundStation" to="Scenario/Sat1" constraints.minElevationDeg=10
report.export type=access format=csv path="access.csv"
```

执行与输出：

```text
$ stkcraft-cli run --script build.txt --save-as demo.stkcraft --json
{"line":1,"command":"scenario.new","ok":true,"result":{"scenario":"demo"}}
{"line":2,"command":"object.create","ok":true,"result":{"path":"Scenario/GroundStation"}}
...
```

遇错行为：默认在第一条 `ok: false` 的行停止，退出码 1；`--keep-going` 继续执行并在最后汇总失败行。脚本里可以调用 `scenario.save`，但推荐用全局 `--save`/`--save-as`，这样保存时机与失败处理统一。

## 退出码

| 退出码 | 含义 | 典型原因 |
|---:|---|---|
| 0 | 成功 | 命令完成，或 `--help`/`version` 正常输出 |
| 1 | 运行失败 | 命令返回 `error`、保存失败、报告/导出失败、脚本某行失败 |
| 2 | 用法错误 | 未知命令/选项、缺少必需参数、参数类型错、互斥选项同时给出 |
| 3 | 输入不可读 | 文件不存在、无权限、不是合法的 `.stkcraft`/TLE/OEM/CSV |
| 4 | 不支持 | 格式/功能/平台不支持（如 `--format tle` 对非 TLE 对象、`.sc` 未加 `--allow-experimental`） |
| 5 | 超出上限 | 采样点数、脚本行数、渲染尺寸等超过上限 |
| 130 | 被中断 | 用户 Ctrl-C 或 SIGINT；已写文件保持原子性，不留下半成品 |

stdout 只输出结果（`--json` 时一行一个 JSON 对象）；诊断、警告与进度写 stderr。因此 `stkcraft-cli ... | jq` 或 `| head` 是安全的：读端提前关闭时 CLI 停止写 stdout，但继续完成命令与保存，退出码仍反映真实结果；其他写 stdout 错误按失败处理。警告不改变退出码，除非加 `--stop-on-warning`。

## 输出与诊断

输出分三路：stdout 是结果，stderr 是诊断，退出码是结论。三者都稳定，脚本可以只依赖后两者。

- **人类模式。** 默认把摘要写 stdout（例如导出后的路径、字节数与采样点数），把进度与警告写 stderr；`--quiet` 只保留结果与错误。
- **JSON 模式。** `--json` 时 stdout 一行一个 JSON 对象：脚本模式下每行对应一条命令（`line`、`command`、`ok`、`result` 或 `error`），单命令模式下是一个结果对象。JSON 字段与同名命令在控制通道/MCP 的 `result` 一致，便于同一套脚本跨通道复用。
- **错误格式。** 每条错误含错误码、命令与行号（脚本模式下）、以及可操作的信息，例如 `io_error: cannot write C:/tmp/a.oem: access denied` 或 `invalid_params: params.step: expected positive number, got 0`。参数错误在命令执行前报出，不会留下半更新状态。
- **警告。** 警告不改变退出码，包括：schema 迁移发生、EOP 外推、`.sc` 导入跳过无法识别的字段、渲染回退 CPU。`--stop-on-warning` 把警告升级为失败（退出码 1），用于对数据保真敏感的门禁；`--quiet` 不抑制警告。
- **流水线安全。** 读端提前关闭 stdout（例如 `| head`）不会中断正在进行的计算与保存；CLI 停止写 stdout 后继续完成工作，退出码仍反映真实结果。stdout 的其他写错误按 `io_error` 处理并返回 1。
- **日志。** `--log-level` 控制 stderr 日志详细度；日志只写 stderr，不污染 stdout，也不写入项目文件。MCP 模式的请求日志另见 [mcp.md](mcp.md) 的审计规则。

## 示例

**1. TLE → 场景。** 把一份 TLE 转成可打开的项目：

```sh
stkcraft-cli convert --input gps-ops.tle --output gps.stkcraft --to stkcraft --name "GPS IIF-2"
stkcraft-cli info gps.stkcraft --json
```

**2. 轨道报告与速度图表。** 两个命令采用相同的 24 小时网格。示例要求工程中有名为 ISS 的对象且状态覆盖该时段。

```sh
stkcraft-cli report --scenario mission.stkcraft \
  --kind orbit --target ISS --start-minutes 0 --stop-minutes 1440 \
  --sample-seconds 60 --format csv --out orbit.csv

stkcraft-cli report --scenario mission.stkcraft \
  --kind orbit --target ISS --start-minutes 0 --stop-minutes 1440 \
  --sample-seconds 60 --chart svg --series velocity --out velocity.svg
```

**2a. 访问窗口与缺口。** 工程需包含 GODL 站和 ISS。若要比对文本表，将最后一行换为 `--format csv --out godl.csv`。

```sh
stkcraft-cli report --scenario mission.stkcraft \
  --kind access --from GODL --to ISS --start-minutes 0 --stop-minutes 1440 \
  --constraints-json '["los"]' --search-mode adaptive \
  --step-seconds 5 --tolerance-seconds 0.1 \
  --chart svg --width 960 --height 300 --out godl.svg
```

**3. 导出 OEM。** 把卫星 24 小时星历写成 CCSDS OEM，供其他工具读取：

```sh
stkcraft-cli export --project gps.stkcraft --object Scenario/GPS-IIF-2 \
  --format oem --start 2026-11-08T00:00:00Z --stop 2026-11-09T00:00:00Z \
  --step 60 --frame ICRF --output gps-iif-2.oem
```

**4. 无头渲染 PNG。** 不打开窗口，渲染 3D 视图：

```sh
stkcraft-cli run --project gps.stkcraft \
  --script render.txt --export shot.png --json
# render.txt:
# ui.render width=1920 height=1080 time="2026-11-08T06:00:00Z" background=dark
```

`--export shot.png` 等价于在脚本末尾执行 `ui.render path=shot.png`；无 GPU 时自动回退 CPU 简化渲染，结果里 `fallback: "cpu"`。

**5. 批量脚本 + 保存。** 从零建场景、加对象、算访问、导出报告，一次运行完成：

```sh
stkcraft-cli new --output base.stkcraft --epoch 2026-11-08T00:00:00Z --stop 2026-11-09T00:00:00Z --step 60
stkcraft-cli run --project base.stkcraft --script build.txt --save --json
```

**6. 版本与文件检查。** 脚本启动前先确认协议与文件兼容：

```sh
stkcraft-cli version --json
stkcraft-cli info mission.stkcraft --detailed
```

**7. 资料库导入与检索。** 把本地标准资料入库并检索（只读、不联网）：

```sh
stkcraft-cli standards import ~/standards --tags ccsds --json
stkcraft-cli standards search "502.0-B-3 ephemeris" --top-k 3 --json
```

**8. AI 状态与提问。** 先看状态，再同意发送范围，最后提问（建议命令不会被执行）：

```sh
stkcraft-cli ai status --json
stkcraft-cli ai consent --enable --provider deepseek --model deepseek-chat --scope scene,library --yes --key-stdin < key.txt
stkcraft-cli ai ask "OEM 的时间标签用哪个时间系统？" --top-k 4 --json
```

未配置 key、未同意或断网时，`ai ask` 以退出码 6 结束并在结果里给出本地检索的 `localHits`；`standards` 与数值命令不受影响。

**9. 按公式 id 查出处。** 不需要 AI，直接读本地公式注册表：

```sh
stkcraft-cli mathlib lookup astro.sgp4.initl --json
stkcraft-cli mathlib cite astro.sgp4.initl
```

**10. 按对象查 skill。** 查看对象的属性/命令/公式，并校验 skill 与 CommandSpec 一致：

```sh
stkcraft-cli skills get Satellite --json
stkcraft-cli skills validate satellite
```

**11. 检索知识包。** 无需启用 AI：

```sh
stkcraft-cli knowledge status --json
stkcraft-cli knowledge search "attitude" --section skills --top-k 5
```

知识包与公式/技能查询全部只读；stale 结果会提示版本不一致，但不影响数值计算。

## 与控制通道、MCP 的关系

| 对比项 | CLI | 控制通道 | MCP |
|---|---|---|---|
| 进程 | 每次调用一个新进程 | 运行中的应用或无头会话 | CLI 子进程，stdio |
| 认证 | 无（进程边界） | 每请求 token | 桥接复用 token；headless 无 |
| 生命周期 | 命令结束即退出 | 应用运行期间持续 | 会话期间持续 |
| 输出 | 结果/stdout 或 JSON 行 | JSON 行 | JSON-RPC 结果 |
| 适合 | 批处理、CI、人工检查 | 驱动已打开应用、截图核对 | Agent 工具调用、交互式循环 |

三者共用同一命令注册表：CLI 的脚本行就是 `engine.execute` 的 `{"command","params"}` 文本形式，参数解析后完全等价。因此同一条命令在 UI、CLI、控制通道、MCP 上的参数 schema、`enabled` 判定与结果字段一致。CLI 不提供网络服务；需要"无窗口但可被另一进程驱动"时用 `run --control PORT`，或直接 `mcp`。

## WASM 与受限平台差异

- **没有 WASM 版 CLI。** 浏览器里没有进程概念，Web 构建只提供界面与有限的无头计算；导出通过浏览器下载，而不是写本地路径。
- **无 GPU 环境。** `run --export` 与 `ui.render` 回退 CPU 渲染（线框与图标），结果标注 `fallback: "cpu"`；3D 纹理不保证与 GPU 渲染逐像素一致，报告与数值不受影响。
- **无显示/无窗口会话。** Linux 服务器与 CI 上无需 X11/Wayland；`ui.screenshot` 在无头会话返回 `unsupported`，改用 `ui.render`。
- **FreeBSD。** 与 Linux 相同的命令与文件布局；桌面窗口依赖由平台层提供，CLI 计算路径不受影响。
- **只读文件系统。** 任何写操作（保存、导出、报告）返回 `io_error` 与退出码 1；`info`、`version` 等只读命令正常。
- **受限目录。** CLI 以调用者权限运行，不限制写入目录；这是 V0.1.0 的已知缺口（列入 [gaps.md](gaps.md)），不是安全边界。
- **资料库与 AI。** CLI 只在桌面端提供（Web 没有 CLI）；资料库路径与 AI settings 在四个桌面平台一致，资料库可放在只读介质上；无 key/断网时 `ai` 退出码 6，其余命令照常。

## Revision history
| 日期 | 变更 | 摘要 |
|---|---|---|
| 2026-12-29 | minor | 补充 CK 输出轴、实际命中计数和容差诊断。 |
| 2026-12-29 | minor | 新增主机绑定的原生 CK 查询，说明角速度缺失时的返回值。 |
| 2026-12-22 | minor | 记录本机计算接口、命令能力与共用的任务限制。 |
| 2026-12-22 | minor | 说明原生托管星历选择、来源顺序和查询校验。 |
| 2026-12-22 | minor | 核对项目渲染、PNG 和 MCP 的画面时刻地球定向 |
| 2026-12-21 | minor | 同步报告实参、轨道采样、位置与速度图表和站心 AER |
| 2026-11-08 | minor | 新增 knowledge（search/get/status）、mathlib（lookup/cite）、skills（list/get/validate）子命令与示例；全部只读、无 AI 也可用 |
| 2026-11-08 | minor | 新增 standards（import/list/search/index）与 ai（status/ask/consent）子命令、退出码 6 与无 key/离线行为 |
| 2026-11-08 | major | 初版：CLI 安装与调用、命令表、脚本格式、退出码、示例、与控制通道和 MCP 的关系、WASM/受限平台差异 |
