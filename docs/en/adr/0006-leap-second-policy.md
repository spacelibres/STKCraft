> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** major · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

# ADR 0006: Leap-second policy — table-driven, frozen, no custom algorithm

- **Status:** Accepted (2026-11-08)
- **Date:** 2026-11-08
- **Scope:** From V0.1.0 (M1: scenario, time and object model, including the leap-second policy; 63–87 agent-hours, estimated)
- **Related:** [leap-seconds.md](../leap-seconds.md), [architecture.md](../architecture.md), [ccsds-parity.md](../../ccsds-parity.md), [file-format-parity.md](../file-format-parity.md), [mathlib.md](../mathlib.md), [ai.md](../ai.md), [knowledge-and-skills.md](../knowledge-and-skills.md), [ADR 0002](0002-ccsds-first-and-spice-kernels.md), [ADR 0001](0001-clean-room-and-open-standards.md)

## Context

**External facts.** The 28th General Conference on Weights and Measures (CGPM) decided at Versailles on
2026-10-13~15 that from **2027-05-20** no leap seconds will be inserted worldwide, and the maximum allowed
deviation between UTC and UT1 is relaxed from 0.9 s under the historical mechanism to **3600 s (1 hour)**.
Previously, from 1972-01-01, UTC followed UT1 through leap seconds: a base offset of 10 s, 27 positive leap
seconds to date and no negative ones, the last effective on 2017-01-01, with the current
`TAI − UTC = 37 s`. The deciding body is the CGPM, not the IAU; the IAU only defines astronomical time-scale
relations such as TT/TDB and the celestial reference frame, never leap seconds. The facts and per-record data are
in [leap-seconds.md](../leap-seconds.md).

**Why decide now.** STKCraft's internal time and all computations build on TAI seconds; UTC/GPS/TT/TDB are
derived. Time is the input to everything: scenario epochs and time ranges, propagation and access, CCSDS time
codes and ADM/TDM time tags, NAIF kernel time tags, reports and UI display, project files and manifests, AI and
the knowledge pack. Without explicit modelling of the 2027-05-20 freeze, the software fails in three places at
once: smoothing or mis-computing historical leap seconds; still waiting for/inserting `23:59:60` after the
freeze; or storing UTC as a linear scale. All three pollute numerical results and are hard to notice afterwards.

**The tension.** On one hand, leap seconds are changeable decisions by an external authority (CGPM/BIPM/IERS),
so the software must not hard-code them into an algorithm; on the other, users ask for "automatic handling,
without writing a new algorithm". The only viable answer: make the policy **versioned data**, with the time module
doing only table lookup and mapping; the freeze is a flag in the data, not a branch in the code. This matches the
house rules: time goes through `chrono`, leap seconds are data not an algorithm, and internal time uses TAI
seconds.

**Constraints.** Clean room (public specifications and public data only, never copy standard text); licence
allowlist (no MPL dependencies such as hifitime); "never crash" (parse failures return errors, never panic);
reproducibility (same scenario, version and data must give the same result); testability (CI verifies boundaries
with no network and no external oracle).

## Decision

### 1. Table-driven with a freeze flag

- Policy data ships with the application and contains `leapSecondPolicy = CGPM-2026`,
  `leapSecondsFrozenAfter = 2027-05-20T00:00:00Z`, `taiMinusUtcAtFreeze = 37 s`,
  `utcUt1MaxDeviation = 3600 s`, the history-table version and SHA-256, 27 historical insertion records and the
  1972-01-01 base offset.
- The `time` crate provides only two thin functions: "look up the offset for a UTC instant and accumulate" and
  "map a TAI instant back to a UTC label"; the code contains no leap-second date constants, no "try to insert
  every half year" logic and no calendar conversion (calendars go through `chrono`).
- After the freeze the lookup returns a constant 37 s labelled `provenance = frozen`; the historical range
  returns the table offset labelled `historical`; an unmappable instant returns an error.
- User override files may correct only historical offsets and are labelled `overridden`; post-freeze offsets
  cannot be overridden (`time_override_after_freeze`), or projects would not be reproducible.

### 2. Freeze semantics

- No new leap-second records are allowed from the freeze instant (inclusive): loading validates that every record
  takes effect before the freeze instant, and rejects the table otherwise.
