# 版本控制与变更记录

> **Last reviewed:** 2026-12-28 · **Last updated:** 2026-12-28 · **Change:** minor · **Status:** active owner policy

用户于 2026-11-09 明确要求：最小段用于每次内部迭代，中间段用于中期版本，第一段用于大版本；每次都维护 CHANGELOG。本规则取代旧的“不提交 CHANGELOG”“PATCH 只修缺陷”“版本必须另开独立 PR”等相冲突规定。总体顺序见 [全局规划](project-plan.md)。

## 版本唯一来源

根 `Cargo.toml` 的 `[workspace.package].version` 是唯一产品版本源；所有 workspace crate 继承，应用、CLI、控制通道和 MCP 使用构建版本。CHANGELOG 中的版本是历史索引，不是第二个配置源。构建 commit/日期、schemaVersion、知识包版本和内核哈希分别记录，不混入产品版本。

## 三段版本语义

| 段 | 触发条件 | 例子与重置 |
|---|---|---|
| PATCH，第三段 | 每个完成并验证的内部迭代，包含功能、修复、重构、文档、测试和工具；不是每次保存文件或工具调用 | `0.1.5 → 0.1.6` |
| MINOR，第二段 | 一组迭代形成中期交付，经阶段验收并明确决定升版 | `0.1.9 → 0.2.0`；PATCH 归零 |
| MAJOR，第一段 | 大版本范围、体系或兼容承诺形成新的基线，经大版本验收 | `0.9.12 → 1.0.0`；MINOR/PATCH 归零 |

不根据修改文件多少自动升 MINOR/MAJOR，不回退重编号，不复用已记录/已发布版本。继续现有版本序列，不重置为 `0.0.0`。内部 PATCH 可以包含新能力和有迁移的格式调整；任何不兼容变化必须在 CHANGELOG、接口文档和迁移测试中明确，不能被小版本掩盖。0.x 产品仍处开发期，不声明外部稳定接口。

`X.Y.Z-rc.N` 仅用于明确的发布候选，N 是正整数。用 `version set` 推进或完成 RC；普通 bump 只用于无后缀版本。内部迭代号与对外是否发布是两件事。

## 每轮执行规程

1. 先 `git fetch origin`，从最新的 `origin/main` 开本轮分支并运行 `cargo xtask version remote-check`；定义本轮交付边界与验收；读取当前版本，不预先标注通过。
2. 先补回归并复现问题，再实现和进行针对性验证。
3. 在根 `CHANGELOG.md` 与 `docs/en/CHANGELOG.md` 最前方写下一版本的记录，包含变化、实际验证、限制和迁移影响；不留空壳或占位文字。
4. 执行 `cargo xtask version bump patch`。阶段升版需明确决定后用 `minor`/`major`；特定候选版本用 `version set`。工具先核对双语记录，再修改 manifest 并离线刷新 Cargo.lock；失败恢复 manifest 和 lock。
5. 执行 `cargo xtask changelog --check`、`cargo xtask ci` 及本轮相关的真实 WASM/GPU/数值/文件检查；仅记录实际运行结果。当前 ci 已执行真实 WASM 和生成知识/skills 漂移检查；STK oracle 等不可用的测量门仍单独记录，不能从 ci 绿推导通过。
6. 审查代码、文档、版本与 CHANGELOG 的同一提交，验证通过再提交。合入 main 仍经 PR；普通内部迭代不自动创建 tag、Release 或上传产物。

```text
cargo xtask version
cargo xtask version bump patch
cargo xtask version bump minor
cargo xtask version bump major
cargo xtask version set 0.2.0-rc.1
cargo xtask changelog --check
cargo xtask version remote-check
```

版本/日志、wasm 编译和 skills 检查入口已实现；文档或定义变更后须先重新生成知识产物。progress/release-notes 合并器和 STK parity oracle 测量仍不可用，状态以执行结果及全局规划为准。

## CHANGELOG 合同

每条记录采用 `## [X.Y.Z] - YYYY-MM-DD`，从新到旧。中英文版本顺序与日期必须相同；每个版本恰好一条，Changes 和 Validation 有非空条目。格式标题两种语言统一，条目正文分别用中文和英文。

```markdown
## [0.1.6] - 2026-11-09

### Changes

- 具体变化和使用者影响。

### Validation

- 实际运行的命令及结果；没有运行的检查明确说明。

### Limitations

- 已知限制、未完成范围、兼容或迁移影响。
```

工具检查记录存在、版本/日期、顺序、重复、必填段和占位文字，不替代语义审校，也不自动证明每段描述真实。每轮提交必须实际升版本并更新记录；CI 的静态匹配不证明所有历史提交均遵守这一规程。历史补录标明来源 commit、补录日期和证据缺失，禁止虚构测试或发布。

`docs/progress.d/` 是并行工作进度输入，不能代替版本 CHANGELOG；现有合并器和片段校验尚未实现的部分按 target 标记。现有片段保留，不批量删除。

## 发布与兼容

