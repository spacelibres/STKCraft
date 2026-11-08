# Progress-log fragments

This folder holds one fragment per pull request that changes the progress log, following
[RFC-0017](https://github.com/storytold/craft-contrib/blob/main/rfcs/0017-progress-doc-fragments.md).
Pull requests never edit the `## Progress log` section of [`ROADMAP.md`](../../../ROADMAP.md)
directly, so two open pull requests cannot conflict there.

## Naming

`<issue>-<branch-slug>.md`, for example `123-access-interval-tolerance.md`. The issue number alone
is not an id: another pull request for the same issue would collide. The branch slug keeps it
unique, and CI rejects a duplicate id.

## Contents

The file holds the entry exactly as it should read in the log: a single table row line, for example

```text
| 2026-11-08 | 访问区间求解器支持仰角约束与事件细化（F5, #123） |
```

An empty file or a fragment that does not join fails `cargo xtask ci`.

## Joining

The committed log plus the unjoined fragments are the document. `cargo xtask progress` prints them
joined; a maintainer's `--write` moves the fragments under the heading, newest first, and deletes
them. Only the joiner edits the log heading and the status line.