- `23:59:60` is valid only when the history table has a leap second effective at that midnight; from
  2027-05-20 onward it is always rejected, including `2027-05-19T23:59:60Z` (the table has no "effective at
  2027-05-20 midnight" record, so a nearby date does not make it valid).
- Historical leap seconds still parse and format: `23:59:60` on dates such as `2012-06-30`, `2015-06-30` and
  `2016-12-31` reads and writes as usual and round-trips unchanged.
- Unknown leap seconds are always rejected (`time_unknown_leap_second`), never guessed, silently corrected or
  "rounded to the nearest"; a `60` second in TAI/GPS/TT/TDB labels is likewise rejected.
- UTC before 1972-01-01 used rubber seconds and is out of scope; UTC conversion returns
  `time_utc_epoch_undefined`, while internal TAI and calendar dates are unaffected.

### 3. No custom algorithm

The "write a leap-second algorithm" route is explicitly rejected: no leap-second calendar, no built-in date
constants, no June/December polling, no external time library. Reasons: data can be independently reviewed and
updated while an algorithm expires with the policy; after 2027-05-20 any automatic insertion logic produces wrong
data; house rules require calendars to go through `chrono` and forbid hand-written calendar conversion; a table
can be exhaustively tested, while an algorithm can only be validated by future decisions. If a negative leap
second or another policy change ever comes, only a new `−1` record or new policy id is added, not a code path.

### 4. Versioning and reproducibility

- The table version and SHA-256 are written into the project manifest, CLI/MCP version output, report provenance
  and the knowledge pack; opening a project whose manifest version differs from the running application only
  warns and explains the difference, never silently reinterprets saved UTC labels.
- A policy id outside the built-in set is rejected (`time_policy_unknown`) with no fallback; a table hash
  mismatch is rejected (`time_table_hash_mismatch`).
- The next CGPM decision adds a policy id and table version, updating this ADR and
  [leap-seconds.md](../leap-seconds.md) when needed; normal changes do not touch code.

### 5. Parsing and formatting rules

- All conversions go through the `time` crate's UTC↔TAI functions; callers (CCSDS, ADM/TDM, CLI, UI, AI) must not
  write special branches.
- Formatting emits `23:59:60` only at historical leap seconds and never `60` after the freeze; fractional
  seconds round half-to-even, locating the segment before rounding across a leap-second boundary.
- Errors are locatable, assertable and never panic; input is treated as hostile; error codes are in the error
  table of [leap-seconds.md](../leap-seconds.md).

### 6. The test matrix is the gate

- Cases cover 2016-12-31 (historical leap second), 2017-01-01 (current 37 s), 2027-05-19/20 (freeze boundary),
  2027-05-21, an arbitrary day in 2030, GPS/TT/TDB comparisons, round-trips of all 27 historical events,
  unknown/out-of-range/hostile input, wrong policy id and table hash, and LSK conflicts.
- All cases join CI; gate 8 of the V0.1.0 acceptance gates requires the policy to take effect automatically:
  tests pass around 2027-05-20, no `23:59:60` after the freeze, historical leap seconds still parse.
- TDB conversion is compared against the formula library (`time.kernel.et`, etc.) and public values with a 1 ms
  target tolerance; STK output is never treated as the time definition, only as a black-box oracle whose results
  are recorded.

### 7. Impact and responsibility boundary

- **CCSDS 301.0-B-4 time codes and ADM/TDM time tags:** UTC tags follow this policy; the field layer has been
  checked (ASCII Time Code A/B allow a leap-second value, Annex A binary CCS uses `60` for a positive and `58`
  for a negative leap second, and the standard is not revised), and implementation maps per the history table;
  reading/writing never produces a post-freeze `60`, and reading a post-freeze `60` is explicitly rejected —
  this is a runtime time policy, not a change of the standard's field range.
- **NAIF/SPICE LSK:** the built-in table is authoritative and the LSK only interprets kernel time tags; on
  conflict a warning is emitted and the built-in table wins; kernels stay read-only and are never rewritten;
  ET/TDB is continuous without leap seconds, so the freeze does not affect ephemeris numbers.
- **EOP/UT1:** UT1 still comes from the EOP DUT1; after the freeze DUT1 may grow to 3600 s, so code and tests
  must not assume `|DUT1| < 1 s` and must add a synthetic large-DUT1 case.
- **Knowledge pack and AI:** the policy is a knowledge-pack entry `time.policy.leapSeconds` projected from
  `time` data by `cargo xtask knowledge`; AI cites the policy id, table version and this document; it must not
  invent post-2027 leap seconds; on conflict it explains that the built-in table is authoritative and never
  modifies data automatically.

## Consequences

- **Effort.** The policy is counted in V0.1.0 M1 (scenario, time and object model, 63–87 agent-hours,
  estimated); V0.1.0 remaining is 1,260–1,950 agent-hours. There is no extra effort for "writing a leap-second
  algorithm"; the main cost is data, boundary tests and documentation.
- **Correctness.** Time computation is continuous and explainable around 2027-05-20: constant 37 s after the
  freeze, historical leap seconds preserved; UTC label parsing/formatting has definite answers; invalid input is
  rejected rather than guessed. All boundary tests join CI, so regressions are detectable.
- **Reproducibility.** Policy id + table version + SHA-256 are recorded in the project manifest, reports and the
  knowledge pack; the same scenario, version and data recompute identically; users cannot override post-freeze
  offsets, avoiding projects that "seem to run but are not reproducible".
- **Maintainability.** The next CGPM decision needs only new data and a new policy id; no time-module rewrite, no
  calendar re-derivation. The table mirrors external facts and can be reviewed item by item.
- **Impact on time codes and kernels.** CCSDS time codes and ADM/TDM time tags can no longer write a post-freeze
  `23:59:60`, and invalid tags are clearly rejected on read; LSK conflicts with the built-in table warn and the
  built-in table wins; ET/TDB numbers are unchanged. The risk lies in third-party files and old LSKs: handled with
  warnings and documentation, never by silently accepting conflicts.
- **Impact on Earth orientation.** After the freeze `|DUT1|` may grow to 3600 s, invalidating any assumption
  that "leap seconds keep DUT1 within 0.9 s"; GMST/GAST, ERA, ICRF↔ITRF and topocentric geometry need large-DUT1
  tests, which is the main numerical-audit cost of this decision.
- **Impact on AI/knowledge pack.** The pack must contain the policy entry generated from `time` data, or AI will
  answer about post-2027 leap seconds from training memory; generation consistency is CI-checked and AI citations
  are verifiable.
- **Risks and costs.** ① 2027-05-20 is not a traditional leap-second insertion date, so the freeze semantics and
  "last insertion" must be verified against the resolution text (see the to-be-verified list in
  [leap-seconds.md](../leap-seconds.md)); ② the history table must be reviewed record by record, and if a
  correction is found before delivery only the data version is raised; ③ third-party tool behaviour is not
  measured, so no compatibility is claimed; ④ users' intuitive expectations of growing DUT1 after the freeze need
  documentation and UI explanation; ⑤ the CCSDS field layer has been checked but must be pinned by tests
  (ASCII A/B allow a leap-second value, binary CCS `60` positive/`58` negative), and rejecting `23:59:60` after
  the freeze is runtime policy, never written as a standard field change.

## Alternatives

**A. Write our own leap-second calendar/algorithm (June/December polling, automatic insertion).** Rejected.
It bakes an external decision into code and necessarily produces wrong data after 2027-05-20; hand-written
calendars violate house rules (calendars go through `chrono`); future decisions cannot be exhaustively tested;
every policy change needs a release and a code change.

**B. Ignore the CGPM-2026 decision and keep the historical mechanism.** Rejected. After 2027-05-20 UTC inserts
no leap seconds, so continuing to wait/insert gives wrong instants; the user explicitly asked for "automatic
handling", and ignoring the policy leaves the error to the user.

**C. Hard-code dates and offsets in code (e.g. fix 37 s after 2027).** Rejected. The policy will change, and
hard-coding turns a data change into a code change; the table version and SHA-256 could not be recorded, so the
result is not reproducible; the 27 historical records should not be scattered in code either.

**D. Depend on hifitime, a time-zone database or an external time service.** Rejected. hifitime is MPL-2.0 and
not on the licence allowlist; external time services and network requests violate local-first and "offline by
default"; time-zone databases do not provide TAI/UTC leap-second semantics and their version drift is
uncontrolled.

**E. Use only the NAIF LSK as the time authority.** Rejected. An LSK is input data, user-replaceable and
version-variant, and cannot be the project-internal authority; kernels are read-only and may lack the latest
records; on conflict between the built-in table and an LSK the built-in table must win with a warning. The LSK
serves only to interpret kernel time tags.

**F. Allow users to override post-freeze offsets ("users can change what they want").** Rejected. Projects would
not be reproducible: the same file would give different instants on different machines; only doing what the
policy says counts as automatic handling. Only historical-range overrides are kept, labelled `overridden`, with
the source shown in reports.

**G. Smooth/interpolate across the 2027-05-20 boundary to avoid a discontinuity.** Rejected on a false premise:
after the freeze `TAI − UTC` is a constant anyway, so there is no discontinuity to smooth; artificial smoothing
would introduce ~0.5 s errors and break UTC label parsability. If a negative leap second ever occurs, it is still
one `−1` record in the table.

## References

- CGPM 28th meeting (2026-10-13~15, Versailles) resolution on stopping leap-second insertion and relaxing the
  UTC–UT1 deviation; BIPM public meetings and resolution documents: <https://www.bipm.org/>
- IERS Bulletin C (leap-second announcements) and IERS Conventions (2010) chapter 2 time scales and chapter 5
  Earth orientation: <https://www.iers.org/>
- CCSDS 301.0-B-4 *Time Code Formats* and NDM-family time-tag semantics: <https://public.ccsds.org/>
- NAIF/SPICE documentation: LSK and the time system (public specification): <https://naif.jpl.nasa.gov/naif/>
- IS-GPS-200 time system (fixed relation of GPS time to TAI/UTC)
- IAU 1991 Resolution A4 (definition of TT, TT = TAI + 32.184 s)
- Craft house rules (time through `chrono`, clean room, licence allowlist): <https://github.com/storytold/craft-contrib>
- This repository: [leap-seconds.md](../leap-seconds.md), [architecture.md](../architecture.md), [ccsds-parity.md](../../ccsds-parity.md), [file-format-parity.md](../file-format-parity.md)

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-08 | major | Initial version: CGPM-2026 background and historical mechanism; decision on table-driven + frozen + no new algorithm + versioning + test gate; impact on CCSDS/kernels/EOP/AI; effort and risks; seven alternatives and rejection reasons |
| 2026-11-08 | minor | Added 301.0-B-4 field-layer verification conclusions (ASCII A/B leap-second value, binary CCS `60`/`58`) and the runtime-policy boundary |
