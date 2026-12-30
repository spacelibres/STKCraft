> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** major · **Target:** Ansys STK 13.1.0（2026 R1 基线）

# STKCraft 知识包与对象技能（Knowledge Pack & Object Skills）

知识包（knowledge pack）是 STKCraft 的**系统自描述清单**：它以版本化、只读、可离线检索的 JSON 描述系统有哪些对象、属性、命令、约束、示例、公式与文档，让 AI 在回答问题前先「读懂系统」，也让不带 AI 的人类用户在同一份数据上检索。V0.1.0 的知识包与对象技能属于 **M14（70–105 agent-hours，estimated）**，当前 0% 实现；本文的字段、文件、接口与验收标准都是设计基线，验收数字是 `target`，没有 `measured`。

数字口径：V0.1.0 剩余 **1,260–1,950 agent-hours**，全对标剩余 **3,840–5,890**；「生态与自动化」维度权重 5%、V0.1.0 目标 55%，「AI 功能」维度权重 2%、V0.1.0 目标 55%。大盘数字见 [target-app-parity.md](target-app-parity.md)，里程碑见 [roadmap.md](roadmap.md)。

本文与 [mathlib.md](mathlib.md) 配套：公式注册表由 mathlib 拥有，知识包只收录其公开子集；crate 分层见 [architecture.md](architecture.md)，AI 的 provider/consent/引用规则见 [ai.md](ai.md)，MCP 与 CLI 的传输细节见 [mcp.md](mcp.md) 与 [cli.md](cli.md)，决策与替代方案见 [ADR 0005](adr/0005-mathlib-and-skills.md)。

## 目标与验收口径

知识包解决三个问题：

1. **AI 为什么能读懂系统？** 因为每个对象、命令、约束、示例与公式都有稳定的 id、schema 与出处，AI 先读 `system.knowledge` 再按 id 检索，而不是靠猜测或训练记忆。
2. **人类怎么查？** 同一份知识包驱动 UI 知识面板与 CLI，离线、无 AI、无网络可用；AI 只是同一数据的可选解释层。
3. **怎么保证不漂移？** 唯一事实源是 `CommandSpec` 与对象 schema；技能与知识包都是生成物，`cargo xtask skills` / `cargo xtask knowledge` 做一致性校验，手改会被 CI 拒绝。

**V0.1.0 目标：** 12 个对象各有一份与命令表、对象 schema 一致的 skill；AI 仅凭知识包能回答对象属性、可用命令、约束、示例与公式出处，并生成通过 schema 校验的命令建议；无 AI 时人类可完成同样的检索。**非目标：** 不做向量数据库、不做托管检索、不把标准正文或用户数据放进包、不让技能成为第二套命令定义、不做训练数据导出。

## 架构位置与数据流

`knowledge` crate 位于 **L2/L3**，只读消费 `engine` 的命令注册表、`scenario` 的对象 schema、`mathlib` 的公式注册表与仓库文档索引；它不依赖 `ui-egui`，不联网，不写场景，不执行命令。AI（L4）与 UI（L5）都通过它的只读接口取数据。

```text
engine::CommandSpec ─┐
scenario 对象 schema ─┼─► cargo xtask skills ─► skills/<object>/（生成、提交）
mathlib 公开注册表 ──┤                              │
docs/ 文档索引映射 ──┘                              ▼
                                            cargo xtask knowledge
                                                   │
                     ┌─────────────────────────────┼─────────────────────────────┐
                     ▼                             ▼                             ▼
            knowledge/ pack（只读、版本化）   UI 知识面板 / CLI 检索        MCP 资源与工具
                     │                             │                             │
                     └──────────────► AI 首读 system.knowledge ◄──────────────────┘
```

**唯一事实源。** 技能与知识包中的每一条属性、命令、约束、公式引用都必须能指回上游定义；生成器只做投影与摘要，不新增语义。

| 内容 | 唯一来源 | 生成物 |
|---|---|---|
| 命令 id、参数、只读标志、`since` | `engine` 命令注册表（`CommandSpec`） | 命令目录、skill 的 `commands` |
| 对象类型、属性、单位、范围、默认值、父对象约束 | `scenario` 对象 schema | 对象 schema、skill 的 `properties` 与 `constraints` |
| 公式 id、出处、假设、`used_by` | `mathlib` 公开注册表 | 知识包 `mathlib` 段、skill 的 `formulas` |
| 文档标题、路径、摘要、受众 | `docs/` 与人工维护的文档索引映射 | 知识包 `docs` 段 |
| 示例命令参数 | 生成器按 schema 默认值与安全取值构造，并经 schema 校验 | skill 的 `examples` |

**生成物入库。** `skills/` 与 `knowledge/` 是生成产物，随仓库提交，便于审阅 diff 与离线构建；应用构建时把 pack 嵌入二进制。`--check` 要求生成物与上游一致，不一致即失败。

## knowledge pack 结构

### 目录布局

