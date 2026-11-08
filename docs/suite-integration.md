> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** major · **Target:** Ansys STK 13.1.0（2026 R1 基线）

# ArtCraft 套件集成（suite-integration）

STKCraft 是 **ArtCraft / Craft App Suite** 的成员：它向 ArtCraft Launcher 注册自己（catalog、桌面入口、文件类型），只读发现本机已安装的其它 Craft 应用，并在用户显式触发时与它们协作。套件是**邻居，不是依赖**——STKCraft 不编译、不复制其它应用的代码，不自动安装、不自动启动、不后台传递数据。V0.1.0 只做**注册与只读发现**；跨应用调用、共享 `craft-extensions` store 与 Craft Anything 编排属于 **V0.2.0 互联**（见 [roadmap.md](roadmap.md)）。

工时口径：套件注册计入 M16（30–50 agent-hours）；V0.1.0 的 E15 8–12、P8 10–15（V0.2），V0.2 的 E16 14–25、E17 10–18、E19 8–12（[gaps.md](gaps.md)）。V0.1.0 剩余 **1,260–1,950 agent-hours**，全对标剩余 **3,840–5,890**。本文所有协议行为、字段与数字都是 `target` 或 `estimated`；没有在真实 ArtCraft Launcher 上完成注册验收，状态为设计中。

相关文档：分层与 `suite` crate 见 [architecture.md](architecture.md)；版本/app id/产物命名见 [releasing.md](releasing.md) 与 [versioning-and-changelog.md](versioning-and-changelog.md)；字体与品牌色见 [typography-and-style.md](typography-and-style.md)；MCP/控制通道/CLI 的协议细节见 [mcp.md](mcp.md)、[control-protocol.md](control-protocol.md)、[cli.md](cli.md)；知识包收录套件应用见 [knowledge-and-skills.md](knowledge-and-skills.md)。

## 定位与边界

