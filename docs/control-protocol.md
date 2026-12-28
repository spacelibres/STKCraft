> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-12-22 · **Change:** minor · **Target:** Ansys STK 13.1.0（2026 R1 基线）

# STKCraft 控制通道协议（Control Protocol）

本文定义 STKCraft 桌面应用与无头会话的**本地控制通道**：通过 TCP 上的 JSON 行（JSON-lines）调用同一张命令注册表，用于 Agent、脚本与外部工具驱动应用。本文以 V0.1.0 的设计为基线。除明确标注为现有行为的段落外，上限和错误码均为目标。整体架构见 [architecture.md](architecture.md)，命令行见 [cli.md](cli.md)，MCP 见 [mcp.md](mcp.md)。

控制通道不是远程 API：它只服务本机同一用户，唯一目的是让程序以与界面相同的语义操作 STKCraft。因此它有意不提供网络暴露、不提供多用户隔离、不提供 TLS。

## 传输

桌面应用以 `--control PORT` 启动控制通道；`PORT` 为 0 时由操作系统分配，实际端口打印到 stderr。也接受环境变量 `STKCRAFT_CONTROL_PORT`：显式 `--control PORT` 优先于环境变量，裸 `--control` 使用环境变量的端口。无头会话（`stkcraft-cli run --control PORT`）提供同一协议，行为一致。

| 项 | V0.1.0 规格 |
|---|---|
| 监听地址 | 仅 `127.0.0.1`（IPv4 回环）；不监听 `0.0.0.0`、`::` 或任何外部接口 |
| 传输 | TCP，一行一消息；请求一行，响应一行 |
| 编码 | UTF-8，不带 BOM；不合法 UTF-8 按 `parse_error` 处理 |
| 行终止 | LF（0x0A）；接受 CRLF，响应统一用 LF |
| 请求行上限 | 8 MiB；超出则回 `limit_exceeded` 并关闭连接 |
| 响应行上限 | 64 MiB；超出则截断为错误响应 |
| 空行 | 跳过，不回响应 |
| 连接数 | 同时 16 条；超出回 `busy` 后关闭该连接 |
| 请求排队 | 每连接最多 64 条未完成请求；超出回 `busy`（`state: not-run`） |
| 单请求超时 | 60 s；超时回 `timeout`，并用 `state` 说明是否可能已执行 |
| 空闲超时 | 10 min 无数据则关闭连接 |
| 写超时 | 30 s 未写完一条响应则关闭连接 |
| 顺序 | 同一连接内按请求到达顺序处理与响应；不同连接可并发 |

超时的 `state` 有两种取值，客户端必须据此决定是否重试：`not-run` 表示引擎尚未开始执行，请求已取消且永不执行，可以安全重发；`may-have-run` 表示已开始执行，可能修改场景，迟到的结果被丢弃，重发前应先用 `project.inspect` 或 `scenario.info` 检查状态。

启停与日志：启动时打印控制端口、token 文件路径与协议版本；每个请求记录一行审计日志（时间、method、id、耗时、错误码），不记录 `token` 与参数内容。连接断开不改变场景状态；退出时尽力删除 token 文件。

## 认证

V0.1.0 的控制通道**强制会话 token**，没有"无鉴权模式"。

- **token 生成。** 每次启动生成 32 字节随机数，小写十六进制 64 字符；只存在于内存与 token 文件，不写入日志、不进入任何响应。
- **token 文件。** 写在用户 settings 目录，文件名 `control-token-<port>.txt`，权限仅属主可读（Unix 0600；Windows 只授予当前用户）。文件内容就是 token 本身，末尾一个换行。启动日志打印完整路径，客户端从文件读取；这要求客户端拥有该用户的文件系统权限，这正是信任边界。
- **逐请求校验。** 每一行请求都必须带 `token` 字段；缺失或不匹配回 `unauthorized` 并**立即关闭连接**（不处理该连接后续任何数据），用常量时间比较，避免计时侧信道。
- **生命周期。** token 随应用退出失效；重启生成新 token，旧 token 一律无效。并发实例各自生成不同 token，文件按端口区分。
- **settings 目录。** Windows 为 `%APPDATA%` 下的 STKCraft 目录；macOS 为 `~/Library/Application Support/STKCraft`；Linux/FreeBSD 为 `$XDG_CONFIG_HOME/stkcraft`，未设置时为 `~/.config/stkcraft`。`STKCRAFT_CONFIG_DIR` 可覆盖（用于隔离测试与 CI）。

回环 TCP 无法区分同一台机器上的不同操作系统用户，因此**文件权限就是鉴权边界**：能读 token 文件的进程被当作同一用户，视为可信。不提供 TLS（回环流量不出机器）、不提供用户名密码、不提供多用户会话——这些都在设计上被明确拒绝，而不是留给"以后补"的缺口。若将来需要跨机器驱动，那是新的协议与新的安全评审，不通过给现有通道加开关实现。

## 消息格式

### 请求

一行一个 JSON 对象：

```json
{"id": 1, "token": "<64 位十六进制会话 token>", "method": "scenario.new", "params": {"name": "demo"}}
```

| 字段 | 类型 | 必需 | 规则 |
|---|---|---|---|
| `id` | 数字或字符串 | 是 | 1–64 字符；原样回显，用于匹配响应；同一连接内建议唯一 |
| `token` | 字符串 | 是 | 64 位小写十六进制；见"认证" |
| `method` | 字符串 | 是 | 点分小写方法名，≤ 128 字符；必须在方法表中 |
| `params` | 对象 | 否 | 方法参数；无参数方法可省略或给 `{}` |
| `protocol` | 整数 | 否 | 客户端协议版本；省略时为 1；不支持的版本回 `unsupported_protocol` |

请求对象只接受上述字段：未知顶层字段回 `invalid_request` 并指出字段名，避免拼写错误被静默忽略（"严格参数"原则，与 MCP 一致）。

### 响应

成功：

```json
{"id": 1, "result": {"scenario": {"name": "demo"}}}
```

失败：

```json
{"id": 1, "error": {"code": "invalid_params", "message": "params.constraints.minElevationDeg: expected number in [-90, 90], got 100", "data": {"param": "minElevationDeg"}}}
```

| 字段 | 说明 |
|---|---|
| `id` | 与请求一致；无法解析请求时可为 `null` |
| `result` | 方法返回值；总是 JSON 对象（可为空对象） |
| `error.code` | 稳定错误码，见下表 |
| `error.message` | 面向人的说明，英文源语言，含字段名与期望值 |
| `error.data` | 可选结构化细节（字段名、期望/实际、限制值） |
| `error.state` | 仅超时错误：`not-run` 或 `may-have-run` |

成功响应同时有 `result`，失败响应同时有 `error`，二者不共存；客户端先看 `error` 是否存在。

## 错误码

| code | 触发 | 客户端可重试 | 连接是否关闭 |
|---|---|---|---|
| `parse_error` | 请求行不是合法 JSON 对象 | 否（先修请求） | 是 |
| `invalid_request` | 缺 `id`/`method`、字段类型错、未知顶层字段 | 否 | 否 |
| `unauthorized` | `token` 缺失或错误 | 否 | 是 |
| `unsupported_protocol` | `protocol` 版本不支持 | 否（先协商） | 否 |
| `unknown_method` | `method` 不在方法表 | 否；用 `version`/`engine.commands` 查 | 否 |
| `invalid_params` | 参数缺失、越界、单位不符、枚举未知 | 否 | 否 |
| `not_found` | 场景未打开、对象路径不存在、文件不存在 | 检查状态后重试 | 否 |
| `conflict` | 名称重复、场景已打开、状态冲突 | 修改参数后重试 | 否 |
| `unsupported` | 功能未实现、平台不支持、无头模式不支持 | 否 | 否 |
| `limit_exceeded` | 超过输入上限（对象数、区间数、渲染尺寸等） | 缩小输入后重试 | 视情况 |
| `busy` | 队列满或资源忙（`state: not-run`） | 是（退避后） | 否 |
| `timeout` | 执行超过 60 s | 依 `state` 决定 | 否 |
| `cancelled` | 请求被取消（断连、作业取消） | 视情况 | 否 |
| `io_error` | 文件读写失败、磁盘满、权限不足 | 修复环境后重试 | 否 |
| `internal` | 内部错误（panic 已被兜底恢复） | 否；附 `message` 供报告 | 否 |
| `consent_required` | AI 未同意或本次请求超出已同意范围 | 否（先 `ai.consent`） | 否 |
| `provider_offline` | provider 不可达、无网络或未配置 key | 是（可先用本地检索） | 否 |
| `rate_limited` | 本地令牌桶或 provider 429 | 是（退避后） | 否 |
| `citation_missing` | 引用无法定位（文档被移动、哈希不匹配、无证据） | 否（先修资料） | 否 |

