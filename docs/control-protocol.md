> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** minor · **Target:** Ansys STK 13.1.0（2026 R1 基线）

# STKCraft 控制通道协议（Control Protocol）

本文定义 STKCraft 桌面应用与无头会话的**本地控制通道**：通过 TCP 上的 JSON 行（JSON-lines）调用同一张命令注册表，用于 Agent、脚本与外部工具驱动应用。本文是 V0.1.0 的设计基线，不是已实现代码；所有行为、上限与错误码都是 `target`。整体架构见 [architecture.md](architecture.md)，命令行见 [cli.md](cli.md)，MCP 见 [mcp.md](mcp.md)。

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
| `scenario.new` | `name`、`centralBody`、`epoch`、`start`、`stop`、`step`、`units` | `scenario` | 新建场景；程序化调用直接替换当前场景并清空撤销栈 |
| `scenario.open` | `path` | `scenario`、`warnings` | 打开 `.stkcraft`；schema 更高或损坏回 `io_error` 或 `unsupported` |
| `scenario.save` | `path`（缺省为当前路径） | `path`、`savedAtTai`、`bytes` | 原子保存；未打开场景回 `not_found` |
| `scenario.info` | `depth`（对象树展开深度，默认 2） | `scenario`、`objects`、`dirty`、`time`、`units` | 场景摘要，不含逐点星历 |
| `object.create` | `type`、`name`、`parent`、`props` | `object` | 类型限于 V0.1.0 对象类型；名称重复回 `conflict` |
| `object.list` | `parent`、`type`、`recursive`、`limit` | `objects`、`count` | 列表；`limit` 默认 1,000、上限 10,000 |
| `object.get` | `path` | `object` | 含属性、图形属性、寿命；路径不存在回 `not_found` |
| `object.set` | `path`、`props` | `object` | 局部更新；未给字段保留；校验失败整体不生效 |
| `object.delete` | `path`、`cascade`（默认 false） | `deleted`、`removedObjects` | 有子对象且 `cascade=false` 时回 `conflict` |
| `propagator.compute` | `object`、`propagator`、`start`、`stop`、`step`、`forces` | `ephemeris`（帧、时间范围、采样点数组）、`metadata` | 无头计算；结果只读，不自动写入场景 |
| `access.compute` | `from`、`to`、`constraints`、`start`、`stop`、`sampling` | `access`（id、区间、总时长）、`metadata` | 区间边界精度见 [architecture.md](architecture.md#访问)；区间内部依赖失败时报 "access dependency unavailable inside the interval at M min"，不返回窗口 |
| `report.compute` | `type`（`object`/`orbit`/`access`）、`target`、`accessId`、`format` | `report`（id、columns、rows、rowCount） | 在内存生成表格；不写文件 |
| `report.export` | `reportId` 或 `type` 参数、`format`（`txt`/`csv`）、`path` | `path`、`format`、`bytes` | 写文件；失败不留半成品 |
| `time.set` | `tai`、`utc`、`scenarioSeconds` 三选一；`step` | `time`（TAI、UTC、场景秒） | 跳转时间；超出场景范围回 `invalid_params` |
| `time.step` | `seconds`（可负） | `time` | 步进；默认用场景步长 |
| `time.play` | `rate`（默认 1.0，范围 0.01–1000） | `time`、`playing` | 开始/继续播放 |
| `time.pause` | 无 | `time`、`playing` | 暂停；时间保持不变 |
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

**EOP 来源。** `satellite.state`、`object.state`、`object.subpoint`、`access.compute`、`report.generate` 与 `report.chart` 的回复带有 `eopSource`：`provided` 表示场景已用 `eop.set` 设置 EOP；`zero_default` 表示地球自转相关结果按 UT1-UTC = 0、无极移计算（精度未验证）。`propagate.track` 的回复为 `{"points": [...], "eopSource": ...}`（此前是数组），`ui.screenshot` 的回复也带 `eopSource`。未设置 EOP 时，`report.generate` 的内容另含一行 `EOP: zero_default (UT1-UTC = 0, no polar motion; accuracy unverified)`：TXT 在标题下一行，CSV 作为首行 `# ` 注释；`report.chart` 把它写入标题。

**报告依赖。** `report.generate` 与 `report.chart` 的轨道报告在任何内部样本之前于首尾报告时刻解析目标：端点失败返回 "report dependency unavailable at the {start|stop} bound (M min): …"，两端通过后区间内部失败返回 "report dependency unavailable inside the interval at M min: …"，都保留原因文本，不返回部分报告。对象清单报告不解析状态。

**SPK 航天器状态。** `object.state` 与 `satellite.state`、`object.subpoint`、访问和报告一样，在所有坐标系中拒绝 SPK 卫星及其上的传感器（"SPK mission state unavailable until coordinate-scale-aware source provenance is implemented"，传感器为 "SPK sensor state …"）。`origin` 只接受 `geocentric`，`ssb` 与 `heliocentric` 对所有对象返回 `invalid_params`。原始内核状态用 `kernel.state`：参数 `target`、`center`（默认 0）与 `et`（TDB 秒），回复 `x,y,z,vx,vy,vz`（速度按 TDB 时间率，`velocityTimeScale: TDB`）、`coordinateConvention: unverified` 与所用内核。

**内核加载与校验。** `kernel.load` 参数为 `path`、可选 `sha256`（64 位十六进制）与可选 `expectedKind`（`spk` 或 `non-spk`）。SPK 与 LSK 必须给出 `sha256`，加载时按同一个打开的文件校验，缺少时返回 "SPK requires an explicit SHA-256" / "LSK requires an explicit SHA-256"，不一致时返回完整性错误，已加载内核不变。文本 PCK、FK 与元内核的 `sha256` 可选，给出时必须一致；二进制 PCK 与 CK 不接受 `sha256`。`expectedKind: non-spk` 遇到 SPK 内容时以同一 "SPK requires an explicit SHA-256" 拒绝，界面据此提示改用手动 SPK 字段；`expectedKind: spk` 遇到非 SPK 内容时拒绝。元内核只解析，不加载它列出的子内核。引擎持有的每个 SPK 都已校验；状态查询、宿主来源与段列表在遇到没有校验标识的 SPK 时一律以 "loaded SPK has no verified SHA-256" 拒绝，不会报告没有标识的来源。

**SPK 轨迹（`kernel.trajectory`）。** 参数为 `target`、可选 `center`（默认 0）、`startEt`、`stopEt` 与 `stepSeconds`（TDB 秒，最多 10000 个样本）。`samples` 的每一项带 `covered`：为 `true` 时含 `x`、`y`、`z`、`vx`、`vy`、`vz` 与 `sources`，为 `false` 时只有 `et`，表示该时刻没有 SPK 路径。两个已覆盖样本之间有覆盖空洞时（在相邻段边界之间各探测一次，最多 10000 次），空洞内插入一个 `covered: false` 项，使用者不应跨它连线；不同内核之间的连续交接不算空洞。`gaps` 为未覆盖项数，`count` 为全部项数。所有样本都未覆盖时返回 "every sample from startEt to stopEt is outside the SPK state coverage"。DEBUG 跟踪 `engine::kernel_trajectory` 记录 NAIF id、时间范围、项数、空洞数、探测数与结果类别，不记录路径。

**中心天体与项目文件版本。** `body.set`（`body` 或 `centralBody`）与 `scenario.set` 的 `centralBody` 接受 32 个类型化天体中的任意一个（目录 id，忽略大小写与首尾空白，如 `mars`、`titan`、`charon`），其他名称返回 `invalid_params` 且不改场景；显示中心天体不改变状态回复中的 `body`/`parentBody`。项目文件为 schema 13：读取时 schema 13 直接加载，schema 12 与 schema 11 迁移加载（schema 11 的中心天体只能是 earth、sun 或 moon，否则视为损坏；两者都不能含 OEM 轨道来源），原文件不被修改；保存一律写 schema 13，旧版本程序无法打开 schema 13 文件。其他版本拒绝加载。

**OEM 星历导入（`object.import.oem`、`oem.reverify`）。** `object.import.oem` 的参数为 `path`（必填）、`name`（可选，默认取 OEM 的 OBJECT_NAME，重名时依次加 `-2`、`-3` 等后缀）与 `sha256`（可选，给出时文件内容必须与之一致）。文件只读，最大 8 MiB，必须是 UTF-8 文本，并且必须能按坐标系文档“CCSDS OEM 星历求值”一节的规则计算，否则返回 `invalid_params`，场景不变。成功时向当前场景添加一颗卫星，不改场景时间范围；项目文件只记录规范路径、SHA-256、可用区间（TAI）与段数，不嵌入文件内容。回复含 `object`、`path`、`sha256`、`integrity`（`content-matched`）、`sourceKind`、`center`、`timeSystem`、`frame`（`ICRF`）、`segments`（方法、阶数、点数、源坐标系、数据行数）、`coverage`（`startTai`/`stopTai` 与 `startUtc`/`stopUtc`）和 `warnings`。打开项目时每个 OEM 文件读取一次并核对 SHA-256；文件缺失或被改动时，该卫星的状态、报告与访问都返回 `OEM file unavailable` 错误，不改用其他轨道模型。`oem.reverify` 重新读取这些文件，并按卫星返回 `sources[].status`（`verified`，或 `unavailable` 及原因）。OEM 卫星只在可用区间内有状态：区间外的状态，以及时间跨出区间的报告与访问请求，返回带区间（UTC）的 `outside OEM coverage` 错误；时刻落在区间内两段之间的空档时，返回 `no OEM data between segments` 错误，给出空档两端与整个区间（UTC）。OEM 卫星没有轨道周期：二维星下点轨迹与三维轨道路径画出其在场景时间范围内的整个可用区间（均匀采样，间隔至少 10 s，最多 2001 个点，不随当前时间移动），没有数据的时段断开，区间外不画，并以说明文字提示断开或不在场景时间范围内；OEM 卫星上的传感器暂不支持。`object.info` 的 `orbitType` 为 `oem`，`oem` 字段只给文件名、SHA-256、段数与可用区间。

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

**3. 算访问。** 请求：

```json
{"id": 3, "token": "<token>", "method": "access.compute", "params": {"from": "Scenario/Facility1", "to": "Scenario/Sat1", "constraints": {"minElevationDeg": 10, "maxRangeKm": 2500}, "start": "2026-11-08T00:00:00Z", "stop": "2026-11-09T00:00:00Z", "sampling": {"stepSec": 30, "eventToleranceMs": 1}}}
```

响应：

```json
{"id": 3, "result": {"access": {"id": "acc-0001", "intervalCount": 5, "totalDurationSec": 1873.42, "intervals": [{"start": "2026-11-08T01:12:03.219Z", "stop": "2026-11-08T01:18:41.007Z"}, {"start": "2026-11-08T02:48:55.640Z", "stop": "2026-11-08T02:56:12.888Z"}]}, "metadata": {"frame": "ICRF", "constraintSet": "elevation+range", "eopVersion": "2026-10", "solver": "adaptive+brent"}}}
```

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
| 2026-11-08 | minor | 新增只读 knowledge.*（status/list/search/get）、mathlib.*（lookup/cite）、skills.*（list/get/validate）方法与示例；capabilities 增三组；apiVersion 仍为 2（纯增量，v1/v2 兼容） |
| 2026-11-08 | minor | 新增 standards.*（import/list/search/get/provenance）与 ai.*（status/consent/ask/cancel）方法、4 个错误码与示例；apiVersion 升至 2 并说明 v1 兼容；安全补 AI/资料库规则 |
| 2026-11-08 | major | 初版：控制通道传输、token 认证、消息格式、错误码、V0.1.0 方法表、示例、版本协商、安全与 MCP/CLI 关系 |