> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** major · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

# ArtCraft suite integration (suite-integration)

STKCraft is a member of the **ArtCraft / Craft App Suite**: it registers itself with the ArtCraft Launcher (catalog,
desktop entries, file types), read-only discovers other Craft apps installed on the machine, and cooperates with them
when the user explicitly triggers it. The suite is a **neighbour, not a dependency** — STKCraft never compiles or copies
other apps' code, never auto-installs, never auto-launches and never transfers data in the background. V0.1.0 does
**registration and read-only discovery** only; cross-app calls, the shared `craft-extensions` store and Craft Anything
orchestration belong to **V0.2.0 interconnection** (see [roadmap.md](docs-roadmap.md)).

Effort basis: suite registration counts in M16 (30–50 agent-hours); V0.1.0's E15 8–12 and P8 10–15 (V0.2); V0.2's
E16 14–25, E17 10–18 and E19 8–12 ([gaps.md](gaps.md)). V0.1.0 remaining **1,260–1,950 agent-hours**, full parity
remaining **3,840–5,890**. All protocol behaviour, fields and numbers here are `target` or `estimated`; registration
acceptance on a real ArtCraft Launcher has not been done, so the status is "in design".

Related documents: layering and the `suite` crate in [architecture.md](architecture.md); version/app id/artefact naming in
[releasing.md](releasing.md) and [versioning-and-changelog.md](../versioning-and-changelog.md); fonts and brand colours
in [typography-and-style.md](../typography-and-style.md); MCP/control-channel/CLI protocol details in [mcp.md](mcp.md),
[control-protocol.md](control-protocol.md) and [cli.md](cli.md); knowledge-pack inclusion of suite apps in
[knowledge-and-skills.md](knowledge-and-skills.md).

## Positioning and boundaries