`unknown_method` 的 `message` 必须提示用 `version` 查看协议版本、用 `engine.commands` 列出可执行命令；这两者不是同一件事：前者是协议方法，后者是命令目录。

## V0.1.0 方法表

所有方法都要求 `token`。"参数"列按 JSON 字段名给出，"返回"列是 `result` 的顶层字段。

| 方法 | 参数 | 返回 | 说明 |
|---|---|---|---|
| `ping` | 无 | `pong`、`serverTimeTai` | 健康检查；不触碰场景 |
| `version` | 无 | `apiVersion`、`appVersion`、`schemaVersion`、`platform`、`eopVersion`、`leapSecondVersion` | 能力与版本协商入口 |
| `engine.execute` | `command`（命令 id）、`params`（对象） | `command`、`result` | 执行任意命令；永不弹对话框；替代把每个命令都做成协议方法 |
| `engine.commands` | `filter`、`enabledOnly` | `commands`（id、label、menu、shortcut、aliases、params、enabled、readOnly） | 命令目录；反映当前 `enabled` 状态 |
| `scenario.new` | 可选 `name` | 场景摘要 | 新建空场景，清空历史。用 `scenario.set` 设置时间 |
| `scenario.load` | `path` | 场景摘要 | 打开 .stkcraft，定位至分析起点 |
| `scenario.save` | `path` | `path`、`bytes`、`schemaVersion` 等 | 保存原生工程 |
| `scenario.info` | 无 | `epochTai`、起止、`durationMinutes`、`minutes` 等 | 读取时段和当前游标 |
| `scenario.set` | 名称、历元、分析时段、中心天体或显示选项 | 更新后的场景摘要 | 一次可撤销的场景编辑 |
| `object.create` | `type`、`name`、`parent`、`props` | `object` | 类型限于 V0.1.0 对象类型；名称重复回 `conflict` |
| `object.list` | `parent`、`type`、`recursive`、`limit` | `objects`、`count` | 列表；`limit` 默认 1,000、上限 10,000 |
| `object.get` | `path` | `object` | 含属性、图形属性、寿命；路径不存在回 `not_found` |
| `object.set` | `path`、`props` | `object` | 局部更新；未给字段保留；校验失败整体不生效 |
| `object.delete` | `path`、`cascade`（默认 false） | `deleted`、`removedObjects` | 有子对象且 `cascade=false` 时回 `conflict` |
| `propagator.compute` | `object`、`propagator`、`start`、`stop`、`step`、`forces` | `ephemeris`（帧、时间范围、采样点数组）、`metadata` | 无头计算；结果只读，不自动写入场景 |
| `timeline.set` | `view` | `count` | 按名称新增或完整替换分轨定义，可撤销。返回当前视图总数 |
| `timeline.list` | 无 | `views` | 按保存顺序返回定义，不触发计算 |
| `timeline.remove` | `name` | `count` | 删除一个视图，可撤销。返回剩余视图数 |
| `timeline.compute` | `name`，可成对传入 `anchorId` 和 `minimumObjects` | `view`、`count`、`tracks`、`intervalReport` | 全部轨重算成功才返回。成对参数增加共用同向端点的 `coincidence`。同一对象不同筛选轨只计一次，含隐藏轨。详见 [MCP](mcp.md)。 |
| `access.compute` | `from`、`to`、`constraints`、`startMinutes`、`stopMinutes`、`stepSeconds`、`toleranceSeconds`、`searchMode` | `count`、`windows`、`stateContext`、`eopSource` | 相对历元的有符号 TAI 分钟。采样缺源时报告失败时刻，不返回窗口 |
| `report.compute` | `type`（`object`/`orbit`/`access`）、`target`、`accessId`、`format` | `report`（id、columns、rows、rowCount） | 在内存生成表格；不写文件 |
| `report.export` | `reportId` 或 `type` 参数、`format`（`txt`/`csv`）、`path` | `path`、`format`、`bytes` | 写文件；失败不留半成品 |
| `time.set` | `minutes` | `minutes` | 设置相对历元的有限 TAI 分钟，允许负值。仅移动游标，分析起止不变 |
| `time.format` | `format` | `timeFormat`、`epoch` 等 | 显示格式可选 iso、utcg、jd、mjd |
| `ui.screenshot` | `path`、`width`、`height` | `path`、`width`、`height`、`analyticBodies` | 按当前场景渲染 PNG；`analyticBodies` 列出与内核天体同框、用解析星历绘制的天体目录 id（没有内核天体时为空），栅格图本身不含文字；按引擎当前时刻（`time.set`）绘制，与应用 `--screenshot`、CLI `render --minutes` 共用同一组检查（`automation::check_headless_world`）；拒绝时回 `screenshot_failed` |
| `ui.render` | `path`、`width`、`height`、`time`、`camera`、`background` | `path`、`pngBase64`（WASM）、`width`、`height` | 无头渲染；不依赖窗口是否可见 |
| `project.inspect` | `includeView` | `scenario`、`objectTree`、`accesses`、`reports`、`viewState`、`warnings` | 一次调用拿到项目全貌，供 Agent 规划下一步 |
| `standards.import` | `path`、`recursive`、`limit`、`tags` | `imported`、`skipped`、`errors`、`libraryVersion` | 导入用户资料（PDF/文本/XML/KVN/JSON Schema）；只读挂载，不改原文件 |
| `standards.list` | `parent`、`type`、`limit`、`cursor` | `documents`、`nextCursor`、`count` | 列出元数据（docId、标题、版本、SHA-256、许可标记、页数） |
| `standards.search` | `query`、`topK`、`filters` | `hits`（docId、score、snippet、page、version、sha256） | 本地倒排 + BM25；不联网、不外发 |
| `standards.get` | `documentId`、`includeText`、`pageFrom`、`pageTo` | `document`、`chunks`、`provenance` | 取元数据；`includeText` 需显式请求，返回截断文本块 |
| `standards.provenance` | `documentId` 或 `reportId` | `refs`（文档号、版本、SHA-256、页码、许可标记） | 生成/校验引用；无法定位回 `citation_missing` |
| `ai.status` | 无 | `enabled`、`consented`、`provider`、`model`、`usage`、`limits` | AI 状态与预算；默认关闭 |
| `ai.consent` | `enabled`、`provider`、`endpoint`、`model`、`scope`、`confirm` | `consent` | 启用/撤销同意；key 不在协议中出现 |
| `ai.ask` | `question`、`context`、`maxTokens` | `answer`、`citations`、`suggestions`、`usage`、`degraded` | 只返回回答与命令建议，不执行命令；非流式 |
| `ai.cancel` | `requestId` | `cancelled` | 取消进行中的提问 |
| `knowledge.status` | 无 | `knowledgeVersion`、`generatedAt`、`counts`（commands/objects/skills/formulas/documents）、`consistent` | 只读知识包状态；与二进制版本不一致时 `consistent: false` |
| `knowledge.list` | `section`（commands/objects/skills/formulas/docs）、`limit`、`cursor` | `entries`、`nextCursor`、`count` | 列出知识包条目的元数据 |
| `knowledge.search` | `query`、`section`、`topK`（≤ 50） | `hits`（kind、id、title、snippet、version）、`stale` | 本地知识包检索；不联网、不外发 |
| `knowledge.get` | `kind`（command/object/skill/formula/doc）、`id` | `entry`（详情、相关链接、版本）、`stale` | 取单个条目；不存在回 `not_found` |
| `mathlib.lookup` | `formulaId` | `formula`（symbol、latex、inputs/outputs、units、assumptions、source、tests、usedBy、limits、version） | 只读公式注册表；不做数值计算 |
| `mathlib.cite` | `formulaId` 或 `reportId` | `citations`（formulaId、source、version） | 生成引用；无出处或 id 不存在回 `citation_missing`/`not_found` |
| `skills.list` | `objectType`、`limit`、`cursor` | `skills`（id、version、objectType、commandCount）、`count` | 只读 skill 清单 |
| `skills.get` | `skillId` 或 `objectType` | `skill`（properties、commands、constraints、examples、docs、formulas） | 只读 skill 详情 |
| `skills.validate` | `skillId`（可选；省略则校验全部） | `valid`、`drift`（字段 diff）、`checkedAt` | 只读校验，不重新生成；漂移回 `valid: false` 与明细 |

**与命令的关系。** 方法表只覆盖会话级操作；具体领域动作（如 `propagator.compute`、`access.compute`）既有显式方法，也能通过 `engine.execute` 以命令 id 调用。两条路径实现同一命令，结果字段一致；显式方法只是更稳定的快捷方式。UI 专属命令（`ui.theme` 等）只能经 `engine.execute` 调用。

