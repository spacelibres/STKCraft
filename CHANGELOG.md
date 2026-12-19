# STKCraft 变更记录

记录每个已验证的内部迭代。版本含义为：大版本 / 中期版本 / 内部迭代。记录存在不代表已对外发布；正式发布另经人工验收。规则见 [版本控制](docs/versioning-and-changelog.md)。英文镜像见 [English](docs/en/CHANGELOG.md)。

历史 0.1.0–0.1.5 为 2026-11-09 根据 git 补录，保留真实版本，不虚构发布或补造遗漏的迭代号。

## [0.1.115] - 2026-12-19

### Changes

- 参数自描述覆盖全部命令：其余 40 个命令也声明了参数，现在 60 个命令全部有 schemars 生成的封闭 JSON Schema，`Engine::execute` 对所有命令在运行前拒绝未知键和非对象参数。`crates/engine/src/params.rs` 新增 31 个参数结构（按相同键集合并：例如 `ObjectName` 用于 `object.info`、`object.remove`、`object.delete`，`ObjectAtTime` 用于 `satellite.state`、`object.subpoint`，`SiteSet` 用于 `facility.set`、`target.set`，`NoParams` 用于 `scenario.info`、`scenario.demo`、`oem.reverify`、`edit.undo`、`edit.redo`）。
- 键集合来自对每个命令实际读取方式的逐一核对：40 个命令都只读取固定的顶层键，没有遍历参数对象或把整个参数对象交给其它解析器的情况。别名（如 `latDeg`、`centralBody`、`displayFrame`、`ut1`、`xp`、`yp`、`step`、`tolerance`、`elevationMask`、`importScenario`、`durationMinutes`、`epochTai`）照旧可用，在 Schema 中标为 `deprecated`；只在某些取值下读取的键（如 `propagator.set` 的 HPOP 选项、`sensor.set` 的视场与指向子键、`report.chart` 的访问参数）也都声明在内。
- `kernel.load` 的引擎内部标记 `__preparedManualSpk`（手动 SPK 加载的第二步）仍被接受，但用 `#[schemars(skip)]` 排除在公开 Schema 之外。
- 知识包版本 41：60 个命令都带 `paramSchema`，`requiredParams` 全部有值；`knowledge.status` 的 `describedCommands` 为 60。
- 没有新增或改动生产函数的逻辑与跟踪：只新增参数声明并把注册项从 `None` 改为声明；`validate_params`、`Engine::param_schema`、`params::spec` 等 0.1.114 的跟踪照样覆盖。

### Migration

- 行为变化（有意）：对这 40 个命令，多余的键与非对象参数现在被拒绝，以前会被静默忽略。仓库内的界面、命令行、控制通道、自动化与测试调用方已逐一核对，只发送命令本来就读取的键；只有两处测试例外，已改正：`param_spec_tests` 中故意给 `object.info` 多传 `bogus` 的宽松示例改为拒绝示例；`command_effect_tests` 给 `kernel.trajectory` 传的 `start`、`stop`（该命令从不读取，实际键为 `startEt`、`stopEt`）改为 `startEt`、`stopEt`、`stepSeconds`。
- 自动化通道对带 SHA-256 的手动 SPK 加载会绕过 `Engine::execute` 直接处理参数，这条路径上多余的键不经过新检查（行为与以前相同）。
- 知识包版本 41；项目文件格式不变（schema 13）。没有新依赖。

### Validation

- `param_spec_tests` 改为覆盖全部 60 个命令：每个命令都已描述且 Schema 为封闭对象、必需键都是属性、每个属性都有说明；`object.info`、`report.chart`、`kernel.bind_gm` 的必需键，五个无参数命令的属性数为 0，`kernel.load` 的内部标记不出现在 Schema 中；60 个命令的空值与 `{}` 结果和错误类别相同；新增的别名与规范键调用（`object.create.target`、`target.set`、`facility.set`、`access.settings`、`eop.set`、`frame.set`、`object.state`、`propagate.track`、`object.visible`、`scenario.set`、`units.set`、`time.format`、`time.set`、`object.rename`、`edit.undo`、`edit.redo`、`body.set`）在示例场景上成功；`object.info`、`time.set`、`kernel.trajectory`、`edit.undo`、`units.set`、`report.chart`、`scenario.set`、`object.delete` 带未知键被拒绝，会话不变，消息含键名不含值，被拒的图表不写文件；知识包 `describedCommands` 为 60、每个目录条目都有 Schema；未描述路径直接调用 `validate_params` 检查。
- 变异检查 6 项（脚本在仓库外，恢复后源码逐字节一致）：`TimeSet` 去掉 `deny_unknown_fields`；删去 `kernel.load` 的内部标记字段（被手动 SPK 加载测试抓住）；`object.info` 改回未描述；删去 `eop.set` 的别名 `ut1`；`time.set` 的 `minutes` 改为非必需；删去 `access.compute` 的别名 `start`。均使测试失败。
- 整个工作区 `cargo test` 在新检查下 994 项通过、22 项忽略，说明仓库内没有调用方被拒。
- 完整本地 `cargo xtask ci` 通过（Windows，Rust 1.99）：fmt、`clippy -D warnings`、全工作区测试 994 项通过、22 项忽略（需外部内核或特定 GPU，未启用）、mathlib 门禁、知识包（版本 41，已是最新）、WASM 检查（仍有 0.1.106 起已存在的 `import_oem_path` 未使用告警，不阻断）、54 份双语文档、22 个包的分层、资源与 changelog 检查。Rust 1.100.1 下整个工作区 `clippy --all-targets -D warnings` 0 个错误（只剩 0.1.112 已记录的 3 个清单告警），整个工作区 `cargo test` 994 项通过、22 项忽略。GitHub CI 在 PR 上运行，结果以 PR 为准。

### Limitations

- Schema 只检查键名；类型、范围、嵌套结构与“`body` 或 `parentBody` 二选一”这类关系仍由命令自身检查，Schema 只作说明。`scenario.set` 的 `display` 对象内部的键不做未知键检查（与以前相同）。MCP 仍只开放 14 个工具，用 rmcp 重写并按效果开放其余命令在 B 阶段。0.1.112 列出的清单告警与 `OemEphemeris::uncovered` 等函数的跟踪仍待另行处理。STK 对照测量未运行。

## [0.1.114] - 2026-12-19

### Changes

- 参数自描述：命令现在可以声明自己的参数。新增 `crates/engine/src/params.rs`，用 schemars（MIT）为每个已描述的命令生成 JSON Schema（draft 2020-12，内联，`additionalProperties: false`），属性带说明、单位与默认值；`CommandSpec` 新增 `params`。第一批描述 20 个命令：MCP 的 14 个工具、`ai.status`、`ai.ask` 以及 `standards.mount`、`standards.status`、`standards.search`、`standards.get`，其余 40 个暂为未描述。这是 AI/MCP 计划 A 阶段的第二部分：AI 和 MCP 从命令本身读取参数，不再另抄一份。
- 参数检查：`Engine::execute` 在命令运行、生成撤销快照之前检查已描述命令的参数。不认识的键，或既不是对象也不是空值的参数，返回 `invalid params`，错误只说出键名，不回显值；会话保持不变。类型、取值范围和嵌套结构仍由各命令按原来的方式检查，所以除未知键外，以前能用的输入都不会被拒。别名（如 `latDeg`、`parentBody`、`start`、`rel_tol`）作为单独的参数保留，在 Schema 中标为 `deprecated`，`required` 只列规范键名。
- 新增 `Engine::param_schema(id)`。知识包的 `CommandInfo` 新增 `paramSchema`，`requiredParams` 改由 Schema 的 `required` 生成（以前一直为空）；`knowledge.status` 新增 `describedCommands`。
- MCP：`stkcraft-cli mcp` 的 `tools/list` 改用引擎生成的 Schema，删除 14 份手写 Schema。手写版已与实际不符，例如 `access.compute` 缺少 `stepSeconds`、`toleranceSeconds` 及别名，`report.generate` 缺少 `windows`、`from`、`to`、`path` 等。
- DEBUG：新增 `engine::validate_params`（命令命名空间、是否已描述、参数种类 null/object/other 与键数；`ok` 或错误类别 `not_an_object`、`unknown_parameter`）、`engine::Engine::param_schema`（命名空间；属性数与必需键数，或 `not_described`）、`engine::params::schema_of`（属性数与必需键数）与 `knowledge::CommandInfo::with_param_schema`（属性数；必需键数，或 `not_an_object`）；`check_with` 以 `validate_params` 为跟踪边界。`engine::knowledge_commands` 的跟踪新增已描述命令数。均不记录键名、值、id 或名称。按 PR 评审意见，改动过的 `cmd_knowledge_status`、新增的 `params::spec`、`property_count`、`required_keys` 与命令行的 `mcp_tools`、`mcp_tools_call` 也有了自己的跟踪：`engine::cmd_knowledge_status`（知识包版本、命令数与已描述数，或错误类别）、`engine::params::spec`（参数结构的类型名）、`engine::params::property_count` 与 `engine::params::required_keys`（键是否存在；计数）、`cli::mcp_tools`（工具数与已描述数）、`cli::mcp_tools_call`（是否带参数；结果 `ok`、`invalid_request`、`unknown_tool` 或 `engine_error`），同样不记录工具名、键名或值。

### Migration

- 行为变化（有意）：对上述 20 个命令，多余的键与非对象参数现在被拒绝，以前会被静默忽略。仓库内的界面、命令行、自动化与测试调用方已逐一核对，只发送命令本来就读取的键。`kernel.state` 的诊断测试原本多传一个 `token` 键来证明密钥不进日志，现拆为两项：数值跟踪照旧；多余的键被拒绝且 `secret` 不出现在日志中。
- 开启 `--debug-log` 时，每次执行命令多一条 DEBUG 记录 `engine::validate_params`。
- 知识包版本 40：`knowledge/commands/catalog.json` 中已描述的命令新增 `paramSchema`，`requiredParams` 有值；读取旧包时这两个字段为空。项目文件格式不变（schema 13）。
- 新依赖 schemars 1.2.3 与 schemars_derive 1.2.3（MIT），以及 dyn-clone、ref-cast、ref-cast-impl、serde_derive_internals（MIT OR Apache-2.0），均在许可名单内；engine 新增直接依赖 serde。

### Validation

- 新增 engine 测试 9 项（`param_spec_tests.rs`）：恰好 20 个命令已描述，每个 Schema 是封闭的对象 Schema、无 `$schema`/`title`/`$defs`、必需键都是属性、每个属性都有说明；`access.compute`、`object.create.facility`、`object.create.satellite`、`report.generate`、`kernel.state`、`ai.ask`、`standards.get` 的必需键与别名标记；对 20 个命令，空值与 `{}` 的结果和错误类别相同，且检查不添加自己的错误；规范键与全部别名形式在示例场景上成功；5 个命令带未知键、4 种非对象参数被拒绝，会话不变，消息含键名不含值，未描述命令保持宽松；知识包 `describedCommands` 为 20、`requiredParams` 与 `paramSchema` 正确；四个新跟踪的成功与失败记录，不含键名或值。另有 diagnostics 测试 1 项（多余的键被拒绝且不入日志）与 CLI 测试 1 项（`tools/list` 的 14 个工具都用引擎 Schema，`access.compute` 的必需键为 from、to，未知键经 MCP 被拒且不回显值）。
- 变异检查 7 项（脚本在仓库外，恢复后源码逐字节一致）：`execute` 跳过检查；非对象当作空；`AccessCompute` 去掉 `deny_unknown_fields`；`kernel.state` 的 `target` 改为非必需；检查跟踪改名；知识包不附 Schema；`with_param_schema` 接受非对象。均使测试失败。
- 按 PR 评审意见补充：engine 测试 2 项（Schema 辅助函数与声明构造的跟踪只含计数与类型名；`knowledge.status` 的跟踪含版本与计数）与命令行单元测试 1 项（工具列表与四种调用结果的跟踪，不含工具名、键名或值）。第二组变异检查 7 项（五个新跟踪分别改名；`unknown_tool` 改为 `invalid_request`；`engine_error` 改为 `ok`）均使测试失败，恢复后源码一致。
- 加入新测试前，整个工作区 `cargo test` 981 项通过（界面、自动化、AI 与 CLI MCP 测试已在新检查下运行），说明仓库内没有调用方被新检查拒绝。
- 完整本地 `cargo xtask ci` 通过（Windows，Rust 1.99）：fmt、`clippy -D warnings`、全工作区测试 994 项通过、22 项忽略（需外部内核或特定 GPU，未启用）、mathlib 门禁、知识包（版本 40，已是最新）、WASM 检查（schemars 在 wasm32 下编译通过；仍有 0.1.106 起已存在的 `import_oem_path` 未使用告警，不阻断）、54 份双语文档、22 个包的分层、资源与 changelog 检查。Rust 1.100.1 下整个工作区 `clippy --all-targets -D warnings` 0 个错误（只剩 0.1.112 已记录的 3 个清单告警），整个工作区 `cargo test` 994 项通过、22 项忽略。GitHub CI 在 PR 上运行，结果以 PR 为准。

### Limitations

- 其余 40 个命令尚未描述，仍忽略未知键；后续按批补齐。Schema 只检查键名，类型、范围、嵌套结构与“`body` 或 `parentBody` 二选一”这类关系仍由命令自身检查，Schema 只作说明。MCP 仍是手写的 JSON-RPC（协议 2024-11-05），基于 rmcp 的重写在 B 阶段。0.1.112 列出的清单告警与 `OemEphemeris::uncovered` 等函数的跟踪仍待另行处理。STK 对照测量未运行。

## [0.1.113] - 2026-12-18

### Changes

- 命令效果：`CommandSpec` 新增 `effect`（`Effect::ReadOnly`、`Mutating`、`Destructive`、`External`），全部 60 个命令都已声明：只读 23、修改 26、破坏性 7、对外 4（`scenario.save`、`report.generate`、`report.chart`、`ai.ask`）。这是 AI/MCP 计划 A 阶段的基础：以后只读命令可以自动执行，其余命令汇成命令计划，经用户确认后才执行；分类只来自命令自己的声明，未声明的按修改处理。
- 知识包：删除 engine 中手写的 `command_is_mutating` 列表，目录中的只读标记改由声明的效果生成。旧列表把 10 个会改变会话、写文件或向外发送数据的命令错标为只读：`scenario.demo`、`scenario.set`、`scenario.save`、`oem.reverify`、`satellite.set`、`object.visible`、`report.generate`、`report.chart`、`kernel.bind_gm`、`ai.ask`。知识包的 `CommandInfo` 与 skill 中的 `SkillCommand` 新增 `effect` 字段；知识包版本 39。
- 版本统一：GitHub `main` 是唯一产品版本线。新增 `cargo xtask version remote-check [<ref>]`（默认 `origin/main`），只读 git 对象，要求本地版本等于该引用的版本或恰好是它的下一个版本，且本地 CHANGELOG 保留该引用的全部记录；候选版本必须从 rc.1 开始逐号递增（rc.N 之后只能是 rc.N+1 或正式版）；引用中不得出现选项形式、`:`、`..` 或其它字符。它由负责人在提交和合入前运行，不加入 `xtask ci`。版本文档新增“GitHub 是唯一版本线”一节，写明 main 的必需检查 `gate / gate (ubuntu-24.04)`，每轮规程第 1 步改为先拉取并从 `origin/main` 开分支。
- 本地仓库已按此规则整理（仓库外的操作，不影响公开历史）：本地 `main` 指向 GitHub `main`（0.1.112），删除 8 个与 GitHub 相同或已并入的本地分支，主工作目录切到 `main`，本地 solar-system 线改指 GitHub `archive/solar-system-overview`；原引用全部留作本地备份引用。
- DEBUG：新增 `knowledge::CommandInfo::new`、`knowledge::CommandInfo::mutating`、`knowledge::CommandInfo::with_effect`（命名空间或效果名；效果与只读标记，不记录命令 id 或名称）和 `engine::knowledge_commands`（命令数；各效果的计数），后者也是常量函数 `Effect::as_str`、`Effect::is_read_only` 的跟踪边界。knowledge 包新增依赖 `stkcraft-trace`。按 PR 评审意见，改动过的 `KnowledgePack::generate_with` 与 `Engine::new` 也有了自己的跟踪：`knowledge::KnowledgePack::generate_with`（对象、命令、公式、文档数与版本；技能、命令与只读命令数，或错误类别，取自新增的 `KnowledgeError::class`）与 `engine::Engine::new`（命令数与各效果计数），均不记录 id、名称或路径。

### Migration

- 知识包版本 39：`knowledge/commands/catalog.json` 与 `knowledge/skills/*.json` 的命令条目新增 `effect`；读取旧包时该字段为空字符串。上述 10 个命令的 `readOnly` 由 true 改为 false。项目文件格式不变（schema 13）。

### Validation

- 新增 engine 测试 6 项：命令 id 唯一且四种效果都有使用；上述 10 个命令不是只读，`ai.ask` 为对外、`object.delete` 为破坏性；在示例场景上逐个以空参数和代表参数运行全部只读命令，场景、修订号、时间、隐藏对象、撤销/重做深度、内核数与标准库挂载都不变，且至少 16 次调用成功；`knowledge.skill` 读出的每个命令的 `readOnly` 与 `effect` 等于声明；`engine::knowledge_commands` 的跟踪计数等于各效果的命令数（`with_effect` 记录受每函数 16 条上限约束，与 `suppressed` 计数相加等于命令数）；`with_effect` 的跟踪对只读与需确认两种结果都正确，且不含命令 id 或名称。
- 新增 xtask 测试 3 项：`remote-check` 接受相同版本、下一 PATCH/MINOR/MAJOR、下一 RC 及 RC 转正；拒绝落后、跳号、缺少远端记录和改日期的历史、远端 CHANGELOG 与清单版本不符；拒绝 `--upload-pack=x`、`-n`、`main:Cargo.toml`、`main..HEAD` 等引用，且不运行 git。对 `origin/main` 实际运行报告“same version”（0.1.112），对 `-n` 报错。
- 变异检查 4 项（脚本在仓库外，恢复后源码逐字节一致）：`ai.ask` 改为只读；`with_effect` 恒为只读；skill 不复制 `effect`；`is_read_only` 恒为 true。均使测试失败。
- 按 PR 评审意见补充：engine 测试 2 项（`Engine::new` 的跟踪计数等于各效果命令数；知识包生成成功时记录 12 个技能、命令数与只读命令数，版本为 0 与命令 id 重复时分别只记录 `invalid_version`、`duplicate_command`，不含 id 或名称）；xtask 测试 1 项（rc.1 到 rc.2 接受，rc.1 到 rc.100 与 0.1.112 到 0.2.0-rc.3 拒绝）。第二组变异检查 4 项（生成跟踪改名；错误类别合并；候选号比较改为 >=；`Engine::new` 跟踪改名）均使测试失败，恢复后源码一致。
- `cargo xtask layers` 通过（22 个包，knowledge 依赖 trace 合规），`cargo xtask docs` 通过（54 份双语文档）。
- å®æ´æ¬å° `cargo xtask ci` éè¿ï¼Windowsï¼Rust 1.99ï¼ï¼fmtã`clippy -D warnings`ãå¨å·¥ä½åºæµè¯ 980 é¡¹éè¿ã22 é¡¹å¿½ç¥ï¼éå¤é¨åæ ¸æç¹å® GPUï¼æªå¯ç¨ï¼ãmathlib é¨ç¦ãç¥è¯åï¼çæ¬ 39ï¼å·²æ¯ææ°ï¼ãWASM æ£æ¥ï¼ä»æ 0.1.106 èµ·å·²å­å¨ç `import_oem_path` æªä½¿ç¨åè­¦ï¼ä¸é»æ­ï¼ãåè¯­ææ¡£ã22 ä¸ªåçåå±ãèµæºä¸ changelog æ£æ¥ãRust 1.100.1 ä¸æ´ä¸ªå·¥ä½åº `clippy --all-targets -D warnings` 0 ä¸ªéè¯¯ï¼åªå© 0.1.112 å·²è®°å½ç 3 ä¸ªæ¸ååè­¦ï¼ï¼æ´ä¸ªå·¥ä½åº `cargo test` 980 é¡¹éè¿ã22 é¡¹å¿½ç¥ãGitHub CI å¨ PR ä¸è¿è¡ï¼ç»æä»¥ PR ä¸ºåã

### Limitations

- 参数自描述（schemars `ParamSpec` 与 `Engine::execute` 中的参数校验）推迟到 0.1.114。效果声明目前只用于知识包与测试；AI 与 MCP 按效果自动执行或请求确认在后续阶段实现。xtask 是开发工具，不带 DEBUG 跟踪。`remote-check` 不在共享 CI 中，需人工运行。0.1.112 列出的清单告警与 `OemEphemeris::uncovered` 等函数的跟踪仍待另行处理。STK 对照测量未运行。

## [0.1.112] - 2026-12-18

### Changes

- CI 修复：公开仓库 main（0.1.111）的首次 GitHub CI 在共享 gate 的 `cargo clippy --workspace --all-targets -D warnings` 步骤失败。CI 使用 Rust 1.100，本地默认 1.99；新版 clippy 报出旧代码中的 5 个错误，本地旧版不报。
- formats：OPM 协方差下三角写出处的双重下标循环触发 4 个 `needless_range_loop`（KVN `ccsds::write_opm` 与 XML `ndm_xml::write_opm_xml`）。新增 `covariance_lower_triangle`，按 CX_X 到 CVZ_VZ 的顺序给出（行, 列, 值），两个写出函数改用它；写出的字节不变。
- ui-egui：formats 修好后显露出 `save_recent_to` 的 `needless_bool`（只在 Windows 目标上触发，因为 unix 权限段被编译掉）。拆为外层 `save_recent_to` 与内层 `write_recent_file`，后者返回失败阶段；行为不变。
- render：PR 上的 Linux gate 中 3 个 automation 截图测试报 `resource unavailable: milkyway.jpg`。贴图已在仓库 `crates/render/assets/textures/` 中，但 `load_texture` 只向上找 6 层寻找含 `Cargo.toml` 的检出根；Rust 1.100 的 cargo 把测试程序放在 `target/debug/build/<包>/<hash>/out/`，检出根在第 7 层（另设 `CARGO_TARGET_DIR` 时第 8 层）。main 首次 CI 在 clippy 即停，测试未运行，所以此前未暴露。查找层数改为 10（`CHECKOUT_SEARCH_DEPTH`，与同文件另两个加载函数同样有界），候选目录生成拆为 `texture_candidates`，每个候选带来源类别；加载顺序与 `STKCRAFT_ASSETS_DIR` 优先规则不变。新增 `TextureError::class`。
- formats：按 PR 上的评审意见（函数诊断规则只允许常量函数与日志内部借用外层跟踪），`covariance_lower_triangle` 改为用 21 项（行, 列）常量表生成定长数组，不分配内存，并有自己的跟踪。
- DEBUG：新增 `formats::ccsds::write_opm`（是否有协方差、扩展字段数；输出字节数）、`formats::ndm_xml::write_opm_xml`（是否有协方差；输出字节数）、`formats::ccsds::covariance_lower_triangle`（矩阵行数；条目数、首末项的行列、非有限值个数，不记录数值）、`ui::save_recent_to`（项目数；是否保存、写入条数，或失败阶段 `create_dir`、`serialize`、`write`）、`ui::write_recent_file`（条目数；是否写入或失败阶段）、`render::texture_candidates`（是否给出可执行文件与工作目录、层数上限；候选数与检出根所在层）与 `render::load_texture`（固定列表中的贴图名、是否设置覆盖目录；来源类别与图像尺寸 px，或错误类别）。均不记录文本、对象名、项目名或路径。

### Migration

- 无。写出的 OPM 字节、最近项目文件和项目文件格式都不变（schema 13）。

### Validation

- 本地另装 Rust 1.100.1（默认工具链不变）复现：修复前 `cargo +1.100.1 clippy --workspace --all-targets -D warnings` 在 formats 报 4 个错误；formats 修好后在 ui-egui 报 1 个；全部修复后 0 个错误，只剩 3 个清单告警（xtask 未用的 `anyhow`，workspace.package 未用的 `authors`、`repository`），不阻断。
- 新增 formats 测试 4 项：KVN 与 XML 各一项完整 21 项协方差往返（各项值互不相同，写出顺序等于 CX_X…CVZ_VZ，解析回来不变）和一项跟踪测试（记录计数与字节数，不含对象名）。新增 ui-egui 测试 1 项：保存到新目录成功（10 项写入 8 项），父路径被文件占住时失败且阶段为 `create_dir`，跟踪不含路径或项目名。这些行为测试在修复前后都应通过，用来证明输出不变；修复本身由 clippy 结果证明。
- 变异检查（脚本在仓库外，恢复后源码一致）：formats 5 项（迭代少取对角线；行列互换；两个跟踪改名；XML 取错单元）与 ui-egui 3 项（跟踪改名；阶段名改错；外层恒返回 true）均使测试失败。
- 贴图查找复现：修复前 `cargo +1.100.1 test -p stkcraft-automation --lib screenshot` 中 3 个测试以 `milkyway.jpg` 不可用失败，测试程序位于 `debug/build/stkcraft-automation/<hash>/out/`；修复后 8 项全部通过。新增 render 测试 2 项：在临时检出目录中，`target/debug/deps`、`target/debug/build/pkg/hash/out` 与多一层目标目录三种布局都找到检出根的贴图目录，第 11 层以下找不到（查找有界），按工作目录给出两个候选；跟踪记录检出根层数 7、候选数、来源类别与错误类别，不含路径或非法名称。新增 formats 测试 1 项：迭代器跟踪记录 21 项、首项 (0,0)、末项 (5,5)、一个 NaN 计为 1 个非有限值，不含数值。ui-egui 测试补充 `ui::write_recent_file` 成功与 `create_dir` 失败的断言。
- 第二组变异检查 6 项（查找层数改回 6；删掉检出根候选；贴图名不经白名单记录；迭代器跟踪改名；首项改为末项；`write_recent_file` 跟踪改名，fmt 拆行后改用多行写法补跑）均使测试失败，恢复后源码一致。
- 完整本地 `cargo xtask ci` 通过（Windows，Rust 1.99）：fmt、`clippy -D warnings`、全工作区测试 968 项通过、22 项忽略（需外部内核或特定 GPU，未启用）、mathlib 门禁（20 个公式，文档同步）、知识包（版本 37，已是最新）、WASM 检查（仍有 0.1.106 起已存在的 `import_oem_path` 未使用告警，不阻断）、54 份双语文档、22 个包的分层、资源与 changelog 检查。Rust 1.100.1 下整个工作区 `clippy --all-targets -D warnings` 0 个错误（首次复跑时新测试辅助函数报 `unwrap_used`，测试模块按 render 现有写法加 allow 后消除），整个工作区 `cargo test` 968 项通过、22 项忽略。GitHub CI 在 PR 上运行，结果以 PR 为准。STK 对照测量未运行。

### Limitations

- 清单告警未处理。CI 使用不固定的 stable 工具链，以后的 clippy 版本可能再报新错误。0.1.108–0.1.110 已在 main 上的 `OemEphemeris::uncovered`、`engine::oem_utc_text`、`render::wrap_note`、`label_char_width` 仍只依赖外层跟踪，另开 PR 补齐。`universe/gpu.rs` 的 `load_user_galaxy` 仍查找 6 层，它读取的是不入库的可选用户资源，未修改。STK 对照测量未运行。

## [0.1.111] - 2026-12-18

### Changes

- 版本历史澄清与公开发布规则，为首次推送到公开仓库 `spacelibres/STKCraft` 做准备。用户决定以本线（0.1.110）为 main，历史不重新编号。
- 并行开发线 `codex/solar-system-overview` 在 2026-12-12 至 2026-12-13 记录的 0.1.56–0.1.90，与本记录中同号的条目不是同一版本：两条线自 0.1.70 时期分叉，同号条目的内容和日期都不同。该线以存档分支 `archive/solar-system-overview` 保存在公开仓库，只读，不再推进版本号；其界面与打包功能以后逐项经 PR 合入 main，每项取新的 PATCH 版本。
- 首次公开前，个人作者邮箱改写为 GitHub noreply 地址，所有提交号随之改变。本记录更早条目引用的提交号（“源提交”、文档分支整合等）指改写前的提交，在公开仓库中查不到；文件的 SHA-256 哈希不受影响。
- 文档：`docs/versioning-and-changelog.md` 及英文版新增“并行开发线与重号”“公开仓库与作者信息”两节：一条主线推进版本号，并行工作合入时才取版本号；重号以说明条目澄清，不改写历史；存档线命名 `archive/<名称>`；main 受保护、只经 PR 合入；公开提交使用 noreply 邮箱；内部版本不打 tag。状态行与修订记录已更新。

### Migration

- 应用代码与项目文件格式不变（schema 13）。本地旧分支的提交号与公开仓库不同，后续工作基于 `origin/main` 或存档分支，不要直接推送旧分支。

### Validation

- 只读核查：两条线的分叉点；同号版本 0.1.56–0.1.90 共 35 个，日期和内容不同；本记录中引用提交号的条目，中英文各 7 行。
- 完整本地 `cargo xtask ci` 通过（Windows）：fmt、`clippy -D warnings`、全工作区测试 960 项通过、22 项忽略（需外部内核或特定 GPU，未启用）、mathlib 门禁（20 个公式，文档同步）、知识包（文档索引变化，升为版本 37，已是最新）、WASM 检查（仍有 0.1.106 起已存在的 `import_oem_path` 未使用告警，不阻断）、54 份双语文档、22 个包的分层、资源与 changelog 检查。STK 对照测量未运行。

### Limitations

- 并行线的界面与打包功能尚未合入 main。重号只以说明澄清；`cargo xtask changelog --check` 不检查跨分支重号。STK 对照测量未运行。

## [0.1.110] - 2026-12-18

### Changes

- 界面修正（0.1.109 的后续）：PNG 导出（二维 ICRF 轨道视图与地球地图）的说明按固定 13 px 行距写成标签，而 `draw_label` 的底板高 20 px，相邻说明互相遮盖；每条标签又在 64 个字符处截断且不换行，长 OEM 空档错误会丢掉空档两端，窄图像中还会画出图外。
- render：新增 `note_labels`。说明按图像宽度减 16 px 在空格处换行（单词过长时硬断），每行不超过 64 个字符（`LABEL_MAX_CHARS`，`draw_label` 同样使用），各行按 22 px（`NOTE_LINE_PITCH`，20 px 底板加 2 px 间隙）排列，首行基线 24 px；某行底板会越出图像底部时，该行及其后各行不画。说明条数上限不变（轨道视图 5 条、地图 4 条），文字与颜色不变。`draw_label` 的底板不变。
- ui-egui：`report.rs` 两处导出改用 `note_labels`。
- DEBUG：`render::note_labels` 记录说明条数、图像宽高（px）与上限，输出完整画出的说明数、行数、舍弃的说明数及是否在底部截止；不记录说明文字（可能含对象名）。内部的 `wrap_note` 只在该边界内运行。
- gaps 行（界面一致性）由维护者批量更新。

### Migration

- 无。项目文件格式不变（schema 13）。导出 PNG 的说明现在换行且不再重叠。

### Validation

- 新增 render 测试 2 项：640 px 宽图像中约 190 字符的空档说明分为至少 3 行，每行在宽度内且不超过 64 个字符，各行拼回原文（空档两端都在）；相邻行间距至少 21 px（底板不重叠），首行底板不越出顶部；2000 px 宽时每行仍不超过 64 个字符；6 条说明只画 4 条；60 px 高的图像只画一部分且不越出底部；栅格化后前两行底板之间的第 27–28 行仍为背景色。跟踪记录条数与是否截止，不含说明文字。ui-egui 现有 21 项导出测试仍通过。
- 变异检查（6 项，脚本在仓库外，恢复后源码一致）：不换行；行距改回 13 px；去掉底部界限；去掉 64 字符上限；忽略条数上限；跟踪改名。各项均使测试失败。
- 应用检查：release 构建，控制通道驱动，无点击。导入两段 OEM、时间设为第 70 分钟后，`ui.screenshot` 被 automation 既有的“mars has no compatible state with kernel parent sun”策略拒绝（0.1.107 起已有，与本修改无关），且该路径不经过 `report.rs`；界面导出只能经菜单与文件对话框触发，需要点击，未在应用中检查。应用已按 PID 停止，没有新的错误日志。
- `cargo clippy -p stkcraft-render -p stkcraft-ui-egui --all-targets -D warnings` 无告警。
- 完整本地 `cargo xtask ci` 通过（Windows）：fmt、`clippy -D warnings`、全工作区测试 960 项通过、22 项忽略（需外部内核或特定 GPU，未启用）、mathlib 门禁（20 个公式，文档同步）、知识包（版本 36，已是最新）、WASM 检查（仍有 0.1.106 起已存在的 `import_oem_path` 未使用告警，不阻断）、54 份双语文档、22 个包的分层、资源与 changelog 检查。STK 对照测量未运行。

### Limitations

- 界面 PNG 导出的说明未在运行中的应用里目视检查，只由 render 单元测试与栅格检查覆盖。PNG 标签的内置字形只覆盖 ASCII，其他字符仍画成方框（原有限制）。STK 对照测量未运行。

## [0.1.109] - 2026-12-18

### Changes