正式发布仍经人工批准；main 通过 PR，发布分支、签名、公证、校验和与产物流程见 [releasing.md](releasing.md)。未实现的共享发布自动化是目标流程。对外 release notes 从已验证 CHANGELOG、合并 PR 与实测 parity delta 整理，需人工审校，不能直接发布机翻或未经核实的内容。

项目 schemaVersion 与产品版本独立：只有格式变化才递增 schema；按用户要求拒绝旧 schema 和过高版本，读取失败保留原文件，并用测试验证。PATCH 号不代表天然兼容；任何接口、文件、单位、数值行为变化都必须明确记录。公式/知识包/skills 的独立版本继续遵守其来源和漂移规则，不通过升产品版本替代检查。

## 保留的发布与标识合同

以下是长期打包和发布合同，不能据此声明已完成全平台验收。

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
- 产物内容只含程序、运行时资源、许可与声明文件；不含 CCSDS 规范库 PDF、SPICE 内核二进制、用户资料/索引、模型权重或 API key；仓库不放字体文件，字体由 `CRAFT_FONTS_DIR` 在运行时从外部读取，许可证随包复制。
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

## 并行开发线与重号

- 同一时期只有一条主线推进产品版本号。并行开发线不得各自推进主线版本号；并行工作在合入主线时才取下一个 PATCH 版本。
- 已发生的重号不改写历史记录，也不重新编号：在主线 CHANGELOG 增加一条说明，写清并行线名称、日期范围和同号版本范围。
- 2026-12-12 至 2026-12-13，并行线 `codex/solar-system-overview` 记录了 0.1.56–0.1.90，与主线同号记录的内容和日期不同。该线以 `archive/solar-system-overview` 分支存档，说明见 CHANGELOG 0.1.111；其功能以后逐项经 PR 合入 main，每项取新的 PATCH 版本。
- 存档线命名为 `archive/<名称>`，只读，不再推进版本号。

## 公开仓库与作者信息

- 公开仓库为 `spacelibres/STKCraft`。main 受分支保护：只经 PR 合入，禁止强推和删除。
- 公开提交使用 GitHub noreply 邮箱，不使用个人邮箱。2026-12-18 首次公开前改写了作者邮箱，所有提交号随之改变；CHANGELOG 更早条目中的提交号（例如“源提交”）指改写前的提交，在公开仓库中查不到。文件的 SHA-256 哈希不受影响。
- 内部 PATCH 版本不打 tag、不建 Release；正式发布仍按上文另经人工批准。
- main 的必需检查是共享 CI 的 `gate / gate (ubuntu-24.04)`；检查未通过的 PR 不能合入。

## GitHub 是唯一版本线

- GitHub `spacelibres/STKCraft` 的 `main` 是唯一产品版本线。本地 `main` 只跟踪 `origin/main`，合入后快进，不在本地另行推进。
- 每轮从最新拉取的 `origin/main` 开分支；版本号取 GitHub `main` 的下一个 PATCH（或经决定的 MINOR/MAJOR）；一个 PR 一个版本；GitHub 或未合入 PR 已用过的号不再使用。
- 提交前和合入前运行 `cargo xtask version remote-check [<ref>]`，默认基准是已拉取的 `origin/main`。工具只读同一棵 Git 树中的清单和中英文日志。本地版本须与基准一致或恰好前进一步，仅后者允许增加一条版本记录。保留两份日志的全部历史正文和日期，允许 CRLF 与 LF 互换。说明前言可更新，已合入记录的更正写在新版。共享 CI 保持不变。
- `cargo xtask changelog --check` 与 `cargo xtask assembly` 共用总装修订检查。每一栏用一条 `- P… · 正文` 标记当前修订。Changes 用 `- P… · YYYY-MM-DD · 正文`。两份日志必须将这四条放入同一版本。审核与复现要求见[总装标准](module-assembly.md)。
- 2026-12-18 按本规则整理了本地仓库：本地 `main` 指向 GitHub `main`（0.1.112），删除已与 GitHub 相同或已并入的本地分支，本地 solar-system 线改指 GitHub `archive/solar-system-overview`；原引用全部保留在本地备份引用中，未改写任何公开历史。

## Revision history

| 日期 | 变更 | 摘要 |
|---|---|---|
| 2026-12-28 | minor | 核验双语历史正文，将总装修订与四栏审核记录关联 |
| 2026-12-18 | minor | GitHub `main` 为唯一版本线、`version remote-check` 与本地同步、main 必需检查；并行开发线与重号的处理（0.1.56–0.1.90 并行线存档并以 0.1.111 说明）；公开仓库、main 分支保护、noreply 作者信息与改写后提交号 |
| 2026-11-09 | major | 用户确立三段内部迭代/中期/大版本语义；每轮双语 CHANGELOG；真实升版工具与失败恢复；发布独立 |
| 2026-11-08 | major | 重写：版本唯一来源与当前实现状态、0.x 语义、main→release→draft 与 RC 流程、产物命名/SHA256SUMS/签名、app id 与 WiX UpgradeCode/文件类型、无 CHANGELOG.md 与 PR+parity delta 生成、8 节模板与人工审校/禁止项、RFC-0017 与可选片段、0.x 兼容迁移、套件/字体/格式引用、验收与常见问题 |
