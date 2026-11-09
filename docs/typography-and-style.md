> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** major · **Target:** Ansys STK 13.1.0（2026 R1 基线）

# 字体与统一格式（typography-and-style）

STKCraft 的视觉与文档遵循 ArtCraft / Craft 系列的统一规则：字体来自系统或 `storytold/craft-fonts` 的可选运行时输入，字体文件不入库；图标由代码绘制；颜色与字号来自唯一的 `theme::Tokens`；文档有统一状态行、标题层级、表格、代码围栏与修订历史；代码用统一的 rustfmt/clippy 配置。V0.1.0 的字体接入与格式统一计入 M16（30–50 agent-hours），其中 L12 字体 8–12、L13 格式检查 3–5；V0.1.0 剩余 **1,260–1,950 agent-hours**、全对标剩余 **3,840–5,890**（[gaps.md](gaps.md)）。本文的字体渲染、字号与对比度数值都是 `target` 或 `estimated`，没有实测。

相关文档：图层与 UI 壳见 [architecture.md](architecture.md)；文档语言与英文镜像见 [documentation.md](documentation.md)；版本、release notes 与命名见 [versioning-and-changelog.md](versioning-and-changelog.md)；界面验收见 [ui-parity.md](ui-parity.md)；本地化规则见 [localization-parity.md](localization-parity.md)；套件品牌色与图标见 [suite-integration.md](suite-integration.md)。

## 字体来源与许可

- **唯一来源是 `storytold/craft-fonts`。** 字体文件、`OFL.txt` 与 manifest 都在该仓库；STKCraft 仓库**不放任何字体文件**，`cargo xtask assets` 会拒绝误入的 `.ttf`/`.otf`/`.woff2`。
- **许可为 OFL-1.1。** 外部分发字体时必须随资源携带对应许可证与来源；本仓库不包含这些字体。
- **运行时输入。** 原生程序运行时设置 `CRAFT_FONTS_DIR` 指向 craft-fonts 根目录，按 manifest 从磁盘读取；未设置时使用系统字体和界面框架的基础字体。该目录不是构建输入，不参与可执行文件打包。

### manifest 格式（8 字段）

`fonts/manifest.txt` 是默认字体清单；`fonts/latin-manifest.txt` 是可选的拉丁展示字体目录（16 family / 51 face，约 19.5 MiB，消费方可过滤 Adobe 字体）；`fonts/simplified-chinese-manifest.txt` 是**仅原生**可选的简体中文补充行（不得进入 wasm allowlist）。三者格式相同，一行一个字体，字段以 ` | ` 分隔：

| # | 字段 | 说明 |
|---:|---|---|
| 1 | `family` | 字体家族名，必须与加载时的拼写一致 |
| 2 | `style` | `Regular` / `Bold` / `Italic` / `Variable` 等 |
| 3 | `file` | 相对 craft-fonts 仓库根的文件路径 |
| 4 | `scripts` | ISO 15924 脚本标签，逗号分隔（如 `Hans,Latn`、`Jpan`） |
| 5 | `licence` | SPDX 许可，字体为 `OFL-1.1` |
| 6 | `licenceFile` | 相对仓库根的许可证文件路径 |
| 7 | `sha256` | 字体文件 SHA-256（当前运行时加载器尚未校验） |
| 8 | `source` | 固定 commit 的上游来源 URL |

当前原生加载器读取默认清单与可选 Latin 清单中的 Inter Regular/Bold；其他补充清单和清单哈希验证尚未实现。字体目录路径、文件格式、数量与大小均受限制；加载失败显示在“关于”信息中，并回退系统字体。Web 当前使用界面框架内置的基础字体，尚不支持外部 craft-fonts，中文覆盖范围尚未验证。

详细资源路径见 [资源加载](resource-loading.md)。

## 字号、行高与字重

字体家族沿用 Craft 系列：**Archivo**（620 字重、118% 宽度）用于标题与显示文字；**Inter** 用于正文（400/500/600）；**Geist Mono** 用于标签、按钮、编号、哈希与等宽数据（400/500/700）。字号与行高定义在 `theme::Tokens`/`theme.rs`，不得在面板里硬编码。