**参数类型。** 时间参数接受 ISO 8601 字符串、UTCG 字符串、Unix 秒或 `{"tai": <秒>}`；角度参数单位由字段名后缀决定（`...Deg` 为度，`...Rad` 为弧度）；距离参数一律 km，除字段名带 `Meters`。同一参数多种写法时按最具体的一种校验，冲突回 `invalid_params`。

**命名时间轴视图**

格式 14 的 `timelineViews` 为空时省略，最多 16 个视图。保存视图后需调用 `scenario.save` 落盘。每个视图包含唯一 `name`、1 至 8 条 `tracks`、紧凑轨高开关 `compact`、从 0 起算的选轨 `selected`、缩放指数 `zoomPower`（0 至 12）和视口左端 `left`。视口宽度占场景的 2⁻ᶻ，z 是缩放指数，左端从 0 到 1 减去该宽度。

每轨以 `fromId`、`toId` 指向两个不同对象的工程内编号，另有 `visible`、唯一的 `swatch`（0 至 7）和 `filters`。过滤条件均可省略，包括 `minElevationDeg`、`rangeKm`（最小和最大距离）、`minRangeRateKmS`、`maxRangeRateKmS`、`los`、`coneHalfAngleDeg`、`rectHalfAnglesDeg`（半宽和半高）及 `tracking`。同一有序对象对与相同条件不能重复。重命名不改引用，删除对象会移除关联轨和空视图。

同一 TAI 时刻在地固系计算相对速度沿视线的投影。正数表示远离，负数表示接近，单位 km/s。访问和报告可传 `"constraints":[{"type":"rangeRate","maxKmS":0},"los"]` 筛选接近段，视线遮挡单独指定。下界 `minKmS` 与上界 `maxKmS` 至少给一个，必须有限、非逆序，包含等号。轨道 `filters` 对应用 `minRangeRateKmS`、`maxRangeRateKmS`。零值有效，省略未用的限值。

启用时 `stateContext.access.rangeRatePositive` 为 `receding`。交换端点不改变距离变化率。零斜距时方向未定义。自适应模式可识别相邻样本分别落在带外两侧的情形。固定网格可能漏检，带内折返也可能未被发现。应减小步长复核。容差只限制已检测边界的细化。此量不含光行时或频移模型。

重算包含隐藏轨，按当前场景区间、步长、容差和数据来源自适应求解。每轨最多 10000 个窗口，合计最多 20000 个。逐轨读取 `stateContext` 和 `eopSource`。数据源不可用、任务取消或发布时定义与提交时不一致，均不返回部分结果。

**状态身份与来源**

`object.state` 返回工程内的 `objectId` 和 `epochTai`。`satellite.state` 等价于指定 ICRF 的同一查询。状态查询、`access.compute`、轨道和访问报告及图表的 JSON 回复均包含 `stateContext`。如需复核来源，请将回复和导出文件一同保存。

- `frame`、`origin`、`originNaifId` 和 `timeScale` 标识坐标和时标。`startTai`、`stopTai` 和轨道表的 `sampleTai` 使用自 2000-01-01T00:00:00 UTC 这一瞬间起算的 TAI 整秒 `seconds` 和纳秒余量 `nanoseconds`。采样时刻与行一一对应。请求的原点仍只接受地心。非地球对象的 `bodyfixed` 输出标为 `parent`，附属主 NAIF 编号。
- `sources` 列出单一对象或按 from、to 排列的两个端点。`positionSourceId` 指向传感器挂载点或对象自身。`ownerNaifId` 与显示中心无关。TLE 的 `contentSha256` 对存储的两行各追加一个 LF 后计算，排除名称。OEM 使用已验证的文件字节。轨道根数附 `gmSha256`。状态和报告移除 GM 输入路径，包括原有 `gm_path` 列。
- `inputSha256` 对本版序列化的模型输入计算摘要，涵盖已解析的 TLE 数值和生效的传播器参数。请在同一版本中结合属主、EOP 摘要和加载内核集合摘要核对。后者标识会话中有序的内核输入，无法据此断定某个文件参与了某个样本。`accuracy` 保留 `unverified`。
- `access` 记录规范化的附加约束、以秒计的步长和容差、端点遮罩和传感器指向。跟踪模式附 `boresight.trackingSource`。访问报告或图表只传 `windows` 且未指定 `expectedContextSha256` 时，来源只含 `kind=suppliedWindows` 和 `provenance=unverified`，顶层 `eopSource` 为 `unverified`，不加当前场景的 EOP 注释。对象清单的上下文为空值。

**访问搜索。** `access.compute` 和重算的访问报告、图表接受 `searchMode`，可选 `adaptive`（默认）或 `fixed`。报告的时间键为 `fromMinutes` 和 `toMinutes`。只传外部窗口而不重算时不得指定模式。模式仅对单次请求生效。工程保存以秒计的步长和容差。

- `stateContext.access.search` 包含 `algorithm`、`mode`、`evaluationLimit`、`evaluations`、`subdivisions`、`refinements` 和 `maxProbeGapSeconds`。求值总数含首尾。最大探测间隔在边界细化前统计。探测点之间仍可能漏掉短事件或数据空洞。
- 自适应 `access-v2` 的 `elevationSubdivisions` 是 `subdivisions` 中仅由固定地面端仰角变化率变号触发的次数。旧版自适应结果需重算后再传 `expectedContextSha256`。固定模式保留 `access-v1`。
- `stateContext.access.events` 按窗口顺序提供 `start` 与 `stop`。截断边界的 `cause` 为 `analysisStart` 或 `analysisStop`，宽度为零。若为 `constraints`，用 `lowerMinutes`、`upperMinutes`、`widthSeconds` 对照 `access.toleranceSeconds`，结果采用区间中点。`constraintIndices` 从 0 起指向 `access.constraints`。`failedConditions` 列出 `fromMask`、`toMask`、`fromFov`、`toFov` 或 `degenerate`（端点重合）。记录的是不可见侧所有未通过项，无法由此断定各条件变化的先后。
- 单次最多 64 项附加约束、含细化在内 100 万次求值、每个网格单元 64 层细分、10000 个窗口。预算用尽、时间分辨率不足或采样缺源都使计算失败。详见[搜索设计](mission-analysis-design.md)。

`sensor.pointing` 是只读查询。传入传感器 `name` 和可选的历元后 TAI `minutes`，缺省使用播放头。返回 `epochTai`、`axesModel` 以及地固系无量纲单位向量 `boresight`、`width`、`height`。后两者满足 height × width = boresight。跟踪目标与视轴共线时无需横滚即可判断轴上可见性。跟踪垂直于当地水平面且无方位参考时，`rollDefined=false`，横纵向量均为 null，无法确定的偏轴矩形约束会报错。重合目标没有方向，查询失败。状态和视场仅支持地球属主的这条查询路径。

固定与跟踪使用 `local-az-el-v1`。地球卫星的中心挂载可在 `object.create.sensor` 或 `sensor.set` 中把 `boresight` 设为下表中的模式，省略目标和角度。两者的 `axesModel` 均为 `geocentric-nadir-velocity-v1`。

| 模式 | 位置求导所在系 | 高轴 +X |
|---|---|---|
| `nadirEci` | `icrf` | 惯性速度向垂直于地心半径的平面投影 |
| `nadirEcf` | `ecef` | 地固坐标速度在同一平面的投影，包含地球自转影响 |

视轴 +Z 指向地心，宽轴 +Y 为 +Z × +X。方向归一化。零半径、零速度及径向运动无法定义这套轴。输出向量始终在 ECEF 中表达。检查 `stateContext.pointing.boresight` 中的 `velocityFrame` 和 `velocityTimeScale`（TAI）。两种下视均为计算模型，不代表实测姿态。固定仰角 −90° 沿当地椭球法线向下。修改后须重算窗口。

`stateContext.pointing` 标明视场与指向输入，`sources[0]` 标明传感器和挂载位置来源，跟踪时 `sources[1]` 标明目标，含实际 OEM 样本依据。方位从北向东，固定正下视也用给定方位定宽度轴。指向查询不判断遮挡和站址限制。使用 `access.compute` 计算窗口。含传感器或显式矩形的旧访问摘要须重算。

**笛卡尔轨迹。**

只读 `propagate.track` 通过 `sampleSeconds` 选择位置与速度序列。适用于地球上的站点和目标、地球中心 OEM、TLE 及其中心挂载传感器。省略边界时使用场景分析时段。要检查分轨的一段窗口，把 `windows[i].startMinutes` 和 `endMinutes` 分别传给 `fromMinutes` 和 `toMinutes`。两个边界都是相对场景历元的有符号 TAI 分钟。请求不会移动回放游标。

```json
{"name":"ISS","frame":"ecef","fromMinutes":233,"toMinutes":251,"sampleSeconds":37}
```

