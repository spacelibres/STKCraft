> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** major · **Target:** Ansys STK 13.1.0（2026 R1 基线）

# ADR 0005：mathlib 公共库与 knowledge/skills 单一事实源

- **状态：** 已接受（2026-11-08）
- **日期：** 2026-11-08
- **范围：** V0.1.0 起（C15/C16）
- **相关：** [architecture.md](../architecture.md)、[mathlib.md](../mathlib.md)、[knowledge-and-skills.md](../knowledge-and-skills.md)、[ai.md](../ai.md)、[ADR 0003](0003-standards-library-and-deepseek.md)

## 背景

用户提出三条要求：建立自己的数学公式库 mathlib（公共库），每个公式必须有算法出处与应用位置；mathlib 要和 knowledge 结合；首先让 AI 能读懂我们的系统，每个对象都是一个 skill。

现状有三个问题。第一，公式散落在 frames、astro、access 等 crate 与文档里，出处只写在少数注释或论文笔记中，用户无法核查"这个数值用了哪本书的哪一页"，评审也无法判断实现是否忠实于假设。第二，命令、对象属性与文档各写一份，改动时容易漂移；AI 只能靠用户资料库做 RAG，对系统自身的命令、对象、约束一无所知。第三，对外解释"为什么是这个结果"缺少可引用的中间层：报告给数值，不给公式与出处。

约束同样明确：净室（只引用公开来源，不复制教科书/标准正文）、MIT OR Apache-2.0、不新增外部依赖、CI 可检查、AI 只读且不自动执行。mathlib 与 knowledge 必须在不破坏这些约束的前提下同时服务人类核查与 AI 理解。

## 决策

### 1. mathlib：公共库 + 出处门禁

- **定位。** 新 crate mathlib（L0/L1，纯 Rust，MIT OR Apache-2.0），既是公式注册表，也是按域参考实现；成熟后可作为公共库提升到 craft-libs。它只依赖 time、math、serde，不依赖业务 crate，不引入 LaTeX 排版引擎。
- **每条公式一个 FormulaSpec。** 字段包括：id（点分，如 astro.sgp4.initl）、名称、领域、符号与 LaTeX 源、出处（作者、年份、书名/论文/标准号、章节或页码、DOI/URL）、假设与适用范围、输入/输出与单位、实现路径、测试（公开测试向量或独立推导）、used_by（crate/命令/对象 skill）、已知限制与版本。
- **出处门禁。** cargo xtask mathlib 检查：每条公开公式有 FormulaSpec、有出处、有测试、used_by 非空；id 唯一；生成 docs/mathlib.md 与注册表一致。链接只做格式检查，不联网。缺任一项，CI 失败。
- **引用可见。** 报告、UI 与 AI 引用公式时显示 id 与出处；没有出处的公式不得进入公开 API。mathlib 的版本随应用发布，公式 id 一经公开不重命名。
- **来源规范。** 优先公开标准与公开文献；引用章节/页码/DOI，不复制正文、表格或推导全文。测试向量优先用公开测试集（如 SGP4 公开集），否则写独立推导与数值对照。

### 2. knowledge/skills：单一事实源，生成而非手写

- **事实源划分。** CommandSpec 是命令的唯一事实源（engine）；对象 schema 是属性的唯一事实源（scenario）；FormulaSpec 是公式的唯一事实源（mathlib）。knowledge 只汇总与索引，skills 只做对象视角的投影。
- **knowledge pack。** 版本化 JSON，包含：命令目录、对象 schema、mathlib 注册表、skills 注册表、架构/标准/格式文档索引、knowledgeVersion 与生成时间。cargo xtask knowledge 生成并校验每个条目都能回溯到注册表；与源码不一致时 CI 失败。
- **对象 skills。** 每个对象一个 skills/<object>/skill.json：id、version、objectType、properties（属性 schema）、commands（CommandSpec id 与参数摘要）、constraints、examples、docs、formulas。V0.1.0 覆盖 12 个对象：Scenario、Satellite、Facility、Target、AreaTarget、Sensor、Constellation、Chain、Access、Coverage（占位）、Planet、Star。
- **生成与校验。** cargo xtask skills 从 CommandSpec 与对象 schema 生成 skill 并比对；手写或过期内容被 CI 拒绝。示例必须通过 schema 校验、自造，不复制 STK 帮助或 DevKit 示例。
- **人类与 AI 共用。** UI 的知识/技能面板、CLI 的 knowledge 检索、MCP 的只读资源与 AI 读的是同一份包；不存在"给 AI 的一份、给人看的一份"。

