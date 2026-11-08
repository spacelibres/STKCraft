# 发布 STKCraft（releasing）

> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** minor · **Target:** Ansys STK 13.1.0（2026 R1 基线）

本文件描述 STKCraft 的版本号策略、发布产物、签名与公证、CI 工作流、发布说明、发布检查表与回滚流程。CI 全部调用 `storytold/craft-common-actions`，本仓库不新增自有 job（见 [AGENTS.md](../AGENTS.md)）。设计阶段没有 GitHub Release、没有 `release` 分支、没有签名密钥、没有构建产物；本文所有流程是 V0.1.0 的目标流程，其中密钥与账号由 owner 提供。CCSDS 规范库与 SPICE 内核数据的许可与分发规则见 [ccsds-parity.md](ccsds-parity.md)、[ADR-0002](adr/0002-ccsds-first-and-spice-kernels.md)。

## 版本号策略

采用 SemVer（语义化版本）的 0.x 形式：`MAJOR.MINOR.PATCH`，预发布加 `-rc.N`。

- `MAJOR` 固定为 0，表示 CLI、控制通道、MCP 工具与文件格式尚未冻结；V1.0.0 才承诺稳定接口。
- `MINOR`：功能版本（0.1 → 0.2 → …），可以包含不向后兼容的接口变更；每次 MINOR 必须写升级注意。
- `PATCH`：缺陷修复与安全修复，不改变接口与文件格式。
- 预发布：`0.1.0-rc.1` 形式，仅供验证，不承诺文件格式兼容；发布时标记为 pre-release。