- 采用地心原点，默认 `icrf`，也可指定 `j2000`、`gcrf`、`ecef`、`itrf`、`fixed`、`tod`、`mod`、`teme`。每个点返回 `minutes`、精确 `epochTai`、`positionKm` 与 `velocityKmS`。速度是所选坐标系中位置对 TAI 秒的导数。显示单位不影响这两个向量。
- 与 `report.preview` 的 `orbit` 共用网格。允许 1 纳秒至 86400 秒步长，正跨度最多 7 天，两端计入 10000 点上限。STKCraft 保留不足一步的尾段，示例得到 31 点，最后一步为 7 秒。拼接时按 `epochTai` 去掉重复端点。无法精确表示默认边界、时刻不递增或数据缺失时整次失败。
- 检查 `stateContext.track`、`sources` 和 `dailyEop`。每个 OEM 点的 `oemSample` 记录从零开始的段号、窗口起点、长度以及插值来源。单节点表示直接取样。未声明插值且未明确选择模型时，连续轨迹会失败，即使步长恰好落在节点上。
- 兼容模式只传 `name` 和可选的 `minutes`、`step`，后二者均为 TAI 分钟。它从场景历元开始按显示单位给出 ICRF 位置，末步不补齐，见 `stateContext.track.lastSampleMinutes` 和 `positionUnit`。两种参数不能混用。

**计算结果的 EOP 来源。** `satellite.state`、`object.state`、`object.subpoint`、`access.compute`、`report.generate` 与 `report.chart` 的回复带有 `eopSource`：`provided` 表示场景已用 `eop.set` 设置 EOP；`zero_default` 表示地球自转相关结果按 UT1-UTC = 0、无极移计算（精度未验证）。`propagate.track` 的回复包含 `points`、`stateContext` 与 `eopSource`，`ui.screenshot` 的回复也带 `eopSource`。除下述 AER 外，未设置 EOP 时，`report.generate` 的内容另含一行 `EOP: zero_default (UT1-UTC = 0, no polar motion; accuracy unverified)`：TXT 在标题下一行，CSV 作为首行 `# ` 注释；`report.chart` 把它写入标题。

**访问区间。** `report.generate`、`report.chart` 的 `kind: "access"` 使用 `fromMinutes`、`toMinutes` 指定相对场景历元的 TAI 分钟。缺省边界取对应场景边界。区间必须有序、时长为正、互不重叠、完全位于范围内。可首尾相接。窗口和缺口的起止时刻必须能在 TAI 纳秒上区分。

- 重新求解时提供 `from`、`to` 和需要的搜索参数。可传 `expectedContextSha256` 核对上次 `access.compute` 的 `stateContext.access.contextSha256`。同时传入 `windows` 时，重算结果必须和所有原始端点及顺序完全匹配。摘要不符或端点改变时不写入文件。原生选轨报告按此方式重算。
- 仅传 `windows` 时不求解。每项只含 `startMinutes` 和 `endMinutes`（兼容别名 `start`、`end`），不得附带对象对、约束、搜索步长、模式或容差。最多 10000 行。此模式的来源和 EOP 均未验证。范围用于解释补集，不证明范围内没有遗漏。
- 以 `intervalSummary.accessNs`、`gapNs`、`spanNs` 的十进制整数字符串为准。逐窗时长来自分别量化的起止时刻。表摘要同时绑定精确总量与 `access.interval.accumulate` 的证明输入摘要，外部提供的窗口仍然没有求解证据。旧摘要需重算。
- `samples` 是数值报告行，包含从 1 起的 `window` 及 `startMinutes`、`endMinutes`、`durationMinutes`。CSV 和 TXT 增加以 `# access-intervals-tai-v2` 开头的元数据。CSV 解析前跳过井号开头的行。两个命令均提供 `intervalSummary`，包括完整范围、历元、`accessSeconds`、`gapCount`、`gapSeconds`、`source` 和 `tableSha256`。表摘要绑定版本、历元、范围、来源类别、求解摘要（或空值）和有序数值行。它用于比对同一表，不能证明物理精度。
- SVG、PNG 共用两条轨和整段横轴。上轨为窗口，下轨为补集。图幅宽 320–4096、高 200–4096 像素。刻度过近时改以起点为零的 TAI 秒，标题标注参考时刻（自 2000-01-01 00:00 UTC 起的 TAI 秒数和纳秒余量）。极短区间以实际矢量宽度保存，光栅覆盖占用的像素。无窗口可导出空报告，图表返回错误。

**轨道状态。** 对 `report.generate` 或 `report.chart` 传 `kind: "orbit"` 和 `target`。可选 `fromMinutes`、`toMinutes` 是相对场景历元的有符号 TAI 分钟。默认十等分。传 `sampleSeconds` 时按起点加序号乘秒间隔求时刻，另保留精确终点。如果最后一个常规样点和终点对应同一 TAI 纳秒，只保留终点。最小间隔 1 ns，总行数最多 10000。不能分辨的时刻、没有持续覆盖的星历、访问专用参数均会被拒绝。