| 用途 | 家族/字重 | 字号（target） | 行高 | 说明 |
|---|---|---:|---:|---|
| 页面标题 | Archivo 620 / 118% | 32 | 1.15 | 每个窗口/页面一个 |
| 工作表标题 | Archivo 620 | 26 | 1.2 | 对话框/大卡片 |
| 对话框标题 | Archivo 620 | 22 | 1.25 | 不与窗口标题重复 |
| 章节标题 | Inter 600 | 18 | 1.3 | 面板内分组 |
| 正文 | Inter 400 | 14 | 1.5 | 表格单元格可降到 13 |
| 次要文字 | Inter 400 | 12 | 1.4 | 提示、状态、单位 |
| 标签/HUD | Geist Mono 500，全大写 | 11 | 1.2，字距 0.15 em | 分组标签、徽章 |
| 按钮 | Geist Mono 700，全大写 | 11 | 1.2，字距 0.12 em | 控件高度 34 px |
| 等宽数据 | Geist Mono 400/500 | 13 | 1.35 | 哈希、命令、代码 |

- 控件高度（按钮、输入框、筛选格）统一 34 px；间距基线 8 px（`item_spacing` 8×6），面板内边距 24 px。
- 行高按用途固定：正文 1.5、表格 1.35、标题 1.15–1.3；不允许为了“塞下”压缩行高。
- 可变字体按轴显式设权重（如 Inter 400/500/600、Archivo 620、Geist Mono 700），不依赖默认实例。
- 中文与英文混排时按同一字号与行高；不因语言切换改变布局语义，按钮/表头按最长语言预留宽度。

## 数字、表格与图表

- **等宽数字。** 所有数值列、时间列、坐标列启用 tabular figures（`tnum`）；表格与图表坐标轴的数字必须对齐，不因 `1` 与 `8` 宽度不同而跳动。
- **右对齐。** 数值列右对齐、表头右对齐；文本列左对齐；单位写在表头（`高度 (km)`），不重复写在每个单元格。
- **小数位固定。** 每列按场景/报告设置固定小数位；同一列不混用 1 位与 4 位；科学计数法统一 `1.234e-05`。
- **符号与分隔。** UI 显示用 U+2212 负号；CSV/TXT 导出用 ASCII `-`；数据表默认不加千位分隔，导出不带分隔符；角度、单位、时间格式遵循 [localization-parity.md](localization-parity.md)，不随界面语言变化。
- **哈希与标识符。** SHA-256、文档号、公式 id、命令 id、crate 名、DOI/URL 用等宽字体，禁止断行拆开；显示哈希取前 12 位时注明“前 12 位”。
- **图表标注。** 轴标签 11–12 px，图例 11 px，数据标签 11 px；单位写在轴标题；标注不遮挡数据点，超出画布时换行/引导线；不得只靠颜色编码（同时用线型/标记），状态色不单独承载语义。
- **导出。** PNG 需要实际字体；SVG 优先使用嵌入字体子集或把文字转路径（需确认许可），缺少字体时在导出报告中标注 `fontFallback`，不静默变形。

## 图标与品牌色

- **图标全部代码绘制。** 位于 `crates/ui-egui/src/icons.rs`，按 16/20/24 px 网格绘制，1.5 px 描边，使用 `currentColor`，深浅主题自动适配；不引入图标字体、第三方图标包、SVG 图标文件。
- **原创与净室。** 不复制任何厂商图标、纹理、字体、截图；地球与星空默认程序化生成；应用图标与字标是项目原创标记，许可记录在 [ATTRIBUTION.md](../ATTRIBUTION.md)。
- **品牌色。** STKCraft 的套件品牌色初值 `#0B6F88`（取自 README 徽章主色，`target`，注册前由 owner 确认并做对比度校验），只用于 launcher 卡片、应用图标与对外标识；**不用于状态色**，也不替代 UI 的 accent token。
- **theme tokens 唯一来源。** 颜色只来自 `theme::Tokens`，按名称使用；不得在面板里写字面量。基线（Craft 系列，target）：

