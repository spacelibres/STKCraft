# 贡献者记录（contributors）

> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** major · **Target:** Ansys STK 13.1.0（2026 R1 基线）

本文件描述 STKCraft 如何在 About 窗口记录贡献者、`contributors/people.toml` 与 `contributors/contributors.json` 的机制、署名政策与流程。设计阶段这两个文件尚未创建，M0 时建立；规则先于实现。相关文档：[ATTRIBUTION.md](../ATTRIBUTION.md)（资产许可）、[NOTICE](../NOTICE)（第三方声明）、[AGENTS.md](../AGENTS.md)（house rules）、[releasing.md](releasing.md)（发布流程）、[roadmap.md](roadmap.md)（版本规划）。


**当前状态，2026-11-10：** 已创建 `contributors/people.toml`，按本人授权记录 @spacelibres 的公开名称 SpaceLibre.cn，授权来源记录在 PR #1；不填写真实姓名/邮箱或其他人的条目。统计生成和 About 接入仍为计划，下文原“文件未创建”描述保留为历史设计背景。

## 设计原则

- **默认署名，增强自愿。** 有提交就自动以 GitHub 用户名出现；真实姓名、显示名是本人自愿提供的增强，不是署名的前提。
- **本人维护本人。** 只有贡献者本人可以添加或修改自己的名字条目；维护者不代填、不猜测、不复制。
- **两件事分开。** 贡献者记录回答"谁做了贡献"，[ATTRIBUTION.md](../ATTRIBUTION.md) 回答"资产从哪来、什么许可"。两者不能互相替代。
- **离线且可审计。** 数据编译进二进制，运行时不读磁盘、不联网；原始统计可从提交历史与生成脚本复现。
- **记录不等于评价。** 提交数、行数只是统计，不用于排名、绩效或招募筛选。

## 机制

### 两个文件

- `contributors/people.toml`：贡献者本人选择展示的名字。**每人只添加自己的条目**，并在自己的 PR 中提交；维护者只能在该人明确要求时代为添加，并在 `consent_source` 记录来源（issue 或 PR 链接）。
- `contributors/contributors.json`：按 GitHub 用户名的提交统计，由 craft-common-actions 的 `refresh-contributors` 工作流刷新；**禁止手改**。发布前刷新一次，使 About 数字与发布 commit 一致；仓库里的副本允许落后于最新提交。
- 两个文件都由 UI crate 的构建脚本编译进二进制；运行时不读磁盘、不访问网络，桌面与 Web 版内容一致。仓库中不保存生成后的中间产物。

### About 展示

- 位置：About 窗口的 Contributors 页。入口：macOS 应用菜单 `STKCraft ▸ 关于 STKCraft`、各平台 Help 菜单的 `Contributors…`、以及关于对话框内的链接。Web 版使用同一份编译数据。
- 视图：字符流（grab bag，名字连续滚动）与表格两种，顺序一致；切换语言不改变排序规则，只改变标签文字。
- 排序：按名字、PR 数、提交数、新增行、删除行、行数差、二进制资产增删、首次/末次提交日期；升序/降序可切换；按名字排序时大小写不敏感并忽略 `@`。
- 名字切换：**用户名 → 显示名 → 真实姓名** 三态循环；某态缺失时回退 `@username`，不显示空白。
- 空数据：显示说明文字（"尚无贡献者记录；贡献后自动以 GitHub 用户名列入"），不显示示例或占位名字，不崩溃。
- 隐私：不展示邮箱、IP、地理位置；只展示公开的用户名与本人在 `people.toml` 中提供的字段。

### 字段

`people.toml` 的条目以 GitHub 用户名为键，字段全部可选：

| 字段 | 必填 | 含义 | 备注 |
|---|---|---|---|
| `[people.<username>]` | 是 | 条目键 | 与 GitHub 用户名一致，匹配时大小写不敏感 |
| `real_name` | 否 | 真实姓名 | 仅在本人明确提供时填写；不做核实 |
| `display_name` | 否 | 显示名/昵称 | 可用中文、日文、化名；不得冒充他人 |
| `sync_github_name` | 否 | 布尔 | 为真时使用 GitHub 公开资料名作为显示名 |
| `consent_source` | 否 | 链接 | 维护者代加时必填，指向本人提出要求的 issue/PR |

