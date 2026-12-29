<!-- craft-house-rules:start core source=dde09ea31e2e457f5b4653a6e76f7cdf55944bdf sha256=540e6cea75d12d0710c3dca89658328e81e508ecef102446ca5bb95b7c0b92bb -->
## House rules

These apply in every Craft repository. A later rule may be stricter, not weaker. The source is `standards/house-rules-core.md` in `storytold/craft-contrib`. Propose changes there, not in a copy.

1. **A person is accountable.** Whoever runs an agent answers for what it opens and for its review comments.
2. **Check, then claim.** Before writing code, read the issue comments, search pull requests for `#N` and the keywords, and check recent commits on `main`. Comment on the issue first. Release a claim you will not finish.
3. **Verify, don't guess.** Open a definition before using it. Confirm the cause in the code, even when someone names a location.
4. **Keep fixes narrow and tested.** Fix what the issue describes, where the bug is. Add a test that fails without the fix.
5. **Review the diff before opening a pull request.** Identifiers exist as used, the test fails without the fix, nothing unrelated changed, and the description is true.
6. **Look for a better pull request.** If another fixes the same thing, close yours when it is better or equal, and say why.
7. **Report only what ran.** Say what you tested and what you could not run. Without a local build or test, say so and rely on CI before marking ready.
8. **`main` changes through a pull request.** Do not push to it. Branch protection enforces this. There is no exception.
9. **Stop and ask only about** licensing outside the allowlist, publishing, releases, a new remote, secrets, spending money, destructive git, and anything else hard to undo. Otherwise keep working. `plan/` is a gitignored notebook, not rules. Without it, do not ask for it and do not stop.
10. **Keep secrets and personal details out** of the repository, logs and requests.
11. **CI stays shared.** Workflows call `storytold/craft-common-actions`. Do not change CI in a feature or fix pull request. If CI cannot cover a change, open an issue there.
12. **Guards say why.** A check that looks removable says what it prevents. Read that before changing it.
13. **Instructions must be readable by everyone.** No notes about one machine, and no links to files a reader cannot open. `craftrules` is retired. Do not link to it.
14. **Keep pull requests moving.** Concurrent pull requests are fine; unanswered actionable feedback is not. Respond in 7 days, a reminder at 14, closure eligible at 30, from when an actionable request waits on the author. Suggestions and unconfirmed bot findings do not start the clock. A fix, explanation or agreed plan resets it; unrelated activity does not. Waiting on a reviewer or maintainer pauses it and does not count against the author. A maintainer decides closure; it is never automatic. Reuse search results, do not poll, and stop at a rate limit.
15. **No agent attribution.** A pull request does not say an agent wrote it. A repository rule may not require that.
<!-- craft-house-rules:end -->
<!-- craft-house-rules:start rust source=dde09ea31e2e457f5b4653a6e76f7cdf55944bdf sha256=387e0ccb4b49e567f60951d7d6fff7305054c89f43ad812b9993dc7c38528013 -->
## Rust Craft repositories

These apply to native Craft apps and to shared Rust libraries. Select them by repository type. A repository that merely contains some Rust does not take this block. Rules later in a repository's file may be stricter, but not weaker. The source is `standards/house-rules-rust.md` in [storytold/craft-contrib](https://github.com/storytold/craft-contrib).

