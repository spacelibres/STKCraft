> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** major · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

# ADR 0001: Clean-room development and open standards

- **Status:** Accepted (2026-11-08)
- **Date:** 2026-11-08
- **Scope:** All STKCraft versions, effective from V0.1.0
- **Related documents:** [architecture.md](../architecture.md), [control-protocol.md](../control-protocol.md), [file-format-parity.md](../file-format-parity.md), [../AGENTS.md](../AGENTS.md)

## Context

STKCraft aims to be an open-source, clean-room, pure-Rust space mission analysis application benchmarked
against Ansys STK 13.1.0 (2026 R1). Benchmarking means two things: the feature scope must cover the
scenario–orbit–sensor–access–report workflow; numerical results must be verifiable against independent
references. It does not mean reusing any part of STK's implementation.

STK is closed-source commercial software; the desktop edition runs only on Windows and carries licensing and
activation. Its code, binaries, help text, icons, textures and sample scenarios are all copyrighted. STKCraft
is released under MIT OR Apache-2.0, allowing anyone to read, modify and redistribute it. If the
implementation referred to STK's implementation details — through disassembly, copied assets, or help text
translated into code comments — the premise of a "clean open-source implementation" would collapse, and
contributors and downstream users would carry legal risk they cannot assess.

At the same time, astrodynamics is a field with highly public specifications: orbit data exchange has the
CCSDS ODM family, time and Earth orientation have IERS bulletins, precession/nutation has IAU models,
geodesy has WGS84, and TLE/SGP4 have public algorithms and public test vectors. These materials are enough
to support a credible implementation without touching any proprietary implementation. The question is not
"is there a usable public basis" but "how do we write the boundary so that every participant (including
agents) can apply it consistently".

This ADR therefore answers three questions: where the clean-room boundary lies, which public specifications
may serve as the implementation basis, and how assets and trademarks are handled. It is an engineering rule,
not legal advice; specific licence questions are still checked item by item against the house rules in
[AGENTS.md](../AGENTS.md).

## Decision

### 1. Clean-room boundary

**Allowed (black-box observation):**

- Install and run STK on the development machine, operate synthetic scenarios in its UI, observe behaviour and
  numerical output.
- Take per-window screenshots, keep behaviour notes, record menu and command names (for feature-scope
  comparison), stored only under the gitignored `plan/stk/`; never committed, never packaged, never part of a
  release artefact.
- Read Ansys public product pages, feature lists and public release notes for "feature scope and naming
  comparison"; do not copy text, tables or screenshots into the repository.
- Use self-authored synthetic scenarios and public data for comparison experiments.

**Forbidden:**

- Reading, disassembling or decompiling STK binaries, installer contents, internal help text, configuration or
  licence files, or extracting any string, icon, texture, ephemeris or sample scenario from the installation
  directory.
- Copying STK code, assets, strings, icons, pixel-by-pixel reproductions of the UI layout, help text, sample
  scenarios or data files; never embed such content in the repository, tests or documentation.
- Reading the source of any GPL/LGPL/AGPL peer implementation (including orbit, coordinate, access or rendering
  libraries) while implementing a feature, even merely to "borrow the idea".
- Committing files generated or exported by STK as test fixtures; comparisons are recorded as numerical or
  behavioural descriptions in [target-app-parity.md](../../target-app-parity.md), with the measurement method
  and environment noted.

**Verifiable requirement.** Every implementation change description must name the public specification used
(name, version, section) or the black-box observation record; review checks for strings, tables, icons or
numerical tables of unknown origin. Only one layer is permitted between observation and implementation:
behaviour description. Notes say "STK shows Y under X"; implementations say "we compute Y according to public
specification Z"; STK's internal implementation is never used as an explanation.

### 2. Public specification list

The following specifications are the implementation basis for V0.1.0. The versions listed are design
baselines; implementation uses the version selected at packaging time and records it in the project
`manifest.json` or the documentation so results stay reproducible.