| token | 浅色 | 深色 | 用途 |
|---|---|---|---|
| `bg` | `#F2F1EE` | `#121316` | 页面/卡片底色 |
| `sunken` | `#E9E8E4` | `#060607` | 凹槽、悬停、徽章底 |
| `ink` | `#101014` | `#F2F1EE` | 正文 |
| `inkStrong` | `#000000` | `#FFFFFF` | 标题 |
| `muted` / `faint` | ink 62% / 42% | ink 60% / 38% | 次要/三级文字 |
| `line` / `lineStrong` | ink 16% / 40% | ink 15% / 40% | 细线/强分隔 |
| `accent` | `#2D81FF` | `#2D81FF` | 主按钮、选中 |
| `accentInk` | `#1659C4` | `#74AAFF` | 链接、图标 |
| `good` / `warn` / `bad` | `#0A7563` / `#8A5800` / `#B3261E` | `#3FD6B8` / `#FFC14D` / `#FF6259` | 状态（配图标/文字） |

- 文本与背景对比度正文 ≥ 4.5:1、大字 ≥ 3:1；状态色必须同时有图标或文字；主题切换不得改变数据语义。craft-extensions 的主题只能映射到这些命名 token，并重新做对比度检查（见 [suite-integration.md](suite-integration.md)）。

## 文档统一格式

所有 `docs/` 下的正式文档遵守同一形状：

1. **状态行。** 第一行固定为 `> **Last reviewed:** YYYY-MM-DD · **Last updated:** YYYY-MM-DD · **Change:** major|minor · **Target:** Ansys STK 13.1.0（2026 R1 基线）`；日期用 ISO 8601，`Target` 是文档对标基线，不是 STK 版本号。
2. **标题层级。** 每篇一个 `#` 标题；`##` 为章，`###` 为节；不跳级（`#` 下不直接出现 `###`）；标题不带编号，靠锚点链接。
3. **表格。** 必须有表头与分隔行；列宽按内容；单元格内不用硬换行；数值列右对齐、文本列左对齐；同一表不混用两种单位。
4. **代码围栏。** 指定语言（`text`、`json`、`bash`、`toml`）；命令与路径用行内代码；不粘贴标准/帮助原文，不粘贴大段实现代码。
5. **链接。** 只用相对链接，可解析到仓库内文件；章节锚点用标题文本；不引用内部研报、研究目录或本机绝对路径。
6. **状态标注。** 未实测的能力写 `target`，估算写 `estimated`，实测写 `measured`，无法核实的精度写 `unverified`；不把 target 写成已达成。
7. **命名。** 仓库/二进制/包名小写（`stkcraft`、`stkcraft-cli`）；显示名 CamelCase（`STKCraft`）；app/bundle id 反向域名（`io.stkcraft.app`）；文档文件名小写 kebab-case；扩展名 `.stkcraft`。标识符不翻译。
8. **双语文档。** 根文档简体中文（owner 工作语言）；`docs/en/` 为英文正式镜像，供提交与发布；标识符、状态行字段名、命令 id 保持英文；状态行与 Revision history 两套同步；机器翻译只是草稿，人工审校后才能发布（见 [documentation.md](documentation.md)）。
9. **Revision history。** 每篇末节固定为 `## Revision history`，表格列 `日期 | 变更 | 摘要`；`major` 用于首版/结构性重写，`minor` 用于内容更新；不删除历史行。
10. **无未完成标记。** 不留未完成标记、占位文字或空白待办；未决内容写成明确的待核实项或风险。

## 代码格式

