# CCSDS corpus analysis and STKCraft adoption guide

> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** major · **Status:** complete local-corpus bibliographic, scope and applicability audit; selected navigation clauses reviewed separately. Not whole-corpus conformance certification. English draft pending human review.

## 1. Understanding the collection

CCSDS standards address space mission data systems at several layers: physical links, packet transfer, networking, ground-station services, mission operations, navigation exchange, data description and long-term preservation. They are not one large orbit format or a NASA-only dataset. NAIF/SPICE supplies a complementary foundation: original scientific kernels and time, frame, geometry and ephemeris semantics. STKCraft combines them by retaining NAIF originals, exchanging scientific products through applicable CCSDS specifications and implementing computation from public scientific references.

The owner constraint remains: **scientific data exchange uses applicable Blue Books and official schemas directly, without a parallel custom Protobuf/DYN scientific standard.** Architecture, onboard services, preservation and administration also require applicable Magenta, Yellow and Green publications. Their color does not make them irrelevant, nor does it turn them into Blue Book scientific field specifications. See [scientific data exchange](scientific-data-exchange.md).

The [family catalog](ccsds-document-catalog.md), [per-file CSV](../ccsds-corpus-files.csv) and [audit JSON](../ccsds-corpus-audit.json) account for the entire local collection. They describe what exists, its purpose, location and applicability. The [adoption matrix](ccsds-parity.md) defines approved implementation scope; code and actual tests establish supported behavior. These are separate evidence sources.

## 2. Inventory facts and limits

| Metric | Measured local result, 2026-11-09 | Interpretation |
|---|---:|---|
| PDFs | 496 | All parsed read-only; none added, renamed, moved or deleted |
| Bytes / size | 550,388,221 / 524.9 MiB | Not 496 independent current standards |
| PDF pages | 42,245 | Includes covers, historical notices and corrections |
| Pages with extractable text | 42,139 | Nonempty text does not prove correct order, equations or characters |
| SHA-256 matches to existing manifest | 496 / 496 | Establishes consistency with the pinned local snapshot, not source authenticity |
| Actual document numbers | 245 | For example, 502.0; corrected from cover identities |
| Number-color series | 255 | Different colors under one number must not have their requirements merged automatically |
| Three-digit series | 132 | For example, 500 and 502; not 132 working groups |
| PDFs with explicit historical notices | 254 | The other 242 are not thereby certified current |
| Standalone correction PDFs | 46 | Classified from front matter and short length; exact amendments need individual review |
| Internal drafts without publication authorization | 3 | Excluded from default adoption baselines |
| Translations / mostly scanned files | 3 / 2 | Categories may overlap; not new independent standards |
| Files with identical SHA-256 | 0 | Multiple editions are not disposable duplicates; no cleanup was performed |

### 2.1 Method

Every PDF was hashed and every page processed for text extraction. Covers/front matter, purpose/scope pages and historical, draft and translation indicators were checked. Family purposes and scopes were reviewed to write 245 original summaries; editions, colors and file identities remain separate. Section 5 identifies additional navigation clause review. No standard body text, tables, figures or examples enter committed artifacts.

Full-text extraction supports inventory and retrieval. **It is not a claim of manual clause-by-clause review of all 42,245 pages or certification of every requirement, equation and implementation.** The whole corpus has bibliographic, scope and applicability review; only specifically identified material has deeper clause review. A textual citation hit is not automatically a normative dependency.

The covers of `101x0b1s.pdf` (41 pages, one text-bearing page) and `102x0b1s-1.pdf` (59 pages, two text-bearing pages) were rendered and visually checked. Their bodies were not fully OCRed. They concern historical telemetry channel coding and packet telemetry; searchable editions in the same families support orientation without claiming full reading of the scanned bodies. Figures, equations and multicolumn extraction in other files also require page inspection when adopting individual clauses.

Official color catalogs were consulted. The all-publications page returned HTTP 429 and was not retried. **An exhaustive comparison against current official editions/withdrawals was not completed**, and the local collection is not asserted to contain every CCSDS publication. Administrative letter-numbered publications, for example, lie outside these 245 numeric identifiers. Metadata retains `officialCurrentStatus = not exhaustively checked`; a reading entry is not called the latest official edition.

