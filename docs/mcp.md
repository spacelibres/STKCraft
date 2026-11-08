> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** minor · **Target:** Ansys STK 13.1.0（2026 R1 基线）

# STKCraft MCP server

`stkcraft-cli mcp` 把 STKCraft 的命令注册表暴露为 MCP（Model Context Protocol）server，让 Agent 在一次会话里建场景、传播轨道、算访问、出报告、截图核对。本文是 V0.1.0 设计基线，不是已实现代码；行为、schema 与上限都是 `target`。控制通道见 [control-protocol.md](control-protocol.md)，命令行见 [cli.md](cli.md)，命令模型见 [architecture.md](architecture.md#命令与自动化)。

MCP server 是"投影"而不是第二套实现：每个工具最终转换成一条命令或一个控制通道方法，参数与结果沿用同一 schema。因此 MCP 与 CLI、控制通道的行为差异只在传输与生命周期。

## 设计约定

MCP 是"给 Agent 用的窄接口"，不是第二个 API 面。由此有几条固定约定：

- **工具是命令的包装，不是新语义。** 每个工具的输入都映射到一条已注册命令或一个控制通道方法；工具的默认值与命令默认值相同。工具名以 `stkcraft_` 前缀避免与同客户端上的其他 server 冲突，一个工具只做一件事，不用一个巨型 `do` 工具覆盖全部操作。
- **结果是一条文本内容。** `tools/call` 的返回统一为 `content: [{type: "text", text: "<JSON>"}]`，文本是结果的 JSON 序列化。这样既保留结构化字段，又兼容只显示文本的客户端；错误时 `isError: true`，文本开头是控制通道错误码（如 `invalid_params: ...`），便于日志检索。
- **参数用显式字段。** 时间参数接受 ISO 8601 或 UTCG 字符串，也可给 `{"tai": 秒}`；角度字段以 `Deg` 结尾，距离以 km 为单位（`Meters` 结尾的字段除外）；枚举值大小写固定。不接受"猜单位"，歧义一律 `-32602`。
- **大小有界。** 列表与采样默认分页或截断，并在结果里给出 `truncated` 与总数；Agent 应先 `list`/`get` 再决定是否拉全量，而不是一次请求整个星历。
- **写操作可归因。** 每个写工具的结果带 `path` 或 `id` 与 `dirty` 状态，Agent 可据此判断是否需要保存。
- **版本显式。** `initialize` 的 `serverInfo` 与 `resources/read stkcraft://commands` 暴露 `apiVersion`、`schemaVersion` 与命令目录；客户端据此选择工具，而不是假定所有版本行为相同。

这些约定与 CLI 的 `--json` 字段、控制通道的 `result` 字段一致，因此同一段 Agent 逻辑可以在三种传输间切换。

## 传输

| 项 | V0.1.0 规格 |
|---|---|
| 传输 | stdio：stdin 读请求、stdout 写响应；stderr 只写日志 |
| 协议 | JSON-RPC 2.0；每条消息一个 JSON 对象，一行一条（换行分隔），UTF-8 |
| MCP 版本 | 支持 `2025-06-18`，同时接受 `2025-03-26`；`initialize` 协商版本，不匹配时回最近的受支持版本 |
| 消息上限 | 请求 8 MiB，响应 64 MiB；超出回 JSON-RPC `-32603` 并在 stderr 记录 |
| 生命周期 | `initialize` → `notifications/initialized` → 正常请求；`shutdown` → `exit` |
| 能力 | `tools`（`listChanged: false`）、`resources`（`subscribe: false`）；不提供 sampling、roots、prompts、elicitation |
| 并发 | 同一会话内请求串行处理（引擎是单写者）；不同进程互不影响 |
| 超时 | headless 模式不设单请求超时；bridge 模式受控制通道 60 s 单请求超时约束 |

模式有两种：

| 模式 | 启动方式 | 驱动对象 | 认证 |
|---|---|---|---|
| headless | `stkcraft-cli mcp --project mission.stkcraft`（不给 `--project` 则空会话） | 进程内的无头会话 | 无（进程边界） |
| bridge | `stkcraft-cli mcp --bridge 127.0.0.1:9876` | 已用 `--control 9876` 启动的桌面应用 | 自动读取控制通道 token 文件，也可用 `--token-file` |

两种模式的工具、参数与结果一致；bridge 模式多出的语义是"操作已打开的应用"——界面会随命令更新，`stkcraft_screenshot` 抓的是真实窗口。启动失败（文件打不开、端口连不上、token 读不到）在 stderr 说明原因并以非 0 退出，不会以半可用状态开始服务。

server 在 `initialize` 的 `serverInfo` 中报告 `name: "stkcraft"`、`version`、`apiVersion`、`schemaVersion`、EOP 与闰秒表版本，客户端可据此判断能力。

## 工具

20 个工具覆盖会话、对象、传播、访问、报告、截图、通用命令、用户资料库、AI 助手、知识包、公式库与对象 skills。所有工具的输入都是 JSON 对象；未知字段是 JSON-RPC `-32602` 错误并列出可接受字段（严格参数，避免拼写错误被忽略）。资料库工具只读或只改索引（不改用户文件）；AI 工具默认关闭、必须事先同意，且只返回回答与建议，不执行命令。

| 工具 | 用途 | 只读 |
|---|---|---|
| `stkcraft_scenario` | 新建/打开/保存/查看场景 | `new`/`open`/`save` 为写，`info`/`inspect` 为读 |
| `stkcraft_object` | 对象树增删改查 | `create`/`set`/`delete` 为写，`list`/`get` 为读 |
| `stkcraft_propagate` | 计算星历 | 读（不改场景） |
| `stkcraft_access` | 计算访问区间 | 读；`store: true` 写入场景时为写 |
| `stkcraft_report` | 生成报告表格 | 读 |
| `stkcraft_screenshot` | 窗口截图或无头渲染 | 读（不修改场景，可能写文件） |
| `stkcraft_execute` | 执行任意命令 | 取决于命令的 `readOnly` 标志 |
| `stkcraft_standards_import` | 导入用户资料（PDF/文本/XML/KVN/JSON Schema） | 写（仅索引与元数据，不改用户文件） |
| `stkcraft_standards_list` | 列出资料库条目元数据 | 读 |
| `stkcraft_standards_search` | 本地全文检索 | 读 |
| `stkcraft_standards_get` | 取单个条目的元数据/文本块 | 读 |
| `stkcraft_standards_provenance` | 生成/校验引用（文档号+版本+哈希+页码） | 读 |
| `stkcraft_ai_status` | AI 状态、consent、用量与限额 | 读 |
| `stkcraft_ai_ask` | 基于资料库与场景摘要提问 | 读场景；会访问网络（openWorldHint: true） |
| `stkcraft_knowledge_search` | 在系统知识包中检索命令/对象/skill/公式/文档 | 读（无副作用、不联网） |
| `stkcraft_knowledge_get` | 取知识包单个条目 | 读（无副作用） |
| `stkcraft_mathlib_lookup` | 按 formulaId 查 FormulaSpec 与出处 | 读（不执行公式） |
| `stkcraft_mathlib_cite` | 生成/校验公式引用 | 读（无副作用） |
| `stkcraft_skill_list` | 列出对象 skills | 读（无副作用） |
| `stkcraft_skill_get` | 取对象 skill 详情 | 读（无副作用） |

### stkcraft_scenario

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `action` | 枚举 `new`/`open`/`save`/`info`/`inspect` | 是 | 动作 |
| `name` | 字符串（≤ 128） | `new` 可选 | 场景名 |
| `path` | 字符串 | `open`/`save` 需要 | `.stkcraft` 路径；`save` 缺省用当前路径 |
| `epoch` / `start` / `stop` | 时间字符串 | 可选 | 时间设置 |
| `step` | 数字（秒） | 可选 | 步长 |
| `centralBody` | 字符串 | 可选 | 默认 Earth |
| `includeView` | 布尔 | 可选 | `inspect` 是否包含视图状态 |

返回：`scenario`（名称、中央天体、时间范围、步长、对象数、`dirty`）、`objects`（树，`inspect` 时含属性摘要）、`warnings`。写动作返回 `path` 与 `savedAtTai`（`save`）。

示例：

```json
{"name":"stkcraft_scenario","arguments":{"action":"new","name":"demo","epoch":"2026-11-08T00:00:00Z","stop":"2026-11-09T00:00:00Z","step":60}}
```

### stkcraft_object

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `action` | 枚举 `create`/`list`/`get`/`set`/`delete` | 是 | 动作 |
| `type` | 枚举 `satellite`/`facility`/`target`/`areaTarget`/`planet`/`star`/`sensor` | `create` 需要 | 对象类型 |
| `name` | 字符串 | `create` 需要 | 同级唯一 |
| `parent` | 路径 | 可选 | 缺省为 Scenario；创建 Sensor 时必填 |
| `path` | 路径 | `get`/`set`/`delete` 需要 | 形如 `Scenario/Sat1/Sensor1` |
| `props` | 对象 | 可选 | 属性，按对象 schema 校验（轨道、大地坐标、视场等） |
| `recursive` / `limit` | 布尔 / 整数 | 可选 | `list` 用；`limit` 默认 1,000、上限 10,000 |
| `cascade` | 布尔 | 可选 | `delete` 是否级联删除子对象，默认 false |

返回：`object`（`path`、`type`、`id`、`props`）或 `objects` 列表、`count`。示例：

```json
{"name":"stkcraft_object","arguments":{"action":"create","type":"satellite","name":"Sat1","props":{"propagator":"SGP4","tle":["1 25544U ...","2 25544 ..."]}}}
```

### stkcraft_propagate

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `object` | 路径 | 是 | 目标对象（卫星） |
| `propagator` | 枚举 `TwoBody`/`J2`/`J4`/`SGP4`/`HPOP` | 否 | 缺省用对象自身配置 |
| `start` / `stop` | 时间字符串 | 否 | 缺省取场景范围 |
| `stepSec` | 数字 | 否 | 采样步长，缺省用场景步长 |
| `frame` | 枚举 `ICRF`/`ITRF` | 否 | 输出帧，默认 ICRF |
| `forces` | 对象 | 否 | HPOP 力模型：`drag`、`srp`、`thirdBody`、`gravityDegree` |
| `includeSamples` | 布尔 | 否 | 是否内联采样数组；默认只给首末状态与统计 |

返回：`ephemeris`（`object`、`frame`、`start`、`stop`、`step`、`sampleCount`、`first`/`last` 状态、`samples`（可选））、`metadata`（传播器、力模型、积分器、容差）。采样数上限 5,000,000，内联返回上限 100,000 点，超出建议改用 `stkcraft_execute` 调导出命令。

示例（不内联采样）：

```json
{"name":"stkcraft_propagate","arguments":{"object":"Scenario/Sat1","propagator":"HPOP","start":"2026-11-08T00:00:00Z","stop":"2026-11-09T00:00:00Z","stepSec":60,"forces":{"drag":true,"srp":true,"thirdBody":true,"gravityDegree":8},"includeSamples":false}}
```

### stkcraft_access

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `from` / `to` | 路径 | 是 | 两端对象 |
| `constraints` | 对象 | 是 | `minElevationDeg`、`maxElevationDeg`、`maxRangeKm`、`maxRangeRateKmS`、`minSolarElevationDeg`、`los`（布尔，椭球遮挡） |
| `start` / `stop` | 时间字符串 | 否 | 缺省取场景范围 |
| `sampling` | 对象 | 否 | `stepSec`（默认 30）、`eventToleranceMs`（默认 1） |
| `store` | 布尔 | 否 | 是否把结果写入场景（默认 false） |

返回：`access`（`id`、`intervalCount`、`totalDurationSec`、`intervals` 数组，每项 `start`/`stop`）、`metadata`（帧、约束集、EOP 版本、求解器）。`store: true` 时返回的 `id` 可在后续报告与资源中引用。示例：

```json
{"name":"stkcraft_access","arguments":{"from":"Scenario/GroundStation","to":"Scenario/Sat1","constraints":{"minElevationDeg":10,"los":true},"start":"2026-11-08T00:00:00Z","stop":"2026-11-09T00:00:00Z","store":true}}
```

### stkcraft_report

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `type` | 枚举 `object`/`orbit`/`access` | 是 | 报告类型 |
| `target` | 路径 | `object`/`orbit` 需要 | 对象 |
| `accessId` | 字符串 | `access` 需要其一 | 引用已保存访问 |
| `from` / `to` / `constraints` | 同 `stkcraft_access` | `access` 另一路径 | 现算访问再出报告 |
| `format` | 枚举 `json`/`csv`/`txt` | 否 | 默认 `json` |
| `rowLimit` | 整数 | 否 | 默认 10,000、上限 100,000 |

返回：`report`（`id`、`columns`、`rows`、`rowCount`、`truncated`）；`format: csv` 时 `rows` 为 CSV 文本。`stkcraft_report` 只在内存生成，不写文件；需要文件时用 `stkcraft_execute` 调 `report.export`。

示例：

```json
{"name":"stkcraft_report","arguments":{"type":"orbit","target":"Scenario/Sat1","format":"csv","rowLimit":5000}}
```

### stkcraft_screenshot

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `mode` | 枚举 `window`/`render` | 否 | 默认 `window`；headless 模式只支持 `render` |
| `path` | 字符串 | 否 | PNG 输出路径；省略时内联返回 base64 |
| `width` / `height` | 整数 | 否 | 渲染尺寸，默认 1600×900，上限 8192×8192 |
| `time` | 时间字符串 | 否 | 渲染时刻，缺省当前时间 |
| `camera` | 字符串 | 否 | 相机预设或对象路径（追踪） |
| `background` | 枚举 `dark`/`white`/`#rrggbb` | 否 | 背景 |

返回：`path`、`width`、`height`、`bytes`、`fallback`（`gpu`/`cpu`）；无 `path` 时返回 `pngBase64`。示例：

```json
{"name":"stkcraft_screenshot","arguments":{"mode":"render","path":"C:/tmp/stkcraft-3d.png","width":1920,"height":1080,"time":"2026-11-08T06:00:00Z"}}
```

### stkcraft_execute

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `command` | 字符串 | 是 | 命令 id（`engine.commands` 返回的任何 id） |
| `params` | 对象 | 否 | 命令参数，原样交给命令 schema 校验 |
| `wait` | 布尔 | 否 | 长命令是否等待完成，默认 true |

返回：`command`、`result`（命令结果）。这是覆盖所有 UI/自动化命令的通用入口，例如时间控制、报告导出、场景保存；等价于控制通道的 `engine.execute`。示例：

```json
{"name":"stkcraft_execute","arguments":{"command":"time.set","params":{"utc":"2026-11-08T06:00:00Z"}}}
```

### stkcraft_standards_import

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `path` | 字符串 | 是 | 绝对路径（目录或单文件），只读挂载，不改原文件 |
| `recursive` | 布尔 | 否 | 目录递归，默认 true |
| `limit` | 整数 | 否 | 单次 ≤ 200 个文件、≤ 512 MiB，超出回 `limit_exceeded` |
| `tags` | 字符串数组 | 否 | 用户标签，写入元数据 |

返回：`imported`、`skipped`（`[{path, reason}]`）、`errors`、`libraryVersion`、`durationMs`。扫描件 PDF 回 `no-text-layer` 并跳过，不做 OCR。示例：`{"name":"stkcraft_standards_import","arguments":{"path":"/home/user/standards","recursive":true}}`。

### stkcraft_standards_list

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `type` | 枚举 `pdf`/`text`/`xml`/`kvn`/`json` | 否 | 格式过滤 |
| `tags` | 字符串数组 | 否 | 标签过滤 |
| `limit` / `cursor` | 整数 / 字符串 | 否 | `limit` 默认 50、上限 200；`cursor` 用于翻页 |

返回：`documents`（docId、title、docNumber、version、format、bytes、pages、sha256、license、textLayer、importedAt）、`nextCursor`、`count`。只返回元数据，不返回正文。

### stkcraft_standards_search

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `query` | 字符串（≤ 512） | 是 | 检索词；中英文混合按本地分词 |
| `topK` | 整数 | 否 | 默认 8、上限 20 |
| `filters` | 对象 | 否 | `type`、`docNumber`、`version`、`license` |

返回：`hits`（docId、score、snippet ≤ 512 字符、page、version、sha256）、`tookMs`。检索只读本地索引，不联网、不外发。

### stkcraft_standards_get

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `documentId` | 字符串 | 是 | 资料库 docId |
| `includeText` | 布尔 | 否 | 默认 false；为 true 时返回文本块（总 ≤ 64 KiB） |
| `pageFrom` / `pageTo` | 整数 | 否 | 页码范围（PDF） |

返回：`document`（元数据）、`chunks`（`[{page, text}]`，仅 includeText 时）、`provenance`。

### stkcraft_standards_provenance

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `documentId` | 字符串 | 二选一 | 资料条目 |
| `reportId` | 字符串 | 二选一 | 已生成的报告 |

返回：`refs`（`[{documentId, docNumber, version, page, sha256, license}]`）。引用在 MCP 结果与报告中的统一格式：

```text
[doc 502.0-B-3 v3, p.41, sha256:ab12cd34ef56]
```

文档不存在回 `isError` `not_found`；文档被替换导致哈希不匹配回 `citation_missing`，不冒充有效引用。

### stkcraft_ai_status

无参数。返回：`enabled`、`consented`、`provider`、`endpointHost`、`model`、`usage`（requestsToday、tokensMonth、costEstimate）、`limits`、`lastError`。不返回 key，不返回完整端点路径。AI 默认关闭，因此新会话通常返回 `enabled: false`。

### stkcraft_ai_ask

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `question` | 字符串（1–4,000） | 是 | 问题 |
| `includeScene` | 布尔 | 否 | 是否附带场景摘要，默认 false |
| `documentIds` | 字符串数组 | 否 | 限定检索的资料条目（≤ 16） |
| `topK` | 整数 | 否 | 检索片段数，默认 4、上限 8 |
| `maxTokens` | 整数 | 否 | 输出上限，默认 800、上限 2,000 |

返回：`answer`（≤ 32 KiB）、`citations`（文档号、版本、页码、SHA-256、标题）、`suggestions`（命令建议：`command`、`params`、`reason`、`citations`）、`usage`、`degraded`。

- **consent 前置。** 未同意时返回 `isError` `consent_required`，并提示用本机 UI/CLI 完成同意（MCP 不提供同意工具，避免 Agent 自行扩权）。
- **只建议不执行。** `suggestions` 是数据，客户端必须让用户确认后自行调用 `stkcraft_execute`；server 不会因为建议而执行任何命令、改场景或下载。
- **离线/无 key。** 返回 `isError` `provider_offline`，`content` 里附 `localHits`（本地检索结果）供降级展示；资料库与数值工具不受影响。
- **引用格式。** 与 `stkcraft_standards_provenance` 相同；无证据时回答必须写明"资料库中没有找到依据"，不编造引用。

### stkcraft_knowledge_search

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `query` | 字符串（≤ 512） | 是 | 检索词 |
| `section` | 枚举 `commands`/`objects`/`skills`/`formulas`/`docs` | 否 | 限定知识包分区 |
| `topK` | 整数 | 否 | 默认 10、上限 50 |

返回：`hits`（kind、id、title、snippet、version）、`stale`（知识包版本与二进制不一致时为 true）、`knowledgeVersion`。本地只读检索，不联网、无副作用。

### stkcraft_knowledge_get

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `kind` | 枚举 `command`/`object`/`skill`/`formula`/`doc` | 是 | 条目类型 |
| `id` | 字符串 | 是 | 条目 id（命令 id、对象类型、skill id、formula id、文档号） |

返回：`entry`（详情、相关链接、version）、`stale`。不存在回 `isError` `not_found`。

### stkcraft_mathlib_lookup

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `formulaId` | 字符串 | 是 | 点分公式 id，如 `astro.sgp4.initl` |

返回：`formula`（symbol、latex、inputs/outputs、units、assumptions、source、tests、usedBy、limits、version）。只读注册表，不执行公式、不做数值计算。示例：`{"name":"stkcraft_mathlib_lookup","arguments":{"formulaId":"astro.sgp4.initl"}}`。

### stkcraft_mathlib_cite

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `formulaId` | 字符串 | 是 | 公式 id |

返回：`citations`（formulaId、source、version）。公式存在但无出处回 `isError` `citation_missing`；id 不存在回 `not_found`。

### stkcraft_skill_list

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `objectType` | 字符串 | 否 | 按对象类型过滤 |
| `limit` / `cursor` | 整数 / 字符串 | 否 | 默认 50、上限 100；分页 |

返回：`skills`（id、version、objectType、commandCount）、`count`。

### stkcraft_skill_get

| 字段 | 类型 | 必需 | 说明 |
|---|---|---|---|
| `skillId` | 字符串 | 二选一 | skill id |
| `objectType` | 字符串 | 二选一 | 对象类型（如 `Satellite`） |

返回：`skill`（properties、commands、constraints、examples、docs、formulas）、`version`。不存在回 `not_found`。

以上六个工具全部只读、无副作用、不联网（`openWorldHint: false`），AI 关闭时同样可用；它们是 AI 回答前"先读系统知识"的公开入口。

**工具注解。** 每个工具都带 `title` 与 MCP 的四个提示（`stkcraft_standards_import` 的 `destructiveHint` 为 false，它只改索引）：`readOnlyHint`（只读工具为 true）、`destructiveHint`（`object.delete`、`scenario.new` 等会覆盖状态的动作为 true）、`idempotentHint`（`info`/`get`/`list` 为 true）、`openWorldHint`（除 `stkcraft_ai_ask` 为 true 外全部为 false）；知识包/公式/skills 工具全部 `readOnlyHint: true` 且无副作用。客户端可据此让只读工具免确认执行。

**严格参数。** 未知参数是 `-32602` 错误，消息列出可接受字段；参数类型、范围、单位按命令 schema 校验。工具执行失败不是 JSON-RPC 错误，而是带 `isError: true` 的 `content` 文本结果，含错误码与可操作信息，会话保持可用；只有协议层问题才用 JSON-RPC 错误码：`-32700` 解析失败（不退出服务）、`-32600` 非法请求、`-32601` 方法不存在、`-32602` 参数非法、`-32603` 内部错误（panic 已被兜底）。

## 资源

资源提供"读快照"，不替代工具。URI 方案为 `stkcraft://`：

| URI | 内容 | MIME | 说明 |
|---|---|---|---|
| `stkcraft://scenario` | 场景摘要与完整对象树 | `application/json` | 等价于 `stkcraft_scenario` 的 `inspect`，只读 |
| `stkcraft://scenario/objects` | 扁平对象列表（路径、类型、id、属性摘要） | `application/json` | 便于 Agent 扫描路径 |
| `stkcraft://report/access/{accessId}` | 已保存访问的区间表 | `text/csv` | 行号、起止 UTC、持续秒数 |
| `stkcraft://commands` | 命令目录（id、label、menu、shortcut、params、enabled、readOnly） | `application/json` | 等价于 `engine.commands` |
| `stkcraft://standards` | 资料库条目元数据（docId、标题、文档号、版本、SHA-256、许可标记、页数、导入时间） | `application/json` | 只读；不含正文；支持 `?type=` 过滤 |
| `stkcraft://standards/{docId}` | 单个条目的元数据与 provenance（引用字段、文本层状态、页数） | `application/json` | 只读；`docId` 不存在回 `-32602` 并列出可用 id |
| `stkcraft://ai/status` | AI 状态（enabled、consented、provider、model、usage、limits） | `application/json` | 只读；不返回 key |
| `stkcraft://knowledge/system` | 知识包元信息与分区计数（knowledgeVersion、generatedAt、commands/objects/skills/formulas/documents） | `application/json` | 只读；供 AI 先读系统知识 |
| `stkcraft://skills/{object}` | 对象 skill（properties、commands、constraints、examples、formulas） | `application/json` | 只读；对象不存在回 `-32602` 并列出可用对象 |
| `stkcraft://mathlib/{formulaId}` | FormulaSpec 与出处（source、tests、usedBy） | `application/json` | 只读；无出处时 `citation_missing` 标注 |

资源列表与读取结果带 `ttlMs` 与 `cacheScope` 提示（会话级缓存，写命令后失效）。资源只读：不存在 `resources/write`，修改一律走工具。读一个不存在的 `accessId` 回 `-32602` 并在消息中列出可用 id。

## 会话与状态

**headless 模式**是一个独立进程：启动时打开 `--project`（或新建空场景），场景常驻内存，写操作立即生效，退出时未保存的修改丢失。它没有 UI，`stkcraft_screenshot` 只支持 `render` 模式；`stkcraft_execute` 里调用 `ui.screenshot` 会得到 `unsupported` 错误。

**bridge 模式**连接已运行的应用：工具看到的场景就是用户眼前的场景，写操作在返回前同步到界面（选择、时间、相机随之更新），`stkcraft_screenshot` 抓真实窗口。应用退出或断开时，后续工具调用返回 `isError`，server 保持运行但每个请求都失败并说明连接已断；重新启动应用后需要重启 bridge，token 也随应用重启而更换。

**场景替换。** `stkcraft_scenario {action:"new"}` 在 headless 会话里直接替换当前场景，并在结果中报告被丢弃的未保存修改（`discardedDirty: true`）；bridge 模式同样不弹对话框，语义一致。程序化调用不询问，这是"永不弹对话框"规则的直接结果。

**保存。** 只有 `stkcraft_scenario {action:"save"}` 或 `stkcraft_execute` 调 `scenario.save` 会写盘；没有自动保存、没有后台快照。保存是原子的，失败返回 `io_error`，磁盘上的旧文件保持完整。

**缓存与失效。** 资源读取带 `ttlMs`（默认 1,000 ms）与 `cacheScope: "session"`；任何写命令使会话版本号加一，资源与 `stkcraft://commands` 的 `enabled` 状态随之失效。客户端可在写操作后立即重读，不必等待超时。

**并发。** server 内请求串行处理，引擎是单写者；长计算（HPOP、大访问集）期间不会出现两个写命令交错。多个 MCP 客户端连接同一个 headless server 不在 V0.1.0 支持范围内：一个 server 对应一个 stdio 会话，需要并行就给每个客户端一个进程。

**重连。** 进程重启后没有会话恢复：客户端重新 `initialize`，重新读 `stkcraft://scenario` 或调 `stkcraft_scenario {action:"inspect"}` 获取状态。场景本身在磁盘上，不会因为 MCP 会话结束而丢失。

## 示例会话

一次完整的 Agent 会话（节选，省略 `jsonrpc` 与 `id` 的冗余字段；实际每条一行）：

```json
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"agent","version":"1.0"}}}
{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-06-18","capabilities":{"tools":{"listChanged":false},"resources":{"subscribe":false,"listChanged":false}},"serverInfo":{"name":"stkcraft","version":"0.1.0","apiVersion":2,"schemaVersion":1}}}
```

建场景：

```json
{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"stkcraft_scenario","arguments":{"action":"new","name":"demo","epoch":"2026-11-08T00:00:00Z","stop":"2026-11-09T00:00:00Z","step":60}}}
{"jsonrpc":"2.0","id":2,"result":{"content":[{"type":"text","text":"{\"scenario\":{\"name\":\"demo\",\"objectCount\":0,\"step\":60}}"}],"isError":false}}
```

加地面站与卫星：

```json
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"stkcraft_object","arguments":{"action":"create","type":"facility","name":"GroundStation","props":{"latitudeDeg":51.5,"longitudeDeg":-0.1,"altitudeM":0}}}}
{"jsonrpc":"2.0","id":3,"result":{"content":[{"type":"text","text":"{\"object\":{\"path\":\"Scenario/GroundStation\",\"type\":\"facility\"}}"}],"isError":false}}
```

算访问并出报告：

```json
{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"stkcraft_access","arguments":{"from":"Scenario/GroundStation","to":"Scenario/Sat1","constraints":{"minElevationDeg":10},"store":true}}}
{"jsonrpc":"2.0","id":4,"result":{"content":[{"type":"text","text":"{\"access\":{\"id\":\"acc-0001\",\"intervalCount\":5,\"totalDurationSec\":1873.4}}"}],"isError":false}}
{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"stkcraft_report","arguments":{"type":"access","accessId":"acc-0001","format":"json","rowLimit":1000}}}
{"jsonrpc":"2.0","id":5,"result":{"content":[{"type":"text","text":"{\"report\":{\"id\":\"rep-0001\",\"columns\":[\"#\",\"Start (UTCG)\",\"Stop (UTCG)\",\"Duration (s)\"],\"rowCount\":5,\"truncated\":false}}"}],"isError":false}}
```

截图与资源读取：

```json
{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"stkcraft_screenshot","arguments":{"mode":"render","path":"C:/tmp/access.png","width":1600,"height":900,"time":"2026-11-08T06:00:00Z"}}}
{"jsonrpc":"2.0","id":6,"result":{"content":[{"type":"text","text":"{\"path\":\"C:/tmp/access.png\",\"width\":1600,\"height\":900,\"bytes\":612004,\"fallback\":\"gpu\"}"}],"isError":false}}
{"jsonrpc":"2.0","id":7,"method":"resources/read","params":{"uri":"stkcraft://scenario"}}
{"jsonrpc":"2.0","id":7,"result":{"contents":[{"uri":"stkcraft://scenario","mimeType":"application/json","text":"{\"scenario\":{...},\"objects":[...]}"}]}}
```

资料库与 AI（用户已在本机完成 AI consent，MCP 不提供同意工具）：

```json
{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"stkcraft_standards_search","arguments":{"query":"OEM time system","topK":3}}}
{"jsonrpc":"2.0","id":8,"result":{"content":[{"type":"text","text":"{\"hits\":[{\"docId\":\"doc-0007\",\"score\":12.4,\"page\":41,\"version\":\"3\",\"sha256\":\"ab12cd34ef56\"}],\"tookMs\":23}"}],"isError":false}}
{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"stkcraft_ai_status","arguments":{}}}
{"jsonrpc":"2.0","id":9,"result":{"content":[{"type":"text","text":"{\"enabled\":true,\"consented\":true,\"provider\":\"deepseek\",\"model\":\"deepseek-chat\"}"}],"isError":false}}
{"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"stkcraft_ai_ask","arguments":{"question":"OEM 的时间标签用哪个时间系统？","topK":4,"maxTokens":800}}}
{"jsonrpc":"2.0","id":10,"result":{"content":[{"type":"text","text":"{\"answer\":\"OEM 使用 CCSDS 时间码……\",\"citations\":[{\"documentId\":\"doc-0007\",\"docNumber\":\"502.0-B-3\",\"version\":\"3\",\"page\":41,\"sha256\":\"ab12cd34ef56\"}],\"suggestions\":[{\"command\":\"report.export\",\"params\":{\"format\":\"csv\"},\"reason\":\"导出表格核对\"}],\"usage\":{\"promptTokens\":2100,\"completionTokens\":180}}"}],"isError":false}}
```

若未同意，`stkcraft_ai_ask` 返回 `isError` 且文本以 `consent_required` 开头；若离线或无 key，则返回 `provider_offline` 并附 `localHits`。`suggestions` 只是建议，执行必须由用户确认后另行调用 `stkcraft_execute`。

典型循环：`resources/read stkcraft://scenario` 或 `stkcraft_scenario inspect` → 拿到路径 → 改对象/算访问 → `stkcraft_report` → `stkcraft_screenshot` 看结果 → 不对就撤回或改参数。写操作在 headless 模式立即生效，在 bridge 模式同步到界面。

## 安全与权限

威胁模型：server 以启动它的用户权限运行，stdin 的客户端被视为可信（通常是 Agent 宿主进程）；不可信客户端不应被授予该 stdio。风险主要是误用而非远程攻击——写工具会修改用户文件、写路径不限制目录、`stkcraft_execute` 能触发任何命令。因此 `--read-only`、工具注解与审计日志三者配合使用，而不是依赖调用方自律。

- **本地 stdio。** server 不监听网络，只通过父进程给它的 stdin/stdout 通信；生命周期由父进程控制，父进程退出即结束。没有网络攻击面。
- **只读与写工具区分。** 每个工具与命令都带只读标志；`--read-only` 启动时，写工具（`scenario.new/open/save`、`object.create/set/delete`、`access store:true`、`stkcraft_execute` 中非只读命令、写文件的 `stkcraft_screenshot`）回 `isError`，内容说明"server started read-only"。客户端也可依赖工具注解在调用前确认。
- **bridge 模式认证。** 与控制通道同一 token：server 从 settings 目录读 token 文件，每个请求带上；token 不写入日志、不出现在任何结果中。读不到 token 时 bridge 启动失败，而不是降级为无鉴权。
- **审计日志。** 每次 `tools/call` 追加一行到 settings 目录的 `mcp-audit.log`：时间、工具名、参数键（不含值）、结果（ok/error 码）、耗时、会话模式；上限 10 MiB、轮转 3 份。日志不含 token 与文件内容。
- **路径与权限。** headless 与 bridge 都以启动用户的权限运行；文件路径参数由调用者给出，V0.1.0 不限制目录（这是已记录缺口，列入 [gaps.md](gaps.md)），因此不应把 server 暴露给不可信客户端。bridge 模式下文件由桌面应用写，受同样的用户权限约束。
- **资源上限。** 单消息 8 MiB、响应 64 MiB、采样内联 100,000 点、报告 100,000 行、截图 8192×8192；超限回 `isError` 或 JSON-RPC 错误，不崩溃、不 OOM。
- **取消。** `notifications/cancelled` 尽力取消正在执行的工具：计算类工具在下一个检查点停止，场景不留半成品；取消后的响应不再发送。
- **AI 与资料库边界。** AI 默认关闭；`stkcraft_ai_ask` 要求事先由用户在本机完成 consent（通过 UI/CLI/控制通道，MCP 不提供同意工具），否则返回 `consent_required`；key 不通过 MCP 传输、不出现在工具参数或结果中。资料库工具只改索引与元数据，不改用户原文件；`stkcraft_standards_import` 拒绝目录遍历与超大文件。`stkcraft_ai_ask` 是唯一会访问网络的工具（`openWorldHint: true`），审计日志只记工具名与参数键，不记 prompt/回答正文，不含 key。
- **无隐藏能力。** 没有 sampling、文件系统浏览、shell 执行或网络访问工具；`stkcraft_execute` 只能调用命令注册表里的命令。

## 测试与离线

- **mock provider。** CI 用测试构建注入的 mock provider 覆盖流式/非流式、超时、429、5xx、结构错误与网络失败；断言没有真实网络请求。真实 DeepSeek 只在 owner 环境手动跑，不进 CI。
- **schema 与引用。** 每个工具都有严格参数测试（未知字段回 -32602）；引用格式用固定快照比对；哈希不匹配的引用必须显示 `citation_missing`。
- **consent 门控。** 未同意时 `stkcraft_ai_ask` 必须返回 `consent_required` 且零外发；MCP 不能自行授予 consent。
- **离线语义。** 断网时 `stkcraft_standards_*` 全部可用；`stkcraft_ai_ask` 回 `provider_offline` 并附 `localHits`；`stkcraft_ai_status` 报 `lastError`。
- **资料库回归。** 索引删除后可重建；重复导入得到相同 SHA-256；目录遍历、超大文件、无文本层 PDF 都被拒绝或跳过且不 panic。
- **只读服务器。** `--read-only` 拒绝 `stkcraft_standards_import` 等写操作，但允许检索、读取与 `stkcraft_ai_ask`（它不改本地场景；是否外发仍由 consent 决定）。
- **审计。** 每次 `tools/call` 记工具名与参数键，不记 prompt/回答正文，不含 key。

## 与 CLI、控制通道的关系

| MCP 工具 | headless 等价 | bridge 等价 |
|---|---|---|
| `stkcraft_scenario` | `scenario.*` 命令 / `project.inspect` | 同左，经 `engine.execute` |
| `stkcraft_object` | `object.*` | `object.*` |
| `stkcraft_propagate` | `propagator.compute` | `propagator.compute` |
| `stkcraft_access` | `access.compute` | `access.compute` |
| `stkcraft_report` | `report.compute`/`report.export` | 同左 |
| `stkcraft_screenshot` | `ui.render` | `ui.screenshot`/`ui.render` |
| `stkcraft_standards_import` | `standards.import` | `standards.import` |
| `stkcraft_standards_list` | `standards.list` | `standards.list` |
| `stkcraft_standards_search` | `standards.search` | `standards.search` |
| `stkcraft_standards_get` | `standards.get` | `standards.get` |
| `stkcraft_standards_provenance` | `standards.provenance` | `standards.provenance` |
| `stkcraft_ai_status` | `ai.status` | `ai.status` |
| `stkcraft_ai_ask` | `ai.ask` | `ai.ask` |
| `stkcraft_knowledge_search` | `knowledge.search` | `knowledge.search` |
| `stkcraft_knowledge_get` | `knowledge.get` | `knowledge.get` |
| `stkcraft_mathlib_lookup` | `mathlib.lookup` | `mathlib.lookup` |
| `stkcraft_mathlib_cite` | `mathlib.cite` | `mathlib.cite` |
| `stkcraft_skill_list` | `skills.list` | `skills.list` |
| `stkcraft_skill_get` | `skills.get` | `skills.get` |
| `stkcraft_execute` | `engine.execute` | `engine.execute` |

三者关系：CLI 是"一次进程跑一批命令"，MCP 是"一个会话接收多次工具调用"，控制通道是"长期运行的应用接受 JSON 行"。CLI 的 `mcp` 子命令提供 MCP 传输；MCP 的 bridge 模式提供控制通道客户端。命令注册表只有一份，因此工具的 `result` 字段与同名命令、同名控制方法一致；工具失败时把控制通道的 `error.code` 原样放在内容的开头，便于日志比对。

## Revision history
| 日期 | 变更 | 摘要 |
|---|---|---|
| 2026-11-08 | minor | 新增 6 个只读知识工具（stkcraft_knowledge_search/get、mathlib_lookup/cite、skill_list/get）与 3 个资源；全部 openWorldHint=false、无副作用，AI 关闭可用 |
| 2026-11-08 | minor | 新增 7 个资料库/AI 工具（stkcraft_standards_*、stkcraft_ai_ask/status）、资料库与 AI 资源、consent 前置与默认关闭规则、apiVersion 2 |
| 2026-11-08 | major | 初版：MCP 传输与版本、7 个工具、资源、示例会话、安全与权限、与 CLI/控制通道的关系 |