### 3. AI 只读消费，不自动执行

- AI 回答前先读 system.knowledge：确认 knowledgeVersion 与当前二进制一致；按问题定位对象 skill 与命令；需要公式时回查 mathlib；引用格式含 doc/formula/skill 三类。
- 命令建议必须同时通过 CommandSpec schema 与对应 skill 的 properties 交叉校验；不通过的建议不显示为可执行按钮。执行仍由用户确认后走 engine.execute，AI 不直接调用 engine。
- AI 默认关闭、consent 与 key 规则沿用 [ADR 0003](0003-standards-library-and-deepseek.md)；knowledge 与 mathlib 是本地只读数据，不需要网络，也不因 AI 关闭而不可用。

### 4. 许可、发布与版本

- mathlib 以 MIT OR Apache-2.0 发布，可作为公共库单独发布或提升到 craft-libs；发布前 API 与 FormulaSpec schema 需稳定。
- 出处是引用事实，不是复制内容；FormulaSpec 与 docs/mathlib.md 列出作者、年份、章节/页码与 DOI/URL，不收录受版权保护的正文。
- knowledge pack 与 skills 是构建产物，随应用版本发布；knowledgeVersion、skill version 与 mathlib 版本三者独立演进，CI 校验交叉引用一致。
- 知识包不含用户数据；用户资料库与 AI 会话不进入知识包，也不随应用发布。

### 生成流程与文件布局

- 仓库内：mathlib 的 FormulaSpec 与实现按域组织；skills 输出到 skills/<object>/skill.json 并附 schema/examples/docs；knowledge 输出为可重建的 system.knowledge 与索引元数据。
- xtask 顺序：mathlib → skills → knowledge，前者是后者的输入；cargo xtask ci 依次运行三者，任一失败即拒绝合并。
- 版本：mathlib 用 semver，公式 id 稳定不重命名；knowledgeVersion 随内容哈希单调递增；skill version 按对象独立递增，三者在 CI 中交叉校验。
- 失败信息必须可定位：缺出处/缺测试/usedBy 为空时报公式 id；skill 漂移时报具体字段 diff；knowledge 回溯失败时报条目路径与来源注册表。

## 实施顺序与验收

- **M13（mathlib）。** 先把 frames/astro/access 中既有公式登记为 FormulaSpec 并补出处与测试，再补新公式；xtask mathlib 从第一天起就是门禁，避免"先写实现后补出处"。
- **M14（knowledge + skills）。** 由 M13 的注册表与既有 CommandSpec/schema 生成 skills 与知识包；接 UI/CLI/MCP 的只读检索与 AI 的 system.knowledge 读取；覆盖 12 个对象 skills。
- **验收。** 第 9 条验收门要求：mathlib 每个公式有出处/测试/使用点；每个对象 skill 与 CommandSpec 一致；AI 能按 skill 回答并引用；全部在 Windows/macOS/Linux 通过。
- **回归。** 公式测试向量、skills 生成一致性、知识包重建与检索冒烟都进 CI；真实 AI 调用仍只在 owner 环境评估，mock 覆盖引用与降级路径。

## 与净室、资料库和 AI 的边界