- 界面修正：0.1.108 应用检查中，地球二维地图在 OEM 空档时刻显示三条说明，第三条（空档错误）按固定 15 px 行距画在地图图像上边缘，橙色文字压在极地白云上无法阅读。
- ui-egui：新增 `paint_map_notes`（`MAP_NOTE_LIMIT` = 4，上限不变）。每条说明按画布宽度换行（与三维视图一致），背后画半透明的画布色底板（颜色取自 `theme::Tokens::canvas`），按实际高度依次排列；超出画布底部的说明及其后各条不画。说明文字与颜色不变。
- DEBUG：`ui::paint_map_notes` 记录说明条数、画布宽高（px）与上限，输出已画与舍弃条数及排列总高度（px）；不记录说明文字（可能含对象名）。
- gaps 行（界面一致性）由维护者批量更新。

### Migration

- 无。项目文件格式不变（schema 13）。地图说明现在带底板，长说明会换行。

### Validation

- 新增 ui-egui 测试：400×300 画布上 6 条说明只画 4 条，底板都在画布内且互不重叠，长空档说明换行（高度大于一行的 1.5 倍），每条说明恰有一个底板与一个文字形状；60 px 高的画布只画 1–2 条且不越出底部；跟踪记录条数且不含说明文字。
- 变异检查（6 项，脚本在仓库外，恢复后源码一致）：去掉底板；不换行；不按高度排列；去掉 4 条上限；去掉底部界限；跟踪改名。各项均使测试失败。地图调用处本身不在单元测试中，由应用检查覆盖。
- 应用检查（release，控制通道驱动，无点击，仅截取窗口）：导入两段 OEM，时间设为第 70 分钟，三条说明都在深色底板上，空档错误完整可读，不再与地图混在一起；错误日志 5 条均为被拒绝的请求，无 panic；应用已按 PID 停止。
- `cargo clippy -p stkcraft-ui-egui --all-targets -D warnings` 无告警。
- 完整本地 `cargo xtask ci` 通过（Windows）：fmt、`clippy -D warnings`、全工作区测试 958 项通过、22 项忽略（需外部内核或特定 GPU，未启用）、mathlib 门禁（20 个公式，文档同步）、知识包（版本 36，已是最新）、WASM 检查（仍有 0.1.106 起已存在的 `import_oem_path` 未使用告警，不阻断）、54 份双语文档、22 个包的分层、资源与 changelog 检查。STK 对照测量未运行。

### Limitations

- PNG 导出的说明仍按固定行距写成标签，没有底板，未在本轮修改。STK 对照测量未运行。

## [0.1.108] - 2026-12-18

### Changes

- 计划阶段 P1b/P3（科学交换），CCSDS OEM 星历导入的修正：应用检查中，落在 OEM 整个可用区间之内、但位于两段之间空档的时刻被报告为 `outside OEM coverage`，并给出整个区间，与该时刻在区间内相矛盾。现在空档单独报告，并给出空档两端。
- formats：`OemErrorKind` 新增 `CoverageGap { previous_stop, next_start }`，类别 `coverage_gap`，`segment` 为空档之后的段。请求时刻在第一段开始之前或最后一段结束之后时仍为 `outside_coverage`。段间仍不插值。
- engine：OEM 卫星的状态、报告与访问在空档内返回“<卫星>: no OEM data between segments from <UTC> to <UTC> (OEM coverage <开始> to <结束>)”；区间外的 `outside OEM coverage` 文本不变。
- DEBUG：`formats::oem::OemEphemeris::state_at` 的跟踪记录在空档内给出类别 `coverage_gap` 与段号。新函数 `OemEphemeris::uncovered` 与 `engine::oem_utc_text` 只在已跟踪的 `formats::oem::OemEphemeris::state_at` 与 `engine::oem_state` 边界内运行。不记录路径或名称。
- 文档：`docs/coordinate-systems.md`、`docs/control-protocol.md` 及英文版说明空档错误。gaps 行 FF3 由维护者批量更新。

### Migration

- 对 `OemErrorKind` 做穷尽匹配的代码需要新增 `CoverageGap` 分支。空档内时刻的错误文本由 `outside OEM coverage` 改为 `no OEM data between segments`。项目文件格式不变（schema 13）。

### Validation

- 新增 formats 测试：两段（0–60 s、80–120 s）之间的 60 s 后 1 ns、70 s、80 s 前 1 ns 返回 `coverage_gap`，段号为 1，空档两端为 60 s 与 80 s；两段端点仍有状态；首段之前与末段之后仍为 `outside_coverage`；跟踪记录类别与段号。新增 engine 测试：导入两段 OEM（0–30 min、40–60 min），空档内（含距两端 1 s 处）状态的错误给出两端 UTC 且不含 `outside OEM coverage`；区间之后仍为 `outside OEM coverage`；跨越空档的报告返回空档错误。
- 变异检查（6 项，脚本在仓库外，恢复后源码一致）：从不识别空档；段号取前一段；空档两端互换；引擎退回旧文本；类别改名。这五项均使至少一项测试失败。第六项去掉 `epoch < after.useable_start` 判断后测试仍通过：`state_at` 只在没有可用区间包含该时刻时调用 `uncovered`，此时“最后一个在请求前结束的段”的下一段必然在请求之后开始，该判断不可能为假，属等价变异，作为防御保留。
- `cargo clippy -p stkcraft-formats -p stkcraft-engine --all-targets -D warnings` 无告警。
- 完整本地 `cargo xtask ci` 通过（Windows）：fmt、`clippy -D warnings`、全工作区测试 957 项通过、22 项忽略（需外部内核或特定 GPU，未启用）、mathlib 门禁（20 个公式，文档同步）、知识包（版本 36，已是最新）、WASM、54 份双语文档、22 个包的分层、资源与 changelog 检查。STK 对照测量未运行。

### Limitations

- 空档内仍不插值，也不给出状态。修正后未在应用中重新检查。精度标为 `unverified`；STK 对照测量未运行。

## [0.1.107] - 2026-12-17

### Changes

- 计划阶段 P1b/P3（科学交换），用户选定的 CCSDS OEM 星历导入的第五步：绘制 OEM 卫星的星下点轨迹与三维轨道路径。用户决定：画出卫星在场景时间范围内的整个 OEM 可用区间，最多约 2000 个均匀采样点（短文件更密），没有数据处断开，区间外不画，轨迹不随时间动画移动。
- render：新增 `oem_track_minutes`：采样时刻为可用区间与场景时间范围的交集，均匀分布，间隔至少 10 s（`MIN_OEM_TRACK_STEP_SECONDS`），最多 2001 个（`MAX_OEM_TRACK_SAMPLES`），首末两端都包含；错误类别为 `invalid_coverage`、`no_overlap`、`time_range`。二维地图按这些时刻画 OEM 星下点轨迹，采样失败处断线（不再像按周期绘制那样整条丢弃），日期变更线拆分改为共用的 `push_track_lines`（TLE 与轨道根数卫星的行为不变）。三维视图按相同时刻画路径，点为“该时刻状态 − 该时刻宿主位置 + 当前宿主位置”，每段连续数据为一条 `Path3d`，仍受 128 条路径上限约束。有断开、全部不可用或不在场景时间范围内时给出说明文字。0.1.106 的“not available yet”说明删除。
- DEBUG：`render::oem_track_minutes` 记录可用区间与场景时间范围（TAI 秒），输出采样数与首末分钟，或错误类别；不记录路径或名称。
- 文档：`docs/coordinate-systems.md`、`docs/control-protocol.md` 及英文版说明 OEM 轨迹的绘制规则。gaps 行 FF3 进一步推进，由维护者批量更新。

### Migration

- 无。项目文件格式不变（schema 13）。打开含 OEM 卫星的场景时，地图与三维视图现在会画出其覆盖区间内的轨迹。

### Validation

- 新增 render 测试 4 项：采样时刻（1 小时为 361 个、间隔 10 s；裁剪到场景开始与结束；10 天为 2001 个；不重叠与区间颠倒按类别拒绝）；跟踪记录采样数与错误类别且不含路径；二维中间有空隙时画出两条线并提示，全部不可用时不画线并提示；三维在宿主随时间移动的情况下画出两条路径，首末点等于“状态 − 当时宿主 + 当前宿主”，并提示断开。0.1.106 的二维与三维 OEM 测试仍通过（覆盖区间不在场景时间范围内，给出说明且不画）。`stkcraft-render` 91 项单元测试通过；engine、ui-egui、automation 测试通过。
- 变异检查（9 项，脚本在仓库外，恢复后源码一致）：二维空隙不断线；不裁剪到场景开始；去掉 10 s 下限；采样上限差二；二维断开说明丢失；跟踪改名；三维不做宿主合成；三维不按空隙拆分；三维断开说明丢失。各项均使至少一项测试失败。
- 工作区 `cargo clippy --all-targets -D warnings` 无告警。
- 完整本地 `cargo xtask ci` 通过（Windows）：fmt、`clippy -D warnings`、全工作区测试 955 项通过、22 项忽略（需外部内核或特定 GPU，未启用）、mathlib 门禁（20 个公式，文档同步）、知识包（版本 36，已是最新）、WASM、54 份双语文档、22 个包的分层、资源与 changelog 检查。STK 对照测量未运行。

### Limitations

- 没有从引擎导入 OEM 文件一直到地图的端到端测试；轨迹绘制只在 render 的解析器层面测试。
- 每条 OEM 轨迹在每次构建场景时最多求 2001 个状态，长星历在界面中的性能未测量。CLI `convert --to stkcraft`、OEM 导出、OEM 协方差、TEME 与地固系 OEM、OEM 卫星上的传感器仍未实现。精度标为 `unverified`；STK 对照测量未运行。

## [0.1.106] - 2026-12-17

### Changes

- 计划阶段 P1b/P3（科学交换），用户选定的 CCSDS OEM 星历导入的第四步：卫星可以把导入的 OEM 文件用作轨道来源。用户决定：项目文件引用 OEM 文件并固定其 SHA-256（不嵌入内容）；本轮只做核心功能，按覆盖区间绘制轨迹放到下一轮；报告与访问的时间超出覆盖区间时拒绝；导入只在当前场景中添加一颗卫星，不改场景时间。
- 新命令 `object.import.oem`（菜单“场景 ▸ 导入 OEM 星历”）：参数 `path`、可选 `name`（默认 OBJECT_NAME，重名时加 `-2` 等后缀）与可选 `sha256`。文件只读读取，最大 8 MiB，必须是 UTF-8，经 `formats::ccsds::parse_oem` 与 0.1.105 的 `formats::oem::oem_ephemeris` 检查可计算后，按 OEM 中心天体添加卫星。回复给出 SHA-256、`integrity: content-matched`、中心、时间系统、各段方法与点数、覆盖区间（TAI 与 UTC）和警告（加速度未使用、覆盖区间与场景时间不重叠）。菜单与命令面板先打开文件选择框（网页版提示暂不可用）；程序化调用从不打开对话框。新命令 `oem.reverify` 重新读取并核对场景引用的全部 OEM 文件。
- scenario：新增 `OrbitSource::Oem(OemSource)`，`OemSource` 只记录规范路径、小写十六进制 SHA-256、来源类型 `user-supplied`、可用区间（TAI）与段数，并有 `validate()`；新增 `add_satellite_oem`，每个场景最多引用 16 个不同的 OEM 文件。scenario 自身从不读取文件，求 OEM 卫星状态时拒绝（需要引擎的已核验 OEM 服务），不以其他数据代替。项目文件升到 schema 13：schema 12 与 11 迁移加载（两者都不能含 `oem` 轨道来源），保存一律写 13。
- engine：会话内按 SHA-256 缓存已核验的星历。打开项目（`scenario.load`）时每个 OEM 文件读取一次并核对哈希与记录的覆盖区间；文件缺失或改动时该卫星保留在场景中，但状态、报告与访问都返回 `OEM file unavailable` 及原因，不改用其他模型。OEM 卫星的 ICRF 状态为中心天体的宿主状态加上插值的相对状态；其他地心坐标系（仅地球中心）的位置由 ICRF 旋转得到，速度为 R·v 加坐标系旋转率项（只在 ±0.5 s 处求坐标系，不在覆盖区间外求 OEM，因此到区间端点都有状态）。覆盖区间外的状态、以及时间跨出区间的报告与访问，返回带 UTC 区间的 `outside OEM coverage` 错误。OEM 卫星没有轨道周期；OEM 卫星上的传感器暂不支持。`object.info` 的 `orbitType` 为 `oem`，`oem` 字段只给文件名、SHA-256、段数与覆盖区间。
- render：二维地图与三维视图放置 OEM 卫星，但星下点轨迹与轨道路径暂不绘制，显示“not available yet”说明，不编造轨迹。
- 知识包：Satellite 对象的轨道表示加入 `orbit.oem`；`object.import.oem` 为变更类命令，与 `oem.reverify` 都归属 Satellite。
- DEBUG：`engine::read_oem_file`（是否给出期望哈希；字节数、哈希前 12 位、段数、数据行数、时间系统，或失败阶段）、`engine::verify_oem_sources`（OEM 卫星数；已核验与不可用文件数）、`engine::oem_state`（坐标系、分钟、TAI、属主 NAIF id；km 与 km/s 状态或错误类别）、`scenario::OemSource::validate`（段数、路径长度、哈希前缀；覆盖时长或失败字段）、`scenario::Scenario::add_satellite_oem`（属主 NAIF id、段数、卫星数；是否添加）；`scenario::load_schema` 新增类别 `migrated_from_12`；`engine::interactive_orbit_periods` 新增 `excluded_oem`。均不记录路径、对象名或文件内容。
- 文档：`docs/control-protocol.md` 与英文版更新为 schema 13 并说明两条新命令。gaps 行 FF3（CCSDS OEM 读写）进一步推进（导入路径已可用；OEM 导出、协方差仍缺），由维护者批量更新。

### Migration

- 项目文件保存为 schema 13，旧版本程序无法打开；schema 12 与 11 文件可以打开，下次保存时成为 schema 13。
- 含 OEM 卫星的项目引用外部 OEM 文件：移动或修改该文件后卫星不可用，恢复原文件后执行 `oem.reverify` 即可。
- 新增的 `OrbitSource::Oem` 变体使穷尽匹配 `OrbitSource` 的库代码需要补分支（仓库内已全部处理）。

### Validation

- 新增测试：scenario 3 项（schema 13 往返且 scenario 自身不求 OEM 状态、schema 11/12 中的 OEM 被拒；九种无效身份与 16 文件上限、拒绝时场景不变；跟踪不含路径与名称），schema 迁移测试改为 11 与 12 迁移、10 与 14 不受支持；engine 6 项（导入后 ICRF 状态与 `formats` 插值一致到 1e-9 km、ITRF 速度与中心差分一致且区间端点可求、区间外与 `satellite.state` 拒绝、`object.info` 只给文件名、重名加后缀、撤销；12 种拒绝情形且场景与撤销栈不变；保存重开、改动文件后不可用、恢复后 `oem.reverify` 可用、删除文件后不可用、未核验会话拒绝；报告与访问区间外拒绝、区间内可算；月心 OEM 等于月球宿主状态加相对状态且非 ICRF 拒绝、OEM 卫星上的传感器拒绝；跟踪不含路径与名称）；render 2 项（二维与三维放置卫星、显示说明且不画轨迹）；ui-egui 1 项（选择文件后导入成功与失败的状态栏）。原先断言 schema 12 的 scenario、engine、automation 与 CLI 测试改为 13。
- 变异检查（17 项，脚本在仓库外，恢复后源码一致）：scenario 自行求 OEM 状态；接受大写哈希；schema 11/12 中接受 OEM；16 文件上限差一；schema 12 记为 current；不加宿主状态；不比较期望哈希；覆盖错误不带区间；打开项目不核验；去掉坐标系旋转率项；导入不可撤销；允许 OEM 卫星上的传感器；默认名称总加后缀；跟踪改名；跳过 OEM 分支；二维说明丢失；三维说明丢失。各项均使至少一项测试失败（其中三项多行模式因 CRLF 未命中，改用单行模式重跑后被捕获）。
- 工作区 `cargo clippy --all-targets -D warnings` 无告警。
- 完整本地 `cargo xtask ci` 通过（Windows）：fmt、`clippy -D warnings`、全工作区测试 951 项通过、22 项忽略（需外部内核或特定 GPU，未启用）、mathlib 门禁（20 个公式，文档同步）、重新生成的知识包（版本 36）、WASM、54 份双语文档、22 个包的分层、资源与 changelog 检查。第一次运行在 clippy 处失败（新 UI 测试模块以 `cfg(all(test, not(wasm32)))` 注册，测试辅助函数中的 `unwrap()` 未被视为测试代码），改为 `cfg(test)` 后重跑通过。STK 对照测量未运行。

### Limitations

- 按覆盖区间绘制 OEM 星下点轨迹与三维路径、CLI `convert --to stkcraft` 导入 OEM、OEM 导出、OEM 协方差、TEME 与地固系 OEM、OEM 卫星上的传感器，都尚未实现。
- 打开项目时在引擎锁内同步读取 OEM 文件（每个最多 8 MiB）。插值精度只与闭式结果核对过，未与外部 oracle 对照，标为 `unverified`；STK 对照测量未运行。

## [0.1.105] - 2026-12-17

### Changes

- 计划阶段 P1b/P3（科学交换），用户选定的 CCSDS OEM 星历导入的第三步：新增 `formats::oem`，检查已解析的 OEM（ODM 502.0-B-3）能否用于计算，并在覆盖范围内求值。`oem_ephemeris` 把消息放到内部 TAI 时间轴上，单位为 ICRF km 与 km/s；`OemEphemeris::state_at` 返回插值状态、中心天体、段号与窗口。此前 OEM 只做语法解析，历元是原始字符串，没有任何数值用途。
- 可计算性规则（各有稳定的错误类别）：
  - 全消息只用一个时间系统（UTC、TAI、TT、GPS、TDB，经 `formats::timecode` 转换），且只描述一个对象；
  - 段内历元严格递增，并落在 START/STOP 内；
  - 可用区间为 USEABLE_START/STOP_TIME，未给出时为首末数据行，必须落在数据行内；相邻段的可用区间只能共享端点；
  - REF_FRAME 接受 ICRF、GCRF（按 ICRF 轴使用）和 EME2000/J2000（经 `stkcraft-frames` 常值帧偏差旋转位置与速度）；其他坐标系暂时拒绝；
  - CENTER_NAME 必须是 `stkcraft-ephem` 天体层级中的天体；
  - 必须给出 INTERPOLATION 与阶数（用户决定：不使用默认方法，缺少时为 `missing_interpolation`）。LAGRANGE 阶数 d 用 d+1 点，最多 64 点；HERMITE 阶数 d ≥ 2 用 ⌊(d+2)/2⌋ 个位置与速度节点，最多 32 个；LINEAR 阶数必须为 1；数据行数不足时拒绝。
- 求值：只用包含请求时刻的段，共享端点处用后一段，不同段的数据行从不混用，可用区间之外返回 `outside_coverage`，不外推。窗口与插值复用 0.1.104 的 `mathlib::num::centred_window`、`lagrange` 和 `hermite_with_derivative`；可用区间之外、但在数据行内的点可以进入窗口。
- 解析器（`formats::ccsds`）：
  - `OemSegment` 新增 `useable_start_time`、`useable_stop_time`，不再放入 `extra`；
  - 新增 `accelerations`，接受带加速度的 10 字段数据行（用户决定：保存并写回，暂不用于插值），7 与 10 字段可混用，其他字段数仍拒绝；
  - 协方差块现在明确拒绝为 `Unsupported("OEM covariance")`，不再报成误导性的数据行错误；
  - `FormatError` 新增 `class()` 与 `line()`。
- `stkcraft-formats`（L3）新增对 `stkcraft-mathlib`、`stkcraft-frames`、`stkcraft-ephem`（均为 L0）的依赖。mathlib 登记表中 `num.interp.lagrange` 与 `num.interp.hermite` 的 used_by 加入 `crate:stkcraft-formats`。
- DEBUG：
  - `formats::ccsds::parse_oem` 记录字节数、段数、数据行数、加速度行数，或错误类别与行号；
  - `formats::ccsds::write_oem` 记录计数与输出字节数；
  - `formats::oem::oem_ephemeris` 记录时间系统、每段（最多 16 段）的中心、坐标系、方法、阶数、点数与可用区间（TAI），或错误类别、段号、行号与关键字；
  - `formats::oem::OemEphemeris::state_at` 记录 TAI 历元、段号、中心、窗口起点与大小、位置（km）与速度（km/s）模长，或错误类别。
  - 均不记录对象名称或原文。
- 文档：`docs/coordinate-systems.md` 与英文版新增“CCSDS OEM 星历求值”一节；`docs/mathlib.md` 与英文版更新 used_by。gaps 行 FF3（CCSDS OEM 读写）部分推进，由维护者批量更新。
- 尚无命令或场景使用 `formats::oem`。

### Migration

- `OemSegment` 新增三个公开字段（`useable_start_time`、`useable_stop_time`、`accelerations`）；直接构造该结构的代码需要补上这些字段（仓库内只有 `formats` 自己构造它）。
- 含 USEABLE 时间的 OEM 现在把它们读成字段并写回到 STOP_TIME 之后，不再作为未知字段保留。
- 带加速度的 OEM 以前解析失败，现在可以读取。项目文件格式不变。

### Validation

- 新增 9 项 `formats` 测试：
  - LAGRANGE 3 阶与 HERMITE 3 阶在不等间隔历元上重现三次多项式及其导数（位置 1e-8 km、速度 1e-10 km/s），含两端窗口平移；
  - 每 60 s 采样的二体圆轨道，LAGRANGE 与 HERMITE 7 阶对闭式解在 1e-6 km 与 1e-9 km/s 内；
  - LINEAR 给出中点；
  - EME2000 与 J2000 等于 ICRF 结果乘以帧偏差，且位移大于 0.1 m；GCRF 等于 ICRF；
  - 两段消息共享端点时用后一段，端点前后 1 纳秒各用各段，覆盖之外为 `outside_coverage`；
  - 较窄的可用区间：边界上可求值，外侧 1 纳秒拒绝，窗口用到可用区间之外的数据行；未给出 USEABLE 时首行之前拒绝；
  - 25 种不可计算的消息按类别拒绝（含 MET、闰秒冻结后的 23:59:60、重复与乱序历元、混合时间系统与对象、可用区间重叠、无段）；
  - 解析器：USEABLE 与加速度往返一致，8 与 11 字段行按行号拒绝，协方差为 `unsupported`；
  - 跟踪测试核对记录内容，且不含对象名、对象编号或原文时间码。
- 变异检查（15 项，脚本在仓库外，恢复后源码一致）：不检查历元顺序；忽略覆盖（外推）；Hermite 节点数差一；帧偏差用错坐标系；不比较时间系统；可用区间默认取 START；不检查数据行数；共享端点取前一段；跟踪名称改动；Lagrange 点数 d+2；不检查可用区间重叠；不检查 STOP；接受混合对象；写回时丢弃加速度；协方差当作数据。各项均使至少一项测试失败。
- `stkcraft-formats` 55 项单元测试通过；`cargo clippy -p stkcraft-formats -p stkcraft-mathlib --all-targets -D warnings` 无告警。
- 完整本地 `cargo xtask ci` 通过（Windows）：fmt、`clippy -D warnings`、全工作区测试 939 项通过、22 项忽略（需外部内核或特定 GPU，未启用）、mathlib 门禁（20 个公式，文档同步）、知识包（版本 35，已是最新）、WASM、54 份双语文档、22 个包的分层（含 formats 新增的三个 L0 依赖）、资源与 changelog 检查。STK 对照测量未运行。

### Limitations

- 还没有导入 OEM 的命令，场景也不能把 OEM 用作轨道来源；这是下一轮（场景 schema 13、engine、render、ui）。
- TEME、TOD、MOD 与地固系 OEM 需要 `frames` 的速度传递，暂时拒绝；OEM 协方差与 NDM/XML 形式的 OEM 未实现；加速度不参与插值。
- 精度只与闭式结果核对过，未与外部 oracle 对照，标为 `unverified`。

## [0.1.104] - 2026-12-17

### Changes

- 计划阶段 P1b/P3（科学交换），为 OEM 星历导入做准备时发现并修正的产品缺陷：`ephem::spice` 原先按一种自造布局读取 SPK type 9/13（开头三个字当作 mid/radius/n，每条记录 7 个数，type 9 固定 5 点 Lagrange，type 13 只用两点 Hermite），真实内核会被拒绝或读错。现在按 NAIF SPK Required Reading 的布局读取：N 个状态、N 个历元、每 100 个历元的目录、阶数或窗口大小减 1、N。段总字数必须为 7N + ⌊(N−1)/100⌋ + 2，历元必须有限且严格递增；请求时刻在首末历元之外返回 `OutOfRange`，不外推。
- 共享插值移入 mathlib（`stkcraft-ephem` 新增对 `stkcraft-mathlib` 的依赖，两者同属 L0）：`num::centred_window` 按 NAIF 规则选窗口（偶数点包夹请求时刻，奇数点以最近节点为中心、距离相等取较早节点，两端平移且窗口大小不变）；`num::lagrange` 为任意阶 Lagrange 插值；`num::hermite_with_derivative` 以重节点差商同时给出 Hermite 值与导数，原两点 `hermite` 改为调用它。点数上限 `MAX_INTERPOLATION_POINTS = 64`，Hermite 最多 32 个节点。登记表：`num.interp.hermite` 指向新实现（Burden & Faires 2011 §3.4，used_by `crate:stkcraft-ephem` 与 `command:kernel.state`），新增 `num.interp.lagrange`（Burden & Faires 2011 §3.1），公式总数 19 → 20。
- type 9 对六个分量各做 Lagrange 插值；type 13 对每个位置分量用位置与速度做 Hermite 插值，速度取导数。读取器上限为 type 9 最多 64 点、type 13 窗口最多 32，这是 STKCraft 对恶意输入的上限，不是 NAIF 限制。
- DEBUG：`mathlib::num::centred_window`、`mathlib::num::lagrange`、`mathlib::num::hermite_with_derivative` 记录点数与请求时刻，输出窗口起点或结果，或错误类别（`bad_count`、`bad_times`、`outside_nodes`、`too_many_nodes`、`non_finite`、`non_finite_result`）；`ephem::spice::evaluate_states` 记录数据类型、目标、中心、TDB 秒、段字数，输出状态、窗口大小与起点，或错误类别（`out_of_range`、`malformed`、`other`）。
- 测试用的合成 type 9 内核夹具改写为 NAIF 布局（N = 2、阶数 1，16 个字），涉及 engine、automation、ui-egui 与 CLI 测试；文件中的偏移与固定的 SHA-256 随之更新，期望值不变。
- 文档：`docs/coordinate-systems.md` 与英文版新增“SPK type 9 与 13”一节；`docs/mathlib.md` 目录与英文版同步到 20 个公式。

### Migration

- 按 0.1.104 之前的自造布局写出的 type 9/13 文件现在会被拒绝；按 NAIF 布局写出的真实内核现在可以读取。仓库中的合成测试夹具已改写，其固定哈希随之改变（例如 `a3f1fc47…` → `2989b5bc…`，`1255100c…` → `991d6374…`）。项目文件格式不变。

### Validation

- 新增 mathlib 测试：三次 Hermite 闭式结果；Lagrange 重现多项式并符合节点乘积误差；五次 Hermite 及其导数；窗口规则；恶意输入；跟踪记录。`stkcraft-mathlib` 53 项单元测试与目录、门禁测试通过（文档同步）。
- 新增 ephem 测试：type 9 在不等间隔历元上重现三次多项式；窗口居中且在两端平移；type 13 在窗口内同时使用位置与速度；N = 250 的段带历元目录可原位读取；畸形段按类别拒绝；跟踪记录类型、窗口与错误类别。其中 5 项在旧读取器上失败，修正后通过。`stkcraft-ephem` 68 项通过、8 项忽略。
- 变异检查（11 项，恢复后源码无残留）：奇偶规则互换；两端不平移；取较远节点；Lagrange 符号；Hermite 导数节点；N 与控制字互换；忽略目录；type 13 速度单独插值；不返回 `OutOfRange`；跟踪名称改动（补上 ephem 跟踪测试后被捕获），均使至少一项测试失败。“不检查历元顺序”存活，属于等价变异：mathlib `centred_window` 对同样的输入返回 `bad_times`。
- 工作区 `cargo clippy --all-targets -D warnings` 无告警。
- 完整本地 `cargo xtask ci` 通过（Windows）：fmt、`clippy -D warnings`、全工作区测试 928 项通过、22 项忽略（需外部内核或特定 GPU，未启用）、mathlib 门禁（20 个公式，文档同步）、重新生成的知识包（版本 35）、54 份双语文档、22 个包的分层、资源与 changelog 检查。STK 对照测量未运行。

### Limitations

- 插值结果只与多项式闭式结果和独立计算核对过，尚未与 CSPICE 做 owner-run 对照，精度标为 `unverified`。
- OEM 仍未接入：OEM 可计算性与插值、导入命令是后续迭代。

## [0.1.103] - 2026-12-17

### Changes

- 计划阶段 P1b/P3（科学交换），用户选定的 CCSDS OEM 星历导入的第一步：新增 `formats::timecode`，按声明的时间系统读取 CCSDS 301.0-B-4 ASCII 时间码 A（`YYYY-MM-DDThh:mm:ss[.d..d][Z]`）与 B（`YYYY-DDDThh:mm:ss[.d..d][Z]`），返回精确的内部 TAI `Epoch`。此前 `formats::ccsds` 只检查历元中是否含有 `T`，任何 OEM、OPM、OMM 历元都无法放到 TAI 时间轴上。
- 时间系统：UTC 经版本化闰秒表换算；TAI、TT、GPS 为固定时钟偏移（`ClockReading`）；TDB 使用 `stkcraft-time` 现有的单正弦模型（精度未经验证）。`TimeSystem::parse` 接受任意 ASCII 大小写的 UTC、TAI、TT、GPS、TDB；GMST、MET、MRT、SCLK、TCB、TCG、UT1 识别为合法但不支持（`unsupported_time_system`）；其他名称为 `unknown_time_system`。
- 规则：日期与时刻必须完整；小数秒最多 9 位，更细的精度拒绝而不舍入；秒为 60 只在 UTC 中、且只在闰秒表有记录的日子接受；2027-05-20 起一律拒绝（`leap_second_after_freeze`）；1972 年前的 UTC 为 `before_utc_table`；不存在的日期与时刻各有错误类别。日历运算经 chrono。输入上限 64 个 ASCII 字节，不会 panic。
- DEBUG：`formats::timecode::parse_ascii_time` 记录时间系统、字节长度、时间码形式（日历或年积日）与闰秒标记，输出 TAI 历元或错误类别；`formats::timecode::TimeSystem::parse` 记录长度与解析结果或错误类别。两者都不记录原文。
- 新模块暂无调用者：OEM/OPM/OMM 解析与所有命令不变。

### Migration

- 无。这是 `stkcraft-formats` 新增的公开接口。

### Validation

- 新增 6 项 `formats` 测试：内部原点 2000-01-01T00:00:00 UTC 等于 00:00:32 TAI、00:01:04.184 TT、00:00:13 GPS，2026-01-01T00:00:00 UTC 等于 00:00:37 TAI；J2000.0 TDB 在时间 crate 的模型中对应 0 TDB 秒，误差小于 1e-6 s；日历与年积日形式表示同一时刻（含 2024-02-29 与 2016-12-31 闰秒），1 纳秒小数即 1 纳秒；2016-12-31 闰秒比 23:59:59 晚 1.5 s、比次日零时早 0.5 s，2015-06-30 23:59:60 接受，2016-06-30 23:59:60 不在表中，2027-05-19T23:59:59.999999999 比 2027-05-20 早 1 纳秒，2027-06-30 与 2030-12-31 的 23:59:60 拒绝；16 种畸形或恶意时间码与超长时间码按类别拒绝；时间系统名称按类别解析或拒绝；跟踪测试核对记录内容且不含原文。
- 变异检查（10 项，恢复后源码无残留）：TT 按 TAI 读；GPS 按 TAI 读；TDB 从午夜而非正午起算；去掉冻结检查；UTC 之外允许秒为 60；小数位不缩放；去掉长度上限；不再识别 UT1；跟踪记录原文。以上各项均使至少一项测试失败。第十项（放宽显式 9 位检查）存活，属于等价变异：本轮加入的位数减法检查对同样的输入返回 `too_precise`。
- `stkcraft-formats` 44 项单元测试通过；`cargo clippy -p stkcraft-formats --all-targets -D warnings` 无告警。
- 完整本地 `cargo xtask ci` 通过（Windows）：fmt、`clippy -D warnings`、全工作区测试 919 项通过、22 项忽略（需外部内核或特定 GPU，未启用）、mathlib 门禁（19 个公式，文档同步）、重新生成的知识包（仅版本字段变化）、WASM、54 份双语文档、22 个包的分层、资源与 changelog 检查。STK 对照测量未运行。

### Limitations

- 尚未接入 OEM、OPM、OMM 的历元，也没有导入 OEM 的命令；这些是后续迭代（OEM 可计算性与插值，然后是导入命令）。
- 截断时间码、二进制 CCSDS 时间码（CUC、CDS、CCS）与时间码写出未实现。TDB 换算经 f64 秒与未经验证的单正弦模型。

## [0.1.102] - 2026-12-17

### Changes