| Domain | Public specification | Publisher/version | Use in STKCraft |
|---|---|---|---|
| Orbit data exchange | CCSDS 502.0-B-3 (ODM: OEM/OMM/OPM) | CCSDS | OEM import/export; field subset and units |
| Time scales | IERS Bulletin C (leap seconds), IERS Conventions 2010 | IERS | UTC/TAI/TT/UT1 conversion and leap-second table |
| Earth orientation | IERS Bulletin A, `finals2000A`-class EOP data | IERS | Polar motion, DUT1, LOD; ITRF conversion |
| Precession/nutation | IAU 2006 precession (P03), IAU 2000A nutation | IAU | MOD/TOD/ITRF conversion chain |
| Body-fixed rotation | IAU WGCCRE 2015 report | IAU | Moon and planet body-fixed frames |
| Geodesy | WGS84 (NIMA TR8350.2), EGM2008 | NIMA/ICG | Ellipsoid, gravity coefficient subset, geodetic coordinates |
| TLE and SGP4 | NORAD public TLE format description, public SGP4 algorithm (Spacetrack Report #3, Vallado 2006 and public test sets) | NORAD/USSF, public literature | TLE parsing, SGP4/SDP4 implementation and acceptance vectors |
| Time format | ISO 8601 | ISO | Time parsing and output |
| Automation interfaces | Model Context Protocol, JSON-RPC 2.0, JSON Schema | Public specifications | MCP, control channel, command parameter schemas |
| Star catalogues and textures | Public domain or CC0/CC-BY data | Various sources | Star field and Earth textures; every entry recorded in [ATTRIBUTION.md](../../../ATTRIBUTION.md) |

**Specification over observation.** When a public specification conflicts with STK's observable behaviour, the
specification wins and the difference is recorded in [gaps.md](../../gaps.md); we never implement an
unsupported behaviour merely to "look consistent".

**Data redistribution.** Specification text may be cited, but whether the coefficient files, ephemerides and
star catalogues shipped with a specification may be redistributed with the application must be checked
per item; data that cannot be redistributed is supplied by the user or becomes an optional runtime download
(downloading is a separate decision for a later version; V0.1.0 is offline).

### 3. Assets and trademarks

- **Icons and UI graphics.** All drawn in code; no icon fonts, no third-party icon packs, and no tracing from
  STK screenshots.
- **Textures, star catalogues, coastlines.** Only public-domain, CC0 or CC-BY (attribution required) data; every
  asset gets one row in [ATTRIBUTION.md](../../../ATTRIBUTION.md) with author, source and licence; unclear assets
  stay out of the repository.
- **Fonts.** Optional build input from `storytold/craft-fonts`, not distributed with the repository; without
  the fonts, fall back to system fonts.
- **Trademarks.** "Ansys STK" appears in documentation and UI only as nominative comparison; it implies no
  affiliation, sponsorship or endorsement. The STKCraft name, icon and branding are original. No Ansys, AGI,
  ESA or NASA trademark, logo or brand colour is used as a product identifier.
- **UI reproduction boundary.** Layout may follow general engineering-software conventions (object tree, time
  bar, 3D/2D views), but never pixel-copy STK's UI, icons or colour scheme; "looks like STK" is not an
  acceptance criterion — operability and accuracy are.

### 4. Engineering constraints

- Dependencies must stay inside the Craft licence allowlist (MIT, Apache-2.0, BSD, ISC, CC0, OFL, etc.);
  GPL/LGPL/AGPL is never introduced and its source is never read.
- Every accuracy number in documentation is labelled `measured`, `estimated` or `target`; comparison with STK
  is an owner-run oracle (requires an STK licence), is not part of CI, and records the method and environment.
- New file-format support must cite a public specification; formats without one (such as `.sc`) are
  experimental read-only only, must fail cleanly, and are not a compatibility promise.
- Violations: content of unknown origin or copied content is removed immediately, the revision history is
  updated and the release notes explain the impact; no "clean up later" exception is kept.

### 5. Black-box observation workflow

Clean room does not mean "don't look"; it means "look only at behaviour, record conclusions, never move the
implementation". From V0.1.0 the following fixed workflow applies:

1. **State the purpose before observing.** Each observation answers one concrete question, e.g. "how accurate
   are the start and end of the access interval at 10° elevation in STK" or "does renaming in the object tree
   cascade". The purpose goes into the observation note so screenshots are not taken aimlessly.
2. **Use synthetic scenarios only.** Observation uses self-created satellites, ground stations and time ranges;
   never load STK's bundled samples or user data — sample files are copyrighted assets themselves.
3. **Controlled records.** Screenshots are per-window and consistently named (date—feature—sequence); they are
   stored with the STK version, machine, steps and observed values under the gitignored `plan/stk/`. Notes may
   quote short UI labels (such as menu names) but never copy help text in full.
4. **Extract conclusions only.** After the observation, distil at most 1–3 behavioural conclusions into a
   "behaviour description" in repository documentation or an entry in [gaps.md](../../gaps.md). Each conclusion
   must be independently verifiable from a public specification or a reproducible experiment; otherwise it is
   recorded as "observed, unverified".
5. **Specification wins on conflict.** If STK behaviour differs from a public specification, STKCraft
   implements the specification and records the difference in [gaps.md](../../gaps.md); we never deviate from
   the specification to imitate undocumented behaviour.

The output of this workflow is **behavioural conclusions**, not copies of STK documentation. Review checks only
whether the conclusions have a basis; observation screenshots and copied text are neither required nor allowed.

### 6. Agents and contributors

- Agents must not read the STK installation directory, disassemble it or extract strings; they may read
  observation notes under `plan/stk/` when a human provides them, but that is not repository content and not
  a distributable basis.
- When implementing a feature, agents cite only public specifications and this repository's documentation;
  when a task says "compare with STK", first check the measurement method in
  [target-app-parity.md](../../target-app-parity.md), confirm whether an owner-run oracle record exists, and
  otherwise implement per specification and label it `target, unverified`.
- "Parity" in documentation always means workflow, numbers and usability, never implementation or appearance;
  trademark wording follows section 3.

## Consequences

**Positive:**

- **Legal and licence risk is contained.** The implementation depends only on public specifications and our own
  code, so MIT OR Apache-2.0 redistribution has no copyright obstacle; the dependency allowlist makes review
  automatable.
- **Auditable.** Every numerical conclusion traces to a specification or public test vector; every feature
  traces to the scope comparison; no "black-box behaviour" enters the implementation.
- **Cross-platform comes naturally.** No dependence on STK's Windows COM/Engine; a pure-Rust implementation
  compiles and runs on macOS, Linux, FreeBSD and WASM.
- **The community can participate.** Contributors need no STK licence for most work; the parts that need an
  oracle are concentrated in a few measurement tasks.

**Costs and limits:**

- **Behavioural detail must be inferred black-box.** Without internal documentation, interaction and edge
  behaviour may differ from STK; such differences persist as gaps in [ui-parity.md](../../ui-parity.md) and
  [gaps.md](../../gaps.md).
- **Observation cost.** Installing, licensing, screenshotting and note-taking need human effort; the owner-run
  oracle cannot be automated, so accuracy claims may lag the implementation.
- **Feature breadth is limited.** V0.1.0 feature breadth is about 17% (about 90/540 items; STK-equivalent items
  alone 60/540 ≈11%), a number determined jointly by the clean-room rules and scope choices; it cannot be
  raised by "reading more documentation".
- **`.sc` is experimental only.** Without a public specification, V0.1.0 makes no complete-import promise;
  this is an explicit scope trade-off.
- **Specification version maintenance.** IERS/IAU models and EOP data are updated; versions must be tracked and
  written into files and tests, or reproducibility degrades.

**Risks and mitigation:**

- A contributor accidentally introduces copied content → the review checklist requires sources; the CI asset
  check requires an attribution record for every asset.
- Trademark or UI-copy disputes → naming and visual rules come first; on dispute, remove then discuss.
- "Parity" misread as "clone" → this document and [architecture.md](../architecture.md) state repeatedly: parity
  of workflow and numbers, never of implementation or appearance.

## Alternatives

**A. Treat STK user documentation and help text as the implementation specification.** Rejected. Help text is
copyrighted and cannot be translated, excerpted or rewritten into the repository; it changes between versions
and cannot serve as a citable specification; proprietary behavioural details cannot be verified with public
tests; once used, the implementation is no longer clean-room and the audit cannot prove the boundary. Public
product pages and feature lists remain usable for scope comparison, never as an implementation basis.

**B. Reverse-engineer the `.sc` format or the STK binaries for complete compatibility.** Rejected. `.sc` has no
public specification and reverse-engineering a commercial file format carries high legal risk; disassembly
violates clean-room and house rules; even if technically feasible it would put unauditable structures into the
parser. V0.1.0 does experimental read-only import only: black-box structural observation from user-supplied
samples (no disassembly, no reading of the installation directory), failing cleanly; if observation conflicts
with the clean-room boundary, drop the import rather than relax the boundary.

**C. Introduce a GPL/LGPL/AGPL orbit or coordinate library.** Rejected. The licence is incompatible with MIT OR
Apache-2.0 and cannot satisfy redistribution requirements; clean-room rules forbid reading GPL source, and
"link but don't read" still makes a GPL component a runtime dependency, destroying the "pure Rust, auditable"
goal. Required algorithms are implemented from public specifications and public test vectors.

**D. Link STK Engine, call the STK command line or use the COM compatibility layer.** Rejected. It requires an
STK licence, works only on Windows and turns a closed commercial component into a runtime dependency, directly
conflicting with the "open, cross-platform, free" positioning; it also violates clean-room rules. V0.1.0
automation uses the control channel, CLI and MCP; no Connect/COM compatibility layer is provided.

**E. Use JPL DE ephemerides or SPICE in V0.1.0.** Deferred (not permanently rejected). It would add data
licensing, file size and dependency complexity, while V0.1.0's accuracy goals are met by VSOP87/ELP2000-class
analytic ephemerides; introducing it later requires a separate ADR recording data licensing, accuracy gains
and failure fallback.

**F. Reproduce the UI pixel by pixel from STK screenshots.** Rejected. UI graphics, icons and colour schemes are
protected by copyright and trademark law; reproduction is not usability. The UI follows general engineering
conventions and is measured against the interaction checklist in [ui-parity.md](../../ui-parity.md), not pixels
against screenshots.

## References

- CCSDS 502.0-B-3 Orbit Data Messages: <https://public.ccsds.org/Pubs/502x0b3e1.pdf>
- IERS Conventions 2010 and bulletins: <https://www.iers.org/IERS/EN/Publications/TechnicalNotes/tn36.html>
- IERS Bulletin A / finals2000A data description: <https://datacenter.iers.org/>
- IAU 2006 precession and IAU 2000A nutation (SOFA documentation and paper index): <https://www.iausofa.org/>
- IAU WGCCRE 2015 report: <https://www.iau.org/>
- WGS84 (NIMA TR8350.2): <https://earth-info.nga.mil/>
- EGM2008: <https://earth-info.nga.mil/index.php?dir=wgs84&action=wgs84>
- Vallado, *Fundamentals of Astrodynamics and Applications* and the public SGP4 test set: <https://celestrak.org/publications/AIAA/2006-6753/>
- NORAD TLE format description (CelesTrak): <https://celestrak.org/NORAD/documentation/>
- ISO 8601: <https://www.iso.org/iso-8601-date-and-time-format.html>
- Model Context Protocol: <https://modelcontextprotocol.io/>
- JSON-RPC 2.0: <https://www.jsonrpc.org/specification>
- Craft house rules: <https://github.com/storytold/craft-contrib>

## Revision history
| Date | Change | Summary |
|---|---|---|
| 2026-11-08 | major | Initial version: clean-room boundary, public specification list, asset and trademark rules, consequences and alternatives |
