# Security policy

## Reporting a vulnerability

Please report it privately through GitHub's private vulnerability reporting (Security ▸ Report a
vulnerability), not in a public issue or pull request. Say which version you ran, on which
platform, and how to reproduce it. A small scenario file helps, as long as it holds nothing
private.

Maintainers read reports as they arrive, but there is no fixed response time yet.

## Supported versions

Only the latest release gets security fixes. STKCraft is pre-alpha and moves quickly, so please
check that a problem still exists there before reporting it.

## AI, model providers and user standards

- **API keys.** Provider keys are stored in the settings directory with owner-only permissions
  (0600) or supplied through an environment variable. They never go into project files, logs,
  crash reports or support bundles. `stkcraft-cli` and the control channel never print them.
- **What leaves the machine.** AI is off by default. Enabling it shows what will be sent (the
  question, selected scenario context and retrieved standards excerpts) and requires explicit
  consent; only that scope is sent, to the configured endpoint. Without consent or a key nothing
  is sent.
- **Prompt injection.** Standards documents, filenames and model output are untrusted data. A
  retrieved document that tries to give the assistant instructions must not cause a command to
  run: commands are only ever suggested, and execution requires the user's confirmation. A path
  that lets retrieved text trigger a command without confirmation is a vulnerability.
- **Generated content.** Model output can be wrong; it is labelled as AI-generated and must cite
  the document id/version/hash it used. It is never presented as measured or standard-conformant
  without the deterministic validator's result.
- **User standards.** A standards folder is mounted read-only and treated as hostile input (PDF
  size/pages/streams, XML depth, archive ratios, traversal). A document marked "not
  redistributable" is excluded from exports and from any corpus.

## What counts

STKCraft treats these as untrusted, and a way past these defences is a vulnerability:

- **Project and data files.** Opening `.stkcraft`, `.sc`, TLE, OEM, OMM or CSV input must not
  run code, write outside the paths the user chose, or crash the app. Panics are bugs too, but
  memory exhaustion or a decoder abort on a crafted file is the more serious case.
- **The control channel.** It listens on loopback only and needs the session token from an
  owner-only file on every request. Another local account reaching it without that token is a
  vulnerability.
- **The MCP server and CLI.** They may read and write any path the user can; a request from
  another local account, or a request that escapes the paths the user chose, is a vulnerability.
- **Temporary and autosave files.** They are unsaved scenarios: another account must not be able
  to read them or redirect a write through them.
- **Updates.** A release must not be replaceable by someone other than the project.

- **STK scenario folders (\`.sc\`).** Import is read-only and best-effort: a crafted folder must not
  traverse outside the chosen directory, execute embedded content, or crash the importer; it is never
  written back. An import that escapes the folder or executes content is a vulnerability.

## ArtCraft suite integration

- **Launch only what the user asked for.** STKCraft may launch another Craft app with a file the
  user chose, using the launcher catalog / OS association; it never auto-installs, never runs an
  arbitrary executable path supplied by a model or a project file, and never passes data to another
  app without consent.
- **App discovery is read-only.** The launcher catalog, desktop entries and installed-app list are
  read as data; a crafted catalog entry must not be able to run a command or escape its path.
- **Cross-app control uses the other app's own channel.** Tokens stay in that app's owner-only file;
  STKCraft never stores or forwards them.
- **Extensions stay gated.** The shared `craft-extensions` store is read/write under its own trust
  tiers; the third-party path stays closed (`third-party` feature off).

## Known limits

These are known and being worked on, so they don't need a report:

- Agents connected through MCP or the control channel can read and write any path the user can.
  There are no workspace roots yet.
- A local process can make the control channel buffer a bounded amount of input before its token
  is checked; the total is capped, so this can slow the app but not exhaust memory without limit.
- The web build has no autosave and no file-system access beyond the browser's own file picker.

## What stays on your machine

Crash reports are written to the `crash-reports` folder in the settings folder and are never
uploaded. They hold the version, the platform, the panic message and a stack trace; a message can
include a file path, so read a report before you attach it anywhere.