- **注册，不接管。** STKCraft 提供 catalog 字段、桌面入口与文件类型，让 launcher 能发现、显示与启动它；安装、更新、卸载由 launcher 执行，STKCraft 不调用 launcher 的内部安装路径。
- **只读发现。** 读取 launcher catalog 快照与本机安装状态，只用于 UI/AI 解释“本机有哪些 Craft 应用”；不读取其它应用的项目、设置、资料库、token 或日志。
- **用户显式触发。** 启动另一个应用、把文件交给它、向它发请求，都必须由用户在当前界面确认；无自动启动、无后台拉起、无自动安装、无自动更新。
- **社区应用起步。** STKCraft 以社区应用身份进入套件：bundle `io.stkcraft.app`，publisher 为 STKCraft contributors，不自带 ArtCraft 签名；V0.1.0 先完成本地注册与只读发现，是否被 ArtCraft Launcher 官方 catalog 收录由上游决定（`target`，见[STKCraft 的注册](#stkcraft-的注册)）。
- **不共享代码。** 只通过公开协议（OS 文件关联、launcher 命令、各应用自己的 MCP/控制通道/CLI）协作；不链接其它应用，不复制它们的资源与字符串。

## launcher catalog

ArtCraft Launcher 把套件成员表示为 catalog 行。字段与语义如下；下表是 **ArtCraft Launcher 0.16.1** 的 17 行 catalog（17 个应用，含社区应用 SolidCraft），供 STKCraft 的发现与 UI 使用。上游 catalog 是权威，字段随 launcher 版本演进，读取时必须容忍新增可选字段。

| 字段 | 类型 | 说明 |
|---|---|---|
| `id` | string | 机器名：repo、二进制、包与资产主干名（小写 kebab-case） |
| `name` | string | 显示名（CamelCase） |
| `tagline` | string | 一句话用途，英文源语言；UI 按 app id 翻译 |
| `color` | RGB | 品牌色，用于 launcher 卡片表面 |
| `inkLight` / `inkDark` | RGB | 浅色/深色背景上的品牌文字色 |
| `repo` | `owner/repo` | GitHub 仓库；官方应用在 `storytold/` 下 |
| `bundle` | string | bundle/app id；官方默认为 `ai.storyteller.<id>`，社区自带 |
| `formerIds` / `formerNames` | string[] | 资产主干与安装器曾用的旧名 |
| `kind` | enum | `Official` / `Community` |
| `publisher` | string | 卡片署名；官方为 `ArtCraft` |
| `msiPublisher` | string? | Windows 安装器登记的发布者 |
| `formerBundles` | string[] | 旧 Flatpak/bundle id |
| `site` | URL? | 社区应用自己的网站 |
| `macTeam` | string? | macOS Developer ID 团队；缺省表示 launcher 不安装该 dmg |

### 17 个应用（catalog 快照）

| id | 显示名 | tagline（源语言） | 品牌色 | repo | bundle | 类型 / 发布者 |
|---|---|---|---|---|---|---|
| `photocraft` | PhotoCraft | Image editing | `#2F7BF5` | `storytold/photocraft` | `ai.storyteller.photocraft` | Official / ArtCraft |
| `vectorcraft` | VectorCraft | Vector illustration | `#E8573F` | `storytold/vectorcraft` | `ai.storyteller.vectorcraft` | Official / ArtCraft |
| `filmcraft` | FilmCraft | Video editing, color and sound | `#8B5CF6` | `storytold/filmcraft` | `ai.storyteller.filmcraft` | Official / ArtCraft |
| `lightcraft` | LightCraft | Photo library and raw development | `#F2A516` | `storytold/lightcraft` | `ai.storyteller.lightcraft` | Official / ArtCraft |
| `pdfcraft` | PdfCraft | Reading, organizing and protecting PDFs | `#E8204F` | `storytold/pdfcraft` | `ai.storyteller.pdfcraft` | Official / ArtCraft |
| `effectcraft` | EffectCraft | Motion graphics and visual effects | `#E0368F` | `storytold/effectcraft` | `ai.storyteller.effectcraft` | Official / ArtCraft |
| `designcraft` | DesignCraft | Page layout and publishing | `#7BB51C` | `storytold/designcraft` | `ai.storyteller.designcraft` | Official / ArtCraft |
| `figcraft` | FigCraft | Interface design and prototyping | `#02DA96` | `storytold/figcraft` | `ai.storyteller.figcraft` | Official / ArtCraft |
| `wordcraft` | WordCraft | Writing and document design | `#3F5FE0` | `storytold/wordcraft` | `ai.storyteller.wordcraft` | Official / ArtCraft |
| `soundcraft` | SoundCraft | Recording, editing and mixing audio | `#1FA5C9` | `storytold/soundcraft` | `ai.storyteller.soundcraft` | Official / ArtCraft |
| `deckcraft` | DeckCraft | Presentations and slide shows | `#F07A1E` | `storytold/deckcraft` | `ai.storyteller.deckcraft` | Official / ArtCraft |
| `cadcraft` | CADCraft | Computer-aided design and drafting | `#3EA6E8` | `storytold/cadcraft` | `ai.storyteller.cadcraft` | Official / ArtCraft |
| `gridcraft` | GridCraft | Spreadsheets and data | `#1F9D55` | `storytold/gridcraft` | `ai.storyteller.gridcraft` | Official / ArtCraft |
| `texturecraft` | TextureCraft | 3D texture painting | `#C2672B` | `storytold/texturecraft` | `ai.storyteller.texturecraft` | Official / ArtCraft |
| `materialcraft` | MaterialCraft | Procedural material design | `#178A9C` | `storytold/materialcraft` | `ai.storyteller.materialcraft` | Official / ArtCraft |
| `craft-anything` | Craft Anything | Find out how any software works, then craft your own | `#4E7BFB` | `storytold/craft-anything` | `ai.storyteller.craft-anything` | Official / ArtCraft |
| `solidcraft` | SolidCraft | Parametric 3D CAD | `#46A1FB` | `tangency-labs/solidcraft` | `io.tangencylabs.solidcraft` | Community / Tangency Labs |

说明：PdfCraft 的 `formerIds` 为 `printcraft`、`formerNames` 为 `PrintCraft`（0.2.1 前）；SolidCraft 的 `formerBundles` 为 `ai.storyteller.solidcraft`、`ai.storyteller.solvecraft`，`msiPublisher` 为 SolidCraft contributors，站点 `https://solidcraft.io`。ArtCraft Launcher 自身也是一行 catalog（`artcraft-launcher`、bundle `ai.storyteller.artcraft-launcher`、品牌色 `#0B0B0C`），但不属于这 17 个应用。catalog 的 `formerIds`/`formerNames`/`formerBundles` 是安装探测与启动兼容的关键，不能省略。

## launcher 后端命令

Launcher 的 UI 与后端通过命令/事件协议通信；下表是后端命令的语义（V0.1.0 设计基线，供 STKCraft 理解“用户可以在 launcher 里对我做什么”，不是 STKCraft 的 API）。

| 命令 | 参数 | 行为 | STKCraft 的影响 |
|---|---|---|---|
| `CheckForUpdates` | `force: bool` | 查询各应用最新 release；`force` 跳过新鲜度窗口 | 无直接作用；STKCraft 不轮询 launcher |
| `Detect` | — | 重新扫描已安装副本与暂停的下载 | 决定 launcher 是否显示“已安装/可更新” |
| `ListVersions` | `app: id` | 取可用版本列表（不安装） | 无直接作用 |
| `Install` | `app: id` | 安装或更新到最新 release | 由用户触发；STKCraft 不调用 |
| `Replace` | `app: id`, `path` | 覆盖 `Occupied` 报告过的路径 | 由用户确认；不静默覆盖用户文件 |
| `Uninstall` | `app: id` | 卸载 launcher 安装的副本 | 由用户触发；不删除用户数据 |
| `Launch` | `app: id`, `args: string[]` | 启动已安装应用，参数原样传给 argv | STKCraft 作为被启动方接收文件参数 |
| `Reveal` | `app: id` | 在文件管理器中显示安装位置 | 无直接作用 |
| `Pause` | `app: id` | 暂停下载，保留已下载部分 | 无直接作用 |
| `Cancel` | `app: id` | 停止下载或丢弃暂停/失败残留 | 无直接作用 |
| `UpdateLauncher` | — | 下载新版 launcher、替换并重启 | 与 STKCraft 版本无关 |

补充命令：`FetchScreenshots{app}` 取详情页图片（仅 JPEG、有大小上限、不执行）；`Configure(options)` 设置安装位置、包格式、版本轨道（stable/nightly/pinned）、是否提供预发布。事件包括 `Latest`、`Detected`、`Versions`、`Progress`、`Paused`、`ReadyToInstall`、`Installable`、`Occupied`、`JobFinished`、`LauncherUpdate`、`LauncherRestarting`、`Notices`、`CheckStarted/CheckFinished`、`Screenshot`。STKCraft 只需要理解 `Launch`、`Detected`、`Installable`/`Occupied` 的语义与安全含义，不实现该协议。

**安装位置探测（launcher 侧，供对照）。** Windows 读 HKCU/HKLM 的 Uninstall 记录、`InstallDir`/安装目录注册键与 `--version` 输出；macOS 找 `/Applications` 与 `~/Applications` 的 `.app`，校验 bundle id 与 `<App>Version`；Linux 识别 AppImage 生成的 `<data>/applications/<bundle>.desktop`（`StartupWMClass`）、Flatpak app id 与系统包；FreeBSD 识别 tarball 解包目录。探测只读，不执行安装器；版本解析容忍机器名、显示名与旧 id（如 `printcraft`）。

## 桌面入口与文件关联

Launcher 自己不打开文档，文件关联由各应用在打包时注册。STKCraft 必须在四平台声明一致的应用标识与文件类型：

| 项 | 取值（target） | 说明 |
|---|---|---|
| bundle / app id | `io.stkcraft.app` | 社区应用自带；桌面文件、AppStream、Windows AppUserModelID、macOS CFBundleIdentifier 一致 |
| 可执行文件 | `stkcraft`（GUI）、`stkcraft-cli`（CLI） | 小写；launcher 的 `Launch` 启动 GUI |
| Linux 桌面文件 | `io.stkcraft.app.desktop` | `Exec=stkcraft %F`、`TryExec=stkcraft`、`StartupWMClass=io.stkcraft.app`、`Categories=Science;Engineering;Astronomy;`、`MimeType=` 见下表 |
| macOS bundle | `STKCraft.app` | `CFBundleIdentifier=io.stkcraft.app`；`CFBundleDocumentTypes` 与 `UTExportedTypeDeclarations` 声明 `.stkcraft`；`LSHandlerRank=Alternate` 仅用于导入型扩展名 |
| Windows MSI | 固定 `UpgradeCode`，每用户默认、可选全机 | ProgId `STKCraft.Project` 关联 `.stkcraft`；`.tle`/`.oem`/`.sc` 只进 OpenWithProgids，不抢占默认 |
| AppStream | `io.stkcraft.app.metainfo.xml` | 名称、摘要、许可、截图；不复制其它应用元数据 |

| 扩展名 | MIME / UTI（target） | 关联级别 | 说明 |
|---|---|---|---|
| `.stkcraft` | `application/x-stkcraft`；UTI `io.stkcraft.project` | 默认（自有格式） | ZIP 容器；打开即 `scenario.open` |
| `.tle` | `text/x-tle`（待核实） | 打开方式（非默认） | 只读导入，不抢占其它工具的默认关联 |
| `.oem` | `text/x-ccsds-oem`（待核实） | 打开方式（非默认） | CCSDS OEM；不复制标准正文 |
| `.sc` | `application/x-stk-sc`（待核实） | 打开方式（非默认） | STK 场景目录的入口文件；V0.1.0 只读导入且逐项报告 |

MIME 名称是项目声明，发布前需按 freedesktop/IANA 约定复核并在 shared-mime-info 包中登记（`target`）；UTI 以 `io.stkcraft.` 前缀避免与其它应用冲突。`.sc` 的打开必须识别其所在场景目录，失败干净报错，不写回。

## STKCraft 的注册

### catalog 行（提交给 ArtCraft Launcher）

| 字段 | 建议值 | 标注 |
|---|---|---|
| `id` | `stkcraft` | 机器名，稳定 |
| `name` | `STKCraft` | 显示名 |
| `tagline` | `Space mission analysis and astrodynamics` | 英文源语言；中文按 app id 翻译 |
| `color` | `#0B6F88` | **target**：取自项目 README 徽章主色，注册前由 owner 确认并做对比度校验 |
| `inkLight` / `inkDark` | `#08566B` / `#5BC8E8` | **target**：同上，需满足 4.5:1 正文对比度 |
| `repo` | `stkcraft/stkcraft`（暂定） | **待核实**：社区应用应由非 ArtCraft 官方账号承载；最终仓库地址由 owner 决定 |
| `bundle` | `io.stkcraft.app` | 固定；社区应用自带 |
| `formerIds` / `formerNames` | 空 | 无旧名 |
| `kind` | `Community` | 社区起步 |
| `publisher` | `STKCraft contributors` | 与 NOTICE 一致 |
| `msiPublisher` | `STKCraft contributors` | **target**：与 WiX 发布者一致 |
| `site` | 待定 | 社区应用站点；未定前用仓库地址 |
| `macTeam` | 无（暂） | V0.1.0 无 Apple Developer ID；launcher 不安装 dmg，只启动已存在的副本 |

**注册动作不是自我声明。** STKCraft 只能提供字段、图标与打包产物，并向上游提交 catalog 行；被 ArtCraft Launcher 收录、下载源与签名校验由上游按社区应用规则审核。上游接受前，V0.1.0 的验收只覆盖：本地桌面入口、文件类型注册、安装探测与“自测 catalog 快照”渲染，不宣称已出现在真实 launcher 中（`target`）。

### 启动语义（`Launch{app,args}` 的被启动方）

- launcher 启动 `stkcraft` 时把 `args` 原样传给 argv；STKCraft 接受 `stkcraft [PATH]`、`stkcraft --new`、`stkcraft --open PATH`，以及 `--version` 打印 `stkcraft <version>`。
- 文件参数按扩展名分派：`.stkcraft` → `scenario.open`；`.tle`/`.oem`/`.sc` → 只读导入并给出保真/警告报告，不写回源文件。
- 同一项目文件的并发写由 CLI 的 OS 文件锁保护（见 [cli.md](cli.md)）；launcher 重复启动同一文件时，后启动的实例等待或给出可读错误，不损坏文件。
- 参数只作为 argv 与已注册命令的参数处理，绝不拼进 shell；未知参数、超长参数、非 UTF-8 路径返回可读错误。
- 没有自动保存、没有自动打开最近文件、没有“启动即联网”；启动路径与手动双击一致。

### 只读发现

STKCraft 的 UI 与知识包可以显示“本机安装了哪些 Craft 应用及其版本”，实现方式限定为：

1. **catalog 快照。** 构建期或发布期从 ArtCraft 公开 catalog 生成 `suite/catalog.json`（schemaVersion、生成时间、17 行字段、来源哈希），随二进制分发；不运行时抓取网络。
2. **安装探测。** 只读检查各平台标准位置与标识（bundle id、Uninstall 记录、desktop 文件、AppStream id），不读取应用数据目录。
3. **版本与状态。** 能读到版本就显示；读不到标 `unknown`，不猜。
4. **不写回。** 发现结果只读、只展示、只进入知识包 `suite.apps` 段；不修改 launcher、不修改其它应用。

发现失败（catalog 缺失、字段未知、版本不可读）时降级为“未发现”，并在诊断中说明原因；不阻断 STKCraft 的任何计算功能。

## 跨应用调用

### V0.1.0：注册与只读发现

- 用户可以在 launcher 中启动 STKCraft，或双击 `.stkcraft` 由 OS 关联启动；STKCraft 不主动启动其它应用。
- STKCraft 可显示“本机套件”列表与各应用版本，供用户参考；列表只读。
- 任何跨应用动作（打开、传文件、发请求）在 V0.1.0 一律由用户通过 OS/launcher 完成，STKCraft 不代劳。

### V0.2.0：显式互联

| 方向 | 通道 | 前置条件 | 数据边界 |
|---|---|---|---|
| STKCraft → 其它应用（启动） | OS 文件关联 / launcher `Launch{app,args}`（由用户点击） | 用户在当前界面确认；目标已安装 | 只传用户选定的文件路径；不传场景内部数据 |
| STKCraft → 其它应用（驱动） | 目标应用的 MCP server 或控制通道或 CLI | 用户显式选择“发送到…”并确认；目标应用自己的 token/consent | 只发用户确认的请求与文件；不缓存对方 token |
| 其它应用 → STKCraft（启动） | OS 关联 / launcher `Launch` | 用户点击；STKCraft 已安装 | 接收文件路径或启动参数 |
| 其它应用 → STKCraft（驱动） | STKCraft MCP / 控制通道 / CLI | STKCraft 自己的 token（控制通道）与 AI consent（若用 AI）；用户确认操作 | 对方只能读自己请求范围；STKCraft 不推送场景 |
| AI 建议跨应用动作 | 仅生成建议（app id + command + params） | 用户确认；AI 不直接调用 | 引用套件 catalog 与目标 skill；不自动执行 |

**token 与 consent。** 控制通道 token 由目标应用生成并在其 settings 目录以属主可读文件保存（STKCraft 为 `control-token-<port>.txt`，见 [control-protocol.md](control-protocol.md)）；STKCraft 不保存、不转发、不记录其它应用的 token，仅在用户本次操作内读取。AI 与资料库的 consent 按各自应用独立判断；STKCraft 不替目标应用同意，也不把用户资料库内容传给目标应用。

**允许的触发点。** 用户在 STKCraft 中显式选择“在 <App> 中打开”（目标为已安装应用）、在 launcher 中点击启动、在 OS 中双击关联文件、在 AI 面板点击“确认执行”一个已校验的跨应用建议。**禁止：** 自动启动、后台拉起、开机自启、定时调用、批量遍历应用、静默安装/更新、把 token 写进项目或日志、把场景/资料数据默认发给其它应用。

### 能力描述与协商（V0.2.0）

每个应用在安装目录提供一个只读的套件描述（文件名暂定 `craft-app.json`，`target`）：`id`、`version`、`bundle`、`suiteApiVersion`、`capabilities[]`（如 `mcp`、`control`、`cli`、`fileTypes`、`launchArgs`）、`mcpCommand`、`controlProtocolVersion`、`consentRequired`。STKCraft 读取时只接受已知字段，未知字段忽略；`suiteApiVersion` 不兼容时提示“需更新应用”，不尝试猜测行为。描述文件缺失时退回 catalog + OS 探测，只支持启动与文件关联，不支持驱动。

## 共享 craft-libs 与 craft-extensions

### craft-libs（共享 Rust 库）

STKCraft 只通过 crates 依赖使用共享库，不复制源码；新增依赖仍走许可白名单与 ADR 评审。V0.1.0 已相关的库：

| crate | 用途 | STKCraft 使用方式 | 状态 |
|---|---|---|---|
| `craft-pdf` | 资料库 PDF 文本层抽取 | `standards` crate | 已计划（C13） |
| `craft-ai-core` | AI provider/consent 契约 | `ai` crate | 已计划（C14） |
| `craft-i18n` | 翻译目录与回退 | `ui-egui` | 已计划 |
| `craft-atomic` | 崩溃安全原子写 | 项目保存、导出 | V0.1.0 target |
| `craft-dialogs` | 非阻塞原生文件/消息对话框 | UI 文件打开/保存 | V0.1.0 target |
| `craft-fonts-build` | `CRAFT_FONTS_DIR` 字体嵌入 | UI 构建脚本 | V0.1.0 target（见 [typography-and-style.md](typography-and-style.md)） |
| `craft-platform` | 平台外观/下载归属 | UI/自动化 | V0.2.0 评估 |
| `craft-settings` | 设置存储与迁移 | 应用设置 | V0.2.0 评估 |

### craft-extensions store（V0.2.0）

`craft-extensions` 是套件共享的扩展 store：**主题（theme）、插件（plug-in）、资源（resource）**，launcher 是浏览器，各应用读同一 store。规则：

- **按来源分级（trust tier）：** First party（Craft 组织构建发布）→ 接受；From a file（用户自己的文件）→ 接受但给出明确警告；Reviewed third party（外部发布者）→ **默认拒绝**，位于 `third-party` cargo feature 之后，发布构建不启用，且有测试防止它变成默认。
- **按种类限制：** 主题是纯 JSON 调色板与逐应用颜色覆盖，不含代码；插件是单个 WebAssembly 模块，版本 1 无 host import（无文件、网络、时钟、随机数），受内存/指令/时间上限；资源是应用已支持的格式（色板、LUT、笔刷），由应用原有导入器解析。
- **安装与校验：** 归档解包有条目数/大小/压缩比上限，拒绝路径逃逸、链接与加密条目；包必须与 manifest 逐文件 SHA-256 一致；主题安装与加载时都做对比度检查；包不能自报 trust tier，由宿主按来源分配。
- **STKCraft 的范围：** V0.2.0 **只读消费主题与资源**（调色板 token 映射、色板/纹理类资源），不加载插件、不下载、不写入 store；注册第三方来源关闭。主题映射必须落到 `theme::Tokens` 的命名 token，不允许任意颜色注入；对比度不达标时拒绝该主题并回退默认主题。
- **用户数据。** store 内不存放 STKCraft 的场景、资料库、AI 会话或 token；卸载扩展不影响项目文件。

## Craft Anything 编排与“每个 app 一个 skill”

- **Craft Anything** 是套件的观察—重建工具，走 MCP/CLI；它可以把 STKCraft 当作被观察应用，也可以由用户驱动 STKCraft 的 CLI/MCP。STKCraft 为此提供只读的 `stkcraft-cli` 命令与 MCP server，不提供“被远程安装/更新”的入口。
- **AI 把每个 app 当 skill。** 套件 catalog 提供 app id/名称/tagline/能力；每个应用提供自己的 skill 描述（STKCraft 是 knowledge pack 的 `skill.*` 与 `suite.apps`）；AI 先读系统知识包与套件 catalog，再回答“哪个应用能打开这个文件/做这件事”，并生成**建议**。
- **只建议不执行。** 跨应用建议必须带 app id、命令/参数、理由与引用；用户确认后才由 STKCraft 或 launcher 执行。AI 不得自行启动应用、安装扩展、传递文件或读取其它应用数据。
- **编排边界。** 批量/自动编排（如“把这个场景导出后交给另一个应用”）属于用户显式操作序列；V0.2.0 不提供无人值守的跨应用流水线。Craft Anything 的 clean-room 观察不改变 STKCraft 的净室规则：不读取、不复制 STK 安装内容。

## 版本兼容与能力协商

| 对象 | 版本来源 | 不兼容时 |
|---|---|---|
| launcher catalog schema | catalog `schemaVersion`（`target`） | 忽略未知字段；缺少必需字段的 app 行标 `unsupported`，不显示可启动按钮 |
| launcher 命令/事件协议 | launcher 版本 | STKCraft 不实现该协议；只依赖 `Launch` 的用户可见语义 |
| 套件描述 `craft-app.json` | `suiteApiVersion` | 提示更新应用；退回 catalog + OS 探测（启动/关联仍可用） |
| 目标应用 MCP/控制协议 | 目标应用自己声明 | 连接失败/版本不符时给出可读错误；不回退到猜测的旧协议 |
| STKCraft 自身版本 | `[workspace.package] version` | launcher 只显示版本；不根据版本推断能力 |
| 文件格式 | `.stkcraft` schemaVersion | 高于当前版本拒绝打开；低于则迁移 |

**协商原则：** 只声明自己支持的能力，不假定其它应用的行为；宁可显示“不支持”，不静默降级成错误动作。STKCraft 的版本、bundle、app id、文件类型写入发布产物与套件描述，launcher 与其它应用据此判断，不读取 STKCraft 内部文件。

## 安全边界

| 威胁 | 缓解 |
|---|---|
| 其它应用/launcher 伪造身份或路径 | 只信任 OS 启动的 argv 与已注册 bundle id；不执行未知路径；签名/团队校验由 launcher 负责，STKCraft 不自行安装 |
| 自动启动/后台拉起 | 所有跨应用动作必须由用户在当前界面触发；无守护进程、无开机自启、无轮询 |
| token 泄漏 | 只读目标应用自己的 token 文件，本次操作后丢弃；不写日志、不写项目、不发给 AI |
| 数据外泄 | 用户显式选择文件/请求；资料库与场景默认不发送；AI consent 独立且可撤销 |
| 命令注入 | 参数以 argv/JSON 传递，不拼 shell；路径做规范化与越界检查 |
| 恶意扩展 | 第三方默认关闭；主题纯数据且做对比度检查；插件无 host import；STKCraft V0.2 不加载插件 |
| 不可信输入 | 套件 catalog/描述/文件路径均视为敌意数据：字段长度、数量、路径与版本格式全校验；失败干净报错 |
| 静默更新/安装 | STKCraft 不调用 launcher 的 Install/Replace/Uninstall；不自动下载、不自动更新 |

## V0.1.0 与 V0.2.0 的范围

| 项 | V0.1.0（注册与只读发现） | V0.2.0（互联） | 估计（agent-hours） |
|---|---|---|---:|
| catalog 行/桌面入口/文件类型注册 | 完成本地四平台注册与自测快照；向上游提交 | 跟随 launcher 字段演进 | E15 8–12；P8 10–15（含安装探测，V0.2） |
| 只读发现 | catalog 快照 + OS 安装探测 + 知识包 `suite.apps` | 增加套件描述读取与版本协商 | 含在 E15 |
| 跨应用调用 | 不做（只由用户经 OS/launcher 操作） | `Launch{app,args}`、MCP/控制通道/CLI 互调、token/consent | E16 14–25 |
| craft-libs | 只列依赖计划，不新增 | 按需接入 atomic/dialogs/fonts 等 | 计入各 crate |
| craft-extensions store | 不接入 | 只读主题/资源，第三方关闭 | E19 8–12 |
| Craft Anything 编排 | 不接入 | 用户显式驱动的观察/重建与跨应用建议 | E17 10–18 |
| 文档与验收 | 本文 + 门禁第 8 条套件部分 | 互联验收与安全评审 | 含在 M16 30–50 |

## 验收标准（target）

1. 四平台安装包声明一致的 `io.stkcraft.app`、桌面入口、`.stkcraft` 默认关联与三种导入扩展名的打开方式。
2. `.stkcraft` 双击打开成功；`.tle`/`.oem`/`.sc` 打开为只读导入并给出报告，失败不崩溃、不写回。
3. launcher 的 `Launch{app,args}` 能把文件路径传给 STKCraft 并正确分派；参数非法时干净报错。
4. `--version` 输出 `stkcraft <version>`，版本与 workspace 唯一来源一致。
5. 只读发现能列出本机已安装 Craft 应用与版本；catalog 缺失/字段未知时降级为“未发现”，不崩溃。
6. 不存在自动安装、自动启动、后台拉起、静默更新的代码路径；安全测试覆盖“未确认不执行”。
7. 跨应用建议必须通过 schema 校验并由用户确认；AI 不直接调用其它应用。
8. craft-extensions 第三方来源在发布构建中不可用；主题对比度检查与回退生效（V0.2.0）。
9. 8 条 V0.1.0 验收门中的第 8 条（launcher catalog/桌面入口/文件类型注册）通过；未上游收录时如实标注。

## 与其它文档的关系

- [architecture.md](architecture.md)：`suite` crate（L4）、C19 能力与分层；本文是该能力的设计细节。
- [releasing.md](releasing.md) / [versioning-and-changelog.md](versioning-and-changelog.md)：app id、产物命名、版本唯一来源；套件注册是发布门的一部分。
- [typography-and-style.md](typography-and-style.md)：app 品牌色、theme tokens、图标与字体规则。
- [mcp.md](mcp.md) / [control-protocol.md](control-protocol.md) / [cli.md](cli.md)：被调用的接口、token 与错误码；本文只定义跨应用边界。
- [knowledge-and-skills.md](knowledge-and-skills.md)：`suite.apps` 进入知识包，AI 据此回答套件问题。
- [gaps.md](gaps.md)：E15/E16/E17/E19/P8 的工时与目标版本；本文数字与之一致。

## Revision history

| 日期 | 变更 | 摘要 |
|---|---|---|
| 2026-11-08 | major | 初版：套件定位与安全边界、launcher catalog 字段与 17 应用快照、后端命令/事件/安装探测、桌面入口与 MIME/UTI、STKCraft 注册与启动语义、只读发现、V0.2 跨应用调用与 token/consent、craft-libs/craft-extensions、Craft Anything 与每 app skill、版本兼容、安全与 V0.1.0/V0.2 范围及验收 |
