> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** major · **Target:** Ansys STK 13.1.0（2026 R1 基线）

# 版本控制与变更记录（Versioning & Changelog）

本文件是 STKCraft 版本号、发布标识、变更记录与发布说明的规则源，按 ArtCraft 套件的统一版本规则编写。三条结论先放在前面：**版本只有一个来源**；**仓库不提交 `CHANGELOG.md`**；**每次发布的说明由已合并的 PR 与 parity 变更生成**。目的不是省事，而是让版本号、发布说明与代码始终对应同一个 commit 与 tag，避免维护一份会漂移的累积记录。

当前实现状态（2026-11-08）：根 [Cargo.toml](../Cargo.toml) 的 `[workspace.package] version` 已存在，值为 `0.1.0`，`cargo xtask version` 已可打印版本；`cargo xtask version set`、`cargo xtask release-notes`、`cargo xtask docs`、`cargo xtask progress`、`release` 发布流程与发布工作流仍是 **target**，随 M15/M16 交付。本文因此同时写“规则”与“当前状态”，未实现的能力不写成已可用。发布操作、签名与检查表见 [releasing.md](releasing.md)；文档、字体与代码格式见 [typography-and-style.md](typography-and-style.md)；套件注册与文件关联见 [suite-integration.md](suite-integration.md)；中英文文档规则见 [documentation.md](documentation.md)。

## 当前状态与交付范围

| 事项 | 当前 | 目标 | 里程碑 |
|---|---|---|---|
| 版本唯一来源 | 已实现：根 `Cargo.toml` 的 `[workspace.package] version = "0.1.0"` | 所有 crate 继承；`cargo xtask version` 打印；`version set` 修改 | M0 / M16 |
| 发布触发 | 无发布工作流、无 GitHub Release | push `release` → 全平台签名产物 → draft GitHub Release | M16 |
| 预发布 | 无 | `X.Y.Z-rc.N` + `workflow_dispatch` | M16 |
| 发布说明 | 无生成器 | 合并 PR + parity delta 生成骨架，人工核对 | M16 |
| `CHANGELOG.md` | 不存在 | **保持不存在**，任何版本都不新建 | 永久 |
| 文档检查 | 无 `cargo xtask docs` | 中英两套齐全、状态行/修订历史同步 | M15 |
| parity delta | 无 | `git diff v<prev> v<this> -- docs/parity-checklist.md` | M16 |

## 版本唯一来源

- 唯一来源是根 [Cargo.toml](../Cargo.toml) 的 `[workspace.package] version`。所有 workspace crate 用 `version.workspace = true` 继承，不在各自 manifest 里写版本；`Cargo.lock` 由 Cargo 同步，禁止手改。
- `cargo xtask version` 读取并打印当前版本，脚本、CI 与发布流程只调用它，不解析文档、不解析打包脚本。`cargo xtask version set X.Y.Z[-pre]`（target）在一次可审查的提交里修改根 manifest、刷新锁文件、检查没有遗留的版本字面量，并打印旧值与新值。
- 版本被谁读取：About 窗口、GUI 与 CLI 的 `--version`、安装器元数据、tag 与 Release 名、控制通道 `server.info` 的 `appVersion`、MCP `serverInfo.version`。这些位置都不复制版本号。
- 构建信息与应用版本分离：发布构建嵌入 `STKCRAFT_BUILD_SHA` 与 `STKCRAFT_BUILD_DATE`，About 显示“版本 + commit + 日期”，例如 `0.1.0 (commit abcdef0, 2026-11-08)`；构建元数据不进入 SemVer 字段，也不写成 `0.1.0+sha` 之类的包版本。
- 禁止：在打包脚本、工作流、README 徽章或文档正文另写当前版本；给单个 crate 独立版本（mathlib 公开库的独立版本是显式例外，见下文）；在 `version set` 之外手改版本；在 tag 已发布后改版本号。
- 版本 bump 必须单独一个 PR，PR 描述写目标版本、变更分类与发布门准备情况；不在功能 PR 里顺手升版本。

## 版本号语义

采用 SemVer 的 0.x 形式，规则如下：

| 段 | 规则 |
|---|---|
| `MAJOR` | 固定为 `0`，直到 V1.0.0；表示 CLI、控制通道、MCP 与文件格式尚未冻结 |
| `MINOR` | 新增能力或范围（0.1 → 0.2 → …）；允许不向后兼容的接口变更，但必须在发布说明写升级注意 |
| `PATCH` | 缺陷修复与安全修复；不改变项目 schema、命令行接口或协议字段 |
| `-rc.N` | 预发布，仅供验证；N 从 1 开始，每次重建递增；不得复用；正式版去掉后缀 |

