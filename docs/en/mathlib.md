> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** major · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

# STKCraft mathematical formula library (mathlib)

STKCraft's mathematics has two layers: the **runtime public library `stkcraft-mathlib`** (pure Rust, MIT OR
Apache-2.0, reusable and publishable) and the **formal layer `stkcraft-formal`** (Lean 4 +
[mathlib4](https://github.com/leanprover-community/mathlib4), definitions and proofs only, never part of the
product). `stkcraft-mathlib` registers every algorithm used in mission analysis as an auditable `FormulaSpec`
recording the algorithm's source, assumptions, units, implementation path, test vectors and use sites; core
identities additionally get a `lean` proof reference and a `proofStatus` from the formal layer. V0.1.0 mathlib is
**M13 (65–105 agent-hours)** and the formal layer is **M17 (60–100 agent-hours)**; 20 formulas are currently
implemented and marked `public`; the catalogue blocks are generated from the registry, and every accuracy and
performance number remains `target` or `estimated` — none is `measured`.

Number basis: V0.1.0 remaining **1,260–1,950 agent-hours**, full parity remaining **3,840–5,890**; the "numerical
fidelity/accuracy" dimension has weight 12% and a V0.1.0 target of 35% (including the formal proofs' contribution
to auditability). Project-wide numbers and the measurement method are in
[target-app-parity.md](target-app-parity.md); milestones and scheduling are in [roadmap.md](docs-roadmap.md).

Related documents: the formal layer in [formal-methods.md](../formal-methods.md); crate layering and dependencies in
[architecture.md](architecture.md); how AI cites formulas in [ai.md](ai.md); how the formula registry enters the
knowledge pack in [knowledge-and-skills.md](knowledge-and-skills.md); document numbers, versions and hashes of the
standards library in [ccsds-standards.md](ccsds-standards.md); release and dependency boundaries in
[releasing.md](releasing.md); gaps and effort in [gaps.md](gaps.md); decisions and alternatives in
[ADR 0005](adr/0005-mathlib-and-skills.md) and [ADR 0007](adr/0007-mathlib4-lean.md).

## Positioning

### Public library

- **An independent, reusable crate.** The runtime library is published as `stkcraft-mathlib` (path
  `crates/mathlib`), sits at L0/L1, is pure Rust with `unsafe_code = "forbid"`, has no C dependency and no platform
  binding, and compiles to WASM; it depends only on `time`, `math` and `serde` (LaTeX is stored as strings, with
  no typesetting engine); dual-licensed MIT OR Apache-2.0 with SPDX identifiers matching the repository root
  licence files.
- **The formal layer does not participate in compilation.** The Lean 4 package in `formal/` (`stkcraft-formal`,
  depending on pinned mathlib4) serves only proof and audit; it is never linked into any crate, never enters an
  installer, and never requires users to install Lean.
- **No dependency on application-internal types.** No dependency on `scenario`, `engine` or `ui-egui`; inputs and
  outputs use scalars, arrays and explicit units only, so other Craft applications or external projects can use it
  directly.
- **Promotable to craft-libs.** Once the API is stable and documentation and tests are sufficient, it is promoted
  to a Craft shared library following [releasing.md](releasing.md); promotion changes neither formula semantics
  nor ids.
- **Division of labour with `math`.** `math` provides numerical primitives such as vectors/matrices/quaternions,
  angles and units; `mathlib` provides sourced formula implementations and the registry, never copying `math`
  primitives and never letting formula implementations scatter into callers.
- **Single implementation.** Each FormulaSpec's `implementation` points to the unique implementation path inside
  mathlib; the same formula must not be written once each in `frames`, `astro` and `access`. V0.1.0 migrates
  existing formulas into mathlib by domain: pure scalar, geometry and numerical parts move into mathlib or call it,
  while domain orchestration (objects, time intervals, access solving) stays in the original crate; during
  migration a formula has exactly one mathlib implementation and the original crate calls it with no copy.
  Migration changes neither ids nor sources.

### Auditable

Audit must answer four questions, all of them:

1. **Which algorithm produced this result?** Result metadata carries the formula id list.
2. **Which book, paper or standard, and which page, is the algorithm from?** Given by the FormulaSpec `source`
   structure and the fixed citation format at the end of this document.
3. **Does the implementation match the source?** Answered by test vectors, tolerances and independent verification
   records.
4. **Who uses it?** `used_by` reverse-indexes crates, commands, objects, reports and skills.

Hence three hard rules:

- A formula id is a stable identifier: it never changes through refactoring, moving or document renames; a semantic
  change creates a new id.