- 按 `docs/mathlib.md` 的唯一实现规则，章动级数与二分差迁入 `stkcraft-mathlib`：新增公开函数 `nutation_truncated(julian_centuries_tt) -> Option<[dpsi, deps]>` 与 `equation_of_equinoxes(dpsi, julian_centuries_tt)`。`frames`（章动矩阵、TEME、GAST）改为调用它们并删除自身副本；mathlib 的 `teme_to_icrf` 也使用同一个二分差。数值逐位不变。
- 更正出处：该级数是 Meeus 1998《Astronomical Algorithms》（第 2 版）第 22 章的四项低精度章动（标称精度 Δψ 约 0.5″、Δε 约 0.1″），并非 `frames` 模块注释所写的截断 IAU 2000A；注释已改正。
- 新增注册表条目 `frames.nutation.truncated`（书籍出处、公布测试向量，使用点 `crate:stkcraft-frames` 与 `command:propagate.compute`），目录共 19 个公式。`docs/mathlib.md`（重新生成的区块）与 `docs/en/mathlib.md` 已列出该条目并更新数量。
- 范围：级数接受 |T| 不超过 1e14 s TT（与岁差相同的界），非有限输入返回 `None`；`frames` 在章动矩阵、TEME 与 GAST 中将其映射为 `TimeOutOfRange`。实际上 UTC 换算和岁差已先拒绝这类历元。
- DEBUG：`mathlib::frames::nutation_truncated` 记录 TT 儒略世纪数与时标、章动角（rad）或错误类别（`non_finite`、`time_out_of_range`、`non_finite_result`）。二分差是纯函数，在 `frames::gast`、`frames::transform` 与 `mathlib::frames::teme_to_icrf` 边界覆盖。

### Migration

- 无。`frames::transform` 与 `frames::gast` 的签名和数值不变；章动函数是新增的 mathlib 公开接口。

### Validation

- 新增 mathlib 测试：Meeus 第 22 章 1987-04-10 0h TD 示例（完整级数 Δψ −3.788″、Δε +9.443″）在标称 0.5″ 与 0.1″ 之内；两个世纪内章动角不超过各项振幅之和（18.96″、9.96″）且分别超过 17″ 与 9″；非有限与超范围输入返回 `None`；二分差等于 Δψ cos ε_A；注册表条目出处为 Meeus 且使用点含 `frames`；跟踪测试覆盖成功与 `time_out_of_range` 记录。
- 新增 `frames` 测试：1990 至 2047 年四个历元上，`frames` 的章动与二分差与 mathlib 完全相等，GAST − GMST 与 mathlib 二分差相差小于 1e-12 rad；跟踪测试核对 TOD 转换会留下带时间参数的 mathlib 章动记录。
- 迁移前注册表测试失败（没有 `frames.nutation.truncated` 条目）；`frames` 一致性测试在没有 mathlib 函数时无法编译。
- 变异检查（9 项，均使至少一项测试失败；恢复后源码无残留）：Δψ 中太阳 2L 项符号；Δε 中太阳 2L 项符号；升交点速率符号；去掉范围限制；二分差不乘平黄赤交角；mathlib TEME 链去掉二分差；章动跟踪改名；`frames` 丢弃 Δε；GAST 不加二分差。
- `frames` 32 项与 `stkcraft-mathlib` 48 项单元测试、目录与门禁测试通过；`cargo xtask mathlib --check` 通过（19 个公式，文档同步）。
- 完整本地 `cargo xtask ci` 通过（Windows）：fmt、`clippy -D warnings`、全工作区测试 913 项通过、22 项忽略（需外部内核或特定 GPU，未启用）、mathlib 门禁（19 个公式，文档同步）、重新生成的知识包（因新注册条目，知识版本 33 升到 34）、WASM、54 份双语文档、22 个包的分层、资源与 changelog 检查。STK 对照测量未运行。

### Limitations

- 该级数精度低（约 0.5″，本项目未实测，`unverified`），不是 `docs/architecture.md` 为 MOD/TOD 设定的 IAU 2000A（< 1 mas）目标。换成 IAU 2000A/2000B 属于单独工作；mathlib 条目与测试把当前模型写明。
- GMST 与地球自转链仍在 `frames` 中实现，没有 mathlib 条目。

## [0.1.101] - 2026-12-16

### Changes

- 按 `docs/mathlib.md` 的唯一实现规则统一 IAU 2006 岁差、平黄赤交角与帧偏差：`frames` 改为调用 `stkcraft-mathlib`（`precession_iau2006`、`mean_obliquity_iau2006`、`frame_bias_icrf_to_j2000`），删除自身的常数和多项式副本。mathlib 中 `mean_obliquity_iau2006` 与 `frame_bias_icrf_to_j2000` 改为公开。`stkcraft-frames` 新增依赖 `stkcraft-mathlib`（均为 L0）。公开的 `frames::frame_bias_icrf_to_j2000` 签名不变。
- 数值影响：`frames` 现在包含其副本缺少的 P03 岁差角与 IAU 2006 平黄赤交角的 t^5 项，距 J2000.0 一个世纪时约 1e-12 rad，2026 年附近小于 1e-15 rad，MOD、TOD、TEME、ITRF 结果只在这个量级变化。
- 距 J2000.0 超过 1e14 s TT（约 300 万年）时，涉及 MOD、TOD、TEME、ITRF 的转换返回 `FrameError::TimeOutOfRange`，不再用远超适用范围的多项式算出矩阵。ICRF→J2000 不受影响（帧偏差与时间无关）。
- 为保持单向依赖，mathlib 不再有对 `frames`、`math`、`time` 的测试依赖。两项与 `frames` 的交叉检查此后会变成 mathlib 自己比自己，已删除；TEME→ICRF 交叉检查移到 `frames`，用 `frames` 自己的链（章动矩阵与二分差）对照 mathlib 独立书写的 `teme_to_icrf`。
- DEBUG：岁差在每次需要它的 `frames` 转换中由 mathlib 记录为 `mathlib::frames::precession_iau2006`（输入 TT 秒与时标，输出矩阵或错误类别）；超范围失败在 `frames::transform` 记录，错误类别为 `time_out_of_range`。平黄赤交角与帧偏差是纯函数，在 `frames::transform` 与 `mathlib::frames::teme_to_icrf` 边界覆盖。

### Migration

- `frames::transform` 的调用者无需修改，仅数百万年外的历元新增 `TimeOutOfRange`。项目文件与协议不变。

### Validation

- 新增 `frames` 测试：在 -5、0.26、5 个世纪处，`frames` 的平黄赤交角与 mathlib 完全相等，ICRF→MOD 矩阵与 mathlib 的 P B 相差小于 1e-15，帧偏差逐元素相等；2e14 s TT 处转换到 MOD、TOD、TEME 及其反向均为 `TimeOutOfRange`，ICRF→J2000 仍成功；1990 至 2047 年四个历元上 `frames` 的 TEME→ICRF 与 mathlib `teme_to_icrf` 相差小于 1e-7 km（其中一个历元 Δψ 超过 5″）；跟踪测试核对 mathlib 岁差记录和 `time_out_of_range` 转换记录。
- 新增 mathlib 测试：帧偏差与公布的 IERS rb 矩阵相差小于 1e-14，平黄赤交角在 J2000.0 为 84381.406″，一个世纪处符合公布多项式。
- 迁移前，平黄赤交角测试与超范围测试均失败（`frames` 副本缺少 t^5 项和范围限制）；TEME 交叉检查迁移前已通过。
- 变异检查（8 项，均使至少一项测试失败；恢复后源码无残留）：`frames` 改回旧的平黄赤交角多项式；超范围时改用单位阵；帧偏差改为单位阵；把世纪数当秒传入；二分差不乘平黄赤交角；mathlib 帧偏差赤经符号取反；平黄赤交角 t^5 项符号取反；岁差跟踪改名。
- `frames` 30 项与 `stkcraft-mathlib` 45 项单元测试通过。
- 完整本地 `cargo xtask ci` 通过（Windows）：fmt、`clippy -D warnings`、全工作区测试 908 项通过、22 项忽略（需外部内核或特定 GPU，未启用）、mathlib 门禁（18 个公式，文档同步）、重新生成的知识包（仅版本字段变化）、WASM、54 份双语文档、22 个包的分层（frames 到 mathlib 为 L0 到 L0）、资源与 changelog 检查。STK 对照测量未运行。

### Limitations

- 章动级数仍在 `frames` 中且是截断的，没有 mathlib 条目，精度未经实测（`unverified`）。GMST 与地球自转链未迁移。
- 平黄赤交角与帧偏差是 mathlib 公开函数，但没有单独的注册表条目，由 `frames.precession.iau2006` 与 `frames.teme.icrf` 的出处和测试覆盖。

## [0.1.100] - 2026-12-16

### Changes

- 修正 `stkcraft-mathlib` 中的 IAU 2006 岁差（`precession_iau2006` 与 `precession_angles_iau2006` 数值行为变化），即 0.1.73 局限中记录的问题。矩阵 P = R3(-z_A) R2(θ_A) R3(-ζ_A) 改用坐标系（被动）旋转书写，与 0.1.73 起的 `frames` 一致，不再按反方向施加。ζ_A 与 z_A 常数项改为公布的符号（ζ_A = +2.650545″，z_A = -2.650545″，Capitaine、Wallace 与 Chapront 2003）。多项式自变量改为 TT 儒略世纪数：此前用 TT 秒数除以儒略千年的秒数，所有角度都小了 1000 倍；这第四个缺陷是编写测试时发现的，0.1.73 的说明中没有列出。输入为自 J2000.0 起的 TT 秒，矩阵不含帧偏差，文档已写明。
- `teme_to_icrf` 改为真正的 TEME→ICRF 旋转：r_ICRF = B^T P^T N^T R3(-E_e) r_TEME，含帧偏差、IAU 2006 岁差、章动与二分差 E_e = Δψ cos ε_A，与 `frames` 的链一致。去掉了不属于准惯性 TEME 系的 GMST（地球自转）项。章动角改为输入，章动级数仍只在 `frames` 实现一份。IAU 2006 平黄赤交角与 IERS 2010 帧偏差在 mathlib 中计算。非有限输入、|TT| 超过 1e14 s、章动角超过 1e-2 rad 时返回 `None`。`frames.teme.icrf` 的公式、符号与输入改为描述新链；id 与出处不变。
- 新增 DEBUG 记录 `mathlib::frames::precession_angles_iau2006`、`mathlib::frames::precession_iau2006` 与 `mathlib::frames::teme_to_icrf`：TT 秒与时标、章动角（rad）、源与目标坐标系、输入输出状态（km、km/s）、角度或按行矩阵，或错误类别（`non_finite`、`time_out_of_range`、`nutation_out_of_range`、`non_finite_result`）。纯辅助函数（坐标系旋转、平黄赤交角、帧偏差）在 `teme_to_icrf` 边界覆盖。`stkcraft-mathlib` 新增依赖 `stkcraft-trace`（L0），测试依赖 `stkcraft-frames`、`stkcraft-math`、`stkcraft-time`（L0）。
- 产品代码不调用这些函数（只有公式注册表和测试引用），应用结果不变。

### Migration

- `stkcraft_mathlib::formulas::frames::teme_to_icrf` 的签名由 `(state, epoch_seconds_since_j2000)` 改为 `(state, tt_seconds_since_j2000, [dpsi, deps])`，调用者须提供以弧度表示的章动角。mathlib 之外没有调用者。

### Validation

- 新增 7 项 mathlib 测试：J2000.0 与一个世纪处的 P03 角度符合公布的多项式各项；岁差乘以公布的 IERS rb 帧偏差矩阵后与 ERFA pmat06 测试矩阵（TT = MJD 50123.9999）相差小于 5e-8；26 年内 J2000 春分点按公布年变化率（约 46.12″/年、20.04″/年）向东、向北移动，误差小于 2″；一个世纪处 P 乘以 `frames` 帧偏差与 `frames` 的 ICRF→MOD 矩阵相差小于 1e-11；`teme_to_icrf` 在 1990 至 2047 年的四个历元与 `frames` 的 TEME→ICRF 转换相差小于 1e-7 km 和 1e-10 km/s，章动角从 `frames` 的 MOD→TOD 矩阵反解（其中一个历元 Δψ 超过 5″）；半个恒星日后旋转结果只因岁差移动约 2.3 m，若含 GMST 项会移动约 14 000 km；恶意输入返回 `None`；两项跟踪测试覆盖成功与失败记录。两项已有测试按世纪自变量和新签名更新。
- 五项数值测试（角度、pmat06、春分点方向、世纪交叉检查、TEME 交叉检查）在未改动的 mathlib 代码上均失败；本线自 0.1.73 起 mathlib 代码未变。
- 变异检查（9 项，均使至少一项新测试失败；恢复后源码无残留）：岁差改回主动旋转；常数项互换；千年除数；TEME 链重新加入 GMST；去掉二分差；章动取反；去掉帧偏差；链不转置；TEME 跟踪丢失错误类别。
- `stkcraft-mathlib` 测试：46 项单元测试及目录、门禁测试通过。
- 完整本地 `cargo xtask ci` 通过（Windows）：fmt、`clippy -D warnings`、全工作区测试 905 项通过、22 项忽略（需外部内核或特定 GPU，未启用）、mathlib 门禁（18 个公式，文档同步）、重新生成的知识包（仅版本字段变化）、WASM、54 份双语文档、22 个包的分层、资源与 changelog 检查。STK 对照测量未运行。

### Limitations

- `frames` 仍有自己的岁差多项式（不含 t^5 项）、平黄赤交角与帧偏差副本。按 `docs/mathlib.md` 的唯一实现规则让 `frames` 改为调用 mathlib 属于单独的迁移；这些公式在注册表中的 `used_by` 不变。
- `teme_to_icrf` 的调用者须提供章动角；`frames` 的章动级数是截断的，精度未经实测（`unverified`）。速度用同一矩阵旋转，忽略坐标系自身的转动速率（约 1e-11 rad/s）。
- 0.1.99 说明中计划在 0.1.100 做的跨入口一致性测试顺延到下一个版本。

## [0.1.99] - 2026-12-15

### Changes

- 计划阶段 P1b（验收条件“缺依赖在求解前拒绝”）：访问计算已在区间两端预检依赖，轨道报告却在第一个失败样本处直接报出场景错误，不说明是哪一端或哪一分钟。
- report：轨道报告在任何内部样本之前，经与行相同的 `resolve_checked` 路径在首尾报告时刻解析目标（`orbit_preflight`，DEBUG 跟踪 `report::preflight`：端点、分钟数、时标、坐标系与报告类别，输出可用或错误类别）。端点失败报 `ReportError::Dependency`：“report dependency unavailable at the {start|stop} bound (M min): …”；两端通过后区间内部失败报 `ReportError::InteriorDependency`：“report dependency unavailable inside the interval at M min: …”；两者都保留原因文本，错误类别为 `dependency`，不返回部分报告。`generate_with_resolver` 新增 DEBUG 跟踪 `report::generate_with_resolver`：报告类别、时间范围与窗口数，输出行数或错误类别与 `failed_at_minutes`，不记录目标名称或错误文本。对象清单报告不解析状态，不受影响。
- engine：`report.generate` 与 `report.chart` 仍使用任务快照，错误带上述文本。坐标系说明与控制协议文档（中英）已更新。

### Migration

- 轨道报告的状态解析失败文本改为以 “report dependency unavailable at the … bound” 或 “… inside the interval at M min” 开头并保留原因。

### Validation

- 新增 report 测试：样例卫星 0 至 60 分钟、步长 6 分钟的轨道报告，解析器在 50 分钟后失败时在终点（60 分钟）以 `Dependency` 失败且解析器至多调用 2 次，在 1 分钟前失败时在起点（0 分钟）失败，只在 20 至 25 分钟之间失败时以 `InteriorDependency` 在第 24 分钟失败且原因为状态错误，正常解析器得到 11 行；预检与生成跟踪的端点、类别与分钟按顺序核对，跟踪不含目标名称或原因文本。
- 新增 engine 测试：界面会话在 GM 校验发布之前，`report.generate` 对轨道根数卫星的轨道报告在起点（0 分钟）以依赖错误拒绝并保留 “pending background PCK verification”，只预检了起点，跟踪类别为 `dependency`、`failed_at_minutes` 为 0 且不含名称或原因；发布后报告成功。
- 变异检查（7 项，均使测试失败；恢复后通过，源码无残留）：去掉预检；端点对调；内部失败报告错误分钟；内部失败类别不为 dependency；跟踪丢失分钟；预检跟踪类别错误；端点失败不包装。
- 完整 `cargo xtask ci` 通过（fmt、clippy `-D warnings`、全部测试，其中 report 11、engine 191（5 忽略）、CLI 集成 45、控制通道 23，其余测试均通过；WASM、mathlib、knowledge、54 篇中英文档、22 个包的分层、资源与 changelog 检查）。外部内核与特定 GPU 的忽略测试未启用；STK 对照测量未运行。

### Limitations

- 跨入口一致性测试（同一对象与分钟在命令、轨迹、报告、场景、控制通道与 CLI 之间一致）留给 0.1.100。
- CCSDS 科学交换（`formats::ccsds` 尚无任何入口调用）待用户决定先接哪种消息。

## [0.1.98] - 2026-12-15

### Changes

- 计划阶段 P1b（0.1.88 列出的链覆盖缺口，第二部分，按用户决定）：历元处没有状态的天体保持“不采样轨迹”的要求，但要标注而不是静默丢弃；访问计算在区间内部依赖失败时给出所在分钟。
- ephem：`TrajectoryUnavailable` 增加固定类别 `reason_class`。engine：历元处没有状态的天体在已加载 SPK 描述它时归为 `uncovered_at_epoch`（文本说明 SPK 在其他时刻或经另一段描述它），否则为 `not_kernel_described`；窗口无法估计与时间精度两类分别为 `window_unestimable`、`window_precision`；界面后台采样的历元越界为 `outside_sampled_coverage`。`trajectory.sample` 诊断记录带类别。
- render：`add_body_trajectories` 遇到天体或宿主不在场景中的轨迹时注记 “{id}: SPK trajectory not drawn (body has no kernel state at the epoch)”（宿主缺失时另有文本），每个 `uncovered_at_epoch` 天体单独注记，原有的计数注记保留。新增 DEBUG 跟踪 `render::add_body_trajectories`：宿主目录 id、轨迹与不可用数、`uncovered_at_epoch` 数，输出绘制数、路径数、缺失天体或宿主数与新增注记数。
- access：新增 `AccessError::InteriorDependency { minutes, source }`，文本 “access dependency unavailable inside the interval at M min: …”，错误类别 `dependency`；采样循环与边界细化中的状态解析失败经新增函数 `interior_dependency` 包装（DEBUG 跟踪 `access::interior_dependency`：分钟数、时标与源类别），不返回任何窗口；`access::compute_access_with_resolver` 跟踪在失败时带 `failed_at_minutes`。
- 坐标系说明（轨迹类别与注记、区间内部依赖与非地球宿主）与控制协议文档（`access.compute` 行）中英文已更新。

### Migration

- 访问计算在区间内部的依赖失败由原始的场景错误改为 `InteriorDependency`，文本以 “access dependency unavailable inside the interval at M min:” 开头并保留原因，错误类别从 `scenario` 变为 `dependency`。
- 场景注记增加：未绘制的轨迹与 `uncovered_at_epoch` 天体各有一条注记。`TrajectoryUnavailable` 构造需要 `reason_class`。

### Validation

- 新增 access 测试：解析器只在第 2 至 4 分钟之间失败时，两端预检通过，计算以 `InteriorDependency` 失败，分钟落在 (2, 4]，源为场景错误，文本含原因，计算跟踪类别为 `dependency` 且 `failed_at_minutes` 与之相同，`access::interior_dependency` 记录源类别 `scenario`，跟踪不含对象名或原因文本；另一测试使窗口边界恰在两个采样点正中、解析器只在边界附近失败，错误给出的分钟等于边界细化实际失败的分钟，而不是细化区间端点。
- 新增 engine 测试：土卫六的边只覆盖历元后 1 至 3 天时，土星的轨迹批次不含土卫六，土卫六类别为 `uncovered_at_epoch`，没有 SPK 数据的土卫五为 `not_kernel_described`；在土卫六链于区间内有空洞的情况下，月面设施与土卫六根数卫星的 `access.compute` 均以非地球宿主拒绝，跟踪类别为 `non_earth_host` 且没有内部依赖记录。
- 新增 render 测试：天体不在场景中的轨迹不绘制并注记 “not drawn”，`uncovered_at_epoch` 天体有单独注记而 `not_kernel_described` 没有，计数注记保留，跟踪记录 1 个缺失、0 个绘制与 3 条注记。
- 变异检查（9 项，均使测试失败；恢复后通过，源码无残留）：类别对调；未绘制轨迹静默丢弃；缺少单独注记；跟踪缺失数恒为 0；内部失败不包装；采样循环报告上一分钟；细化报告区间端点（首轮存活，补上细化测试后捕获）；跟踪丢失分钟；去掉卫星的非地球检查。
- 完整 `cargo xtask ci` 通过（fmt、clippy `-D warnings`、全部测试，其中 access 18、render 85（5 忽略）、engine 190（5 忽略）、ephem 64（8 忽略）、CLI 集成 45、automation 16 与控制通道 23，ui-egui 与其余测试均通过；WASM、mathlib、knowledge、54 篇中英文档、22 个包的分层、资源与 changelog 检查）。外部内核与特定 GPU 的忽略测试未启用；STK 对照测量未运行。

### Limitations

- 历元处没有状态的天体仍不采样轨迹（按用户决定）；访问几何仍只支持地球宿主。
- 0.1.88 列出的链覆盖缺口至此全部处理；剩余队列为空，下一步回到项目计划。

## [0.1.97] - 2026-12-15

### Changes

- 计划阶段 P1b（0.1.88 列出的链覆盖缺口，第一部分）：`kernel.trajectory` 遇到任何覆盖空洞都整体报错；广度优先链搜索在某段不覆盖时改走其他路径的情况没有测试；探查中还发现，时刻落在天体自身两段之间的空隙时，宿主解析的错误按段的总跨度判断，误称“另一段不覆盖”。
- engine：`chain_gap_class` 区分三类：`own_segment_covers`（自身某段覆盖，另一段结束，文本不变）、`inside_own_gap`（在自身段的跨度内但没有一段覆盖，错误说明 “a gap between its own segments”，要求加载覆盖该时刻的数据）、`outside_own_coverage`（文本不变）；自身段的判定与“是否由内核描述”共用 `segment_describes`；DEBUG 跟踪增加自身段数，仍不记录名称或路径。
- engine：段边界索引改为一个带 DEBUG 跟踪的函数 `spk_coverage_boundaries`（上限 200000），天体轨迹与 `kernel.trajectory` 共用。
- `kernel.trajectory`：没有 SPK 路径的样本不再使整个命令失败，而是成为只有 `et` 的 `covered: false` 项；覆盖样本带 `covered: true`。两个覆盖样本之间若有覆盖空洞（在相邻段边界之间各探测一次，最多 10000 次），在空洞内插入一个 `covered: false` 项；不同内核之间的连续交接不算空洞。回复增加 `gaps`；所有样本都未覆盖时返回 “every sample from startEt to stopEt is outside the SPK state coverage”。新增 DEBUG 跟踪 `engine::kernel_trajectory`：NAIF id、时间范围、项数、空洞数、探测数、坐标系与结果类别（ok/all_uncovered/probe_limit/错误类别），不记录路径。
- 坐标系说明（链覆盖段落：NAIF 优先级与不重试、三种间隙类别）与控制协议文档（新增 `kernel.trajectory` 说明）中英文已更新。

### Migration

- `kernel.trajectory` 在部分覆盖的范围上成功返回，含 `covered: false` 项，此前整体报错；每个样本增加 `covered`，回复增加 `gaps`，`count` 包含未覆盖项；全部未覆盖时的错误文本改变。
- 时刻落在天体自身两段之间时，宿主解析的错误文本改变（此前误称另一段不覆盖）。

### Validation

- 新增 engine 测试（与按段手工求和并经帧偏差旋转的期望值比较）：直达土卫六 → 太阳系质心与经土星质心的两条路径同时加载、后者较晚加载且只覆盖历元前后一天时，窗口内（历元与 ±1439 分钟）位置与速度等于经土星质心的手工求和、`kernel.state` 的来源是该段文件，窗口外（±2 天）等于直达路径的手工求和、来源是直达文件，`kernel.trajectory` 跨两次交接没有空洞；较高优先级的土卫六 → 土星质心段覆盖而土星质心 → 太阳系质心段不覆盖时，不改用直达路径重试，宿主解析给出“另一段不覆盖”，`kernel.trajectory` 把该时刻标为未覆盖而不整体失败；土卫六自身段被一小时空隙分开时，空隙内的错误说明自身数据的间隙而不提另一段，空隙之后再次等于手工求和，跨空隙的 `kernel.trajectory` 为 覆盖/未覆盖/覆盖 且未覆盖项落在空隙内，只在空隙内的范围返回全部未覆盖错误，跟踪中有 `inside_own_gap`（自身段数 2）与 ok/all_uncovered，且不含名称或路径。
- CLI 集成测试：`kernel --trajectory` 范围超出覆盖时成功，`count` 4、`gaps` 1，最后一项未覆盖且无状态；完全覆盖的范围 `gaps` 为 0。原有 `kernel.trajectory` 测试（包括跨内核交接只有 2 个样本、全部在覆盖外时报 “outside”）不变并通过。
- 变异检查（8 项，均使测试失败；恢复后通过，源码无残留）：间隙类别改回按跨度判断；自身空隙文本丢失；`SpkSet` 保留先加载的段；不插入探测到的空洞；每个边界都插入空洞；接受全部未覆盖；空洞不计入 `gaps`；跟踪结果类别错误。
- 完整 `cargo xtask ci` 通过（fmt、clippy `-D warnings`、全部测试，其中 engine 188（5 忽略）、ephem 64（8 忽略）、CLI 集成 45、automation 16 与控制通道 23，render、ui-egui 与其余测试均通过；WASM、mathlib、knowledge、54 篇中英文档、22 个包的分层、资源与 changelog 检查）。外部内核与特定 GPU 的忽略测试未启用；STK 对照测量未运行。

### Limitations

- `kernel.trajectory` 的探测上限（10000）没有单独测试；合成测试无法产生 `OutOfRange`，因此“`OutOfRange` 视为未覆盖”没有测试。天体轨迹仍在每个段边界保守地插入间隙样本。
- 0.1.98 继续：无法在历元定位的天体在轨迹中加以标注（不再静默丢弃）；访问计算在区间内部依赖失败时给出所在分钟。

## [0.1.96] - 2026-12-15

### Changes

- 计划阶段 P1b（剩余队列“CLI `render` 固定第 0 分钟”）：CLI `render` 只能画样例场景的第 0 分钟，也不运行其他无界面图像的检查；应用 `--screenshot` 的 `--minutes` 直接赋值，NaN 也会被画出；控制通道与应用各有一份构建后检查，顺序不同。
- automation：新增 `set_headless_minutes`，经 `time.set`（引擎唯一的时刻规则，要求有限数）设置绘制时刻，DEBUG 跟踪 `automation::set_headless_minutes` 记录请求分钟（非有限时为 null）、是否有限、类别（set/invalid_time）与引擎当前分钟。新增 `check_headless_world`：先向引擎记录第一条场景提示，再拒绝带提示的场景（`refused_notice`），再拒绝未画出的根数卫星（`refused_elements`），成功时返回解析天体目录 id；DEBUG 跟踪 `automation::check_headless_world` 记录对象、轨迹与提示数、类别与解析天体 id，不记录名称或文本。控制通道 `ui.screenshot` 改用它，类别与文本不变。
- CLI：`render --minutes M`（默认 0，允许负值）经 `set_headless_minutes` 设置时刻，在引擎当前时刻构建世界，运行 SPK 任务检查与 `check_headless_world`，拒绝时不创建目录、不写文件。新增 DEBUG 跟踪 `cli::render`：像素尺寸、请求分钟、所画 TAI 历元与结果类别（written/invalid_size/invalid_time/refused_*/scene_error/io_error/render_error）及 EOP 来源，不记录输出路径。
- 应用：`--minutes` 经 `set_headless_minutes`；`--screenshot` 改用 `check_headless_world`（先检查场景提示，再检查根数卫星）。
- 应用 `--screenshot` 与 CLI `render` 输出 `wrote <path> (minutes: M, eopSource: …)`，有解析天体时另加 `analyticBodies`。坐标系说明与控制协议文档（中英）已更新。

### Migration

- 应用 `--screenshot` 与 CLI `render` 的输出行增加 `minutes`。
- 应用 `--minutes NaN`/`inf` 现在被拒绝（此前直接使用）。
- CLI `render` 现在可能因场景提示或未画出的根数卫星而拒绝（样例场景两者都没有，输出不变）；CLI 新增对 `stkcraft-automation` 与 `stkcraft-trace` 的依赖（均为工作区内 crate）。
- 应用同时有场景提示与未画出的根数卫星时，报告的拒绝原因改为场景提示，与控制通道一致。

### Validation

- 新增测试：`check_headless_world` 的三个类别、先查场景提示再查根数卫星、跟踪的计数与类别不含名称或文本、有提示时引擎诊断日志恰好记录一次拒绝；`set_headless_minutes` 接受 30 与 -15、拒绝 NaN 与无穷大且引擎时刻不变、跟踪类别与分钟；CLI 单元测试中第 0 与第 30 分钟写出不同的 PNG、NaN 与零宽度被拒绝且不改写已有文件、`cli::render` 跟踪类别、分钟、EOP 来源与不同历元且不含路径、两次写出都经过共用检查；CLI 集成测试中 `--minutes -15` 与 `30` 输出各自分钟且图像不同，`NaN` 与 `inf` 失败且不改写文件，`render_writes_a_png` 断言 `minutes: 0`。控制通道原有截图测试不变并通过。
- 变异检查（9 项，均使测试失败；恢复后通过，源码无残留）：CLI 固定第 0 分钟；CLI 直接赋值分钟；CLI 跳过共用检查；CLI 输出行缺分钟；CLI 跟踪恒为 written；共用检查顺序对调；不记录场景提示；共用检查跟踪类别恒为 ok；`set_headless_minutes` 直接赋值。
- 完整 `cargo xtask ci` 通过（fmt、clippy `-D warnings`、全部测试，其中 automation 16 与控制通道 23、CLI 单元 1 与集成 45、engine 185（5 忽略）、render 84（5 忽略）、scenario 64，ui-egui 与其余测试均通过；WASM、mathlib、knowledge、54 篇中英文档、22 个包的分层、资源与 changelog 检查）。STK 对照测量未运行。

### Limitations

- 应用 `main` 中 `--screenshot` 的调用点没有单独测试，它调用的是上述已测试的共用函数。
- CLI `render` 仍只画样例场景且不加载内核，因此不采样天体轨迹。
- 剩余队列：0.1.88 列出的链覆盖缺口。

## [0.1.95] - 2026-12-15

### Changes

- 计划阶段 P1b（用户决定：`body.set` 扩到全部 32 个天体，项目文件升级到 schema 12）：显示中心天体此前只能是地球、太阳、月球，即 schema 11 项目文件能保存的三个值。
- scenario：`CentralBody` 包含 32 个类型化天体（地球、太阳、月球在前），与 `BodyId` 一一对应，项目文件中写目录 id（如 `titan`）；新增 `allowed_in_schema_11`。`SCENARIO_SCHEMA_VERSION` 为 12，`LEGACY_SCENARIO_SCHEMA_VERSION` 为 11：schema 12 直接加载，schema 11 迁移加载且中心天体必须是 earth、sun 或 moon（否则视为损坏），输入字节不被修改，保存一律写 12；其他版本照旧拒绝。DEBUG 跟踪 `scenario::load_schema` 记录版本、类别（current/migrated_from_11/unsupported/corrupt/too_large/invalid）与中心天体 NAIF id，不记录名称、路径或错误文本。
- engine：`body.set` 与 `scenario.set centralBody` 接受任意类型化天体，其他名称以 “expected one of the 32 typed bodies …” 拒绝且不改场景；`engine::body_param` 跟踪改为记录错误类别，不再记录错误文本。显示中心天体仍不改变状态回复中的属主。
- 界面：引擎中心天体为其他天体（经控制通道设置或从 schema 12 文件加载）时同步到视图；用户在界面中选择的天体仍优先。坐标系说明与控制协议文档（中英）已更新。

### Migration

- 保存的项目文件为 schema 12，旧版本程序无法打开；schema 11 文件可以打开，下次保存时成为 schema 12。
- `body.set`/`scenario.set` 此前拒绝的天体（如 `mars`、`pluto`）现在被接受；`body_param` 拒绝的文本改变。

### Validation

- 新增测试：32 个天体的解析（大小写与空白）、与 `BodyId` 一一对应、文件名等于目录 id、schema 11 标志；每个天体的 schema 12 保存与加载；schema 11 文件迁移加载、输入不变、再保存为 12，schema 11 中的 mars 与 schema 12 中的 phoebe 被拒绝，schema 10 与 13 不受支持，跟踪类别与版本且不含文本；engine 中 mars、titan、pluto、charon 可设置，`object.state` 的 `centralBody` 变化而 `body` 仍为属主，`scenario.set` 可设置 titan，phoebe 被拒绝且场景字节不变，保存为 schema 12；控制通道 `body.set mars` 成功、phoebe 失败；界面同步引擎的 titan，用户选择优先。原有期望 schema 11 或以 mars/pluto 作为无效天体的测试已更新。
- 变异检查（9 项，均使测试失败；恢复后通过，源码无残留）：解析只接受前三个天体；titan 映射到 saturn；一个天体名称错误；关闭 schema 11 迁移；schema 11 接受任意天体；schema 11 标志恒真；保存写 11；加载类别对调；`body_param` 跟踪记录错误文本。
- 完整 `cargo xtask ci` 通过（fmt、clippy `-D warnings`、全部测试，其中 scenario 64、render 84（5 忽略）、engine 185（5 忽略）、automation 13 与控制通道 23、ui-egui 118（1 忽略）、CLI 44；WASM、mathlib、knowledge、54 篇中英文档、22 个包的分层、资源与 changelog 检查）。STK 对照测量未运行。