### 2.2 Identity corrections

| Original filename | Verified identity | Action |
|---|---|---|
| `141x10.pdf` | 141.10-O-1, 1550 nm high-rate optical communications | Identified from cover and added to catalog |
| `356xb1.pdf` | 356.0-B-1, Network Layer Security Adaptation Profile | Identified from cover and added to catalog |
| `230x0g1s.pdf` | **230.1-G-1** | Grouped with other 230.1 editions; no fictitious 230.0 family |
| `431x0b1e1c1.pdf` and its `_tc2209` file | **431.1-B-1** and its correction | Corrected former 431.0 mapping using cover/correction identifiers |
| `912X1R1.99h.pdf` | 912.1-R-1.99 internal draft | Case and decimal issue do not prevent grouping; excluded as a default baseline |

The old 244-number index was incorrect: two missing numbers were added, the incorrectly separate 230.0 was merged, and 431.0 was renamed to 431.1, giving **245** actual numbers. File count and hashes did not change. The 401.0 RF book is composite; filename issue hints must not mechanically become the formal identifier of every recommendation. Pin the relevant recommendation and revision too.

## 3. Publication colors

| Type | Local PDFs / number-color series | Use |
|---|---:|---|
| B, Blue | 266 / 104 | Recommended Standards; verify applicable scope, selected revision, requirements and conditions |
| M, Magenta | 60 / 42 | Recommended Practices, including reference models, service interfaces, procedures and engineering methods; can contain provisions to follow |
| G, Green | 127 / 77 | Informational reports explaining concepts, rationale, use and performance; do not replace normative requirements |
| O, Orange | 24 / 17 | Experimental Specifications; do not silently treat experiments as Blue Book standards |
| Y, Yellow | 16 / 12 | Records, tests and administrative/procedural material; some procedures have normative force, so they are not uniformly nonbinding |
| R, Red | 3 / 3 | These three local files are unauthorized internal drafts; this does not characterize all Red Books |
| Silver / Historical | Not an additional filename-color category | A status; historical PDFs can retain B/G/M/O/Y identifiers and must not be counted twice |

In `502.0-B-3`, 502.0 is the number, B the type and 3 the issue. Filename suffixes such as `e`, `c` and `tc` are hints requiring cover, change-record and correction inspection. A full PDF may already incorporate an amendment also present as a standalone file. Do not apply it twice or treat the correction alone as the complete publication. A higher issue, later filesystem timestamp or absence of a historical watermark does not independently establish current official status.

The internal drafts are `911x1r1x7.pdf`, `911x2r1x7.pdf` and `912X1R1.99h.pdf`. Translations are `551x1o2e1R.pdf` (Russian), `650x0b1sF.pdf` and `650x0m2F.pdf` (French). The capital R in the first translation's filename does not make it a Red Book: it belongs to an Orange series. Pin a formally adopted original-language baseline, precise amendments and hash for each interface.

