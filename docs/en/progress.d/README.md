# Progress-log fragments

Each verified internal iteration must also update the product version and bilingual CHANGELOG. These fragments are supplementary progress inputs, not version records.

This folder holds one fragment per pull request that changes the progress log, following
[RFC-0017](https://github.com/storytold/craft-contrib/blob/main/rfcs/0017-progress-doc-fragments.md).
Pull requests never edit the `## Progress log` section of [`ROADMAP.md`](../../../ROADMAP.md)
directly, so two open pull requests cannot conflict there.

## Naming

`<issue>-<branch-slug>.md`, for example `123-access-interval-tolerance.md`. The issue number alone
is not an id: another pull request for the same issue would collide. The branch slug keeps it
unique. Duplicate IDs must be rejected by the planned validator; this is not currently implemented.

## Contents

The file holds the entry exactly as it should read in the log: a single table row line, for example

```text
| 2026-11-08 | 访问区间求解器支持仰角约束与事件细化（F5, #123） |
```

Nonempty content, unique identifiers and valid table rows are required by the intended process. The current xtask does not implement the fragment validator or progress joiner; CI success does not establish these checks.

## Joining

The committed log plus unjoined fragments retain historical progress material. The planned `cargo xtask progress` joiner is not currently implemented. Maintainers reconcile current phase and acceptance with inspected evidence and the active project plan. Future joining must preserve chronology and avoid deleting unreviewed fragments.