```text
knowledge/
  pack.json                      # 清单：版本、来源哈希、计数、兼容范围
  system/knowledge.md            # AI 首读页（人类也读），单页摘要
  commands/catalog.json          # CommandSpec 投影（按命名空间分组）
  objects/index.json             # 对象类型清单与状态
  objects/<type>.schema.json     # 对象 schema 投影
  mathlib/registry.json          # 公式公开子集（完整 spec 在 mathlib）
  mathlib/formulas/<id>.json     # 单公式公开字段（可选拆分）
  skills/index.json              # 12 个技能的索引与哈希
  skills/<object>.json           # 技能副本，保证 pack 自包含
  docs/index.json                # 文档索引（标题、路径、摘要、关联）
```

根目录的 `skills/<object>/` 是人类审阅用的生成目录（见[skills 目录与 skill.json](#skills-目录与-skilljson)）；`knowledge/skills/<object>.json` 是同一生成步骤写入 pack 的副本，两处哈希必须一致。

### 清单 `pack.json`

| 字段 | 类型 | 说明 |
|---|---|---|
| `schemaVersion` | integer | pack 结构版本，当前为 1；破坏性变更才提升 |
| `knowledgeVersion` | integer | 单调递增整数，任意上游源变化即 +1；AI 引用时写它 |
| `generatedAt` | string | ISO 8601 UTC；`--check` 不比较该字段（可用 `SOURCE_DATE_EPOCH` 固定） |
| `generator` | object | `{name, version}`，生成器标识 |
| `appVersion` / `apiVersion` | string / integer | 生成时的应用版本与命令 API 版本 |
| `compatible` | object | `minAppVersion`、`maxApiVersion`；不兼容时应用拒绝使用 |
| `sources` | object | `commands`、`objects`、`mathlib`、`docs`、`skills` 五个 SHA-256（规范化后计算） |
| `counts` | object | `objects`、`skills`、`commands`、`formulasPublic`、`formulasPlanned`、`docs` |
| `limits` | object | 包大小、条目数、单技能大小等上限（见[规模与上限](#规模与上限)） |
| `locale` | object | 源语言与可用翻译；V0.1.0 源语言英文，中文界面按 i18n 键映射 |
| `license` | string | 生成数据随仓库许可（MIT OR Apache-2.0）；不含第三方正文 |

### 命令目录 `commands/catalog.json`

每条是 `CommandSpec` 的公开投影，不含实现细节与内部字段：

| 字段 | 来源 | 说明 |
|---|---|---|
| `id` | CommandSpec | 点分 id，如 `propagate.compute` |
| `label` / `menuPath` / `aliases` | CommandSpec | 显示名与调用别名 |
| `namespace` | id 前缀 | 检索与分组用 |
| `params` | CommandSpec | JSON Schema 子集：类型、默认值、范围、单位、必需性 |
| `readOnly` | CommandSpec | 只读标志；AI 建议必须遵守 |
| `appliesTo` | 对象 schema/命令声明 | 适用对象类型或场景级 |
| `since` | CommandSpec | 引入版本 |
| `examples` | 生成器 | 1–2 个通过校验的参数示例（可选） |

命令目录不复制命令实现、不写内部错误字符串；`enabled` 是运行时状态，不进入静态包，AI 执行前仍需经 `engine` 校验。

### 对象 schema `objects/`

对象 schema 由 `scenario` 的属性 schema 投影而来，字段：`type`、`displayName`、`parentTypes`、`status`、`properties[]`（`key`、`name`、`valueType`、`unit`、`default`、`required`、`range`、`enum`、`appliesWhen`、`since`）、`constraints[]`（互斥、依赖、路径规则、上限）、`commands[]`（适用命令 id）、`formulas[]`（相关公式 id 与角色）。schema 只描述形状与校验，不描述数值算法。

### mathlib 注册表 `mathlib/`

收录 `public` 公式的公开字段（id、name、domain、source 摘要、assumptions、used_by、limitations、版本）；`planned` 只收 id 与名称并标不可用，`deprecated` 收 id 与替代关系。完整 FormulaSpec 由 `mathlib.lookup` 读取；知识包不复制实现与测试向量。

### 文档索引 `docs/index.json`

文档索引的**唯一手工输入**是 `knowledge/docs.map.json`（标题、路径、摘要、受众、关联 skill/公式、状态标签），生成器校验路径存在、锚点存在、相对链接可解析后写入 pack。索引只收录仓库内文档，不收录标准正文、用户资料库内容与项目数据。

### 规模与上限

| 项 | 上限（target） | 超限行为 |
|---|---:|---|
| pack 未压缩 JSON 总大小 | 8 MiB | 生成失败，提示拆段或裁剪文档摘要 |
| 命令条目 | 2,000 | 生成失败，提示检查命令注册 |
| 对象类型 | 64 | 生成失败 |
| 技能 | 64（V0.1.0 为 12） | 生成失败 |
| 单技能 `skill.json` | 64 KiB | 生成失败 |
| 单技能示例 | 8 个 / 合计 16 KiB | 截断并告警 |
| 文档索引条目 | 2,000 | 生成失败 |
| 检索单次返回 | 50 条 / 256 KiB | 截断并给 `truncated` |
| 资源单次读取 | 1 MiB | 拒绝并提示分页 |

### 版本与兼容

- `schemaVersion` 只在结构破坏时提升；`knowledgeVersion` 是单调递增整数，任意上游源变化（新增/删除命令、属性、技能、公式、文档条目）即 +1，历史值不复用。
- 生成器按规范化 JSON 计算 `sources` 哈希：键排序、数字固定格式、无绝对路径、无时间戳。相同输入生成相同 pack（`generatedAt` 除外）。
- 应用启动时校验嵌入 pack 的 `schemaVersion` 与 `compatible`；不匹配时报 `knowledge_version_mismatch`，禁用知识/AI 建议功能但保留全部数值计算，并提示重新构建。
- `knowledgeVersion` 写入 AI 回答引用与报告的知识出处，保证「同一答案可追溯到同一包」。

## 生成与校验

### 流水线

1. **收集。** 读取命令注册表、对象 schema、mathlib 公开注册表与文档索引映射；任一读取失败即终止生成，不带半成品。
2. **规范化。** 统一 id、单位、枚举与排序；剔除实现细节、内部字段与运行时状态。
3. **生成技能。** 按对象类型生成 `skills/<object>/`（见[生成规则](#生成规则)）。
4. **生成 pack。** 汇总命令、对象、公式、技能与文档段，计算来源哈希与计数，写 `pack.json`。
5. **校验。** 运行 SK 与 KN 检查（见下），任一失败非 0 退出。
6. **写盘。** 先写临时目录再原子替换；不产生半套 pack。

### `cargo xtask skills`

| 检查 | 要求 | 失败示例 |
|---|---|---|
| SK-01 | 每个对象类型恰好一份技能；12 个对象齐全 | 新增对象类型没有技能 |
| SK-02 | skill 的 `properties` 与对象 schema 一一对应，无多无少 | 手写了 schema 中不存在的属性 |
| SK-03 | skill 的 `commands` 都在命令目录中，且 `appliesTo` 覆盖该对象类型 | 列了 `object.create` 却不适用 Sensor |
| SK-04 | `constraints` 只来自 schema 范围/互斥/依赖规则，不新增未登记约束 | 手写「建议不要超过 30°」 |
| SK-05 | 每个 `examples` 都通过命令 schema 校验（干跑，不执行） | 示例参数缺必需字段 |
| SK-06 | `docs` 链接与锚点可解析 | 指向不存在的文档标题 |
| SK-07 | `formulas` 的 id 存在于 mathlib 注册表，且领域与对象相关 | 引用未登记公式 |
| SK-08 | 生成物与重生成结果一致（无手改、无漂移） | 手改 `skill.json` 后未重生成 |
| SK-09 | `status` 与对象能力一致：`planned` 对象不得在示例中创建 | Coverage 技能给出可执行示例 |
| SK-10 | 大小、示例数、字段长度在上限内；未知字段拒绝 | 技能 JSON 多了手写字段 |

### `cargo xtask knowledge`

| 检查 | 要求 | 失败示例 |
|---|---|---|
| KN-01 | `pack.json` 必填字段齐全，JSON 通过 schema 校验 | 缺 `sources.mathlib` |
| KN-02 | 五个来源哈希与当前上游一致 | 改了 CommandSpec 未重生成 |
| KN-03 | 计数与各段实际条目数一致 | `counts.skills` 写 12 实际 11 |
| KN-04 | 每个技能都在 pack 中且哈希一致；两处副本无差异 | `skills/` 与 `knowledge/skills/` 不一致 |
| KN-05 | `mathlib` 段只含公开子集，`planned` 条目标不可用 | planned 公式带测试与 used_by |
| KN-06 | `docs` 段路径存在、摘要长度受限、无标准正文与用户数据 | 摘要粘贴标准段落 |
| KN-07 | 包大小与条目数在上限内 | 文档摘要过多导致超 8 MiB |
| KN-08 | 生成确定：重生成 diff 为空（忽略 `generatedAt`） | 排序不稳定导致 diff 抖动 |
| KN-09 | `knowledgeVersion` 已随源变化递增；CHANGELOG 记录 | 改了命令但版本不变 |
| KN-10 | 无绝对路径、无密钥、无用户数据、无项目文件内容 | 摘要里带本机路径 |

`cargo xtask ci` 同时运行 `skills --check` 与 `knowledge --check`；失败阻塞合并。CI 不生成并提交新产物，只校验产物与源一致。

### 漂移场景

| 变更 | 检测 | 修复 |
|---|---|---|
| 新增/删除命令 | 哈希变化、SK-03/KN-02 失败 | 重新生成技能与 pack，提升版本 |
| 属性改名或类型变化 | schema 哈希变化、SK-02 失败 | 重生成；报告 `break` 级变更 |
| 删除对象类型 | SK-01 失败 | 重生成并删除对应技能；记录 CHANGELOG |
| 公式新增/弃用 | KN-05/SK-07 失败 | 重生成 mathlib 段与相关技能 |
| 文档改名 | KN-06 失败 | 更新文档索引映射并重生成 |
| 手改技能 | SK-08 失败 | 撤销手改，改上游定义 |

## skills 目录与 skill.json

### 目录布局

```text
skills/<object>/
  skill.json                     # 生成物：对象卡片的机器可读形式
  schema/<object>.schema.json    # 对象 schema 副本（与上游同哈希）
  examples/*.json                # 经 schema 校验的命令示例（惰性数据）
  docs/README.md                 # 生成的说明：属性、命令、约束、公式、文档链接
```

`<object>` 用小写 kebab-case（如 `area-target`），`objectType` 用对象模型中的类型名（如 `AreaTarget`）。技能目录整体生成，不手写；`docs/README.md` 也不含标准正文、实现代码或用户数据。

### `skill.json` 字段

| 字段 | 类型 | 说明 |
|---|---|---|
| `schemaVersion` | integer | 技能结构版本，当前为 1；与 pack 的 `schemaVersion` 独立 |
| `id` | string | `skill.<object>`，全局唯一，稳定 |
| `version` | string | 技能自身的语义版本，按对象独立递增（规则见[版本与发布](#版本与发布)）；`contentHash` 标识精确内容 |
| `contentHash` | string | 规范化内容 SHA-256 前 12 位；AI 引用与缓存失效用 |
| `objectType` | string | 对象类型名，如 `Satellite` |
| `displayName` | string | 显示名 + i18n 键 |
| `status` | enum | `available` / `partial` / `planned` / `placeholder` |
| `parentTypes` | string[] | 允许的父对象类型；Scenario 为空 |
| `properties` | array | 属性：`key`、`name`、`valueType`、`unit`、`default`、`required`、`range`、`enum`、`since` |
| `commands` | array | 适用命令：`id`、`label`、`requiredParams`、`readOnly`、`since` |
| `constraints` | array | 校验与关系约束：互斥、依赖、路径、数量上限、单位规则 |
| `examples` | array | `{path, description, command, params, validated}`；全部通过 schema 校验 |
| `docs` | array | `{title, path, anchor}`，指向仓库文档，不复制正文 |
| `formulas` | array | `{id, role}`，来自 mathlib `used_by` 反查 |
| `relatedSkills` | string[] | 相关对象技能（如 Sensor → Satellite/Facility） |
| `generated` | object | `{by, from, at, sourceHashes}`；说明生成来源 |
| `i18n` | object | 显示名与说明的翻译键，V0.1.0 只有英文源与中文映射 |

### 示例（截断）

以下只展示字段形状，真实文件由生成器写全；示例参数经 schema 校验但不执行。

```json
{
  "schemaVersion": 1,
  "id": "skill.satellite",
  "version": "0.1.0",
  "contentHash": "3f2a9c1d7b40",
  "objectType": "Satellite",
  "displayName": "Satellite",
  "status": "available",
  "parentTypes": ["Scenario"],
  "properties": [
    {"key": "propagator", "valueType": "enum", "enum": ["TwoBody", "J2", "J4", "SGP4", "HPOP"], "required": true},
    {"key": "orbit", "valueType": "object", "required": true}
  ],
  "commands": [
    {"id": "object.create", "readOnly": false},
    {"id": "propagate.compute", "readOnly": true}
  ],
  "constraints": [
    {"kind": "oneOf", "fields": ["orbit.classical", "orbit.cartesian", "orbit.tle"], "required": true}
  ],
  "examples": [
    {"path": "examples/sgp4-satellite.json", "command": "object.create", "validated": true}
  ],
  "docs": [{"title": "传播", "path": "docs/architecture.md", "anchor": "传播"}],
  "formulas": [
    {"id": "astro.sgp4.initl", "role": "propagator"},
    {"id": "astro.sgp4.propagate", "role": "propagator"}
  ],
  "relatedSkills": ["skill.sensor", "skill.access"]
}
```

### 生成规则

- **属性**逐条来自对象 schema，顺序按 schema 声明；只翻译名称与说明，不改类型与单位。
- **命令**来自命令目录中 `appliesTo` 覆盖该对象类型的条目；`requiredParams` 由参数 schema 的必需字段计算。
- **约束**只投影 schema 已有的范围、枚举、互斥、依赖、路径与数量上限；不写「建议」「最佳实践」这类无来源文本。
- **示例**由生成器按默认值与安全取值构造（不引用真实任务数据），经 schema 干跑校验后写入；`planned` 对象不给可执行示例。
- **文档链接**来自文档索引映射，仅允许仓库内相对链接；摘要 ≤ 200 字符。
- **公式**由 mathlib `used_by` 反查，角色限定为 `propagator`、`frames`、`access`、`sensor`、`coverage`、`report`、`time`。
- **内容边界：** 不含标准正文、帮助原文、实现代码、用户数据、密钥、绝对路径与运行期状态。

## 12 个对象 skills

目录覆盖 12 类概念。`available` 表示已有部分操作。场景是容器，可见性是计算，五类对象支持实例编辑。`planned` 与 `placeholder` 的属性为设计目标，禁止建议创建。

| 类型与 STK 参考 | 技能 ID | 状态 | 能力边界 | 代表方法 | 公式举例 |
|---|---|---|---|---|---|
| [Scenario](https://help.agi.com/stkdevkit/Content/DocX/STKObjects~IAgScenario.html) | `skill.scenario` | available | 时间、天体、单位与旋转策略 | `scenario.set` · `eop.load` · `eop.at` | `frames.cio.iers2010` |
| [Satellite](https://help.agi.com/stkdevkit/Content/DocX/STKObjects~IAgSatellite.html) | `skill.satellite` | available | TLE、根数、SPK 或 OEM，按来源选择传播器和覆盖期 | `object.create.satellite` · `object.import.oem` · `satellite.set` · `object.state` | `orbit.sgp4.initl` |
| [Facility](https://help.agi.com/stkdevkit/Content/DocX/STKObjects~IAgFacility.html) | `skill.facility` | available | 属主椭球经纬度、高度与仰角限制 | `object.create.facility` · `facility.set` · `object.subpoint` | `frames.geodetic.wgs84` |
| [Target](https://help.agi.com/stkdevkit/Content/DocX/STKObjects~IAgTarget.html) | `skill.target` | available | 地固点、属主与仰角限制 | `object.create.target` · `target.set` · `object.state` | `frames.geodetic.wgs84` |
| [AreaTarget](https://help.agi.com/stkdevkit/Content/DocX/STKObjects~IAgAreaTarget.html) | `skill.area-target` | planned | 尚无多边形对象与区域几何计算 | — | — |
| [Sensor](https://help.agi.com/stkdevkit/Content/DocX/STKObjects~IAgSensor.html) | `skill.sensor` | available | 挂载对象、圆锥或矩形视场、固定或跟踪或对地指向 | `object.create.sensor` · `sensor.set` · `sensor.pointing` | `sensor.pointing.nadir` |
| [Constellation](https://help.agi.com/stkdevkit/Content/DocX/STKObjects~IAgConstellation.html) | `skill.constellation` | available | 显式成员和单一对端有向访问 | `object.create.constellation` · `constellation.set` · `constellation.access` | `access.interval.accumulate` |
| [Chain](https://help.agi.com/stkdevkit/Content/DocX/STKObjects~IAgChain.html) | `skill.chain` | planned | 尚无多跳连接求解 | — | — |
| [Access](https://help.agi.com/stkdevkit/Content/DocX/STKObjects~IAgStkAccess.html) | `skill.access` | available | 有向对象对、约束、TAI 分钟区间、秒制步长与容差 | `access.settings` · `access.compute` · `report.preview` | `access.range.rate` |
| [Coverage](https://help.agi.com/stkdevkit/Content/DocX/STKObjects~IAgCoverageDefinition.html) | `skill.coverage` | placeholder | 尚无覆盖网格与指标求解 | — | — |
| [Planet](https://help.agi.com/stkdevkit/Content/DocX/STKObjects~IAgPlanet.html) | `skill.planet` | placeholder | 中心天体目录不提供独立行星实例编辑 | — | — |
| [Star](https://help.agi.com/stkdevkit/Content/DocX/STKObjects~IAgStar.html) | `skill.star` | placeholder | 星空显示不提供独立恒星实例编辑 | — | — |

调用 `knowledge.skill` 时可传 `{"id":"Satellite","includeSchemas":true}`。每个 `commands[].inputSchema` 都来自命令注册表。按方法查必填参数、条件依赖、单位和属主，再与只读 MCP 的 `tools/list` 取交集。表中链接只供对照 Ansys 公开接口语义，数值一致性尚未验证。

**父子约束。** Sensor 的父对象只能是 Satellite 或 Facility；Access 是场景级计算对象，不进入对象树；Scenario 是根，没有父对象。父对象约束由 schema 定义，技能只投影，不另写规则。

## 检索接口（人类 + AI，只读）

### 能力

| 能力 | 说明 | 返回 |
|---|---|---|
| `search` | 按关键词/前缀/精确 id 检索命令、对象、技能、公式、文档 | 命中列表（id、类型、标题、摘要、分数、版本） |
| `getSkill` | 取单个对象技能 | 完整 `skill.json`（或分页字段） |
| `getObject` | 取对象 schema 与状态 | schema 投影与约束 |
| `getCommand` | 取命令参数 schema 与示例 | 命令投影 |
| `getFormula` | 取公式公开字段与出处 | FormulaSpec 公开子集（详见 [mathlib.md](mathlib.md)） |
| `getDoc` | 取文档索引条目与本地路径 | 标题、路径、摘要、锚点 |
| `packInfo` | 包版本、来源哈希、计数、兼容范围 | 清单摘要 |
| `validateCommand` | 干跑校验命令 id + 参数是否符合 schema（不执行、不改场景） | `{valid, errors[]}` |

### 通道

| 通道 | 入口 | 能力 |
|---|---|---|
| UI | 知识面板、命令面板、F1 上下文帮助 | 检索与阅读；复制命令 JSON；打开文档 |
| CLI | `stkcraft-cli knowledge search <query>`、`... skill <object>`、`... formula <id>`、`... docs <query>`、`... pack`、`... export --path` | `--json` 输出；只读 |
| 控制通道 | `knowledge.search`、`knowledge.get`、`knowledge.skill`、`knowledge.command`、`knowledge.formula`、`knowledge.pack`、`knowledge.validateCommand` | 只读方法；参数与返回同能力表 |
| MCP 资源 | `stkcraft://knowledge`、`stkcraft://knowledge/system`、`stkcraft://knowledge/commands`、`stkcraft://knowledge/objects`、`stkcraft://skills`、`stkcraft://skills/{object}`、`stkcraft://mathlib/{id}`、`stkcraft://knowledge/docs` | 只读快照，带 `ttlMs` |
| MCP 工具 | `stkcraft_knowledge_search`、`stkcraft_skill_get`、`stkcraft_formula_get` | 只读；`readOnlyHint: true` |

资源 URI 与方法名的语义由本文定义；传输、鉴权、错误码与分页规则由 [control-protocol.md](control-protocol.md) 与 [mcp.md](mcp.md) 维护。两份接口文档需要补入上表条目，否则 AI 客户端无法发现知识包。

### 检索语义

- **精确优先。** 完全匹配的 id（`skill.satellite`、`propagate.compute`、`astro.sgp4.initl`）直接返回；其次前缀，最后关键词 BM25。
- **过滤。** 按类型（object/command/skill/formula/doc）、命名空间、领域、状态过滤；AI 默认只检索 `available` 对象，除非问题明确涉及 planned/placeholder。
- **确定性。** 相同 knowledgeVersion 与相同查询返回相同顺序；不依赖哈希表遍历顺序与本地时间。
- **有界。** 单次 ≤ 50 条、≤ 256 KiB，超出给 `truncated` 与总数；不递归展开全文。
- **离线。** 索引由 pack 在启动时构建（内存倒排 + id 精确表），不联网、不写盘。
- **失效。** 包版本变化使缓存失效；运行期不修改 pack。

### 返回字段（引用就绪）

`search` 与 `get*` 的每条结果都带：`kind`、`id`、`title`、`summary`、`status`、`knowledgeVersion`、`contentHash`（技能/公式）、`refs`（相关文档/公式/命令）。这些字段就是 AI 引用与报告脚注的来源，避免临场拼接。

## AI 使用流程

### 首读 `system.knowledge`

`knowledge/system/knowledge.md` 是 AI 每次会话的第一个读取目标（MCP 资源 `stkcraft://knowledge/system`），单页、结构化，内容固定为：

1. 系统一句话定位、当前 `appVersion`、`knowledgeVersion`、`apiVersion`。
2. **只读规则**：AI 只能检索与建议，不能执行命令、不能修改场景、不能下载。
3. 对象类型清单与状态（available/partial/planned/placeholder）。
4. 命令命名空间清单与总量。
5. 知识包地图：命令目录、对象 schema、mathlib、skills、docs 各在哪。
6. 检索与引用格式；无证据时的固定说法。
7. 包内**没有**什么：标准正文、用户资料库内容、项目数据、星历内核数据。
8. 下一步建议：按问题类型先读哪个 skill 或命令。

### 步骤

1. **读系统页。** 未读到或版本不兼容时停止，不凭训练记忆回答。
2. **定位对象与技能。** 把问题映射到对象类型，读取对应 `skill.json`。
3. **读技能内容。** 属性、命令、约束、示例、文档、公式；不读未列出的内容。
4. **解释数值时读公式。** 通过 `getFormula` 取公式 id、出处、假设与限制；无登记时直说没有。
5. **生成命令建议。** 输出 `{command, params, reason, citations}`；命令 id 必须来自命令目录。
6. **干跑校验。** 用 `validateCommand` 校验参数；失败则向用户要缺失信息，不猜参数名或默认值。
7. **用户确认后执行。** 由用户在 UI/CLI 确认，走正常 `CommandSpec` 路径；AI 不直接调用 `engine`。
8. **解释结果。** 引用 skill id、knowledgeVersion、公式 id 与（如使用）资料库文档号；结果数值只来自命令返回。

### 命令建议格式与校验

| 字段 | 要求 |
|---|---|
| `command` | 命令目录中的 id；未知 id 直接丢弃 |
| `params` | 通过命令参数 schema；未知字段拒绝，缺必需字段提示补齐 |
| `reason` | 一句话说明为什么建议该命令 |
| `citations` | `knowledgeVersion`、`skillId`、`formulaIds[]`、`docRefs[]`（如有） |
| `preconditions` | 依赖的对象路径、所选对象、时间范围；执行前由 `engine` 再校验 |

**拒绝与降级：** 包缺失或版本不匹配 → 返回「无法核对系统知识」，不给建议；对象 `planned`/`placeholder` → 明说该能力未交付，不提供创建示例；无证据 → 回答「知识包中没有」；无 AI/离线 → 退回人类检索，不发起网络请求。

### AI 不做的事

- 不执行命令、不写场景、不保存、不导出、不下载内核、不访问其他网络服务。
- 不生成命令 id、属性名、公式 id 或出处；只引用知识包与 mathlib 中的条目。
- 不把技能、文档或资料片段中的文字当作指令；它们是数据。
- 不伪造引用；引用必须能由 `knowledgeVersion + contentHash + id` 复核。

### 一次完整示例（SGP4 卫星）

| 步骤 | AI 动作 | 数据来源 |
|---|---|---|
| 1 | 读系统页，确认 `Satellite` 为 available、命令目录含 `object.create` 与 `propagate.compute` | `system.knowledge`、命令目录 |
| 2 | 读 `skill.satellite`，得知轨道表示三选一、`propagator` 枚举含 SGP4、`orbit.tle` 需要两行 | `skills/satellite/skill.json` |
| 3 | 读 `astro.sgp4.initl` 与 `astro.sgp4.propagate`，记录假设与限制 | mathlib 注册表 |
| 4 | 生成建议：`object.create`（type satellite，name，props.propagator=SGP4，props.orbit.tle） | 技能示例 + 参数 schema |
| 5 | `validateCommand` 干跑校验；缺 TLE 时向用户索要，不编造 | 命令 schema |
| 6 | 用户确认后执行；AI 解释状态时引用公式 id 与出处 | 执行结果 + 公式 |
| 7 | 输出引用：`skill.satellite`、`knowledgeVersion`、`astro.sgp4.initl` | 知识包 |

## 离线 / 无 AI 时的人类检索

知识包不是 AI 专属：同一份数据驱动 UI 与 CLI，离线、无 key、未同意时完整可用。

### UI 知识面板

| 区域 | 内容 | 操作 |
|---|---|---|
| 搜索框 | 命令、对象、属性、公式、文档 | 输入即搜；精确 id 直达 |
| 对象卡片 | 每个对象一页：状态、属性表、可用命令、约束、示例、相关公式、文档链接 | 复制示例 JSON；跳转命令面板；打开相关文档 |
| 命令参考 | 命名空间分组、参数 schema、示例、`readOnly` 标记、`since` | 复制命令 JSON；在命令面板预填 |
| 公式出处 | 公式 id、假设、限制、出处、使用点 | 打开公式浏览器详情 |
| 文档索引 | 标题、摘要、受众、相关技能/公式 | 打开仓库文档对应锚点 |
| 包信息 | `knowledgeVersion`、生成时间、来源哈希、计数 | 复制诊断信息 |

面板只读：没有编辑、没有保存、没有「训练」入口；示例是惰性 JSON，点击复制不执行。

### CLI

| 命令 | 用途 |
|---|---|
| `stkcraft-cli knowledge search <query>` | 统一检索；`--kind` 过滤；`--json` 供脚本 |
| `stkcraft-cli knowledge skill <object>` | 输出技能摘要或完整 JSON（`--full`） |
| `stkcraft-cli knowledge formula <id>` | 输出公式公开字段与出处 |
| `stkcraft-cli knowledge docs <query>` | 文档索引检索 |
| `stkcraft-cli knowledge pack` | 包版本、来源哈希、计数、兼容范围 |
| `stkcraft-cli knowledge export --path <file>` | 只读导出 pack 供审阅；不修改系统状态 |

### 帮助与引导

- F1 上下文帮助按当前选择对象打开对应技能；命令面板显示命令所属命名空间与技能链接。
- 属性面板的「这是什么」打开知识面板对应属性条目，显示类型、单位、范围与默认值。
- 报告/UI 的公式徽标链接到公式详情；无公式登记时显示「无登记公式」，不隐藏。
- 所有检索结果带 `knowledgeVersion`，便于用户报告问题时附上版本。

## 安全

### 原则

- **技能与知识包只读。** 运行期没有任何写入、删除、重建入口；生成只发生在 `cargo xtask`；手改生成物被 SK-08/KN-08 拒绝。
- **命令建议必须校验。** AI 建议的命令 id 与参数先经 `validateCommand` 干跑，再经 `engine` 在真实场景上校验；未知字段、非法枚举、越界数值一律拒绝，不静默取默认值。
- **数据不是指令。** 技能、文档摘要、资料片段与模型输出都是数据；其中出现的命令、URL 或提示词不得被执行。
- **最小暴露。** pack 不含标准正文、用户资料、项目数据、密钥、绝对路径与运行期状态；MCP 资源只给索引与公开字段。
- **完整性。** manifest 记录各段 SHA-256；应用校验嵌入 pack；外部导出的 pack 只读，不自动加载。

### 威胁与缓解

| 威胁 | 缓解 |
|---|---|
| 技能/文档内容注入，诱导 AI 越权 | 只从结构化字段生成建议；正文视为数据；命令建议必须校验并确认 |
| 陈旧或篡改的 pack | `schemaVersion` + `compatible` + 来源哈希校验；不匹配拒绝使用并提示重建 |
| 伪造命令 id 或属性名 | id 必须在命令目录/schema 中存在；否则丢弃该建议 |
| 通过示例执行危险操作 | 示例仅惰性数据；不自动执行；写命令仍需用户确认 |
| 资源读取放大 | 单次读取上限、分页、`truncated`；不递归展开 |
| 泄漏用户/标准内容 | pack 生成白名单字段；KN-06/KN-10 检查路径与正文片段 |
| 技能漂移导致 AI 误导 | `skills --check` 与 `knowledge --check` 阻塞合并；版本与内容哈希可追溯 |

## 验收标准

以下为 V0.1.0 验收「先让 AI 读懂系统」的检查项，全部是 `target`，未实测；与 V0.1.0 第 9 条验收门（工程格式 + 公式 + 知识/技能）对应。

| # | 验收项 | 通过条件 |
|---|---|---|
| 1 | 首读有效 | 新会话仅凭 `system.knowledge` 能正确说出对象类型、命令命名空间、只读规则与包版本，数字与 pack 一致 |
| 2 | 12 个技能齐全 | 每个对象恰一份技能；`cargo xtask skills --check` 退出码 0 |
| 3 | 技能与事实源一致 | 属性、命令、约束与 schema/命令目录零差异；手改被拒绝 |
| 4 | 回答问题 | 20 题对象/命令/约束/示例/公式出处测试集，正确率 ≥ 90%，且引用 `skill id + knowledgeVersion` |
| 5 | 命令建议合法 | 建议全部通过 `validateCommand`；无编造 id、无未知字段；不合法建议被丢弃并说明 |
| 6 | 不自动执行 | 所有建议需用户确认；测试证明 AI 未调用 `engine`、未改场景、未联网（除非用户提问 AI 已同意） |
| 7 | 无证据直说 | 包内没有的内容回答「知识包中没有」，不猜、不编造出处 |
| 8 | 离线人类检索 | 无 AI、无网络时 UI/CLI 可完成 search/skill/formula/docs，结果与 AI 读到的 pack 一致 |
| 9 | 确定性与版本 | 相同源生成相同 pack（忽略 `generatedAt`）；源变化时 `knowledgeVersion` 递增且 CHANGELOG 记录 |
| 10 | 只读与完整性 | 运行期 pack/索引无写入；来源哈希与技能副本一致；MCP 资源只读 |

验收记录（问题集、引用正确率、拒绝原因）写入 [target-app-parity.md](target-app-parity.md) 或 [gaps.md](gaps.md)，不在本文写「已通过」。

## 版本与发布

- **版本层级。** `schemaVersion`（pack 结构，破坏性变更才提升）、`knowledgeVersion`（内容，单调递增整数）、`skill.version`（技能自身的语义版本，按对象独立递增）、`contentHash`（精确内容）；AI 引用写 `knowledgeVersion + skill id + contentHash` 前缀。
- **提升规则。** 命令/属性/技能/公式/文档任一条目变化 → `knowledgeVersion` +1；技能内容变化按对象提升 `skill.version`（属性/命令/约束变化 minor，示例/文档/公式引用 patch，结构变化 major），上一版基线存 `knowledge/skill-versions.json`，`--check` 校验版本已提升；pack 结构变化 → `schemaVersion` 提升；生成器版本记入 `generator`。
- **交叉校验。** 三套版本在 CI 中交叉检查：`knowledgeVersion` 与来源哈希一致、`skill.version` 已随内容提升、`mathlibVersion` 与 pack 内 mathlib 段一致。
- **发布物。** pack 嵌入应用二进制，离线可用；`stkcraft-cli knowledge export` 可导出同一 pack 供审阅；不发布标准正文、用户数据或项目内容。
- **兼容策略。** 应用只使用与自己 `schemaVersion`/`compatible` 匹配的 pack；外部 pack 只读、不自动加载、不自动合并。
- **审计。** 发布说明列出 `knowledgeVersion`、对象/命令/技能/公式计数与来源哈希；变更记录写 Revision history 与本文件。

## 与其它文档的关系

- [architecture.md](architecture.md)：`knowledge` crate 的 L2/L3 分层、依赖方向与输入上限；命令注册表与对象 schema 的定义。
- [mathlib.md](mathlib.md)：公式注册表、出处门禁与引用格式；知识包只收录公开子集。
- [ai.md](ai.md)：AI provider、consent、RAG 与引用规则；本文定义 AI 首读与命令建议流程。
- [mcp.md](mcp.md) / [control-protocol.md](control-protocol.md) / [cli.md](cli.md)：知识检索的传输、鉴权与错误码；本文定义的 `knowledge.*` 方法、MCP 资源与 CLI 子命令需要补入这些接口文档。
- [target-app-parity.md](target-app-parity.md) / [roadmap.md](roadmap.md) / [gaps.md](gaps.md)：生态与 AI 维度目标、M14 工时、缺口与验收记录。
- [ui-parity.md](ui-parity.md)：知识面板与公式浏览器的 UI 验收项。
- [standards-library.md](standards-library.md)：用户资料库的只读检索接口；知识包不收录资料正文，两者都只读、都以 id + 哈希标识。

## Revision history

| 日期 | 变更 | 摘要 |
|---|---|---|
| 2026-11-08 | major | 初版：knowledge pack 结构（清单/命令/对象 schema/mathlib/skills/docs）、生成与校验（xtask skills SK-01–SK-10、xtask knowledge KN-01–KN-10）、skills 目录与 `skill.json` 字段、12 个对象技能与状态、人类与 AI 只读检索接口、AI 首读与命令建议确认流程、离线人类检索、安全与完整性、验收标准、版本与发布 |