### Limitations

- 架构、设计校准与文件格式对等文档中注明日期的 “schema 11” 集成记录是历史快照，未改；对等文档的行由维护者批量更新。
- 剩余队列：CLI `render` 固定第 0 分钟；0.1.88 列出的链覆盖缺口。

## [0.1.94] - 2026-12-15

### Changes

- 计划阶段 P1b（用户决定：零 EOP 保持默认，但处处标注）：未设置 EOP 时地球自转相关结果按 UT1-UTC = 0、无极移计算。状态、星下点、访问与报告的回复已带 `eopSource`，但 3D、二维轨道与 2D 地图视图、PNG 导出、截图、报告文件与 `propagate.track` 都不显示这一默认值，2D 地图还自带一份判断。
- scenario：`Scenario::eop_source` 是唯一规则（`provided`/`zero_default`），DEBUG 跟踪 `scenario::eop_source` 只记录是否设置与类别，不记录 EOP 数值；`engine::eop_source` 改为调用它。
- render：`WorldSnapshot::eop_source` 与 `Scene::eop_source` 携带类别（地图由场景设置，二维轨道视图从世界快照复制，不由场景构建的场景为空、不标注）；`render::map_sun` 跟踪改用同一类别。
- ui-egui：一行本地化文本“EOP：零默认值（UT1-UTC = 0，无极移；精度未验证），可用 eop.set 设置”（八种语言目录），由 `ui::eop_scene_label` 决定是否显示，排在隐藏天体之后、解析星历标注之前；3D、二维轨道与 2D 地图视图显示，星系视图不显示。PNG 导出中地图与二维轨道画在图上、3D 写入状态栏；`ui::export_png_to` 跟踪新增输入 `eop_source` 与输出 `eop_line`（是否画出该行，不记录文本）。
- `ui.screenshot` 回复与 `automation::screenshot` 跟踪带 `eopSource`/`eop_source`；应用 `--screenshot` 与 CLI `render` 输出 `wrote <路径> (eopSource: …)`。
- engine：`report.generate` 未设置 EOP 时，TXT 内容在标题下一行、CSV 内容以首行 `# ` 注释写入 `EOP: zero_default (UT1-UTC = 0, no polar motion; accuracy unverified)`（DEBUG 跟踪 `engine::report_content_with_eop`）；`report.chart` 把该行写入标题；`propagate.track` 回复改为 `{"points": [...], "eopSource": ...}`。坐标系说明与控制协议文档（中英）已更新。

### Migration

- `propagate.track` 的回复由数组改为对象，点列在 `points` 中。
- 未设置 EOP 时，`report.generate` 的 CSV 内容（包括写入的文件）首行是 `# EOP: zero_default …` 注释，表头在第二行；TXT 内容在标题下多一行；`report.chart` 的标题多出该行。设置 EOP 后与此前相同。
- `ui.screenshot` 回复多出 `eopSource`；应用截图与 CLI `render` 的输出行多出 `(eopSource: …)`。

### Validation

- 新增测试：scenario 规则的两种类别与跟踪（不含 EOP 数值）；render 世界快照、二维轨道视图与地图的类别（不可用的月球地图与默认场景为空）；界面行的顺序（隐藏天体、EOP、解析标注、注记）、只在 `zero_default` 时显示、中文文本与跟踪类别；地图与二维轨道 PNG 导出在无 EOP 时画出该行、设置 EOP 后不画，跟踪记录 `eop_line` 与类别且不含路径；控制通道截图回复与跟踪在样例中为 `zero_default`、`eop.set` 后为 `provided`；报告 TXT/CSV 内容、图表标题与 `propagate.track` 在两种类别下的内容与跟踪；CLI `render` 输出类别。依赖 CSV 首行为表头的 engine 与 CLI 测试改为先检查零 EOP 注释行。
- 变异检查（14 项，均使测试失败；恢复后通过，源码无残留）：scenario 规则对调；engine 不用规则；世界快照写死 provided；地图写死 provided；二维轨道不复制类别；界面规则忽略类别；EOP 行排在解析标注之后；3D/二维轨道导出与地图导出各自丢掉该行（起初存活，在导出跟踪增加 `eop_line` 并补充导出测试后被发现）；截图回复写死类别；报告行从不/总是写入；图表标题不标注；`propagate.track` 类别错误；CLI 输出写死类别。
- scenario（62 项）、render（84 项，5 项忽略）、engine（184 项，5 项忽略）、automation（13 项，另含控制通道 23 项）、ui-egui（117 项，1 项忽略）、CLI（44 项）与应用测试通过；完整本地 `cargo xtask ci` 通过（Windows），含 fmt、clippy `-D warnings`、WASM 检查、mathlib、知识包、54 份双语文档、22 个包的分层检查与资产检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- 3D 视图与 3D PNG 导出需要 GPU 才能在测试中运行；3D 导出与二维轨道导出共用同一组标签（已测试），3D 状态栏文本没有单独测试。应用 `--screenshot` 的输出行在可执行文件 `main` 中，没有单独测试。
- 剩余队列：`body.set` 扩到 32 个天体并升 schema 12；CLI `render` 固定第 0 分钟；0.1.88 列出的链覆盖缺口。内核父天体下的解析天体按用户决定继续拒绝。

## [0.1.93] - 2026-12-15

### Changes

- 计划阶段 P1b（剩余队列“各入口采样轨迹的宿主不同”）：天体轨迹只围绕调用方指定的宿主采样，而四个入口各自用自己的代码决定宿主：界面视图按视图和中心天体（球体加目录父天体），应用的无界面截图按焦点加父天体，控制通道截图写死 `["earth", "sun"]`，CLI `render` 不取任何宿主。结果大多一致只是巧合（地球的目录父天体正好是太阳），没有测试把几份代码联系起来。
- render：新的 `trajectory_hosts(TrajectoryView, focus)` 是唯一规则：`None` 不取；太阳系视图或焦点 `solar-system` 取太阳；二维轨道视图取焦点；球体取焦点及其目录父天体。焦点去空白并转小写；目录外的焦点原样保留、没有父天体。DEBUG 跟踪 `render::trajectory_hosts` 记录视图类别、焦点是否为目录天体、宿主数量与宿主 id，目录外的 id 记为 `unknown`，不记录其文本。
- 界面的 `View::trajectory_view`（地图与星系为 `None`）、应用的 `--screenshot`（以焦点为球体）、控制通道截图与 CLI `render`（默认相机为地球球体）都改为调用这条规则。坐标系说明（中英）写明了规则。

### Migration

- 现有入口的宿主不变。CLI `render` 现在请求地球与太阳，但它不加载内核，没有内核天体位置时不采样，输出不变。

### Validation

- 新增 render 测试：地球、土卫六、月球、太阳球体，带空白与大写的焦点，焦点 `solar-system`，太阳系视图，二维轨道视图，`None` 与目录外焦点各自的宿主；跟踪依次记录视图类别、焦点是否已知、宿主数量与宿主 id，目录外的焦点记为 `unknown` 且不出现其文本。
- 新增 ui-egui 测试：五个视图对应的轨迹视图类别；界面地球球体与控制通道截图、CLI `render` 取同样的地球与太阳，太阳系视图与 `--body solar-system` 截图相同，地图与星系不取。
- 新增 automation 测试：加载内核天体位置后，控制通道截图调用规则一次，视图为 globe，宿主为地球与太阳，与界面地球球体相同。
- 变异检查（8 项，均使测试失败；恢复后通过，源码无残留）：球体丢掉父天体；二维轨道视图加上父天体；焦点 `solar-system` 不映射为太阳；不转小写；界面地图映射为球体；控制通道截图改用其他焦点；跟踪的宿主数量错误；目录外宿主文本写入跟踪。
- render（83 项，5 项忽略）、engine（183 项，5 项忽略）、automation（13 项，另含控制通道 23 项）、ui-egui（115 项，1 项忽略）、CLI（44 项）与应用测试通过；完整本地 `cargo xtask ci` 通过（Windows），含 fmt、clippy `-D warnings`、WASM 检查、mathlib、知识包、54 份双语文档、22 个包的分层检查与资产检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- 应用的 `--screenshot` 调用点在可执行文件的 `main` 中，没有单独测试；它与界面球体用同一个已测试的规则。
- 剩余队列：CLI `render` 固定第 0 分钟；0.1.88 列出的链覆盖缺口。需要用户决定：`body.set` 的项目文件格式策略、内核父天体下的解析天体、零 EOP 是否改为拒绝。

## [0.1.92] - 2026-12-15

### Changes

- 计划阶段 P1b（SPK 策略，用户决定“加载时必须校验”）：文件加载早已拒绝没有 `sha256` 的 SPK（`read_kernel_file`），预置手动 SPK 与托管内核也都经过校验，但这一不变量没有成文、加载拒绝没有跟踪，下游又有六处以四种不同文本各自重查；轨迹诊断记录还会静默丢弃没有校验标识的来源。
- engine：新的 `verified_spk_hash` 是唯一规则，说明每条插入路径都先校验、保留该检查是为了让将来的插入路径无法静默使用未校验数据；以 "loaded SPK has no verified SHA-256"（完整性错误类）拒绝。`contains_unverified_spk`、元素宿主来源、文件加载、`prepare_verified_spk`、`kernel.state` 的来源列表与 `kernel.bodies` 段列表都改为调用它。轨迹诊断改为对未校验来源记录 `null` 并计数 `unverified_sources`，不再丢弃。DEBUG 跟踪 `engine::verified_spk_hash` 记录 verified（含 SHA-256）或 unverified，不含路径。
- `read_kernel_file` 有了 DEBUG 跟踪 `engine::read_kernel_file`：输入为期望类别（any/spk/non_spk）与是否给出哈希；输出为种类与字节数，或拒绝类别 `refused_missing_hash`、`refused_integrity`、`refused_spk_in_non_spk_slot`、`refused_not_spk`（其他错误取错误类）。不记录路径、名称或错误文本。拒绝文本改为命名常量；界面匹配的 "SPK requires an explicit SHA-256" 保持不变。
- 控制协议文档（中英）新增 `kernel.load` 的加载与校验规则。

### Migration

- 无行为变化。理论上不可达的下游检查文本（"host SPK is unverified"、"SPK source is not verified"、"SPK verification identity unavailable"）统一为 "loaded SPK has no verified SHA-256"；轨迹诊断记录的 `source_sha256` 对未校验来源为 `null`，并新增 `unverified_sources`。

### Validation

- 新增 2 项 engine 测试：
  - `kernel.load` 依次尝试 SPK 无哈希、错误哈希、`expectedKind: non-spk`、正确哈希，LSK 以 `expectedKind: spk`、无哈希与正确哈希：回复文本分别为 SPK/LSK 需要哈希、SHA-256 不一致与“非 SPK 内容”，界面匹配的文本不变；跟踪依次记录 refused_missing_hash、refused_integrity、refused_spk_in_non_spk_slot、loaded_spk、refused_not_spk、refused_missing_hash、loaded_other，以及期望类别、哈希标志、种类与字节数，不含路径或错误文本。随后经 `prepare_verified_spk`/`install_verified_spk` 安装第二个 SPK，引擎持有的每个 SPK 都以各自的文件哈希通过 `verified_spk_hash`。
  - 直接把内存中的未校验 SPK 放入引擎：辅助函数拒绝并记录 unverified；`kernel.state` 与 `kernel.bodies` 以统一文本拒绝；元素宿主来源以 “SPK graph contains unverified files” 拒绝。
- 已有的加载拒绝测试（`crates/engine/tests/kernel_integrity.rs` 中缺少与错误哈希时已加载内核不变、原位改写被拒绝）保持通过。
- 变异检查（9 项，均使测试失败；恢复后通过，源码无残留）：辅助函数返回占位哈希；接受缺少的哈希；忽略 non-spk 期望；拒绝类别对调；加载类别对调；哈希标志恒真；跳过元素宿主检查；跳过 `kernel.state` 来源检查；跳过段列表检查。
- engine（183 项，5 项忽略）、automation（12 项，另含控制通道 23 项）、ui-egui（114 项，1 项忽略）、CLI（44 项）与应用测试通过；完整本地 `cargo xtask ci` 通过（Windows），含 fmt、clippy `-D warnings`、WASM 检查、mathlib、知识包、54 份双语文档、22 个包的分层检查与资产检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- 轨迹诊断记录中的 `unverified_sources` 与 `null` 哈希没有读取诊断记录的测试；当前没有任何路径能让引擎持有未校验 SPK，因此该字段在实际中恒为 0。
- 剩余队列：各入口采样轨迹的宿主不同；CLI `render` 固定第 0 分钟；0.1.88 列出的链覆盖缺口。需要用户决定：`body.set` 的项目文件格式策略、内核父天体下的解析天体、零 EOP 是否改为拒绝。

## [0.1.91] - 2026-12-15

### Changes

- 计划阶段 P1b（SPK 策略，用户决定）：`object.state` 原是唯一回答 SPK 卫星的入口（ICRF 取内核状态并附属主相对字段，且只为 SPK 卫星接受 `origin` 为 `ssb`/`heliocentric`），而任务状态服务、访问、报告、星下点、轨迹、截图与界面导出都拒绝它们。按用户选择，`object.state` 现在与其他入口一致拒绝。
- engine：删除 `object.state` 的 SPK 分支与 `kernel_state`。SPK 卫星及其上的传感器经任务状态服务求解，在 ICRF、其他坐标系与 body-fixed 中得到同一原因（"SPK mission state unavailable until coordinate-scale-aware source provenance is implemented"，传感器为 "SPK sensor state …"），body-fixed 不再给出单独的 "SPK satellites support only the ICRF frame"。`origin` 对所有对象只接受 `geocentric`，其余以 "global origin conversion unavailable …" 拒绝；只有 SPK 卫星能到达的日心坐标系检查随之删除。`spk_state_wrt_tai` 仍供宿主解析使用。
- DEBUG 跟踪 `engine::cmd_object_state` 增加结果类别 `state`/`refused_spk`/`error`（SPK 卫星或其传感器的失败记为 `refused_spk`）；错误分支只记 `error_class`，不再记录可能含对象名的错误文本。
- 原始内核状态仍由 `kernel.state` 提供（`target`、`center`、TDB 秒 `et`；TDB 时间率速度；`coordinateConvention: unverified`）。坐标系说明与控制协议文档（中英）已更新。

### Migration

- `object.state` 对 SPK 卫星及其上的传感器现在返回错误（此前返回 ICRF 内核状态及 `relativeXKm` 等属主相对字段）。需要原始数据的客户端改用 `kernel.state`，`center` 取 399（地球）、属主 NAIF id 或 0（太阳系质心）。
- `origin` 为 `ssb` 或 `heliocentric` 时对所有对象返回 `invalid_params`；此前只对 SPK 卫星可用。

### Validation

- 新增回归测试 `object_state_refuses_spk_satellites_like_every_entry`：一颗内核链完整且已校验的 SPK 卫星及其传感器，`object.state` 在 icrf、ecef、bodyfixed 与 origin ssb 中均拒绝（卫星与传感器各用自己的原因），`satellite.state`、`object.subpoint`、`access.compute` 与 `report.generate` 同样拒绝；场景字节不变；`kernel.state` 仍给出 7000 km；跟踪依次记录 6 次 `refused_spk`、TLE 卫星的 `state` 与未知对象的 `error`，不含名称或错误文本。
- 迁移的测试：天然卫星拥有的 SPK 航天器（Moon、Titan）对地球、属主与太阳系质心的手工求和改经 `kernel.state` 检查，并断言 `object.state` 拒绝；断链与多段链覆盖测试在相同 ET 上检查 `kernel.state` 的成功与失败；SSB 组合与地球偏移改经 `center` 0 的 `kernel.state` 检查，`object.state` 的 origin ssb 被拒绝；TDB 时间轴测试改为检查 `kernel.state` 的 TDB 速度（`velocityTimeScale: TDB`）。
- 变异检查（7 项，均使测试失败；恢复后通过，源码无残留）：任务服务对 SPK 卫星回退到解析状态；跳过 SPK 传感器检查（传感器改得卫星的原因，补充按原因断言后被发现）；恢复非地心 origin；body-fixed 改回单独文本；跟踪类别对调；跟踪的 SPK 标志恒为假；`spk_object` 忽略传感器。
- engine（181 项，5 项忽略）、automation（12 项，另含控制通道 23 项）、ui-egui（114 项，1 项忽略）、CLI（44 项）与应用测试通过；完整本地 `cargo xtask ci` 通过（Windows），含 fmt、clippy `-D warnings`、WASM 检查、mathlib、知识包、54 份双语文档、22 个包的分层检查与资产检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- 坐标时间尺度感知的 SPK 任务状态尚未实现，SPK 卫星在所有任务入口仍不可用；`kernel.state` 的坐标约定标为 unverified。
- 剩余队列：0.1.92 统一并测试“已加载 SPK 均已校验”的不变量；各入口采样轨迹的宿主不同；CLI `render` 固定第 0 分钟；0.1.88 列出的链覆盖缺口。需要用户决定：`body.set` 的项目文件格式策略、内核父天体下的解析天体、零 EOP 是否改为拒绝。

## [0.1.90] - 2026-12-15

### Changes

- 计划阶段 P1b（无静默丢失）：无界面 `--screenshot` 与控制通道 `ui.screenshot` 各有一份几乎相同的轨道根数卫星轨迹检查（缺少对象或轨迹时拒绝截图），两份都没有测试和跟踪。拒绝原因用 `note.contains(名称)` 查找，名称是另一对象名称一部分时（如 `SAT` 与 `SAT-2`）可能报出另一对象的原因。
- automation：新的公共函数 `ensure_screenshot_elements_drawn` 是唯一的检查，与 `ensure_screenshot_mission_supported`、`ensure_screenshot_scene_supported` 并列；原因改为取以“名称: ”开头的注记，没有时用 “element orbit track unavailable”。DEBUG 跟踪 `automation::ensure_screenshot_elements_drawn` 记录根数卫星数、类别（drawn/missing_object/missing_track）以及原因是否来自注记，不记录名称或注记文本。
- 控制通道截图（结果类别仍为 `refused_elements`）与应用的无界面截图都改为调用它，删除两份循环。

### Migration

- 拒绝条件与信息格式不变；名称互相包含时，拒绝原因现在属于正确的卫星。

### Validation

- 新增 2 项 automation 测试：
  - 直接构造世界快照：根数卫星可求解且有周期时通过；求解失败时以自身注记拒绝，不取名称包含它的 `SAT-2` 的注记；有状态但无周期时以“track unavailable without verified host GM”拒绝；世界中缺少它且无注记时给出通用原因；没有根数卫星时通过。跟踪依次记录 drawn、missing_object、missing_track、missing_object、drawn 与对应的注记标志和卫星数，不含名称或注记文本。
  - 控制通道截图：样例场景加一颗未绑定 GM 的地球根数卫星时拒绝截图（类别 `refused_elements`，原因以该卫星名称开头，原文件不被覆盖）；绑定可校验的 PCK GM 后截图写出。
- 变异检查（7 项，均使测试失败；恢复后通过，源码无残留）：去掉对象检查；去掉轨迹检查；原因改回子串匹配；总用通用原因；类别对调；跟踪的注记标志错误；控制通道截图不调用检查。
- automation（12 项，另含控制通道 23 项）、engine（180 项，5 项忽略）、ephem（64 项，8 项忽略）、ui-egui（114 项，1 项忽略）、render（81 项，5 项忽略）、CLI（44 项）与应用测试通过；完整本地 `cargo xtask ci` 通过（Windows），含 fmt、clippy `-D warnings`、WASM 检查、知识包、54 份双语文档、22 个包的分层检查与资产检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- 应用的无界面截图调用同一个已测试的函数，但调用点在可执行文件的 `main` 中，没有单独测试。
- 剩余队列：各入口采样轨迹的宿主不同；CLI `render` 固定第 0 分钟；0.1.88 列出的链覆盖缺口。需要用户决定：`body.set` 的项目文件格式策略、SPK `object.state` 策略、未校验 SPK 策略、内核父天体下的解析天体、零 EOP 是否改为拒绝。

## [0.1.89] - 2026-12-15

### Changes

- 计划阶段 P1b（导出与视图一致）：侧栏隐藏的对象在三维/Orbit2d 视图与 2D 地图中不画出，但界面 PNG 导出直接使用完整场景，因此仍会画出它们；导出的拒绝检查也按完整场景进行，被隐藏的未校验根数卫星或 SPK 卫星仍会阻止导出一张不含它们的图；访问线的端点被隐藏时，三维导出整体失败。`body.set` 的扩展需要项目文件格式策略（需要用户决定），本次未做。
- ui-egui：新的 `StkApp::visible_scenario` 是唯一的可见场景过滤（没有隐藏对象时直接借用场景；否则移除隐藏对象及其上或指向它的传感器），DEBUG 跟踪 `ui::visible_scenario` 记录隐藏名称数、对象数、移除数与不在场景中的隐藏名称数，不记录名称。三维/Orbit2d 视图与交互地图改用它，删除原来各自的两份过滤代码。
- 导出：根数卫星与 SPK 的拒绝检查、三维世界（`export_world` 新增场景参数）与地图场景（新抽出的 `export_map_scene`）都使用可见场景。三维导出的访问线改由新的 `export_access_overlay` 决定：端点被隐藏时不画并在状态行注明 “access line omitted: endpoint hidden”，其他端点错误仍使导出失败；DEBUG 跟踪 `ui::export_access_overlay` 记录是否有访问线与类别（none/drawn/endpoint_hidden），不记录端点名称。

### Migration

- 只影响界面 PNG 导出：被隐藏的对象不再出现在导出中；被隐藏的未校验根数卫星或 SPK 卫星不再阻止导出，显示后照旧拒绝。命令、控制通道/无界面/CLI 截图与项目文件不变。

### Validation

- 新增 3 项 ui-egui 测试：
  - 隐藏 ISS（另加两个不存在的名称）后，导出的三维世界与视图的对象集合相同且不含 ISS，导出地图的标注不含 ISS，Globe、Orbit2d 与地图导出都写出文件；跟踪的移除数等于 `remove_object` 的结果、不在场景中的名称数为 2，且不含名称；取消隐藏后场景直接借用，ISS 回到导出中。
  - 隐藏未校验的根数卫星时地图导出成功，显示后以原有的待校验信息拒绝且不覆盖文件；隐藏 SPK 卫星时 Globe 与地图导出成功，显示后以原有的 SPK 信息拒绝且不覆盖文件。
  - 访问线的卫星端点被隐藏时 Globe 导出成功并注明省略，显示后画出且无注明；跟踪类别依次为 endpoint_hidden、drawn，不含端点名称。
- 变异检查（10 项，均使测试失败；恢复后通过，源码无残留：过滤不移除任何对象；视图不用过滤；导出三维世界用完整场景；导出地图用完整场景；导出不再改用可见场景；根数卫星检查用完整场景；SPK 检查用完整场景；端点被隐藏时访问线仍使导出失败；跟踪的移除数错误；跟踪的未知名称数取反。首轮中最后一项未被抓到（测试只隐藏了一个存在与一个不存在的名称，两种计数都为 1），改为隐藏两个不存在的名称后被抓到）。
- ui-egui（114 项，1 项忽略）、engine（180 项，5 项忽略）、ephem（64 项，8 项忽略）、render（81 项，5 项忽略）、CLI（44 项）、automation（含控制通道 23 项）与应用测试通过；完整本地 `cargo xtask ci` 通过（Windows），含 fmt、clippy `-D warnings`、WASM 检查、知识包、54 份双语文档、22 个包的分层检查与资产检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- 交互式 2D 地图画布改用同一过滤，但它只向屏幕绘制，没有可测的输出，这一处调用没有测试或变异检查。
- 被隐藏对象的数量统计依赖 `remove_object` 一并移除的传感器，同时隐藏卫星与其传感器时不会重复计数。
- 剩余队列：各入口采样轨迹的宿主不同；轨道根数轨迹拒绝检查在应用与 automation 中各一份；CLI `render` 固定第 0 分钟；0.1.88 列出的链覆盖缺口。需要用户决定：`body.set` 的项目文件格式策略、SPK `object.state` 策略、未校验 SPK 策略、内核父天体下的解析天体、零 EOP 是否改为拒绝。

## [0.1.88] - 2026-12-15

### Changes

- 计划阶段 P1b（自然卫星链的独立数值测试）：多段 SPK 链的覆盖范围是逐个时刻、由每一段的覆盖共同决定的，但原有测试中所有合成段都覆盖同一范围，没有测试过一条链上各段覆盖不同的情况。补测试时发现一处误导：链中间一段（如土星质心 → 太阳系质心）结束时，宿主解析的错误报告的是天体自身段的时间范围，而该范围包含所请求的时刻，看起来像是数据覆盖了这一时刻。
- engine：天体自身的段覆盖请求的 ET、而链上其他段不覆盖时，错误改为说明“自身段覆盖此 ET，但到地球的链上另一段不覆盖；请加载覆盖中间段的 SPK”；自身段已结束时保持原文。仍不改用解析星历。新的 `chain_gap_class` 给出原因类别（own_segment_covers / outside_own_coverage），DEBUG 跟踪 `engine::chain_gap_class` 只记录 ET 与段范围（TDB 秒）及类别，不含名称或路径。
- 测试夹具：`owner_chain_tests.rs` 的合成段可以只覆盖指定的 ET 范围（`spk_bytes_spanning`、`Setup::load_spanning`），记录仍在 ±ET_SPAN 的直线上，手工求和保持精确。

### Migration

- 仅当链上中间一段不覆盖、而天体自身段覆盖请求时刻时，宿主解析的错误文本改变；结果、命令与项目文件不变。

### Validation

- 新增 2 项 engine 测试，期望值均由手工对各段求和并做帧偏差旋转得到：
  - 土星质心 → 太阳系质心一段只覆盖历元前后 1 天时，历元处土卫六的宿主解析、任务宿主、场景位置与手工求和一致，土卫六上的 SPK 探测器可求状态；前后 2 天处宿主解析以新文本拒绝、任务宿主出错（不用解析土卫六）、场景把土卫六列入无法定位、探测器状态被拒绝；前后 1439 分钟处恢复并与手工求和一致。对照：土卫六自身段结束时保留原文。跟踪出现两种类别，不含名称或路径。
  - 土卫六相对土星的轨迹：土卫六一段变窄时，有位置的样本都在覆盖内且等于手工求和，覆盖外为间隙；土星一段被 1 秒空隙分成两段时，轨迹在空隙处有间隙样本，不跨空隙连线，两侧位置都等于手工求和。
- 变异检查（8 项，均使测试失败；恢复后通过，源码无残留：`SpkSet` 忽略段结束时刻；忽略段开始时刻；宿主解析对内核描述的天体改用解析星历；场景不再标记无法定位的天体；轨迹不再插入边界间隙样本；`chain_gap_class` 总是返回 outside_own_coverage；中间段的错误文本丢失；跟踪记录错误的类别）。
- engine（180 项，5 项忽略）、ephem（64 项，8 项忽略）、ui-egui（111 项，1 项忽略）、render（81 项，5 项忽略）、CLI（44 项）、automation（含控制通道 23 项）与应用测试通过；完整本地 `cargo xtask ci` 通过（Windows），含 fmt、clippy `-D warnings`、WASM 检查、知识包、54 份双语文档、22 个包的分层检查与资产检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- `kernel.trajectory` 遇到任何覆盖间隙仍整体报错，不分段；天体轨迹仍要求历元处可定位；广度优先搜索在某段不覆盖时改走另一条路径的情况没有测试；访问计算在受链覆盖限制的宿主上的预检没有测试。
- 仍需用户决定的 P1b 项：`object.state` 对 SPK 卫星的策略；未校验 SPK 的策略；内核父天体下的解析天体；零 EOP 是否改为拒绝。可直接继续的：`body.set` 仍只接受 32 个天体中的 3 个；界面导出画出隐藏对象、各入口轨迹宿主不同、轨道根数轨迹拒绝检查重复、CLI `render` 固定第 0 分钟。

## [0.1.87] - 2026-12-15

### Changes

- 计划阶段 P1b（显式来源、无静默回退）：六处入口各自手工组装渲染场景输入，且彼此不一致。界面三维/Orbit2d 视图与 2D 地图各写一份；界面 PNG 导出把新读取的 `scene_states()` 与视图缓存的天体轨迹混在一起，二者可能属于不同历元；控制通道截图因够不到界面层的轨道数据规则而另写一份；CLI `render` 漏掉了“内核描述但无法定位的天体”列表。`SceneOptions` 还有两个默认值：派生的 `Default` 关闭标签避让，`new()` 开启。
- scenario：新增纯数据结构 `SceneInputs`（内核天体位置、无法定位的天体、ET、天体轨迹、轨道周期、GM 来源）。
- render：`SceneOptions::default()` 等于 `new()`（开启标签避让）；新增 `SceneOptions::from_inputs`，DEBUG 跟踪 `render::scene_options_from_inputs` 只记录计数。
- engine：新增 `Engine::scene_orbit_inputs`（由界面层移入：有任务快照时取其周期与 GM 来源，否则只取 TLE 周期、无 GM 来源；跟踪 `engine::scene_orbit_inputs` 记录来源类别与计数）与 `Engine::scene_inputs`（同一次 `scene_states()`、轨道数据，以及在有内核天体时按给定宿主采样的轨迹；跟踪 `engine::scene_inputs` 记录 GM 来源类别、宿主数、内核代数、TAI 历元与计数或错误类别）。
- 调用方：CLI `render` 与控制通道截图改用 `scene_inputs` + `from_inputs`（控制通道仍在释放锁时采样轨迹，并保留前后一致性检查）；无界面截图经 `universe_scene_options_with_tracks`，它与 `universe_scene_options` 现在只是这一对函数的跟踪包装。界面的三维/Orbit2d 视图、2D 地图与 PNG 导出都从新的 `view_scene_inputs`（视图缓存的输入加 `scene_orbit_inputs`）构造选项；导出先按当前历元刷新视图缓存，再经新的 `scene_inputs_gate`（current/kernel_error/stale）检查后写出，不再单独读取场景状态。新增 DEBUG 跟踪 `ui::view_scene_inputs` 与 `ui::scene_inputs_gate`。

### Migration

- 命令、控制协议与项目文件不变。CLI `render` 现在与界面、截图一样隐藏内核描述但无法定位的天体。界面 PNG 导出使用与所见视图相同的天体轨迹与位置；内核刷新失败时导出报告该错误。

### Validation

- 新增 1 项 render 测试：`default()` 与 `new()` 相同且开启标签避让；`from_inputs` 保留每个输入，跟踪只记录计数。
- 新增 2 项 engine 测试：合成 SPK（地月质心、地球、月球，以及缺少到太阳系质心链的土卫六）下 `scene_inputs` 的位置、无法定位列表与 ET 等于 `scene_states()`，轨迹只按给定宿主采样且与 `scene_body_trajectories` 相同，空宿主列表不采样，未知宿主报错；没有内核时无位置与轨迹，无快照时只有 TLE 周期、无 GM 来源，有快照时等于快照的周期与 GM 来源，无场景时报 NoScenario；两个跟踪按顺序记录来源类别、计数与错误类别，不含名称或路径。
- 新增 1 项 automation 测试：控制通道截图恰好产生一条 `engine::scene_inputs` 记录，GM 来源为 snapshot、宿主数为 0、周期数与快照一致，并经过 `from_inputs`。
- 新增 2 项 ui-egui 测试：其一，视图输入带上缓存的每一项（位置、无法定位列表、ET、轨迹、仅 TLE 周期），地图选项同样带上；其二，刷新前门控为 stale；刷新后视图输入与地图选项等于 `scene_states()` 的结果；时间前进后缓存变为 stale，导出先刷新再写出，导出只产生一条 current 门控记录与一条视图输入记录，不再调用 `ui::universe_scene_options`；刷新失败时门控为 kernel_error。原有导出测试改为检查导出的视图输入记录。
- 变异检查（13 项，均使测试失败；恢复后通过，源码无残留：`from_inputs` 丢掉无法定位列表；默认值关闭标签避让；`scene_orbit_inputs` 忽略任务快照；其跟踪类别对调；`scene_inputs` 不按宿主采样轨迹；`scene_inputs` 丢掉无法定位列表；门控跳过历元检查；门控类别对调；导出不先刷新缓存；导出改回自行读取场景状态；视图输入丢掉轨迹；视图输入丢掉无法定位列表；控制通道截图不用任务快照。首轮中视图输入的两项未被抓到（夹具中二者为空），新增 `view_scene_inputs_carry_every_cached_input` 后均被抓到）。
- engine（178 项，5 项忽略）、ui-egui（111 项，1 项忽略）、render（81 项，5 项忽略）、CLI（44 项）、automation（含控制通道 23 项）、scenario 与应用测试通过；首次完整 CI 发现 render 新测试的数字分组与 automation 新测试模块的 `unwrap` 两处 clippy 错误，修正后无告警；完整本地 `cargo xtask ci` 通过（Windows），含 fmt、clippy `-D warnings`、WASM 检查、知识包、54 份双语文档、22 个包的分层检查与资产检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- CLI `render` 仍是固定的样例场景、第 0 分钟、无拒绝检查与解析天体标注，也不采样天体轨迹；它的改动没有单独测试（`render_writes_a_png` 仍通过）。
- 界面导出仍会画出在视图中隐藏的对象；各入口采样轨迹的宿主仍不同（控制通道固定为地球与太阳，无界面截图为焦点及其父天体，界面为中心天体）；轨道根数轨迹缺失时的拒绝检查在应用与 automation 中各有一份。
- 审计确认、仍需用户决定的 P1b 项：`object.state` 对 SPK 卫星的策略；未校验 SPK 的策略；内核父天体下的解析天体；零 EOP 是否改为拒绝。可直接继续的：多段自然卫星链覆盖窗口测试；`body.set` 仍只接受 32 个天体中的 3 个。