`contributors.json` 的每行统计：GitHub 用户名、合并 PR 数、提交数、新增行、删除行、新增二进制资产数、删除二进制资产数、首次提交日期、末次提交日期。统计规则写进 `refresh-contributors` 工作流的说明：不把合并提交算作贡献、按差异计算增删行、二进制资产按仓库属性识别、生成文件与锁文件的大段变化不计入行数（避免失真）、重命名按重命名检测处理。

## 与 ATTRIBUTION.md 的区别

两个文件经常被混淆，职责不同：

| 文件 | 记录什么 | 谁维护 | 用途 |
|---|---|---|---|
| `contributors/people.toml` | 人名、昵称（本人提供） | 贡献者本人，在自己的 PR 中 | About 展示，属于荣誉记录 |
| `contributors/contributors.json` | 提交统计（工作流刷新） | craft-common-actions 的 `refresh-contributors` 工作流 | About 展示，属于统计记录 |
| [ATTRIBUTION.md](../ATTRIBUTION.md) | 资产、字体、图标、纹理、星历/数据来源与许可 | 添加资产的人在同一个 PR 中 | 许可合规；`cargo xtask assets` 强制检查 |
| [NOTICE](../NOTICE) | 版权与第三方声明 | 维护者 | 分发合规 |
| [LICENSE-APACHE](../LICENSE-APACHE)、[LICENSE-MIT](../LICENSE-MIT) | 代码许可（MIT OR Apache-2.0） | 维护者 | 使用与再分发条款 |

规则：

- 代码贡献者记录与资产许可是两件事。一个人可能只出现在 `people.toml`（只写代码/文档），也可能同时出现在 `ATTRIBUTION.md`（同时提供了资产）——后者必须由本人在同一 PR 中写清作者、来源与许可。
- 不把贡献者名字写进 `ATTRIBUTION.md`，除非此人确实是资产作者；也不把资产许可信息写进 `people.toml`。
- `ATTRIBUTION.md` 的缺失是 bug（资产没有许可记录）；`people.toml` 的缺失不是 bug（用户名已经默认署名）。
- About 窗口不展示许可文本；许可信息只在 `ATTRIBUTION.md`、`NOTICE` 与发行包内的许可文件中。

## 贡献类型与记录方式

| 贡献类型 | 是否进入 About | 记录方式 | 备注 |
|---|---|---|---|
| 代码 | 是 | 提交统计自动生成 | 以 GitHub 用户名计 |
| 文档 | 是 | 同上 | 文档 PR 同样计入 |
| 翻译 | 是 | 同上；翻译质量在 PR review 中确认 | 语言目录的提交 |
| 测试/语料 | 是 | 同上；语料仓的提交单独统计 | 主仓库与 corpus 仓分开 |
| 资产（图标/纹理/字体引用） | 是（提交）+ 必须进 ATTRIBUTION | 提交统计 + 资产行 | 缺 ATTRIBUTION 行是 bug |
| issue 报告、评审、设计讨论 | 否 | 发布说明文字感谢 | 机制边界，如实说明 |
| 运行 agent 完成的工作 | 是（归属运行者） | 以人的提交计 | 不记录 agent 署名（house rule 15） |

## 署名政策

- **默认署名**：任何有提交的人都自动以 `@username` 出现在 About，无需申请。真实姓名、显示名是可选增强，不是署名前提。
- **只允许本人条目**：任何人只能添加/修改自己的条目；维护者也只能在本人明确要求时代为添加，并在 `consent_source` 记录来源。**绝不猜测名字**：不从 git 配置、提交作者、GitHub 资料、邮箱或其它仓库推断；不复制别人的条目。
- **删除**：本人可以在任意 PR 中删除条目或把字段置空；下一次统计生成与构建后不再显示。已发布二进制中的历史内容无法更改，这一点如实说明。
- **改名**：GitHub 用户名变更后，统计可能分裂为两行；本人在 PR 中说明并由维护者在统计生成时合并，`people.toml` 的键同步更新。历史提交的作者名不因改名而改写。
- **隐私**：不收集邮箱、电话、地址；GitHub 用户名本身是公开信息；可以只用用户名匿名贡献。不展示提交邮箱，不在日志里打印个人信息。
- **机器与 agent**：以运行 agent 的人为责任主体（house rule 1），提交作者必须是人；仓库不记录 agent 署名（house rule 15）。About 不设"Models"页，也不展示 `Co-Authored-By` 中的模型名。
- **不排名**：About 可排序，但项目不以提交数评价贡献；设计、评审、测试与文档同样重要。
- **合规**：署名不代表版权转让；代码许可仍为 MIT OR Apache-2.0，贡献者保留版权。资产署名与许可见 [ATTRIBUTION.md](../ATTRIBUTION.md)。