Official references: [Blue](https://ccsds.org/publications/bluebooks/), [Magenta](https://ccsds.org/publications/magentabooks/), [Green](https://ccsds.org/publications/greenbooks/), [Orange](https://ccsds.org/publications/orangebooks/), [Yellow](https://ccsds.org/publications/yellow-books/) and [historical publications](https://ccsds.org/publications/silverbooks/). These explain publication roles; they do not establish that this audit verified every current revision.

## 4. A functional map of the entire corpus

The six official technical areas are SEA (Systems Engineering), MOIMS (Mission Operations and Information Management Services), SOIS (Spacecraft Onboard Interface Services), SLS (Space Link Services), SIS (Space Internetworking Services) and CSS (Cross Support Services). Number hundreds are not strict area boundaries: the 900 range includes terrestrial file delivery, for example. The following 19 groups are a project reading map. The [catalog](ccsds-document-catalog.md) explains every number. A document may support multiple groups; one primary group prevents double counting.

| Functional group / number count | Examples | STKCraft use and boundary |
|---|---|---|
| Architecture and methods / 6 | 130.0, 311.0, 312.0, 371.0, 910.2 | Application, information, communications and service viewpoints; not product source code or complete propagators |
| Time and identity / 7 | 301.0, 313.x, 315.1, 320.0 | Time codes, registry values, naming and SCID; map SCID, NAIF IDs, international identifiers and internal identities explicitly |
| Navigation / 15 | 500.x, 502–509, 506.x | Orbit, attitude, observations, conjunctions, re-entry, pointing and specialist Delta-DOR exchange |
| Mission services and planning / 14 | 520.x–524.x, 529.0, 540.0 | Backend service abstractions, monitoring and planning; language APIs and bindings do not specify numerical algorithms |
| Security / 19 | 350.x, 351, 352, 354–357 | Threat and security design; SDLS does not automatically secure Web login, authorization or tenant isolation |
| RF, ranging and optics / 15 | 401, 412–415, 431.1, 140–142 | Communications budgets, ranging and optical-link simulation; algorithms and parameters still need validation |
| Synchronization and coding / 17 | 130.1/11/12, 131.x, 230.1/2, 231.x, 551.1 | Coding-rate, error, synchronization and protocol-chain simulation; not a default Web compression mechanism |
| Links and packets / 28 | 132, 133, 211, 232, 732, historical AOS | TM/TC, Space Packet, proximity links, AOS and USLP; not `.stkcraft` project packaging |
| Compression / 9 | 120–124 | Payload images, multispectral/hyperspectral and housekeeping compression selected per application |
| Description and packaging / 21 | 620–647, 660, 661 | SFDU/EAST/DEDSL legacy interoperability, XTCE databases and XFDU packaging; no universal dictionary replaces navigation messages |
| Preservation / 7 | 650–653 | Version, provenance, interpretability and preservation governance; OAIS-inspired design is not repository certification |
| File delivery / 8 | 720.x, 727.0, 927.1 | CFDP space delivery and TGFT inter-agency delivery; ordinary browser BSP requests do not require CFDP |
| Internetworking / 17 | 702, 714, 730–735, 740 | DTN, Bundle, SABR, AMS and simulation; local 734.2 is based on RFC 5050, not a BPv7 claim |
| Onboard interfaces / 17 | 850–876 | Device access, subnetwork services, EDS/DoT; not a complete power, thermal, mass or geometry digital twin |
| Wireless and RFID / 5 | 880–883 | Onboard/proximity networks, monitoring and inventory for specialist scenarios |
| Ground support and scheduling / 10 | 901.x, 902.x, 910.11/14 | Station resources, aperture schedules, planning and abstract events; not a visibility solver |
| SLE and APIs / 18 | 910, 911–916 | Telemetry returns and forward command ground delivery; C++ API mappings do not introduce a C++ runtime into STKCraft |
| CSTS / 7 | 920–922 | Monitoring, tracking and forward-frame transfer; distinct from TDM content and generic numerical RPC |
| Voice and imagery / 5 | 704, 706, 766 | Crewed missions and media interoperability; not 3D scenes, materials or GPU buffers |

## 5. Navigation models in depth

Start with 500.2-G-3 §1.1 and its message overview, use 500.0-G-4 for terminology, then read individual Blue Books. **500.1-G-2 concerns Delta-DOR characteristics and performance, not generic propagator accuracy or system capacity.** Historical 502.1-Y-1 tests ODM issue 2 and cannot validate later OCM features or this implementation.

### 5.1 Orbit, attitude and observations

| Model | Clause / reading location | Content and separate computation checks |
|---|---|---|
| OPM | 502.0-B-3 §3.1; PDF 21 | Epoch state and applicable supplementary information; check required mass, force models, maneuvers and other inputs before propagation |
| OMM | Same book §4.1; PDF 30 | Mean elements and declared theory; select compatible theory/parameters rather than treating every OMM as TLE/SGP4 |
| OEM | Same book §5.1; PDF 39 | Segmented sampled ephemerides; honor coverage, usable intervals, interpolation method and degree; no silent extrapolation |
| OCM | Same book §§6.1–6.2; PDF 47–50 | Comprehensive orbit information with optional logical blocks; preserve associations; valid metadata alone need not define a computable trajectory |
| APM | 504.0-B-2 §3.1; PDF 18 | Initial attitude and associated parameters; preserve frame direction, representations, rates and required dynamics inputs |
| AEM | Same book §4.1; PDF 26 | Segmented attitude histories; §4.2.4.8 (PDF 33) limits interpolation across blocks |
| ACM | Same book §5; PDF 34 onward | Comprehensive attitude information; evaluate selected blocks with their context, rather than retaining only quaternions |
| TDM | 503.0-B-2 §1.1; PDF 11 onward | Observations, participants, paths, time and conventions; valid observations are neither OD results nor universally calibrated sensor readings |
| CDM | 508.0-B-1 §1.1; PDF 10 onward | Conjunction objects and risk context; reading CDM does not implement an independent collision probability algorithm |
| RDM | 508.1-B-1 §1.1; PDF 10 onward | Re-entry event information, not a full atmospheric re-entry dynamics model |
| PRM | 509.0-B-1 §1.1; PDF 12 onward | Pointing requests and constraints, separate from attitude results, sensor geometry and execution |

The OPM–ACM clauses listed above have targeted deeper review. For TDM/CDM/RDM/PRM, this corpus audit checked scope and use, **not every field requirement**. Formats, mandatory fields and constraints depend on the pinned revision; a family XML specification does not imply identical KVN/XML support for every member.

### 5.2 What OCM contributes to complete models

| OCM block | Clause / PDF page | Semantics to preserve |
|---|---|---|
| Trajectory | §6.2.5 / 59 onward | State representation, time, frame, center, interval and interpolation/propagation context |
| Physical | §6.2.6 / 67 onward | Applicable mass, shape/area and uncertainty information; not arbitrary CAD or thermal models |
| Covariance | §6.2.7 / 74 onward | Associated state, epoch, frame, component order, representation and units |
| Maneuver | §6.2.8 / 81 onward | Relevant reference, timing, parameters and constraints within allowed representations |
| Perturbation | §6.2.9 / 94 onward | Recorded force-model and environment conventions; not every numerical gravity, atmosphere or solar activity dataset |
| Orbit determination | §6.2.10 / 99 onward | OD metadata and quality context; not a complete generic OD configuration or algorithm certification |

Evaluate message validity, input sufficiency and evaluator support separately. Preserve allowed missing, unknown and default semantics; unsupported representations report errors rather than producing default orbits. Equal matrix dimensions do not make covariances equivalent, and state/frame conversions must handle corresponding covariance transformations.

### 5.3 Time, schemas and evidence

301.0-B-4 specifies time codes, not every product time policy or numerical accuracy. Distinguish encoding, time scale, epoch, leap-second data and conversion: two values expressed in seconds need not identify the same instant. Repository time policy is documented separately in [leap-seconds.md](leap-seconds.md); it does not establish a revision of the CCSDS standard.

505.0-B-3 §3.1 (PDF 16) and [SANA NDM/XML](https://sanaregistry.org/r/ndmxml/) guide selection of compatible official qualified/unqualified schemas. Pin entry XSDs, all imports/includes, message versions, registry snapshots and hashes. Offline parsing must not follow changing remote schemas. XSD validity addresses only part of validation; time coverage, frames, units, associations, theory and numerical constraints still need checks.

502.0-B-3 Annex A (PDF 130 onward) supplies an implementation conformance statement proforma. 505.0-B-3 Annex A (PDF 40) does not supply a separate ICS, and its Annex D is not a conformance matrix. Record applicable clauses, options, implementation paths, positive/negative synthetic messages and interoperability evidence for each standard. Internal C0–C4 depth levels and passing CI are not replacements for conformance assessment.

### 5.4 Models without a confirmed complete CCSDS mapping

| STKCraft data/model | Reusable CCSDS content | Remaining gap or external basis |
|---|---|---|
| Celestial identity, shape and natural ephemerides | Navigation center/frame/identifier context | NAIF identities, kernels, physical parameters and coverage; NAIF ID is not SCID |
| Gravity, atmosphere, EOP and solar activity | Applicable model conventions recorded in OCM and related messages | Coefficients, versions, validity and evaluation from relevant public scientific data/specifications; no universal Blue Book model confirmed here |
| Propulsion and maneuvers | Applicable OCM/ADM blocks and planning information | Full engine, consumption, control-law and optimizer exchange requires specialist mapping |
| Sensors, antennas and instruments | Attitude/pointing, device EDS and communications-resource information | FOV, mounting geometry, calibration, materials and response are not automatically covered by PRM or EDS |
| Ground stations and access | TDM participants, 902.x planning, FRM | Complete site data, terrain masking, access constraints and numerical solving require additional definitions; visibility does not reserve a slot |
| Power, thermal, structure and CAD | Some EDS interfaces and OCM physical information | No single complete Blue Book engineering model was confirmed in this audit |
| Scenes, cameras, layers, materials and GPU buffers | Standard scientific payloads; possible XFDU packaging | No CCSDS project standard covering all editor state was identified; `.stkcraft` remains a software project format |

A mapping gap means no applicable complete definition was confirmed here, not that no related specification exists anywhere. Research applicable standards and public models before defining support; do not name invented extensions CCSDS.

## 6. Which standards correspond to backend services

| Layer | Candidates and responsibility | What this does not establish |
|---|---|---|
| Scientific content | 502/503/504/505/508/509 messages | Generic numerical propagation, optimization or geometry RPC definitions |
| Mission operations abstraction | 520.x, 521.0 MAL, 521.1 COM, 522.x | Renaming a custom HTTP JSON request does not implement MAL |
| Concrete MAL bindings | 524.1 Space Packet/Binary, 524.2 TCP/IP/Split Binary, 524.3 HTTP/XML, 524.4 ZMTP | Using TCP/HTTP does not prove MAL compliance; a standardized binary encoding is not permission to invent an orbit wire format |
| Ground operations | SLE, CSTS, 901.x/902.x | Frame, monitoring and tracking delivery is not the entire generic compute backend |
| Delivery and preservation | CFDP, TGFT, XFDU, OAIS/PAIS | File transfer, packaging and archival reference models are distinct and do not replace scientific payload semantics |

MAL 521.0-B-3 §1.2 (PDF 12) defines a generic abstraction rather than a specific implementation technology. Its patterns are SEND, SUBMIT, REQUEST, INVOKE, PROGRESS and PUBSUB. Use them to review task/result interaction needs; formal adoption still requires pinned service definitions, objects, errors, lifecycles, bindings and tests. Java/C++ APIs in 523.x and 914–916 do not require linking their language implementations. Rust can implement public protocol semantics, without claiming an unimplemented language API.

371.0-G-1 §4.2.3.4 (PDF 66, printed 4-12) discusses navigation exchange versus service-interface boundaries in its 2020 scope. Section 4.2.6.1 (PDF 74) does not assume every mission uses one identical function set; §4.2.6.3 (PDF 76) describes orbit-propagation inputs and outputs. These guide layering but **do not turn a functional architecture diagram into a fully specified universal propagation protocol**. Local 529.0 is a Green Book on planning/scheduling concepts, not an invented same-number Blue Book service.

The [shared backend design](runtime-and-data-services.md) remains authoritative: desktop and Web share scientific contracts; heavy computation runs in a local or explicitly selected remote Rust backend; the frontend handles interaction and display. Authentication, cancellation, quotas, cache keys, hashes and GPU vertices are software contracts; scientific payloads use applicable standards.

## 7. Combining the standards

These are functional dependency chains, not an unverified complete normative-reference graph. Extract precise requirements, editions and options from each adopted document.

| Workflow | Suitable composition |
|---|---|
| NAIF to exchangeable ephemerides | Original hashes/coverage/dependencies → time/frame preparation → evaluation or sampling with declared error → applicable OEM/OCM representation → validation using allowed encodings |
| Attitude playback and pointing | Available CK/frame/clock inputs → attitude evaluation → AEM/ACM; keep PRM requests distinct from results |
| Tracking and OD | Station/path/time/calibration context → TDM validation; add TD-CSTS if integrating live ground services → independent OD → applicable ODM result |
| Ground-network allocation | Access/communications analysis → 902.2 planning and 902.1 schedule exchange → execution; 902.x does not solve visibility/resource conflicts |
| Telemetry chain analysis | 133.x packet/encapsulation → selected TM/TC/AOS/USLP or Proximity-1 → applicable synchronization/coding → RF/optics; apply security at selected layers |
| Device telemetry interpretation | 876.x EDS/DoT device interfaces and 660.x XTCE databases → actual protocol/message data; metadata is not a measurement |
| DTN simulation | Contact plan/link capability → relevant 734.x BP/SABR behavior → delivery/congestion/delay measurement; geometric contacts are not the whole traffic model |
| Preservation or inter-agency transfer | Pinned originals/context → evaluate XFDU/PAIS packaging → suitable TGFT/CFDP delivery → OAIS preservation responsibilities and interpretability |

## 8. Initialization, on-demand loading and data services

**The hundreds of PDFs are development/reference material, not files every application startup must load.** Read-only library indexing and retrieval follow the standards-library design. Text may be sent to AI only after explicit enablement and scope approval. Runtime scientific behavior implements defined semantics; it must not depend on asking an AI to interpret a PDF on demand.

| Stage | Desktop/frontend needs | Backend/resource service responsibility |
|---|---|---|
| Initialization | Capability/version catalog, command/types and time/frame policy; UI may start while reporting science not ready | Validate required small resources and establish pinned context; do not open every BSP |
| First use of a standard | Message version/capability information; cache selected small schemas and registry snapshots externally | Use the same pinned definitions for semantic validation; define offline behavior without silently fetching changing schemas |
| Scientific task preparation | Request objects, interval, accuracy and standard products; display readiness/gaps | Resolve dependencies/coverage and prepare required resources before computation; no silent lower-accuracy substitution |
| Timeline playback | Bounded standard products or memory views converted into display/GPU data | Generate semantically valid windows with error, coverage and provenance; a truncated XML document is not a message |
| Large BSP on demand | Offline desktop tasks can obtain pinned originals; ordinary Web display normally needs computed products | Original-file/verified-byte-block distribution and evaluation are separate services; byte Range is not an SPK time segment |
| Preservation and reproduction | Save project, standard products and references | Retain input hashes, versions/parameters, product identity and reproduction conditions without replacing them with latest data |

Small external resources plus large BSP services are feasible, but dependencies, semantics, coverage and use determine loading, not size alone. LSK/FK/PCK/SCLK/IK are not unconditionally all resident: pin the baseline time/frame requirements and the specific task dependencies. BPC/CK/DSK can also be large. NAIF does not replace all EOP, gravity, atmosphere or space-weather sources; declare other inputs per task.

## 9. Reading and implementation order

This is a standards-research and acceptance sequence. **It does not replace the foundation-first project plan or add every catalog entry to delivery commitments.**

| Order | Material | Reviewable result |
|---|---|---|
| 1 | This guide, 500.2, 500.0, 301.0, 502/503/504/505 and applicable 508/509 | Pinned baselines, complete scientific-model inventory and time/frame/unit/registry rules compared against actual read/write scope |
| 2 | Individual 502/504 messages, 505 schemas and relevant ICS | Field → Rust type → validation → test mapping, including valid-but-unready and unsupported cases |
| 3 | NAIF dependencies/coverage, 311/371, 520/521/522 and relevant 524 | Shared desktop/Web contracts, readiness barrier, lifecycle/errors and payload boundaries; evidence for any MAL adoption claim |
| 4 | 660, 876, 901/902, 529 | Separate applicability reports for databases, device interfaces, station resources and plans |
| 5 | 661, 650/651/653, 727/927 | Reproduction, preservation and delivery strategy; protocol validation when inter-agency needs exist |
| 6 | 401/414/431.1, links/coding, 734, SLE/CSTS, media/wireless | Extensions tied to approved communications, ground, onboard or crewed-mission features, tested with independent vectors and interoperability scenarios |

Each adoption record identifies number/color/issue/amendments/hash, business trigger, normative dependencies, selected options, message/service model, module responsibility, conventions, unsupported scope, validation evidence and migration effects. Deeper family review compares original editions, incorporated/standalone corrections and historical notices, rather than reading only the selected entry.

This iteration completes the corpus identity, scope and project-applicability map. It does not complete clause-by-clause technical review of all 42,245 pages, every current-status check or every protocol implementation. Subsequent clause work follows this order within the existing plan. Unmeasured accuracy, interoperability and full conformance remain `unverified`.

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-09 | major | Audited 496 files/hashes, corrected 245 numbers/255 series, mapped 19 groups and system layers, and documented selected navigation clauses, loading strategy and evidence limits |