## [0.1.86] - 2026-12-14

### Changes

- 计划阶段 P1b（显式来源、无静默回退）：界面的画布、侧栏与 PNG 导出使用后台校验的 GM 快照，校验完成前拒绝轨道根数卫星；访问与报告面板却经 `access.compute`、`report.generate`、`report.chart` 调用 `Engine::mission_snapshot()`，在界面线程上同步重读每个绑定的 PCK。因此画布说“不可用”时访问面板可能已给出窗口，PCK 文件变化后画布继续绘制而访问失败。`Engine::verified_gm` 是第三份 GM 视图，只在加载、绑定、撤销与重做时更新，`scenario.info` 据此报告绑定状态，可能与实际求解不一致。
- engine：新的 `GmSnapshotPolicy`（默认 `Synchronous`，或 `Published`）与唯一的解析入口 `current_gm`。无界面会话（CLI、MCP、无界面截图）仍每次同步校验。界面会话经 `enable_published_gm` 切换后只用 `publish_gm_validation` 发布的后台结果；尚未发布或其键与当前场景不一致（过期）时，轨道根数卫星以 “pending background PCK verification” 拒绝，TLE 卫星不受影响；`clear_published_gm` 撤回结果。`mission_snapshot()` 与 `scenario.info` 都取自 `current_gm`；删除 `verified_gm` 与 `refresh_gm_bindings`。
- ui-egui：`GmValidationCache::update` 改为取 `&mut Engine`，接受后台结果时发布给引擎，缓存清空、重新校验或键变化时撤回。应用在启动控制通道之前启用发布策略，`StkApp::new` 也会启用，因此画布、面板与界面进程内的控制通道共用同一快照，界面线程不再读取 PCK 文件。
- 新增 DEBUG 跟踪 `engine::gm_snapshot`：输入绑定数；输出来源类别（synchronous/published/pending/stale）与已校验绑定数。不记录路径、对象名或 GM 数值。

### Migration

- `scenario.info` 的 `gmBindings[].status` 文本改变：已校验为 “content matched; user-supplied source; revalidated before use”（去掉前缀 “last check: ”）；失败为 “unverified: <原因>”（原为 “last check: <原因>”）；界面进程中后台校验未完成时为 “pending background PCK verification”。按前缀匹配的脚本需要更新。
- 在界面应用进程内（含其控制通道），轨道根数卫星的状态、访问与报告命令在后台 PCK 校验完成前返回 pending 错误；无界面 CLI、MCP 不变。项目文件与数值结果不变。

### Validation

- 新增 2 项 engine 测试：默认同步会话中根数卫星的状态与轨道报告成功、状态为 matched；启用发布策略但未发布时，根数卫星的状态与报告以 pending 拒绝，TLE 状态与访问照常，状态为 pending；发布后状态与同步结果相差小于 1e-9 km，删除 PCK 文件后仍可求解，而同步会话失败；场景编辑使结果过期并再次拒绝，重新发布后恢复，撤回后拒绝；跟踪依次记录 synchronous/pending/published/stale 与已校验数 1/0/1/0，不含路径、名称或 GM 数值。
- 新增 1 项 ui-egui 测试：`StkApp::new` 之后根数卫星的状态与报告命令以 pending 拒绝，TLE 照常；真实后台校验完成后命令结果与同步校验相差小于 1e-9 km，报告可生成；重新校验（`invalidate` 后的下一次更新）撤回结果。原有绑定状态断言按新文本仍通过。
- 变异检查（10 项，均使测试失败；恢复后通过，源码无残留）：未发布时回退到同步校验；忽略过期键检查；发布无效；撤回无效；跟踪类别对调；已校验计数取反；状态总是 matched；界面不启用发布策略；界面接受结果时不发布；键变化时不撤回。
- engine（176 项，5 项忽略）、ui-egui（109 项，1 项忽略）、CLI（44 项）、automation（控制通道 23 项）、render 与应用测试通过；首次完整 CI 发现 `current_gm` 的返回类型触发 clippy `type_complexity`，改用类型别名后无告警；完整本地 `cargo xtask ci` 通过（Windows），含 fmt、clippy `-D warnings`、WASM 检查、知识包、54 份双语文档、22 个包的分层检查与资产检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- 发布的结果只按场景键判定是否过期；校验之后 PCK 文件被改动而场景未变时，界面继续使用已校验的数值，直到在内核面板重新校验。这与画布原有行为一致。
- 应用在启动控制通道前启用发布策略这一点没有测试：它在可执行文件的 `main` 中；`StkApp::new` 启用策略有测试覆盖。
- WASM 界面没有后台校验，根数卫星在界面中仍被拒绝（原有行为）。
- 审计确认、留待后续的 P1b 项：`object.state` 对 SPK 卫星与其他入口不一致（统一策略需要用户决定）；未校验 SPK 的策略不统一（需要用户决定）；各截图/导出入口各自组装场景输入；多段自然卫星链覆盖窗口的测试。
- 内核父天体下的解析天体仍被隐藏、零 EOP 是否改为拒绝，均需要用户决定；`body.set` 仍只接受 32 个天体中的 3 个。

## [0.1.85] - 2026-12-14

### Changes

- 计划阶段 P1b（显式来源、无静默回退）：未设置 EOP 时，地球自转相关计算（场景 `scenario` 的地固状态与地面对象、引擎的 body-fixed 与根数卫星地心坐标系、2D 地图）按 UT1-UTC = 0、无极移进行。界面状态栏会提示，但状态、访问与报告的结果本身不说明，脚本无法判断数值是否用了真实 EOP。
- 新的 `engine::eop_source` 统一给出 EOP 策略：已设置为 `provided`，否则为 `zero_default`。`satellite.state`、`object.state`（含 SPK 分支）、`object.subpoint`、`access.compute`、`report.generate` 与 `report.chart` 的回复新增 `eopSource`。计算、拒绝条件、项目文件与 `scenario.info` 不变。
- 新增 DEBUG 跟踪 `engine::eop_source`：只记录是否设置 EOP 与类别，不记录 EOP 数值、对象名或路径。

### Migration

- 仅回复新增字段 `eopSource`；其他字段与错误码不变。

### Validation

- 新增 2 项 engine 测试：样例场景未设置 EOP 时六个回复都为 `zero_default`，`eop.set` 后都为 `provided`；地面站的 ICRF 位置与 ISS 的 ECEF 位置随 EOP 变化超过 1 m，说明该字段标明的策略确实影响结果；跟踪按顺序记录未设置/已设置及对应类别，不含 EOP 数值或名称。原有 SPK 状态测试补充检查 SPK 分支的 `eopSource`。
- 变异检查（9 项，均使测试失败；恢复后通过，源码无残留）：类别对调；跟踪记录错误的是否设置；`satellite.state`、`object.state` 的 SPK 分支与任务分支、`object.subpoint`、`access.compute`、`report.generate`、`report.chart` 各自丢掉 `eopSource`。
- engine（174 项，5 项忽略）、CLI（44 项）、automation（控制通道 23 项）、render、ui-egui 与应用测试通过；`cargo clippy -p stkcraft-engine --all-targets -D warnings` 无告警；完整本地 `cargo xtask ci` 通过（Windows），含 fmt、clippy `-D warnings`、WASM 检查、知识包、54 份双语文档、22 个包的分层检查与资产检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- 零 EOP 仍是默认策略；改为拒绝需要用户决定。2D 地图、3D 场景与 PNG 导出仍只在界面状态栏显示 EOP 状态。`propagate.track` 的回复是数组，加字段会改变回复结构，暂未加入。
- 审计确认、留待后续的 P1b 项：`object.state` 对 SPK 卫星与其他入口不一致（统一策略需要用户决定）；界面访问/报告面板与画布使用不同的 GM 快照，`Engine::verified_gm` 是第三份 GM 视图；未校验 SPK 的策略不统一；各截图/导出入口各自组装场景输入；多段自然卫星链覆盖窗口的测试。
- 内核父天体下的解析天体仍被隐藏（需要用户决定策略）；`body.set` 仍只接受 32 个天体中的 3 个。

## [0.1.84] - 2026-12-14

### Changes

- 计划阶段 P1b（显式来源、无静默回退）：2D 地图的晨昏线用宿主解析给出的太阳位置，但 `mission_host_position` 丢弃了来源，地图也没有收到场景的内核天体输入。因此加载 SPK 后地球与月球来自内核、太阳来自解析星历时，3D/Orbit2d 视图及其导出会标注太阳，2D 地图却不标注。坐标转换失败时，错误原因还被吞掉，只显示笼统提示。
- render：`Scene` 新增 `analytic_bodies`（与 `WorldSnapshot::analytic_body_ids` 含义相同）。`build_map_with_options` 按场景输入判定太阳来源（`map_sun_source`：kernel / kernel_unavailable / analytic / analytic_only），与 3D 规则及引擎宿主解析的覆盖规则一致；画出晨昏线且来源为 analytic 时列出 `sun`。太阳方向转换失败时，提示保留错误文本。
- ui-egui：交互地图的场景选项由新的 `map_scene_options` 提供，带上与 3D 视图相同的 SPICE 天体位置、内核不可用列表与 ET；地图提示前加上已有的本地化“解析星历（精度未验证）”标注。地图 PNG 导出同样加注，导出跟踪的 `analytic_bodies` 改为地图自己的列表，不再沿用 3D 世界的列表。没有新增界面文本。
- 新增 DEBUG 跟踪 `render::map_sun`：场景 TAI 历元；太阳来源类别、太阳状态是否可用、是否画出晨昏线、EOP 类别（provided/zero_default）。不记录对象名、路径或错误文本。记录 EOP 类别使零 EOP 回退在 DEBUG 中可见，面向用户的标注仍待后续。

### Migration

- 无。render 的 `Scene` 新增一个字段；命令、协议与项目文件不变。

### Validation

- 新增 1 项 render 测试：内核地球与月球旁的太阳被列出；太阳为内核天体或没有内核天体时不列出；太阳为“内核描述但无链”且宿主解析失败时不画晨昏线、不列出，并给出“Sun state unavailable”；跟踪记录四种来源类别、晨昏线是否画出与 EOP 类别，不含名称或错误文本。
- 新增 1 项 engine 测试（独立验证判定前提）：只加载地月质心、地球与月球 SPK 时，场景位置不含太阳，宿主解析对太阳报 analytic（约 1 au）；再加载太阳—太阳系质心边后，场景与宿主解析都给出内核太阳，并与手工求和再加帧偏差旋转的结果一致。
- 新增 1 项 ui-egui 测试：合成 SPK（地月质心、地球、月球）下，交互地图选项带上与 `scene_states` 相同的位置、不可用列表与 ET；地图 PNG 导出成功，跟踪 `analytic_bodies` 为 `["sun"]`；没有内核时为空；跟踪不含路径或名称。
- 变异检查（7 项，均使测试失败；恢复后通过，源码无残留）：没有内核天体时也标注太阳；内核太阳被标注；“内核描述但无链”被当作解析；交互地图选项丢掉 SPICE 位置；地图导出沿用 3D 世界的列表；跟踪的 EOP 类别对调；太阳从不列出。
- engine（172 项，5 项忽略）、render（80 项，5 项忽略）、ui-egui（108 项，1 项忽略）、automation、CLI 与应用测试通过；`cargo clippy -p stkcraft-render -p stkcraft-ui-egui -p stkcraft-engine --all-targets -D warnings` 无告警；完整本地 `cargo xtask ci` 通过（Windows），含 fmt、clippy `-D warnings`、WASM 检查、知识包、54 份双语文档、22 个包的分层检查与资产检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- 太阳方向坐标转换失败时保留错误文本这一点没有测试：用公开输入无法构造转换失败。
- 审计确认、留待后续的 P1b 项：缺少 EOP 时静默使用零 EOP（面向用户的标注）；`object.state` 对 SPK 卫星与其他入口不一致（统一策略需要用户决定）；界面访问/报告面板与画布使用不同的 GM 快照，`Engine::verified_gm` 是第三份 GM 视图；未校验 SPK 的策略不统一；各截图/导出入口各自组装场景输入；多段自然卫星链覆盖窗口的测试。
- 内核父天体下的解析天体仍被隐藏（需要用户决定策略）；`body.set` 仍只接受 32 个天体中的 3 个。

## [0.1.83] - 2026-12-14

### Changes

- 计划阶段 P1b（界面/PNG 与控制通道消费同一状态并标明来源）：界面导出自 0.1.78 起标注与内核天体同框的解析星历天体，而控制通道 `ui.screenshot` 画出同样的天体，回复却只有 `path`/`width`/`height`，3D 栅格图也不含文字，脚本无法知道图中哪些天体来自解析星历。现在成功回复新增 `analyticBodies`（`WorldSnapshot::analytic_body_ids` 的目录 id；没有内核天体时为空，与界面标注规则相同）。
- 截图在释放引擎锁采样轨迹前后比较历元、内核代次与场景修订；该检查此前内联且无测试，现抽为 `ensure_screenshot_inputs_unchanged`（`ScreenshotInputs`），报错文本不变。
- 新增 DEBUG 跟踪 `automation::screenshot`：像素尺寸、场景 TAI 历元与内核代次；结果类别（written/no_scenario/refused_spk/scene_error/inputs_changed/refused_notice/refused_elements/io_error/render_error）与解析天体目录 id。不记录输出路径、对象名或错误文本。automation 新增对 L0 `stkcraft-trace` 的依赖。
- 拒绝条件、写出的文件与图像不变。
- 文档：控制协议 `ui.screenshot` 一行改为实际参数与输出（此前列出的 `bytes` 从未返回）。

### Migration

- 仅控制通道回复新增字段 `analyticBodies`；错误码与其他字段不变。

### Validation

- 新增 3 项 automation 测试：合成 SPK（地月质心—太阳系质心、地球与月球—地月质心）下截图写出 PNG，`analyticBodies` 含太阳与火星、不含地球与月球，跟踪记录 written、相同目录 id、TAI 历元与内核代次且不含路径或对象名，`dispatch` 回复携带同一列表；只加载地球链时月球成为内核父天体下的解析子天体而被拒绝、不写文件，跟踪记录 refused_notice，无场景时记录 no_scenario；检查函数对相同输入通过，对历元、内核代次或场景修订任一变化（两个方向）都拒绝。控制通道测试核对无内核时 `analyticBodies` 为空数组。
- 变异检查（7 项，均使测试失败；恢复后通过，源码无残留）：回复丢掉 `analyticBodies`；列表恒为空；检查忽略历元；忽略内核代次；忽略场景修订；跟踪记录输出路径；拒绝被记为 written。
- automation（单元 9 项、控制通道 23 项）、engine、render、ui-egui、CLI 与应用测试通过；`cargo clippy -p stkcraft-automation --all-targets -D warnings` 无告警；完整本地 `cargo xtask ci` 通过（Windows），含 fmt、clippy `-D warnings`、WASM 检查、知识包、54 份双语文档、22 个包的分层检查与资产检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- 审计确认、留待后续的 P1b 项：2D 地图标注解析太阳；`object.state` 对 SPK 卫星与其他入口不一致（统一策略需要用户决定）；界面访问/报告面板与画布使用不同的 GM 快照，`Engine::verified_gm` 是第三份 GM 视图；未校验 SPK 的策略不统一；缺少 EOP 时静默使用零 EOP；各截图/导出入口各自组装场景输入；多段自然卫星链覆盖窗口的测试。
- 内核父天体下的解析天体仍被隐藏并使截图被拒（需要用户决定策略）；`body.set` 仍只接受 32 个天体中的 3 个。

## [0.1.82] - 2026-12-14

### Changes

- 计划阶段 P1b（单一状态来源、无静默回退）：场景的轨道周期与 GM 来源此前有第二个隐式来源。公开的 `Engine::mission_orbit_periods` 以空 GM 计算周期（根数卫星经 `.ok()` 静默丢弃），`Engine::mission_orbit_gm_bindings` 恒为空；`universe_scene_options` 总是用它们填充，界面画布在没有已校验快照时也回退到它们，导出与无界面截图要靠事后覆盖。只读审计（三路检查加逐条复核）确认此问题。
- 两个空 GM 方法已删除。新的 `Engine::interactive_orbit_periods` 明确命名与 `interactive_mission_state` 相同、不依赖 GM 的规则：只给 TLE 卫星周期，根数与 SPK 卫星按轨道来源类型排除（不再依赖错误被吞掉）。
- ui-egui：`universe_scene_options(engine: &Engine, selected, mission)` 与 `universe_scene_options_with_tracks` 接收已校验快照；新的 `orbit_scene_inputs` 是唯一出处，有快照用快照的周期与 GM 来源，没有则用上述 TLE 规则且 GM 来源为空。画布两处、PNG 导出与 `stkcraft --screenshot` 都改用它，删除了各自的覆盖代码；`export_options` 不再接收快照。图像、标注与拒绝行为不变。
- 新增 DEBUG 跟踪 `engine::interactive_orbit_periods`（卫星数与时标；TLE 周期、被排除的根数/SPK 与无效周期数量）与 `ui::universe_scene_options`（GM 来源类别 verified/none、是否有场景、内核代次、场景 TAI 历元；天体、内核不可用、周期与 GM 来源数量或错误类别）。只记录数量，不记录对象名或路径。

### Migration

- 仅内部 Rust API：`Engine::mission_orbit_periods` 改为 `interactive_orbit_periods`，`Engine::mission_orbit_gm_bindings` 删除，`universe_scene_options`/`universe_scene_options_with_tracks` 改为接收 `&Engine` 与 `Option<&MissionSnapshot>`。命令、控制协议与项目文件不变。

### Validation

- 新增 2 项 engine 测试：TLE 周期与独立的 1440/平均运动一致（1e-9 分钟），根数、SPK 与未绑定 GM 的根数卫星均无交互周期；已校验快照中根数周期等于用 PCK GM 独立计算的 2π·sqrt(a³/GM)/60（1e-9），TLE 周期两边相同，只有绑定的根数卫星有 GM 来源；跟踪只记录数量。
- 新增 2 项 ui-egui 测试：无快照时周期等于 TLE 规则、GM 来源为空，有快照时与快照完全相同，无场景时为默认值，跟踪记录 none/verified 且不含名称或路径；校验前画面有 TLE 轨迹而无根数轨迹，发布校验结果后两者都有。原有导出测试（导出状态与快照相差小于 1e-9）改用新签名后通过。
- 变异检查（7 项，最终均使测试失败；恢复后通过，源码无残留）：无快照时改用同步校验快照的周期；无快照时丢弃 TLE 周期；交互规则包含根数卫星；有快照时忽略其 GM 来源；跟踪的 GM 来源标签对调；画布改用自己的空表；导出不传入快照。首轮中“导出不传入快照”未被发现（导出测试只检查写出了文件），已在已校验导出测试中加入对导出场景选项跟踪（verified、1 个 GM 来源、3 个周期）的断言，重跑后被发现。
- engine（171 项，5 项忽略）、ui-egui（107 项，1 项忽略）、automation、CLI 与应用测试通过；完整本地 `cargo xtask ci` 通过（Windows），含 fmt、clippy `-D warnings`、WASM 检查、知识包、54 份双语文档、22 个包的分层检查与资产检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- 审计确认、留待后续的 P1b 项：截图回复补充解析天体列表；2D 地图标注解析太阳（需要保留来源的宿主位置接口）；自动化截图失效检查的测试；`object.state` 对 SPK 卫星与其他入口不一致（统一策略需要用户决定）；界面访问/报告面板与画布使用不同的 GM 快照，`Engine::verified_gm` 是第三份 GM 视图；未校验 SPK 的策略不统一；缺少 EOP 时静默使用零 EOP；各截图/导出入口各自组装场景输入。
- 内核父天体下的解析天体仍被隐藏（需要用户决定策略）；`body.set` 仍只接受 32 个天体中的 3 个。

## [0.1.81] - 2026-12-14

### Changes

- 计划阶段 P1a（属主、焦点与原点分离且显式）：`object.create.satellite`、`object.create.facility` 与 `object.create.target` 此前在未给 `body`/`parentBody` 时静默把对象放到地球上（`object_body_param` 的 `unwrap_or(BodyId::Earth)`），且无跟踪。现在必须显式给出属主，缺少时报 "body: explicit dynamical owner required (for example \"earth\")"，场景、对象数与撤销历史均不变；与项目文件必须含 `body`、界面创建总是传入 `body` 的现有规则一致。未知、不支持与冲突属主的报错文本不变。
- 根数/SPK 卫星原有的单独属主检查合并进通用拒绝；TLE 卫星仍要求地球属主（"TLE requires Earth host"）。`satellite.set` 只在给出 `body` 时解析属主，不受影响。
- MCP 工具 `object.create.satellite` 与 `object.create.facility` 的输入 schema 新增 `body`（字符串），并列入 `required`。
- 新增 DEBUG 跟踪 `engine::object_body_param`：只记录 `body`/`parentBody` 是否出现、属主 NAIF 编号或拒绝类别（missing/not_string/unknown/unsupported/conflict），不记录输入文本。

### Migration

- 省略 `body` 的脚本、控制通道客户端与 MCP 调用需加上 `"body":"earth"`（或 `parentBody`）；结果与此前默认完全相同。已保存的项目文件不受影响。

### Validation

- 新增 engine 测试 `owner_required_tests`（4 项）：三个创建命令缺少属主时报错且项目字节、对象数与撤销长度不变；单独 `body` 或 `parentBody` 均得到 NAIF 399；冲突属主报错；火星设施得到火星属主；TLE+火星仍被拒；无属主的 SPK 卫星得到通用拒绝；跟踪记录成功的 399 与 missing/unknown/conflict/not_string 拒绝类别，且不含输入文本。新增 CLI 测试：MCP `tools/list` 中两个工具都要求 `body`，缺少 `body` 的 `tools/call` 返回 -32603 且不创建对象。
- 测试夹具：62 处创建调用改为显式 `"body": "earth"`（60 处脚本、2 处手改），原有错误路径测试仍因原来的原因失败。
- 变异检查（6 项，均使测试失败；恢复后通过，源码无残留）：恢复地球默认；忽略 `parentBody`；设施创建硬编码地球；跟踪记录原始 `body` 文本；缺少属主被记为 unknown；MCP 设施 schema 的 `required` 去掉 `body`。
- engine（169 项，5 项忽略）、CLI（44 项）、automation、render、ui-egui（105 项，1 项忽略）等测试通过；完整本地 `cargo xtask ci` 通过（Windows），含 fmt、clippy `-D warnings`、WASM 检查、知识包、54 份双语文档、22 个包的分层检查与资产检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- 知识包未为任何引擎命令设置 `requiredParams`，因此 `body` 的必填只体现在命令行为、MCP schema 与文档中。
- `body.set` 仍只接受 32 个天体中的 3 个（扩展需要项目文件 schema 策略）。文档中通用的 `object.create`（`type`/`props`）示例形态不是引擎命令 id，未改动。
- P1b 尾项：`universe_scene_options` 仍提供空 GM 默认值；2D 地图上的解析太阳未单独标注；自动化截图回复不返回解析天体列表。

## [0.1.80] - 2026-12-14

### Changes

- 计划阶段 P1a（身份唯一、不保留平行字符串表；缺口 G06）：`render::CentralBody` 此前有三张手写字符串表（`as_str`、`engine_code`/`body_id`、`from_id`，约 140 行），重复 `BodyId::name()`、`body_slug` 与天体目录 id，只由一个测试保证一致。现在显示名称取自 `BodyId::name()`，小写 id 由未跟踪的 `catalog_id_for_naif` 按 NAIF 编号从目录取得，`from_id` 经 `BodyCatalog::get` 精确解析后映射到类型化天体；三张表已删除，手写的只剩与 `BodyId` 的类型映射。
- 行为不变：32 个名称与 id 逐字节相同，界面顺序与默认值不变；`from_id` 仍区分大小写、不去空白，目录中非类型化天体（如 Phoebe）仍返回空。每帧调用的取值函数不经带跟踪的目录查询，避免占满跟踪记录上限。
- 新增 DEBUG 跟踪 `render::CentralBody::from_id`（`--body` 参数与命令面板 `view.focus.<id>` 的解析边界）：只记录解析出的 NAIF 编号或空，不记录输入文本。

### Validation

- 扩充 render 一致性测试：32 个变体的名称与 id 和测试内的逐字节黄金表一致，并分别等于 `BodyId::name()`、`body_slug` 与目录 id，`from_id` 往返；目录中恰有 32 行被接受；`phoebe`、`amalthea`、`Earth`、`EARTH`、首尾空白与空串被拒绝。新增 1 项 render 跟踪测试：接受与拒绝各有记录，且不含输入文本。原有 ui-egui 测试无需修改。
- 变异检查（6 项，均使测试失败；恢复后通过，源码无残留）：名称改为小写 id；id 改为首字母大写名称；`from_id` 不区分大小写；`from_id` 接受目录中非类型化天体；目录查找总返回第一行；跟踪记录输入文本。
- render（79 项，5 项忽略）、ui-egui（105 项，1 项忽略）、engine、automation 测试通过；`cargo clippy --workspace --all-targets -D warnings` 无告警。
- 完整本地 `cargo xtask ci` 通过（Windows），含 WASM、知识包、54 份双语文档与 22 个包的分层检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- P1a 仍待用户决定：未给 body 时属主默认地球（改为必填会改变公开命令约定）；`body.set` 只接受 32 个天体中的 3 个（扩展需要项目文件 schema 策略）。
- 字符串版 `render::CentralBody::body_id()` 与类型化的 `body_id()` 同名，留待后续改名。
- P1b 尾项：`universe_scene_options` 仍提供空 GM 默认值（两个生产调用者均以快照覆盖）；2D 地图上的解析太阳未单独标注；自动化截图回复不返回解析天体列表。

## [0.1.79] - 2026-12-14

### Changes

- 计划阶段 P1b（同一对象/TAI/frame/origin 跨入口输入相同）：任务状态服务此前对轨道根数卫星只接受 ICRF，其他坐标系一律报“element states require finite time and ICRF frame”。即使 GM 已校验，`object.state` 的 `ecef`/`itrf`/`teme` 等坐标系也失败，而 `bodyfixed` 经另一入口能给出同一 ITRF 位置；访问计算以 ECEF 求状态，因此无法使用根数卫星。
- 现在地球属主的根数卫星在所有地心坐标系中给出状态：先由原有组合（已校验 GM、开普勒状态加宿主状态，提取为 `element_icrf_state_with_gm`）求 ICRF 状态，位置经 `frames::transform` 旋转，速度为目标坐标系中 1 s TAI 中心差分，与 `Scenario::object_state_in_origin` 对 TLE 与地面对象的约定相同。ICRF 与 `bodyfixed` 结果不变。
- 非地球属主的根数卫星仍只提供 ICRF（与场景规则相同的“non-Earth objects support only the ICRF frame”）；TDB 根数、未校验 GM、非有限时刻与需要观测站的 `ned`/`enu` 仍被拒绝。
- 新增 DEBUG 跟踪 `engine::element_frame_state`（坐标系、分钟数、时标、属主 NAIF 编号；位置与速度，或错误类别），不记录对象名。

### Validation

- 新增 4 项 engine 测试：七个地心坐标系中位置等于 ICRF 任务状态经同一变换的结果、速度等于变换后位置的中心差分（1e-9），半径不变；`object.state` 的 `ecef` 与 `bodyfixed` 在位置与速度上一致，`object.subpoint` 等于 ECEF 位置的大地坐标；设施到根数卫星的一天访问计算得到窗口，每个窗口中点与窗口间隙中点的仰角由独立的大地法向量计算并分别满足/不满足 10° 约束；火星根数卫星在 ECEF 下给出明确错误，`ned`、NaN 与未校验 GM 被拒绝，跟踪含成功与失败记录且不含对象名与路径。
- 变异检查（5 项，均使新测试失败；恢复后通过，源码无残留）：位置不旋转；速度改为旋转后的惯性速度而非中心差分；去掉地球属主检查；恢复只接受 ICRF；跟踪错误的坐标系。
- engine、access、render、automation、ui-egui 测试通过，原有测试无需修改；`cargo clippy --workspace --all-targets -D warnings` 无告警。
- 完整本地 `cargo xtask ci` 通过（Windows），含 WASM、知识包、54 份双语文档与 22 个包的分层检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- 2D 地图的根数卫星地面轨迹同样经 ECEF 任务状态求得，但没有单独的界面测试。
- `universe_scene_options` 仍提供空 GM 的轨道周期与 GM 来源默认值（两个生产调用者均以任务状态快照覆盖）；2D 地图上的解析太阳未单独标注；自动化截图回复不返回解析天体列表；内核父天体下的解析天体仍被隐藏。
- 非地球属主的根数卫星只有 ICRF 与 `bodyfixed` 状态。
- P1a 遗留：未给 body 时属主默认地球；`body.set` 只接受界面 32 个天体中的 3 个；`render::CentralBody` 仍有各自的字符串表。

## [0.1.78] - 2026-12-14

### Changes

- 计划阶段 P1b（单一状态服务、显式来源、无静默回退）：渲染中场景天体此前在没有内核位置时静默改用解析星历。加载 SPK 后，未被覆盖的太阳与行星以解析位置和内核天体画在一起，没有任何标注；已加载 SPK 描述但在当前历元没有链的天体（例如超出覆盖范围的火星）也被画成解析位置，而引擎宿主解析对同一天体报错。
- 引擎：`scene_states` 采用与宿主解析相同的覆盖规则（共享 `kernel_described_coverage`），把内核描述但没有到地球链的天体列入新字段 `SceneStates::kernel_unavailable`；`scene` 诊断记录该列表并纳入去重签名。
- 渲染：这些天体及其向上到地球为止的后代不再以解析星历绘制，改为隐藏并给出新的结构化提示 `SceneNotice::KernelStateUnavailable`（含被隐藏天体与决定性的内核天体）。没有 SPK 描述的天体按用户决定保留解析位置，由 `WorldSnapshot::analytic_body_ids` 列出，在界面 3D/2D 视图中标注“解析星历（精度未验证）”，Orbit2d 导出图上加注，3D 导出附在状态行中，不阻止导出。地球是精确的地心原点，不被标注。没有内核时的全解析场景与原先完全相同。
- 原有规则不变：内核父天体下的解析子天体仍以 `IncompatibleAnalyticBody` 隐藏并阻止导出。
- 自动化截图与界面导出拒绝新提示；`record_screenshot_refusal` 与 `record_visualization` 记录原因代码。侧栏天体树对这类天体显示“kernel state unavailable”。新增 4 条界面文本，8 种语言目录均已补齐。
- 新增 DEBUG 跟踪 `render::scene_bodies`（场景 TAI 历元；内核、解析、地球原点、被隐藏与省略的数量及目录 id）；`ui::export_png_to` 增加 `analytic_bodies`。只记录目录 id，不记录对象名。

### Validation

- 新增 3 项 render 测试：内核地球与月球旁的太阳、火星与木星保留解析位置并被列出，地球与月球不列出，全解析场景列表为空；火星标为内核不可用时火星与火卫一被隐藏并指向火星，提示在世界、2D 与 3D 中都存在，太阳不可用时行星被隐藏而地球与月球保留；跟踪的各类数量。
- 新增 1 项 engine 测试：覆盖窗口外的火星 SPK 使 `kernel_unavailable` 只含火星，宿主解析同样报错；窗口内火星恢复为内核状态；未被描述的天体不列入。
- 新增 1 项 automation 测试（截图拒绝新提示、接受带标注的解析场景）与 1 项 ui-egui 测试（状态行顺序、上限与中文标注）；SPICE 刷新测试同时核对 `kernel_unavailable`；翻译目录测试加入新键。
- 变异检查（9 项，最终均使测试失败；恢复后通过，源码无残留）：渲染忽略内核不可用列表；祖先追溯只看自身；追溯越过地球；引擎去掉覆盖检查；解析列表恒为空；解析列表包含地球；截图接受新提示；跟踪内核数量错误；界面丢弃解析标注。首轮中“追溯越过地球”与“解析列表包含地球”未被发现（测试中地球是内核天体），已补充解析地球的测试后重跑，均被发现。
- engine（161 项，5 项忽略）、render（78 项，5 项忽略）、automation、ui-egui（105 项，1 项忽略）测试通过；`cargo clippy --workspace --all-targets -D warnings` 无告警。
- 完整本地 `cargo xtask ci` 通过（Windows），含 WASM、知识包、54 份双语文档与 22 个包的分层检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- 2D 地图不使用场景天体列表：太阳方向来自宿主解析，已对内核描述但无覆盖的宿主报错，解析太阳在地图上未单独标注。
- 自动化截图的回复不返回解析天体列表；3D 栅格图本身不绘制文字。
- 内核父天体下的解析天体仍被隐藏；`universe_scene_options` 对其他调用者仍使用空 GM；根数卫星在 `ecef`/`itrf` 下仍被拒绝。
- P1a 遗留：未给 body 时属主默认地球；`body.set` 只接受界面 32 个天体中的 3 个；`render::CentralBody` 仍有各自的字符串表。

## [0.1.77] - 2026-12-14

### Changes

