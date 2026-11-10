> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** major · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

# STKCraft leap-second policy (Leap Seconds)

This document defines STKCraft's **single leap-second policy**: leap seconds are **data** shipped with
the application version, not an algorithm. The 28th General Conference on Weights and Measures (CGPM)
decided to stop inserting leap seconds from 2027-05-20 and to widen the maximum allowed UTC–UT1
deviation to 3600 s; from then on UTC no longer has `23:59:60`, while historical leap seconds still
parse. The policy is part of V0.1.0 **M1 (scenario, time and object model, 63–87 agent-hours,
estimated)**; V0.1.0 remaining work is **1,260–1,950 agent-hours**. This document is a design baseline:
behaviour, error codes and the test matrix are `target`, performance and effort are `estimated`, and
the following acceptance claims require recorded evidence; current implementation and acceptance are tracked in the [project plan](project-plan.md).

Related documents: the decision and alternatives are in [ADR 0006](../adr/0006-leap-second-policy.md);
time's place in the architecture, internal TAI representation and input limits are in
[architecture.md](architecture.md); CCSDS time codes and NDM time tags are in
[ccsds-parity.md](ccsds-parity.md); the leap-second table version recorded in file manifests is in
[file-format-parity.md](file-format-parity.md); formula sources are in [mathlib.md](../mathlib.md);
knowledge-pack and AI citations are in [knowledge-and-skills.md](../knowledge-and-skills.md) and
[ai.md](../ai.md); milestones, gaps and headline numbers are in [roadmap.md](docs-roadmap.md),
[gaps.md](gaps.md) and [ROADMAP.md](ROADMAP.md).


**Integration update, 2026-11-10 (code 331dcba):** The merged code uses integer-nanosecond `Epoch`/`TimeSpan` and native schema 11, rejecting older schemas. Some numerical paths still use `TaiSeconds(f64)`; full time unification is pending. Older schema 8/9 and floating-only observations below describe earlier snapshots and do not override the [current time plan](time-system-plan.md). No source code is changed by this integration.

## Summary of conclusions

| Item | Conclusion | Label |
|---|---|---|
| Policy id | `CGPM-2026`: the 28th CGPM, 2026-10-13~15 (Versailles), decided to stop inserting leap seconds | verified fact |
| Freeze start | `leapSecondsFrozenAfter = 2027-05-20T00:00:00Z` (UTC); no leap second is inserted at or after this instant | verified fact |
| Post-freeze offset | `TAI − UTC = 37 s`, constant; unchanged until the next policy change | verified fact |
| UTC–UT1 limit | Maximum allowed deviation 3600 s (1 hour), replacing the historical 0.9 s | verified fact |
| Historical leap seconds | 27 since 1972, all positive, no negative leap seconds; the last took effect on 2017-01-01 | verified fact |
| Decision body | **CGPM (General Conference on Weights and Measures)**, not the IAU; the IAU defines TT/TDB and celestial-reference-frame relationships | verified fact |
| Implementation | Versioned table + freeze marker; the time module follows the table and does not implement a custom leap-second algorithm | design decision |
| Parsing rules | Historical leap seconds parse; `23:59:60` is rejected at and after 2027-05-20; leap seconds absent from the table are rejected, never guessed | design decision (target) |
| Test matrix | 2016-12-31, 2017-01-01, 2027-05-19/20, 2027-05-21, an arbitrary day in 2030, GPS/TT/TDB comparisons | target, runs in CI |
| Acceptance gate | V0.1.0 gate 8: the leap-second policy takes effect automatically (tests before/after 2027-05-20, no `23:59:60`) | acceptance requirement |

## Time-scale relationships

Current scenario instants use `Epoch(i128)` integer nanoseconds on the TAI timeline and intervals use `TimeSpan`. The reference instant remains `2000-01-01T00:00:00 UTC` (`00:00:32 TAI`), not J2000 TT/TDB or TAI midnight. Some numerical paths still retain `TaiSeconds(f64)`; this is migration debt, not a second authoritative clock. See [current time plan](time-system-plan.md). Owner-specified leap-second policy below is unchanged.