## 流程

1. 贡献者以 PR 形式提交代码、文档、翻译或资产；PR 通过 review 后合并。
2. 合并后，下一次 `refresh-contributors` 工作流刷新时自动出现 `@username` 行，无需任何操作。
3. 想要更多署名：本人编辑 `people.toml`，添加 `[people.<username>]` 条目，字段为 `real_name`、`display_name`、`sync_github_name`（全部可选），随自己的 PR 提交。
4. 维护者 review 只检查三件事：条目是否由本人提交、字段是否为空或明显错误、是否有多余的个人信息；不核实真实姓名（无法核实，也不应核实）。
5. 构建时两个文件编译进二进制；`refresh-contributors` 刷新后校验 JSON 可复现、与提交历史一致；About 显示。
6. 发布前重新生成统计；发布说明的致谢指向 About 与 [contributors.md](contributors.md)，不另列名单。
7. 移除请求：本人提交删除条目的 PR，合并后下一次构建生效；若涉及已发布版本，按下一条说明。
8. 已发布版本中的 About 数据随二进制固化，删除条目不会改变旧版本；如需从旧版本移除，只能发新版本，并在发布说明中说明。

## 初始状态与 V0.1.0 目标

- 当前 `contributors/people.toml` 与 `contributors/contributors.json` 均不存在；M0 创建空文件与生成脚本。
- About 窗口在空数据时显示说明文字，不显示伪造的示例名字，不崩溃。
- 不预填 owner 或任何人的名字；owner 若要展示真实姓名，也由本人提供并记录 `consent_source`。
- V0.1.0 的验收：About 可打开、可切换两种视图、可按列排序、名字切换与回退正确；空列表与单条数据都不崩溃；二进制中不含邮箱；Web 版与桌面版显示一致；`refresh-contributors` 工作流在 CI 中可重复刷新且无差异（除时间戳外）；`people.toml` 的占位条目与非法字段被 CI 拒绝。
- 文档要求：新增贡献者流程写进贡献指南；PR 模板提醒"只添加自己的条目"；评审者不代替贡献者填写姓名。

## 常见问题

- **我可以只用 GitHub 用户名吗？** 可以，默认就是这样；不需要任何额外文件。
- **可以用化名吗？** 可以，`display_name` 任意（不得冒犯或冒充他人）；真实姓名永远不是必填。
- **可以显示中文名吗？** 可以，UTF-8 直接写入，不做音译、不转拼音；名字的显示顺序按本人提供的原样。
- **为什么 About 里没有我？** 先确认提交已合并；再确认统计已重新生成。纯 issue/评审贡献不会出现，这是机制边界。
- **删除后别人还能看到吗？** 新构建不再显示；已发布版本的二进制不可更改，需发新版本才能覆盖。
- **公司/组织可以署名吗？** 组织不作为独立字段；可以在发布说明中致谢组织，个人署名仍以人为单位。
- **为什么不做贡献者排行榜？** 会诱导刷量、伤害协作；排序只是查看方式，不是评价体系。

## Revision history
| 日期 | 变更 | 摘要 |
|---|---|---|
| 2026-11-08 | major | 评审修订：contributors.json 改由 craft-common-actions 的 refresh-contributors 工作流刷新，不再使用 cargo xtask stats |
| 2026-11-08 | major | 初版：设计原则、people.toml 与 contributors.json 机制与字段、About 展示与排序、与 ATTRIBUTION.md/NOTICE/LICENSE 的区别、贡献类型表、署名政策（只允许本人条目、不猜名字、改名与删除）、贡献流程、初始状态与 V0.1.0 验收、常见问题 |