- **V0.1.0 的定义**以 [roadmap.md](roadmap.md#v010-核心系统验收门) 为准：核心系统、CCSDS 全族、NAIF/SPICE 内核、用户资料库、DeepSeek、mathlib 与知识包、STK `.sc` 只读导入、时间政策、英文正式文档、版本/字体/格式、套件注册与形式化层；9 条验收门全部通过才算发布候选。
- **0.x 不承诺稳定接口**，只承诺“新版本能打开旧版本项目”；V1.0.0 起按 SemVer 严格执行。版本阶梯（V0.2.0–V1.0.0）与增量估计见 [roadmap.md](roadmap.md)，本文不重复数字。
- **版本号永不重用**：不删除、不移动已发布的 tag；不为修一个构建问题重发同一版本。RC 被废弃就升 `rc.N`，正式版被撤回就发新的 PATCH，并保留原 Release 与撤回说明。
- 文档中的 `Target: Ansys STK 13.1.0（2026 R1 基线）` 是**对标基线**，不是 STK 版本号，也不是 STKCraft 版本号；两者独立演进。

## 发布流程：main → release → draft

1. 功能与修复只通过 PR 合入 `main`；`cargo xtask ci` 全绿后才进入发布候选。
2. 发布经理创建版本 bump PR：`cargo xtask version set X.Y.Z`（RC 为 `X.Y.Z-rc.N`），PR 写目标版本、release notes 分类摘要、文档/字体/套件检查状态；review 后合并。
3. 等 `main` 的 CI 全绿，把 `main` **快进**到 `release` 分支并推送。`release` 是受保护分支，只接受快进，不直接提交、不对其开功能 PR。
4. 推送触发 release 工作流：构建全平台产物、签名/公证、生成 `SHA256SUMS.txt`、创建或更新 **draft** GitHub Release（名称为 `STKCraft v<version>`，tag 为 `v<version>`，指向该 commit），并生成 release notes 骨架。
5. 发布经理核对产物、校验和、签名状态与 release notes，编辑 draft；确认后**人工 publish**。agent 不创建 tag、不创建 Release、不执行 publish。
6. RC：在 `release` 上 `workflow_dispatch` 发布工作流，带 `version` 输入 `X.Y.Z-rc.N`；产物照常构建与签名，draft 标为 pre-release；需要重建就递增 N。RC 不进入稳定更新通道，不替代正式版。
7. 非 `release` 分支的 dispatch 是 dry run：只构建未签名产物，不创建 draft、不打 tag；run id 记录在发布讨论里。
8. 构建失败就向前修复：代码修复走新的 RC 或 PATCH；已 publish 的 tag 与资产不可改写，只能发新版本并写撤回说明。
9. 发布门：9 条验收门、中英文文档、字体 manifest、套件注册、签名密钥与 release notes 生成检查全部满足；详细步骤见 [releasing.md](releasing.md)。

## 发布产物、校验和与签名

产物命名统一为 `<app>-<version>-<platform>-<arch>.<ext>`，写入 `dist/release/`；app、platform、arch 只用小写标识符，版本含 `-rc.N` 时原样保留在文件名里。

| 平台 | 架构 | 产物示例 |
|---|---|---|
| Windows | x64 / arm64 | `stkcraft-0.1.0-windows-x64.msi`、`stkcraft-0.1.0-windows-arm64.zip` |
| macOS | universal | `stkcraft-0.1.0-macos-universal.dmg`、CLI 另附 `stkcraft-cli-0.1.0-macos-universal.zip` |
| Linux | x86_64 / aarch64 | `stkcraft-0.1.0-linux-x86_64.AppImage`、`.deb`、`.rpm`、`.tar.gz`、`.flatpak` |
| FreeBSD | x86_64 | `stkcraft-0.1.0-freebsd-x86_64.pkg` |
| Web | wasm32 | `stkcraft-web-0.1.0.zip`（Web 是独立静态站点，文件名不套 platform/arch 段） |

- 每个 Release 附一个 `SHA256SUMS.txt`，只覆盖发布产物，不覆盖源码、测试语料、规范库或内核。校验方式：Linux/macOS 用 `sha256sum -c SHA256SUMS.txt`，Windows 用 `Get-FileHash` 或 `certutil -hashfile`；命令写进 release notes 的 Signing 节。
- `SHA256SUMS.txt` 是 Release 资产，不放进安装包内部（放进去会形成校验和自指）。
- 签名状态按平台写清：macOS 用 Developer ID 签名、公证并 staple；Windows 用 Azure Trusted Signing 或 owner 提供的证书；Linux、FreeBSD、Web 不做代码签名，完整性由 SHA256 与 HTTPS 保证。**未签名的 Windows/macOS 包不得发布**，缺失签名的构建在 release notes 里明确标注。
- 产物内容只含程序、运行时资源、许可与声明文件；不含 CCSDS 规范库 PDF、SPICE 内核二进制、用户资料/索引、模型权重或 API key；仓库不放字体文件，字体由 `CRAFT_FONTS_DIR` 在构建期嵌入，许可证随包复制。
- 可复现记录：tag 指向的 commit、Rust 工具链版本、`Cargo.lock` 哈希、字体 manifest 哈希与所用 craft-fonts commit 写入 release notes；二进制启动时能打印同一 commit。

## 应用标识、WiX UpgradeCode 与文件类型注册

### app id / bundle id

- **STKCraft 的最终 app id 是 `io.stkcraft.app`。** ArtCraft 官方应用的命名约定是 `ai.storyteller.<app>`；STKCraft 当前是**社区应用**，使用自己的反向域名空间，不占用 Storyteller 命名空间。若日后被接纳为官方应用，是否迁移由 owner 决定并保留 former id，不在此处预判。
- 社区应用可以自带 bundle id，但必须满足：反向域名、由应用方拥有对应域名、全局唯一、发布后永不改变、永不重用给其它应用。改名或迁移时在 launcher catalog 的 `formerIds`/`formerNames`/`formerBundles` 记录旧 id，安装探测与设置迁移据此兼容。
- 所有平台使用同一个 id：macOS `CFBundleIdentifier`、Windows AppUserModelID、Linux desktop 文件 `io.stkcraft.app.desktop` 与 AppStream `io.stkcraft.app.metainfo.xml`、Flatpak app id、launcher catalog 的 `bundle` 字段。id 不含版本号。
- 命名固定：显示名 `STKCraft`；仓库与 GUI 二进制 `stkcraft`；CLI `stkcraft-cli`；原生项目扩展名 `.stkcraft`；UTI `io.stkcraft.project`；MIME `application/x-stkcraft`；Windows ProgId `STKCraft.Project`。标识符大小写与拼写不得随语言或版本变化。

### WiX UpgradeCode

- Windows 安装器使用**固定 UpgradeCode**：每个架构族（x64、arm64）各一个 GUID，M16 生成一次后写入打包常量并由测试校验，**任何版本都不得重新生成**。重新生成会让升级链断裂，产生并存安装。
- `ProductCode` 每个版本重新生成；`MajorUpgrade` 阻止降级，允许同版本修复的具体策略在打包配置中写明。组件 GUID 按组件稳定，不随版本重排；卸载必须删除本产品写入的文件、快捷方式、注册表项与文件关联。
- 安装作用域：当前用户默认，管理员可选择全机安装；Start Menu 快捷方式必装，桌面快捷方式可选。RC 的 MSI `ProductVersion` 只能表达数字三段，因此 RC 不作为稳定升级基线；正式版使用新的 ProductCode，升级判断仍由 UpgradeCode 与版本比较完成。
- 验收：从上一正式版升级、同版本修复、卸载后重装、x64/arm64 各一次；安装后 `stkcraft --version` 与 `stkcraft-cli --version` 正常退出，不弹窗。

### 文件类型注册

| 扩展名 | 关联 | 平台注册 | 规则 |
|---|---|---|---|
| `.stkcraft` | 默认（自有格式） | macOS `UTExportedTypeDeclarations` + `CFBundleDocumentTypes`；Windows ProgId + Extension；Linux MIME XML + desktop | 打开即 `scenario.open`；ZIP 容器；损坏文件干净报错 |
| `.tle` | 打开方式（非默认） | 各平台 OpenWith / `LSHandlerRank=Alternate` | 只读导入，不抢占其它工具的默认关联 |
| `.oem` | 打开方式（非默认） | 同上 | CCSDS OEM；不复述标准正文 |
| `.sc` | 打开方式（非默认） | 同上 | STK 场景目录入口；V0.1.0 只读导入并逐项报告，绝不写回 |

- 只注册本产品自己的类型；不注册 `.txt`、`.csv`、`.json` 等通用扩展名，不修改其它应用的默认关联。
- 打包时同时提供图标（代码绘制或原创资产），文件类型图标不复制 Ansys/AGI 素材；卸载必须移除注册项。
- 套件内保持一致：launcher catalog 与桌面入口使用同一 app id 和同一组扩展名；launcher `Launch{app,args}` 把文件路径原样传给 argv，STKCraft 作为被启动方接收。
- 验收：四平台各安装一次，双击 `.stkcraft` 打开正确文档；`.sc` 走导入并给出逐项保真报告；故意损坏的文件给出可诊断错误且不崩溃；卸载后关联消失。

## 没有 CHANGELOG.md

**仓库永远不提交累积式变更记录文件**：`CHANGELOG.md`、`CHANGES.md`、`HISTORY.md`、`NEWS.md`、`RELEASE_NOTES.md` 都不创建。发布说明只存在于 GitHub Release 正文，按版本生成、按版本冻结。

原因：累积文件与 PR 并行时会反复冲突；它很容易过期，读者无法判断某条是否属于当前版本；它还会把“用户可见变化”和“内部重构”混在一起。按 tag 从合并 PR 生成，天然可追溯到 commit 与发布范围。

发布说明的材料只有四类：

1. **已合并的 PR**：上一个 tag 到当前 tag 之间合并的 PR，按标签归入模板各节；内部重构、依赖升级、测试专用改动默认不写，除非影响用户。
2. **parity delta**：`git diff v<prev> v<this> -- docs/parity-checklist.md`，记录广度、就绪度或条目增删；数字必须与 [target-app-parity.md](target-app-parity.md) 的标注一致。
3. **可选的 release-notes 片段**：见下文，只用于 PR 标题无法表达的用户可见变化。
4. **验证证据**：CI run、基准数据、签名/公证结果、`SHA256SUMS.txt` 校验命令。没有证据的“已达标”不写。

生成器（target）为 `cargo xtask release-notes --from v<prev> --to v<this>`：读取 git 历史与 PR 元数据、计算 parity diff、折叠片段，输出 Markdown 骨架；不访问网络、不编造条目；无法归类的 PR 单独列出待人工处理。生成器只产出草稿，**不发布**。

人工审校由发布经理与第二名维护者完成：逐条对照 PR/commit、核对链接与数字、把内部用语改写成用户能读的句子、补升级与迁移说明、确认安全与签名节不为空。owner 在 publish 前做最终确认。**禁止**：

- 脱离 PR、commit 或 diff 手写发布说明；
- 发布机器直译的发布说明；中文版如需提供，必须按 [documentation.md](documentation.md) 人工审校；
- 把 AI 生成的文字不经逐行核对就发布（AI 只能作为改写草稿，责任在人）；
- 复制难以理解的 PR 标题充当用户说明；
- 省略已知缺陷、安全修复或签名状态，只写亮点；
- 写“即将支持”“业界领先”或未排期的日期；
- 写入用户资料、内核、规范库、API key 或个人信息。

## 发布说明模板（8 节）

GitHub Release 正文的固定结构如下；除标题与版本信息外，八个节名保持不变，缺内容的节写“无”，**Security 与 Signing 永远保留**。

| 节 | 内容 | 规则 |
|---|---|---|
| Features | 新增的用户可见能力 | 按领域分组；写命令 id 或文档链接；不写内部重构 |
| Fixes | 修复的用户可见缺陷 | 给 issue/PR 编号；崩溃、数据损坏、安全修复排在最前；写回归测试 |
| Performance | 实测的性能变化 | 给 before/after、硬件或 CI 环境、测量方法；未实测写“未实测”，不写目标当结果 |
| Docs | 文档新增与更新 | 列出 `docs/` 与 `docs/en/` 条目；说明双语完成状态；链接到 tag 上的文档 |
| Parity delta | 对标数字变化 | 引用 parity-checklist 的 diff；写方向与口径；无变化就写“无变化” |
| Known gaps | 已知缺陷、限制与未实现 | 包括 STK 导入限制、AI 降级场景、平台差异、未覆盖的标准条目 |
| Security | 安全修复与数据边界 | 按 [SECURITY.md](../SECURITY.md) 协调披露；未修复前不写利用细节；无则写“无已知安全修复” |
| Signing | 签名、公证与校验 | 逐平台写已签名/未签名/公证状态；给出 `SHA256SUMS.txt` 校验命令；未签名平台明确标注 |

标题区还必须包含：版本号、发布日期、tag、commit SHA、STK 对标基线、升级与迁移注意（schema 或接口变化）。正文语言为英文（公开发布语言）；中文版如提供，按文档审校流程处理，机器直译不得发布。

## 进度片段与可选发布说明片段

### RFC-0017 进度片段

进度日志遵循 RFC-0017，片段放在 [docs/progress.d/](progress.d/)，格式见 [README](progress.d/README.md)：

- 每个改进度日志的 PR 只新增一个片段，文件名 `<issue>-<branch-slug>.md`，内容是一行表格行；
- PR 不直接编辑 [ROADMAP.md](../ROADMAP.md) 的 Progress log，避免并行冲突；
- CI 拒绝重复 id、空文件与格式错误；维护者用 `cargo xtask progress --write` 合并（target），合并后删除片段；
- release 前先合并片段，发布说明据合并结果与 PR 标题整理；发布后归档已合并片段。

### 可选的 release-notes 片段

- 路径 `docs/release-notes.d/`，英文，一个 PR 一个片段，文件名 `<issue>-<branch-slug>.md`；内容为分类行加 1–3 条用户可见说明，分类必须是上表八节之一。
- 只在 PR 标题无法表达用户影响时使用；它不是第二份 changelog，不累计、不按版本存放。
- CI 校验分类、非空与重复 id；生成器只折叠属于当前 tag 范围的片段；发布后由发布经理删除已合并片段。

## 0.x 兼容与迁移

版本不只有应用 SemVer 一个；以下版本面各自独立，发布说明必须分别记录，不能混为一个号：

| 版本面 | 位置/名称 | 规则 |
|---|---|---|
| 应用版本 | `[workspace.package] version` | 本文的 SemVer 0.x；About/CLI/安装器/Release 均读它 |
| 项目格式 | `manifest.json` 的 `schemaVersion`（当前整数 1） | 只有格式变化才递增；迁移链随 MINOR 交付；PATCH 不得改变 |
| 写入者信息 | `manifest.json` 的 `appVersion`、`savedBy` | 记录写入者，不作为兼容判断依据 |
| 规范与数据 | `eopVersion`、`leapSecondVersion`、`ccsdsProfileVersion`、`kernelSet` | 写入项目与报告；内核记录 SHA-256 与许可 |
| 公式与知识 | `mathlibVersion`、`knowledgeVersion`、skills 版本 | 知识包版本与二进制不一致时拒绝回答并提示升级 |
| 接口 | `apiVersion`、MCP 协议版本、工具 schema | 在控制通道与 MCP `initialize` 中协商；破坏性变化在 MINOR 说明 |
| 字体 | craft-fonts manifest 哈希与 commit | 发布构建固定，记录在 release notes |

0.x 期间的兼容承诺：

- **新版本能打开旧版本项目。** 读取时按注册的迁移链逐级升级（1→2→…），每一步有 fixture 与测试；迁移后以最新 schema 原子写回，不留下半个文件；未知字段尽力保留，不静默丢弃。
- **旧版本拒绝新文件。** 遇到高于自身的 `schemaVersion`，给出“由更新版本保存”的可诊断错误，不猜测、不截断、不降级转换；原文件保持不变。
- **MINOR 可以破坏接口，但必须写升级注意**：命令 id、CLI 参数、控制通道方法、MCP 工具、项目 schema 的变化逐项列出；能保留别名的保留至少一个 MINOR，并在发布说明标注弃用。
- **PATCH 不得改变 schema 或接口**；安全修复可以改变有缺陷的行为，但必须写清影响与修复版本。
- **不支持降级**：旧版本不承诺打开新版本文件；保留上一版 Release 资产供用户回退，但不做静默替换。
- **文档与发布说明同步**：任何 schema/接口变化在同一个 PR 更新中文文档、英文文档与迁移说明；release notes 必须包含升级与回滚注意。文档规则见 [documentation.md](documentation.md)。
- **测试**：迁移 fixtures、版本过高/过低、损坏文件、未知字段、原子写失败都在 CI 覆盖；没有测试的迁移不算完成。项目格式细节见 [file-format-parity.md](file-format-parity.md)。

## 套件、字体与统一格式

- **套件注册是发布门。** launcher catalog 的 `id`、`name`、`tagline`、品牌色、`repo`、`bundle`、`formerIds`、`kind`、`publisher` 与本文的 app id 必须一致；STKCraft 以 `Community` 身份注册，是否被上游收录由 launcher 决定，不宣称已收录。文件关联与 `Launch{app,args}` 语义见 [suite-integration.md](suite-integration.md)。
- **字体来自 `storytold/craft-fonts`。** 不在本仓库放任何字体文件；构建期用绝对路径 `CRAFT_FONTS_DIR` 读取 manifest（family/style/file/scripts/licence/SHA-256/source 八字段），发布构建设置 `CRAFT_FONTS_REQUIRED=1`，校验 SHA-256，复制 OFL 许可证；无字体时回退系统字体。发布说明记录 manifest 哈希、craft-fonts commit 与嵌入字体许可。细节见 [typography-and-style.md](typography-and-style.md)。
- **统一格式。** 文档状态行、Revision history、量化表格、相对链接与诚实标注由 [typography-and-style.md](typography-and-style.md) 定义；代码用 `rustfmt max_width=150`、`use_small_heuristics=Max` 与 clippy `-D warnings`，测试允许 `unwrap`，WASM 不使用会 trap 的时钟 API。文档格式检查与代码格式检查都是发布门的一部分。
- 发布前检查清单把上述三项与 9 条验收门一起执行；任何一项不通过都不 publish。

## 验收标准

1. `cargo xtask version` 的输出与 About、GUI/CLI `--version`、安装器、tag、Release 名完全一致；仓库里没有第二处版本字面量。
2. 版本 bump 只通过 PR 合入 `main`；`release` 分支只快进；push 后生成签名产物、`SHA256SUMS.txt` 与 draft Release；publish 由人完成。
3. RC 使用 `X.Y.Z-rc.N` 与 `workflow_dispatch`；RC 不进稳定通道；正式版另走版本 bump。
4. 产物命名符合 `<app>-<version>-<platform>-<arch>.<ext>`；`SHA256SUMS.txt` 覆盖全部产物；未签名的 Windows/macOS 包不发布。
5. app id 固定 `io.stkcraft.app`；WiX UpgradeCode 固定且升级/卸载验证通过；四平台文件关联与 `.sc` 只读导入验证通过。
6. 仓库没有 `CHANGELOG.md`；release notes 由合并 PR + parity delta 生成，八个节齐全；无手写、无机器直译、无未核对 AI 文字。
7. `docs/progress.d/` 片段按 RFC-0017 工作；可选的 release-notes 片段通过 CI 校验；合并后不残留。
8. 0.x 迁移有 fixture 与测试；schema 变化写进 release notes 与中英文文档；PATCH 不改 schema。
9. 套件 catalog、字体 manifest 与格式检查全部通过，且发布说明记录了字体哈希与签名状态。

## 常见问题

- **为什么没有 CHANGELOG.md？** 累积文件会冲突、过期、混淆用户变化与内部重构；按 tag 从合并 PR 生成更可审计，也与 ArtCraft 套件一致。
- **我可以直接改 release notes 吗？** 不能改仓库文件；用 PR 标签、PR 描述或可选的 release-notes 片段提供事实，发布经理在 draft 里汇总。
- **什么时候用 RC？** 需要真实安装包验证、签名/公证演练或发布前验收时；RC 不替代正式版，也不进稳定更新通道。
- **热修怎么做？** 从 `release` 切 hotfix 分支，PATCH 升版，走完整发布检查表；热修不得改变 schema。
- **app id 以后能改吗？** 不应改。迁移必须保留 former id 与设置迁移；改 id 会破坏设置目录、文件关联与升级链。
- **中文发布说明可以发吗？** 可以，但必须按 [documentation.md](documentation.md) 人工审校；机器直译不得发布。
- **发布说明可以提 agent 吗？** 不。提交与说明都归属到人（house rule 15）；发布说明不写 agent 署名。

## Revision history

| 日期 | 变更 | 摘要 |
|---|---|---|
| 2026-11-08 | major | 重写：版本唯一来源与当前实现状态、0.x 语义、main→release→draft 与 RC 流程、产物命名/SHA256SUMS/签名、app id 与 WiX UpgradeCode/文件类型、无 CHANGELOG.md 与 PR+parity delta 生成、8 节模板与人工审校/禁止项、RFC-0017 与可选片段、0.x 兼容迁移、套件/字体/格式引用、验收与常见问题 |