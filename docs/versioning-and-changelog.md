> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** major · **Target:** Ansys STK 13.1.0（2026 R1 基线）

# 版本控制与变更记录（Versioning & Changelog）

本文把 ArtCraft 组织（storytold）的版本规则落到 STKCraft。结论先说：**不提交 CHANGELOG.md**；版本只有一个来源；每次发布由 `release` 分支触发，release notes 由合并的 PR 生成，再附上 parity delta。这不是省事，而是让版本、说明和代码永远对得上。

## ArtCraft 的规则（已核实）

| 规则 | 内容 | STKCraft 的落点 |
|---|---|---|
| 版本唯一来源 | 根 `Cargo.toml` 的 `[workspace.package] version`；`cargo xtask version` 读取、`cargo xtask version set X.Y.Z[-pre]` 修改；About/`--version`/构建都读它 | 同左；任何文档不得另写版本号 |
| 发布触发 | `main` 升版本后 push 到 `release` 分支；CI 构建签名产物并创建/更新 **draft** GitHub Release | `release` 分支保护；`STKCraft v<version>` |
| 预发布 | `X.Y.Z-rc.N`；`workflow_dispatch` 可做测试构建 | RC 不进正式发布；产物带 `-rc.N` |
| 变更记录 | **没有 CHANGELOG.md**；release notes 由合并 PR 生成；再附 `docs/parity-checklist.md` 的 diff 作为 parity delta；进度日志用 `docs/progress.d/` 片段（RFC-0017） | 同左；见下节模板 |
| 产物 | `<app>-<version>-<platform>-<arch>.<ext>` + `SHA256SUMS.txt`；macOS 公证、Windows 签名、Linux/FreeBSD/Web 全平台 | 同左 |
| 应用标识 | 官方 app 用 `ai.storyteller.<app>`；社区 app 可自带 bundle id | 本项目独立：`io.stkcraft.app`；若日后被接纳为官方 ArtCraft app，owner 再决定是否改 `ai.storyteller.stkcraft` |
| 安装器 | WiX UpgradeCode 固定不变；文件类型在 Info.plist/WiX/MIME 注册 | 固定 UUID + `.stkcraft`/`.sc`/`.tle`/`.oem` 关联 |
| 代码格式 | `rustfmt.toml`（max_width=150、use_small_heuristics=Max）、`clippy.toml`、CI 的 fmt/clippy/tests/assets/layers/wasm/parity | 同左 |

## 版本号语义

- SemVer `0.y.z`：V0.1.0 是核心系统（见 ROADMAP）；MINOR 表示新增能力/范围，PATCH 表示修复；0.x 阶段允许文件格式迁移，但迁移必须在前一个 MINOR 完成。
- 版本号只出现在根 `Cargo.toml`；`docs/releasing.md`、About、CLI、安装器由 `cargo xtask version` 读取，不复制。
- 政策/数据版本（`leapSecondPolicy`、`ccsdsProfileVersion`、`knowledgeVersion`、`skill version`）独立于应用版本，写在项目文件与报告里，不混用。

## 发布流程（摘要）

1. 在 `main` 上完成变更并通过 `cargo xtask ci`。
2. `cargo xtask version set X.Y.Z`（RC 用 `X.Y.Z-rc.N`），提交。
3. push `main` → `release`（`git push origin main:release`）。
4. CI 构建全平台产物与 `SHA256SUMS.txt`，创建/更新 draft release。
5. 维护者生成 release notes（见下节）、核对 parity delta、检查包内容（不含规范库/内核/用户资料/字体/API key）。
6. 手工 publish；发布后同一版本 CI 不再改写。

## Release notes 模板（STKCraft）

由合并的 PR 自动汇总，按标签分组；人工只做核对与补充“已知问题”，不重写事实：

```text
STKCraft v<version>

## Features
- <PR title> (#N)

## Fixes
- <PR title> (#N)

## Performance
- <PR title> (#N)

## Docs / Standards
- <PR title> (#N)

## Parity delta
- 功能广度 <prev>% → <now>%（<n>/540）
- 就绪度 <prev>% → <now>%
- 新增/关闭的 gaps 行：<ids>

## Known gaps / upgrades
- <known issue or migration note>

## Security / signing
- <advisory or signing note>
```

生成命令（示例，M9 起由 xtask 提供）：`cargo xtask release-notes --from v<prev> --to v<this>` 输出模板骨架；parity delta 来自 `git diff v<prev> v<this> -- docs/parity-checklist.md`。

## 规则与禁止

- 不提交 `CHANGELOG.md`；若外部需要单一文件，由发布流程**生成**为构建产物（不提交）。
- 不手写 release notes、不使用机器直译；所有条目来自合并 PR 与实测/文档更新。
- 发布说明不得夸大：未实现的写“planned/unsupported”，未实测的写“unverified”。
- 修复类必须给 issue/PR 编号；安全类按 SECURITY.md 流程单独处理。
- 一个 PR 只做一件事；release notes 按 PR 生成，不按提交生成。

## Revision history

| 日期 | 变更 | 摘要 |
|---|---|---|
| 2026-11-08 | major | 初版：ArtCraft 版本规则、无 CHANGELOG.md、PR 生成 release notes + parity delta、模板与禁止项 |