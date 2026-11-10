# Design and roadmap review: foundation consistency

> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** major · **Scope:** architecture, roadmap, persistence, AI boundaries and verification

This review traces contracts to definitions, Cargo dependencies, save paths, automation entry points and roadmap states, using failing counterexamples before fixes. It does not certify every numerical algorithm, platform or STK parity claim. The approved [project plan](project-plan.md) remains foundation-first.


The standards/source/backend realignment and parallel-code handoff are tracked in [design-realignment.md](design-realignment.md). This earlier foundation review retains its original findings and verification scope; its fixes do not establish full CCSDS or dual-client acceptance.

## Findings, causes and fixes

| ID / severity | Defect and evidence | Resolution |
|---|---|---|
| D01 / high | Layer checking silently skipped nonexistent math/Cargo.toml paths and omitted packages and workspace/target/dev/build edges | **Fixed:** register 21 real workspace manifests; inspect all declared metadata edges; reject unknown/missing members, renamed GUI packages and GPU outside render |
| D02 / high | L3 engine constructed L4 HttpProvider; concrete HTTP tests also resided below the implementation | **Fixed:** L3 ai-api contracts, L4 AI implementation, GUI/CLI factory injection, no default engine network service; move HTTP integration tests to L4; retain disabled default, consent, key privacy and offline errors |
| D03 / high | L0 could supposedly depend only on math despite required time/frame/ephemeris collaboration; L2 knowledge depended on L3 engine | **Design corrected:** acyclic math/time→frames→ephem→astro foundation chain; knowledge consumes descriptions supplied above it, without engine dependency; same-layer service contracts may be acyclic |
| D04 / critical | Save deleted the previous project after an initial replacement failure and retried; a second failure could lose the only valid copy | **Fixed:** use platform replacement once; report failure without deleting the old target; injected failure reproduced loss before the fix and now preserves bytes; retain normal overwrite regression |
| D05 / medium | ZIP/manifest/project was described as an existing native format while the current writer emits bounded JSON with an evolved schema | **Design corrected:** identify current JSON versus future ZIP contract; preserve legacy JSON reads; require separate format detection and migration acceptance for ZIP; no format change in this iteration |
| D06 / medium | M0–M17 said complete in titles while their status column said not started; implementation, review, performance and platform acceptance were conflated | **Documentation corrected:** remove mixed completion labels, distinguish implementation records and pending acceptance; historical estimates are not current remaining effort |
| D07 / high | CI omitted WASM and generated knowledge/skills drift, while their tool entry points were unavailable | **Existing gates wired:** real WASM compilation and generated pack/skills checking in xtask ci; regenerate drifting outputs through the generator; STK numerical parity remains explicitly unavailable |
| D08 / medium | Generic implemented/target statements blurred low-precision navigation ephemerides, catalog membership and schematic galaxy display with mission-quality states | **Limits and acceptance clarified:** separate catalog, physical capability and precise state; distinguish approximation, image, kernel override and unavailable states; business migration remains explicit |

## Corrected dependency contract

```mermaid
flowchart BT
    F[frames] --> T[math / time]
    E[ephem] --> F
    A[astro] --> E
    S[scenario / access] --> A
    R[render / report] --> S
    K[knowledge: description data]
    API[ai-api: L3 contracts] --> ST[standards: L3]
    EN[engine: L3] --> API
    EN --> K
    AI[ai: L4 implementations] --> API
    APP[GUI / CLI composition] --> EN
    APP --> AI
```

This summarizes key directions, not every allowed edge. Metadata validation enforces the complete workspace contract and Cargo rejects cycles. Factory registration itself performs no network request; an unconfigured engine selecting HTTP reports unavailable. Browser builds still lack native HTTP-provider capability.

## Data and accuracy review

- TAI, UTC, rotating frames and EOP remain distinct inputs; time policy does not replace Earth orientation data.
- The [28th CGPM Resolution 5](https://www.bipm.org/en/cgpm-2026/resolution-5) confirms continuous UTC from 2027-05-20 and a 3600 s bound. [IERS Bulletin C 72](https://datacenter.iers.org/data/html/bulletinc-072.html) confirms no leap second at the end of 2026 and the current 37 s offset. No date reversal to 2035 based on older material and no numerical time-model changes were made here.
- ephem explicitly describes its existing analytic implementation as low precision. VSOP87/ELP2000/full-IAU precision in the design table remains a target. Approximate catalog orbits do not establish mission accuracy.
- Preserve schema, time-policy ID and host provenance. Layer corrections do not alter saved orbits, units or mission central bodies.

## Verification and remaining scope

Counterexamples cover invalid registered paths, reversed normal/dev/build/target dependencies, renamed GUI packages, unknown/missing members, absent HTTP injection, failed save commits and staging-file ownership conflicts. Synthetic local HTTP servers verify consent, responses, offline behavior and secret-free errors/results; no real model requests are used.

Full `cargo xtask ci`: 550 passed, 7 ignored, with real WASM, generated knowledge/skills drift, 21-package layering, counterpart and changelog checks passing. Native GUI/CLI builds passed and report 0.1.7. Local Markdown file-target scanning found no missing files; this does not prove all heading anchors or full semantic equivalence.

Remaining business migrations are explicit:

1. G05: In 0.1.9–0.1.18 analysis, the 2D map and 3D entry points consume explicit state providers; the old software 3D builder was removed. Cross-interface consistency, SPK trajectory sampling, complete provenance/accuracy and host chains remain to be validated. Synthetic tests do not establish measured mission accuracy.
2. G06: celestial identity, navigation nodes and catalog capabilities still require unification. As requested, do not retain paths solely to accommodate faulty old code; renaming types alone is insufficient.
3. 0.1.18 removed the old software 3D APIs while retaining the explicitly resolved 2D map. ZIP containers, signing, platform/device acceptance and STK oracle measurements have separate gates and are not claimed delivered.

Proceed through P1/P2 state consistency and migrations before expanding spacecraft planning. Each iteration retains PATCH, bilingual changelog, actual verification and one coherent commit.

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-09 | major | Trace design/roadmap contracts; correct graph checks, AI inversion, save-loss path and missing gate entry points; document format boundaries and remaining migration |