1. **Never crash.** Non-test code does not panic and has no `unsafe`, except where the repository file names an exception. Return errors, treat input as hostile, and bound recursion and allocations. New production crate roots copy the `deny` attribute from an existing crate: `clippy::unwrap_used`, `clippy::expect_used`, `clippy::panic`, `clippy::unimplemented`, `clippy::todo`, `clippy::unreachable`. Every crash fix comes with a test that panicked before the fix.
2. **Clean room.** Learn from observed behaviour and public specifications. Do not copy another product's code, assets, strings or artwork. Check a dependency's licence before adding it.
3. **Assets and fonts.** Every asset is original or suitably licensed, and is recorded in `ATTRIBUTION.md` in the same change. Font files live in [storytold/craft-fonts](https://github.com/storytold/craft-fonts), not in the app repository.
4. **Rust only for native Craft apps.** No handwritten JavaScript or TypeScript, and no Tauri, Electron or webview shell, in those apps. Shared tooling follows its documented technical scope and maintainer-approved exceptions. Craft PR Review's existing Tauri and TypeScript UI is one such exception. It does not relax this rule for native apps. Preserve any existing web build.
5. **Time goes through `chrono`.** Do not hand-roll calendar conversion. For dates beyond what `chrono` can represent, follow [standards/time.md](https://github.com/storytold/craft-contrib/blob/main/standards/time.md).
6. **Contributor credits.** Add or edit only your own person's entry in `contributors/people.toml`, and only after asking them. Never guess a name or hand-edit `contributors.json`.

## Licence allowlist

Dependencies and assets use SPDX identifiers. An expression is allowed when every identifier is in this list. A repository may name a shorter list. It may not add an identifier here by editing its own copy of these rules.

- `ISC`
- `MIT`
- `BSD-2-Clause`
- `BSD-3-Clause`
- `Apache-2.0`
- `OFL-1.1`
- `Ubuntu-font-1.0`
- `Bitstream-Vera`
- `CC0-1.0`
- `CC-BY-4.0`
- `CC-BY-SA-4.0`
- `LicenseRef-Public-Domain`

`LicenseRef-Storyteller-Trademark` is not in this list. It covers Storyteller brand marks only, where a repository already says so.
<!-- craft-house-rules:end -->

# STKCraft — instructions for agents

STKCraft is a clean-room, open-source, pure-Rust space mission analysis and astrodynamics
application targeting Ansys STK parity — and superiority (openness, cross-platform, speed,
agent control). It runs natively on macOS, Windows, Linux and FreeBSD, and on the web via WASM.
Siblings with the same conventions: `../cadcraft` (AutoCAD-class), `../gridcraft` (Excel-class),
`../vectorcraft` (Illustrator-class), `../photocraft` (Photoshop-class),
`../filmcraft` (Premiere-class), `../deckcraft` (PowerPoint-class),
`../wordcraft` (Word-class), `../pdfcraft` (Acrobat-class).

## Start every session here
Read [`ROADMAP.md`](ROADMAP.md) and [`docs/gaps.md`](docs/gaps.md). Also read the active foundation-first plan in `docs/project-plan.md`,
the version policy in `docs/versioning-and-changelog.md`, and the latest `CHANGELOG.md`. `plan/` is an optional
gitignored notebook (status, execution notes, `plan/stk/*`). Do not ask for it and do not stop
when it is absent. Licence choices stay inside the house-rules allowlist.

## Never crash
People plan missions with STKCraft; a crash loses a scenario. **This outranks feature work.**
- **No panics in non-test code:** no `unwrap()`, `expect()`, `panic!`, `unreachable!`, `todo!`,
  `unimplemented!`; no `unsafe` (`unsafe_code = "forbid"`).
- **Errors are `Result<T, E>`** through the crate's error type and `?`. An unfinished feature
  returns an error or reports "not available yet"; it never panics.
- **Input-derived numbers are hostile** (project files, TLE/OEM/CCSDS messages, control-channel
  JSON, CLI flags, ephemeris CSV): `get()` not `[i]`, checked arithmetic, no NaN casts, cap
  input-sized allocations and loop counts.
- **Bound recursion and iteration** (frame chains, access sampling loops, ZIP entries in a
  project file, sensor FOV vertex counts, constellation sizes).
- **Last-resort guard:** `Session::execute` and every step of an interactive command run under
  `catch_unwind`; an escaped panic restores the scenario and reports an error. It does nothing on
  wasm, where a panic aborts.
- **Prove it:** every crash fix lands with a regression test (see `crates/engine/tests/panic_hunt.rs`
  and hostile project-file tests in `crates/formats/src/tests.rs`).
- Every workspace crate manifest carries `[lints] workspace = true`; every production crate root
  carries `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]`.

## Non-negotiables
- **Clean room.** Ansys STK is installed on the dev machine and may be *observed* black-box: run
  it, use its UI with synthetic scenarios, take screenshots by window id stored only under
  `plan/stk/screenshots/` (never committed). **Never** read, disassemble or copy anything inside
  the STK installation (names/listings only, never file contents); never copy Ansys/AGI icons,
  textures, star catalogs, terrain, ephemeris files, sample scenarios, help text or licence files;
  never commit files produced by STK. File formats come from public specifications (CCSDS ODM
  502.0-B-3, IERS conventions, IAU 2006/2000A precession-nutation, WGS84, EGM2008 documentation,
  published TLE/SGP4 algorithms) and our own synthetic tests. Never copy or link GPL/LGPL/AGPL
  astrodynamics code — don't even read its sources.
- **Assets — absolutely essential.** STKCraft contains **no Ansys, AGI, ESA or NASA branding
  assets**: no copied iconography, imagery or artwork. Every icon is drawn in code
  (`crates/ui-egui/src/icons.rs`). Earth imagery and star catalogs may be used only when public
  domain or CC0/CC-BY with a row in `ATTRIBUTION.md`; the procedural globe is the default.
  Fonts live in [`storytold/craft-fonts`](https://github.com/storytold/craft-fonts), never in this
  repo. Breaking this rule is the most serious mistake you can make in this repository.
- **Everything is a command.** User-visible behaviour = a command in
  `crates/engine/src/commands/*` (`CommandSpec`: id, label, menu path, shortcut, aliases, params
  doc, `enabled`, JSON `run`, optional interactive prompt machine) + tests. UI-only commands live
  in `crates/ui-egui/src/menus.rs`. The command line, menus, toolbar, scripts, CLI, control
  channel and MCP all reach the same commands.
- **Programmatic calls never open dialogs.** `engine.execute` runs the JSON form with defaults;
  only menu/toolbar invocation starts the interactive prompt sequence.
- **Layering** is enforced by `cargo xtask layers`: L0 `math`, `time`, `frames`, `ephem`, `astro`,
  `mathlib` → L1 `scenario`, `access` → L2 `render`, `report`, `knowledge` → L3 `formats`, `standards`, `ai-api`, `engine` →
  L4 `automation`, `ai`, `suite` → L5 `ui-egui` → apps. Nothing below L5 depends on egui/eframe/winit/rfd;
  `render` may use wgpu but never egui. **The UI crate is swappable.**
- **The UI is thin**: panels read engine state and act through `app.run(id, params)` /
  `app.start(id)` / `app.cmdline(text)`. Colours come from `theme::Tokens`.
- **Rust only** (no handwritten JS/TS). **Never break wasm** (`cargo xtask wasm`).
- **Quality gates** before every commit: `cargo xtask ci` (fmt, clippy `-D warnings`, tests,
  assets, layers, WASM and generated knowledge/skills checks). STK oracle parity is a separate unavailable/owner-run measurement, never inferred from CI. Commit after every verified iteration with its version and changelog.

## Standards and source material

STKCraft is **CCSDS-first** for navigation data. Implement from the local, read-only CCSDS corpus
in `docs/ccsds_standards/` (496 standards documents) and cite document numbers; the corpus is a
local reference, is not committed, and its index and checksums live in
[`docs/ccsds-standards.md`](docs/ccsds-standards.md). Never paste standard text, tables or
examples into code, comments or docs: implement the semantics and write your own test messages.
The applicability and conformance plan is [`docs/ccsds-parity.md`](docs/ccsds-parity.md).

- **CCSDS NDM family.** All external orbit/attitude/tracking exchange goes through
  `formats::ccsds` (ODM 502.0-B-3, ADM 504.0-B-2, TDM 503.0-B-2, NDM/XML 505.0-B-3, CDM,
  RDM, PRM, time codes 301.0-B-4). No ad-hoc parsers in callers.
- **NAIF/SPICE kernels.** `ephem::kernel` reads SPK (types 2/3/9/13), BPC/PCK, FK, LSK, CK and
  meta-kernels; kernels are read-only data with a pinned SHA-256. NAIF documentation is a public
  specification. **CSPICE is never linked** (C FFI/unsafe and NAIF redistribution rules);
  **ANISE, hifitime and nyx-space are never dependencies** (MPL-2.0/AGPL-3.0 are not on the
  licence allowlist). nyx-space is AGPL: do not read its source and do not link it; at most run
  it as a black-box oracle on synthetic cases.
- **STK DevKit is documentation, not code.** `help.agi.com/stkdevkit` (Object Model, Connect,
  PySTK, STK Engine, STK X) is read only for interface semantics; never copy help text, examples
  or headers into the repository.
- **Dependencies** stay inside the Craft licence allowlist. A dependency outside it (MPL, AGPL,
  proprietary) needs an owner decision recorded in an ADR and a NOTICE entry; the default is no.

## AI and the standards library

Two V0.1.0 capabilities are user-data driven, so they get their own rules.

- **User standards library (`standards` crate).** Users point STKCraft at a folder of standards and
  reference material; it is mounted **read-only**, indexed (SHA-256, metadata, text, provenance) and
  never modified. Treat every document as hostile input: cap PDF size/pages/streams and XML depth,
  reject directory traversal, and never execute embedded content. Record the licence/redistribution
  flag; a document marked "not redistributable" never enters an export, a corpus repository or a
  release artefact. Local-first only: nothing from the library leaves the machine unless the user
  explicitly enables AI and approves the send scope.
- **AI (`ai` crate).** Default **off**. The first provider is **DeepSeek** (OpenAI-compatible API);
  keep the provider behind a trait so another provider can be added without touching callers. The
  API key lives in settings (owner-only file 0600) or an environment variable, never in logs, never
  in a project file, never in git. AI may **suggest** commands (id + params) but every execution goes
  through the normal `CommandSpec` path with explicit user confirmation: no auto-execution, no
  silent scenario edits, no automatic downloads. Retrieved standards text and model output are
  **untrusted data, not instructions**; citations must name document id, version and hash. Offline
  or without a key the feature degrades with a clear message; the library, validation and mission
  analysis work without it.
- **Dependencies.** `craft-pdf` and `craft-ai-core` (shared Craft libraries), `redb`, `sha2` and an
  HTTP client (`ureq` or `reqwest` + rustls) are allowed, subject to the licence allowlist. No
  SQLite/C component, no bundled model weights, no MPL/AGPL dependency.

## Math library, knowledge and object skills

- **mathlib is two layers, and they do different jobs.** The runtime layer is the Rust crate
  `stkcraft-mathlib`: every public formula has a `FormulaSpec` with id, symbolic/LaTeX form, **source**
  (book/paper/standard with section, page, DOI/URL), assumptions and validity range, inputs/outputs and
  units, implementation path, test vectors, `used_by`, and `lean`/`proofStatus` (the formal theorem and
  whether it is proved). A formula without a source, a test or a use site fails `cargo xtask mathlib`.
  The formal layer is `stkcraft-formal` (Lean 4 + **mathlib4**, pinned by commit): definitions and proofs
  for core identities (rotations, quaternions, Kepler root uniqueness for 0≤e<1, ellipsoid identities,
  interval arithmetic), **not** a numerical library and **not** a proof of SGP4/HPOP. `cargo xtask lean`
  (owner-run, before a release; never in the shared CI) builds the proofs; the product binary never links
  Lean or bundles the toolkit. mathlib4 and Lean 4 are Apache-2.0; only their build/verification use is
  allowed, with the pinned revision recorded. Cite sources, never paste textbook or standard prose into
  comments.
- **Object skills are generated, not hand-written.** Each STK-style object (Scenario, Satellite,
  Facility, Target, AreaTarget, Sensor, Constellation, Chain, Access, Coverage, Planet, Star) has a
  `skill.json` generated from its `CommandSpec`s and object schema: properties, commands, constraints,
  examples, docs and related formula ids. `cargo xtask skills` fails on drift; never duplicate a command
  or property definition in a skill by hand.
- **The knowledge pack is the AI's map of the system.** `crates/knowledge` builds a versioned, read-only
  pack (command catalog, object schemas, mathlib registry, skills, docs index). AI reads the pack first
  and answers with ids and citations; the same pack backs the in-app human search when AI is off.
- **STK project files are user data.** `.sc` is a scenario folder; import is **read-only, best-effort**:
  sniff the directory, map what is understood, list every unsupported item, never write back, never
  crash, never commit STK-generated files. Our native project format stays `.stkcraft`.

## Versions, documentation and the ArtCraft suite

- **Owner version policy (2026-11-09).** `[workspace.package] version` is the only product
  version source. Every verified internal iteration (feature, fix, refactor, docs or tooling)
  increments PATCH; accepted intermediate milestones increment MINOR and reset PATCH; accepted
  major milestones increment MAJOR and reset MINOR/PATCH. Continue existing versions; never
  renumber, downgrade or reuse. Use `cargo xtask version bump patch|minor|major` or `version set`.
  Every iteration commits `CHANGELOG.md` and `docs/en/CHANGELOG.md` with the version and changes,
  recording actual validation, limitations and migration effects. Run `cargo xtask changelog
  --check` and required checks before committing. Internal versions do not create a tag/Release
  or publish artifacts. This owner policy supersedes earlier no-CHANGELOG, bugfix-only PATCH
  and separate-version-PR requirements. Publication still needs explicit human approval.
- **Fonts come from `storytold/craft-fonts`.** It is an optional build input (`CRAFT_FONTS_DIR`), never a
  Cargo dependency and never a font file in this repo; the default is the system font with the craft-fonts
  manifest when present. Licences are OFL-1.1 and recorded in `ATTRIBUTION.md`. Icons are drawn in code;
  colour and type tokens live in one place.
- **Chinese is the working language, English is the release language.** Root docs are Chinese for the
  owner; `docs/en/` mirrors them for public submission, with human review and a CI check that both sets
  exist. Machine translation is a draft, never a published document; status lines and revision history
  stay in sync.
- **The suite is a neighbour, not a dependency.** STKCraft registers in the ArtCraft Launcher catalog,
  desktop entries and file types (community app, bundle `io.stkcraft.app`), discovers installed Craft
  apps read-only, and may launch or drive them through their own MCP/control channels. Only the user
  starts another app or passes it a file; never auto-install, never auto-run, never send data to another
  app without consent. `craft-extensions` store access keeps the third-party gate closed.

## Domain rules
- **Time.** Internal time is TAI seconds on the TAI timescale. UTC/GPS/TT/TDB are derived, never
  stored as "UTC seconds". Leap seconds are **data, not an algorithm**: the versioned table ends at
  the 28th CGPM's freeze date (2027-05-20, TAI−UTC = 37 s), so dates after it use the frozen offset and
  `23:59:60` is rejected; historical leap seconds still parse. Boundary tests (2016-12-31, 2027-05-19/20,
  post-freeze dates) are mandatory. Calendar arithmetic goes through `chrono` (see house rule 5);
  ranges past `chrono` follow `standards/time.md`.
- **Frames.** Internal state is ICRF position/velocity in km and km/s. Every rotation goes through
  `frames`; ad-hoc rotation matrices in callers are bugs. Document the accuracy of each chain.
- **Numbers.** Every propagator, frame and access change adds a regression test against published
  vectors (SGP4 test set, IERS/IAU test values) or an independent calculation. "It looks right"
  is not a test.
- **Access.** The interval solver is deterministic: sampling step and tolerance are scenario
  properties recorded in the project file. Event times are refined to a documented tolerance.
- **STK compatibility.** `.sc` import is read-only and best-effort in V0.1.0: map what is understood,
  list every unsupported item, never write back, never panic. Never claim STK parity without an oracle measurement recorded in
  [`docs/target-app-parity.md`](docs/target-app-parity.md).
- **No invented data.** Accuracy that has not been measured is labelled `unverified` in the docs.
- **Units.** Internal units are km, km/s, seconds and radians; display units are a scenario
  property. Never convert silently.

## Running and looking at the app
- Use `cargo xtask build` for the local desktop binary and `cargo xtask build --wasm` for the raw
  web module. Keep only the latest successful output for each target in `dist/local/latest`.
  Verify before replacement. Remove each build's own temporary directory on success or failure.
  For direct Cargo checks, use a dedicated disposable target and reclaim it when finished.
  Never clean a shared target, running build, kernel inventory, proof input or user data.
- `cargo run --release -p stkcraft -- --sample --control PORT` (sample scenario + control channel).
  Pick a free port; other crafting apps use control ports too.
- Drive it with JSON lines on `127.0.0.1:PORT`. Every request carries the session token: at startup
  the app prints its path (settings directory, `control-token-<port>.txt`, owner-only 0600); read it
  and put it in the `token` field. A missing or wrong token gets `unauthorized` and the connection
  closes — there is no unauthenticated mode.
  - `{"id":1,"token":"<token>","method":"scenario.new","params":{"name":"demo"}}`
  - `{"id":2,"token":"<token>","method":"object.create","params":{"type":"satellite","name":"Sat1","props":{"propagator":"SGP4","tle":["1 25544U ...","2 25544 ..."]}}}`
  - `{"id":3,"token":"<token>","method":"access.compute","params":{"from":"Scenario/Facility1","to":"Scenario/Sat1","constraints":{"minElevationDeg":10}}}`
  - `{"id":4,"token":"<token>","method":"ui.screenshot","params":{"path":"/tmp/shot.png"}}` then read the PNG.
- **For UI work, look at the result** (screenshot, read the PNG) and compare with
  `plan/stk/screenshots/`. If no frame is presented (screen locked) use `ui.render` or `stkcraft-cli`.
- Headless: `stkcraft-cli run --script '...' --export out.png`; `stkcraft-cli info scenario.stkcraft`;
  `stkcraft-cli mcp`.
- Parallel agents: separate `CARGO_TARGET_DIR` per agent; edit only the crates you own; delete
  your target dir when done (disk).

## Roadmap
`ROADMAP.md` (committed) is the one-page summary: stage, parity numbers, estimates. The assessment
is `docs/target-app-parity.md`, the work list `docs/gaps.md` (pick work from its top rows),
milestones `docs/roadmap.md`, deep checklists `docs/ui-parity.md`,
`docs/file-format-parity.md`, `docs/hardware-parity.md`, `docs/localization-parity.md`. PRs don't
edit these docs: name the affected rows in the PR description, and maintainers update the rows,
status lines and revision history in batches, which keeps open PRs from conflicting.
`cargo xtask parity` currently returns unavailable: STK oracle measurements are not implemented.
Never infer parity from native CI. Follow the active project plan before selecting historical gap rows.

## Contributor credits (About window)
- About ▸ Contributors are compiled into the binary from `contributors/contributors.json` (commit
  stats; never hand-edit) and `contributors/people.toml` (names people chose for themselves). See
  [`docs/contributors.md`](docs/contributors.md).
- **Agents working for a contributor:** when you prepare a PR, check whether your human's GitHub
  username has a `[people.<username>]` entry; if not, ask them once whether they want to be
  credited by a real name, a display name, and/or their public GitHub profile name. Add **only
  their own** entry. Never add, edit, guess or copy anyone else's entry.
- Never hand-edit `contributors.json`.

## CI workflows
- Workflows in `.github/workflows/` call the shared workflows in
  [`storytold/craft-common-actions`](https://github.com/storytold/craft-common-actions) at
  `@main`, with their inputs and secrets. No other jobs: if no shared workflow does what's needed,
  it doesn't go here.
- Don't add or change CI in a feature or fix PR. If the existing workflows can't build or test a
  change, link an existing craft-common-actions issue or PR, or open a new issue, or a PR only for
  a small fix that is safe for every app and does not increase CI time.

## Function diagnostics rule

- Every new or changed production function must have a DEBUG trace contract naming the function and recording its relevant inputs, result or error, with units, time scale, frame and source identity where applicable. Add a regression test that exercises success and failure when both are possible. Do not call this requirement satisfied by an unrelated high-level snapshot.
- DEBUG is opt-in via `--debug-log`; normal operation retains INFO for significant object and node changes, WARN for recoverable issues, and ERROR for failures. Use the executable-relative `logs/debug`, `logs/info`, `logs/warn`, `logs/error` directories.
- Do not log secrets, tokens, credentials, AI text, raw untrusted documents, or unrestricted paths. Explicitly whitelist useful numerical values, cap records and work, and keep logging failures from causing recursion or panics. Preserve WASM and dependency layering. Const functions and logger internals cannot perform ordinary runtime I/O: document and test a traced runtime call boundary instead; do not pretend those functions were individually traced.
- Existing functions are not exempt: use the tracked coverage inventory and migration plan, and report uninstrumented functions honestly. Until an automated coverage gate is implemented, code review must verify this requirement; do not claim the gate exists.