- 计划阶段 P1b（同一对象/TAI/frame/origin 在 CLI、控制通道、GUI/PNG、报告与访问中输入相同）：界面场景 PNG 导出（`StkApp::export_png_to`，位于报告面板文件中，此前的限制条目称为“界面报告 PNG 导出”）此前对任何含轨道根数卫星的场景一律拒绝，即使 GM 已在后台校验、轨道已显示在视图中；其状态由使用空 GM 的 `interactive_mission_state` 求出，轨道周期与 GM 来源取自空 GM 的 `universe_scene_options`。导出与视图因此读取不同的状态来源。
- 现在导出与交互视图共用 `GmValidationCache::mission`（无结果、过期或已校验三种情形）得到的任务状态快照；画布、地图与侧栏改为调用同一入口，行为不变。有当前快照时，导出用快照求对象状态并取快照的轨道周期与 GM 来源；每颗根数卫星及其上的传感器先由快照求解，任何一个失败都拒绝导出（沿用原有提示，不新增翻译），不会让对象从图中静默消失。没有快照或快照过期时仍拒绝且不写文件。SPK 卫星仍被拒绝。
- 报告预览、TXT/CSV 保存与图表导出经 `report.generate`/`report.chart` 命令，原本就使用任务状态快照，未改动。
- 新增 DEBUG 跟踪 `ui::export_png_to`（视图、像素尺寸、GM 来源类别 none/stale/verified、根数卫星数、场景 TAI 历元与内核代数；结果类别），不记录导出路径、对象名或错误文本。新增 `Engine::debug_trace_scope`，让在 `execute` 之外运行的界面操作在启用 `--debug-log` 时把跟踪写入会话日志，与命令执行时相同。
- 行为变化：只含 TLE 与地面对象的场景导出结果不变；绑定并校验地球 `geocentricTtScaled` GM 的根数卫星场景由拒绝变为可导出。

### Validation

- 新增 3 项 ui-egui 测试：已校验快照下导出世界中的根数卫星位置等于快照的 ICRF 任务状态并有轨迹，也等于交互视图中的位置，地图、Orbit2d 与 Globe 导出成功；无快照与快照过期（直接修改 GM 绑定）时三种视图都拒绝且不覆盖已有文件；快照已校验但另一颗火星根数卫星无 GM 时拒绝。跟踪类别逐项核对，且不含对象名与路径。原有导出拒绝测试无需修改。
- 变异检查（7 项，均使测试失败；恢复后通过，源码无残留）：导出解析器改回 `interactive_mission_state`；根数卫星无条件拒绝；去掉根数卫星闸门；保留空 GM 的轨道周期；忽略快照过期；跟踪错误的 GM 来源类别；去掉逐颗根数卫星的预先求解。
- ui-egui（104 项，1 项忽略）与 engine 测试通过；`cargo clippy --workspace --all-targets -D warnings` 无告警。
- 完整本地 `cargo xtask ci` 通过（Windows），含 WASM、知识包、54 份双语文档与 22 个包的分层检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- 仍留待后续 P1b 迭代：渲染中场景天体的静默解析回退；`universe_scene_options` 对其他调用者仍使用空 GM（导出已用快照覆盖轨道周期与 GM 来源）。
- 导出依赖后台 GM 校验结果；web 版没有后台校验，因此含根数卫星的场景在 web 上仍不能导出。`BarycentricTdbScaled` 根数卫星即使已校验也没有轨迹线。
- 根数卫星在 `ecef`/`itrf` 坐标系下仍被拒绝；SPK 卫星的导出仍被拒绝。
- P1a 遗留：未给 body 时属主默认地球；`body.set` 只接受界面 32 个天体中的 3 个；`render::CentralBody` 仍有各自的字符串表。

## [0.1.76] - 2026-12-14

### Changes

- 计划阶段 P1b（同一对象/TAI/frame/origin 跨入口输入相同；状态可追溯到来源）：根数卫星的轨道报告附加 `parent_state_source` 列时，命令此前自行用 `from + (to - from) * index / 10.0` 重建采样时刻（与 `orbit_report` 内部的 `samples = 10` 重复），并在任务状态快照之外直接调用 `element_host_state`，没有跟踪，也不检查行数。一处网格改变就会让来源列与状态行静默错位。
- 现在报告包提供唯一的采样网格 `ORBIT_REPORT_SAMPLES` / `orbit_sample_minutes`（校验有限且递增的区间，返回 11 个时刻），状态行与来源列都使用它；来源通过新的 `MissionSnapshot::orbit_host_source` 查询（与任务状态组合时用的同一宿主查询，只对根数卫星提供）；行数与网格不一致时命令报错。
- 报告输出不变：对当前可达的情形（地球 `geocentricTtScaled` 根数），每行仍为 `identity (Earth geocentric origin)`。
- 新增 DEBUG 跟踪 `report::orbit_sample_minutes`（起止分钟、采样数、时标；时刻列表或错误）与 `engine::orbit_host_source`（分钟数、时标、属主 NAIF 编号；来源类别 identity/analytic/kernel 或错误类别）。完整来源字符串可能含内核文件路径，因此只记录类别；不记录对象名。

### Validation

- 新增 2 项 report 测试：网格含两端、等间隔、11 个时刻且有跟踪，拒绝空区间、NaN 与溢出区间；`orbit_report` 的 `minutes` 列等于网格格式化结果。
- 新增 2 项 engine 测试：绑定已校验 GM 的地球根数卫星，轨道报告每行都有来源列，`engine::orbit_host_source` 跟踪的分钟数逐行等于报告 `minutes` 列，各行位置等于该时刻 `object.state`（ICRF，1e-3 km），跟踪不含对象名与路径；TLE 卫星、未知对象与 NaN 时刻被拒绝并有错误类别。
- 变异检查（5 项，均使新测试失败；恢复后通过，源码无残留）：命令自建分母不同的网格；`orbit_report` 改用私有网格；去掉行数检查并缩短网格；每行都在起始时刻查询来源；跟踪错误的来源类别。
- report（10 项）、engine（160 项，5 项忽略）、automation、CLI、ui-egui 测试通过，原有报告测试无需修改；`cargo clippy --workspace --all-targets -D warnings` 无告警。
- 完整本地 `cargo xtask ci` 通过（Windows），含 WASM、知识包、54 份双语文档与 22 个包的分层检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- 仍绕过任务状态服务、留待后续 P1b 迭代的路径：界面报告 PNG 导出使用空 GM 的 `interactive_mission_state`；渲染中场景天体的静默解析回退；`universe_scene_options` 使用空 GM。
- 根数卫星在 `ecef`/`itrf` 坐标系下仍被拒绝；来源列只对根数卫星提供。
- P1a 遗留：未给 body 时属主默认地球；`body.set` 只接受界面 32 个天体中的 3 个；`render::CentralBody` 仍有各自的字符串表。

## [0.1.75] - 2026-12-14

### Changes

- 计划阶段 P1b（同一对象/TAI/frame/origin 跨入口输入相同）：`object.subpoint` 此前直接调用 `Scenario::object_subpoint`，卫星的地固位置由场景原始数据计算，不经任务状态服务、不看已校验 GM，也没有跟踪；设施和目标对任何天体都只返回经纬高，不说明是哪个天体。现在卫星改由 0.1.74 的 body-fixed 任务状态（同一 GM 快照与拒绝规则）换算为 WGS84 大地坐标，只对地球属主的卫星提供；设施和目标仍返回存储的经纬高。
- 结果新增 `body`（属主天体）与 `datum`（地球为 WGS84，其他天体为参考椭球）。原有字段不变。
- 行为变化：地球 TLE 卫星的星下点在 1e-9 度/1e-9 km 内不变；设施和目标数值不变；绑定已校验 `geocentricTtScaled` GM 的地球根数卫星由报错变为可用；非地球属主的卫星改为明确的"只对地球属主卫星提供"错误；传感器与 SPK 卫星仍被拒绝。
- 新增 DEBUG 跟踪 `engine::cmd_object_subpoint`（对象种类、分钟数、时标；属主、基准与经纬高，或错误类别），不记录对象名。
- 访问计算继续从设施和目标的存储值读取经纬度：这些值本身就是站点定义而非派生状态，因此保留并在此记录。

### Validation

- 新增 4 项 engine 测试：设置非默认 EOP 后，地球 TLE 卫星在两个时刻的星下点等于 body-fixed `object.state` 位置的大地坐标，也等于原 scenario 路线（1e-9）；绑定已校验 GM 的地球根数卫星星下点等于其 body-fixed 状态的大地坐标，高度在 7000 km 轨道的合理范围内，原路线对此报错；地球设施与火星目标返回精确的存储值并标明天体与基准；火星根数卫星、SPK 卫星、传感器与未知对象被拒绝，跟踪有成功与失败记录且不含对象名。
- 变异检查（5 项，均使新测试失败；恢复后通过，源码无残留）：卫星改回 scenario 路线；用 ICRF 状态代替 body-fixed；去掉地球属主检查；基准标签错误；丢弃快照 GM。
- engine（158 项，5 项忽略）、scenario、access、automation、CLI、ui-egui 测试通过，原有 `object.subpoint` 测试无需修改；`cargo clippy --workspace --all-targets -D warnings` 无告警。
- 完整本地 `cargo xtask ci` 通过（Windows），含 WASM、知识包、54 份双语文档与 22 个包的分层检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- 仍绕过任务状态服务、留待后续 P1b 迭代的路径：轨道报告逐行重新求宿主状态；界面报告 PNG 导出使用空 GM 的 `interactive_mission_state`；渲染中场景天体的静默解析回退；`universe_scene_options` 使用空 GM。
- 根数卫星在 `ecef`/`itrf` 坐标系下仍被拒绝；非地球属主卫星没有星下点；传感器不提供星下点。
- P1a 遗留：未给 body 时属主默认地球；`body.set` 只接受界面 32 个天体中的 3 个；`render::CentralBody` 仍有各自的字符串表。

## [0.1.74] - 2026-12-13

### Changes

- 计划阶段 P1b（同一对象/TAI/frame/origin 跨入口输入相同）：`object.state` 的 body-fixed 分支此前直接调用 `Scenario::object_state_body_fixed`，绕过任务状态服务：它用解析星历的宿主位置先加后减，不看内核宿主、已校验 GM 绑定或 0.1.70 的无回退规则，也没有跟踪。现在改由新的 `MissionSnapshot::mission_state_body_fixed` / `Engine::mission_state_body_fixed` 求得，与 ICRF 分支共用同一快照。
- 地面对象（设施、目标及设施上的传感器）由新增的 `Scenario::surface_body_fixed` 从存储的经纬高一次换算：地球用 WGS84 大地坐标公式，其他天体用参考椭球；速度为零。结果与宿主惯性状态的来源无关，因此内核描述的火星宿主下 ICRF 结果仍被拒绝、body-fixed 结果可用且数值不变。没有自转模型的天体（如 Titan）仍明确拒绝。
- 卫星及其上的传感器：取 ICRF 任务状态（同一 GM 快照与拒绝规则），减去构成它的宿主状态（根数卫星用 `element_host_state`，其余用 `resolved_host_state`），再旋转一次：地球用场景 EOP 转到 ITRF，其他天体用 IAU 自转模型；速度仍为 1 s TAI 中心差分。SPK 卫星仍被拒绝。
- 行为变化：地球 TLE 卫星结果在 1e-9 km 内不变；地面对象位置在约 1e-9 km 内不变，速度由往返舍入噪声变为精确零；绑定已校验 `geocentricTtScaled` GM 的地球根数卫星，body-fixed 由此前一律拒绝变为可用，并报告 `gmSource`。地面对象结果新增 `positionModel`，卫星结果新增 `parentSource`/`parentAccuracy` 或 `gmSource`/`orbitModel`，与 ICRF 分支一致。
- 新增 DEBUG 跟踪 `engine::mission_state_body_fixed`（对象种类、分钟数、时标；属主 NAIF id、body-fixed 位置与速度，或错误类别）与 `Scenario::surface_body_fixed`（属主、位置，或错误类别），均不记录对象名；错误只记类别。`object.state` 的来源字段提取为共用函数。

### Validation

- 新增 6 项 engine 测试：设置非默认 EOP 后，地球 TLE 卫星 body-fixed 与 ICRF `object.state` 独立旋转到 ITRF 的结果、与 `itrf` 结果及原 scenario 路线一致（1e-9 km）；地球设施等于手写 WGS84 公式，火星设施等于手写参考椭球公式，传感器等于其设施，速度为零；加载火星 SPK 后 ICRF 被拒绝而 body-fixed 不变；Titan 设施被拒绝；绑定已校验 GM 的地球根数卫星 body-fixed 等于其 ICRF 结果旋转到 ITRF，原路线对此报错；火星根数卫星在 ICRF 与 body-fixed 下以相同原因被拒绝，SPK 卫星被拒绝，跟踪有成功与失败记录且不含对象名。
- 变异检查（8 项，均使新测试失败；恢复后通过，源码无残留）：命令改回 scenario 路线；地球旋转忽略场景 EOP；不做旋转；速度比例错误；用球面替代参考椭球；地面速度非零；去掉自转模型检查；丢弃快照 GM。
- 现阶段只有地球属主的卫星能给出状态，因此"不减宿主"与"改用解析宿主"两种变异在测试中不可观测，未计入。
- engine（154 项，5 项忽略）、scenario（61 项）、automation、CLI、ui-egui（101 项，1 项忽略）测试通过，`cargo clippy --workspace --all-targets -D warnings` 无告警。
- 完整本地 `cargo xtask ci` 通过（Windows），含 WASM、知识包、54 份双语文档与 22 个包的分层检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- 其他仍绕过任务状态服务的路径留待后续 P1b 迭代：`object.subpoint`；访问计算中设施/目标的经纬度；轨道报告逐行重新求宿主状态；界面报告 PNG 导出使用空 GM 的 `interactive_mission_state`；渲染中场景天体的静默解析回退；`universe_scene_options` 使用空 GM。
- 根数卫星在 `ecef`/`itrf` 坐标系下仍被拒绝，与 body-fixed 不一致，留待单独迭代统一。SPK 卫星的 body-fixed 状态等待坐标尺度感知的来源标识。IAU 自转精度未经实测（`unverified`）。
- P1a 遗留：未给 body 时属主默认地球；`body.set` 只接受界面 32 个天体中的 3 个；`render::CentralBody` 仍有各自的字符串表。

## [0.1.73] - 2026-12-13

### Changes

- 修正坐标系旋转方向（数值行为变化）：IERS/ERFA 公式中的 R1、R2、R3 是被动（坐标系）旋转，而 `Mat3::rot_*` 是主动（向量）旋转。`frames` 此前把帧偏差、岁差、章动和极移四个矩阵按公式原样写成主动旋转，因此全部按反方向施加。新增 `frame_rot_x/y/z`（对角度取负），四个矩阵都改由它书写；地球自转角原本就是对的，结果不变。
- 影响与迁移：ICRF 与 J2000、MOD、TOD、ECEF/ITRF 之间的所有转换数值都会改变，2026 年附近约 0.67°，在 LEO 高度上为几十到上百公里。轨道根数卫星的地固状态与星下点、设施的惯性系状态、以及依赖这些转换的访问和报告结果都会随之改变。TLE 卫星在 TEME→ITRF 路径上岁差和章动前后抵消，地固结果基本不变，但其 ICRF 状态会改变。SPK 状态因 J2000→ICRF 帧偏差改变约 2e-7 相对量。项目文件格式与已保存的数据不变。
- 计划阶段 P1b（天然卫星属主链有独立数值测试）：新增 `crates/engine/src/unit_tests/owner_chain_tests.rs`，用合成 SPK 边搭出 Moon（经地月质心）和 Titan（经土星质心和太阳系质心）属主链。在 `resolved_host_state`、`mission_host_position`、场景天体位置，以及属主为 Moon 和 Titan 的 SPK 航天器的 `object.state`（地心全局、相对属主、SSB 原点）上，与测试中手工求和、并用按 IERS 2010 公布角度手写的一阶帧偏差矩阵旋转的期望值比较。链缺边时报错且不回退到解析星历，补边后恢复正确。验证 Moon 属主的开普勒根数在绑定已校验 GM 后仍被拒绝，内核宿主上的月面设施仍被拒绝。
- 正是这组独立数值测试发现了上述旋转方向错误：此前所有非地球宿主测试都与引擎自身的 `kernel.state` 比较，`frames` 测试只检查往返一致与正交性。

### Validation

- `frames` 新增 5 项对照公布值或闭式结果的测试：帧偏差与 IERS 公布的 rb 矩阵逐元素相差小于 1e-14；帧偏差加岁差与 ERFA pmat06 测试矩阵（TT = MJD 50123.9999）相差小于 5e-8；J2000 春分点 26 年内赤经和赤纬按公布年变化率（约 46.12″/年、20.04″/年）前移，误差小于 2″；章动使平春分点在 TOD 中位于 (cos Δψ, sin Δψ cos ε, sin Δψ sin ε)，误差小于 1e-14；极移使 CIP 在 ITRS 中位于 (xp, −yp, 1)，误差小于 1e-12。修正前用一次性探针测得 ICRF→J2000 与 ICRF→MOD（2026 年）的符号均相反。
- 新增 6 项 engine 属主链测试：位置相对误差 1e-12，漏掉帧偏差会产生约 1e-7 相对误差；速度相对误差 1e-7（含 TDB→TAI 换算）。
- 变异检查（9 项，均使新测试失败；恢复后通过，源码无残留）：帧偏差、岁差、章动、极移各自退回旧的主动写法；SPK 评估跳过 J2000→ICRF 旋转；反向 SPK 边不取负；宿主状态改为相对 SSB；断链改为回退解析星历；相对状态取自属主的父体。
- 全工作区测试 805 项通过、22 项忽略（需外部内核或特定 GPU），其中 frames 26 项、engine 148 项；`cargo clippy --workspace --all-targets -D warnings` 无告警。
- 完整本地 `cargo xtask ci` 通过（Windows），含 WASM、知识包、54 份双语文档与 22 个包的分层检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- `stkcraft-mathlib` 中的 `precession_iau2006` 有同样的方向问题，且 ζ_A 与 z_A 的常数项（±2.650545″）互换；`teme_to_icrf` 还乘了一个不属于 TEME→ICRF 的 GMST 旋转。这些函数只被公式注册表和自身测试引用，产品代码不调用，本次不改，留待单独迭代修正。
- 章动只用了少数主项的截断级数，极移忽略 s′，精度未经实测（`unverified`）。帧偏差与岁差只对照了公布的测试矩阵，不构成任务精度声明。
- 属主链测试使用合成内核。卫星属主的开普勒根数要等坐标尺度感知状态实现后才可用；内核宿主上的地面对象仍被拒绝；Titan 和 Phobos 没有 IAU 自转模型。

## [0.1.72] - 2026-12-13

### Changes

- 计划阶段 P1b（缓存键包含内核版本与 EOP）：`SceneRevision` 新增两项内容标识。内核集标识是带域标签、按优先级对每个内核的种类、来源（用户提供/托管目录）与内容 SHA-256 逐项加长度前缀后做的 SHA-256，不含路径。EOP 标识是对 UT1−UTC、xp、yp 的规范化位模式（-0.0 视同 0.0，所有 NaN 视为同一值）加 source 与 version 做的 SHA-256，场景无 EOP 时为空。公开访问器 `kernel_set_sha256()` 与 `eop_sha256()` 返回小写十六进制。
- 两项标识在每次调用时现算、不缓存，直接修改场景或内核集也不会过期。此前修订只含已加载内核的数量，数量相同、内容不同的内核集无法区分；撤销回相同 EOP 也无法识别为同一数据。界面轨迹缓存与自动化截图比较整个结构，因此只会更严格，代码不变。
- 每个已加载内核新增内容 SHA-256：SPK 用已校验的哈希，其他内核（含此前没有任何内容标识的二进制 PCK/CK）用已读入内存的字节计算。`text_sha256` 含义不变，二进制内核仍不接受预期 SHA。
- 新增 DEBUG 记录 `scene.revision`（`Engine::scene_revision`）：结果或 no_scenario、修订计数、内核数、内核集摘要、是否有 EOP 及其摘要；只在标识变化时写一次（界面每帧调用），不记录路径、对象名、EOP 数值或来源文本。两个纯辅助函数在此边界被覆盖。
- 手动 SPK 加载的过期检查仍按内核数量，并注明原因：内核只增不减。

### Validation

- 新增 engine 测试：数量相同而内容不同、来源不同、优先级顺序不同时内核集标识不同，相同内容在另一引擎中相同；合成二进制 PCK 得到字节级内容哈希，预期 SHA 仍被拒绝，两个不同 PCK 的标识不同；EOP 的 -0.0/0.0 与各种 NaN 一致，source、version、数值改变会改变标识，长度前缀防止 "ab"+"c" 与 "a"+"bc" 拼接碰撞；`eop.set` 后 `edit.undo` 精确恢复原 EOP 标识而整体修订仍不同，重设相同值得到相同标识，直接修改场景也立即反映。诊断测试：重复调用只记一条，变化再记一条，无场景时记 no_scenario，不出现路径和 EOP 来源哨兵文本；未开启 DEBUG 时不记录。
- 变异检查：排序内核列表、去掉 source/version、只哈希数量不哈希内容、二进制内容哈希留空、去掉长度前缀、去掉 -0.0 规范化、关闭去重，共 7 项，新测试均失败；恢复后通过，源码无残留。
- engine（142 项，5 项忽略）、automation、ui-egui（101 项，1 项忽略）、CLI 测试通过，`cargo clippy --workspace --all-targets -D warnings` 无告警。
- 完整本地 `cargo xtask ci` 通过（Windows），含 WASM、知识包、54 份双语文档与 22 个包的分层检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- `.stkcraft` 文件不保存 EOP 的 source 与 version（`EopFile` 只存三个数值），重新打开后 EOP 标识可能不同。EOP 仍是单个值，不是 IERS 表。闰秒表编译在程序中，不计入标识。手动加载的过期检查仍按数量。天然卫星属主链的独立数值测试仍留待后续迭代。

## [0.1.71] - 2026-12-13

### Changes

- 计划阶段 P1b（求解前拒绝缺失的依赖）：访问求解器 `compute_access_with_resolver` 在任何中间采样与边界细化之前，新增 `preflight`：用与采样相同的 `evaluate` 路径，在时间窗起点和终点各求一次两个端点的状态。若某个边界处状态无法解析（例如缺少已验证 GM、宿主数据源不可用、SPK 覆盖不足），立即返回新的 `AccessError::Dependency`，写明是起点还是终点、对应分钟数，并附原始原因。此前这类问题要等采样走到出问题的时刻才报错，终点处的缺失要先算完整个区间。`access.compute` 与 `report.generate`（`kind: access`）都经过同一求解器。
- 只有状态解析失败（`AccessError::Scenario`）才包装为 `Dependency`；非地球宿主、缺少跟踪目标、父对象无位置等配置错误保持原有错误类型。错误信息包含原始原因文本，原有按原因子串判断的测试无需修改。
- 新增 DEBUG 跟踪：`access::preflight`（边界、相对场景历元的分钟数、时标、ECEF、约束数，结果或错误类别）与 `access::compute_access_with_resolver`（起止分钟、步长、容差、约束数，窗口数或错误类别）；都不记录对象名，错误只记类别。access 新增依赖 `stkcraft-trace`（L0）。

### Validation

- 新增 access 测试：解析器在 ISS 超过第 9 分钟后失败，请求区间 [-10, 10] 分钟、步长 1 s（约 1200 个采样），错误为终点处的 `Dependency`（10 分钟），信息含原始原因，解析器调用不超过 4 次；正常解析器仍得到 1 个窗口；两条跟踪均有成功与失败记录，且不含对象名。原有 `TrackingTargetMissing` 测试因此确定只包装解析失败。
- 变异检查：去掉预检调用、不包装解析失败、终点边界改用起点时间，新测试均失败；恢复后通过，源码中无残留。
- access（16 项）、engine（135 项）、report、automation、CLI、ui-egui 测试通过，`cargo clippy --workspace --all-targets -D warnings` 无告警。
- 完整本地 `cargo xtask ci` 通过（Windows），含 WASM、知识包、54 份双语文档与 22 个包的分层检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- 预检只检查起点与终点，区间内部的覆盖缺口仍在采样时报错。轨道报告只有 11 个采样，未加预检。`SceneRevision` 缺少 EOP 与内核内容标识、天然卫星属主链的独立数值测试，仍留待后续迭代。

## [0.1.70] - 2026-12-13

### Changes

- 计划阶段 P1b（显式数据源、无静默回退）：引擎 `kernel_host_state` 在 SPK 查不到属主天体到地球的链路时，不再一律改用解析星历。只有已加载的 SPK 完全没有描述该天体时，才保留解析星历（仍标为 `analytic`、精度未验证）；若某个已加载 SPK 描述了该天体（作为段的目标，或作为某个自然天体段的中心），而请求的时刻超出覆盖范围或没有到地球的链路，则返回错误，写明天体、NAIF ID、ET，以及已加载段覆盖的最早与最晚 ET。**行为变化**：此前这类时刻会悄悄得到解析位置，现在 `mission_state`、`object.state`、`mission_host_position` 等返回错误。
- 新增 DEBUG 跟踪 `engine::kernel_host_state`：输入为 NAIF ID、TAI 历元与时标；输出为 `kernel`（附 ICRF 地心位置与速度）、`absent`，或错误。

### Validation

- 新增 engine 测试：只加载 Jupiter 内核时 Mars 仍为解析星历；再加载只覆盖 ET [et+1000 s, et+2000 s] 的 Mars 内核后，场景历元处 Mars 宿主状态报错（含 NAIF 499），1500 s 后从内核解析且与 `kernel.state` 在同一 ET 的结果一致（1e-9 km 内）；Mars 设施的 `mission_state` 与 `object.state` 失败，地球卫星不受影响；错误与内核两种结果都有跟踪记录。原有 engine 测试全部通过，无需修改。
- 变异检查：覆盖范围一律视为“无”、只按段中心判断（去掉按目标匹配）、跟踪去掉 `outcome`，新测试均失败；恢复后通过（第三项的自动恢复脚本因匹配不唯一中止，已用只匹配该行的编辑手工恢复，确认无残留并重新运行测试）。
- engine（135 项）、render、ui-egui、automation、CLI 测试通过，`cargo clippy --workspace --all-targets -D warnings` 无告警。
- 完整本地 `cargo xtask ci` 通过（Windows），含 WASM、知识包、54 份双语文档与 22 个包的分层检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- 错误只报告已加载段的最早开始与最晚结束 ET，不列出中间的覆盖缺口。访问与报告求解前的依赖预检、`SceneRevision` 缺少 EOP 与内核内容标识、天然卫星属主链的独立数值测试，仍留待后续迭代。自然天体轨迹批处理与场景天体状态原本就把缺失状态标为不可用，本次未改。

## [0.1.69] - 2026-12-13

### Changes

- 计划阶段 P1a（相机焦点不改变任务数据，项目计划第 67 行）：只新增测试，不改生产代码，无行为变化。核对代码后确认：界面的 `StkApp::central_body` 是视图状态，只从引擎读取（`sync_engine_display`），从不写回引擎；选天体时显示中心天体与相机焦点一起改变，属于两个视图设置之间的联动，不涉及任务数据。原有测试只检查引擎的显示中心天体与坐标系，没有覆盖属主、单位、已保存轨道等。
- 新增 ui-egui 测试 `camera_focus_and_body_selection_never_change_owners_units_or_saved_orbits`：场景含 Mars 设施、长度单位设为 `nmi`，依次对 32 个天体执行 `select_body`，对 mars、titan、sun、STATION、earth 执行 `set_focus`，执行 `view.solar_inner`、`view.solar_system`、`view.galaxy`、`view.focus.moon`、`view.focus.jupiter` 与相机重置，之后断言已保存项目字节、场景修订号、撤销历史、引擎时钟以及 ISS、MARS-BASE、STATION 的 ICRF `object.state` 均不变。

### Validation

- 变异检查：在 `select_body` 中加入 `frame.set`、在 `focus_universe` 中推进引擎时钟、在命令面板的 `view.focus.*` 中加入 `body.set`，新测试各自失败（前后两项报“已保存项目改变”，中间一项报“引擎时钟改变”）；恢复后通过，源码中无残留。
- ui-egui 101 项通过、1 项忽略，`cargo clippy --workspace --all-targets -D warnings` 无告警。
- 完整本地 `cargo xtask ci` 通过（Windows），含 WASM、知识包、54 份双语文档与 22 个包的分层检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- 测试只覆盖 `StkApp` 的方法与命令入口，没有模拟真实鼠标操作；DEBUG 跟踪未改动（没有新增或修改生产函数）。界面选天体时仍同时改变显示中心天体与相机焦点（视图层设计，未拆分）；`render::CentralBody` 的字符串表、引擎只接受 3 个显示中心天体而界面提供 32 个、创建对象时缺省属主为 Earth，仍留待后续迭代。

## [0.1.68] - 2026-12-13

### Changes

- 计划阶段 P1a（不支持的能力明确拒绝）：新增 `scenario::parse_owner_body` 与 `OwnerBodyError`，把“不认识的名称”和“目录里有、但不是 32 个类型化天体之一”分开。后者（如 Phoebe、Janus）此前与拼错的名字一样报“unknown body”，现在明确说明它不支持作动力学属主。
- 项目文件读取（`parse_object_body`）对后者返回新的 `ScenarioError::UnsupportedOwner`（只含目录 ID），不认识的名称仍返回 `Corrupt("unknown body ...")`。engine 的 `object_body_param`（`body` / `parentBody` 参数）对后者返回 `<参数名>: <目录 ID> is in the catalogue but is not supported as a dynamical owner`，不认识的名称仍是 `unknown solar-system body`。两处共用同一解析函数，也都忽略大小写和首尾空白。
- 新增 DEBUG 跟踪 `scenario::parse_owner_body`：只记录输入的字符数，不记录原文；结果为属主 NAIF ID，或错误类别（不支持时附目录 ID 与 NAIF ID）。

### Validation

- 新增 scenario 测试：`" Mars "`、`TITAN` 可解析；`" PHOEBE "`、`Janus` 为不支持；`xyz`、空串、`Saturn VI`、`milky-way` 为未知；跟踪记录不含原文；把项目文件中设施的属主改为 `phoebe` 时读取报 `UnsupportedOwner`，改为 `xyz` 时报 `Corrupt`。新增 engine 测试：`body` 与 `parentBody` 两种参数传入 `" PHOEBE "` 都报不支持，`xyz` 报未知，`Titan` 正常创建，失败的调用不新增设施，三种结果都有跟踪记录。
- 变异检查：目录命中时改回报未知、读取时把不支持映射成 `Corrupt`、engine 把不支持报成未知，新测试均失败；恢复后通过。
- scenario、engine（134 项）、automation、CLI 测试通过，`cargo clippy --workspace --all-targets -D warnings` 无告警。
- 完整本地 `cargo xtask ci` 通过（Windows），含 WASM、知识包、54 份双语文档与 22 个包的分层检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- 创建对象时既不给 `body` 也不给 `parentBody` 仍默认属主为 Earth，没有改为必填。`render::CentralBody` 的字符串表、界面选天体时同时改变显示中心天体与相机焦点、引擎只接受 3 个显示中心天体而界面提供 32 个，这些仍留待后续迭代。

## [0.1.67] - 2026-12-13

### Changes

- 计划阶段 P1a（身份统一）：显示中心天体的两种类型改为经 `BodyId` 做类型化转换，不再靠手写字符串匹配。`scenario::CentralBody` 新增 `ALL`、`body_id()` 与解析函数 `CentralBody::parse`（忽略大小写和首尾空白）；32 个变体的 `render::CentralBody` 新增完整映射 `typed_body()`、`from_body_id()` 与 `from_scenario()`。
- engine 的 `body_param` 与界面的 `parse_central_body` 改为调用 `CentralBody::parse`，删除两处各自维护的 earth/sun/moon 字符串表。**细微行为变化**：`body.set` 现在接受首尾带空白的名称（如 `" MOON "`），其他名称仍报 `body: expected earth, sun or moon`。
- 新增 DEBUG 跟踪：`scenario::CentralBody::parse`（只记录输入的字符数，不记录原文；输出中心天体与 NAIF ID）与 `engine::body_param`（参数是否存在、结果或错误）。`body_id`、`typed_body`、`from_body_id`、`from_scenario` 是 const 映射，不能做运行时记录，由调用方的跟踪覆盖。

### Validation

- 新增测试：3 个显示天体按名称与大写名称往返，`" Moon "` 可解析，`mars`、空串、`earth2`、`phoebe` 返回 `None`，映射到 NAIF 399/10/301，跟踪记录不含原文；32 个 `BodyId` 与 `render::CentralBody` 一一对应且与 `body_slug`、`from_id` 一致，3 个显示天体经 `from_scenario` 得到同一天体；engine `body.set` 接受 `" MOON "`，拒绝 `mars` 与缺少参数且不改动场景，三种情况都有跟踪记录；界面 `parse_central_body` 经类型化路径得到正确天体。
- 变异检查：`typed_body` 把 Io 映射成 Europa，render 测试失败；`from_scenario` 固定返回 Earth，界面测试失败；`parse` 改为大小写敏感的直接比较，scenario 测试失败；`body_param` 跟踪去掉 NAIF ID，engine 测试失败。恢复后均通过（第二项的自动恢复脚本因匹配不唯一中止，已手工恢复并重新运行测试与 clippy）。
- scenario、render、engine（133 项）、ui-egui（100 项）、automation、CLI 测试通过，`cargo clippy --workspace --all-targets -D warnings` 无告警。
- 完整本地 `cargo xtask ci` 通过（Windows），含 WASM、知识包、54 份双语文档与 22 个包的分层检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- `render::CentralBody::from_id`、`engine_code` 与 `as_str` 仍是各自的字符串表，只由测试保证与 `BodyId` 一致；界面选天体时仍同时改变显示中心天体与相机焦点；引擎只接受 Earth、Sun、Moon 作显示中心天体，界面却提供 32 个；目录中非类型化天体（如 Phoebe）作属主时仍报“unknown body”。这些留待后续迭代。