- **Register, don't take over.** STKCraft provides catalog fields, desktop entries and file types so the launcher can discover, display and launch it; installation, updates and uninstallation are done by the launcher, and STKCraft never calls the launcher's internal install path.
- **Read-only discovery.** Read the launcher catalog snapshot and local install state only to let the UI/AI explain "which Craft apps are installed"; never read other apps' projects, settings, libraries, tokens or logs.
- **User-explicit triggers.** Launching another app, handing it a file or sending it a request must be confirmed by the user in the current UI; no auto-launch, no background start, no auto-install, no auto-update.
- **Community-app start.** STKCraft enters the suite as a community app: bundle `io.stkcraft.app`, publisher STKCraft contributors, no ArtCraft signature of its own; V0.1.0 completes local registration and read-only discovery, and whether the upstream ArtCraft Launcher catalog includes it is decided upstream (`target`, see [STKCraft's registration](#stkcrafts-registration)).
- **No shared code.** Cooperation is through public protocols only (OS file associations, launcher commands, each app's own MCP/control channel/CLI); no linking to other apps, no copying their assets or strings.

## launcher catalog

The ArtCraft Launcher represents suite members as catalog rows. Fields and semantics are below; the table is the **ArtCraft
Launcher 0.16.1** 17-row catalog (17 apps, including the community app SolidCraft), used by STKCraft's discovery and UI.
The upstream catalog is authoritative, fields evolve with launcher versions, and readers must tolerate new optional
fields.

| Field | Type | Description |
|---|---|---|
| `id` | string | Machine name: repo, binary, package and asset stem (lowercase kebab-case) |
| `name` | string | Display name (CamelCase) |
| `tagline` | string | One-line purpose in the English source language; the UI translates by app id |
| `color` | RGB | Brand colour used for the launcher card surface |
| `inkLight` / `inkDark` | RGB | Brand text colour on light/dark backgrounds |
| `repo` | `owner/repo` | GitHub repository; official apps live under `storytold/` |
| `bundle` | string | bundle/app id; official default is `ai.storyteller.<id>`, community apps provide their own |
| `formerIds` / `formerNames` | string[] | Old names used by asset stems and installers |
| `kind` | enum | `Official` / `Community` |
| `publisher` | string | Card attribution; official is `ArtCraft` |
| `msiPublisher` | string? | Publisher registered by the Windows installer |
| `formerBundles` | string[] | Old Flatpak/bundle ids |
| `site` | URL? | The community app's own website |
| `macTeam` | string? | macOS Developer ID team; absence means the launcher does not install that dmg |

### The 17 apps (catalog snapshot)

| id | Display name | tagline (source language) | Brand colour | repo | bundle | Kind / publisher |
|---|---|---|---|---|---|---|
| `photocraft` | PhotoCraft | Image editing | `#2F7BF5` | `storytold/photocraft` | `ai.storyteller.photocraft` | Official / ArtCraft |
| `vectorcraft` | VectorCraft | Vector illustration | `#E8573F` | `storytold/vectorcraft` | `ai.storyteller.vectorcraft` | Official / ArtCraft |
| `filmcraft` | FilmCraft | Video editing, color and sound | `#8B5CF6` | `storytold/filmcraft` | `ai.storyteller.filmcraft` | Official / ArtCraft |
| `lightcraft` | LightCraft | Photo library and raw development | `#F2A516` | `storytold/lightcraft` | `ai.storyteller.lightcraft` | Official / ArtCraft |
| `pdfcraft` | PdfCraft | Reading, organizing and protecting PDFs | `#E8204F` | `storytold/pdfcraft` | `ai.storyteller.pdfcraft` | Official / ArtCraft |
| `effectcraft` | EffectCraft | Motion graphics and visual effects | `#E0368F` | `storytold/effectcraft` | `ai.storyteller.effectcraft` | Official / ArtCraft |
| `designcraft` | DesignCraft | Page layout and publishing | `#7BB51C` | `storytold/designcraft` | `ai.storyteller.designcraft` | Official / ArtCraft |
| `figcraft` | FigCraft | Interface design and prototyping | `#02DA96` | `storytold/figcraft` | `ai.storyteller.figcraft` | Official / ArtCraft |
| `wordcraft` | WordCraft | Writing and document design | `#3F5FE0` | `storytold/wordcraft` | `ai.storyteller.wordcraft` | Official / ArtCraft |
| `soundcraft` | SoundCraft | Recording, editing and mixing audio | `#1FA5C9` | `storytold/soundcraft` | `ai.storyteller.soundcraft` | Official / ArtCraft |
| `deckcraft` | DeckCraft | Presentations and slide shows | `#F07A1E` | `storytold/deckcraft` | `ai.storyteller.deckcraft` | Official / ArtCraft |
| `cadcraft` | CADCraft | Computer-aided design and drafting | `#3EA6E8` | `storytold/cadcraft` | `ai.storyteller.cadcraft` | Official / ArtCraft |
| `gridcraft` | GridCraft | Spreadsheets and data | `#1F9D55` | `storytold/gridcraft` | `ai.storyteller.gridcraft` | Official / ArtCraft |
| `texturecraft` | TextureCraft | 3D texture painting | `#C2672B` | `storytold/texturecraft` | `ai.storyteller.texturecraft` | Official / ArtCraft |
| `materialcraft` | MaterialCraft | Procedural material design | `#178A9C` | `storytold/materialcraft` | `ai.storyteller.materialcraft` | Official / ArtCraft |
| `craft-anything` | Craft Anything | Find out how any software works, then craft your own | `#4E7BFB` | `storytold/craft-anything` | `ai.storyteller.craft-anything` | Official / ArtCraft |
| `solidcraft` | SolidCraft | Parametric 3D CAD | `#46A1FB` | `tangency-labs/solidcraft` | `io.tangencylabs.solidcraft` | Community / Tangency Labs |

Notes: PdfCraft's `formerIds` is `printcraft` and `formerNames` is `PrintCraft` (before 0.2.1); SolidCraft's
`formerBundles` are `ai.storyteller.solidcraft` and `ai.storyteller.solvecraft`, its `msiPublisher` is SolidCraft
contributors and its site is `https://solidcraft.io`. The ArtCraft Launcher itself is also a catalog row
(`artcraft-launcher`, bundle `ai.storyteller.artcraft-launcher`, brand colour `#0B0B0C`) but is not one of the 17 apps.
The catalog's `formerIds`/`formerNames`/`formerBundles` are key to install detection and launch compatibility and must not
be dropped.

## launcher backend commands

The launcher UI and backend communicate through a command/event protocol; the table gives backend-command semantics (a
V0.1.0 design baseline, for STKCraft to understand "what the user can do to me in the launcher", not an STKCraft API).

| Command | Parameters | Behaviour | Impact on STKCraft |
|---|---|---|---|
| `CheckForUpdates` | `force: bool` | Query each app's latest release; `force` skips the freshness window | No direct effect; STKCraft never polls the launcher |
| `Detect` | — | Rescan installed copies and paused downloads | Decides whether the launcher shows "installed/updatable" |
| `ListVersions` | `app: id` | List available versions (without installing) | No direct effect |
| `Install` | `app: id` | Install or update to the latest release | User-triggered; STKCraft never calls it |
| `Replace` | `app: id`, `path` | Replace a path reported as `Occupied` | User confirmation; never silently overwrite user files |
| `Uninstall` | `app: id` | Uninstall the launcher-installed copy | User-triggered; user data is not deleted |
| `Launch` | `app: id`, `args: string[]` | Launch an installed app, passing arguments verbatim to argv | STKCraft receives file arguments as the launched party |
| `Reveal` | `app: id` | Show the install location in the file manager | No direct effect |
| `Pause` | `app: id` | Pause a download, keeping downloaded parts | No direct effect |
| `Cancel` | `app: id` | Stop a download or discard paused/failed remnants | No direct effect |
| `UpdateLauncher` | — | Download a new launcher, replace and restart | Unrelated to the STKCraft version |

Additional commands: `FetchScreenshots{app}` fetches detail-page images (JPEG only, size-capped, never executed);
`Configure(options)` sets install location, package format, release track (stable/nightly/pinned) and prerelease
availability. Events include `Latest`, `Detected`, `Versions`, `Progress`, `Paused`, `ReadyToInstall`, `Installable`,
`Occupied`, `JobFinished`, `LauncherUpdate`, `LauncherRestarting`, `Notices`, `CheckStarted/CheckFinished`, `Screenshot`.
STKCraft only needs to understand the semantics and security implications of `Launch`, `Detected` and
`Installable`/`Occupied`; it does not implement the protocol.

**Install-location detection (launcher side, for comparison).** Windows reads HKCU/HKLM uninstall records,
`InstallDir`/install-directory registry keys and `--version` output; macOS looks in `/Applications` and
`~/Applications` for `.app` bundles and checks the bundle id and `<App>Version`; Linux recognises the AppImage-generated
`<data>/applications/<bundle>.desktop` (`StartupWMClass`), Flatpak app ids and system packages; FreeBSD recognises
extracted tarball directories. Detection is read-only and never runs installers; version parsing tolerates machine names,
display names and old ids (such as `printcraft`).

## Desktop entries and file associations

The launcher does not open documents itself; file associations are registered by each app at packaging time. STKCraft
must declare consistent application identity and file types on all four platforms:

| Item | Value (target) | Notes |
|---|---|---|
| bundle / app id | `io.stkcraft.app` | Community apps provide their own; consistent across desktop files, AppStream, the Windows AppUserModelID and the macOS CFBundleIdentifier |
| Executables | `stkcraft` (GUI), `stkcraft-cli` (CLI) | Lowercase; the launcher's `Launch` starts the GUI |
| Linux desktop file | `io.stkcraft.app.desktop` | `Exec=stkcraft %F`, `TryExec=stkcraft`, `StartupWMClass=io.stkcraft.app`, `Categories=Science;Engineering;Astronomy;`, `MimeType=` as in the table below |
| macOS bundle | `STKCraft.app` | `CFBundleIdentifier=io.stkcraft.app`; `CFBundleDocumentTypes` and `UTExportedTypeDeclarations` declare `.stkcraft`; `LSHandlerRank=Alternate` for import-only extensions |
| Windows MSI | Fixed `UpgradeCode`, per-user default with optional all-users | ProgId `STKCraft.Project` associated with `.stkcraft`; `.tle`/`.oem`/`.sc` go into OpenWithProgids only, never taking the default |
| AppStream | `io.stkcraft.app.metainfo.xml` | Name, summary, licence, screenshots; never copying other apps' metadata |

| Extension | MIME / UTI (target) | Association level | Notes |
|---|---|---|---|
| `.stkcraft` | `application/x-stkcraft`; UTI `io.stkcraft.project` | Default (own format) | ZIP container; opening runs `scenario.open` |
| `.tle` | `text/x-tle` (to be verified) | Open-with (not default) | Read-only import; never takes the default association from other tools |
| `.oem` | `text/x-ccsds-oem` (to be verified) | Open-with (not default) | CCSDS OEM; never copies standard body text |
| `.sc` | `application/x-stk-sc` (to be verified) | Open-with (not default) | Entry file of an STK scenario folder; V0.1.0 read-only import with item-by-item report |

MIME names are project declarations and must be reviewed against freedesktop/IANA conventions and registered in a
shared-mime-info package before release (`target`); UTIs use the `io.stkcraft.` prefix to avoid collisions. Opening
`.sc` must identify its scenario directory, fail cleanly and never write back.

## STKCraft's registration

### catalog row (submitted to the ArtCraft Launcher)

| Field | Suggested value | Label |
|---|---|---|
| `id` | `stkcraft` | Machine name, stable |
| `name` | `STKCraft` | Display name |
| `tagline` | `Space mission analysis and astrodynamics` | English source language; Chinese translated by app id |
| `color` | `#0B6F88` | **target**: taken from the project README badge primary colour; owner confirms and checks contrast before registration |
| `inkLight` / `inkDark` | `#08566B` / `#5BC8E8` | **target**: as above, must meet 4.5:1 body-text contrast |
| `repo` | `stkcraft/stkcraft` (tentative) | **to be verified**: a community app should live under a non-ArtCraft account; the owner decides the final repository address |
| `bundle` | `io.stkcraft.app` | Fixed; community apps provide their own |
| `formerIds` / `formerNames` | empty | No former names |
| `kind` | `Community` | Community start |
| `publisher` | `STKCraft contributors` | Consistent with NOTICE |
| `msiPublisher` | `STKCraft contributors` | **target**: consistent with the WiX publisher |
| `site` | to be decided | Community-app site; use the repository address until decided |
| `macTeam` | none (for now) | No Apple Developer ID in V0.1.0; the launcher does not install the dmg and only launches an existing copy |

**Registration is not self-declaration.** STKCraft can only provide fields, icons and packaging artefacts and submit the
catalog row upstream; inclusion in the ArtCraft Launcher catalog, download source and signature verification are reviewed
upstream under community-app rules. Before upstream acceptance, V0.1.0 acceptance covers only: local desktop entries,
file-type registration, install detection and rendering of a "self-test catalog snapshot", with no claim to appear in the
real launcher (`target`).

### Launch semantics (as the launched party of `Launch{app,args}`)

- When the launcher launches `stkcraft` it passes `args` verbatim to argv; STKCraft accepts `stkcraft [PATH]`, `stkcraft --new`, `stkcraft --open PATH`, and `--version` printing `stkcraft <version>`.
- File arguments dispatch by extension: `.stkcraft` → `scenario.open`; `.tle`/`.oem`/`.sc` → read-only import with a fidelity/warning report, never writing back to source files.
- Concurrent writes to the same project file are protected by the CLI's OS file lock (see [cli.md](cli.md)); repeated launcher launches of the same file wait or give a readable error instead of corrupting it.
- Arguments are only treated as argv and parameters of registered commands, never spliced into a shell; unknown, overlong or non-UTF-8 paths return readable errors.
- No autosave, no automatic recent-file opening, no "online on launch"; the launch path equals a manual double-click.

### Read-only discovery

The STKCraft UI and knowledge pack may show "which Craft apps are installed and their versions", limited to:

1. **Catalog snapshot.** At build or release time, generate `suite/catalog.json` from the public ArtCraft catalog (schemaVersion, generation time, 17 rows of fields, source hash), distributed with the binary; never fetched at runtime.
2. **Install detection.** Read-only checks of each platform's standard locations and identifiers (bundle id, uninstall records, desktop files, AppStream id), never reading app data directories.
3. **Version and state.** Show the version when readable; otherwise mark `unknown` and never guess.
4. **No write-back.** Discovery results are read-only, display-only and only enter the knowledge pack `suite.apps` section; never modify the launcher or other apps.

Discovery failure (missing catalog, unknown field, unreadable version) degrades to "not found" with the reason in
diagnostics and never blocks any STKCraft computation.

## Cross-app calls

### V0.1.0: registration and read-only discovery

- Users can launch STKCraft from the launcher, or double-click `.stkcraft` and let the OS association start it; STKCraft never starts other apps.
- STKCraft may show the "local suite" list with each app's version for reference; the list is read-only.
- Any cross-app action (open, send file, send request) in V0.1.0 is done by the user through the OS/launcher; STKCraft does not do it on their behalf.

### V0.2.0: explicit interconnection

| Direction | Channel | Preconditions | Data boundary |
|---|---|---|---|
| STKCraft → other app (launch) | OS file association / launcher `Launch{app,args}` (clicked by the user) | User confirms in the current UI; target installed | Only the user-selected file path; no scenario-internal data |
| STKCraft → other app (drive) | Target app's MCP server, control channel or CLI | User explicitly chooses "send to…" and confirms; target app's own token/consent | Only the user-confirmed request and file; never caches the other app's token |
| Other app → STKCraft (launch) | OS association / launcher `Launch` | User click; STKCraft installed | Receives file paths or launch arguments |
| Other app → STKCraft (drive) | STKCraft MCP / control channel / CLI | STKCraft's own token (control channel) and AI consent (if using AI); user confirms the operation | The caller can read only the requested scope; STKCraft never pushes the scenario |
| AI suggests cross-app actions | Generate suggestions only (app id + command + params) | User confirms; AI never calls directly | Cites the suite catalog and target skill; never auto-executes |

**Token and consent.** The control-channel token is generated by the target app and stored in its settings directory in an
owner-readable file (STKCraft: `control-token-<port>.txt`, see [control-protocol.md](control-protocol.md)); STKCraft never
stores, forwards or records other apps' tokens and only reads them for the current operation. AI and library consent are
judged independently by each app; STKCraft never consents on the target app's behalf and never sends user-library content
to it.

**Allowed triggers.** The user explicitly choosing "open in <App>" in STKCraft (for an installed target), clicking launch
in the launcher, double-clicking an associated file in the OS, or clicking "confirm execution" on a validated cross-app
suggestion in the AI panel. **Forbidden:** auto-launch, background start, launch at login, scheduled calls, batch
traversal of apps, silent install/update, writing tokens into projects or logs, sending scenario/library data to other
apps by default.

### Capability description and negotiation (V0.2.0)

Each app provides a read-only suite description in its install directory (filename provisional `craft-app.json`, `target`):
`id`, `version`, `bundle`, `suiteApiVersion`, `capabilities[]` (such as `mcp`, `control`, `cli`, `fileTypes`, `launchArgs`),
`mcpCommand`, `controlProtocolVersion`, `consentRequired`. STKCraft accepts only known fields and ignores unknown ones; an
incompatible `suiteApiVersion` prompts "update the app" without guessing behaviour. When the description is missing it falls
back to catalog + OS detection, supporting only launch and file association, not driving.

## Shared craft-libs and craft-extensions

### craft-libs (shared Rust libraries)

STKCraft uses shared libraries only as crates dependencies and never copies source; new dependencies still go through the
licence allowlist and ADR review. Libraries relevant to V0.1.0:

| crate | Purpose | How STKCraft uses it | Status |
|---|---|---|---|
| `craft-pdf` | Library PDF text-layer extraction | `standards` crate | Planned (C13) |
| `craft-ai-core` | AI provider/consent contract | `ai` crate | Planned (C14) |
| `craft-i18n` | Translation catalogue and fallback | `ui-egui` | Planned |
| `craft-atomic` | Crash-safe atomic writes | Project saving, export | V0.1.0 target |
| `craft-dialogs` | Non-blocking native file/message dialogs | UI file open/save | V0.1.0 target |
| `craft-fonts` | `CRAFT_FONTS_DIR` runtime external font loading | Native UI | Partially implemented (see [typography-and-style.md](../typography-and-style.md)) |
| `craft-platform` | Platform appearance/download attribution | UI/automation | V0.2.0 evaluation |
| `craft-settings` | Settings storage and migration | Application settings | V0.2.0 evaluation |

### craft-extensions store (V0.2.0)

`craft-extensions` is the suite's shared extension store: **themes, plug-ins and resources**; the launcher is the browser
and every app reads the same store. Rules:

- **Trust tiers by origin:** First party (built and published by the Craft organisation) → accepted; From a file (the user's own file) → accepted with an explicit warning; Reviewed third party (external publisher) → **rejected by default**, behind a `third-party` cargo feature, not enabled in release builds, with tests preventing it from becoming the default.
- **Restrictions by kind:** themes are pure JSON palettes and per-app colour overrides with no code; plug-ins are single WebAssembly modules whose version 1 has no host imports (no files, network, clock or randomness) and is bounded by memory/instruction/time limits; resources are formats the app already supports (colour swatches, LUTs, brushes) parsed by the app's existing importers.
- **Install and verification:** archive extraction has entry-count/size/compression-ratio caps and rejects path escapes, links and encrypted entries; the package must match the manifest's per-file SHA-256; themes get contrast checks both at install and load; packages cannot declare their own trust tier — the host assigns it by origin.
- **STKCraft scope:** V0.2.0 **read-only consumes themes and resources** (palette-token mapping, swatch/texture-like resources), loads no plug-ins, downloads nothing and writes nothing into the store; third-party origins stay closed. Theme mapping must land on named tokens of `theme::Tokens` and never allow arbitrary colour injection; a theme failing contrast is rejected with fallback to the default theme.
- **User data.** The store holds no STKCraft scenarios, libraries, AI sessions or tokens; uninstalling extensions never affects project files.

## Craft Anything orchestration and "one skill per app"

- **Craft Anything** is the suite's observe-and-rebuild tool, working over MCP/CLI; it can treat STKCraft as an observed app, or the user can drive STKCraft's CLI/MCP. STKCraft provides read-only `stkcraft-cli` commands and an MCP server for this, but no entry point for being remotely installed/updated.
- **AI treats every app as a skill.** The suite catalog provides app id/name/tagline/capabilities; each app provides its own skill description (STKCraft's are the knowledge pack's `skill.*` and `suite.apps`); AI reads the system knowledge pack and suite catalog first, then answers "which app can open this file / do this thing" and generates **suggestions**.
- **Suggest only, never execute.** Cross-app suggestions must carry app id, command/parameters, reason and citations; only after user confirmation do STKCraft or the launcher execute. AI must not start apps, install extensions, pass files or read other apps' data on its own.
- **Orchestration boundary.** Bulk/automatic orchestration (such as "export this scenario and hand it to another app") is a user-explicit sequence of operations; V0.2.0 provides no unattended cross-app pipeline. Craft Anything's clean-room observation does not change STKCraft's clean-room rules: never read or copy STK installation contents.

## Version compatibility and capability negotiation

| Object | Version source | On incompatibility |
|---|---|---|
| launcher catalog schema | catalog `schemaVersion` (`target`) | Ignore unknown fields; app rows missing required fields are marked `unsupported` with no launchable button |
| launcher command/event protocol | launcher version | STKCraft does not implement the protocol; it relies only on the user-visible semantics of `Launch` |
| Suite description `craft-app.json` | `suiteApiVersion` | Prompt to update the app; fall back to catalog + OS detection (launch/association still work) |
| Target app MCP/control protocol | Declared by the target app | Readable error on connection failure/version mismatch; never fall back to a guessed old protocol |
| STKCraft's own version | `[workspace.package] version` | The launcher only displays the version; never infers capabilities from it |
| File format | `.stkcraft` schemaVersion | Refuse to open versions above the current one; migrate lower ones |

**Negotiation principle:** declare only supported capabilities, never assume other apps' behaviour; prefer showing
"unsupported" over silently degrading into wrong actions. STKCraft's version, bundle, app id and file types are written into
release artefacts and the suite description, and the launcher and other apps judge from those rather than reading
STKCraft-internal files.

## Security boundaries

| Threat | Mitigation |
|---|---|
| Another app/launcher forging identity or paths | Trust only OS-launched argv and registered bundle ids; never execute unknown paths; signature/team verification is the launcher's job and STKCraft never installs by itself |
| Auto-launch/background start | Every cross-app action must be user-triggered in the current UI; no daemon, no launch at login, no polling |
| Token leakage | Read only the target app's own token file and discard it after the operation; never write logs, projects or send to AI |
| Data exfiltration | User explicitly selects files/requests; library and scenario are not sent by default; AI consent is independent and revocable |
| Command injection | Parameters pass as argv/JSON, never spliced into a shell; paths are normalised and checked for escapes |
| Malicious extensions | Third party off by default; themes are pure data with contrast checks; plug-ins have no host imports; STKCraft V0.2 loads no plug-ins |
| Untrusted input | Suite catalog/descriptions/file paths are hostile data: field length, count, path and version formats are all validated; failures report cleanly |
| Silent update/install | STKCraft never calls the launcher's Install/Replace/Uninstall; never auto-downloads or auto-updates |

## V0.1.0 and V0.2.0 scope

| Item | V0.1.0 (registration and read-only discovery) | V0.2.0 (interconnection) | Estimate (agent-hours) |
|---|---|---|---:|
| catalog row/desktop entries/file-type registration | Complete local four-platform registration and self-test snapshot; submit upstream | Follow launcher field evolution | E15 8–12; P8 10–15 (including install detection, V0.2) |
| Read-only discovery | Catalog snapshot + OS install detection + knowledge pack `suite.apps` | Add suite-description reading and version negotiation | Included in E15 |
| Cross-app calls | Not done (only user actions via OS/launcher) | `Launch{app,args}`, MCP/control-channel/CLI interop, token/consent | E16 14–25 |
| craft-libs | Only list the dependency plan, add nothing | Adopt atomic/dialogs/fonts as needed | Counted in each crate |
| craft-extensions store | Not integrated | Read-only themes/resources, third party closed | E19 8–12 |
| Craft Anything orchestration | Not integrated | User-driven observation/rebuild and cross-app suggestions | E17 10–18 |
| Documentation and acceptance | This document + acceptance gate 8 suite part | Interconnection acceptance and security review | Included in M16 30–50 |

## Acceptance criteria (target)

1. Four-platform installers declare a consistent `io.stkcraft.app`, desktop entries, the default `.stkcraft` association and open-with for the three import extensions.
2. Double-clicking `.stkcraft` opens successfully; `.tle`/`.oem`/`.sc` open as read-only imports with a report, failing without crashes or write-back.
3. The launcher's `Launch{app,args}` passes file paths to STKCraft and dispatches correctly; invalid arguments report cleanly.
4. `--version` prints `stkcraft <version>`, matching the workspace single source.
5. Read-only discovery lists installed Craft apps and versions; a missing catalog or unknown field degrades to "not found" without crashing.
6. No code path auto-installs, auto-launches, background-starts or silently updates; security tests cover "no execution without confirmation".
7. Cross-app suggestions pass schema validation and user confirmation; AI never calls other apps directly.
8. craft-extensions third-party origins are unavailable in release builds; theme contrast checks and fallback work (V0.2.0).
9. Acceptance gate 8 of the 8 V0.1.0 gates (launcher catalog/desktop entries/file-type registration) passes; when not yet listed upstream, this is stated truthfully.

## Relationship to other documents

- [architecture.md](architecture.md): the `suite` crate (L4), the C19 capability and layering; this document is the design detail of that capability.
- [releasing.md](releasing.md) / [versioning-and-changelog.md](../versioning-and-changelog.md): app id, artefact naming and the single version source; suite registration is part of the release gate.
- [typography-and-style.md](../typography-and-style.md): app brand colours, theme tokens, icons and font rules.
- [mcp.md](mcp.md) / [control-protocol.md](control-protocol.md) / [cli.md](cli.md): the interfaces being called, tokens and error codes; this document defines only the cross-app boundary.
- [knowledge-and-skills.md](knowledge-and-skills.md): `suite.apps` enters the knowledge pack so AI can answer suite questions from it.
- [gaps.md](gaps.md): effort and target versions for E15/E16/E17/E19/P8; numbers here match it.

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-08 | major | Initial version: suite positioning and security boundaries, launcher catalog fields and the 17-app snapshot, backend commands/events/install detection, desktop entries and MIME/UTI, STKCraft registration and launch semantics, read-only discovery, V0.2 cross-app calls with token/consent, craft-libs/craft-extensions, Craft Anything and one-skill-per-app, version compatibility, security and V0.1.0/V0.2 scope and acceptance |