- **净室。** 公式出处是引用，不是复制；不把教科书/标准正文写进 FormulaSpec 或 docs；示例与测试向量自造或来自公开测试集，并注明来源。
- **资料库。** 用户资料库（standards）与系统知识包是两类数据：前者是用户内容，后者是项目生成物；AI 可以同时引用两者，但引用格式必须区分 doc 与 formula/skill。
- **AI。** AI 只读消费知识包，不修改、不生成注册表；命令建议必须经 schema 校验；默认关闭、consent 与不自动执行规则不变。知识包与 mathlib 在无 AI 时照常可用。

### 对现有 crate 的影响

- frames、astro、access 中已有的公式实现逐步登记进 mathlib：纯标量/几何/数值部分迁入或改为调用 mathlib，领域编排（对象、时间区间、访问求解）留在原 crate；mathlib 不做 IO，也不依赖对象模型。
- 迁移按域分批，每一步用同一组测试向量对照迁移前后结果；数学语义不在迁移 PR 中改变，避免"顺手改公式"掩盖回归。
- usedBy 由 xtask 回填（哪些 crate/命令/skill 引用该公式）；调用方不得复制公式实现，评审中发现重复实现即要求迁移。
- 迁移的验收标准是数值结果在既有容差内一致；任何差异必须给出原因与新的测试向量。

### 发布与版本策略

- mathlib 在 API 与 FormulaSpec schema 稳定后按 semver 独立发布，可作为 craft-libs 成员；在此之前随应用版本发布。
- FormulaSpec schema 版本化：新增可选字段为 minor，改变既有字段语义为 major；公式 id 稳定，废弃公式保留标记与替代 id。
- knowledge pack 随应用发布，knowledgeVersion 单调递增；skills 不单独发布，由构建生成；docs/mathlib.md 由 xtask 生成，发布说明列出新增/变更的公式 id。
- 发布检查：xtask mathlib/skills/knowledge 全绿、docs 与注册表一致、引用链接格式有效；发布包不含用户资料、AI 会话或知识包之外的私有数据。

### 目标收益（target）

| 指标 | 目标 | 说明 |
|---|---|---|
| 公开公式可审计率 | 100% | 每条有出处、测试、usedBy，门禁检查 |
| skill 与 CommandSpec 一致率 | 100% | 生成 + CI 校验，手改被拒 |
| AI 对象问题引用率 | 100% | 回答附 skill/formula 引用，无证据直说 |
| 生成物重建一致性 | 100% | knowledge 与 skills 可从注册表重建 |
| 人工检索可用性 | 与 AI 相同 | 无 AI 时同一知识包可用 |

这些是 target，交付后按实测替换；未实测前不写成已达成。

## 与其它 ADR 的关系

- **ADR 0001（净室）。** FormulaSpec 只引用公开来源，不复制正文；skills 的示例自造，不来自 STK 帮助或 DevKit 示例。mathlib 的出处审查与净室审查是同一套流程。
- **ADR 0002（CCSDS/内核）。** CCSDS 与 NAIF 文档是公式的公开来源之一；内核读取的插值与坐标转换公式可在 mathlib 登记出处，但实现仍属 ephem/frames。
- **ADR 0003（资料库与 DeepSeek）。** 资料库是用户内容，知识包是项目生成物；AI 可以同时引用两者，但必须区分 doc 与 formula/skill 引用；consent、默认关闭与不自动执行规则不变。
- **ADR 0004（工程格式）。** .sc 导入只填充 scenario 对象，不改变公式与知识包；导入报告与公式出处是两条独立的可审计线。

## 后果