**V0.1.0 的定义**：核心系统 C1–C14 交付（含 CCSDS 全族、NAIF/SPICE 内核、用户资料库、DeepSeek、mathlib、knowledge/skills、STK `.sc` 只读导入、时间政策、英文正式文档、版本/字体/格式、套件注册与形式化层）；9 条验收门工作流在 Windows、macOS、Linux 全部通过；无 panic/崩溃；SGP4 与参考实现一致性测试通过；启动 < 2 s；1,000 颗卫星 × 7 天 × 60 s 步长 SGP4 传播 < 10 s（单机 8 核）；资料库索引与检索达标、AI 无 key/离线降级可复现、mathlib 出处/测试/used_by 完整、skills 与 CommandSpec 一致、STK 导入逐项报告且不写回、闰秒政策边界测试通过、英文文档完整且人工审校、字体与套件注册通过、形式化层 `lake build` 通过且 10–15 个恒等式 proved。验收门细节见 [roadmap.md](roadmap.md#v010-核心系统验收门)。

版本号只有一个来源：根 workspace 的包版本字段。`cargo xtask version` 打印当前版本，`cargo xtask version set X.Y.Z[-pre]` 修改并同步锁文件；应用与 CLI 的 `--version`、About 窗口都读同一字段，并在发布构建中嵌入 commit（`STKCRAFT_BUILD_SHA`）与构建日期（`STKCRAFT_BUILD_DATE`）。不在打包脚本里另写版本号。

文件格式的 schema 版本独立于产品版本：`.stkcraft` 的 `manifest.schemaVersion` 是整数，只有格式变化才递增，迁移随 MINOR 交付。产品 PATCH 不得改变 schema；确需改变时升 MINOR 并提供迁移与回退说明。

0.x 期间的兼容承诺：场景文件保证"新版本能打开旧版本文件"（迁移失败要给出可诊断错误，不损坏原文件）；CLI、控制通道、MCP 的接口变更在发布说明中列出；V1.0.0 后按 SemVer 严格执行。文档中的 `Target: Ansys STK 13.1.0（2026 R1 基线）` 是文档对标基线，不是 STK 版本号；STKCraft 的版本独立演进。

变更记录规则（ArtCraft 口径，详见 [versioning-and-changelog.md](versioning-and-changelog.md)）：**没有提交到仓库的 CHANGELOG.md**。release notes 由合并的 PR 生成，再附 `git diff v<prev> v<this> -- docs/parity-checklist.md` 的 parity delta；进度日志用 RFC-0017 的 `docs/progress.d/` 片段。changelog 模板固定为 Features / Fixes / Performance / Docs / Parity delta / Known gaps / Security；禁止手写或机器直译发布说明，未实测的性能与精度不得写成已达标。

## 发布产物表

所有文件名统一为 `stkcraft-<version>-<platform>-<arch>.<ext>`，写入 `dist/release/`；每个 Release 附带 `SHA256SUMS.txt`。应用标识（计划）：bundle/app id `io.stkcraft.app`，桌面可执行文件 `stkcraft`，命令行 `stkcraft-cli`，Web 应用目录 `apps/stkcraft-web`。原生项目扩展名 `.stkcraft`（自有格式），并声明可打开 `.tle`、`.oem`、`.sc`（"打开方式"提供，不抢占默认应用）。

| 平台 | 架构 | 产物 | 构建环境 | 签名 |
|---|---|---|---|---|
| Windows 10/11 | x64 | `.msi` + 便携 `.zip` | windows-latest | Azure Trusted Signing（或 owner 提供的 `.pfx`） |
| Windows 11 | arm64 | `.msi` + 便携 `.zip` | windows-latest 交叉构建；在 Windows 11 ARM 机器上安装/运行验证 | 同 x64 |
| macOS 11+ | universal（Apple Silicon + Intel） | `.dmg` + CLI `.zip` | macos-15 | Developer ID 签名 + 公证（notarize）+ staple |
| Linux（glibc ≥ 2.35） | x86_64 | `.AppImage`（含 `.zsync`）、`.deb`、`.rpm`、`.tar.gz`、`.flatpak` | ubuntu-22.04 | 不签名；SHA256 + AppImage 更新信息 |
| Linux | aarch64 | `.AppImage`、`.deb`、`.rpm`、`.tar.gz` | ubuntu-22.04-arm | 同 x86_64；V0.1.0 可先只发 tar.gz |
| FreeBSD 14 | x86_64 | `.pkg`（tar 结构，解包到 /usr/local） | FreeBSD 14.3 虚拟机 | 不签名；SHA256 |
| Web（WASM） | wasm32 | `stkcraft-web-<version>.zip`（静态站点） | ubuntu-latest | 不签名；HTTPS + SHA256 |
| 全部 | — | `SHA256SUMS.txt` | release 工作流汇总 | — |

产物约定：

- 桌面包同时包含 GUI 与 CLI 两个可执行文件；macOS 的 CLI 单独一个 zip 放在 dmg 旁边。
- Windows 用静态 CRT 构建，不要求用户安装运行库；安装包为双作用域（当前用户默认，管理员可全机安装），Start Menu 快捷方式必装，桌面快捷方式在完整安装界面可选。
- macOS 的 dmg 带 `Applications` 链接；bundle id、最低系统版本、文档类型在打包元数据中统一。
- Linux 的 AppImage 嵌入 zsync 更新信息，与 `.zsync` 一起发布；Flatpak 从 Linux tarball 重新打包（不重新编译 Rust），并做沙箱冒烟。
- FreeBSD 用虚拟机构建，只回传 `dist/release`，不把中间产物带回主仓库；`.pkg` 的 manifest 记录依赖（图形驱动运行时加载，失败时回退 2D）。
- Web 产物是纯静态站点，使用相对 URL，可在任意子路径与 iframe 下打开；构建失败时检查是否有根绝对路径。
- 所有产物都必须能执行 `--version` 并打印版本后退出，不弹窗口；打包脚本对此做冒烟检查。
- 不在主仓库提交大二进制；测试语料放独立的 `stkcraft-corpus` 仓库。
- 发布包只含程序、运行时资源、许可与声明文件；不含 CCSDS 规范库 PDF、SPICE 内核二进制或测试语料。`SHA256SUMS.txt` 只覆盖发布产物。

### 本地无签名打包脚本（`packaging/`）

`packaging/` 提供两个**只在本机构建、不签名、不上传**的打包脚本，供发布经理在触发共享 release 工作流前检查包内容或做手工验证。它们不创建 tag/GitHub Release、不接触 CI secrets；产出的包是未签名中间产物，不能直接当作 Release 资产。

- **Windows 便携 zip**：`pwsh -File packaging/package-windows.ps1 -DryRun` 只校验输入并打印计划；去掉 `-DryRun` 后构建 `stkcraft`/`stkcraft-cli`，产物为 `dist/release/stkcraft-<version>-windows-<arch>.zip` 与同名 `.zip.sha256`。zip 内顶层目录为 `stkcraft-<version>-windows-<arch>/`，包含两个 exe、许可/声明/README 与 `BUILD-INFO.txt`；脚本在写哈希前自检 zip 条目，缺项即非零退出。
- **Linux tar.gz**：`bash packaging/package-linux.sh --dry-run` 只校验输入并打印计划；去掉 `--dry-run` 后产物为 `dist/release/stkcraft-<version>-linux-<arch>.tar.gz`。
- **版本与构建信息**：版本只从根 `Cargo.toml` 的 `[workspace.package].version` 读取（脚本不另写版本号）；构建阶段导出 `STKCRAFT_BUILD_SHA`/`STKCRAFT_BUILD_DATE`（可用同名环境变量覆盖，否则取 `git rev-parse --short=12 HEAD` 与 UTC 当前时间），并把版本/commit/日期/签名状态写入包内 `BUILD-INFO.txt`。`-DryRun` 只打印计划，不构建、不写文件，也不会创建 zip 或哈希文件。
- **字体（可选）**：若环境变量 `CRAFT_FONTS_DIR` 已设置（或显式传 `-FontsDir <dir>`），脚本校验其为目录并在构建 release 前导出给 cargo；字体文件不进入 zip，`BUILD-INFO.txt` 只记录字体目录/回退状态。未设置时按系统字体回退，不阻断打包。
- **SHA256**：zip 生成后用 `Get-FileHash -Algorithm SHA256` 计算并写入 `<zip>.sha256`（`<hash>  <文件名>`，可 `sha256sum -c` / `Get-FileHash` 复核）；控制台同时打印哈希。
- **包内容**：顶层目录内为 `stkcraft`、`stkcraft-cli`、`LICENSE-APACHE`、`LICENSE-MIT`、`NOTICE`、`README.md`、`BUILD-INFO.txt`；zip 旁为 `<zip>.sha256`。不含 CCSDS PDF、SPICE 内核、字体文件、用户资料、模型权重或任何密钥。
- **失败处理**：脚本任一输入缺失、cargo/冒烟测试失败、zip 缺条目或哈希写入失败即非零退出并打印原因；`-DryRun`/`--dry-run` 不构建、不写文件；`-NoBuild`/`--no-build` 可复用已构建的 release 二进制（复用旧二进制时 `--version` 可能不是当前版本，正式打包应重新构建）。依赖本机 Rust 工具链；Windows 需要 PowerShell 7+（Windows PowerShell 5.1 也可运行），Linux 需要 bash、tar 与 sha256sum。

### 桌面、文件类型与 AppStream 片段（`packaging/linux`、`packaging/macos`、`packaging/windows`）

`packaging/` 提供**桌面入口、文件类型与 AppStream 元数据片段**，供打包接线使用。它们只声明身份、关联与商店元数据，**不构建、不安装、不签名、不生成安装包**，也不参与当前 `cargo xtask ci`；跨平台身份统一为 app id `io.stkcraft.app`、显示名 `STKCraft`、桌面可执行文件 `stkcraft`。

| 文件 | 平台/格式 | 内容与限制 |
|---|---|---|
| `packaging/linux/io.stkcraft.app.desktop` | Linux 桌面入口（Desktop Entry 1.5） | `Exec=stkcraft %F`、`TryExec=stkcraft`、`StartupWMClass=io.stkcraft.app`、`Categories=Science;Engineering;Astronomy;`；`MimeType` 见下；图标引用主题名 `io.stkcraft.app`，不提交图标文件 |
| `packaging/linux/io.stkcraft.app.mime.xml` | Linux shared-mime-info | `application/x-stkcraft`（`*.stkcraft`，ZIP 容器）、`text/x-tle`、`text/x-ccsds-oem`、`application/x-stk-sc`（目录）；后三者按“打开方式”声明，`x-` 名称发布前复核 |
| `packaging/linux/io.stkcraft.app.metainfo.xml` | AppStream metainfo | `id=io.stkcraft.app`、`name=STKCraft`、`summary`、`description`、`launchable=io.stkcraft.app.desktop`、`url`（homepage/bugtracker/vcs）、`developer`（STKCraft contributors）、`categories=Science;Engineering;Astronomy`、`provides`（两个 binary 与四个 mediatype）、`content_rating`、`releases`（0.1.0）；metadata 许可 CC0-1.0，项目许可 MIT OR Apache-2.0 |
| `packaging/macos/Info.plist` | macOS bundle 片段（`STKCraft.app`） | `CFBundleIdentifier=io.stkcraft.app`、`CFBundleName/DisplayName=STKCraft`、`CFBundleExecutable=stkcraft`；`.stkcraft` 用导出 UTI `io.stkcraft.project`（`LSHandlerRank=Owner`），`.tle/.oem/.sc` 用导入 UTI `io.stkcraft.imported.*`（`Alternate`，不抢占默认） |
| `packaging/windows/stkcraft.wxs` | WiX v4 fragment | 固定 `UpgradeCode`（`791354AA-BCBE-4A40-B985-96B2C29C6F48`）、Start Menu 快捷方式、`ProgId STKCraft.Project` 关联 `.stkcraft`；`.tle/.oem/.sc` 只写 `OpenWithProgids`，不作默认处理程序 |

#### 约定与限制

- **版本不重复。** macOS 的 `$(STKCRAFT_VERSION)`/`$(STKCRAFT_BUILD_NUMBER)` 与 WiX 的 `Product/Version` 都由打包脚本在打包时从 `[workspace.package].version` 注入；AppStream 的 `<releases>` 是发布历史，按版本号与日期逐条追加（当前 0.1.0 条目的日期是占位，发布时改实际日期），不在片段里写“当前版本”变量。
- **不抢占默认。** `.stkcraft` 是本项目自有格式，可作为默认打开方式；`.tle`、`.oem`、`.sc` 只提供“打开方式”，默认处理程序由用户与系统决定。
- **图标与字体。** 注册片段引用图标主题名、MIME 图标名与 AppStream launchable，但仓库不提交图标、截图或字体文件；图标由代码绘制、由发布构建安装，缺图标时回退通用图标，缺字体时回退系统字体（规则见 [typography-and-style.md](typography-and-style.md)）。AppStream 的 `screenshots` 与品牌资产在 owner 提供合规素材前留空。
- **未接线，不是已完成。** 片段尚未接入 `packaging/package-*.sh` / `.ps1` 或共享 release 工作流；`.deb`/`.rpm`/`.dmg`/`.msi`/AppImage/Flatpak 的实际装配、签名与公证仍未完成。在 M16 接线并通过三平台安装验证前，不宣称注册已生效。
- **与套件注册的关系。** launcher catalog 行与只读发现按 [suite-integration.md](suite-integration.md) 执行；本片段只提供桌面入口、文件类型与商店元数据，不实现 launcher 协议。

#### 安装路径（接线目标）

| 包/平台 | 桌面入口 | MIME | AppStream | 图标（构建生成，不入库） |
|---|---|---|---|---|
| Linux `.deb`/`.rpm`/`.tar.gz` | `/usr/share/applications/io.stkcraft.app.desktop` | `/usr/share/mime/packages/io.stkcraft.app.mime.xml`，安装后 `update-mime-database` | `/usr/share/metainfo/io.stkcraft.app.metainfo.xml` | `/usr/share/icons/hicolor/<size>/apps/io.stkcraft.app.png` 与 `.svg` |
| Linux AppImage | AppDir 根 `io.stkcraft.app.desktop` | AppDir `usr/share/mime/packages/` | AppDir `usr/share/metainfo/` | AppDir 根 `io.stkcraft.app.png` |
| Linux Flatpak | `/app/share/applications/` | `/app/share/mime/packages/` | `/app/share/metainfo/`，id 必须与 Flatpak app id `io.stkcraft.app` 一致 | `/app/share/icons/hicolor/` |
| macOS `.app` | 不适用（Finder 关联由 Info.plist 声明） | 不适用 | 不适用（平台商店元数据不在 V0.1.0 范围） | `Contents/Resources/` |
| Windows MSI | Start Menu 快捷方式由 WiX fragment 声明 | 注册表 ProgId/OpenWithProgids（无 MIME 文件） | 不适用 | `ARPPRODUCTICON`，由产品文件引用 |

#### 校验矩阵

| 对象 | 命令 | 判定 |
|---|---|---|
| Linux 桌面入口 | `desktop-file-validate packaging/linux/io.stkcraft.app.desktop` | 0 error；warning 逐条记录 |
| Linux MIME | `xmllint --noout packaging/linux/io.stkcraft.app.mime.xml`；在临时 XDG 前缀下 `update-mime-database` 后 `xdg-mime query filetype sample.stkcraft` | XML 合法；4 个扩展名解析到对应类型 |
| AppStream | `appstreamcli validate --no-net packaging/linux/io.stkcraft.app.metainfo.xml` | 0 error；缺截图/图标产生的 warning 记录在检查表 |
| macOS bundle | `plutil -lint packaging/macos/Info.plist`；装配后用 `plutil -p` 抽查 `CFBundleIdentifier` 与文档类型 | 语法与键值正确 |
| Windows MSI | `[xml]` 解析；`wix build`（v4）预处理器与链接；Windows 上按 ICE 规则校验（`msival2` 或 WiX 的 MSI validate 子命令，以发布环境工具版本为准） | 无 ICE error |
| 安装冒烟 | 安装后 `gtk-launch io.stkcraft.app`（或 `gio launch /usr/share/applications/io.stkcraft.app.desktop`）与桌面菜单启动、双击 4 类样本文件、`appstreamcli validate` 复查 | 能启动、文件类型被识别、元数据仍 0 error |
| CI | packaging-lint（`storytold/craft-common-actions`）跑上述 Linux 检查 | 失败阻断合并 |

#### 接线步骤（M16）

1. **Linux。** 打包脚本（现有 `package-linux.sh` 与后续 deb/rpm/AppImage/Flatpak 脚本）把 4 个文件 stage 到包内固定路径；deb/rpm 的 postinst 调 `update-mime-database` 与 `update-desktop-database`，失败要报错不静默；AppImage 采用 AppDir 布局；Flatpak manifest 复用同一文件并把 app id 固定为 `io.stkcraft.app`。
2. **macOS。** 打包时替换版本占位并组装 `Contents/Info.plist`；文档类型与 UTI 已在 plist 内声明，不做额外注册。
3. **Windows。** `Product.wxs` 引入 `packaging/windows/stkcraft.wxs` 并加 `ComponentRef`/`ComponentGroupRef`；固定 `UpgradeCode`；AppUserModelID 由可执行文件设置，不由 MSI 推测。
4. **CI。** packaging-lint 增加 `desktop-file-validate`、`xmllint`、`appstreamcli validate --no-net`；失败阻断；`wix`/plutil 检查放到各自平台 job，不在 Windows 上假装验证 macOS 文件。
5. **验收。** 发布检查表第 11 步扩展为：AppStream id 与 bundle id 一致、`appstreamcli validate` 0 error、桌面项可启动、4 类样本文件类型识别正确；M16 接线并三平台安装验证通过后，才在发布说明写“注册已生效”。未接线前只做片段级校验。

#### 已知缺口与待核实

- **截图与品牌资产。** AppStream 的 `screenshots`（以及可选 `branding` 颜色/图标）未提供：仓库不提交图片资产，需 owner 提供合规素材后补；在此之前 AppStream 校验会给出缺截图 warning，记录而不伪造。
- **URL 与仓库地址。** `homepage`/`bugtracker`/`vcs-browser` 使用暂定仓库 `stkcraft/stkcraft`（见 [suite-integration.md](suite-integration.md) 的待核实项），owner 确定正式仓库后同步替换三处 URL。
- **MIME 名称。** `text/x-tle`、`text/x-ccsds-oem`、`application/x-stk-sc` 是项目声明，发布前按 freedesktop/IANA 约定复核。
- **AppStream 规范版本。** 片段按新版 AppStream component 语法编写，面向 appstreamcli 校验；旧 0.16 读取器的兼容性未实测。
- **releases 日期。** 0.1.0 条目的 `2026-11-08` 是当前设计日期占位，V0.1.0 实际发布时改为真实日期，后续版本按发布记录追加。

## 规范与内核数据

CCSDS 规范库与 NAIF/SPICE 内核都是**只读参考数据**，不随安装包分发，也不提交到主仓库：

- **本地规范库**：`docs/ccsds_standards/` 有 496 份 PDF、524.9 MB、244 个文档号，只作为本地只读参考；不提交到 git，也不进入发布包。仓库只提交索引与统计（[ccsds-standards.md](ccsds-standards.md)）、SHA-256 清单（`docs/ccsds-standards.sha256`）与采纳矩阵（[ccsds-parity.md](ccsds-parity.md)）。
- **内核数据**：NAIF/SPICE 内核（SPK/BPC/PCK/FK/LSK/CK）为只读数据，不进入发布包；用户按需从 NAIF 官方下载，或由本地目录、corpus 提供。内核清单记录名称、来源、版本/日期、文件大小、SHA-256、许可与署名，随发布说明提供；内核二进制不入库。
- **许可与署名**：NAIF 内核未修改时可再分发但须保留原署名；修改后必须换名并注明修改者。本项目不分发内核，避免承担再分发责任；CCSDS 标准文本不复制、不随包分发，文档只引用文档号、标题与自写摘要。内核与标准的来源、许可记录在 [ATTRIBUTION.md](../ATTRIBUTION.md)、[NOTICE](../NOTICE) 与 [ADR-0002](adr/0002-ccsds-first-and-spice-kernels.md)。
- **失败行为**：内核缺失、损坏、版本不匹配或校验和不符时，拒绝加载并给出可诊断错误，不崩溃；WASM 默认不加载内核（可选只读小内核 ≤ 32 MiB，超出拒绝并提示桌面版）。
- **不替用户下载**：安装包与首次启动都不静默下载内核或标准；需要内核的功能在没有内核时明确提示获取方式。

## 资料库与 AI 数据

用户资料库与 AI 助手都涉及用户数据与网络，发布流程必须把边界写死：

- **用户资料库不入包**：资料库默认在用户级目录（可项目级），只读挂载；应用只记录 SHA-256、元数据、版本与许可/再分发标记，不修改用户文件。资料库本身、用户文档与索引都不进入发布包、语料仓库或 Release 资产。
- **许可由用户负责，应用只记录**：导入时记录许可与"可再分发/不可再分发"标记；标记为不可再分发的资料不进入任何导出包、报告附件、corpus 或发布产物。报告引用只写文档号、版本、哈希与页码，不复述原文。
- **AI 默认关闭、需显式同意**：首次启用 AI 必须由用户确认"哪些内容会发送到 DeepSeek"；API key 存在 settings（仅属主可读 0600）或环境变量，**不写入场景文件、日志、发布说明或安装包**；可一键清除 key 与会话。CI 与发布构建只使用 mock provider，不调用真实 DeepSeek API，也不需要 API key。
- **不捆绑模型权重、不代下载**：不随包分发模型权重；不静默下载资料、内核或模型。无 key/离线时 AI 面板明确降级，资料库与校验功能不受影响。
- **AI 不自动执行**：AI 只能建议命令（id + params），执行必须经用户确认并走正常命令路径；发布验证要覆盖"建议不自动执行"与"引用带文档号/版本/哈希"。

## mathlib 与 knowledge/skills 发布

mathlib 是公共库，knowledge/skills 是系统自描述数据，二者都随版本发布并需可审计：

- **mathlib 公共库**：纯 Rust，MIT OR Apache-2.0；独立 SemVer（0.x），版本记录在 crate 元数据与公式注册表。每个公开公式必须有 FormulaSpec（id、符号/LaTeX、算法出处、假设与适用范围、输入输出单位、实现路径、公开测试向量、used_by）。发布前运行 `cargo xtask mathlib`：缺出处、缺测试或缺 used_by 即失败，`docs/mathlib.md` 目录必须无漂移。是否发布到 crates.io 或提升到 craft-libs 由 owner 决定；一旦发布，breaking 变更升 MINOR 并写迁移说明。应用发布说明记录所用 mathlib 版本与公式注册表版本。
- **knowledge 包与 skills**：knowledge pack 有 pack 版本与 schema 版本；12 个对象 skills 各有 id/版本，由 CommandSpec 与对象 schema 生成，禁止手写副本。发布前运行 `cargo xtask skills`，无漂移才允许发布；MCP 只读资源带版本。knowledge/skills 当前编译进二进制、不单独分发；若将来单独分发，需 owner 决定并补 SHA-256、许可与安装说明。
- **STK 导入限制与不写回**：`.sc` 是场景文件夹、无公开 schema；V0.1.0 只做只读、best-effort 导入，保真分级并逐项报告未知/不支持内容，**绝不写回 STK 文件**，不承诺完整保真。发布说明必须写明这些限制与导入报告的位置；`.sc` 不进入保存/导出路径；测试与样例只用自造场景文件夹，不提交真实 STK 项目或其生成物。
- **许可与出处**：mathlib 的出处引用书/论文/标准，不粘贴原文；knowledge/skills 的内容来自本仓库 CommandSpec/schema 与文档，不复制 STK 帮助文本。发布说明与 NOTICE 记录 mathlib 版本与许可。

## 英文文档、字体与套件注册

发布包与发布门还必须覆盖文档、字体与套件身份：

- **英文正式文档**：中文是工作语言，英文是发布语言；`docs/en/` 镜像正式文档，人工审校，术语与中文一致。CI 检查中英两套齐全、状态行与修订历史同步、无缺页与死链；机器翻译只是草稿，不得直接发布。发布说明与安装包内的文档链接指向英文正式文档，中文文档随仓库提供。
- **字体取自 craft-fonts**：`storytold/craft-fonts` 是可选构建输入（`CRAFT_FONTS_DIR`），不是 Cargo 依赖；仓库不放字体文件。发布构建记录 manifest（family/style/scripts/licence/SHA-256）并随包附 OFL-1.1 许可；无字体时回退系统字体，不因缺字体失败或崩溃。字体与许可同时记入 [ATTRIBUTION.md](../ATTRIBUTION.md) 与 [NOTICE](../NOTICE)。
- **套件注册**：STKCraft 作为 ArtCraft 套件社区成员注册：launcher catalog 条目（id/显示名/tagline/品牌色/repo/bundle `io.stkcraft.app`）、桌面入口、文件类型（`.stkcraft`、TLE、OEM、`.sc`；"打开方式"提供，不抢占默认）。V0.1.0 只做只读发现与注册，跨应用 Launch{app,args}/互调留 V0.2；只允许用户显式启动，不自动安装、不自动运行、不在无同意时把数据发给其他 app。桌面入口、MIME、AppStream metainfo、Info.plist 与 WiX 注册片段见 `packaging/`（未接线，不签名）；安装路径、校验命令与 M16 接线步骤见[桌面、文件类型与 AppStream 片段](#桌面文件类型与-appstream-片段packaginglinuxpackagingmacospackagingwindows)；发布前用 launcher 的 catalog/注册检查验证。
- **版本兼容**：launcher catalog 与各 app 的版本兼容声明随发布更新；bundle id 固定为 `io.stkcraft.app`；WiX UpgradeCode 与文件类型注册保持稳定。

## 形式化证明门与 Lean 工具链

- `stkcraft-formal` 是 Lean 4 形式化层（pinned mathlib4 commit），只做开发期定义与证明，**不进入产品二进制**；Lean 源文件属仓库代码，但不违反“native app Rust only”——它不进入产品，ADR-0007 记录该例外。
- 发布前 owner-run `cargo xtask lean`：在 pinned mathlib4 上跑 `lake build`，确认 10–15 个核心恒等式 proved、核心 FormulaSpec 的 `lean`/`proofStatus` 与证明清单一致；结果写入发布检查表。Lean 构建不进共享 CI（house rule 11），CI 只检查 `formal/` 清单与公式引用一致性。
- **不捆绑、不链接 Lean 工具链或运行时**：发布包与安装包不含 Lean、mathlib4、缓存或证明产物；mathlib4 与 Lean 4 均为 Apache-2.0，只作为开发期证明工具，pinned revision 记录在 `formal/` 清单与发布说明。
- 诚实边界：只证明核心恒等式（旋转/四元数、坐标变换、开普勒根唯一性、椭球、区间算术等），不证明 SGP4/HPOP 全算法；未证明公式标 `unproved`，不可形式化的写明原因，发布说明不得声称“全部公式已形式化”。


## 签名与公证

签名密钥与证书由 **owner 提供**，V0.1.0 发布前完成。全部密钥放在仓库的 `release` environment（只能由 `release` 分支部署），不放在组织级或仓库级 Actions secret；缺失密钥时构建不失败，只产出未签名产物并给出告警，但**未签名的 Windows/macOS 包不得发布**。

| 用途 | 密钥/账号 | 说明 |
|---|---|---|
| macOS 证书 | `APPLE_CERTIFICATE`、`APPLE_CERTIFICATE_PASSWORD`、`KEYCHAIN_PASSWORD` | Developer ID Application 证书（base64 `.p12`），导入临时 keychain |
| macOS 公证 | `APPLE_ID`、`APPLE_PASSWORD`、`APPLE_TEAM_ID` | `notarytool submit --wait`，app 与 dmg 分别公证并 staple |
| Windows 签名 | `AZURE_TENANT_ID`、`AZURE_CLIENT_ID`、`AZURE_CLIENT_SECRET`、`AZURE_SIGNING_ENDPOINT`、`AZURE_SIGNING_ACCOUNT`、`AZURE_CERT_PROFILE` | 优先 Azure Trusted Signing |
| Windows 备选 | `WINDOWS_CERTIFICATE`、`WINDOWS_CERTIFICATE_PASSWORD` | owner 提供 `.pfx` 时用 signtool，SHA-256 + RFC 3161 时间戳 |
| 静态分析 | `SONAR_TOKEN` | sonarcloud 工作流；缺失时该检查跳过并告警 |

流程与验证：

- macOS 由内向外签名（可执行文件 → app → dmg），启用 hardened runtime 与安全时间戳；不使用 `--deep`。公证后校验 `codesign --verify --strict`、`stapler validate`、`spctl -a -vvv`。公证失败是发布阻断项。
- Windows 先签两个 exe，再用 WiX 生成 MSI 并签 MSI；验证 `signtool verify /pa /v` 并确认发布者名称。arm64 包与 x64 用同一套签名逻辑。
- Linux、FreeBSD、Web 不做代码签名；用 `SHA256SUMS.txt` 与 HTTPS 保证完整性；AppImage 的 zsync 元数据允许增量更新，但更新来源必须是官方 Release。
- 签名是可选项的"要么完整、要么明确缺失"：每个签名 job 在摘要里写清"已签名/未签名"；出现 `::warning::` 指向缺失密钥时，不发布该平台产物。
- owner 的准备工作：申请/续期 Developer ID 与 Azure 证书；创建 `release` environment 与分支规则；若使用大 runner，把仓库加入 runner group；确认 Apple 公证账号可用。

## CI 工作流

所有工作流调用 `storytold/craft-common-actions`（@main，使用其输入与 secrets），本仓库不新增自有 job。共享工作流缺能力时，在 craft-common-actions 开 issue，不在本仓库写新 job。CI 的本地等价命令是 `cargo xtask ci`。

| 共享工作流 | 触发 | 作用 | STKCraft 注意事项 |
|---|---|---|---|
| ci | push main、PR | fmt、clippy `-D warnings`、测试（含数值回归、闰秒边界、CCSDS 一致性、mathlib 出处/回归、skills 漂移、资料库索引与 AI mock/降级）、文档中英镜像检查、formal 引用一致性、layers、wasm、assets、parity、i18n-report | 任一项失败不得合并；不通过 `cargo fmt` 的 PR 由作者修 |
| release | push release、手动 dispatch | 构建全部产物，刷新贡献者统计（refresh-contributors），创建/更新 **草稿** GitHub Release | 只有 `release` 分支能部署签名 environment；其它分支的 dispatch 是 dry run |
| freebsd | 手动、release 调用 | 启动 FreeBSD 14.3 虚拟机，构建并测试，产出 `.pkg` | 无 FreeBSD 官方 runner；只回传 `dist/release` |
| nix | PR、release 可选 | flake 检查与开发环境构建 | 保证可复现构建；不在 nix 中做签名 |
| windows-arm64 | release 调用、手动 | 构建 arm64 并在 Windows 11 ARM 上安装、运行、卸载 | 交叉构建后必须实机验证；失败阻断 arm64 产物 |
| packaging-lint | 改动打包文件或工作流时 | actionlint、shellcheck、PowerShell 解析、桌面/AppStream/Flatpak 校验 | 不改 CI；只改打包脚本 |
| sonarcloud | push main、PR | 静态分析与覆盖率 | 需要 `SONAR_TOKEN`；缺失时告警不阻断（V0.1.0 前补齐） |

分支与发布模型：

- `main` 只通过 PR 合入；`release` 由 release-managers 与组织管理员维护，禁止直接开发。
- 版本 bump 在分支上做（`cargo xtask version set`），合并到 `main`，等 CI 绿后再把 `main` 快进到 `release` 并推送，触发 release 工作流。
- 手动测试构建：在 `release` 上 dispatch release 工作流并带 `version` 输入（如 `0.1.0-rc.1`）；在其它分支 dispatch 只构建不签名的产物，不产生草稿。
- 发布门：`cargo xtask ci` 全绿、9 条验收门证据齐全、mathlib/公式出处与 skills 校验通过、形式化证明门通过、STK 导入保真报告与不写回确认、资料库/AI 降级验证通过、英文文档与字体/套件注册检查通过、签名密钥齐全、发布说明核对。与 STK 的 oracle 测量不在 CI 中运行，单独由 owner 记录；真实 DeepSeek 请求也不在 CI 中运行。

## 发布说明与 RFC-0017 fragments

发布说明同时服务用户与维护者，内容必须可核查：

- 标题与一句话定位；版本号与发布日期；对照的 STK 基线（Ansys STK 13.1.0，2026 R1）。
- 新增能力、修复、已知问题与缺口；文件格式 schema 变化与迁移说明；CLI/控制通道/MCP 的接口变更。
- 验证信息：三平台 9 条验收门结果、CCSDS 一致性与内核结果、mathlib 与 skills 校验结果、形式化证明结果（proved 数、pinned mathlib4 revision）、资料库索引与 AI 降级结果、闰秒边界测试、英文文档与字体/套件注册检查、内核清单与 SHA-256（若该版本涉及）、签名/公证状态、`SHA256SUMS.txt` 校验方法。
- 数据与隐私说明：AI 的默认关闭、发送范围、key 存放与清除方式；资料库只读与不可再分发标记；本版本不包含用户资料、内核与模型权重。
- 可审计信息：mathlib 版本与公式注册表版本、knowledge pack 与 skills 版本、时间政策版本（CGPM-2026 冻结）、字体 manifest 与套件注册版本、STK `.sc` 导入的保真分级与限制说明。
- 证明信息：形式化层恒等式清单、proved/unproved/not-formalizable 数量、pinned mathlib4 revision、`cargo xtask lean` 结果；不得声称证明 SGP4/HPOP 全算法。
- 文档与字体：英文正式文档链接与审校状态；字体来源（craft-fonts）与 OFL 许可；不得把中文工作文档当作发布文档。
- 对标数字变化：若 [parity-checklist.md](parity-checklist.md) 或 [target-app-parity.md](target-app-parity.md) 更新，给出 delta 与实测/目标标注；未实测的精度与性能不得写成"已达标"。
- 贡献者：指向 About 窗口与 [contributors.md](contributors.md)，不在此列名单。

RFC-0017 的进度片段放在 `docs/progress.d/`（格式见 [docs/progress.d/README.md](progress.d/README.md)）：每个 PR 只新增一个片段，文件名 `<issue>-<branch-slug>.md`，内容是一行进度日志；PR 不直接改 [ROADMAP.md](../ROADMAP.md) 的进度日志。发布时由维护者运行 `cargo xtask progress --write` 合并片段，并据合并后的日志与 PR 标题整理发布说明；发布后归档已合并片段（删除）。CI 拒绝重复 id、空文件与格式错误的片段。

发布说明的硬规则：不出现"由 agent 生成"之类的署名（house rule 15）；不夸大（"业界领先""即将支持"禁用）；不承诺未排期的日期；已知缺陷必须写，不能只写亮点。

## 发布检查表

发布经理按顺序执行；agent 不创建 `release` 分支、tag 或 GitHub Release，发布动作由人完成。

1. 版本 bump：在分支上运行 `cargo xtask version set X.Y.Z`（预发布加 `-rc.N`），提 PR、通过 review、合并到 `main`；等 `main` 的 CI 全绿。
2. 验收门证据：核对 9 条工作流在 Windows/macOS/Linux 的命令输出、截图、commit 与日期；核对启动 < 2 s、SGP4 参考测试、1,000 颗 × 7 天 × 60 s < 10 s 的记录。
3. CCSDS/NAIF 一致性：运行 CCSDS 一致性套件与内核回归（SPK/PCK/FK/LSK/CK/meta），记录通过/跳过与失败原因；失败阻断发布。
4. 数值与 mathlib 回归：核对 SGP4、坐标、访问回归；运行 `cargo xtask mathlib`，确认每个公开公式有出处/测试/used_by，`docs/mathlib.md` 无漂移。
5. 形式化证明门：owner 运行 `cargo xtask lean`，确认 `lake build` 在 pinned mathlib4 上通过、10–15 个恒等式 proved、FormulaSpec 的 `lean`/`proofStatus` 与清单一致；确认发布包不含 Lean 工具链/运行时；结果记入检查表。
6. 工程格式与 knowledge/skills：核对 STK `.sc` 导入逐项保真报告与"不写回"检查；确认 `.stkcraft` 往返一致；运行 `cargo xtask skills` 确认 12 个对象 skills 无漂移；记录 knowledge pack 与 skills 版本。
7. 时间政策：运行闰秒边界测试（历史闰秒、2027-05-19/20、冻结后无 23:59:60），确认 CCSDS 时间码/ADM/TDM/NAIF LSK 使用冻结表；写死算法即阻断。
8. 资料库与 AI 降级：导入样本资料库，核对哈希/索引/版本/许可标记；在无 key、断网、错误 key 三种场景验证明确降级、无内容外发、命令建议不自动执行。
9. 英文文档：运行 `cargo xtask docs`，确认 `docs/en/` 与中文一一对应、状态行/修订历史同步、无缺页/死链；确认人工审校签收；机器翻译稿不得发布。
10. 字体与格式：确认仓库无字体文件，发布构建记录 craft-fonts manifest 与 OFL 许可；无字体回退系统字体；状态行/表格/命名检查通过。
11. 套件注册：确认 launcher catalog 条目、桌面入口、文件类型（`.stkcraft`/TLE/OEM/`.sc`）注册正确；运行 `appstreamcli validate --no-net packaging/linux/io.stkcraft.app.metainfo.xml` 并确认 AppStream id 与 bundle id 一致、0 error；注册片段在 `packaging/`（未接线前只做片段校验）；只读发现可用；跨应用调用未启用（V0.2）。
12. 包内容检查：确认发布包不含 CCSDS PDF、SPICE 内核二进制、用户资料/索引、模型权重、字体文件或任何 API key；`SHA256SUMS.txt` 只覆盖发布产物。
13. 密钥与权限：确认签名 secrets 齐全、`release` environment 与分支规则生效、sonarcloud token 可用；CI 与打包环境没有 DeepSeek API key。
14. 发布说明草稿：由合并 PR 与 `docs/progress.d/` 片段生成，附 parity delta；使用固定模板（Features/Fixes/Performance/Docs/Parity delta/Known gaps/Security）；确认无手写 CHANGELOG.md、无机器直译。
15. 触发构建：把 `main` 快进到 `release` 并推送，触发 release 工作流；记录 run id。
16. 等待全绿：所有 job 通过；逐条检查 `::warning::`，任何"未签名"告警都意味着不能发布该平台。
17. 验证 macOS：下载 dmg，`spctl -a -vvv -t install` 显示 Notarized Developer ID；打开 app 无 Gatekeeper 提示；跑验收门工作流 1，并验证资料库导入、AI 无 key 降级、STK 导入示例、字体回退。
18. 验证 Windows：`signtool verify /pa /v` 通过；安装、双击打开 `.stkcraft`、`stkcraft --version`、`stkcraft-cli --version`、卸载；arm64 在 ARM 机器上重复一遍。
19. 验证 Linux/FreeBSD/Web：`sha256sum -c` 校验；AppImage 与 deb/rpm 各装一次；FreeBSD 解包 `.pkg` 后运行 CLI；Web zip 解压后本地起静态服务器，在 WebGPU 浏览器打开；确认 Web 版不请求内核、资料库仅只读小库、无 STK 目录导入、AI 不联网。
20. 检查草稿 Release：tag 指向要发布的 commit、产物齐全、文件命名符合规则、`SHA256SUMS.txt` 覆盖全部产物、包内容/降级/导入/文档/字体/套件检查记录在案。
21. owner 抽查（可选但建议）：用 STK 13.1.0 对同一场景比较数值输出，记录差异；结果 7 天内补进 [target-app-parity.md](target-app-parity.md)。
22. 发布：在 GitHub 上 publish 草稿；rc 标 pre-release；发布后不再覆盖该版本。
23. 发布后更新：ROADMAP 进度日志、[roadmap.md](roadmap.md) 修订历史、[hardware-parity.md](hardware-parity.md) 状态列、[target-app-parity.md](target-app-parity.md) 实测数字；同步英文文档与修订历史；归档片段。
24. 公告与观察：公告只给已发布事实与升级注意；观察 14 天崩溃/安装/数据损坏/隐私报告，进入回滚判断。

## 回滚与热修

回滚判定（任一即触发）：安装失败率高、启动崩溃、场景数据损坏、签名/公证失效、传播/坐标/访问出现系统性数值错误、闰秒政策错误（冻结后仍出现 23:59:60 或偏移错误）、公式出处/测试错误或 skills 与命令不一致、STK 导入写回/损坏用户文件、英文文档缺失或机器翻译误发、字体许可/回退错误、套件注册错误、形式化证明状态与实际不符、许可或合规问题、AI key 泄露或资料被未经同意外发、发布包误含用户资料/内核/规范库。发布后发现问题，不在原版本上"打补丁覆盖"。

- **撤回**：由 owner 决定是否把 Release 标记为"已撤回"或删除资产；GitHub 上已发布的 tag 不覆盖。发布说明保留并加撤回说明，指向可用的上一版。发布包误含规范库/内核/用户资料、AI key 泄露、内核清单校验和错误、mathlib 出处错误或 STK 导入写回，同样按撤回处理并优先修复。
- **热修**：从 `release` 切 hotfix 分支，PATCH 升版（例如 0.1.1），走完整检查表（签名、公证、安装/卸载验证一样不能省），发布新 PATCH；热修不得改变文件格式 schema。
- **回滚到上一版**：保留上一版的产物链接与 SHA256；用户可从 Releases 页面下载旧版；若旧版也有问题，按热修流程处理，不做"静默替换"。
- **严重安全问题**：按 [SECURITY.md](../SECURITY.md) 的流程处理；必要时先撤下产物、再发公告、再修复；不隐瞒影响范围。
- **回滚验证**：撤回或热修后重跑受影响的验收门工作流与性能基准；把事故原因、影响版本、修复版本写入发布说明与 [gaps.md](gaps.md) 的稳定性分组。
- **事后复盘**：记录触发条件、检测方式、响应时间与改进项；改进项进入下一 MINOR 的工作列表，不写"以后注意"。

## Revision history
| 日期 | 变更 | 摘要 |
|---|---|---|
| 2026-11-08 | minor | Windows 便携打包补 `CRAFT_FONTS_DIR`/`-FontsDir` 传递、`BUILD-INFO.txt` 字体行、zip 条目自检与 `<zip>.sha256`；releasing 补字体/SHA256/包内容说明 |
| 2026-11-08 | minor | 新增 AppStream metainfo 片段（`packaging/linux/io.stkcraft.app.metainfo.xml`：id/name/summary/description/categories/urls/developer/provides/releases 0.1.0）；releasing 补安装路径、desktop/MIME/AppStream/WiX 校验矩阵与 M16 接线步骤、已知缺口 |
| 2026-11-08 | minor | 新增桌面与文件类型注册片段（Linux desktop/MIME、macOS Info.plist、Windows WiX fragment；app id `io.stkcraft.app`、显示名 `STKCraft`、`.stkcraft`/`.tle`/`.oem`/`.sc`；不构建、不签名）并补校验与限制说明 |
| 2026-11-08 | minor | 新增 packaging/ 本地无签名打包脚本（Windows 便携 zip、Linux tar.gz；版本与 SHA/日期注入、dry-run、错误处理），发布产物表补使用说明 |
| 2026-11-08 | minor | 第六轮设计更新：新增“形式化证明门与 Lean 工具链”节（stkcraft-formal/pinned mathlib4、owner-run cargo xtask lean、不捆绑 Lean 运行时、发布包不含工具链、诚实边界）；发布门改为 9 条验收 + 形式化证明门；检查表扩为 24 步；回滚补证明状态不符 |
| 2026-11-08 | minor | 第五轮设计更新：版本/变更记录规则（无 CHANGELOG.md、release notes 由合并 PR + parity delta、固定模板）；新增“英文文档、字体与套件注册”节（docs/en 人工审校与 CI 门禁、craft-fonts/OFL/无字体入库、launcher catalog/桌面入口/文件类型、只读发现与不自动启动）；发布门改为 8 条验收 + 文档/字体/套件检查；检查表扩为 23 步 |
| 2026-11-08 | minor | 第五轮设计更新：新增“mathlib 与 knowledge/skills 发布”节（公共库独立 SemVer、FormulaSpec 出处门禁、skills 生成校验、knowledge pack 版本、STK 导入限制与不写回）；发布门改为 7 条验收 + mathlib/skills/STK 导入验证；检查表扩为 19 步；回滚补公式错误与 STK 写回 |
| 2026-11-08 | minor | 第三轮设计更新：新增“资料库与 AI 数据”节（资料库/用户资料不入包、许可与不可再分发标记、AI key/consent、不捆绑模型与不代下载）；发布门改为 6 条验收 + 资料库/AI 降级验证；检查表扩为 18 步；回滚判定补隐私与误含用户数据 |
| 2026-11-08 | minor | 第二轮设计更新：新增“规范与内核数据”节（本地规范库与 SPICE 内核不入发布包、内核清单/校验和/许可署名、失败行为）；CCSDS 一致性测试与包内容检查纳入 17 步发布检查表；CI 测试项与发布说明补一致性结果 |
| 2026-11-08 | major | 评审修订：STK 基线改为 13.1.0（2026 R1）；bundle id 改为 io.stkcraft.app；贡献者统计改由 refresh-contributors 工作流刷新 |
| 2026-11-08 | major | 初版：SemVer 0.x 与 V0.1.0 定义、发布产物表（Windows x64/arm64、macOS universal、Linux、FreeBSD pkg、Web WASM）、签名与公证（owner 提供密钥）、共享 CI 工作流（ci/release/freebsd/nix/windows-arm64/packaging-lint/sonarcloud）、RFC-0017 片段、15 步发布检查表、回滚与热修 |