| Scale | Defining relationship | Leap-second semantics | Use |
|---|---|---|---|
| TAI | International Atomic Time, continuous and uniform | no leap seconds, always linear | sole internal storage scale, time base for all computations |
| UTC | civil time derived from TAI | historically had leap seconds; frozen from 2027-05-20 with `TAI − UTC = 37 s` constant | display, UTC time tags in CCSDS/ADM/TDM, user input |
| GPS | `GPS = TAI − 19 s` (constant) | no leap seconds; `GPS − UTC = 18 s` (constant after freeze, historically incremented by each positive leap second) | GPS observation and ephemeris interoperability |
| TT | `TT = TAI + 32.184 s` | no leap seconds; `TT − UTC = 69.184 s` (constant after freeze) | precession-nutation, ephemeris time-scale conversion |
| TDB | `TDB ≈ TT + periodic terms` (amplitude about ±1.7 ms), via public formulas | no leap seconds | deep-space ephemerides, NAIF kernel time tags (ET) |
| UT1 | Earth rotation time, `UT1 = UTC + DUT1`, DUT1 from EOP data | leap seconds once kept the DUT1 deviation within 0.9 s; after freeze DUT1 can grow, up to 3600 s | Earth orientation, GMST/GAST and ICRF↔ITRF |

Relationships (after freeze, at a UTC instant):

- `TAI = UTC + 37 s`
- `GPS = UTC + 18 s`
- `TT = UTC + 69.184 s`
- `UT1 = UTC + DUT1`, `UT1 − TAI = DUT1 − 37 s`

**Note: the table describes two segments, historical and post-freeze; it is not a formula that "always
gives 37 s".** From 1972-01-01 to 2017-01-01, `TAI − UTC` increased from 10 s to 37 s over 27 positive
leap seconds; the value for each segment comes from the policy table and must not be hard-coded.

## History: 27 leap seconds since 1972

The modern UTC leap-second mechanism starts on 1972-01-01: `TAI − UTC = 10 s` is the base offset, and
positive leap seconds were inserted at the last second of 30 June or 31 December (UTC `23:59:60`) to
keep UTC tracking UT1. By 2017-01-01 there had been **27 insertions, all positive, no negative leap
seconds**; the current `TAI − UTC = 37 s` (10 + 27). Leap seconds are decided within the CGPM/BIPM
system, with the IERS announcing each half-year decision in Bulletin C.

| # | Effective date (UTC midnight) | `TAI−UTC` before | `TAI−UTC` after |
|---:|---|---:|---:|
| — | 1972-01-01 (base offset, not a leap second) | — | 10 s |
| 1 | 1972-07-01 | 10 | 11 |
| 2 | 1973-01-01 | 11 | 12 |
| 3 | 1974-01-01 | 12 | 13 |
| 4 | 1975-01-01 | 13 | 14 |
| 5 | 1976-01-01 | 14 | 15 |
| 6 | 1977-01-01 | 15 | 16 |
| 7 | 1978-01-01 | 16 | 17 |
| 8 | 1979-01-01 | 17 | 18 |
| 9 | 1980-01-01 | 18 | 19 |
| 10 | 1981-07-01 | 19 | 20 |
| 11 | 1982-07-01 | 20 | 21 |
| 12 | 1983-07-01 | 21 | 22 |
| 13 | 1985-07-01 | 22 | 23 |
| 14 | 1988-01-01 | 23 | 24 |
| 15 | 1990-01-01 | 24 | 25 |
| 16 | 1991-01-01 | 25 | 26 |
| 17 | 1992-07-01 | 26 | 27 |
| 18 | 1993-07-01 | 27 | 28 |
| 19 | 1994-07-01 | 28 | 29 |
| 20 | 1996-01-01 | 29 | 30 |
| 21 | 1997-07-01 | 30 | 31 |
| 22 | 1999-01-01 | 31 | 32 |
| 23 | 2006-01-01 | 32 | 33 |
| 24 | 2009-01-01 | 33 | 34 |
| 25 | 2012-07-01 | 34 | 35 |
| 26 | 2015-07-01 | 35 | 36 |
| 27 | 2017-01-01 | 36 | **37** |

- The table above is **design-baseline data**; before delivery, verify each row against IERS Bulletin C
  and public BIPM announcements; the table ships as a data file (version + SHA-256), and any correction
  only increments the data version, never changes code.
- No negative leap second has ever occurred (UTC `23:59:59` repeated for one second); the data model is
  still "signed integer offset records", so a future negative leap second is just a `−1` record, not a
  new algorithm.