- **工时。** V0.1.0 的 M13（mathlib）65–105 agent-hours、M14（knowledge + skills）70–105；计入 V0.1.0 合计 1,260–1,950，全量 3,840–5,890。
- **可审计性。** 每个数值可追溯到公式 id 与出处；每个命令/属性可追溯到 CommandSpec 与对象 schema；每个 AI 回答可追溯到文档/公式/skill 引用。9 条验收门中的第 7 条直接检查这些性质。
- **防漂移。** skills 与 knowledge 是生成物，手改会被 CI 拒绝；命令、属性、公式变更必须同步注册表与生成物，评审成本下降。
- **AI 可信度。** AI 不再只靠资料库泛泛回答，而是先读系统知识包；"这个对象有哪些属性/命令/约束/公式"有确定答案，引用可核验。无 AI 时人类检索同一包，能力不被 AI 绑架。
- **成本与风险。** 公式出处整理是长期工作，需要领域评审；来源准确性、版本与失效链接需要周期性检查；skill schema 演进需要迁移；知识包体积与生成时间随对象/命令增长；AI 仍可能误用公式或过度自信，缓解手段是强制引用、无证据直说、不自动执行。
- **口径一致。** 以上工时、维度目标与验收门与全项目统一口径一致，进度与里程碑见 [ROADMAP.md](../ROADMAP.md) 与 [roadmap.md](../roadmap.md)。
- **公共库价值。** mathlib 可被其他 Craft 项目复用；MIT/Apache 与纯 Rust 使其可独立发布，但必须先稳定 API 与出处 schema。

**结论。** mathlib 与 knowledge/skills 的价值不在"多一个库"，而在让每个数值、每条命令、每个对象定义都能被引用与校验；AI 只是这些可校验事实的第一个消费者。

## 替代方案

**A. 公式继续散落在各 crate 与文档里，只写注释。** 否决。理由：无法机械校验出处与测试，评审不可审计；用户与 AI 都拿不到统一引用；改实现时注释最容易过期。

**B. mathlib 只做注册表，公式实现留在各业务 crate。** 否决（V0.1.0）。理由：注册表与实现容易脱节，used_by 无法自动回填；公共库复用价值低；测试无法集中在公式层。实现与注册表同库，才能让 xtask mathlib 同时检查实现与出处。

**C. 手写 skills，不从 CommandSpec/schema 生成。** 否决。理由：必然漂移；AI 会读到过期命令/属性；评审无法保证一致。生成 + CI 校验是唯一可持续方式。

**D. 从 STK 帮助或 DevKit 抓取内容生成 skills。** 否决。理由：版权与净室规则；帮助文本不可复制；生成物必须来自本项目注册表与自写示例。

**E. 用外部数学/轨道库替代 mathlib。** 否决。理由：外部库没有统一的 FormulaSpec/出处/单位/used_by，许可也未必在白名单；轨道实现必须由公开规范与测试向量驱动。mathlib 的价值正是"可审计"，不是"多一个数学库"。

**F. 训练/微调模型来学习系统，而不是知识包 + RAG。** 否决。理由：隐私、成本、可更新性与可解释性都更差；模型会过时且无法引用；知识包 + 引用是更可控的方案。

**G. 立刻把 mathlib 拆到 craft-libs 独立仓库。** 暂缓（不是永久否决）。理由：API 与 FormulaSpec schema 尚未稳定；先在本仓库迭代，稳定后再按 craft-libs 流程发布。

## 参考

- Vallado, Fundamentals of Astrodynamics and Applications（SGP4 与轨道力学出处）
- SGP4 公开测试集：<https://celestrak.org/publications/AIAA/2006-6753/>
- IAU SOFA 文档（岁差章动等模型）：<https://www.iausofa.org/>
- IERS Conventions 2010：<https://www.iers.org/IERS/EN/Publications/TechnicalNotes/tn36.html>
- CCSDS 标准目录：<https://public.ccsds.org/>
- Craft house rules（净室、许可、生成物门禁）：<https://github.com/storytold/craft-contrib>
- Craft 共享库：<https://github.com/storytold/craft-libs>

## Revision history

| 日期 | 变更 | 摘要 |
|---|---|---|
| 2026-11-08 | major | 初版：mathlib 公共库与出处门禁、knowledge/skills 单一事实源与生成校验、AI 只读消费、许可与发布、后果与替代方案 |