- `samples` 数组的每行含 `minutes`、`positionKm` 和 `velocityKmS`。两个向量均按地心 ICRF 的 X、Y、Z 排列。`rows` 保留字符串列，十进制长度可变。显式步长 TXT 和 CSV 增加 `# orbit-icrf-v1` 元数据，顺序在原零 EOP 提示之后。省略步长保留原表头顺序。
- 两种请求返回 `stateContext.sampleTai` 和 `stateContext.orbit`。后者包括历元、范围、网格、步长、单位和上下文摘要。同一采样任务切换图表分量时摘要不变。它用于核对输入与时间网格，不能证明计算正确。
- 仅轨道图表可选 `series` 为 `position`（默认）或 `velocity`。要求 `path` 和 `format`（svg 或 png），宽 320–4096、高 200–4096 像素。若分钟刻度会重叠，标出精确 TAI 起点并以距起点的秒数作图。需要保存自定义 GM 来源的根数模型仍拒绝生成图表。见[验收](superpowers/plans/2026-12-21-mission-foundations.md#p2g-轨道报告验收)。

**地面站 AER。** `report.generate` 和 `report.chart` 可用 `kind: "aer"`。传有向的 `from`、`to`，可指定 `fromMinutes`、`toMinutes` 及访问条件、搜索模式、步长和细化容差。仅支持以地球设施、地面目标或其挂载传感器为观测端。两个命令都重算访问，拒绝 `target` 和外来 `windows`。可用 `expectedContextSha256` 核对 `stateContext.access.contextSha256`，该摘要只标识访问输入。另核对 `stateContext.aer` 中的历元、算法和采样条件。

- `sampleSeconds` 默认 60，须为不小于 10⁻⁹ 的有限秒数。每个窗口从起点开始，保留精确终点。几何和速率采样保留首尾。若无内部网格点，补取 TAI 中点。三个时刻无法区分则失败。检查 `stateContext.aer.minimumSamplesPerWindow`（3）。中点未必是峰值。全表最多 10000 行。相邻时刻不可分辨或超出预算时返回错误。
- 数值报告返回 `samples`，每行含从 1 开始的 `window`、相对历元的 TAI 分钟 `minutes`、自北向东的 `azimuthDeg`、`elevationDeg` 和 `rangeKm`。竖直方向的方位角为 null，文本留空。TXT 和 CSV 以 `#` 行记录模型与来源，零 EOP 时警告在首行。无窗口时返回空表。机器读取用原始样点。
- 图表需 `path` 和 `format`（svg 或 png），要求非空表，宽 640–4096、高 384–4096 像素。标题注明 EOP 和精度状态。仅有同一时刻的几何投影，未做折射、光行时或光行差改正。见 [AER 验收](superpowers/plans/2026-12-21-mission-foundations.md#p2f-aer-验收)。

**报告依赖。** `report.generate` 与 `report.chart` 的轨道报告在任何内部样本之前于首尾报告时刻解析目标：端点失败返回 "report dependency unavailable at the {start|stop} bound (M min): …"，两端通过后区间内部失败返回 "report dependency unavailable inside the interval at M min: …"，都保留原因文本，不返回部分报告。对象清单报告不解析状态。`kind=object` 仅支持 `report.generate` 的 TXT 与 CSV，`report.chart` 在写入前报错。

**SPK 航天器状态。** `object.state` 与 `satellite.state`、`object.subpoint`、访问和报告一样，在所有坐标系中拒绝 SPK 卫星及其上的传感器（"SPK mission state unavailable until coordinate-scale-aware source provenance is implemented"，传感器为 "SPK sensor state …"）。`origin` 只接受 `geocentric`，`ssb` 与 `heliocentric` 对所有对象返回 `invalid_params`。原始内核状态用 `kernel.state`：参数 `target`、`center`（默认 0）与 `et`（TDB 秒），回复 `x,y,z,vx,vy,vz`（速度按 TDB 时间率，`velocityTimeScale: TDB`）、`coordinateConvention: unverified` 与所用内核。

**内核加载与校验。** `kernel.load` 参数为 `path`、可选 `sha256`（64 位十六进制）与可选 `expectedKind`（`spk` 或 `non-spk`）。SPK 与 LSK 必须给出 `sha256`，加载时按同一个打开的文件校验，缺少时返回 "SPK requires an explicit SHA-256" / "LSK requires an explicit SHA-256"，不一致时返回完整性错误，已加载内核不变。文本 PCK、FK 与元内核的 `sha256` 可选，给出时必须一致；二进制 PCK 与 CK 不接受 `sha256`。`expectedKind: non-spk` 遇到 SPK 内容时以同一 "SPK requires an explicit SHA-256" 拒绝，界面据此提示改用手动 SPK 字段；`expectedKind: spk` 遇到非 SPK 内容时拒绝。元内核只解析，不加载它列出的子内核。引擎持有的每个 SPK 都已校验；状态查询、宿主来源与段列表在遇到没有校验标识的 SPK 时一律以 "loaded SPK has no verified SHA-256" 拒绝，不会报告没有标识的来源。

**内核集合标识。** `kernel.list` 接受可选布尔值 `summary`。为真时每项仅含类型、加载来源、内容摘要和字节数。`priorityOrder` 为 `low-to-high`。`loadedKernelSetSha256` 对应引擎场景修订中的有序类型、来源和内容摘要序列，路径不参与。引擎默认详细结果仍含分段与本地路径。`kernel.state` 可传入 64 位十六进制 `expectedKernelSetSha256`，不符时在求值前返回 `stale_analysis`。校验成功的结果含匹配摘要，省略来源路径。MCP 在两种命令的所有模式下均过滤来源路径。

**SPK 输入坐标轴。** `kernel.list` 详细结果中的 SPK、`kernel.state` 的 `kernels` 和 `kernel.trajectory` 的 `samples[].sources` 均返回 `frame1Axes`（`icrf` 或 `j2000`）。该字段仅说明输入框架编号 1 的解释方式。输出轴仍为 ICRF，速度按 TDB 秒计，`coordinateConvention` 不变。详见[坐标系说明](coordinate-systems.md#j2000-and-icrf-frame-bias)。

**SPK 轨迹（`kernel.trajectory`）。** 参数为 `target`、可选 `center`（默认 0）、`startEt`、`stopEt` 与 `stepSeconds`（TDB 秒，最多 10000 个样本）。`samples` 的每一项带 `covered`：为 `true` 时含 `x`、`y`、`z`、`vx`、`vy`、`vz` 与 `sources`，为 `false` 时只有 `et`，表示该时刻没有 SPK 路径。两个已覆盖样本之间有覆盖空洞时（在相邻段边界之间各探测一次，最多 10000 次），空洞内插入一个 `covered: false` 项，使用者不应跨它连线；不同内核之间的连续交接不算空洞。`gaps` 为未覆盖项数，`count` 为全部项数。所有样本都未覆盖时返回 "every sample from startEt to stopEt is outside the SPK state coverage"。DEBUG 跟踪 `engine::kernel_trajectory` 记录 NAIF id、时间范围、项数、空洞数、探测数与结果类别，不记录路径。

**分析时段。** `scenario.set` 可在一次操作中设置参考历元与时段。选择一种起止表示，也可用正数 `duration` 替代相应终点，单位为 TAI 分钟。显式时段须严格递增，不能同时给出终点和时长。禁止混合表示和重复的时长或历元别名。

| 起点 | 终点 | 输入 |
|---|---|---|
| `startUtc` | `stopUtc` | UTC 字符串，形如 `2026-12-18T15:53:00Z`，小数秒最多九位。只接受闰秒表内的正闰秒 |
| `startTai` | `stopTai` | 精确对象 `{seconds, nanoseconds}`，相对于 2000-01-01T00:00:00Z 的连续 TAI 秒和非负纳秒余数 |
| `startMinutes` | `stopMinutes` | 相对本次设置后历元的有符号 TAI 分钟，浮点输入取整到纳秒 |

`scenario.info` 与修改结果给出三种表示。UTC 不可用时相应值为 null。精确时间以 TAI 为准。显式时段若经浮点分钟往返后改变纳秒值，需选择更近的参考历元。失败保留原场景、游标和历史。显式设置后游标移到起点，撤销或重做改变起止时刻时也按恢复后的起点定位。原有仅改历元操作保留绝对起止时刻并归零游标。仅给时长从已有起点计算，仍接受零时长。

回放标记是会话状态。时间轴的“用选区设置分析时段”将两端填入编辑器，保存才调用 `scenario.set`。保存的轨道定义保留，原计算结果失效。重算前检查星历及地球定向覆盖。修改时段不会扩展源数据。

**中心天体与项目文件版本。** `body.set`（`body` 或 `centralBody`）与 `scenario.set` 的 `centralBody` 接受 32 个类型化天体中的任意一个（目录 id，忽略大小写与首尾空白，如 `mars`、`titan`、`charon`），其他名称返回 `invalid_params` 且不改场景；显示中心天体不改变状态回复中的 `body`/`parentBody`。本版仅读写格式 14。拒绝更早及过高版本，保留源文件与当前项目。旧工程请保留原件，使用匹配版本打开副本。本版不自动升级。

**格式 14 的对象身份。** `object.list` 和 `object.info` 为每个对象返回 `objectId`，传感器另有 `parentId`，跟踪模式还有 `boresight.targetId`。命令仍按名称输入。`object.remove` 返回与 `removed` 顺序一致的 `removedIds`。`object.delete` 返回被请求对象的 `deletedId`。显示状态仅在当前会话有效，撤销和重做时跟随 ID。

原生文件中，每个对象保存一个正的 32 位无符号整数编号，引用只写 ID。`lastObjectId` 记录已分配过的最大编号，含已删除、已撤销的编号。零表示从未分配。编号耗尽时拒绝新建。ID 只对当前工程的这段历史有效，切换工程或打开较早副本后应重新读取列表，不可跨工程比对编号。

**OEM 星历导入（`object.import.oem`、`oem.reverify`）**

- 提供本地 `path`，可附 `name` 和预期 `sha256`。名称默认取 OBJECT_NAME，冲突时加序号。只读 UTF-8 普通文件，最大 8 MiB。先核对原始字节，再按内容识别 KVN 或无命名空间的 XML 子集，支持 OEM 2.0、3.0。无网络下载。失败时场景不变。成功添加卫星，场景起止时间不变。
- 文件缺少方法和阶数时，默认仅能查询精确样本。可在导入时明确提供 `"missingInterpolation":{"method":"HERMITE","degree":3}`。它只作用于两项均缺的段。声明不完整、选择未用到、阶数不合法都会报错。其他方法见[星历求值](coordinate-systems.md#ccsds-oem-星历求值)。桌面文件选择器默认不补值。
- 返回 `object`、`path`、`sha256`、`integrity`、`sourceKind`、`center`、`timeSystem`、`frame`、`encoding`、`oemVersion`、`missingInterpolation`、`coverage`、`segments` 和 `warnings`。每段给出源坐标系、状态数、起止和可用 TAI 边界、方法、阶数、点数及 `methodSource`（`file`、`user` 或 `samplesOnly`）。仅样本时阶数为 null。总区间是外包范围，不能据此推断连续性。
- `object.info` 返回 `orbitType=oem` 和省略目录的来源信息。`object.state` 的 `stateContext.sources[]` 分别给出原件 `contentSha256` 和含策略的 `inputSha256`。`oemSample` 说明实际段号、窗口首行（均从零开始）、窗口长度、模型和是否用户指定。精确节点窗口长度为 1。远离场景历元时浮点分钟可能无法精确指定纳秒节点，可将 `scenario.set` 的 `epoch` 设为精确 TAI 秒及纳秒，再查 `minutes=0`。
- 工程格式 14 保存规范路径、摘要、覆盖、段数及可选策略，不嵌入原件。每场景最多 16 个不同来源身份。打开、撤销、重做与 `oem.reverify` 重新校验，后者按卫星返回 `sources[].status`（`verified` 或带原因的 `unavailable`）。文件被改动后须主动重新校验，原件缺失时不改用其他模型。工程保存和报告、图表、场景 PNG 导出会检查目标，拒绝覆盖当前引用的原件及摘要相同的文件。
- 连续访问、轨道报告、轨道图表和轨迹请求须覆盖整个指定时段，不能跨缺口或依赖仅有样本的段。检查包括传感器跟踪的第三个对象。越界报 `outside OEM coverage`，段间空档报 `no OEM data between segments`。OEM 星载传感器采用中心挂载，保留独立的 `objectId`。挂载卫星提供 `positionSourceId`、位置、速度、属主和插值依据。`object.state` 和轨道报告只查位置状态，不需要计算指向。连续分析核对挂载卫星的可用区段，访问计算还核对跟踪目标。即使网格全部命中有效节点，也不能跨过不支持的区间。

**GM 绑定状态。** `scenario.info` 的 `gmBindings[].status` 为 `content matched; user-supplied source; revalidated before use`、`unverified: <原因>`，或在界面应用进程内后台校验尚未完成时为 `pending background PCK verification`。界面应用启动的控制通道与界面共用后台校验结果：校验完成前，轨道根数卫星的状态、访问与报告请求返回同样的 pending 错误；TLE 卫星不受影响。无界面的 CLI 与 MCP 每次同步校验。

### standards.* 与 ai.* 方法契约

这两组方法在 apiVersion 2 引入；standards.import 与 standards.search 只读本地资料库，ai.* 默认关闭、必须同意、只返回建议。

| 方法 | 参数细节 | 返回细节 | 语义 |
|---|---|---|---|
| standards.import | path（绝对路径，目录或单文件）；recursive（默认 true）；limit（单次 ≤ 200 个文件、≤ 512 MiB）；tags | imported（已索引数）；skipped（[{path, reason}]）；errors；libraryVersion；durationMs | 只读挂载、不改原文件；扫描件回 textLayer:"none" 并跳过；超限回 invalid_params 并提示分批 |
| standards.list | type（pdf/text/xml/kvn/json）；tags；limit（≤ 200，默认 50）；cursor | documents（docId、title、docNumber、version、format、bytes、pages、sha256、license、textLayer、importedAt）；nextCursor；count | 只返回元数据，不返回正文 |
| standards.search | query（≤ 512 字符）；topK（≤ 20，默认 8）；filters（type/docNumber/version/license） | hits（docId、score、snippet ≤ 512 字符、page、version、sha256）；tookMs | 本地倒排 + BM25；不外发、不联网 |
| standards.get | documentId；includeText（默认 false）；pageFrom/pageTo | document（元数据）；chunks（[{page, text}]，总 ≤ 64 KiB）；provenance | includeText 需显式请求；文本按页截断并标注 |
| standards.provenance | documentId 或 reportId | refs（[{documentId, docNumber, version, page, sha256, license}]） | 生成/校验引用；哈希不匹配回 citation_missing，条目不存在回 not_found |
| ai.status | 无 | enabled、consented、provider、endpointHost、model、usage（requestsToday、tokensMonth、costEstimate）、limits、lastError | 不返回 key、不返回完整端点路径 |
| ai.consent | enabled；provider；endpoint；model；scope（sceneSummary、librarySnippets、maxSnippets ≤ 8）；confirm（必须 true） | consent（granted、scope、since、provider、model） | 启用/撤销同意；不接受 key；未 confirm 回 invalid_params |
| ai.ask | question（1–4,000 字符）；context（includeScene、documentIds ≤ 16、topK ≤ 8）；maxTokens（≤ 2,000）；requestId（客户端生成，可选） | answer（≤ 32 KiB）；citations（[{documentId, docNumber, version, page, sha256, title}]）；suggestions（[{command, params, reason, citations}]）；usage；degraded | 非流式；只返回回答与建议，不执行命令；未同意回 consent_required |
| ai.cancel | requestId | cancelled（布尔） | 取消另一连接上正在进行的 ai.ask；取消后 ask 回 cancelled |

规则：ai.ask 的 suggestions 只是数据，客户端必须让用户确认后用 engine.execute 执行；AI 不写场景、不下载、不访问其他服务。ai.ask 未配置 key 或网络失败回 provider_offline，data.localHits 给出本地检索结果供降级展示。key 只在本机设置（settings 0600 或环境变量），任何协议方法都不接受、不返回、不回显 key。

### knowledge.* / mathlib.* / skills.* 方法契约

这三组方法同样是 apiVersion 2 的纯增量，全部**只读**：不写场景、不写资料库、不重新生成知识包或 skills，也不触发网络。它们让 Agent 在不启用 AI 的情况下先读懂系统。

| 方法 | 参数细节 | 返回细节 | 语义 |
|---|---|---|---|
| knowledge.status | 无 | knowledgeVersion、generatedAt、counts（commands/objects/skills/formulas/documents）、consistent | 与当前二进制版本不一致时 consistent 为 false；不影响读取，但结果标 stale |
| knowledge.list | section（commands/objects/skills/formulas/docs）；limit（≤ 200，默认 50）；cursor | entries（kind、id、title、version）、nextCursor、count | 只列元数据，不返回大段文本 |
| knowledge.search | query（≤ 512 字符）；section（可选）；topK（≤ 50，默认 10） | hits（kind、id、title、snippet ≤ 512 字符、version）、stale | 知识包本地索引；不联网、不外发 |
| knowledge.get | kind（command/object/skill/formula/doc）；id | entry（详情、相关链接、version、stale） | 条目不存在回 not_found；不做隐式生成 |
| mathlib.lookup | formulaId | formula（symbol、latex、inputs/outputs、units、assumptions、source、tests、usedBy、limits、version） | 只读 FormulaSpec；不执行公式、不做数值计算 |
| mathlib.cite | formulaId 或 reportId | citations（formulaId、source、version） | 生成引用文本；无出处回 citation_missing，id 不存在回 not_found |
| skills.list | objectType（可选）；limit（≤ 100）；cursor | skills（id、version、objectType、commandCount）、count | 只读清单 |
| skills.get | skillId 或 objectType | skill（properties、commands、constraints、examples、docs、formulas）、version | 只读详情；skill 不存在回 not_found |
| skills.validate | skillId（可选；省略则全部） | valid、drift（[{field, expected, actual}]）、checkedAt | 只读一致性校验；漂移只报告，不修复 |

规则：AI 默认关闭与 consent 规则不变，这些方法不需要 key、不需要同意；它们的结果可作为 AI 回答的输入，但 AI 关闭时人类与 CLI/MCP 同样可以调用。knowledge 的 stale 结果必须在客户端显示警告，不能当作与当前版本一致。

## 请求生命周期与并发

一次请求的处理顺序是固定的，便于客户端推理：

1. **解析。** 读一行、按 UTF-8 解码、按 JSON 解析；不是对象或缺 `method` 时回 `parse_error` 或 `invalid_request`。
2. **认证。** 校验 `token`；失败回 `unauthorized` 并关闭连接。
3. **分发。** 按 `method` 查方法表；未知方法回 `unknown_method`，`message` 提示 `version` 与 `engine.commands`。
4. **校验。** 按方法的参数 schema 校验类型、范围、单位与互斥字段；未知字段回 `invalid_params`，不猜测意图。
5. **执行。** 调用引擎；修改场景的命令在引擎的单写者锁内完成，只读命令可并发。命令要么整体生效，要么整体不生效，不留半更新状态。
6. **返回与审计。** 写 `result` 或 `error`，随后追加审计日志；响应写入失败（客户端已断开）不影响已完成的命令。

**并发语义。** 不同连接之间互不阻塞；同一连接内串行。一次会话内的写命令按到达顺序执行，因此两个客户端同时改同一个对象时，后者看到前者已提交的状态，而不是基于旧快照合并。只读方法（`ping`、`version`、`scenario.info`、`project.inspect`）与写命令可并行，但读到的是一致快照。

**长任务。** V0.1.0 的控制通道没有异步作业接口与进度通知：请求必须在 60 s 内完成，超时回 `timeout` 并取消。长时间传播、超大访问集合与高分辨率渲染应改用 CLI 脚本或无头 MCP（没有 60 s 上限），或者拆成较小的 `propagator.compute` 分段。异步作业查询与进度事件列为 V0.2 的协议扩展，届时以新增方法实现，不改变现有方法的语义。

**断开连接。** 客户端断开时，该连接上正在执行的计算被协作取消；已提交的命令不回滚（命令级原子，不是会话级事务），场景保持最后一次成功提交的状态。重连后应先用 `scenario.info` 或 `project.inspect` 确认状态，再决定是否补发。

**幂等性。** `ping`、`version`、`scenario.info`、`project.inspect`、`object.get`、`object.list` 是只读且幂等的；`object.create`、`scenario.save`、`report.export` 等写方法不保证幂等，重试前应按超时 `state` 判断，避免重复创建或覆盖。

### 本机分析命令的现有行为（0.1.116）

以下规则适用于直接调用 `propagate.track`、`access.compute`、`timeline.compute`、`report.preview`、`report.generate` 和 `report.chart`。本节优先于上面的并发设计目标。

- 在同一个引擎上，原生面板、本机控制通道和 [MCP 任务](mcp.md#后台分析任务)共用一个后台任务名额。每个引擎最多一个，没有等待队列。第二个请求返回 `analysis_busy`。同一连接内保持顺序。可用另一条已认证的连接查询状态或编辑场景。
- 计算使用提交时的场景、内核、EOP 及已验证来源。锁外执行原命令和文件暂存。发布时核对同一会话和修订，变化后返回 `stale_analysis`。如果原始命令校验或计算失败，继续返回 `command_failed`。后台执行故障返回 `analysis_worker`。
- 保持请求方向打开直至收到响应。每次状态和宿主来源求值前检查 60 秒预算，每 256 次调用探测一次连接。发布前再次检查两者。检测到对端 EOF（含关闭写端）或连接异常则停止发布，服务端记为 `analysis_cancelled`。超出预算为 `timeout`。检查点之间的单次求值、磁盘操作或编码可能超时才返回。流水线上尚未读取的数据可能推迟 EOF 检测。连接关闭后可能收不到错误响应。
- CSV、TXT、SVG 和 PNG 先在目标目录内暂存。提交任务与发布时比较目标存在性、文件类型、长度和时间戳，发现变化则拒绝发布。为新路径创建硬链接，已存在的普通可写文件用改名替换。目录和文件系统须支持相应操作。元数据相同的外部替换及检查后发生的外部竞争仍可能漏检。替换会改变文件身份，现有权限或硬链接关系不保证保留。未提交时尽力清理暂存件。断线不能撤销已经提交的文件，重试前先检查结果。
- 连接上的 `id` 只用于关联请求与回复。重连不重放结果，也不自动重试。普通 CLI 和 MCP 仍同步执行。此处没有持久任务、跨进程恢复或远程服务。

## 示例

以下示例用 `<token>` 代表从 token 文件读到的值；实际请求每行一个 JSON、行内不含换行。

**1. 建场景。** 请求：

```json
{"id": 1, "token": "<token>", "method": "scenario.new", "params": {"name": "demo", "epoch": "2026-11-08T00:00:00Z", "start": "2026-11-08T00:00:00Z", "stop": "2026-11-09T00:00:00Z", "step": 60}}
```

响应：

```json
{"id": 1, "result": {"scenario": {"name": "demo", "centralBody": "Earth", "start": "2026-11-08T00:00:00.000Z", "stop": "2026-11-09T00:00:00.000Z", "step": 60.0, "objectCount": 0}}}
```

**2. 建卫星（TLE）。** 请求：

```json
{"id": 2, "token": "<token>", "method": "object.create", "params": {"type": "satellite", "name": "Sat1", "props": {"propagator": "SGP4", "tle": ["1 25544U 98067A   26200.50000000  .00016717  00000-0  30777-3 0  9993", "2 25544  51.6400 208.9163 0006700  30.0000 330.0000 15.49800000400000"]}}}
```

响应：

```json
{"id": 2, "result": {"object": {"path": "Scenario/Sat1", "type": "satellite", "id": "6f1c2a90-3f5a-4a3f-9a0e-1b2c3d4e5f60", "props": {"propagator": "SGP4", "epoch": "2026-07-19T12:00:00.000Z", "tleChecksum": "valid"}}}}
```

**3. 计算内置场景的访问窗口。** 在已加载 `scenario.demo` 的会话中，取历史示例中的五分钟。

```json
{"id":3,"token":"<token>","method":"access.compute","params":{"from":"Goldstone","to":"ISS (ZARYA)","constraints":[{"type":"minElevation","minElevationDeg":10}],"startMinutes":1950,"stopMinutes":1955,"stepSeconds":300,"toleranceSeconds":0.05,"searchMode":"adaptive"}}
```

在此 TLE 和零值 EOP 下，`access-v2` 返回一个窗口。读取 `windows[0].startMinutes` 和 `windows[0].endMinutes`。两个边界都指向第 0 项约束。固定模式在这五分钟内没有内部网格点，返回零窗口。

**4. 截图。** 请求：

```json
{"id": 4, "token": "<token>", "method": "ui.screenshot", "params": {"path": "C:/tmp/stkcraft-3d.png", "format": "png"}}
```

响应：

```json
{"id": 4, "result": {"path": "C:/tmp/stkcraft-3d.png", "width": 1600, "height": 900, "bytes": 842113}}
```

**5. 一次调用拿全貌。** 请求：

```json
{"id": 5, "token": "<token>", "method": "project.inspect", "params": {"includeView": true}}
```

响应（节选）：

```json
{"id": 5, "result": {"scenario": {"name": "demo", "dirty": true, "start": "2026-11-08T00:00:00.000Z", "stop": "2026-11-09T00:00:00.000Z"}, "objectTree": [{"path": "Scenario/Sat1", "type": "satellite", "children": []}, {"path": "Scenario/Facility1", "type": "facility", "children": []}], "accesses": [{"id": "acc-0001", "from": "Scenario/Facility1", "to": "Scenario/Sat1", "intervalCount": 5}], "warnings": []}}
```

错误示例（参数越界）：

```json
{"id": 6, "error": {"code": "invalid_params", "message": "params.constraints.minElevationDeg: expected number in [-90, 90], got 100", "data": {"param": "minElevationDeg", "expected": "[-90, 90]", "got": 100}}}
```

**6. 导入资料并检索。** 请求：

```json
{"id": 7, "token": "<token>", "method": "standards.import", "params": {"path": "/home/user/standards", "recursive": true, "tags": ["ccsds"]}}
```

响应：

```json
{"id": 7, "result": {"imported": 42, "skipped": [{"path": "scan.pdf", "reason": "no-text-layer"}], "errors": [], "libraryVersion": 3, "durationMs": 5140}}
```

```json
{"id": 8, "token": "<token>", "method": "standards.search", "params": {"query": "502.0-B-3 ephemeris message", "topK": 3}}
```

```json
{"id": 8, "result": {"hits": [{"docId": "doc-0007", "score": 12.4, "snippet": "OEM ...", "page": 41, "version": "3", "sha256": "ab12cd34ef56"}], "tookMs": 23}}
```

**7. AI 状态、同意与提问。** 请求：

```json
{"id": 9, "token": "<token>", "method": "ai.status", "params": {}}
```

```json
{"id": 9, "result": {"enabled": false, "consented": false, "provider": "deepseek", "model": "deepseek-chat", "usage": {"requestsToday": 0, "tokensMonth": 0, "costEstimate": 0}, "lastError": null}}
```

```json
{"id": 10, "token": "<token>", "method": "ai.consent", "params": {"enabled": true, "provider": "deepseek", "endpoint": "https://api.deepseek.com", "model": "deepseek-chat", "scope": {"sceneSummary": true, "librarySnippets": true, "maxSnippets": 8}, "confirm": true}}
```

```json
{"id": 10, "result": {"consent": {"granted": true, "scope": {"sceneSummary": true, "librarySnippets": true, "maxSnippets": 8}, "since": "2026-11-08T05:00:00Z", "provider": "deepseek", "model": "deepseek-chat"}}}
```

```json
{"id": 11, "token": "<token>", "method": "ai.ask", "params": {"requestId": "q-11", "question": "OEM 的时间标签用哪个时间系统？", "context": {"includeScene": false, "topK": 4}, "maxTokens": 800}}
```

响应（节选；suggestions 不执行）：

```json
{"id": 11, "result": {"answer": "OEM 使用 CCSDS 时间码……", "citations": [{"documentId": "doc-0007", "docNumber": "502.0-B-3", "version": "3", "page": 41, "sha256": "ab12cd34ef56", "title": "Orbit Data Messages"}], "suggestions": [{"command": "report.export", "params": {"type": "orbit", "format": "csv"}, "reason": "把星历导出为表格以便核对", "citations": ["doc-0007"]}], "usage": {"promptTokens": 2100, "completionTokens": 180, "costEstimate": 0.0021}, "degraded": null}}
```

**8. 取消提问。** 另一连接可发送：

```json
{"id": 12, "token": "<token>", "method": "ai.cancel", "params": {"requestId": "q-11"}}
```

```json
{"id": 12, "result": {"cancelled": true}}
```

**9. 读知识包。** 请求：

```json
{"id": 13, "token": "<token>", "method": "knowledge.status", "params": {}}
```

```json
{"id": 13, "result": {"knowledgeVersion": "2026.11.1", "generatedAt": "2026-11-08T04:00:00Z", "counts": {"commands": 96, "objects": 12, "skills": 12, "formulas": 148, "documents": 244}, "consistent": true}}
```

```json
{"id": 14, "token": "<token>", "method": "knowledge.search", "params": {"query": "satellite attitude", "section": "skills", "topK": 5}}
```

```json
{"id": 14, "result": {"hits": [{"kind": "skill", "id": "satellite", "title": "Satellite skill", "snippet": "properties: attitude ...", "version": "1"}], "stale": false}}
```

**10. 查公式出处。** 请求：

```json
{"id": 15, "token": "<token>", "method": "mathlib.lookup", "params": {"formulaId": "astro.sgp4.initl"}}
```

```json
{"id": 15, "result": {"formula": {"id": "astro.sgp4.initl", "symbol": "n0 = sqrt(mu/a^3)", "source": "Vallado 2006, §...", "tests": ["sgp4-test-set"], "usedBy": ["astro"], "version": "1"}}}
```

```json
{"id": 16, "token": "<token>", "method": "mathlib.cite", "params": {"formulaId": "astro.sgp4.initl"}}
```

```json
{"id": 16, "result": {"citations": [{"formulaId": "astro.sgp4.initl", "source": "Vallado 2006, §...", "version": "1"}]}}
```

**11. 按对象查 skill。** 请求：

```json
{"id": 17, "token": "<token>", "method": "skills.get", "params": {"objectType": "Satellite"}}
```

```json
{"id": 17, "result": {"skill": {"id": "satellite", "version": "1", "objectType": "Satellite", "commands": ["object.create", "propagate.compute"], "formulas": ["astro.sgp4.initl"]}, "version": "1"}}
```

```json
{"id": 18, "token": "<token>", "method": "skills.validate", "params": {"skillId": "satellite"}}
```

```json
{"id": 18, "result": {"valid": true, "drift": [], "checkedAt": "2026-11-08T05:10:00Z"}}
```

## 版本协商与向后兼容

- `apiVersion` 是整数，含资料库、AI、知识与公式方法的 STKCraft 为 **2**（此前为 1）；应用版本（semver）与协议版本相互独立，界面/命令的迭代不改变 `apiVersion`，只有协议语义变化才升主版本。
- 客户端启动流程：连接 → 读 token → 调 `version` → 检查 `apiVersion` 是否在支持范围内 → 正常调用其他方法。请求可带 `protocol` 字段表达客户端期望的版本；服务端接受 **1 与 2**，省略时按 2 处理。`protocol: 1` 的客户端可继续调用全部旧方法且行为不变，但调用 v2 新增的 `standards.*`、`ai.*`、`knowledge.*`、`mathlib.*`、`skills.*` 回 `unsupported_protocol`（提示升级），避免旧客户端误以为能力存在。
- **向后兼容：** v1 → v2 只新增方法、结果字段与错误码，未改旧方法参数或返回类型；v1 客户端显式声明 `protocol: 1` 时不受影响。新增错误码（`consent_required`、`provider_offline`、`rate_limited`、`citation_missing`）要求客户端把未知错误码当可显示错误处理，不得断言失败。
- **1.x 内只允许增量变化：** 新增方法、新增可选参数（都有默认值）、新增结果字段、新增错误码（客户端必须把未知错误码当作可显示的错误处理，而不是断言失败）；禁止删除或重命名方法、修改现有参数语义、把可选参数变为必需、改变已有结果字段的类型。
- 服务端对请求参数严格校验：未知参数回 `invalid_params`，因此新增的客户端参数在旧服务端上会显式失败，而不是被静默忽略。
- 废弃策略：方法或参数在 `version` 的 `deprecated` 列表中标记，整个 1.x 期间继续工作；2.0 才移除，并在 [architecture.md](architecture.md) 的修订历史与本文件记录。
- 客户端可用 `version` 返回的 `capabilities`（`scenario`、`object`、`propagate`、`access`、`report`、`time`、`ui`、`project`、`standards`、`ai`、`knowledge`、`mathlib`、`skills`）判断服务端能力，据此决定是否降级流程。

## 安全

**威胁模型。** 控制通道面对的是：同机其他用户进程、被错误启动并暴露到局域网的客户端、以及本机恶意程序。它不面对远程网络攻击，因为不在远程网络上。

- **只回环。** 监听地址硬编码为 `127.0.0.1`；没有 `--control-host`、没有 `0.0.0.0` 选项、没有端口转发支持。想跨机器驱动必须另建通道并另做安全评审——这是明确拒绝的设计。
- **每请求 token。** 如"认证"一节所述，缺失/错误 token 回 `unauthorized` 并断开连接；token 每次启动轮换、仅在属主可读文件中、绝不写入日志或响应。没有"关闭鉴权"的开关。
- **文件权限即边界。** 同机其他用户无法读取 token 文件，因此无法调用；应用不依赖用户名的声誉，而依赖操作系统文件权限。`STKCRAFT_CONFIG_DIR` 指向共享目录会让 token 暴露——文档明确警告这一点。
- **资源上限。** 连接数、排队数、行长度、响应大小、执行超时与空闲超时都有上限（见"传输"），防止一个客户端拖垮 UI 或耗尽内存；超限回 `busy` 或 `limit_exceeded`，不崩溃。
- **输入校验。** 参数经命令 schema 严格校验；数值检查有限性与范围；对象路径校验深度与存在性；文件路径参数在 V0.1.0 **不限制目录**（应用以用户权限运行），这是已记录的缺口（列入 [gaps.md](gaps.md)），不是安全承诺。
- **审计。** 每个请求写一行审计日志（时间、method、id、结果码、耗时），不含 token 与参数内容；日志在 settings 目录，只追加、大小上限 10 MiB、轮转 3 份。
- **AI 与资料库。** 控制通道不传输 API key；ai.consent 只记录发送范围，key 只在本机 settings/环境变量中；ai.ask 在未同意时回 consent_required、无 key/断网时回 provider_offline 并附本地检索结果；日志不含 prompt 与回答正文。资料库只读挂载，导入/检索不改用户文件。
- **与 MCP/CLI 共用边界。** MCP 桥接模式与控制通道共享 token 与权限；headless MCP 不监听网络；CLI 不提供网络服务。参见 [mcp.md](mcp.md) 与 [cli.md](cli.md)。

## 与 MCP、CLI 的关系

| 通道 | 实现 | 认证 | 会话 | 典型用途 |
|---|---|---|---|---|
| 控制通道 | 本文件，TCP JSON-lines | 会话 token | 运行中的应用或无头会话 | 驱动已打开的桌面应用；截图核对界面 |
| CLI | `stkcraft-cli`，进程内调用 | 无（进程边界） | 每次调用新建 | 批处理、CI、脚本 |
| MCP | `stkcraft-cli mcp`，stdio JSON-RPC | 桥接模式复用控制通道 token；headless 无 | 无头会话或桥接应用 | Agent 工具调用 |
| UI | 菜单/快捷键/命令行 | 进程内 | 运行中的应用 | 人工操作 |

三者不是三套实现：CLI 与 MCP 最终都调用 `engine` 的命令注册表，控制通道的 `engine.execute` 是同一入口。差异只在传输、认证与生命周期。因此同一个命令在三条通道上的参数 schema、`enabled` 判定与结果结构一致；测试用同一组用例覆盖三条通道。

## Revision history
| 日期 | 变更 | 摘要 |
|---|---|---|
| 2026-12-22 | minor | 说明原生托管星历选择、来源顺序和查询校验。 |
| 2026-12-22 | minor | 说明共用端点的多对象可见性、重复筛选轨和查询标识。 |
| 2026-12-22 | minor | 记录本机分析任务的取消、结果取回和轨迹计算名额。 |
| 2026-12-22 | minor | 说明分轨时段笛卡尔状态及旧轨迹接口。 |
| 2026-12-22 | minor | 对齐场景命令、分析起止时刻、游标和回放选区。 |
| 2026-12-22 | minor | 给出距离变化率约束、轨道字段、符号与搜索限制。 |
| 2026-12-22 | minor | 区分地心下视的惯性与地固速度约束 |
| 2026-12-22 | minor | 记录传感器轴定义及矩形视场约束 |
| 2026-12-22 | minor | 记录 OEM 传感器挂载、轨迹来源和 MCP 权限 |
| 2026-12-22 | minor | 说明自适应仰角转向与每个 AER 窗口至少三点 |
| 2026-12-21 | major | 记录格式 14、对象编号、关联字段、版本拒绝规则、SPK 输入坐标轴、状态身份、外部窗口与访问事件、OEM 来源身份和插值选择、本机分析并发、文件发布及时间轴视图、站心 AER 和轨道采样 |
| 2026-11-08 | minor | 新增只读 knowledge.*（status/list/search/get）、mathlib.*（lookup/cite）、skills.*（list/get/validate）方法与示例；capabilities 增三组；apiVersion 仍为 2（纯增量，v1/v2 兼容） |
| 2026-11-08 | minor | 新增 standards.*（import/list/search/get/provenance）与 ai.*（status/consent/ask/cancel）方法、4 个错误码与示例；apiVersion 升至 2 并说明 v1 兼容；安全补 AI/资料库规则 |
| 2026-11-08 | major | 初版：控制通道传输、token 认证、消息格式、错误码、V0.1.0 方法表、示例、版本协商、安全与 MCP/CLI 关系 |