- Before 1972 UTC used "rubber seconds" (frequency offsets) rather than leap seconds; that is outside
  this policy; see [boundaries and open verification](#boundaries-and-open-verification).

## The CGPM-2026 decision

- **Time and place:** the 28th General Conference on Weights and Measures (CGPM), 2026-10-13~15,
  Versailles.
- **Decision:** stop inserting leap seconds globally from **2027-05-20**; widen the maximum allowed
  UTC–UT1 deviation from the historical 0.9 s to **3600 s (1 hour)**.
- **Body:** the deciding body is the **CGPM**, not the IAU. Leap-second insertion/removal and the
  definition of UTC belong to the CGPM/BIPM metrology system (the IERS announces specific decisions in
  Bulletin C under delegated authority); the IAU defines celestial reference frames and relationships
  among astronomical time scales such as TT/TDB, not leap seconds.
- **Meaning:** from 2027-05-20 the UTC–TAI offset is fixed at 37 s; `23:59:60` appears only in the
  historical table; UTC is no longer chased after UT1 by leap seconds, and DUT1 will grow monotonically
  until the 3600 s limit triggers the next policy decision.
- **Direct software impact:** any assumption that "a second may be added every half year" fails after
  2027-05-20; any assumption that "|DUT1| < 0.9 s" fails after the freeze; any assumption that "leap
  seconds need a dedicated algorithm" never held in this project — it has always been data.

## Policy data structure

Policy data ships with the application as **versioned read-only data** in the `time` crate; scenario
files and manifests record only the version and hash, not a copy of the whole table. Fields:

| Field | Type | Value / rule | Meaning |
|---|---|---|---|
| `leapSecondPolicy` | string | `"CGPM-2026"` | policy id; an unknown id is rejected, never falls back to an older policy |
| `leapSecondsFrozenAfter` | RFC 3339 UTC | `"2027-05-20T00:00:00Z"` | freeze start: no new leap-second record is allowed at or after this instant |
| `taiMinusUtcAtFreeze` | integer s | `37` | constant `TAI − UTC` after the freeze |
| `utcUt1MaxDeviation` | integer s | `3600` | maximum allowed UTC–UT1 deviation (CGPM-2026) |
| `leapSecondTableVersion` | string | data version, e.g. `2026.11` | any table change must increment it |
| `leapSecondTableSha256` | hex | SHA-256 of the table content | reproducibility, comparison with LSK/user tables, CI check |
| `baseOffset` | record | `1972-01-01T00:00:00Z → +10 s` | base offset of modern UTC |
| `leapSecondEntries` | ordered records | 27 records (effective UTC midnight, offset delta `±1 s`) | sole source of truth; ascending by effective time, monotonic, non-overlapping |
| `provenance` | enum | `historical` / `frozen` / `error` | each conversion result labels the offset source |

Data (illustrative; the versioned data file is authoritative):

```json
{
  "leapSecondPolicy": "CGPM-2026",
  "leapSecondsFrozenAfter": "2027-05-20T00:00:00Z",
  "taiMinusUtcAtFreeze": 37,
  "utcUt1MaxDeviation": 3600,
  "leapSecondTableVersion": "2026.11",
  "leapSecondTableSha256": "<written at release>",
  "baseOffset": { "effective": "1972-01-01T00:00:00Z", "taiMinusUtc": 10 },
  "leapSecondEntries": [
    { "effective": "1972-07-01T00:00:00Z", "delta": 1 },
    { "effective": "2017-01-01T00:00:00Z", "delta": 1 }
  ]
}
```

Rules:

1. **The table is the sole source of truth.** Code only does "look up by effective time + accumulate the
   offset"; it embeds no leap-second date constants and does not "try to insert" in June/December.
2. **Freeze is a data marker, not a code branch.** `leapSecondsFrozenAfter` and `taiMinusUtcAtFreeze`
   are table metadata; after the freeze the lookup returns a constant 37 s and labels
   `provenance = frozen`.
3. **Segments and boundaries.** Before 1972-01-01 the UTC leap-second mechanism does not apply and a UTC
   conversion returns `time_utc_epoch_undefined`, while internal TAI and calendar dates keep working;
   from 1972-01-01 to the freeze start the offset comes from the table; at and after the freeze start
   the offset is constant and labelled `frozen`.
4. **Versioning.** The table version and hash are written into the project manifest (see
   [file-format-parity.md](file-format-parity.md)), CLI/MCP version output, report provenance and the
   knowledge pack; the same scenario, same version and same table must reproduce the same result.
5. **Limited user override.** A user override file may correct offsets in the **historical segment**
   (≤ freeze start) and label them `overridden`; **post-freeze offsets cannot be overridden**, and a load
   request that tries returns `time_override_after_freeze`; otherwise the project would not be
   reproducible and the policy would stop being a policy.
6. **Policy changes go through data + an ADR.** The next CGPM decision (for example, adjusting the frozen
   offset or allowing negative leap seconds) adds a new policy id and table version and updates this
   document and the ADR when necessary; normal changes do not write a new algorithm.

## Parsing and formatting rules

Parsing and formatting go through the `time` crate's UTC↔TAI conversion; callers do not write special
branches. CCSDS time codes, ADM/TDM time tags and user input share the same rules.

### Parsing

- **Historical leap seconds parse.** `2012-06-30T23:59:60Z`, `2015-06-30T23:59:60Z` and
  `2016-12-31T23:59:60Z` are accepted and map to the TAI integer second of the corresponding effective
  midnight; the leap second is the extra second one second before the next midnight, implemented via the
  table record and the shared conversion function.
- **`23:59:60` is rejected at and after 2027-05-20.** There is no new leap second from the freeze start,
  so `2027-05-19T23:59:60Z` is also rejected: the table has no record effective at 2027-05-20 midnight,
  and proximity of the date is not a reason to accept it.
- **Only UTC time scales accept a `60` second.** TAI, GPS, TT and TDB tags allow only `00`–`59`; `60` is
  rejected.
- **Unknown and out-of-range values are rejected.** A leap second absent from the table (any other date
  with `23:59:60`), `23:59:61` or later, and `24:00:00` are all rejected; no guessing, no silent
  correction, no "round to nearest".
- **No panic.** Every parse failure returns a positioned error; input is hostile data; error types are
  assertable in tests.
- **Zones and separators.** Common ISO 8601 separators and fractional digits are accepted (`T`/space,
  `Z`/`+00:00`); fractional-second truncation/rounding follows the scenario display setting; a leap-second
  tag with a non-UTC offset (such as `23:59:60` at `+08:00`) is rejected.

### Formatting

- **UTC output produces `23:59:60` only at historical leap seconds.** After the freeze no UTC output
  produces a `60` second; TAI/GPS/TT/TDB output never produces `60`.
- **TAI→UTC is a piecewise mapping.** For a TAI integer second that falls in a historical leap second,
  the formatted result is `23:59:60` of the previous UTC day; for a post-freeze TAI instant the result is
  `UTC = TAI − 37 s`.
- **Rounding.** Fractional seconds use round-half-to-even to avoid accumulated bias; when rounding crosses
  a leap-second boundary, locate the leap-second segment first and then round, so no spurious `60` appears
  at the boundary.
- **Round-trip consistency.** A table-representable value that parses must format back unchanged
  (`23:59:60` does not become the next day's `00:00:00` or `23:59:59`); UTC→TAI→UTC and TAI→UTC→TAI are
  identities over all test samples.
- **The display layer does not hide boundaries.** UI, reports, CSV and CCSDS output do not show
  `23:59:60` for post-freeze dates and do not flatten historical leap seconds; use TAI seconds when a
  linear duration is needed.

### Error codes

| Error id | Condition | Behaviour |
|---|---|---|
| `time_unknown_leap_second` | UTC second field is `60` but that midnight is not in the historical table | reject with position |
| `time_leap_second_frozen` | second field is `60` and the instant is ≥ freeze start | reject (distinct from unknown, for diagnosis) |
| `time_invalid_second_field` | `60` appears on a non-UTC scale, or second field is ≥ 61 | reject |
| `time_utc_epoch_undefined` | UTC conversion earlier than 1972-01-01 | reject; internal TAI unaffected |
| `time_policy_unknown` | policy id not in the built-in set | reject load, no fallback |
| `time_table_hash_mismatch` | table content does not match the recorded SHA-256 | reject load |
| `time_override_after_freeze` | user override tries to change a post-freeze offset | reject |
| `time_lsk_conflict` | NAIF LSK leap-second records conflict with the built-in table | record a `warning`, built-in table wins |

## Test matrix

All cases run in CI (the time-system suite under `cargo test`) and are labelled **target**: they will be
executed item by item at V0.1.0 delivery with evidence; implementation exists, while product-level acceptance requires recorded evidence.

| # | Case | Expectation | Expected result |
|---:|---|---|---|
| T1 | Parse `2016-12-31T23:59:59Z` | `TAI − UTC = 36 s`; TAI = `2017-01-01T00:00:35` | pass |
| T2 | Parse `2016-12-31T23:59:60Z` (historical leap second) | accepted; TAI = `2017-01-01T00:00:36` | pass |
| T3 | Parse `2017-01-01T00:00:00Z` | `TAI − UTC = 37 s`; TAI = `2017-01-01T00:00:37` | pass |
| T4 | Parse `2027-05-19T23:59:59Z` | `TAI − UTC = 37 s`; TAI = `2027-05-20T00:00:36` | pass |
| T5 | Parse `2027-05-19T23:59:60Z` | reject, `time_leap_second_frozen` (no record effective 2027-05-20 in the table) | pass |
| T6 | Parse `2027-05-20T00:00:00Z` | `TAI − UTC = 37 s`; TAI = `2027-05-20T00:00:37`; `provenance = frozen` | pass |
| T7 | Parse `2027-05-21T12:00:00Z` | `TAI − UTC = 37 s`; exact 1 s TAI difference from T6, continuous across the boundary | pass |
| T8 | Parse `2030-04-15T00:00:00Z` (arbitrary post-freeze day) | `TAI = 00:00:37`; `frozen`; no `23:59:60` | pass |
| T9 | Parse `2030-06-30T23:59:60Z` and `2030-12-31T23:59:60Z` | both rejected, `time_leap_second_frozen` | pass |
| T10 | Parse `2016-12-30T23:59:60Z`, `2016-12-31T23:59:61Z`, `2016-12-31T24:00:00Z` | rejected respectively (unknown leap second / invalid second / invalid representation) | pass |
| T11 | TAI→UTC format: TAI = `2017-01-01T00:00:36` | `2016-12-31T23:59:60Z` (not collapsed to `23:59:59` or `00:00:00`) | pass |
| T12 | TAI→UTC format: TAI = `2027-05-20T00:00:36` / `00:00:37` | `2027-05-19T23:59:59Z` / `2027-05-20T00:00:00Z`; no `60` | pass |
| T13 | UTC→TAI→UTC round trip ±2 s around all 27 historical event midnights | all identities; offset monotonic non-decreasing, only +1 s jumps | pass |
| T14 | TAI→UTC→TAI round trip over all T1–T9 samples | identity (integer and fractional seconds checked separately) | pass |
| T15 | Unknown policy id, table hash mismatch, post-freeze override | each rejected with the corresponding error code | pass |
| T16 | Hostile input at clock sources/parsers (oversized, missing fields, non-ASCII, `60` on GPS/TT scales) | no panic, positioned errors; fuzz with fixed seeds | pass |
| T17 | Policy table vs NAIF LSK (historical segment) | historical records agree; LSK with post-freeze records → `time_lsk_conflict` warning, built-in table wins | pass |

### GPS/TT/TDB comparison

| UTC | TAI (= UTC + offset) | GPS (= TAI − 19 s) | TT (= TAI + 32.184 s) | TDB comparison |
|---|---|---|---|---|
| `2016-12-31T23:59:59Z` | `2017-01-01T00:00:35` | `2017-01-01T00:00:16` | `2017-01-01T00:01:07.184` | compare with LSK/public formulas, tolerance 1 ms (target) |
| `2016-12-31T23:59:60Z` | `2017-01-01T00:00:36` | `2017-01-01T00:00:17` | `2017-01-01T00:01:08.184` | same |
| `2017-01-01T00:00:00Z` | `2017-01-01T00:00:37` | `2017-01-01T00:00:18` | `2017-01-01T00:01:09.184` | same |
| `2027-05-20T00:00:00Z` | `2027-05-20T00:00:37` | `2027-05-20T00:00:18` | `2027-05-20T00:01:09.184` | same |
| `2030-04-15T00:00:00Z` | `2030-04-15T00:00:37` | `2030-04-15T00:00:18` | `2030-04-15T00:01:09.184` | same |

- After the freeze `GPS − UTC = 18 s` and `TT − UTC = 69.184 s` are constant; in the historical segment each
  positive leap second adds 1 s to both differences until the next one.
- TDB periodic-term conversion belongs to the formula library (`time.kernel.et` and TT/TDB formulas, see
  [mathlib.md](../mathlib.md)), not to the leap-second policy; TDB has no leap seconds, and the freeze
  policy does not change the TDB–TT relationship, only the UTC↔TAI layer.
- Test baselines are independent calculations and public IERS/NAIF values; STK output is never treated as
  the definition of time. STK 13.1.0 is only a black-box oracle; the recording method is in
  [target-app-parity.md](target-app-parity.md).

## Impact on CCSDS time codes and NDM time tags

- **301.0-B-4 time codes (ASCII Time Code A/B).** UTC time codes are parsed and formatted under this
  policy: the `60` second is valid at historical leap seconds and is neither produced nor accepted after
  the freeze start; TAI/GPS/TT/TDB time codes are unaffected by leap seconds. The field level was checked
  by the standards owner (2026-11-08): ASCII Time Code A/B allows a leap-second value, and the binary CCS
  field in Annex A represents a positive leap second as `60` and a negative one as `58`; the
  implementation maps these through the historical table, never treating `58` as a numeric value or a
  minus sign as a second value. The standard itself is not revised: rejecting `23:59:60` after 2027-05-20
  is this project's runtime time policy (CGPM-2026), not a change to the 301.0-B-4 field range. See
  [ccsds-parity.md](ccsds-parity.md) and [ccsds-standards.md](ccsds-standards.md); this document
  defines only time semantics and rejection rules and copies no standard text.
- **ADM/TDM time tags.** Time tags must state `TIME_SYSTEM` explicitly: UTC is handled under this policy,
  while TAI/GPS/TT/TDB follow their fixed relationships. UTC tags written after the freeze never contain
  `23:59:60`; a message read with a post-freeze `23:59:60` is rejected (no wrap-around, no interpretation
  as the next midnight); valid leap-second tags in historical messages are read and preserved normally.
- **Round trips and rejection.** Read→write preserves UTC tag values; a tag that cannot be mapped is
  rejected with the file, line number and field. NDM-family time-boundary tests are in
  [ccsds-parity.md](ccsds-parity.md) and [file-format-parity.md](file-format-parity.md).
- **No change to NDM version conclusions.** This policy does not change the V0.1.0 commitment to deliver
  the full CCSDS family; it adds time semantics and test samples.

## Impact on NAIF/SPICE LSK

- **The LSK is an input; the built-in table is authoritative.** The NAIF leapseconds kernel (LSK) records
  leap-second dates and time-scale parameters for interpreting kernel time tags. STKCraft's rule, consistent
  with [architecture.md](architecture.md), is that internal TAI and the built-in policy table are
  authoritative and the LSK is used only to interpret kernel time tags; when they disagree, the built-in
  table wins and a `warning` is recorded, never silently using the kernel value.
- **No new LSK entries after the freeze.** There are no new leap seconds after 2027-05-20, so LSK historical
  entries should match the built-in table exactly; if an LSK contains leap-second records after the freeze
  start (an old-policy product or a third-party modification), loading the kernel logs a
  `time_lsk_conflict` warning, conversions still follow the built-in table, and work continues.
- **ET/TDB are unaffected by the freeze.** SPK/BPC time tags are ET (TDB seconds), continuous with no leap
  seconds; the freeze policy affects only the UTC–TAI conversion layer, not ET values, interpolation or
  ephemeris results.
- **Kernels are read-only.** Do not modify or rewrite an LSK; user-provided kernels are pinned by SHA-256 and
  their version is recorded in the manifest (see [file-format-parity.md](file-format-parity.md)). Kernel
  reading and LSK handling are described in [architecture.md](architecture.md) and
  [ADR 0002](../adr/0002-ccsds-first-and-spice-kernels.md).

## Impact on EOP/UT1 and Earth orientation

- **The `|UTC − UT1|` limit widens to 3600 s.** The historical mechanism kept the deviation within 0.9 s;
  after the freeze DUT1 grows monotonically. EOP data (DUT1, LOD, polar motion) remains the sole source of
  UT1; the time module does not do leap-second-style compensation and needs no new algorithm.
- **Reason:** leap seconds existed precisely to keep `|DUT1| < 0.9 s`; after insertion stops, UTC effectively
  becomes "TAI with a fixed offset" and gradually drifts from Earth rotation until the 3600 s limit triggers
  the next policy adjustment.
- **Code-audit requirement (target).** Do not assume `|DUT1| < 1 s`: tests for GMST/GAST, ERA, ICRF↔ITRF and
  topocentric geometry must include synthetic EOP cases with large DUT1 (for example, +3600 s and −3600 s
  boundaries) to verify that modulo, angle reduction and interpolation do not overflow or misalign.
- **Scenarios and reports.** Time display for post-freeze dates remains accurate; the UTC–UT1 difference is
  reported truthfully in reports and the UI, not hidden and not "corrected" back under 0.9 s.
- **EOP data versioning.** EOP and the leap-second table are two independent versioned data sources, both
  shipped with the installer and both recording their versions; no online automatic updates (see
  [architecture.md](architecture.md)). UT1 formula sources are in [mathlib.md](../mathlib.md)
  (`frames.eop.interpolate` and `frames.rotation.gmst`).

## AI and knowledge-pack citations

- **The knowledge pack includes the time policy.** The `time` policy data is the sole source; `cargo xtask
  knowledge` projects it into the knowledge-pack entry `time.policy.leapSeconds` (fields: policy id, freeze
  start, frozen offset, UTC–UT1 limit, table version, table hash, document index). CI fails when the generated
  data disagrees with the source; rules are in [knowledge-and-skills.md](../knowledge-and-skills.md).
- **AI reads the knowledge pack before answering.** For questions about dates after 2027-05-20, AI must cite
  the policy id and this document when answering "UTC no longer inserts leap seconds, `TAI − UTC = 37 s`",
  and must not invent leap seconds in 2028 or later; for historical leap seconds it cites the specific table
  record and this document, not dates without sources.
- **Citation format.** Document citations give a relative path and section (for example, this document's
  [policy data structure](#policy-data-structure)); policy citations give `leapSecondPolicy`,
  `leapSecondTableVersion` and the table hash; library documents (such as an IERS Bulletin C PDF) are cited
  by document id + version + hash, with the note "the project policy is this table".
- **Conflict handling.** When an LSK in the user library or a kernel conflicts with the policy, AI cites both
  and explains that the built-in table is authoritative; it does not "correct" the user's data and does not
  automatically modify scenarios or files.
- **The same pack works without AI.** The UI knowledge panel, CLI search and MCP read-only resources read the
  same knowledge pack; turning AI off does not affect time computation or policy explanation.
- **AI does not execute automatically.** AI only explains and suggests; time settings still go through
  commands such as `time.set` with user confirmation; rules are in [ai.md](../ai.md).

## Why no custom algorithm

This project explicitly **does not implement** a leap-second algorithm (no "check every half year whether to
insert", no leap-second calendar, no embedded leap-second date constants), for these reasons:

1. **Data is more reliable than an algorithm.** Leap seconds are decided by the CGPM/BIPM and the IERS and are
   external facts; hard-coding dates freezes external decisions into the release cycle, so every revision
   needs a release, review and regression. A table + version + hash can be independently verified and updated.
2. **The rules have changed; an algorithm would be obsolete.** No leap seconds are inserted after 2027-05-20;
   any "auto-insert" logic would produce wrong data after the freeze. Writing the freeze as a data marker lets
   both segments share one lookup path with no "policy branch".
3. **House rules require calendar conversion through `chrono`.** Hand-written calendar/leap-second conversion
   is forbidden; a leap-second offset is only an integer-segment mapping between TAI seconds and UTC labels,
   not a homemade calendar. [ADR 0002](../adr/0002-ccsds-first-and-spice-kernels.md) also rejects adding
   hifitime (MPL-2.0, not on the allowlist).
4. **Testable.** A table lookup can be exhaustively tested with 27 historical events, freeze boundaries and
   synthetic large DUT1; an "algorithm" would need future unknown decisions to validate and cannot be tested.
5. **Negative leap seconds and future changes are free.** If a negative leap second appears or the frozen
   offset is adjusted, only a `−1` record or a new policy id is needed; code paths do not change.
6. **Internal storage is unaffected.** Internal TAI seconds have no leap-second problem; the policy affects
   only the thin UTC-label parse/format layer, which is exactly where a table fits.

Implementation outline: offset lookup = binary search by effective time and accumulate; UTC↔TAI conversion =
integer-second segment mapping + `chrono` calendar conversion; TDB/TT/GPS = fixed offsets and periodic terms
from the formula library; every entry point returns `Result`, never panics, and errors are positioned. See the
`time` crate design in [architecture.md](architecture.md).

## Relationship to other documents, versions and acceptance

| Document/gate | Relationship |
|---|---|
| [architecture.md](architecture.md) | internal TAI, `time` crate, table versioning, EOP/leap-second data shipped with the app; this document details its time policy. Architecture's wording "mark `assumed` after the end of the table" should read `frozen`; the document owner aligns it |
| [ccsds-parity.md](ccsds-parity.md) / [ccsds-standards.md](ccsds-standards.md) | 301.0-B-4 time-code semantics and test samples follow this document; the field level was checked (ASCII A/B allows leap-second values; binary CCS positive `60`, negative `58`; standard unrevised), and rejecting `23:59:60` after the freeze is a runtime policy |
| [file-format-parity.md](file-format-parity.md) | project manifest and `manifest.json` record `leapSecondPolicy` and `leapSecondTableVersion`; the source is recorded on read |
| [mathlib.md](../mathlib.md) | sources and tests for `time.leap.taiMinusUtc`, `time.scale.gps`, `time.scale.tt`, `time.kernel.et`; this document cites the policy table and does not duplicate formulas |
| [knowledge-and-skills.md](../knowledge-and-skills.md) / [ai.md](../ai.md) | knowledge-pack entry `time.policy.leapSeconds` and AI citation rules |
| [roadmap.md](docs-roadmap.md) / [gaps.md](gaps.md) | M1 63–87 agent-hours includes this policy; gaps F1/F24/FF21/N16/ML4 relate to this file |
| [ADR 0006](../adr/0006-leap-second-policy.md) | decision, consequences and alternatives |
| V0.1.0 acceptance gate 8 | policy takes effect automatically: tests before/after 2027-05-20 pass, no `23:59:60` after the freeze, historical leap seconds still parse |

## Quantitative targets

| Metric | Target | Label |
|---|---|---|
| Correct parsing/round-trip of all 27 historical leap seconds | 100% | target |
| Post-freeze acceptance of `23:59:60` | 0 occurrences | target |
| Rejection rate of leap seconds absent from the table | 100% (no guessing, no silent correction) | target |
| UTC↔TAI round-trip consistency (27 events + freeze boundary + sampled dates) | 100% | target |
| Policy table load time | < 1 ms | estimated |
| Single UTC↔TAI conversion | < 100 ns | estimated |
| Post-freeze large-DUT1 (±3600 s) test coverage | all Earth-orientation conversion entry points | target |

## Boundaries and open verification

The following items are **not yet verified or must be confirmed before delivery** and are not written as
settled:

1. **2027-05-20 is not a traditional leap-second insertion date.** Historical leap seconds were inserted only
   at the end of 30 June or 31 December; 2027-05-20 is the CGPM freeze effective date, not a regular "last
   insertion" day. This document defines that instant as the freeze start (no new records at or after it);
   whether a final regular insertion remains before it must be checked against the CGPM resolution and
   BIPM/IERS announcements.
2. **Resolution text and number.** The official number, wording and effective clauses of the 28th CGPM
   resolution are those of the public BIPM documents; this document records only verified behavioural
   definitions and must check the original before formal citation.
3. **Whether a final leap second exists.** Whether there is one last insertion in late 2026 or mid-2027 must be
   confirmed by IERS Bulletin C and BIPM announcements; the table is updated as data and this item does not
   change code.
4. **How the UTC–UT1 limit is enforced.** 3600 s is a limit, not a target; how exactly DUT1 will grow and how
   EOP predictions connect to IERS announcements remain to be verified.
5. **CCSDS 301.0-B-4 field level vs runtime policy (checked, 2026-11-08).** ASCII Time Code A/B allows a
   leap-second value; the binary CCS field in Annex A represents a positive leap second as `60` and a
   negative one as `58`; the standard is unrevised. Rejecting `23:59:60` after the freeze is STKCraft's
   runtime time policy (CGPM-2026) and should not be misread as a change to the 301.0-B-4 field range; test
   samples follow this document's time semantics.
6. **Later NAIF LSK behaviour.** Whether NAIF stops adding leap-second records or adds a note after the freeze
   remains to be verified; the implementation relies only on the built-in table and warns on conflict.
7. **Cross-tool behaviour not measured.** Leap-second-boundary behaviour of STK 13.1.0, SPICE and other tools
   as black-box oracles has not been executed; this document does not claim compatibility. Oracle results are
   recorded in [target-app-parity.md](target-app-parity.md) and release evidence.
8. **TDB conversion accuracy.** Microsecond-level differences against LSK versions are not measured; the 1 ms
   test tolerance is a target and will be adjusted at delivery based on measurements and formula assumptions.
9. **User override policy.** That post-freeze offsets cannot be overridden is this document's design decision;
   architecture's wording "allow a user-level override file" should converge to this, with ADR 0006 and the
   architecture aligned as the final authority.
10. **Historical table verification.** The 27 records follow the public IERS Bulletin C and will be checked one
    by one before delivery; any correction only increments the data version and records the change.

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-09 | major | Align active contracts with standards research; separate planned scope, code snapshots, shared backends and scientific acceptance; see design-realignment |
| 2026-11-09 | minor | Remove obsolete zero-implementation claims; current acceptance follows the project plan |
| 2026-11-08 | major | Initial version: time-scale relationships, 27 leap seconds since 1972, the CGPM-2026 decision (2027-05-20 freeze, UTC–UT1 ≤ 3600 s, CGPM as the body), versioned policy data and freeze semantics, parse/format rules and error codes, 17-item test matrix and GPS/TT/TDB comparison, impact on CCSDS time codes/ADM/TDM/LSK/EOP, AI and knowledge-pack citations, reasons for not writing a custom algorithm, quantitative targets and open boundaries |
| 2026-11-08 | minor | Added the CCSDS 301.0-B-4 field-level check: ASCII A/B allows leap-second values, binary CCS positive `60` / negative `58`; rejecting `23:59:60` after the freeze is a runtime policy, not a change to the standard's field range |