## [0.1.66] - 2026-12-13

### Changes

- 计划阶段 P1a（属主、焦点与原点分离）：`ObjectState` 删除 `body: CentralBody` 字段，任务状态只携带动力学属主 `parent_body`。场景的显示中心天体是视图设置，不再混入任务状态。
- `object.state` 的 `body` 字段在所有路径（ICRF 与其他坐标系、体固系、SPK）都等于对象的属主，与 `parentBody` 一致；新增 `centralBody` 字段报告场景的显示中心天体。**行为变化**：此前 ICRF 与 SPK 路径的 `body` 返回显示中心天体（例如 `body.set moon` 后返回 `moon`），体固系路径却返回属主，同一字段两种含义。依赖旧含义的控制通道、CLI 与 MCP 调用方应改读 `centralBody`。
- 新增 DEBUG 跟踪 `engine::cmd_object_state`：记录请求的坐标系、原点与分钟数，以及返回的坐标系、原点、`body`、`parentBody`、`centralBody`、单位，或错误；不记录对象名。

### Validation

- 新增 engine 测试：Mars 设施与地球卫星在 `body.set moon` 后，ICRF 与体固系两条路径的 `body`、`parentBody` 都等于各自属主，`centralBody` 都为 `moon`；切换显示中心天体前后同一对象的 ICRF 位置不变；跟踪记录覆盖成功与失败（体固系配日心原点）两种情况，且不含对象名。控制通道与 CLI 测试改为断言 `body` 为属主、`centralBody` 为 `moon`；scenario 两个测试改为断言 `parent_body`。
- 变异检查：主路径的 `body` 改回显示中心天体、体固系路径的 `centralBody` 改成属主、跟踪去掉 `centralBody`，新测试均失败；恢复后通过。
- scenario、access、render、engine（132 项）、automation、CLI 测试通过，`cargo clippy --workspace --all-targets -D warnings` 无告警。
- 完整本地 `cargo xtask ci` 通过（Windows），含 WASM、知识包、54 份双语文档与 22 个包的分层检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- SPK 路径的 `body`/`centralBody` 改动没有专门的新测试，依赖与其他路径相同的字段构造。`scenario::CentralBody` 与 `render::CentralBody` 仍以字符串互转；界面选天体时仍同时改变显示中心天体与相机焦点；目录中非类型化天体（如 Phoebe）作属主时仍报“unknown body”。这些留待后续迭代。

## [0.1.65] - 2026-12-13

### Changes

- 计划阶段 P1a（身份与属主）：目录行 `BodySpec` 与 32 个类型化天体 `BodyId` 之间改为按 NAIF 整数 ID 关联，不再依赖显示名。`BodySpec::body_id` 与 `BodyId::catalog_body` 改为按 NAIF ID 查找；新增 `BodyId::from_naif_id` 与 `BodyCatalog::by_naif_id`。此前改动显示名会悄悄断开两者的关联，名字相同、NAIF ID 不同的行也会被误认成类型化天体。
- 父天体只保留一处来源：引擎 `resolved_host_state` 检查属主链时直接使用 `BodyId::parent`，不再把天体名转小写去目录查父天体字符串再解析回来。
- `BodyId::chain` 的循环以层级规模为上限。父表是固定匹配，测试已证明无环；这个上限用于防止日后误改导致死循环。
- 新增 DEBUG 跟踪：`ephem::BodyId::from_naif_id`、`BodyId::chain`、`BodyId::catalog_body`、`BodySpec::body_id`、`BodyCatalog::by_naif_id`，以及 `engine::resolved_host_state`（NAIF ID、TAI 历元、递归深度、来源、ICRF 地心位置与速度，或错误）。

### Validation

- 新增测试：164 行目录的 NAIF ID 与名称均唯一；32 个类型化天体都能按 NAIF ID 往返，`BodyId::parent` 与目录 `parent` 逐一一致，每条属主链从 Sun 开始、到自身结束、长度不超过 3；未知 ID（0、−1、3、4、609、`i32::MAX`）返回 `None`；改名后的行仍按 NAIF ID 解析为 Titan，同名但 NAIF ID 不同的行不会被认作 Titan；5 个查找函数的找到与未找到两种跟踪记录；引擎在 Sun 由内核给出时，以第 1 层的 Sun 跟踪记录拒绝 Mars 的解析状态，并记录第 0 层的错误。
- 变异检查：`body_id` 改回按显示名查找，改名测试失败；把 Charon 的父天体改为 Sun，父表一致性测试失败；引擎去掉类型化父天体检查，引擎测试失败。恢复后均通过。
- ephem 64 项、engine 131 项测试通过（此前分别为 61 项和 130 项），`cargo clippy --workspace --all-targets -D warnings` 无告警。
- 完整本地 `cargo xtask ci` 通过（Windows），含 WASM、知识包、54 份双语文档与 22 个包的分层检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- 只完成 P1a 的“ID 唯一、父表单一”部分。`ObjectState.body` 仍携带场景显示用的中心天体，`object.state` 的 `body` 字段在不同路径含义不同；`scenario::CentralBody` 与 `render::CentralBody` 仍以字符串互转；目录中非类型化天体（如 Phoebe）作属主时仍报“unknown body”，而不是“不支持作属主”。这些留待后续迭代。

## [0.1.64] - 2026-12-13

### Changes

- 删除 `time::TaiSeconds(f64)` 及全部旧浮点时间函数：`tai_from_utc`/`utc_from_tai`、TT/GPS/TDB 互换（`tt_from_tai`、`tdb_from_tai`、`tai_from_tdb` 等）、`tdb_rate_from_tai`、`tdb_elapsed_seconds`、`format_time`/`format_utc`/`format_iso8601`/`format_utcg`/`format_julian_date`/`format_mjd`、`minutes_to_seconds`、`gps_epoch_tai` 与 `GPS_EPOCH_TAI_SECONDS`；ephem 删除只剩测试使用的 `J2000_TDB_OFFSET_SECONDS`，engine 删除 `engine_tai`。时刻只剩整数纳秒 `Epoch`，格式化只用 `format_epoch`（ISO 8601/UTCG 输出 9 位小数）。
- `time` 新增 `epoch_from_tdb_seconds_since_j2000`：按同一单正弦模型由 TDB 秒（SPICE ET）求 `Epoch`，非有限值或越界返回错误。
- STK `.sc` 导入的 `ImportedTime` 改存精确 `Epoch`（字段 `tai_seconds: Option<f64>` 改为 `epoch: Option<Epoch>`），`parse_epoch` 由 UTC 直接转 `Epoch`；engine 的 `scenario.import.sc` 直接使用这些历元，不再经浮点往返。响应中的 `taiSeconds` 仍输出，由精确历元派生。
- 新增 DEBUG 跟踪：`time::epoch_from_tdb_seconds_since_j2000`、`formats::stk_sc::parse_epoch`（只记录原文字符数，不记录原文）与 `engine::imported_scenario_times`。formats 新增依赖 `stkcraft-trace`（L0）。

### Validation

- time 测试改用 `Epoch` 重写：2016-12-31 闰秒、1971 年拒绝、2027-05-19/20/21 冻结边界、GPS 历元（GPS 读数恰为 −7300 天）、TT/GPS 读数、格式化、TDB 模型向量（速率与 180 天 TDB 间隔，含 NAIF 示例）、TDB 正逆往返（1 µs 内）、J2000.0 TT 处的 TDB 读数，以及逆函数成功与失败两条跟踪记录。formats 新增导入时间保留 37 ns、闰秒与无效 UTC 的测试；engine 新增导入后场景起止精确到纳秒、起止颠倒时报错且场景不变的测试。
- 变异检查：把逆函数迭代中的减号改为加号，TDB 往返与 ET=0 测试失败；恢复后通过。
- time、formats、ephem、engine 的 `cargo test` 通过，`cargo clippy --workspace --all-targets -D warnings` 无告警。
- 完整本地 `cargo xtask ci` 通过（Windows），含 WASM、知识包、54 份双语文档与 22 个包的分层检查；未启用外部内核/特定 GPU 的忽略测试。之后把 ADR 0002（中英）里的“内部 TaiSeconds”改为 `Epoch`，并重新运行了知识包生成、文档与变更记录检查。

### Limitations

- TDB 仍是未经独立验证的单正弦近似。mathlib 的 `formulas/time.rs` 是公式注册表的独立 f64 参考实现，本次未改动。删除的公开函数没有兼容回退，外部调用方须改用 `Epoch` API；`ImportedTime` 字段改名属于 formats 公开 API 变化。`taiSeconds` JSON 字段仍是浮点派生值，精度受 f64 限制。

## [0.1.63] - 2026-12-13

### Changes

- `time` 新增按 `Epoch` 计算的 `tt_seconds_since_j2000`、`tdb_seconds_since_j2000` 与 `tdb_rate`，以及常量 `J2000_TT_TAI_NANOSECONDS`：先在整数纳秒上相对 J2000.0 TT 求差，再一次转换为 f64。TDB 仍是原有的单正弦模型。
- ephem 的解析星历（`body_position_icrf`、太阳/月球/行星）、`body_state`、`BodyFrame`/`FramePath`、`universe::position`、`analytic_planet_preview_interval`、`SpkSet::body_state`、`spk_body_state` 与 `spice::et_from_tai` 改为接收 `Epoch`；解析天体速度的 ±0.5 s 中心差分改用 `TimeSpan` 检查算术，越界返回错误。
- HPOP 的 RK4/RKF45 积分时间推进改用 `Epoch` 检查加法；scenario、render（三维快照与行星轨道预览）和 engine 的调用方直接传递 `Epoch`，不再在边界上取整转换。
- 新增 DEBUG 跟踪：`time::tt_seconds_since_j2000`、`tdb_seconds_since_j2000`、`tdb_rate`，`ephem::body_state`、`analytic_body_position_icrf`、`universe::position`、`analytic_planet_preview_interval`、`SpkSet::body_state`、`spice::et_from_tai`，以及 `astro::hpop_state`。

### Validation

- 新增测试：J2000.0 TT 处 TT 秒为零且保留 1 ns；`Epoch` 版 TDB 与速率在 5 个历元上与旧 f64 函数一致（ET 差小于 1e-6 s，速率差小于 1e-15）；中心差分速度恰为相隔 1 s 的两次位置之差，越界历元返回错误；`body_state` 与 TDB 转换的成功、失败跟踪记录。`cargo test --workspace` 通过，`cargo clippy --workspace --all-targets -D warnings` 无告警。
- 变异检查：把 J2000 TT 常量偏移 1 s，TDB 等价测试失败；把中心差分半步改为 0.4 s，速度测试失败；恢复后均通过。
- 完整本地 `cargo xtask ci` 通过（Windows），含 WASM、知识包、54 份双语文档与 22 个包的分层检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- TDB 仍是未经独立验证的单正弦近似，数值精度未重新测量。`TaiSeconds` 与旧 f64 时间函数仍保留在 `time` 中，供格式化、mathlib、STK 导入及 `engine_tai` 使用，尚未删除。`hpop_accel`、`rk4_step`、`rkf45_step`、`ephem_position`、`origin_position` 与 `BodyFrame` 各方法只改了签名，没有单独跟踪，由上层的 `hpop_state`、`body_state` 记录覆盖。

## [0.1.62] - 2026-12-13

### Changes

- 按命令领域拆分 `crates/engine/src/lib.rs`（7,766 行 → 2,210 行）：`cmd_*` 处理函数及其专用辅助函数移入 `commands/{scenario,object,access,settings,report,kernel,standards,ai}.rs`，与 AGENTS.md 的 `commands/*` 约定一致；类型、`impl Engine` 块与命令注册表保留在 `lib.rs`。8 个测试模块原样移入 `src/unit_tests/`。
- 按面板拆分 `crates/ui-egui/src/lib.rs`（7,764 行 → 2,038 行）：`StkApp` 方法移入 `panels/{access,report,kernels,palette,assistant,files,editing,canvas,sidebar,menubar,dialogs}.rs`；构造、`show`、状态与显示同步方法保留在 `lib.rs`；测试模块移入 `src/unit_tests/tests.rs`。
- 纯机械搬移：函数体不变，被移动的私有函数改为 `pub(crate)`，原有 `pub` 项不变，公开 API 不变。

### Validation

- 搬移脚本对每个起始行断言预期条目；去除空白后对比非空白字符多重集合，engine 与 ui-egui 的差异分别只有测试模块的 `mod 名称 { }` 外壳和 rustfmt 补的一个尾随逗号。
- engine 测试 129 项通过、5 项忽略，ui-egui 100 项通过、1 项忽略，均与拆分前相同；`cargo clippy --workspace --all-targets -D warnings` 无告警。
- 完整本地 `cargo xtask ci` 通过（Windows），含 WASM、知识包、54 份双语文档与 22 个包的分层检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- 只调整文件组织，不改行为；搬移的函数未新增 DEBUG 跟踪。`commands/object.rs`（约 600 行）与 `panels/canvas.rs`（约 800 行）仍较大，`impl Engine` 块未按领域拆分。

## [0.1.61] - 2026-12-13

### Changes

- 统一状态入口（P1b）：桌面程序在没有场景时截图，改为先由引擎执行 `scenario.sample`，删除用 `Scenario::sample` 加原始 `object_state` 的第二套解析路径，所有对象状态都来自 `MissionSnapshot`。
- `access::compute_access` 与 `report::generate` 改为仅测试可见；生产代码只能通过显式解析器（引擎的任务状态）调用访问与报告计算。
- 无场景时的预览视图（3D 与地图）不含任务对象；对象解析器改为明确返回“无场景”错误，不再回退到原始场景状态。天体位置仍按原方式使用解析星历。

### Validation

- 新增 engine 测试：同一对象与时刻，`object.state` 命令结果与 `mission_state` 一致；`access.compute` 命令窗口与直接用任务状态解析器计算的窗口逐项相同。engine、access、report、ui-egui 与桌面程序测试通过，`cargo clippy --workspace --all-targets -D warnings` 无告警。
- 完整本地 `cargo xtask ci` 通过（Windows），含 WASM、知识包、54 份双语文档与 22 个包的分层检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- 样例 TLE 卫星的任务状态与原始场景状态数值相同，因此一致性测试锁定的是入口路径，不能单独证明旧路径会给出错误数值；桌面程序截图和 UI 预览分支没有独立的自动化测试。本轮改动的应用入口与 UI 闭包未新增函数级 DEBUG 跟踪，依赖已有的可视化与命令记录。

## [0.1.60] - 2026-12-13

### Changes

- frames 的 `transform`、`transform_with_site`、`gast` 改为接收整数纳秒 `Epoch`；TT 儒略世纪数与 UT1 日数先在整数纳秒上相对 J2000.0 求差，再一次转换为 f64。删除语义不清的公开 `tai_ut1`、`gmst`，以及 GMST 近似的旧辅助函数 `icrf_to_ecef`/`ecef_to_icrf`（frames 之外无调用方）。
- `Scenario::time_at`、render 的 `time_at` 与 `WorldSnapshot.time` 改为 `Epoch`；render 原来直接相加 f64 秒的路径改为 `Epoch` 检查加法；`astro::subpoint` 同样改为检查加法，超出范围返回错误。
- 新增 DEBUG 跟踪：`frames::transform`、`transform_with_site`、`gast`、`centuries_tt`、`ut1_days_since_j2000`，ephem 的太阳/月球 TOD→ICRF、`body_fixed_rotation`、`j2000_to_icrf`，`astro::subpoint` 与 `render::time_at`。EOP 只记录数值字段，不记录来源字符串。

### Validation

- 新增测试：2016-12-31 与 2017-01-01 的 UT1 日数（TAI 相差 86 401 s，UT1 恰差一天）、UT1-UTC 偏移、J2000.0 TT 中午世纪数为零，以及各跟踪函数的成功与失败记录。`cargo test --workspace` 全部通过。
- 变异检查：去掉 UT1 计算中的 `TAI_EPOCH_OFFSET` 后 4 项测试失败，恢复后 frames 21 项通过。
- 完整本地 `cargo xtask ci` 通过（Windows），含 fmt/Clippy、WASM、知识包、54 份双语文档与 22 个包的分层检查；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- ephem（解析星历、天体姿态、SPICE）与 HPOP 积分仍以 `TaiSeconds(f64)` 计算，只在调用 frames 的边界取整到纳秒转为 `Epoch`；`TaiSeconds` 尚未移除，时间系统仍未全链路统一。未对外部参考重新测量数值精度。

## [0.1.59] - 2026-12-13

### Changes

- 新增 L0 crate `stkcraft-trace`（函数日志计划第 1 步）：底层 crate 通过 `function_result` 记录 DEBUG 函数结果，由上层按线程安装 `Sink`。不做 I/O、不 panic、忽略重入；每个作用域每个函数最多 16 条，其余计数后以 `function.suppressed` 汇总，避免采样循环刷满日志。
- engine 的 `Diagnostics` 实现 `Sink`，`Engine::execute` 在每条命令执行期间安装会话日志。
- `Scenario::time_at`（分钟到 TAI 历元的浮点边界）接入跟踪：记录输入分钟数、场景历元、输出历元或错误类别（`non_finite`/`out_of_range`），不记录对象名或路径。

### Validation

- 新增测试：trace 5 项（无 sink 或 DEBUG 关闭时不构造字段、上限与汇总、嵌套恢复、重入、跨线程隔离）；scenario 2 项（成功与两类失败）；engine 2 项（仅命令内记录、DEBUG 关闭不记录、不含对象名）。engine、scenario、trace 测试全部通过。
- 完整本地 `cargo xtask ci` 通过（Windows），分层检查识别 22 个工作区包，含 WASM、知识包与双语文档；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- 只接入了一个底层函数；命令之外的调用（如逐帧交互渲染）与其他线程不记录。逐函数覆盖清单与自动覆盖门仍未实现。

## [0.1.58] - 2026-12-13

### Changes

- 为访问区间求解器增加数值验收测试（缺口 N4）：直线过顶的闭式几何（仰角 atan2(h, |vt|)、距离 sqrt(h²+(vt)²)）检查细化后的起止时刻误差不超过 `tolerance_s`；在样例 SGP4 过境上与 1 s 暴力采样逐窗口对比，误差不超过 1 s 加容差。
- 以测试写明采样合同：只有长于 `step_s` 的窗口保证被检出，更短的窗口可能漏掉。

### Validation

- `cargo test -p stkcraft-access` 共 15 项通过。变异检查：把二分步数临时降为 3 后，三项新测试全部失败，恢复后通过。
- 完整本地 `cargo xtask ci` 通过（Windows），含工作区测试、fmt/Clippy、WASM、知识包（随版本重新生成）、54 份双语文档、分层、资源与版本；未启用外部内核/特定 GPU 的忽略测试。

### Limitations

- 仅新增测试，求解器、命令接口和项目 schema 不变。暴力对比使用同一约束判定函数，只验证区间搜索与细化，不独立验证仰角、视线等几何判定本身；与 STK 的 oracle 对比仍未进行。

## [0.1.57] - 2026-11-10

### Changes

- 修复 CLI LSK 回归测试对 Git 检出换行的依赖：显式生成 LF、CRLF 两种夹具，各自使用固定 SHA-256。
- 两种格式均保留未校验加载、错误摘要必须拒绝的断言；生产内核验证逻辑和 CI 工作流不变。

### Validation

- 改动前以 LF 夹具复现旧测试的摘要失败；修复后回归验证 LF、CRLF 两种载荷均通过。
- 完整本地 `cargo xtask ci` 通过，含工作区测试、fmt/Clippy、真实 WASM、知识包、54 份双语文档、分层、资源与版本；远程 Linux 验证记录在 PR #1，本地未额外启用外部内核/特定 GPU 忽略测试。

### Limitations

- 仅修复测试夹具可移植性，不改变科学算法、运行时 schema、生产 API 或真实内核数据。

## [0.1.56] - 2026-11-10

### Changes

- 按明确授权在 people.toml 记录 @spacelibres 的 GitHub 公开署名 SpaceLibre.cn，以 PR #1 记录授权来源，不添加真实姓名、邮箱或其他人的条目。
- 明确贡献统计与 About 接入仍为计划；CCSDS/NAIF 文档整合保持应用代码、schema 与工作流不变。

### Validation

- TOML 解析核验唯一条目、公开显示名、同步标志和授权链接；0.1.56 的完整 `cargo xtask ci` 通过，含工作区测试、fmt/Clippy、真实 WASM、知识包、54 份双语文档、分层、资源和版本记录；未额外启用外部内核/特定 GPU 忽略测试。

### Limitations

- 本轮为署名偏好数据，不生成统计、不宣称 About 已展示；英文待人工审校，科学及真实浏览器验收仍分项记录。

## [0.1.55] - 2026-11-10

### Changes

- 将文档分支 bd3da07（含 0111d4d、17aaf6d、efed3d1、bd3da07）整合到代码快照 331dcba，保留代码侧版本历史，应用源码不变。
- 纳入统一后台、NAIF 准备/加载、CCSDS 原生科学交换、完整标准库审计及 A01–A12 纠偏；保留最新旧 schema 拒绝策略、时间计划和诊断计划。
- 对齐早期 schema 8/9 观察与当前 schema 11、整数 Epoch/TimeSpan 进展，重新生成知识包，不覆盖新命令。

### Validation

- 完整 `cargo xtask ci` 通过，覆盖工作区测试、Clippy/fmt、真实 WASM、知识包、54 份双语文档、分层、资源和版本记录；冲突全部解决，710 个本地链接及应用源码/资源/工作流未变已核验；未额外启用外部内核和特定 GPU 忽略测试。

### Limitations

- 本轮为准备好的整合分支；本地没有 main 且未配置远程，不宣称已更新 main 或发布。并行未提交改动未触碰，运行时/科学验收仍分项记录。

## [0.1.54] - 2026-11-10

### Changes

- 在规则书中明确新增及修改的生产函数必须有可验证的 DEBUG 输入、输出或错误合同，并规定单位、来源、脱敏和常量函数边界。
- `Engine::spice_et` 增加 TAI 输入、LSK 摘要及 ET 输出或错误类别的测试日志。

### Validation

- 回归测试覆盖合成 LSK 测试数据的精确输入和输出，以及缺少 LSK 时的错误日志。

### Limitations

- 全项目逐函数跟踪及自动覆盖门尚未实现；现有运行函数仍大量未覆盖，见函数日志覆盖计划。

## [0.1.53] - 2026-11-10

### Changes

- DEBUG 默认为关闭，桌面程序和 CLI 使用 `--debug-log` 启用测试记录；WARN、ERROR 保持开启，INFO 记录场景、对象与内核等关键变更。
- 为内核状态查询增加受控数值输入输出跟踪，避免记录任意命令参数或密钥。

### Validation

- 回归测试验证 DEBUG 开关、警告保留、内核查询输入与失败记录以及敏感参数排除。

### Limitations

- 全项目逐函数跟踪尚未完成；底层多个 crate 仍无共享日志接入，见运行诊断文档。

## [0.1.52] - 2026-11-10

### Changes

- 日志分写至程序旁的 `logs/debug`、`logs/info`、`logs/warn`、`logs/error`；DEBUG 记录核心函数名、时刻、天体位置和轨迹代表采样值。
- 界面逐帧读取场景状态不再产生大量命令记录或无场景误报；后台托管内核加载成功、缺失、权限、校验及加载失败记录可定位的类别与摘要，不记录用户目录。

### Validation

- 回归测试覆盖重复界面读取与缺失内核日志；实际程序日志核对见运行诊断。

### Limitations

- 错误类别仍不覆盖每一种失败细节；WASM、光照、崩溃及逐轨迹点来源等日志仍不完整。

## [0.1.51] - 2026-11-10

### Changes

- 日志固定写入可执行文件旁的 `logs` 目录，移除环境变量和用户目录回退；每条结构化记录增加 DEBUG、INFO、WARN 或 ERROR 级别。

### Validation

- 回归测试验证可执行文件目录及四种日志级别。

### Limitations

- 安装目录不可写时桌面程序仍无法创建日志并启动；日志覆盖范围仍有缺口，见运行诊断文档。

## [0.1.50] - 2026-11-10

### Changes

- 场景及轨道初始历元改为 TAI 整数秒与纳秒；项目文件采用 schema 11 并拒绝旧格式。命令接口接受 UTC 文本、精确十进制 TAI 文本或秒与纳秒对象；不接受会丢失精度的 JSON 浮点历元。
- 无头和控制通道截图因天体来源不兼容而被拒绝时，记录结构化原因与场景信息。
- 引擎、日志和缓存使用精确历元，TLE 传播先计算精确时差。SPK 场景状态与轨迹采用外部 LSK 参数计算 ET，校验闰秒表和 SHA-256；命令行支持经摘要核验的文本内核。

### Validation

- 测试历史闰秒、UTC 冻结边界、TT/GPS 时标、纳秒持久化与 TLE 时差、NAIF 公布的 ET 参考示例，以及真实 NAIF LSK 的加载和完整性校验。

### Limitations

- 时间系统尚未整体完成：坐标、解析星历、部分传播与渲染仍使用旧浮点历元，非地球姿态仍使用旧单项 TDB 近似；UTC 仍有内置闰秒表。模型物理精度、适用日期范围、EOP 来源及 CCSDS 时间码尚未全面验证，详见 [时间系统计划](docs/time-system-plan.md)。日志覆盖仍有缺口，详见 [运行诊断](docs/diagnostics.md)。

## [0.1.49] - 2026-11-10

### Changes

- 桌面程序和 CLI 增加本地结构化运行日志，记录命令结果、内核身份、天体状态、轨迹采样和视图不可用原因；不记录命令参数、路径、密钥和项目对象名。
- 后台轨迹缓存和控制截图核对场景身份、修订与内核代次，防止同一时刻切换场景后使用旧结果；更正文档中要求兼容旧项目格式的冲突条款。

### Validation

- 引擎日志回归覆盖敏感参数排除、轮转和同历元场景替换；界面缓存回归覆盖场景替换后的重试节流失效。

### Limitations

- 自然卫星轨迹来源仅为整条轨迹汇总，未证明逐点来源；日志尚未覆盖全部后台加载、渲染、WASM、光照和崩溃路径。不同会话的日志不会自动清除。统一坐标尺度、数值认证和准确太阳光照仍未完成。

## [0.1.48] - 2026-11-10

### Changes

- 局部天体视图只优先显示与焦点相关的坐标尺度提示；太阳系和银河总览保留有界全局摘要，不再让无关天体提示遮住局部轨迹信息。

### Validation

- 测试覆盖土星、地球/月球和全局焦点、普通轨迹提示及大量不可用天体的有界摘要；执行完整工作区门禁并检查实际视图。

### Limitations

- 全局摘要只列出有限数量，其余显示数量；完整坐标尺度转换、光照与来源链仍未完成，详见前述记录和实施计划。

## [0.1.47] - 2026-11-10

### Changes

- 移除把解析子体或非地球设施局部状态重新锚定到 SPK 父体的无尺度混合路径；缺少可证明的共同数据链时返回不可用。纯解析状态标为精度未验证，地球地心原点保持恒等关系。
- 将缺失原因作为结构化场景提示传递到二维、三维和多语言界面；无法在导出中可靠表达这些提示时，在写文件前拒绝截图。

### Validation

- 回归测试覆盖解析子体与 SPK 父体不再拼接、完整内核链和纯解析路径、地心对象、多语言提示及拒绝截图时已有文件保持不变；执行完整工作区门禁和实际界面检查。

### Limitations

- 这一阶段只移除已识别的混合回退，不代表场景已经具备完整坐标尺度合同或 GCRS/BCRS 转换；太阳系视图、照明和自然卫星逐样点来源仍按计划继续处理。其他限制见前述记录。

## [0.1.46] - 2026-11-09

### Changes

- 轨道元素与外部 PCK GM 分别要求用户显式声明动力学约定，缺失或不匹配时拒绝计算；项目格式升级为 schema 10，旧 schema 读取失败不会覆盖原文件。
- 新增基于现有单项 TDB 近似的时间差换算，并在适用的 SPK 状态边界转换速度基准；按 ET 查询的原生 SPK 速度仍以 TDB 秒为基准。需要但尚未实现坐标尺度转换的路径明确报告不可用。

### Validation

- 使用独立时间公式、合成 SPK 和轨道向量检查时间差、速度基准、来源约定、拒绝路径及旧文件保护；执行完整工作区门禁和界面验收。

### Limitations

- 当前 TDB 转换是单项近似，其物理精度与有效日期范围未独立测量；不能将用户声明的 GM 约定视为来源认证。完整 GCRS/BCRS 相对论转换尚未实现；通用任务状态尚不携带坐标尺度，因此 TDB 元素及 SPK 飞船的通用状态、任务视图和相关导出暂不可用。自然卫星的 SPK 导航仍使用其自身数据路径。
- 自然卫星轨迹当前仅标注来源路径，尚未把每个采样所用内核的哈希纳入视图数据。太阳系等视图仍可能同时呈现 SPK 天体与地心任务对象，其坐标尺度尚未完成转换或隔离，不能当作经验证的统一精度；相关架构与可复现来源仍待实现。
- 旧 schema 项目不能直接打开；非地球访问、太阳光照精度和其他未完成项仍按实施计划处理。

## [0.1.45] - 2026-11-09

### Changes

- 图形界面可用用户提供的路径与 SHA-256 在后台核验并加载 SPK；完成后展示该次请求的路径和摘要，说明内容匹配不证明来源，核验期间不占用引擎锁。
- 后台任务通过 `kernel.load` 命令提交；内核集合在等待期间变化、摘要错误或超出资源预算时拒绝提交，保留原有优先顺序。控制通道使用同一流程，并限制并发核验。
- 增补轨道元素动力学时间尺度的后续验收门：GM 与元素须分别声明约定，未知或不一致时不得推断。

### Validation

- 测试覆盖背景任务与 UI 响应、过期请求、错误摘要、来源提示、并发控制及失败后集合不变；执行完整工作区质量门禁并检查实际程序界面。

### Limitations

- Web 暂不支持手动 SPK 后台加载；哈希不证明文件发布方，打开时的路径随后也可能指向其他文件。动力学时间尺度及其速度、周期换算仍待实现，元素轨道导出与其他未完成项见前述记录。

## [0.1.44] - 2026-11-09

### Changes

- 内核面板跟随后台内核集合变化自动刷新，避免轨迹已经使用内核时面板仍显示无内核。

### Validation

- 模拟后台安装已校验 SPK，检查面板由空列表更新到实际内核，并在内核未变化时保持列表稳定。

### Limitations

- 正在运行的旧版 Windows 程序不能被强制替换；退出后由后续构建流程清理。其余未完成项见 0.1.43。

## [0.1.43] - 2026-11-09

### Changes

- 轨道元素使用显式绑定的外部文本 PCK 宿主引力参数；绑定记录 NAIF 编号、变量、文件路径、SHA-256 和参数值。调用者提供预期哈希，文件匹配只能证明内容一致，不证明发布方身份。
- 单次计算、报告和批量采样共享核验后的参数快照，独立操作重新读取并校验；托管 SPK 查询按读取的数据块核验内容，避免文件原位修改后继续使用错误数据。
- 手动 SPK 加载必须提供预期 SHA-256，并按同一文件句柄核验；元内核仅读取清单，不隐式加载子文件。非 SPK 二进制内核的内存读取设有上限，命令行按输入顺序加载并检查实际文件类型。
- DAF 摘要链检测循环并限制记录及摘要总数；内核会话数量与估算资源占用有上限，超限时保留已有内核集合。
- 项目格式升级至 schema 9，保存参数绑定并拒绝 schema 1–8，原文件不会因拒绝读取而修改。

### Validation

- 合成轨道、PCK 和 SPK 测试覆盖参数绑定、来源冲突、数据修改、跨宿主状态、报告和快照；另使用外部 NAIF 数据检查对应常数与星历。
- 执行工作区质量门禁并检查版本化原生程序和外部语言资源。

### Limitations

- 引力参数文件路径改变后需要重新绑定；哈希不代表文件来自 NASA。场景尚未完整固定所有内核来源，解析星历宿主状态精度仍标注为未验证。元素轨道为二体近似，使用 TAI 时间差，其与所选 GM 来源时间尺度的一致性和误差尚未独立验证。
- 旧 schema 项目不能直接打开。元素轨道的界面 PNG、批量轨迹和图表导出尚不可用；界面暂不支持手动加载 SPK，CLI 查询是独立会话。非地球访问、太阳光照精度、动态提示本地化和各平台验收仍未完成。

## [0.1.42] - 2026-11-09

### Changes

- 卫星统一使用互斥的 TLE、轨道元素或 SPK 来源；传播器和 HPOP 配置属于 TLE 来源，删除非地球对象的虚构 TLE、占位传播器和失效状态回退路径。纯 SPK 不生成虚构轨道摘要。
- 轨道元素需要显式的宿主、TAI 历元、ICRF 参考系及各项数值。未知字段、互相冲突的来源和隐式宿主切换会被拒绝；界面输入与新增文案使用外部语言资源。
- 保存前按新格式验证整个场景，防止写出来源与宿主冲突、无法重新读取的项目。
- 项目格式升级至 schema 8，使用单一带类型的 `orbitSource`；版本 1–7 不再自动迁移，读取时明确拒绝并保留原文件。

### Validation

- 测试覆盖三类来源、地球 SPK、冲突和非法输入拒绝、元素历元/参考系、旧格式拒绝及文件不变；用 DE440s 和 SAT441 检查实际土星卫星状态及轨迹。
- 验证轨道元素界面的必填值和八种外部语言目录，并执行完整工作区质量门禁。