- **rustfmt。** `rustfmt.toml`：`max_width = 150`、`use_small_heuristics = "Max"`；`cargo fmt --all --check` 是 CI 第一步。
- **clippy。** `cargo clippy --all-targets -- -D warnings`；`clippy.toml` 允许测试内 `unwrap`/`expect`/`panic`/索引切片（`allow-*-in-tests = true`），`cognitive-complexity-threshold = 30`；非测试代码仍受生产 lint 约束。
- **永不禁用安全规则。** 每个生产 crate 根保留 `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]` 与 `unsafe_code = "forbid"`；不为格式检查删除 lint。
- **WASM。** `cargo xtask wasm` 必须通过；不使用在 wasm 上 trap 的时钟 API（用平台抽象层），文件/进程/OS 代码用 `cfg(not(target_arch = "wasm32"))`。
- **命名与命令。** 命令 id 点分小写（`scenario.new`、`propagate.compute`）；crate 名小写连字符；公开 API 有文档注释；注释写“为什么”，不写“是什么”。
- **生成物。** mathlib 目录、skills 与 knowledge pack 是生成物，手改会被门禁拒绝；每次内部迭代维护双语 CHANGELOG，正式 release notes 另按版本规则生成（见 [versioning-and-changelog.md](versioning-and-changelog.md)）。
- **CI。** `cargo xtask ci` 依次执行 fmt、clippy、测试、assets、layers、wasm、parity；文档检查（`cargo xtask docs`）与格式检查（`cargo xtask style --check`，`target`）在 V0.1.0 前接入。

## 检查与验收

| 检查 | 内容 | 失败处理 |
|---|---|---|
| FMT-01 | `cargo fmt --all --check` | 阻塞合并 |
| FMT-02 | clippy `-D warnings`、deny lint 未被删除 | 阻塞合并 |
| FMT-03 | 状态行存在且格式正确；Revision history 在末节 | 阻塞合并 |
| FMT-04 | 标题不跳级、一页一个 H1；表格有表头与对齐 | 阻塞合并 |
| FMT-05 | 代码围栏有语言；相对链接可解析；无内部研报引用 | 阻塞合并 |
| FMT-06 | 命名规则（仓库/二进制/显示名/app id/扩展名） | 阻塞合并 |
| FMT-07 | 中英文档成对存在、状态行与修订历史同步（M15） | 阻塞合并 |
| FMT-08 | 仓库无字体二进制；manifest 哈希与 `CRAFT_FONTS_DIR` 校验通过 | 阻塞合并/发布门 |
| FMT-09 | 对比度与主题 token 检查（UI 截图/自动化） | 发布前人工复核 |
| FMT-10 | 图标均代码绘制、无第三方图标资产 | 阻塞合并 |

**验收（V0.1.0，target）：** 无字体时可构建运行且界面可读；有 craft-fonts 时中英文按 manifest 渲染、缺字形有提示；所有颜色/字号来自 tokens；文档格式检查 0 失败；发布独立字体资源时携带对应字体许可证；截图与导出无字体导致的布局错误（在 Windows/macOS/Linux 各验证一次，Web 记录降级）。

## 与其它文档的关系

- [ui-parity.md](ui-parity.md)：界面结构、面板与交互验收；本文只定义字体、颜色、图标与文字规格。
- [localization-parity.md](localization-parity.md)：语言矩阵、术语表、日期/数字/单位规则；本文的字体与排印是其显示层。
- [documentation.md](documentation.md)：中英双文档、审校与 CI 检查；本文定义文档的格式规则。
- [versioning-and-changelog.md](versioning-and-changelog.md)：版本、release notes 与命名；本文的代码格式与生成物规则与其一致。
- [suite-integration.md](suite-integration.md)：套件品牌色、图标与 catalog 显示；本文的 token 与品牌色边界与其一致。
- [ATTRIBUTION.md](../ATTRIBUTION.md)：字体、图标与其它资产的许可记录。

## Revision history

| 日期 | 变更 | 摘要 |
|---|---|---|
| 2026-11-08 | major | 初版：craft-fonts 可选输入与 manifest/OFL/回退/CJK 策略、字号与行高、等宽数字与表格/图表标注、代码绘制图标与品牌色、theme tokens、文档统一格式与双语、rustfmt/clippy 与 CI 检查、验收标准 |