- A formula without a source, without tests or without `used_by` cannot enter the public registry (see
  [Tests and gates](#tests-and-gates)).
- Reports, the UI and AI cite only the names and sources in the registry, never inventing them on the spot.

### Non-goals

- No symbolic computation or computer algebra system, no automated formula derivation.
- No competition with general numerical libraries such as nalgebra; linear-algebra primitives reuse `math`.
- No registration of orbit optimisation, manoeuvre solving or machine-learning algorithms (separate later work).
- No standard body text, tables, example messages or original typesetting; only citation information and
  self-written summaries.
- No "the formula is the standard" promise: `derived` formulas are explicitly marked as independent derivations,
  never written as a standard provision.

### Scale and status

| Item | V0.1.0 target | Label |
|---|---|---:|
| mathlib milestone | M13 65–105 agent-hours | estimated |
| Formal layer (Lean 4/mathlib4) | M17 60–100 agent-hours; 10–15 core identities | estimated |
| Public formulas | Numerical methods, time, coordinates and reference frames, orbital mechanics, access geometry, sensor geometry and statistics, seven domains each registered and tested; counts follow the M13 plan | target |
| Rule formulas (planned) | Cover later-version formulas such as FOM; spec registered only, not claimed usable | target |
| Current implementation | 20 formulas are `public` (pure Rust implementations); the formal layer remains planned | measured |

## Repository layout and artefacts

mathlib's repository layout and artefacts are fixed as follows (all design baselines):

| Path | Content | Maintenance |
|---|---|---|
| `crates/mathlib/src/registry/` | `FormulaSpec` type, registry, id and domain validation | Hand-written |
| `crates/mathlib/src/formulas/<domain>/` | Formula implementations, or forwarding to the unique implementation path | Hand-written |
| `crates/mathlib/tests/vectors/` | Test vector data with source notes; every vector has a source and licence record | Hand-written + public data |
| `crates/mathlib/tests/` | Formula tests, property tests, tolerance assertions | Hand-written |
| `formal/` | Lean 4 formal package (`stkcraft-formal`), pinned mathlib4 | Hand-written proofs, excluded from product kLOC |
| `crates/mathlib/` version record | Version, formula additions/deprecations and behaviour changes in the internal iteration CHANGELOG.md | Updated per iteration |
| `docs/mathlib.md` | This document; the formula catalogue blocks are generated by `cargo xtask mathlib --write-docs` | Mixed |
| `knowledge/mathlib/` | Generated knowledge-pack registry (see [knowledge-and-skills.md](knowledge-and-skills.md)) | Generated |

Blocks in `docs/mathlib.md` between `<!-- generated:mathlib-catalog:start -->` and
`<!-- generated:mathlib-catalog:end -->` are generated; other sections are hand-written. `--check` verifies that
generated blocks match the registry, and hand edits are rejected by the gate.

## FormulaSpec field table

Every public formula is one `FormulaSpec`. Fields and JSON types are below; `schemaVersion` is currently 1; new
fields may only be optional, and breaking changes raise `schemaVersion` and ship with a mathlib major version.

| Field | Type | Required | Description | Example |
|---|---|---|---|---|
| `id` | string | yes | Dot-separated, lowercase `<domain>.<topic>.<name>`; globally unique, never reused | `astro.sgp4.initl` |
| `name` | string | yes | Display name in the English source language with an i18n key | `SGP4 initialization (initl)` |
| `domain` | enum | yes | `num` / `time` / `frames` / `orbit` / `access` / `sensor` / `coverage` / `stats` | `orbit` |
| `status` | enum | yes | `public` (implemented and gated) / `planned` (spec without implementation) / `deprecated` | `public` |
| `symbols` | string[] | yes | Symbol table, one-to-one with the variables in the formula | `["T", "mu", "R"]` |
| `latex` | string | yes | LaTeX form of the formula; must be our own equivalent notation, never copied typesetting | `r(t) = ...` |
| `source` | object | yes | Structured provenance; fields in [Provenance rules](#provenance-rules) | `{kind: "paper", ...}` |
| `assumptions` | string[] | yes | Preconditions; the result is unusable when they do not hold | `["two-body + J2 secular", "ignore atmosphere"]` |
| `scope` | object | yes | Validity range and failure conditions: altitude, time span, accuracy band | `{validity: "LEO/MEO", invalid: "deep space"}` |
| `inputs` | array | yes | Name, type, unit, range and meaning of each input | `[{name: "t", unit: "s"}]` |
| `outputs` | array | yes | Name, type, unit, frame and meaning of each output | `[{name: "state", unit: "km,km/s"}]` |
| `implementation` | object | yes | Unique mathlib implementation path and visibility | `{crate: "mathlib", module: "formulas::orbit::sgp4", item: "initl"}` |
| `tests` | array | yes | Test id, vector type, tolerance, data source | `[{id: "...", vector: "published"}]` |
| `used_by` | string[] | yes | Crates, commands, objects, reports, skills; every entry must resolve to a real target | `["astro::sgp4", "propagate.compute", "skill.satellite"]` |
| `limitations` | string[] | yes | Known limits: numerical stability, invalid domain, source-version differences | `["TLE age > 30 days increases error"]` |
| `accuracy` | object | no | Accuracy claim and verification state; unmeasured is `target` | `{value: 1e-6, unit: "km", state: "target"}` |
| `since` | string | yes | Introducing version (mathlib version) | `0.1.0` |
| `schemaVersion` | integer | yes | FormulaSpec structure version | `1` |
| `deprecated` | object | no | Deprecation info: version and replacement id | `{in: "0.3.0", by: "astro.sgp4.initl.v2"}` |
| `lean` | object | required for core formulas | Formal reference: project/module/theorem/mathlibRev | `{project: "stkcraft-formal", module: "Stkcraft.Frames", theorem: "chain_assoc", mathlibRev: "<commit>"}` |
| `proofStatus` | enum | required for core formulas | `proved` / `unproved` / `not-formalizable`; an unproved formula must not claim to be proved | `proved` |

### Formal proof fields

Core identities (rotation/quaternion composition, coordinate chains, Kepler root uniqueness, ellipsoid/geodetic
identities, interval arithmetic, etc.) are proved in `formal/` (Lean 4 + pinned mathlib4); `FormulaSpec.lean`
points to the theorem and `proofStatus` records the state. `cargo xtask mathlib` checks that core formulas have
either a proof reference or an explicit `unproved`; `cargo xtask lean` builds the proofs owner-run before a release
and cross-checks the Registry. Detailed scope, toolchain and honest limits are in
[formal-methods.md](../formal-methods.md) and [ADR 0007](adr/0007-mathlib4-lean.md).

### Full example (`astro.sgp4.initl`)

The table below shows an entry with every field filled. It is currently `planned`: the example only illustrates
how to fill the fields, and `status` becomes `public` once V0.1.0 implements it and passes the gate.

| Field | Example value | Description |
|---|---|---|
| `id` | `astro.sgp4.initl` | Domain `astro` (the `orbit` domain), topic `sgp4`, action `initl` |
| `name` | SGP4 initialization (INITL) | Takes TLE mean elements, returns SGP4 internal constants and initial state |
| `domain` | `orbit` | Orbital mechanics |
| `status` | `planned` | Not implemented yet; example, to be implemented |
| `symbols` | `a, e, i, Ω, ω, M, n, B*, T` | TLE elements and internal SGP4 quantities |
| `latex` | Self-written equivalent form: derive intermediate values such as `a`, `β`, `δ` from `n`, `e`, `i` | No original typesetting or numbering copied |
| `source` | Hoots & Roehrich 1980, Spacetrack Report No. 3, §2; Vallado, Crawford, Hujsak & Kelso 2006, AIAA 2006-6753, §3, DOI 10.2514/6.2006-6753 | Two sources side by side: the original NORAD algorithm and the public revision |
| `assumptions` | Assume the TLE mean elements are valid; ignore short-period terms; `B*` is given by the TLE | Not applicable to self-supplied osculating elements |
| `scope` | Near-Earth (period < 225 min) TLE satellites; deep space (period ≥ 225 min) uses a separate SDP4 formula, registered later | TLE age is not part of the validity range but affects accuracy |
| `inputs` | Two TLE lines (or 3LE), `whichconst` (WGS72/WGS84 selection) | Inputs are hostile data and must be validated and bounded |
| `outputs` | Initialisation constants, initial state (TEME, km, km/s), mean-motion corrections | Output frame is fixed to TEME |
| `implementation` | `mathlib::formulas::orbit::sgp4::initl` | Unique mathlib implementation; `astro::sgp4` calls it with no copy |
| `tests` | `mathlib::tests::sgp4_initl_reference` (public test set), `mathlib::tests::sgp4_initl_property` (round-trip/boundary) | Tolerances and vector sources must be recorded |
| `used_by` | `astro::sgp4`, command `propagate.compute`, object `Satellite`, skill `skill.satellite`, "orbit" report | Verified as resolvable by xtask once implemented |
| `limitations` | Depends on the WGS72/WGS84 constant choice; error is uncontrolled with poor TLEs; no deep-space branch | Deep space is handled by a separate formula |
| `accuracy` | Position difference < 1e-6 km against the public reference implementation | target (Vallado test set), unmeasured |
| `since` | `0.1.0` | Introduced in V0.1.0 |
| `schemaVersion` | `1` | Current structure version |

## Formula catalogue (by domain)

The catalogue blocks below fix the format and acceptance basis; **all 20 entries are currently `public`**;
implementations and tests are in `crates/mathlib/src/formulas/`, and sources and test vectors are in the registry.
The blocks are generated from the registry; hand-written text only explains grouping and selection rationale.

The `access`, `sensor` and `coverage` domains contain pure geometry definitions with no "original paper" to cite;
their source is registered as `kind=derived` with a specification basis (specific WGS84/IERS/IAU clauses) and a
verification method. That is not "no source"; see [Provenance rules](#provenance-rules).

<!-- generated:mathlib-catalog:start -->

### Numerical methods

| id | name | source | used_by | status | proof |
|---|---|---|---|---|---|
| num.integrate.rk4 | Classical fourth-order Runge-Kutta step | Hairer, Norsett & Wanner 1993, Solving Ordinary Differential Equations I (2nd ed.), §II.1 | crate:stkcraft-astro, command:propagate.compute | public | unproved |
| num.interp.hermite | Hermite interpolation through values and first derivatives (divided differences on doubled nodes) | Burden & Faires 2011, Numerical Analysis (9th ed.), §3.4 | crate:stkcraft-ephem, crate:stkcraft-formats, command:kernel.state | public | unproved |
| num.interp.lagrange | Lagrange interpolation through a centred window of nodes | Burden & Faires 2011, Numerical Analysis (9th ed.), §3.1 | crate:stkcraft-ephem, crate:stkcraft-formats, command:kernel.state | public | unproved |
| num.root.brent | Brent root finder with bisection fallback | Brent 1973, Algorithms for Minimization without Derivatives, ch. 4 | crate:stkcraft-access, command:access.compute | public | unproved |

### Time

| id | name | source | used_by | status | proof |
|---|---|---|---|---|---|
| time.julian.date | Julian date and modified Julian date calendar conversion | Explanatory Supplement to the Astronomical Almanac (3rd ed., 2013), ch. 2 | crate:stkcraft-time, command:ui.screenshot | public | unproved |
| time.leap.taiMinusUtc | Cumulative leap-second offset and UTC/TAI conversion | IERS Bulletin C (latest issue), p. 1; IERS Conventions (2010), ch. 2 https://datacenter.iers.org/data/latestVersion/bulletinC.txt | crate:stkcraft-time, crate:stkcraft-formats, command:scenario.new | public | unproved |
| time.scale.tai | TAI time scale and the SI second | IERS Conventions (2010), ch. 2 (time scales) | crate:stkcraft-time, crate:stkcraft-formats | public | unproved |
| time.scale.tt | Terrestrial Time TT = TAI + 32.184 s | IAU 1991 Resolution A4; IERS Conventions (2010), ch. 2 (cross-check) | crate:stkcraft-time, crate:stkcraft-frames | public | unproved |

### Coordinates and reference frames

| id | name | source | used_by | status | proof |
|---|---|---|---|---|---|
| frames.geodetic.wgs84 | WGS84 geodetic to ECEF and inverse | NIMA TR8350.2 (3rd ed., 2000), §4; WGS84 ellipsoid definition | crate:stkcraft-frames, crate:stkcraft-scenario, command:object.create | public | unproved |
| frames.nutation.truncated | Low-accuracy nutation (four leading terms) and equation of the equinoxes | Meeus 1998, Astronomical Algorithms (2nd ed.), ch. 22 (low-accuracy nutation) | crate:stkcraft-frames, command:propagate.compute | public | unproved |
| frames.precession.iau2006 | IAU 2006 (P03) precession matrix | Capitaine, Wallace & Chapront 2003, A&A 412:567-586, §3 DOI 10.1051/0004-6361:20031527 | crate:stkcraft-frames, command:propagate.compute | public | unproved |
| frames.rotation.compose | Quaternion composition is associative | Shoemake 1985, Computer Graphics 19(3):245-254, §2 DOI 10.1145/325165.325242 | crate:stkcraft-frames, crate:stkcraft-render | public | lean:compose_assoc |
| frames.teme.icrf | TEME to ICRF rotation | Vallado, Crawford, Hujsak & Kelso 2006, AIAA 2006-6753 DOI 10.2514/6.2006-6753 | crate:stkcraft-astro, command:propagate.compute | public | unproved |

### Orbital mechanics

| id | name | source | used_by | status | proof |
|---|---|---|---|---|---|
| orbit.forces.j2j4 | J2-J4 non-spherical gravity acceleration | Montenbruck & Gill 2000, Satellite Orbits, ch. 3 DOI 10.1007/978-3-642-58351-3 | crate:stkcraft-astro, command:propagate.compute | public | unproved |
| orbit.j2.secular | J2 secular drift of RAAN, argument of perigee and mean anomaly | Vallado 2013, ch. 9; Montenbruck & Gill 2000, ch. 3 | crate:stkcraft-astro, command:propagate.compute | public | unproved |
| orbit.sgp4.initl | SGP4 initialization (INITL) | Hoots & Roehrich 1980, Spacetrack Report No. 3, §2; Vallado et al. 2006, AIAA 2006-6753, §3 DOI 10.2514/6.2006-6753 | crate:stkcraft-astro, command:propagate.compute, skill:satellite | public | unproved |
| orbit.twobody.kepler | Kepler equation solution and two-body state conversion | Vallado 2013, Fundamentals of Astrodynamics and Applications (4th ed.), ch. 2 | crate:stkcraft-astro, command:propagate.compute, skill:satellite | public | lean:root_unique |

### Access geometry

| id | name | source | used_by | status | proof |
|---|---|---|---|---|---|
| access.visibility.lineOfSight | Line-of-sight visibility against the central-body ellipsoid | Independent derivation from WGS84 ellipsoid geometry (NIMA TR8350.2) and the line-ellipsoid intersection condition; validated against analytic sphere cases | crate:stkcraft-access, command:access.compute | public | not-formalizable |

### Sensor geometry

| id | name | source | used_by | status | proof |
|---|---|---|---|---|---|
| sensor.fov.conic | Simple conic field-of-view test | Independent derivation from the cone half-angle definition; boresight and target directions from the owning object's frame | crate:stkcraft-scenario, command:access.compute | public | not-formalizable |

### Statistics and error propagation

| id | name | source | used_by | status | proof |
|---|---|---|---|---|---|
| stats.mean.sample | Sample arithmetic mean | Standard definition of the arithmetic mean; validation by hand-computed unit vectors | crate:stkcraft-report | public | unproved |

<!-- generated:mathlib-catalog:end -->

## Provenance rules

### `source` structure

`source` is a structured object rather than one free-text field; fields are below.

| Field | Type | Required | Description |
|---|---|---|---|
| `kind` | enum | yes | `book` / `paper` / `standard` / `derived` |
| `authors` | string[] | conditional | Required for books/papers: `surname, initials`; for standards, the issuing organisation |
| `year` | integer | yes | Year of publication or release |
| `title` | string | yes | Book/paper/standard title; for standards, the document number and one full name |
| `edition` | string | no | Edition, e.g. `2nd ed.` |
| `publisher` / `journal` | string | conditional | Publisher or journal name |
| `volume` / `issue` / `pages` | string | no | Journal volume/issue and pages |
| `chapter` / `section` | string | yes | The chapter/clause that locates the formula; a book to the chapter, a paper to the section, a standard to the clause |
| `formulaNumber` | string | no | Original formula number (e.g. `(3.42)`), for location only; never copies formula typesetting |
| `doi` | string | no | Preferred over URL; must resolve |
| `url` | string | no | Stable page; required when DOI is missing |
| `archivedUrl` | string | no | Stable copy (e.g. institutional archive); must not point to a temporary link |
| `retrievedAt` | string | yes | Access date (ISO 8601 date) |
| `revision` | string | no | Standard/document revision, e.g. `B-3`, `2010` |
| `localSha256` | string | no | SHA-256 of the local standards-library file, for version verification (see [ccsds-standards.md](ccsds-standards.md)) |
| `note` | string | no | Version differences, errata and replacement notes |

### Rules

1. **Locate the page, not just the book.** The chapter/clause must lead directly to the formula; "some book" counts as an incomplete source.
2. **DOI first, stable URLs.** Write a DOI when it resolves; otherwise a stable publisher or institutional-archive URL and record the access date.
3. **Standards: number and location only.** Cite "document number + version + clause + page" and never copy text, tables or examples (see [Boundary of not copying source text](#boundary-of-not-copying-source-text)).
4. **Versioned provenance.** Updates to a source for one algorithm (new standard edition, erratum, revised paper) do not overwrite the old record; keep `revision` and `retrievedAt`, and handle numerical behaviour changes per [Version and release policy](#version-and-release-policy).
5. **`derived` is controlled.** Only for pure geometry/definition formulas with no original algorithm literature; it must give both the specification basis (specific WGS84, IERS or IAU clauses) and the verification method (brute-force sampling, independent implementation, conserved quantities). Never write `derived` as "specified by the standard".
6. **Forbidden sources.** Never cite GPL/LGPL/AGPL implementation source (do not read, copy or translate it); never cite file contents, help text or examples from an STK installation; never cite unpublished internal documents or pirated PDFs.
7. **An oracle is not a source.** STK, nyx-space and similar are only black-box comparisons in the owner environment; results are archived for review, never used as a source, never in CI and never written as "matches STK".
8. **Test vectors have sources too.** Public test sets record publisher and version; self-authored vectors record the generator script and verification method; every vector records licence and origin.
9. **Incomplete provenance fails the gate.** Entries missing `kind`, `chapter`, `year` or DOI/URL (or a specification basis for `derived`) cannot be marked `public`.
10. **Review responsibility.** Before every mathlib minor release, sample at least 10% of public formulas and check item by item that the source is locatable, tests pass and `used_by` is not stale; record the sample in the release notes.

### Boundary of not copying source text

| Allowed | Not allowed |
|---|---|
| Algorithm name, authors, year, section, DOI/URL | Standard body paragraphs, tables, figures, example messages, help text |
| Semantic summary and variable definitions in our own words | Long sentence-by-sentence translations of papers or textbooks |
| An equivalent formula rewritten with our symbols and notation | Original formula typesetting, numbering system, illustrations |
| Inputs/outputs, units, assumptions, validity range, known limitations | Third-party implementation code, comments, test data (including GPL/AGPL source) |
| Test purpose, vector source, tolerance and verification conclusion | User data, internal documents, STK scenario samples |

Fixed citation formats (shared by reports, UI and AI):

- Book: `Hairer, Nørsett & Wanner 1993, Solving ODEs I (2nd ed.), §II.1, DOI 10.1007/978-3-540-78862-1`
- Paper: `Vallado, Crawford, Hujsak & Kelso 2006, AIAA 2006-6753, §3, DOI 10.2514/6.2006-6753`
- Standard: `CCSDS 502.0-B-3, §5.2, p.31` (number and location only, never body text)
- Independent derivation: `derived; specification basis NIMA TR8350.2 §4; verification see <test id>`

A mathematical formula is a method, not an expression: we may write an equivalent form with our own symbols and
notation, noting "rewritten from source X"; scanning, excerpting or rearranging the original is not allowed.

## Tests and gates

### Test vector types

| Type | Requirement | Example | In CI |
|---|---|---|---|
| `published` | Public test set with publisher/version/licence recorded | IERS/IAU test values, Vallado SGP4 test set | yes |
| `independent` | Result from an independent derivation or second method, with an explicit tolerance | Two-body analytic solution, geometric brute-force recomputation | yes |
| `property` | Property tests: round-trip, monotonicity, dimensions, boundaries | Elements↔state round-trip, UTC↔TAI round-trip | yes |
| `bruteforce` | High-density sampling comparison | Access interval boundaries against 1 s sampling | yes (small scale) |
| `conservation` | Conserved quantities/invariants | Two-body energy, momentum | yes |
| `oracle` | External black-box comparison | STK/nyx-space synthetic cases | no (archived in the owner environment) |

Every public formula must have at least a `published` or `independent` vector; `oracle` alone does not pass.
Tolerances must be stated in `tests` and match the `accuracy` claim.

### Gate: `cargo xtask mathlib`

| Usage | Behaviour |
|---|---|
| `cargo xtask mathlib --check` | Default; verifies registry, tests, `used_by` and documentation sync; non-zero exit on failure |
| `cargo xtask mathlib --report` | Reports public/planned/deprecated counts, per-domain coverage and missing items (JSON and text) |
| `cargo xtask mathlib --write-docs` | Regenerates the catalogue blocks of `docs/mathlib.md`; generated artefacts are never hand-edited |

`cargo xtask ci` calls `--check`; failure blocks merges. Checks are as follows.

| Check | Requirement | Failure example |
|---|---|---|
| ML-01 | Ids unique, dot-separated lowercase, valid domain prefix, never reused | Two entries both `astro.sgp4.initl` |
| ML-02 | Required fields present and non-empty | Missing `source.chapter` |
| ML-03 | Provenance locatable: book/paper to the section, standard to the clause/page, DOI/URL resolves | Only "Vallado's book" |
| ML-04 | Tests referenced by `tests` exist and pass; every public formula has at least one valid vector | Misspelt test id, deleted test |
| ML-05 | `used_by` non-empty and every target resolves to a real crate/command/object/skill/report | References a deleted command `propagate.old` |
| ML-06 | `implementation` points to the unique existing implementation; no second registration of the same formula | Two entries point to different implementations with the same semantics |
| ML-07 | The `docs/mathlib.md` catalogue blocks match the registry (`--check` has no diff) | Registry changed without regeneration |
| ML-08 | No forbidden sources; generated documentation and specs contain no standard body text or long translations (source blocklist + field length limits) | A standard paragraph pasted into a summary |
| ML-09 | `planned` is excluded from public counts and does not require `used_by`/tests; `deprecated` must name a replacement id | A planned entry fakes `used_by` |
| ML-10 | `accuracy` matches test tolerances; unmeasured is labelled `target` | Claims 1e-9 but the test tolerance is 1e-3 |
| ML-11 | `since` is valid; cross-version changes are recorded in the CHANGELOG | A new formula without `since` |
| ML-12 | FormulaSpec `schemaVersion` valid; unknown enum values rejected | `domain: math` |

Gate failures do not allow "merge first, fix later"; genuine exceptions need owner approval, an ADR record and an
entry in [gaps.md](gaps.md), and the exception entry must not be marked `public`.

## Algorithm provenance in reports and the UI

### Reports

Every report generates an "algorithms and sources" block at the end, listing all formulas used with their sources.
Example:

| Report/view | Algorithm | Formula id | Source |
|---|---|---|---|
| Orbit report (SGP4) | SGP4 initialisation and propagation | `astro.sgp4.initl`, `astro.sgp4.propagate` | Vallado et al. 2006, §3, DOI 10.2514/6.2006-6753 |
| Orbit report (HPOP) | Integrator and force model | `num.integrate.rkf45`, `astro.forces.j2j4`, etc. | Hairer et al. 1993, §II.1; Montenbruck & Gill 2000, ch. 3 |
| Access report | Elevation, occultation, interval refinement | `access.elevation`, `access.lineOfSight.occlusion`, `access.interval.refine` | derived + NIMA TR8350.2 §4; Brent 1973, ch. 4 |
| Time column | Leap seconds and time scales | `time.leap.taiMinusUtc` | IERS Bulletin C (latest issue) |
| Coverage report (V0.2) | Coverage multiplicity, gaps | `coverage.multiplicity`, `coverage.gap` | derived; verification method in the spec |

- **Machine-readable provenance.** JSON reports and export metadata carry `formulaIds`, `sourceIds`, `mathlibVersion`, `registrySha256`, `tolerance`, `eopVersion` and `leapSecondVersion`.
- **Unverified markers.** When accuracy is unmeasured or the source is `derived`, reports mark `target` or `unverified`, never a definite conclusion.
- **No invented citations.** Framework code, templates or user-defined columns without a registered formula show "no registered formula"; sources are never invented.

### UI

- **Formula browser.** Search by id, name, domain or `used_by`; the detail page shows all FormulaSpec fields and the original citation format; read-only.
- **Context entry points.** Object property panels (propagator, frame, sensor field of view) show an "algorithm" link; report previews show the "algorithms and sources" block.
- **Status badges.** `public` shows "audited", `planned` shows "planned", `deprecated` shows "deprecated" with the replacement id, and `derived` shows "independent derivation".
- **Offline capable.** Formula data comes from the local registry and knowledge pack, with no network or AI dependency.

### Read-only interfaces

The formula registry is exposed through read-only interfaces: the commands are `mathlib.lookup` (search and read by
id, domain or `used_by`) and `mathlib.cite` (produce the fixed citation format); MCP resources are
`stkcraft://mathlib/{id}` and `stkcraft://mathlib`. Transport, authentication and error codes are maintained by
[control-protocol.md](control-protocol.md) and [mcp.md](mcp.md); this document defines only read semantics and
return fields (the public FormulaSpec subset: id, name, domain, source, assumptions, used_by, limitations) and no
write interface.

## Interfaces with knowledge / AI

The formula registry is one section of the knowledge pack (see [knowledge-and-skills.md](knowledge-and-skills.md)):

- **Inclusion scope.** Public fields of `public` entries; `planned` includes only id and name marked unusable; `deprecated` includes the id and replacement relation.
- **Search keys.** id, name, domain, symbols, authors/year, `used_by`, reverse lookup from reports/commands.
- **Return fields.** id, name, domain, source summary, assumptions, used_by, limitations, version; the full FormulaSpec comes from `mathlib.lookup`, and citation strings from `mathlib.cite`.

| Consumer | Interface | Behaviour |
|---|---|---|
| Humans (UI/CLI) | Knowledge panel `mathlib.*`, `stkcraft-cli knowledge formula <id>` | Search, view sources and use sites; read-only |
| AI | `system.knowledge` → `knowledge.search` → `mathlib.lookup` → `mathlib.cite` | Cite formula id + source + assumptions; never derive unregistered formulas |
| Reports | Report metadata `formulaIds` | Generate the "algorithms and sources" block |
| Object skills | `formulas` in `skill.json` | List the object's related formulas and their roles |
| Audit | `used_by` reverse index | Look up formulas from a command or report field |

**AI rules.**

- Explaining a numerical result must cite the formula id and source; model memory must never fill in a source.
- For "how does algorithm X compute", first return the FormulaSpec assumptions and validity range; when unregistered, say plainly "the knowledge pack has no such formula" and may suggest registered related formulas.
- Never generate new formulas, modify the registry or claim a formula "conforms to the standard"; numbers come only from command execution results.
- Citation format matches reports: `[formula astro.sgp4.initl · Vallado et al. 2006 · §3]`; when citing library documents too, show both formats side by side.
- Offline or without a key, formula search still works; AI is only an optional explanation layer.

## Version and release policy

### Versions

| Change type | Version impact | Handling |
|---|---|---|
| New formula | minor | New id, tests, `used_by`, documentation |
| Implementation defect fix with numerical change for the same algorithm | patch or minor | Record in the CHANGELOG; update accuracy claims and report markers together |
| Source update (same algorithm, same semantics) | patch | Update `source.revision`/`retrievedAt`, keep the old record |
| Algorithm replacement or semantic change | major | New id; old id marked `deprecated` with a replacement |
| FormulaSpec structure change | major + `schemaVersion` | Migration chain and compatible reading |
| Breaking public API change | major | Per semver; downstream migrates per the CHANGELOG |

- Formula ids are never reused; deprecated entries stay for at least two minor versions before removal, and removal is recorded in the CHANGELOG.
- The `mathlib` version and registry hash are recorded in the project manifest and report provenance, so "same scenario, same version, same algorithm" is reproducible.
- Decoupled from the app version: V0.1.0 uses `mathlib 0.1.x`; app release notes state the mathlib version and formula count used.

### Release and promotion

- **V0.1.0 phase.** `mathlib` is an internal workspace crate (0.x) and is not published to crates.io; the API may change but must go through the CHANGELOG and version numbers.
- **Release conditions.** No API stability promise before 1.0; at 1.0 the public API freezes and follows semver.
- **Conditions for promotion to craft-libs:** depends only on allowlisted crates; no dependency on STKCraft-internal types; complete public API documentation; reproducible tests and vectors; cross-platform and WASM builds pass; dual-licence files and SPDX headers present; the package contains no standard body text, user data or kernel data; a CHANGELOG and an MSRV statement exist.
- **Release checklist:** `cargo publish --dry-run` passes; documentation builds on docs.rs; the package file list is manually reviewed; licences and attribution for data tables (leap-second table, EOP, star catalogues) are written into [ATTRIBUTION.md](../../ATTRIBUTION.md) or the data file headers; release notes list the formula count and additions/deprecations.
- **Downstream use.** Other Craft applications use it through crates.io or a git dependency, never copying source; consumers keep the mathlib version and sources in their reports.

## Relationship to other documents

- [architecture.md](architecture.md): crate layering, dependency direction and input caps; mathlib's L0/L1 position and the division with `math`/`frames`/`astro`/`access` follow the architecture.
- [knowledge-and-skills.md](knowledge-and-skills.md): how the formula registry enters the knowledge pack, how AI searches and cites it, and how object skills list formulas.
- [ai.md](ai.md): the AI provider, consent and citation rules; this document defines the formula citation format and the "no invented sources" boundary.
- [ccsds-standards.md](ccsds-standards.md): document numbers, versions and local file hashes for standard sources; this document never copies standard body text.
- [releasing.md](releasing.md): public-library release, dependency licences and the release checklist; the mathlib promotion conditions connect to it.
- [gaps.md](gaps.md) and [roadmap.md](docs-roadmap.md): M13 effort, gaps and delivery order; numbers here match them.
- [ADR 0005](adr/0005-mathlib-and-skills.md): the decision, rationale and alternatives for mathlib as a public library with a provenance gate and knowledge/skills as a single source of truth.
- [formal-methods.md](../formal-methods.md) and [ADR 0007](adr/0007-mathlib4-lean.md): the role, scope, toolchain and no-link/no-bundle boundary of the mathlib4/Lean 4 formal layer.

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-09 | minor | Align active owner version/changelog policy and foundation-first current-state boundaries; preserve earlier design records |
| 2026-11-08 | major | Initial version: mathlib public-library positioning, FormulaSpec field table and full example, example formula catalogue for eight domains (all examples, to be implemented), provenance rules and the no-copy boundary, `cargo xtask mathlib` gate (ML-01–ML-12), report/UI provenance display, knowledge-pack and AI citation interfaces, version and release/promotion policy |
| 2026-11-08 | major | Adopted the mathlib4/Lean 4 formal layer: runtime library renamed `stkcraft-mathlib`, FormulaSpec gains `lean`/`proofStatus`, added formal-field description and M17, numbers updated to 1,260–1,950 / 3,840–5,890, numerical dimension 35% |