### Limitations

- 所有宿主的轨道元素传播暂不可用，直到绑定并验证宿主本体 GM；SPK 与地球 TLE 状态继续使用各自来源。旧 schema 项目不能直接打开，当前没有转换工具。
- 场景文件尚未绑定内核及其哈希；轨迹信息中的动态英文提示尚未完全本地化，时间和光照精度仍待独立验证。

## [0.1.41] - 2026-11-09

### Changes

- 由外部清单和文件 SHA-256 管理 DE440s、MAR099、JUP365、SAT441；原生界面按选中天体后台校验并加载，来源缺失或校验失败时提示。命令行截图使用同一清单，删除原有按文件名猜测内核类型的路径。
- 非地球宿主对象及其传感器不再进入地球 ECEF 访问计算；返回明确的不可用错误。
- 尚无星历的自然卫星在内核加载完成后重新聚焦；托管内核按路径确定优先顺序，人工加载的内核保持更高优先级。
- 内核集合变化时立即清除轨迹采样限流状态，避免新内核已加载而画面仍无轨道；文件补齐或更新后自动重试校验。

### Validation

- 合成 SPK 测试验证文件哈希、隔离准备和确定性优先级；外部 DE440s 与 SAT441 验证地球到土卫六焦点切换。访问测试覆盖不同宿主、传感器和跟踪目标。
- 本地界面使用外部真实内核检查土星视图，不传 `--kernels` 参数。

### Limitations

- 自动清单目前仅覆盖太阳系基础内核及火星、木星、土星卫星内核；其他系统仍需添加经核验的数据。手动加载的内核仍可覆盖托管内核；场景文件尚不固定内核及常数来源。非地球访问计算尚未实现。

## [0.1.40] - 2026-11-09

### Changes

- 使用共享引擎状态从 SPK 采样属主相对轨迹，按数据覆盖分段；二维宿主中心视图和三维场景使用同一轨迹，不连接缺失数据。采样区间是基于瞬时运动估算的显示窗口，不宣称精确周期。
- 修复 SPK type 2 切比雪夫位置导数计算速度；引入文本 PCK 常数查询，记录各字段的来源与实际文件 SHA-256。
- 海里统一使用 `nmi`，不再接受有纳米歧义的 `nm`；历史项目中使用该旧单位的文件需要自行修正。

### Validation

- 合成内核覆盖跨段缺口、优先级与来源；用外部 DE440s、SAT441 和 PCK 文件检查速度、轨迹与常数。分别验证轨迹缓存和二维投影。
- 引擎、场景、渲染、界面及控制通道测试在项目内临时目录下通过。

### Limitations

- PCK 常数查询尚未接入全部动力学与显示；文件哈希记录实际输入，尚未对照可信清单认证。内核覆盖、采样区间与非地球体固姿态受可用数据限制；WASM 的后台轨迹采样不可用。

## [0.1.39] - 2026-11-09

### Changes

- 按 NAIF 规则选择同一目标覆盖时间内优先级最高的 SPK 数据段，再组合跨内核状态；状态和轨迹查询返回实际参与的内核列表，显式列出各数据段时保留其各自来源。
- 删除界面中独立的 SPK 选段、插值和中心链重建代码；界面和三维场景共用引擎同一时刻的状态，播放时先推进时间再查询。

### Validation

- 使用合成 SPK 验证后加载内核、文件内较晚数据段、不同中心的遮蔽和覆盖边界；验证状态与轨迹命令的跨内核组成。以本地 NASA DE440s/SAT441 检查土卫六相对于土星的状态和轨迹采样与场景一致。

### Limitations

- 多天体二维和天然卫星轨道线尚未接入画面；复合轨迹在缺少直接数据段时需要明确起止时间。完整天体参数与数值精度尚未全部认证。

## [0.1.38] - 2026-11-09

### Changes

- 为韩语和日语分别寻找并校验系统后备字体；中文字体不再被假定能覆盖韩文字形。字体依然从系统或外部字体目录加载。
- 在多天体二维视图完成前，非地球焦点明确显示不可用，不再误用地球底图、地面目标或访问线；PNG 输出同样拒绝地球底图。

### Validation

- 先复现韩文字形缺失，再验证韩语、日语及中文代表字形；查看韩语程序截图。增加非地球地图不含地球图像和图元的回归测试。

### Limitations

- 实际多天体二维视图和天然卫星 SPK 轨迹仍未实现。字体覆盖取决于系统安装的外部字体；macOS、Linux、Web 和全部字形尚未实机验证。

## [0.1.37] - 2026-11-09

### Changes

- 将 SPK 轨迹默认起点从场景 TAI 转换为 J2000 TDB 秒；场景时间超出内核覆盖时报告错误，不再静默改为覆盖范围的起点。
- 记录 NAIF、CCSDS、IERS 与 SI 的职责边界，以及真实轨迹、多天体二维、参数和单位的后续实施与验收顺序。

### Validation

- 构造 J2000 附近的 SPK 测试：修复前默认起点错误，修复后与场景历元对应；检查超出覆盖和显式起点，运行命令行轨迹测试。

### Limitations

- 实际天然卫星轨迹、多天体二维和所有天体参数的权威来源核对尚未完成；TDB 转换的精度不因本修复而获得新的认证。

## [0.1.36] - 2026-11-09

### Changes

- 场景树、属性与工具、时间状态改为默认关闭的可移动、可缩放浮动窗口，通过顶部图标、视图菜单或命令面板打开和关闭；工具菜单继续打开相应页面。

### Validation

- 测试三个窗口的初始状态与独立切换，以及工具、可见性与报告页面；查看中文界面默认画布和工具窗口截图。

### Limitations

- 多天体二维视图和基于真实 SPK 的天然卫星轨迹尚未实现；现有天体参数、时间与单位仍需逐项核对来源和精度。

## [0.1.35] - 2026-11-09

### Changes

- 移除会禁用系统字体的旧开关；选择中文后备字体前检查实际字形，避免中文界面因后备字体被跳过而显示方框。

### Validation

- 在隔离进程中复现并验证旧开关导致的中文后备字体缺失；检查中文字体选择与外部字体清单。

### Limitations

- 本机未安装中文字体时仍需安装可用的外部或系统字体；尚未证明截图环境中开关的实际状态，也未完成各语言字形覆盖的跨平台验收。

## [0.1.34] - 2026-11-09

### Changes

- 修复以行星为焦点时缩放后行星轨道被隐藏：可见范围内的行星轨道不再由焦点名称决定。
- 将轨道线段按视口和近裁剪面裁剪，避免近距离投影生成过大的屏幕线段；本地构建遇到仍在运行的旧版时保留该文件并提示，下次构建重试清理。

### Validation

- 八大行星焦点缩放、其他可见轨道、土星近景、屏幕边界与近裁剪面测试；完整 `cargo xtask ci` 和版本化本地构建。

### Limitations

- 行星轨道仍是有来源的低精度解析预览；仅载入单个 SPK 位置时尚不能生成真实 SPK 轨迹。正在运行的旧版 Windows 程序不能立即删除。

## [0.1.33] - 2026-11-09

### Changes

- 将八种语言目录和 WGSL 三维着色器移至独立 `assets/` 资源目录，运行时加载；文件缺失、无效或过大时报告，Windows/Linux 打包包含独立资源，Web 使用同源异步加载。
- 提供按需获取四种 NASA/NAIF SPK 的脚本，限制大小并校验固定 SHA-256；验证已有文件时不覆盖。土星等子系统加载时同时加载行星基础内核。

### Validation

- 外部资源自定义目录、缺失、损坏、大小限制及真实 SAT441/DE440s 联合加载测试；四个本地内核与 NASA MD5 清单核对、SHA-256 校验；完整 `cargo xtask ci` 和版本化本地构建。

### Limitations

- NASA 直连超时，下载传输未实测；Web 同源异步加载已编译但浏览器运行未验证。英文源键和界面框架默认字体仍在程序/依赖中，资源完全外置尚未完成；SPK 轨迹预览和精度验收仍待完成。

## [0.1.32] - 2026-11-09

### Changes

- 修复太阳系总览中土星、天王星和海王星轨道被截断的问题：轨迹采样窗口覆盖当前时刻，并限制在 JPL 解析模型有效期内。
- 预览由约一个轨道周期的历史和预测近似状态组成，明确提示它不是高精度星历或严格闭合的瞬时轨道。

### Validation

- 复现 2026 年轨迹缺失；验证八大行星预览、2049 年边界、模型有效期和非法输入；完整 `cargo xtask ci` 与版本化本地构建。

### Limitations

- 解析预览仍是低精度近似，不是实测轨迹；精密位置和任务分析仍须加载并验证合适的星历数据。

## [0.1.31] - 2026-11-09

### Changes

- 将示例 ISS 和 GPS 卫星的虚构根数替换为 CelesTrak 2026-11-08 历史 TLE 快照，场景名称标明历元；创建地球卫星时要求用户提供轨道数据。
- 修复地面投影与可见性计算混用角度和弧度的问题，统一输出角度并在局部坐标变换时转换为弧度。

### Validation

- 来源数据和场景历元、TLE 校验和、空输入拒绝及交互流程回归测试；完整 `cargo xtask ci` 与版本化本地构建。

### Limitations

- SGP4 根据历史根数预测，并非实时观测；演示地面站、传感器和目标仍是示例配置。天体参数、太阳光照精度及剩余示意性显示仍在审计。

## [0.1.30] - 2026-11-09

### Changes

- 停止在行星局部视图绘制该行星的日心轨迹，行星轨迹按屏幕投影误差自适应细分；缺失采样和细分预算不足时报告不完整。
- 删除无来源的自然卫星和矮行星圆轨道及 22 张虚构表面贴图；未加载可靠星历时显示数据不可用。JPL 行星拟合仅在 1800—2050 年使用。

### Validation

- 局部土星视图、轨迹细分与缺口、无星历自然卫星、贴图资源和拟合有效期回归测试；完整 `cargo xtask ci` 与版本化本地构建。

### Limitations

- 行星解析结果仍为低精度近似，地月质心与地心差异和实际误差尚未独立核验；真实卫星轨迹需要对应 SPK。示例 TLE、天体参数及其他示意性显示仍需后续审计。

## [0.1.29] - 2026-11-09

### Changes

- 根据 NASA/NAIF IAU 数据建立八大行星赤道与极半径；地球保留 WGS84 参考椭球。三维表面、非地球地面对象和默认近圆轨道共用对应参考形状。

### Validation

- 八行星参数、土星赤道与极点高度、地面对象与三维表面一致性测试；完整 `cargo xtask ci` 与版本化本地构建。

### Limitations

- 气态行星椭球是参考形状；质量、引力参数、自然卫星三轴形状和姿态尚需逐项核对，不能代表所有天体参数已通过验证。

## [0.1.28] - 2026-11-09

### Changes

- 天体表面增加 WebGPU/WGSL 介电 GGX PBR 基础：按表面法线、太阳方向和视线逐像素计算反射，贴图在采样过滤前按 sRGB 解码。

### Validation

- 材质输入、昼夜几何、实际 GPU 的日照与背光和透明深度测试，地球与土星离屏画面检查；完整 `cargo xtask ci` 与版本化本地构建。

### Limitations

- 表面统一粗糙度、非金属反射和环境光为示意，尚无实测材质贴图、线性空间透明混合、太阳辐照定标、食或大气散射；画面不用于帆板功率计算。

## [0.1.27] - 2026-11-09

### Changes

- 土星环使用经授权的外部径向图像纹理，保留主环边界和卡西尼缝；透明环在不写深度的单独通道绘制，避免透明部分遮挡背景。
- 本地和 Windows/Linux 打包流程携带 PNG 天体资源，纹理来源、许可、原文件哈希与缩放操作已记录。

### Validation

- 环的半径、纹理坐标和透明深度 GPU 回归测试，土星离屏画面检查；完整 `cargo xtask ci` 与版本化本地构建。

### Limitations

- 图像径向映射和环面照明仍为视觉近似；PBR、实际环粒子参数及帆板分析尚未完成。

## [0.1.26] - 2026-11-09

### Changes

- 修复 UTC 与 TAI 的小数秒、历史闰秒往返和无效闰秒验证；无可靠表数据的 1972 年前 UTC 明确报错。
- 修复 J2000/地球自转及 SPICE 时间的 32 秒基准偏差，修正行星自转历元与极轴矩阵顺序；地球固定坐标使用共享参考系链。

### Validation

- 小数秒、真实和无效闰秒、UTC J2000、SPICE 时刻、火星极轴和地球坐标链回归测试；完整 `cargo xtask ci` 与版本化本地构建。

### Limitations

- 解析太阳星历、TDB 近似和截断的行星姿态模型尚未与权威星历测量精度；EOP 缺省值不代表实测。帆板分析和 PBR 仍待实现。

## [0.1.25] - 2026-11-09

### Changes

- 增加同坐标系、同历元的太阳几何方向与入射角计算，拒绝无效或退化向量；三维天体和土星环不再在太阳位置缺失时编造光照方向。
- 记录时间、天体参数、太阳遮挡及 PBR 的现状、来源和后续验证计划。

### Validation

- 几何轴向、平移不变性、非法输入和昼夜半球回归测试；完整 `cargo xtask ci` 与版本化本地构建。

### Limitations

- 默认太阳星历精度尚未独立测量；当前几何函数不含光行时、像差、食或发电模型，不能宣称帆板分析精度。PBR 和实际土星环贴图尚未实现。

## [0.1.24] - 2026-11-09

### Changes

- 新增 Windows 本地构建流程：最终程序文件和目录均带工作区版本号；验证新程序后清理本流程旧版本程序和 Cargo release 缓存，保留用户资源。

### Validation

- 本地构建脚本实跑，核对程序版本、外部资源和旧版本清理；完整 `cargo xtask ci`。

### Limitations

- 直接使用 Cargo 的中间产物仍由 Cargo 命名；其他平台的同等本地构建流程尚未实现。

## [0.1.23] - 2026-11-09

### Changes

- 使用 ArtCraft 同源 Lucide 图标文件替换代码绘制的界面图标；信天翁原图用于窗口、欢迎页和关于窗口。图标和标志作为外部资源加载，Windows 与 Linux 打包脚本单独携带资源和许可。

### Validation

- 图标及信天翁资源读取测试、路径限制测试和原生欢迎页截图；完整 `cargo xtask ci`。

### Limitations

- 浏览器实际资源加载和 macOS 分发包尚未验证；Windows 资源管理器中的可执行文件静态图标尚未设置，运行时窗口使用信天翁标志。

## [0.1.22] - 2026-11-09

### Changes

- 银河鸟瞰用户贴图迁至独立的 `assets/user/milky_way.png`，原生和 Web 使用相同资源目录；不再从项目根目录或程序根目录查找。用户文件保持 Git 忽略，不自动打包。

### Validation

- 原生集成测试验证显式资源目录加载成功、根目录旧路径不再生效；原有图片迁移前后 SHA-256 一致，银河离屏画面已检查，完整 `cargo xtask ci` 通过。

### Limitations

- 用户图片来源与 SPDX 许可仍未确认，不能作为项目可再分发资源；浏览器实际加载仍需验证。

## [0.1.21] - 2026-11-09

### Changes

- 增加土星赤道平面上的 C、B、A 主环和卡西尼缝，按土星姿态旋转并通过统一深度缓冲遮挡；默认视角包含整个主环。环带半径采用 NASA 数据，颜色和透明度为示意。
- 八大行星的解析轨道预览使用相应行星的显示颜色；无内核轨迹时仍明确不可用。

### Validation

- 验证土星环赤道平面、环带边界和默认视角范围，以及行星轨道颜色；原生离屏图像已检查，完整 `cargo xtask ci` 通过。

### Limitations

- 环带尚未模拟细结构、阴影或实测纹理；不影响任务动力学。

## [0.1.20] - 2026-11-09

### Changes

- 天体姿态改为显式可用或不可用：缺少姿态时不再假装单位旋转；固连相机和固定指向传感器报告不可用。
- 对无姿态的球形天体使用纯色轮廓，不绘制带方向的贴图或经纬网；位置跟踪传感器仍使用已解析的位置。

### Validation

- 回归测试先复现土卫六缺失姿态却仍可使用固连相机和方向贴图；修复后验证错误提示、无方向球体、非球形拒绝和传感器行为。
- 渲染目标测试、完整 `cargo xtask ci` 及离屏画面检查通过。

### Limitations

- 多数自然卫星的姿态模型和真实表面贴图仍未实现；本轮不提供或推断姿态数据。

## [0.1.19] - 2026-11-09

### Changes

- 限制 AI 本地 HTTP 测试服务器等待连接的时间，避免客户端未连接时整个自动化质量门无限等待。超时测试现在确认服务端确实收到请求。

### Validation

- 无客户端连接的反例先超时失败，修复后正常结束；AI 测试与完整 `cargo xtask ci` 通过。

### Limitations

- 这是测试夹具的稳定性修复，不改变 AI 默认关闭、授权或网络功能。

## [0.1.18] - 2026-11-09

### Changes

- 删除已无生产调用的旧软件三维地球／行星场景、独立坐标转换、轨道、拾取及球面着色路径；二维地图和统一 GPU 三维继续使用显式状态。
- 删除只供旧三维使用的图元和场景选项，保留统一三维传感器方向所需的共享计算；审计文档同步当前状态。

### Validation

- 保留二维对象、传感器、访问、图像及 PNG 导出测试；新增统一三维相机与地球姿态采用场景 EOP 的检查。
- 渲染和 UI 定向测试通过，二维离屏地图已生成并检查；完整 `cargo xtask ci` 通过。

### Limitations

- SPK 天体轨道采样、跨入口完整状态一致性及来源精度标识仍待验收；移除旧渲染路径不代表整个 P1/P2 阶段完成。

## [0.1.17] - 2026-11-09

### Changes

- 修正三维场景：天体位置取自 SPK 内核时，不再把解析预览轨道显示成内核轨迹；在视图中提示轨道预览不可用。
- 删除独立的旧太阳系软件绘制与拾取入口，将统一三维渲染所需的预览周期保留在该管线内。

### Validation

- 回归测试先复现了内核天体仍出现解析轨道，修复后通过；统一三维测试验证八大行星的标记来自同一世界状态和相机。
- 完整 `cargo xtask ci` 和原生渲染测试已通过。

### Limitations

- 本轮没有实现内核轨道采样；旧的软件三维地球/行星构建器仍需按计划删除，二维地图及统一 GPU 三维管线继续保留。

## [0.1.16] - 2026-11-09

### Changes

- 天体贴图改为从独立资源目录读取，原生安装包分别携带贴图和版权说明；Web 使用同源异步加载并显示等待或错误状态。
- 可选 craft-fonts 改为运行时从外部读取，移除构建期嵌入；保留系统字体和界面框架基础字体回退。
- 删除无法使用的贴图引用及旧的程序生成银河画面；没有表面贴图的天体明确提示不可用。

### Validation

- 渲染测试验证资源名称、缺失、损坏、超限图片及全部声明的贴图；字体测试覆盖有效、无效和越界路径。
- `cargo xtask ci` 全部通过，包含 clippy、测试、WASM、资源和文档门。Windows 本地包可从外部资源渲染，缺失资源明确报错。
- Windows 主程序从 22.10 MiB 降到 20.95 MiB，CLI 从 15.05 MiB 降到 13.80 MiB；33 张外部贴图共 1.22 MiB。数值为本机默认 release 构建，其他平台可能不同。

### Limitations

- 浏览器实际加载流程尚未验证；Web 暂不支持外部 craft-fonts，仍使用框架基础字体。部分小卫星贴图是示意图，不代表实测表面；需要逐项替换为可靠数据。用户银河图不会自动打包。

## [0.1.15] - 2026-11-09

### Changes

- 二维地图、拾取、访问连线及导出改用显式任务状态与太阳状态查询；不再把非地球属主按地球经纬度绘制。
- 删除按固定比例虚构的传感器覆盖扇形与未使用的旧方向地图和旧三维演示；地图显示传感器位置并提示覆盖范围不可用。
- 地面轨迹在日期变更线处分段，缺失样本时不连成误导性轨迹；没有可信周期的 SPK 地面轨迹明确标为不可用。
- 开发/测试构建默认关闭调试信息和增量缓存；发布构建保留默认优化及 panic unwind。新增空间管理与按需调试说明。

### Validation

- 测试覆盖所选 SPK 状态、错误属主、缺失采样、传感器提示和地图接缝；渲染与 UI 目标测试通过，并生成检查二维离屏 PNG。
- 完整 `cargo xtask ci`：567 项通过、7 项忽略，包含 WASM、分层和知识包检查。一次 Windows 干净构建的开发目录为 2.53 GiB、WASM 检查目录为 0.15 GiB；实际大小因工具链及构建变体而异。
- 同一源码比较默认发布配置与体积优化配置；一项轨道传播样本中后者较慢，因此保留默认优化。Windows 默认发布程序运行及离屏渲染通过。

### Limitations

- 真实传感器地面覆盖和 SPK 地面轨迹尚未实现。旧软件三维构建器仍需删除，完整来源/精度和非地球地固分析仍待完成。关闭增量编译可能使重建变慢；发布体积和性能需逐平台实测。

## [0.1.14] - 2026-11-09

### Changes

- 删除旧三维快照入口及其独立传播、自动重基准和对象位置覆盖表；三维调用方必须明确提供任务和属主状态。
- 删除引擎将航天器状态转成 JSON 后再提取位置的场景旁路；损坏的天体内核不再被三维场景静默替换为解析状态，界面和导出会报告错误。

### Validation

- 旧入口的错误重基准先由回归测试复现；迁移后验证属主状态不一致时不会显示错误位置，损坏内核不会静默回退，原有三维及 UI 测试通过。
- 生成并检查三维离屏 PNG，确认清理后场景仍可渲染。
- 完整 `cargo xtask ci`：565 项通过、7 项忽略，包含 WASM、分层和知识包检查。

### Limitations

- 清理尚未结束：旧软件三维构建器和二维地图仍有独立状态计算，后续将先迁移实际二维调用，再删除不再需要的旧路径；这次删除不代表全仓旧问题已清完。

## [0.1.13] - 2026-11-09

### Changes

- 修正非圆轨道把初始真近点角误作平近点角的问题；先转换为偏近点角与平近点角，再按时间传播。
- 开普勒方程迭代保持在根区间内，避免高偏心率时发散；无法表示的轨道参数返回错误。
- 具有直接地心 SPK 状态的自然卫星可作为用户定义轨道的属主；引擎组合内核属主状态和属主相对轨道，无内核时保持明确拒绝。

### Validation

- 用独立圆锥方程验证多个象限、偏心率至 0.999 的初始位置，以及从指定真近点角传播到远心点；核对高偏心率至 0.999999 的开普勒残差和异常输入。角度关系参照 [JPL Mission Planning Guide，第 7 章](https://spsweb.fltops.jpl.nasa.gov/portaldataops/mpg/MPG_Docs/MPG%20Book/Release/Chapter7-OrbitalMechanics.pdf) 第 7-49 至 7-51 式。
- 火卫一合成内核测试比较圆轨道位置/速度、命令、报告和场景属主，并验证缺失内核与地固坐标请求被拒绝。
- 完整 `cargo xtask ci`：564 项通过、7 项忽略，包含 WASM、分层和知识包检查。

### Limitations

- 自然卫星的属主 SPK 目前要求内核图能解析到地心；地固站点与非地球地固访问不在本次范围。示意目录轨道仍不是任务星历；SPK 轨迹线和完整来源/精度标识尚未完成。

## [0.1.12] - 2026-11-09

### Changes

- 地心任务状态按有界天体属主链合成解析与内核状态：上级天体的内核位置、速度会传递到解析行星及其卫星；SPK 航天器可使用这种混合属主状态。
- SPK 状态的 `parentSource` 在这种情况下标为 `mixed`；没有内核时继续使用既有解析状态。

### Validation

- 合成太阳内核在两个历元核对火星、解析卫星和 SPK 卫星的位置、速度及来源标识；属主状态与原有 SPK 测试均通过。
- 完整 `cargo xtask ci`：562 项通过、7 项忽略，包含 WASM、分层和知识包检查。

### Limitations

- 仅合成已有解析状态的属主；缺少任务级解析星历的自然卫星仍不可用，不把目录示意轨道当作任务数据。日心来源统一、完整精度标识和 SPK 轨迹线仍待处理。

## [0.1.11] - 2026-11-09

### Changes

- GUI 三维场景、CLI 和控制通道 PNG 使用引擎任务状态及各采样历元的属主状态；轨迹围绕当前属主绘制，避免重复平移。
- 三维状态解析拒绝错误坐标系、错误属主及场景与任务属主位置不一致；轨迹采样缺失时不跨缺口连线，场景显示不可用提示。

### Validation

- 两个历元比较场景对象与引擎状态；合成移动属主测试核对整条轨迹的采样和坐标转换，并覆盖错误帧、属主及缺失状态。
- 使用 CLI 生成并人工检查离屏三维 PNG。
- 完整 `cargo xtask ci`：561 项通过、7 项忽略，包含 WASM、分层和知识包检查。

### Limitations

- P1 尚未完成：旧场景接口及二维路径仍存在独立计算；间接天体属主、日心状态、来源/精度标识和 SPK 轨迹线仍待统一。属主位置不一致时对象暂不显示并给出提示。

## [0.1.10] - 2026-11-09

### Changes

- 解析轨道的非地球卫星及地面对象在地心 ICRF 状态中使用已加载的属主 SPK 位置和速度；无属主片段时保持现有解析星历，内核读取或数值错误明确返回。

### Validation

- 合成火星内核测试在两个历元核对卫星与地面站的位置和速度，并比较命令输出与场景属主位置；无内核保留解析结果，损坏的属主状态返回错误。
- 完整 `cargo xtask ci`：558 项通过、7 项忽略，包含 WASM、分层和知识包检查。

### Limitations

- 仅覆盖可由内核图直接解析至地心的属主；缺少片段仍使用解析星历，间接目录属主、日心状态、完整来源标识和渲染层统一仍待 P1 验收。

## [0.1.9] - 2026-11-09

### Changes

- 新增内核感知任务状态查询；卫星状态、轨迹、传感器、访问采样和轨道报告可共同使用所选 SPK，并在目标缺失时返回错误。
- 访问和报告接收统一状态解析器，拒绝错误坐标系及非有限值；地固速度转换使用同一历元的位置/速度与坐标变换。
- 地球 SPK 卫星的 `object.state` 支持地心地固参考系；相对属主的 SPK 输出明确标注 ICRF。

### Validation

- 合成 SPK 回归核对命令、11 个报告样本、访问区间、传感器、轨迹、缺失目标、覆盖边界及运动/静止地固速度；错误坐标系和非有限状态被拒绝。
- 完整 `cargo xtask ci`：556 项通过、7 项忽略，包含 WASM、分层和知识包检查。

### Limitations

- 这是 P1 的一部分：渲染层仍有独立传播和重基准；天体身份迁移及完整状态来源/精度标识仍待完成。非地球对象的地固访问、SPK body-fixed 输出及其传感器的日心/太阳系质心状态仍不可用。
- 地固速度采用相对所选状态的 ±0.5 秒线性化坐标变换；合成测试对比容差为 1 mm/s，不代表已经测得全任务精度。

## [0.1.8] - 2026-11-09

### Changes

- 选用 SPK 的卫星及其传感器不再由场景计算静默回退到 TLE/轨道根数；缺少内核感知状态服务时明确返回错误。
- 访问分析和轨道报告不再输出错误来源的结果；报告保留状态失败原因，方便识别 SPK 限制。

### Validation

- 回归测试先复现了错误回退及报告丢失错误原因，再验证卫星、传感器、访问和报告的拒绝行为。
- 完整 `cargo xtask ci`：552 项通过、7 项忽略，包含 WASM、分层和知识包检查。

### Limitations

- 此迭代先阻止错误结果；访问和报告尚未接入可用的 SPK 状态服务。P1 的统一状态服务和身份迁移仍需完成。

## [0.1.7] - 2026-11-09

### Changes

- 完成[设计与路线详细审查](docs/design-review.md)，修正 L0/knowledge 的矛盾依赖合同、M0–M17 状态混写和 JSON/候选 ZIP 容器边界。
- 修复工程保存失败会删除旧工程及误删其它写入者临时文件的路径；进程隔离临时文件，替换失败保留旧数据。
- 修复真实分层检查：覆盖 21 个 workspace 包及普通、开发、构建、target 和改名依赖；未知包和下层 GUI/GPU 违规不能静默漏检。
- 新增 L3 ai-api 契约，engine 移除对 L4 HTTP 实现的依赖；GUI/CLI 注入服务，网络/隐私集成测试迁至 AI 层。直接嵌入 Engine 的 HTTP 调用者须显式注册工厂；默认 mock 不受影响。
- 将真实 WASM 与生成知识/skills 漂移检查纳入 CI；未知或未实现工具返回失败，不再打印帮助后报告成功。STK oracle parity 保持明确不可用。

### Validation

- 分层路径、引擎隐式 HTTP、两条保存数据丢失路径及未知工具的回归先复现失败，再修复；使用本地合成 HTTP 服务验证行为和密钥隐私。
- 完整 `cargo xtask ci`：550 项通过、7 项忽略，包含真实 WASM、知识/skills、分层、文档和日志检查；原生 GUI/CLI 构建通过，版本均为 0.1.7。

### Limitations

- 统一任务状态服务、天体身份兼容迁移和旧三维 API 清理仍按 P1/P2 单独验收；本轮不改变项目格式或数值模型。
- 用户本地贴图、真实 AI 账户、跨平台实机、签名和 STK oracle 测量不包含在本轮交付范围。

## [0.1.6] - 2026-11-09

### Changes

- 确立“先统一基础，再扩展功能”的[全局规划](docs/project-plan.md)：模块职责、状态合同、现存偏差、迁移与淘汰顺序、分阶段验收。
- 统一版本语义：每个已验证内部迭代升 PATCH；阶段验收升 MINOR；大版本验收升 MAJOR。内部升版与外部发布分离。
- 实现 `cargo xtask version bump patch|minor|major`、`version set` 和双语 `changelog --check`，接入现有本地 CI 入口；刷新锁文件失败时恢复原文件。
- 更新文档和仓库规则，取消“不提交 CHANGELOG”和“PATCH 只能修 bug”的冲突规定；旧进度和对标表明确作为待复核设计基线。
- 数学库生成文档检查兼容 Windows CRLF 行尾，并继续拒绝实际目录内容漂移。

### Validation

- 旧 CLI 静默接受错误参数的 3 个回归先失败，再通过；版本递增、溢出、记录缺失/重复/空白/语言漂移、回退与锁文件恢复均有测试。
- `cargo xtask ci`：543 项通过、7 项忽略；render/UI 的 WASM 编译以及原生 GUI/CLI 构建通过。
- 实际 CLI 验证：有效记录通过，无效版本、版本复用和未知日志选项被拒绝；关键规划/版本/日志链接存在性检查通过。

### Limitations

- 全局规划不代表各模块迁移已完成。分层检查漏检、engine→ai 依赖倒置、状态服务未完全收口、WASM/parity/skills 门缺失已列入 P0/P1。
- 中英文记录的版本和日期由工具比较；文字语义、跨平台与正式发布仍需对应验收。

## [0.1.5] - 2026-11-09

### Changes

- 银河总览去除近景天幕，贴图外为黑色；太阳系标记使用太阳色；其它星系与银河内星云分组列出名称。
- 源提交：`85c2b76`。本条为历史补录，非对外发布声明。

### Validation

- 历史交付记录：完整检查 534 项通过、7 项忽略；render/UI WASM 编译、实际窗口与 PNG 验证通过。本轮未逐版本重新 checkout 复跑。

## [0.1.4] - 2026-11-09

### Changes

- 用户本地 `milky_way.png` 取代程序绘制的银河旋臂，保持世界空间平面与统一相机。
- 源提交：`a91946d`。贴图作为本地用户数据使用，未加入仓库或发布包。

### Validation

- 历史交付记录：完整检查 532 项通过、7 项忽略；WASM、窗口和离屏图像验证通过。本条为历史补录，未逐版本复跑。

## [0.1.3] - 2026-11-09

### Changes

- 统一天体导航层级、任务历元、属主状态与深度测试三维管线，GUI 与原生 PNG 使用共同渲染路径。
- 源提交：`1fb75e2`。统一的画面路径尚不等于业务状态服务全部迁入引擎。

### Validation

- git 确认该版本及提交；历史测试与视觉验证参照原交付记录，本次不逐版本复跑。数值精度与跨平台验收未在此追认。

## [0.1.2] - 2026-11-08

### Changes

- 太阳系浏览调整中保留并整合场景/卫星编辑功能。源提交：`10a4dd3`，历史补录。

### Validation

- `git show` 确认 workspace 版本及提交内容；没有在本条补造原始测试结果。

## [0.1.1] - 2026-11-08

### Changes

- 场景/卫星编辑、最近工程和工具本地化迭代。源提交：`d89b0da`，历史补录。

### Validation

- `git show` 确认 workspace 版本及提交内容；没有在本条补造原始测试结果。

## [0.1.0] - 2026-11-08

### Changes

- 初始 workspace、传播/显示/控制通道垂直切片及后续基线开发；该版本下曾包含多次提交，不能视作所有目标已验收。
- 历史范围参考 `dcd2c5b` 至 `5a9d5d6`；这是基线汇总，不是已发布 tag 声明。

### Validation

- git 历史确认版本与实现存在；完整产品验收与 STK 对标精度没有在本次补录中重新测量。
