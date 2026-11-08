# CCSDS local standards library index

> **Last reviewed:** 2026-11-08 · **Last updated:** 2026-11-08 · **Change:** major · **Target:** Ansys STK 13.1.0（2026 R1 baseline）

This document is the index, statistics and management rules for the local `docs/ccsds_standards/` standards library. The library is **read-only and not committed to git**; what enters the repository is this document, [`ccsds-standards.sha256`](../ccsds-standards.sha256) (496 checksum lines) and the adoption matrix [`ccsds-parity.md`](ccsds-parity.md). The statistics are computed by a read-only script from the local library directory and checksum manifest (generated 2026-11-08); the 244-document-number table is generated from the same source, never hand-copied. PDF titles are first-page heuristic extraction, not an official CCSDS bibliography; incomplete or mixed-script titles are kept as-is. Code placement is described in [`architecture.md`](architecture.md), STK file-format comparison in [`file-format-parity.md`](file-format-parity.md), and the user-owned standards library in [`standards-library.md`](../standards-library.md). The NDM family is delivered in full in V0.1.0; from V0.2.0 only deepening and validation. Statistics are measured counts of the local directory, data sources and checksum manifest (2026-11-08), not estimates; product-implementation status remains **target / estimated**.

## Statistics

| Metric | Value | Definition |
|---|---|---|
| PDF files | **496** | `.pdf` files under `docs/ccsds_standards/`, matching the 496 checksum lines |
| Document numbers | **244** | three-digit series plus sub-number, e.g. `502.0`, `922.27` |
| Document series | 131 | three-digit series in the 100–999 range |
| Total size | **524.9 MB** | 550,388,221 bytes at 1 MiB = 1,048,576 bytes (550.4 MB decimal) |
| Mapped PDFs | 493 | sum of revisions per document number; 3 more are unmapped, see [gaps](#gaps-and-replenishment-flow) |
| Current / historical | 194 / 50 | document numbers with `historical` true; historical documents stay in the library for citation |
| Colour-code distribution | B 101, G 75, M 42, O 15, Y 11 | document-number counts; letters are CCSDS document colour codes |

**100–999 series distribution** (document-number counts by first digit of the three-digit series; PDF counts include mapped files only):

| Series range | Document numbers | Mapped PDFs |
|---|---:|---:|
| 100s | 35 | 93 |
| 200s | 16 | 43 |
| 300s | 27 | 55 |
| 400s | 10 | 40 |
| 500s | 30 | 59 |
| 600s | 29 | 43 |
| 700s | 38 | 60 |
| 800s | 22 | 26 |
| 900s | 37 | 74 |
| **Total** | **244** | **493** |

Three more PDFs (`141x10.pdf`, `356xb1.pdf`, `912X1R1.99h.pdf`) are unmapped to document numbers in the data source and are not included in the table; together they make 496 PDFs. The most populated three-digit series are 350 (11), 131 (8) and 130/720/910 (6 each).

## Management rules

1. **Read-only.** No process may modify, rename, move or delete library PDFs; open read-only. Standard body text, tables, figures and examples must not be copied in bulk into code, comments, tests or docs; cite only document numbers, titles, clause numbers and self-written summaries; test-sample wording is in [ccsds-parity.md](ccsds-parity.md).
2. **Not in git.** `docs/ccsds_standards/`, local temporary directories and kernel directories are excluded in `.gitignore`; PDFs, scans and archives never enter the repository, release packages or CI caches.
3. **Index and checksum are committed.** The three committed artifacts are this document (index and statistics), [`ccsds-standards.sha256`](../ccsds-standards.sha256) (496 SHA-256 lines) and [`ccsds-parity.md`](ccsds-parity.md) (adoption matrix). When the library changes, all three update together; missing one is incomplete.
4. **Quarterly check of the official site.** From M0, compare the CCSDS public publications catalog quarterly, checking the latest revision, publication date and withdrawal status of target document numbers; register new revisions, new documents or local gaps under [gaps and replenishment](#gaps-and-replenishment-flow). The official catalog is authoritative; the local library is a snapshot.
5. **Register gaps.** Any item whose ownership cannot be confirmed, whose title is missing, whose revision is behind or which is newly published is registered first, then replenished; never guess document numbers or invent titles in the master table. Unmapped files keep their collected names; mapping is maintained by the data source.
6. **Conservative redistribution.** CCSDS redistribution terms are not declared in the repository; by default it is read-only for local and CI use and not distributed with release packages. If distribution is ever needed, the owner must review copyright/licence and state it in `NOTICE`.
7. **Citation boundaries.** Code and docs cite public document numbers only; do not use STK help text or standard example text; STK file-format help is black-box semantic reference only, see [file-format-parity.md](file-format-parity.md).
8. **Version definition.** The NDM family is delivered in full in V0.1.0; the index, checksums and master table do not change with versions, but the "target version" column must match [ccsds-parity.md](ccsds-parity.md); do not mark NDM standards in V0.1.0 scope as later versions, and do not substitute "do it later" for first-release compliance. **CCSDS has no engineering/project standard**: NDM is a message standard, XFDU (661.0) is only a data-unit packaging candidate; do not treat 661.0 or any NDM document as an engineering model, do not replace `.stkcraft` with it, and do not claim a "CCSDS project format".
9. **Time definition.** CCSDS time codes and ADM/TDM time tags follow the versioned leap-second table: CGPM 2026 decided no leap seconds from **2027-05-20 (UTC)**, **TAI−UTC frozen at 37 s**; the 27 historical positive leap seconds and 2016-12-31 23:59:60 still parse, post-freeze 23:59:60 is rejected; **no custom leap-second algorithm**, the time module follows the table. Details in [leap-seconds.md](leap-seconds.md#summary-of-conclusions).

## Applicable standards

The table lists 17 standards directly related to STKCraft, taken from the applicability mapping of the same local-library generated manifest; revisions, titles and dates come from the same 244-document-number data source (titles are first-page heuristic extraction, kept as-is). "Reference (unscheduled)" means design reference only, no implementation; C0–C4 definitions are in [ccsds-parity.md](ccsds-parity.md#conformance-levels-c0c4). All read/write actions for the 8 NDM implementation standards (301.0, 502.0, 503.0, 504.0, 505.0, 508.0, 508.1, 509.0) are delivered in V0.1.0; from V0.2.0 only deepening and validation; RF/OD reference docs stay at V0.4.0/V0.5.0 reference status, not delivery promises; 661.0 (XFDU) is only a V0.2.0 export/archive packaging candidate, not an engineering/project standard.

| Document | Latest revision | Title | Date | STKCraft module | Target version | Level |
|---|---|---|---|---|---|---|
| 301.0 | B-4 | TIME CODE FORMATS | November 2010 | time + formats::ccsds::timecode | V0.1.0 | C2/C3 |
| 500.0 | G-4 | NAVIGATION DATA— DEFINITIONS AND CONVENTIONS | November 2019 | docs/ccsds-parity | reference (unscheduled) | C1 |
| 500.1 | G-2 | TECHNICAL CHARACTERISTICS AND PERFORMANCE | November 2019 | docs/ccsds-parity | reference (unscheduled) | C1 |
| 500.2 | G-3 | MESSAGES OVERVIEW | March 2023 | docs/ccsds-parity | reference (unscheduled) | C1 |
| 502.0 | B-3 | ORBIT DATA MESSAGES | April 2023 | formats::ccsds::odm | V0.1.0 | C3 |
| 503.0 | B-2 | TRACKING DATA MESSAGE | June 2020 | formats::ccsds::tdm | V0.1.0 | C3 |
| 504.0 | B-2 | ATTITUDE DATA MESSAGES | January 2024 | formats::ccsds::adm | V0.1.0 | C3 |
| 505.0 | B-3 | FOR NAVIGATION DATA MESSAGES | May 2023 | formats::ccsds::ndm_xml | V0.1.0 | C2/C3 |
| 508.0 | B-1 | CONJUNCTION DATA MESSAGE | June 2013 | formats::ccsds::cdm | V0.1.0 | C2 |
| 508.1 | B-1 | RE-ENTRY DATA MESSAGE | November 2019 | formats::ccsds::rdm | V0.1.0 | C2 |
| 509.0 | B-1 | POINTING REQUEST MESSAGE | February 2018 | formats::ccsds::prm | V0.1.0 | C2 |
| 661.0 | B-1 | UNIT (XFDU) STRUCTURE AND CONSTRUCTION RULES | September 2008 | export/archive packaging reference (no code) | V0.2.0 evaluation | C1 |
| 401.0 | B-32 | MODULATION SYSTEMS— EARTH STATIONS AND SPACECRAFT | October 2021 | RF/communications reference | V0.4.0 | C1 |
| 414.1 | B-3 | PSEUDO-NOISE (PN) RANGING SYSTEMS | January 2022 | RF/communications reference | V0.4.0 | C1 |
| 506.1 | B-1 | DELTA-DOR RAW DATA EXCHANGE | June 2013 | OD reference | V0.5.0 | C1 |
| 431.0 | B-1 | MODULATION PROTOCOL | February 2021 | RF/communications reference | V0.4.0 | C1 |
| 320.0 | M-7 | CODE ASSIGNMENT CONTROL PROCEDURES | November 2017 | scenario metadata | reference (unscheduled) | C1 |

- Full document number = document number + "-" + latest revision, e.g. `502.0-B-3`, `320.0-M-7`.
- 500.0, 500.1 and 500.2 are NDM Green Books; 320.0 is the SANA code-assignment procedure; all four are references among the 244 and produce no code module.
- 401.0, 414.1, 431.0 (RF/communications) and 506.1 (OD/Delta-DOR) are semantic references in V0.4.0/V0.5.0 only; C1 implements no file read/write.
- 661.0 (XFDU) is a **data-unit packaging standard**, not an engineering/project standard; only a V0.2.0 export/archive packaging candidate (C1), implements no read/write and does not replace `.stkcraft`. Full title: XML Formatted Data Unit (XFDU); the table keeps the first-page extraction fragment.
- 301.0-B-4 time-code leap-second handling follows the CGPM-2026 freeze table: no leap seconds from 2027-05-20, TAI−UTC=37 s; historical leap seconds (including 2016-12-31 23:59:60) still parse, post-freeze 23:59:60 rejected; ADM/TDM time tags and NAIF LSK use the same table, see [leap-seconds.md](leap-seconds.md#impact-on-ccsds-time-codes-and-ndm-time-tags). Field-level check: 301.0-B-4 ASCII A/B (3.5.1) allows a leap-second value; Annex A's binary CCS table gives 0–60 or 58 (positive/negative); **the standard itself is unrevised**, and rejecting `23:59:60` after the freeze is a runtime policy, not a field-range change.
- NDM implementation standards such as 301.0 and 502.0 no longer have "V0.2.0 only" gaps; V0.2.0 CCSDS work is optional fields, cross-version, oracle and C4 clause-matrix deepening/validation, see [ccsds-parity.md](ccsds-parity.md#version-mapping).

## 244 document-number table

The table was generated by a read-only script from the local-library manifest (2026-11-08), sorted ascending by document number, 244 rows; the script is not committed. `Latest revision` shows only the colour letter and revision (e.g. `B-3`); `Revisions` is the number of PDFs for that document number in the library, including historical revisions. `Historical = yes` means CCSDS marks the document number historical (withdrawn or superseded, kept for reference). Revisions sum to 493; adding the 3 unmapped PDFs gives the directory total 496, see [gaps](#gaps-and-replenishment-flow).

| Document | Latest revision | Title | Date | Historical | Revisions |
|---|---|---|---|---|---:|
| 100.0 | G-1 | TELEMETRY SUMMARY OF CONCEPT AND RATIONALE | December 1987 | yes | 1 |
| 101.0 | B-6 | DATA SYSTEM STANDARDS TELEMETRY CHANNEL CODING | October 2002 | yes | 5 |
| 102.0 | B-5 | TELEMETRY | November 2000 | yes | 3 |
| 103.0 | B-2 | PACKET TELEMETRY SERVICE SPECIFICATION | June 2001 | yes | 2 |
| 120.0 | G-4 | LOSSLESS DATA COMPRESSION | November 2021 | — | 4 |
| 120.1 | G-3 | IMAGE DATA COMPRESSION | November 2021 | — | 3 |
| 120.2 | G-2 | HYPERSPECTRAL IMAGE COMPRESSION | December 2022 | — | 2 |
| 120.3 | G-1 | HYPERSPECTRAL IMAGE COMPRESSION | March 2019 | — | 1 |
| 121.0 | B-3 | LOSSLESS DATA COMPRESSION | August 2020 | — | 5 |
| 122.0 | B-2 | IMAGE DATA COMPRESSION | September 2017 | — | 5 |
| 122.1 | B-1 | HYPERSPECTRAL IMAGE COMPRESSION | September 2017 | — | 1 |
| 123.0 | B-2 | Distribution Control Number: TC 19-18 | February 2019 | — | 5 |
| 124.0 | B-1 | OF FIXED-LENGTH HOUSEKEEPING DATA | February 2023 | — | 1 |
| 130.0 | G-4 | COMMUNICATIONS PROTOCOLS | April 2023 | — | 4 |
| 130.1 | G-3 | AND CHANNEL CODING— SUMMARY OF CONCEPT AND RATIONALE | June 2020 | — | 3 |
| 130.11 | G-2 | OF DEFINITION AND PERFORMANCE | May 2023 | — | 2 |
| 130.12 | G-2 | IMPLEMENTATION, AND PERFORMANCE | June 2023 | — | 2 |
| 130.2 | G-3 | OF CONCEPT AND RATIONALE | September 2015 | — | 3 |
| 130.3 | G-1 | SPACE PACKET PROTOCOLS | April 2023 | — | 1 |
| 131.0 | B-4 | TM SYNCHRONIZATION AND CHANNEL CODING | April 2022 | yes | 4 |
| 131.1 | O-2 | NEAR-EARTH AND DEEP SPACE APPLICATIONS | September 2007 | yes | 2 |
| 131.2 | B-1 | SCHEME FOR HIGH RATE TELEMETRY APPLICATIONS | March 2012 | yes | 3 |
| 131.21 | O-1 | CONVOLUTIONAL CODES— EXTENSION (SCCC-X) | May 2021 | — | 2 |
| 131.3 | B-2 | PROTOCOLS OVER ETSI DVB-S2 STANDARD | April 2022 | — | 2 |
| 131.31 | O-1 | PROTOCOLS OVER ETSI DVB-S2X STANDARD | September 2021 | — | 2 |
| 131.4 | M-1 | TM CHANNEL CODING PROFILES | July 2011 | yes | 1 |
| 131.5 | O-1 | EARTH AND DEEP-SPACE COMMUNICATIONS | November 2014 | — | 2 |
| 132.0 | B-3 | TM SPACE DATA LINK PROTOCOL | October 2021 | — | 4 |
| 133.0 | B-2 | SPACE PACKET PROTOCOL | June 2020 | — | 4 |
| 133.1 | B-3 | （标题未提取，待人工补录） | May 2020 | — | 4 |
| 135.0 | B-4 | SPACE LINK IDENTIFIERS | October 2009 | yes | 5 |
| 140.1 | G-2 | AND ATMOSPHERIC CHARACTERIZATION DATA | March 2024 | — | 2 |
| 141.1 | M-1 | FORECASTING FOR OPTICAL LINK OPERATIONS | January 2022 | — | 1 |
| 141.11 | O-1 | COMMUNICATION— 1064 NM | December 2018 | — | 1 |
| 142.10 | O-1 | PRODUCT CODE FOR OPTICAL COMMUNICATION | October 2023 | — | 1 |
| 200.0 | G-6 | TELECOMMAND SUMMARY OF CONCEPT AND RATIONALE | January 1987 | — | 1 |
| 201.0 | B-3 | DATA SYSTEM STANDARDS TELECOMMAND CHANNEL SERVICE | June 2000 | yes | 2 |
| 202.0 | B-3 | DATA SYSTEM STANDARDS TELECOMMAND DATA ROUTING SERVICE | June 2001 | yes | 2 |
| 202.1 | B-2 | TELECOMMAND PART 2.1 COMMAND OPERATION PROCEDURES | June 2001 | yes | 2 |
| 203.0 | B-2 | TELECOMMAND DATA MANAGEMENT SERVICE ARCHITECTURAL SPECIFICATION | June 2001 | yes | 2 |
| 210.0 | G-2 | ARCHITECTURE, AND SCENARIOS | December 2013 | — | 2 |
| 211.0 | B-6 | LINK PROTOCOL— DATA LINK LAYER | July 2020 | — | 6 |
| 211.1 | B-4 | LINK PROTOCOL— PHYSICAL LAYER | December 2013 | — | 4 |
| 211.2 | B-3 | PROTOCOL—CODING AND SYNCHRONIZATION SUBLAYER | October 2019 | — | 3 |
| 230.0 | G-1 | SUMMARY OF CONCEPT AND RATIONALE | June 2006 | yes | 1 |
| 230.1 | G-3 | SUMMARY OF CONCEPT AND RATIONALE | October 2021 | — | 2 |
| 230.2 | G-1 | NEXT GENERATION | July 2014 | — | 1 |
| 231.0 | B-3 | TC SYNCHRONIZATION AND CHANNEL CODING | September 2017 | yes | 5 |
| 231.1 | O-1 | SYNCHRONIZATION AND CHANNEL CODING | April 2015 | yes | 1 |
| 232.0 | B-4 | TC SPACE DATA LINK PROTOCOL | October 2021 | — | 6 |
| 232.1 | B-2 | OPERATION PROCEDURE-1 | September 2010 | — | 3 |
| 301.0 | B-4 | TIME CODE FORMATS | November 2010 | — | 3 |
| 311.0 | M-2 | ARCHITECTURE FOR SPACE DATA SYSTEMS | December 2024 | — | 2 |
| 312.0 | G-1 | SPACE INFORMATION MANAGEMENT | March 2013 | — | 1 |
| 313.0 | Y-3 | AUTHORITY (SANA)—ROLE, RESPONSIBILITIES, POLICIES, AND PROCEDURES | October 2020 | — | 3 |
| 313.1 | Y-2 | MANAGEMENT POLICY | October 2020 | — | 2 |
| 313.2 | Y-2 | PROCEDURES FOR SANA REGISTRY SPECIFICATION | October 2020 | — | 2 |
| 315.1 | Y-1 | NAMESPACE | October 2020 | — | 1 |
| 320.0 | M-7 | CODE ASSIGNMENT CONTROL PROCEDURES | November 2017 | — | 10 |
| 350.0 | G-3 | THE APPLICATION OF SECURITY TO | March 2019 | — | 3 |
| 350.1 | G-3 | AGAINST SPACE MISSIONS | February 2022 | — | 3 |
| 350.11 | G-1 | PROCEDURES—SUMMARY OF CONCEPT AND RATIONALE | July 2024 | — | 1 |
| 350.2 | G-1 | （标题未提取，待人工补录） | March 2008 | yes | 1 |
| 350.3 | G-1 | （标题未提取，待人工补录） | March 2008 | yes | 1 |
| 350.4 | G-2 | SECURE SYSTEM INTERCONNECTION | April 2019 | — | 2 |
| 350.5 | G-2 | SUMMARY OF CONCEPT AND RATIONALE | January 2024 | — | 2 |
| 350.6 | G-1 | KEY MANAGEMENT CONCEPT | November 2011 | — | 1 |
| 350.7 | G-2 | FOR MISSION PLANNERS | April 2019 | — | 2 |
| 350.8 | M-3 | INFORMATION SECURITY GLOSSARY OF TERMS | February 2024 | — | 3 |
| 350.9 | G-2 | CRYPTOGRAPHIC ALGORITHMS | July 2023 | — | 2 |
| 351.0 | M-1 | ARCHITECTURE FOR SPACE DATA SYSTEMS | November 2012 | — | 1 |
| 352.0 | B-2 | CRYPTOGRAPHIC ALGORITHMS | August 2019 | — | 2 |
| 354.0 | M-1 | SYMMETRIC KEY MANAGEMENT | December 2023 | — | 1 |
| 355.0 | B-2 | SPACE DATA LINK SECURITY PROTOCOL | July 2022 | — | 2 |
| 355.1 | B-1 | SPACE DATA LINK SECURITY PROTOCOL— EXTENDED PROCEDURES | February 2020 | — | 1 |
| 357.0 | B-1 | AUTHENTICATION CREDENTIALS | July 2019 | — | 1 |
| 357.1 | O-1 | CERTIFICATION AUTHORITY | December 2024 | — | 1 |
| 371.0 | G-1 | SUPPORT LAYER ARCHITECTURE | November 2020 | — | 1 |
| 401.0 | B-32 | MODULATION SYSTEMS— EARTH STATIONS AND SPACECRAFT | October 2021 | — | 25 |
| 411.0 | G-3 | RADIO FREQUENCY AND MODULATION SYSTEMS EARTH STATIONS | May 1997 | yes | 1 |
| 412.0 | G-1 | MODULATION SYSTEMS SPACECRAFT-EARTH STATION COMPATIBILITY TEST PROCEDURES | May 1992 | yes | 1 |
| 413.0 | G-3 | SUMMARY OF DEFINITION, IMPLEMENTATION, AND PERFORMANCE | February 2018 | — | 3 |
| 413.1 | G-2 | GMSK TELEMETRY AND PN RANGING | November 2021 | — | 1 |
| 414.0 | G-2 | PSEUDO-NOISE (PN) RANGING SYSTEMS | February 2014 | — | 2 |
| 414.1 | B-3 | PSEUDO-NOISE (PN) RANGING SYSTEMS | January 2022 | — | 3 |
| 415.0 | G-1 | CDMA LINK VIA DATA RELAY SATELLITE | April 2013 | — | 1 |
| 415.1 | B-1 | CDMA LINK VIA DATA RELAY SATELLITE | September 2011 | — | 1 |
| 431.0 | B-1 | MODULATION PROTOCOL | February 2021 | — | 2 |
| 500.0 | G-4 | NAVIGATION DATA— DEFINITIONS AND CONVENTIONS | November 2019 | — | 4 |
| 500.1 | G-2 | TECHNICAL CHARACTERISTICS AND PERFORMANCE | November 2019 | — | 2 |
| 500.2 | G-3 | MESSAGES OVERVIEW | March 2023 | — | 3 |
| 501.0 | B-1 | DATA SYSTEM STANDARDS RADIO METRIC ORBIT DATA | January 1987 | yes | 1 |
| 502.0 | B-3 | ORBIT DATA MESSAGES | April 2023 | — | 4 |
| 502.1 | Y-1 | ORBIT DATA MESSAGES V2.0 TEST PLAN/REPORT | May 2010 | — | 1 |
| 503.0 | B-2 | TRACKING DATA MESSAGE | June 2020 | — | 4 |
| 504.0 | B-2 | ATTITUDE DATA MESSAGES | January 2024 | — | 3 |
| 505.0 | B-3 | FOR NAVIGATION DATA MESSAGES | May 2023 | — | 3 |
| 506.0 | M-2 | (DELTA-DOR) OPERATIONS | February 2018 | — | 2 |
| 506.1 | B-1 | DELTA-DOR RAW DATA EXCHANGE | June 2013 | — | 1 |
| 506.3 | M-1 | CATALOG UPDATE PROCEDURE | February 2018 | — | 1 |
| 508.0 | B-1 | CONJUNCTION DATA MESSAGE | June 2013 | — | 4 |
| 508.1 | B-1 | RE-ENTRY DATA MESSAGE | November 2019 | — | 2 |
| 509.0 | B-1 | POINTING REQUEST MESSAGE | February 2018 | — | 3 |
| 520.0 | G-3 | MISSION OPERATIONS SERVICES CONCEPT | December 2010 | — | 3 |
| 520.1 | M-1 | MISSION OPERATIONS REFERENCE MODEL | July 2010 | — | 1 |
| 521.0 | B-3 | MESSAGE ABSTRACTION LAYER | March 2024 | — | 3 |
| 521.1 | B-1 | MISSION OPERATIONS COMMON OBJECT | February 2014 | — | 1 |
| 522.0 | B-1 | MISSION OPERATIONS— COMMON SERVICES | May 2020 | — | 1 |
| 522.1 | B-1 | MONITOR & CONTROL SERVICES | October 2017 | — | 1 |
| 523.1 | M-1 | ABSTRACTION LAYER— JAVA API | April 2013 | — | 1 |
| 523.2 | M-1 | MESSAGE ABSTRACTION LAYER—C++ API | December 2018 | — | 1 |
| 524.1 | B-1 | TRANSPORT BINDING AND BINARY ENCODING | August 2015 | — | 1 |
| 524.2 | B-1 | TRANSPORT AND SPLIT BINARY ENCODING | November 2017 | — | 1 |
| 524.3 | B-1 | TRANSPORT AND XML ENCODING | June 2018 | — | 1 |
| 524.4 | B-1 | LAYER BINDING TO ZMTP TRANSPORT | October 2019 | — | 1 |
| 529.0 | G-1 | MISSION PLANNING AND SCHEDULING | June 2018 | — | 1 |
| 540.0 | G-1 | TELEROBOTIC OPERATIONS | November 2016 | — | 1 |
| 551.1 | O-2 | ОРАНЖЕВАЯ КНИГА АВГУСТ 2020 г. ЭКСПЕРИМЕНТАЛЬНАЯ СПЕЦИФИКАЦИЯ CCSDS. ФОРМИРОВАНИЕ ОБОБЩЕННЫХ ДАННЫХ |  | — | 3 |
| 610.0 | G-5 | （标题未提取，待人工补录） | February 1987 | — | 1 |
| 611.0 | Y-1 | METHODOLOGY FOR DEVELOPMENT OF RECOMMENDATIONS | June 1998 | yes | 1 |
| 620.0 | B-2 | May 1992 | May 1992 | — | 1 |
| 621.0 | G-1 | REPORT CONCERNING SPACE DATA SYSTEM STANDARDS May 1992 | May 1992 | — | 1 |
| 622.0 | B-1 | DATA UNITS — REFERENCING ENVIRONMENT | May 1997 | — | 1 |
| 630.0 | B-1 | DATA UNITS — CONTROL AUTHORITY PROCEDURES | June 1993 | — | 1 |
| 631.0 | G-2 | REPORT CONCERNING SPACE DATA SYSTEM STANDARDS November 1994 | November 1994 | — | 1 |
| 632.0 | B-1 | November 1994 | November 1994 | — | 1 |
| 641.0 | B-2 | LANGUAGE SPECIFICATION (CCSD0006 and CCSD0008) | June 2000 | — | 3 |
| 642.1 | G-1 | LANGUAGE USAGE IN INFORMATION INTERCHANGE TUTORIAL | October 1989 | — | 1 |
| 643.0 | B-1 | November 1992 | November 1992 | — | 1 |
| 644.0 | B-3 | SPECIFICATION (CCSD0010) | June 2010 | — | 3 |
| 645.0 | G-1 | THE DATA DESCRIPTION LANGUAGE EAST— A TUTORIAL | May 1997 | — | 1 |
| 646.0 | G-1 | THE DATA DESCRIPTION LANGUAGE EAST— LIST OF CONVENTIONS | May 1997 | — | 1 |
| 647.1 | B-1 | SPECIFICATION LANGUAGE (DEDSL)— ABSTRACT SYNTAX (CCSD0011) | June 2001 | — | 1 |
| 647.2 | B-1 | (CCSD0012) 647.2-B-1 June 2001 | June 2001 | — | 1 |
| 647.3 | B-1 | SPECIFICATION LANGUAGE (DEDSL)— XML/DTD SYNTAX (CCSD0013) | January 2002 | — | 1 |
| 647.4 | O-1 | LANGUAGE (DEDSL)— XML/XSD SYNTAX | May 2018 | — | 1 |
| 650.0 | M-3 | AN OPEN ARCHIVAL INFORMATION SYSTEM | December 2024 | — | 5 |
| 651.0 | M-1 | Producer-Archive Interface Methodology Abstract Standard | May 2004 | — | 1 |
| 651.1 | B-1 | INTERFACE SPECIFICATION (PAIS) | February 2014 | — | 1 |
| 651.2 | G-1 | SPECIFICATION (PAIS)— A TUTORIAL | September 2016 | — | 1 |
| 652.0 | M-2 | TRUSTWORTHY DIGITAL REPOSITORIES | December 2024 | — | 2 |
| 652.1 | M-3 | CANDIDATE TRUSTWORTHY DIGITAL REPOSITORIES | December 2024 | — | 3 |
| 653.0 | M-1 | INFORMATION PREPARATION TO ENABLE LONG-TERM USE | December 2024 | — | 1 |
| 660.0 | B-2 | XML TELEMETRIC AND COMMAND EXCHANGE— VERSION 1.2 | February 2020 | — | 3 |
| 660.1 | G-2 | (XTCE)—ELEMENT DESCRIPTION | August 2021 | — | 2 |
| 660.2 | G-2 | AND COMMAND EXCHANGE (XTCE) | February 2021 | — | 1 |
| 661.0 | B-1 | UNIT (XFDU) STRUCTURE AND CONSTRUCTION RULES | September 2008 | — | 1 |
| 700.0 | G-3 | NETWORKS AND DATA LINKS: SUMMARY OF CONCEPT, RATIONALE, AND PERFORMANCE | November 1992 | — | 1 |
| 700.1 | G-1 | OVERVIEW OF THE UNIFIED SPACE DATA LINK PROTOCOL | June 2020 | — | 1 |
| 701.0 | B-3 | ADVANCED ORBITING SYSTEMS, NETWORKS AND DATA LINKS: ARCHITECTURAL SPECIFICATION | June 2001 | yes | 2 |
| 702.1 | B-1 | IP OVER CCSDS SPACE LINKS | September 2012 | — | 3 |
| 704.0 | B-1 | NETWORKS AND DATA LINKS: AUDIO, VIDEO, AND STILL-IMAGE COMMUNICATIONS SERVICES | May 1994 | yes | 1 |
| 705.1 | B-1 | ADVANCED ORBITING SYSTEMS, NETWORKS AND DATA LINKS: ABSTRACT DATA TYPE LIBRARY | May 1994 | yes | 1 |
| 705.2 | B-1 | NETWORKS AND DATA LINKS: FORMAL SPECIFICATION OF THE PATH SERVICE AND PROTOCOL | May 1994 | yes | 1 |
| 705.3 | B-1 | NETWORKS AND DATA LINKS: FORMAL SPECIFICATION OF THE VCLC SERVICE AND PROTOCOL | May 1994 | yes | 1 |
| 705.4 | B-1 | NETWORKS AND DATA LINKS: FORMAL SPECIFICATION OF THE VCA SERVICE AND PROTOCOL | May 1994 | yes | 1 |
| 706.1 | G-2 | MOTION IMAGERY AND APPLICATIONS | May 2015 | yes | 2 |
| 706.2 | G-2 | COMMUNICATIONS | December 2018 | — | 2 |
| 713.0 | B-1 | PROTOCOL SPECIFICATION (SCPS)— NETWORK PROTOCOL (SCPS-NP) | May 1999 | yes | 1 |
| 713.5 | B-1 | PROTOCOL SPECIFICATION (SCPS)— SECURITY PROTOCOL (SCPS-SP) | May 1999 | yes | 2 |
| 714.0 | B-2 | TRANSPORT PROTOCOL (SCPS-TP) | October 2006 | — | 3 |
| 717.0 | B-1 | PROTOCOL SPECIFICATION (SCPS)— FILE PROTOCOL (SCPS-FP) | May 1999 | yes | 1 |
| 720.1 | G-4 | PART 1: INTRODUCTION AND OVERVIEW | May 2021 | — | 3 |
| 720.2 | G-4 | PART 2: IMPLEMENTERS GUIDE | May 2021 | — | 3 |
| 720.3 | G-1 | INTEROPERABILITY TESTING FINAL REPORT | September 2007 | — | 1 |
| 720.4 | Y-1 | NOTEBOOK OF COMMON INTER-AGENCY TESTS FOR CORE PROCEDURES | September 2007 | — | 1 |
| 720.5 | Y-1 | NOTEBOOK OF COMMON INTER-AGENCY TESTS FOR EXTENDED PROCEDURES | September 2007 | — | 1 |
| 720.6 | Y-1 | NOTEBOOK OF COMMON INTER- AGENCY TESTS FOR STORE AND FORWARD OVERLAY (SFO) | September 2007 | — | 1 |
| 727.0 | B-5 | PROTOCOL (CFDP) Recommended Standard | July 2020 | — | 5 |
| 730.0 | G-1 | DATA SYSTEM STANDARDS Next Generation Space Internet (NGSI) | April 2003 | yes | 1 |
| 730.1 | G-1 | INTERNETWORK (SSI) ARCHITECTURE | July 2014 | — | 1 |
| 730.2 | G-1 | STREAMING SERVICES OVER BUNDLE PROTOCOL | September 2018 | — | 1 |
| 732.0 | B-3 | AOS SPACE DATA LINK PROTOCOL | September 2015 | yes | 4 |
| 732.1 | B-3 | SPACE DATA LINK PROTOCOL | June 2024 | — | 2 |
| 732.5 | O-1 | Internet (NGSI)—End-to-End Resource Provisioning for Orbiting Missions | April 2003 | yes | 1 |
| 733.0 | O-1 | Internet (NGSI)— Supporting Spacecraft IP Mobility | April 2003 | yes | 1 |
| 733.5 | O-1 | Internet (NGSI)—End-to-End Security for Space Mission Communications | April 2003 | yes | 1 |
| 734.0 | G-1 | REQUIREMENTS FOR DTN IN SPACE | August 2010 | — | 1 |
| 734.2 | B-1 | PROTOCOL SPECIFICATION | September 2015 | — | 1 |
| 734.3 | B-1 | SCHEDULE-AWARE BUNDLE ROUTING | July 2019 | — | 1 |
| 735.0 | G-1 | ASYNCHRONOUS MESSAGE SERVICE | December 2012 | — | 1 |
| 735.1 | B-1 | ASYNCHRONOUS MESSAGE SERVICE | September 2011 | — | 1 |
| 740.0 | G-1 | PROTOCOL PROFILES— PURPOSE AND RATIONALE | July 2008 | yes | 1 |
| 766.1 | B-3 | DIGITAL MOTION IMAGERY | April 2021 | — | 3 |
| 766.2 | B-1 | VOICE AND AUDIO COMMUNICATIONS | November 2017 | — | 1 |
| 850.0 | G-2 | ONBOARD INTERFACE SERVICES | December 2013 | — | 2 |
| 851.0 | M-1 | SUBNETWORK PACKET SERVICE | December 2009 | — | 1 |
| 852.0 | M-1 | SUBNETWORK MEMORY ACCESS SERVICE | December 2009 | — | 1 |
| 853.0 | M-1 | SUBNETWORK SYNCHRONISATION SERVICE | December 2009 | — | 1 |
| 854.0 | M-1 | SUBNETWORK DEVICE DISCOVERY SERVICE | December 2009 | — | 1 |
| 855.0 | M-1 | SUBNETWORK TEST SERVICE | December 2009 | — | 1 |
| 870.0 | G-1 | FOR ONBOARD DEVICES AND COMPONENTS | March 2024 | — | 1 |
| 870.10 | Y-1 | MO SERVICES AND SOIS ELECTRONIC DATASHEETS | December 2021 | — | 1 |
| 871.0 | M-1 | DEVICE ACCESS SERVICE | March 2013 | yes | 1 |
| 871.1 | M-1 | DEVICE DATA POOLING SERVICE | November 2012 | yes | 1 |
| 871.2 | M-1 | DEVICE VIRTUALIZATION SERVICE | March 2014 | yes | 1 |
| 871.3 | M-1 | DEVICE ENUMERATION SERVICE | October 2014 | yes | 1 |
| 872.0 | M-1 | INTERFACE SERVICES— TIME ACCESS SERVICE | January 2011 | yes | 1 |
| 873.0 | M-1 | FILE AND PACKET STORE SERVICES | September 2012 | yes | 1 |
| 875.0 | M-1 | MESSAGE TRANSFER SERVICE | November 2012 | yes | 1 |
| 876.0 | B-1 | XML SPECIFICATION FOR ELECTRONIC DATA SHEETS | April 2019 | — | 1 |
| 876.1 | M-1 | DICTIONARY OF TERMS FOR ELECTRONIC DATA SHEETS | March 2024 | — | 1 |
| 880.0 | G-3 | OVERVIEW FOR SPACE MISSION OPERATIONS | May 2017 | — | 3 |
| 881.0 | M-1 | RFID-BASED INVENTORY MANAGEMENT SYSTEMS | May 2012 | — | 1 |
| 881.1 | B-1 | RFID TAG ENCODING SPECIFICATION | October 2017 | — | 1 |
| 882.0 | M-1 | COMMUNICATIONS FOR SPACECRAFT MONITORING AND CONTROL | May 2013 | — | 1 |
| 883.0 | B-2 | PROXIMITY NETWORK COMMUNICATIONS | May 2024 | — | 2 |
| 901.0 | G-1 | ARCHITECTURE DESCRIPTION DOCUMENT | November 2013 | — | 1 |
| 901.1 | M-1 | ARCHITECTURE REQUIREMENTS DOCUMENT | May 2015 | — | 1 |
| 901.3 | M-1 | FUNCTIONAL RESOURCE MODEL | February 2024 | — | 1 |
| 901.31 | Y-1 | FUNCTIONAL RESOURCE REGISTRY AT SANA | May 2024 | — | 1 |
| 902.0 | G-1 | SUPPORT—SERVICE MANAGEMENT—CONCEPT | September 2014 | — | 1 |
| 902.1 | B-1 | SIMPLE SCHEDULE FORMAT SPECIFICATION | May 2018 | — | 2 |
| 902.13 | M-1 | ABSTRACT EVENT DEFINITION | February 2021 | — | 2 |
| 902.2 | B-1 | COMMUNICATIONS PLANNING INFORMATION FORMAT | March 2022 | — | 1 |
| 910.0 | G-2 | SPACE LINK EXTENSION SERVICES— EXECUTIVE SUMMARY | March 2006 | yes | 2 |
| 910.11 | B-1 | SERVICE MANAGEMENT— SERVICE SPECIFICATION | August 2009 | yes | 1 |
| 910.14 | G-1 | SERVICE MANAGEMENT— OPERATIONS CONCEPT | May 2011 | yes | 1 |
| 910.2 | G-1 | REPORT CONCERNING SPACE DATA SYSTEMS STANDARDS November 1994 | November 1994 | — | 1 |
| 910.3 | G-3 | SPACE LINK EXTENSION SERVICES Informational Report | March 2006 | — | 2 |
| 910.4 | B-2 | PART 1: SPACE LINK EXTENSION SERVICES Recommended Standard | October 2005 | yes | 2 |
| 911.1 | B-5 | RETURN ALL FRAMES SERVICE SPECIFICATION | July 2023 | — | 6 |
| 911.2 | B-4 | RETURN CHANNEL FRAMES SERVICE SPECIFICATION | July 2023 | — | 5 |
| 911.5 | B-4 | CONTROL FIELDS SERVICE SPECIFICATION | July 2023 | — | 4 |
| 912.1 | B-5 | FORWARD CLTU SERVICE SPECIFICATION | July 2023 | — | 6 |
| 912.11 | O-1 | ENHANCED FORWARD CLTU SERVICE SPECIFICATION | July 2012 | — | 1 |
| 912.3 | B-3 | FORWARD SPACE PACKET SERVICE SPECIFICATION | August 2016 | yes | 3 |
| 913.1 | B-2 | PROTOCOL FOR TRANSFER SERVICES | September 2015 | — | 2 |
| 914.0 | M-2 | INTERFACE FOR TRANSFER SERVICES—CORE SPECIFICATION | September 2015 | — | 3 |
| 914.1 | G-1 | SUMMARY OF CONCEPT AND RATIONALE Informational Report | January 2006 | — | 1 |
| 914.2 | G-2 | FOR TRANSFER SERVICES— APPLICATION PROGRAMMER’S GUIDE | October 2008 | — | 2 |
| 915.1 | M-2 | INTERFACE FOR RETURN ALL FRAMES SERVICE | September 2015 | — | 2 |
| 915.2 | M-2 | INTERFACE FOR RETURN CHANNEL FRAMES SERVICE | September 2015 | — | 2 |
| 915.5 | M-2 | OPERATIONAL CONTROL FIELDS SERVICE | September 2015 | — | 2 |
| 916.1 | M-2 | INTERFACE FOR THE FORWARD CLTU SERVICE | September 2015 | — | 2 |
| 916.3 | M-2 | INTERFACE FOR THE FORWARD SPACE PACKET SERVICE | September 2015 | — | 2 |
| 920.0 | G-1 | SPECIFICATION FRAMEWORK CONCEPT | May 2023 | — | 1 |
| 921.1 | B-2 | SPECIFICATION FRAMEWORK | February 2021 | — | 2 |
| 921.2 | M-1 | CROSS SUPPORT TRANSFER SERVICES | March 2019 | — | 2 |
| 922.1 | B-2 | MONITORED DATA SERVICE | September 2022 | — | 2 |
| 922.2 | B-2 | TRANSFER SERVICE— TRACKING DATA SERVICE | February 2023 | — | 2 |
| 922.27 | O-1 | RETURN CFDP PDU SERVICE | May 2023 | — | 1 |
| 922.3 | B-1 | FORWARD FRAME SERVICE | April 2021 | — | 1 |
| 927.1 | B-1 | GENERIC FILE TRANSFER | November 2021 | — | 1 |

表注：

- 颜色字母：B=Blue、G=Green、M=Magenta、O=Orange、Y=Yellow，是 CCSDS 文档的颜色代码；本表不据此推断内容等级。
- 133.1、350.2、350.3、610.0 四个文档号的标题在首页提取为空，表中写“（标题未提取，待人工补录）”，不补写。
- 部分标题是首页片段而非完整题名（例如 123.0、124.0、130.1、500.0、500.1、505.0），按原样保留，下一轮人工核对；标题列不是官方书目，引用时以 PDF 封面为准。
- 数据源不提供单份 PDF 的体积，总表不列单份大小；总体积见[统计](#statistics)。


- Colour letters: B=Blue, G=Green, M=Magenta, O=Orange, Y=Yellow — CCSDS document colour codes; the table does not infer content level from them.
- Titles for 133.1, 350.2, 350.3 and 610.0 are empty in first-page extraction; the table says "(title not extracted; manual entry pending)" and does not invent one.
- Some titles are first-page fragments rather than complete titles (e.g. 123.0, 124.0, 130.1, 500.0, 500.1, 505.0), kept as-is for manual verification next round; the title column is not an official bibliography — cite the PDF cover.
- The data source does not provide per-PDF size, so the table omits it; total size is in [statistics](#statistics).

## Gaps and replenishment flow

### Current register

| ID | Type | Object | Status | Handling |
|---|---|---|---|---|
| G-1 | unmapped PDF | `141x10.pdf` | filename cannot reliably determine the document number; not in the master table | open the first page manually to verify document number/revision, add to the data source and master table, recompute SHA-256 |
| G-2 | unmapped PDF | `356xb1.pdf` | ownership unconfirmed; not in the master table | as above; do not rename before confirmation |
| G-3 | unmapped PDF | `912X1R1.99h.pdf` | ownership unconfirmed (mixed-case name); not in the master table | as above; do not rename before confirmation |
| G-4 | missing title | 133.1, 350.2, 350.3, 610.0 | first-page title extraction empty | manual entry, marked "manual entry" in the data source |
| G-5 | incomplete/mixed title | 123.0, 124.0, 130.1, 141.11, 211.0, 211.1, 211.2, 313.0, 350.11, 355.1, 401.0, 500.0, 500.1, 505.0, etc. | first-page fragment used as title (123.0 shows a distribution control number, etc.) | keep as-is; verify against the official catalog next round |
| G-6 | new official revision or document | found in quarterly checks | local library may lag the official site | replenish per the flow below; keep old revisions marked historical |
| G-7 | historical replenishment record | `502.0-B-3` (April 2023, 221 pages) | downloaded 2026-11-08, in the master table and SHA-256 | closed |

### Replenishment flow

1. **Discover.** Only three sources: quarterly CCSDS official-site checks, user-provided official PDFs, and document numbers confirmed missing in code review. Do not replenish from third-party mirrors and do not use any file from an STK installation directory.
2. **Register.** First register the gap id, object, expected document number and revision in this section; leave unknown fields blank. Only after registration may acquisition start.
3. **Acquire.** Download the latest revision of the document number from the CCSDS public publications page; record source URL, download date, page count and file size. Keep the original collected filename; do not rename because of naming rules.
4. **Verify.** Open the PDF and check cover document number, revision, date and page count; compute SHA-256. If the filename cannot determine ownership, enter it as an unmapped file under G-1–G-3; do not guess the document number.
5. **Ingest.** Place read-only into `docs/ccsds_standards/`; update the local-library manifest (document number, latest revision, title, date, historical flag, revision count, file list) and `docs/ccsds-standards.sha256`.
6. **Recompute.** Regenerate `docs/ccsds-standards.sha256` from the full manifest, then regenerate this document's statistics and master table; verify the 496 / 244 / 524.9 MB definitions, and any changed number must state the reason and date in Revision history.
7. **Review.** Maintainers spot-check new files' covers and checksums and confirm the master-table row count, applicable-standards table and adoption matrix do not contradict each other; update [ccsds-parity.md](ccsds-parity.md) if applicable standards change.
8. **Commit.** Commit only changes to this document, the SHA-256 manifest and the adoption matrix; PDFs are not committed; commit messages state added/replaced document numbers and revisions.
9. **Keep history.** Official revisions do not delete old revisions: old PDFs stay in the library, the master table shows only the latest revision, `Revisions` counts old revisions; if a document number is wholly withdrawn, mark it Historical per the official site.

## Checksum notes

- **File and source.** [`ccsds-standards.sha256`](../ccsds-standards.sha256) is a byte-for-byte copy of the local-library checksum manifest (39,660 bytes, 496 lines plus a trailing newline), with no header, comments or blank lines; line order is not rearranged.
- **Format.** Each line is a 64-character lowercase hex SHA-256, two spaces, and the filename. Filenames are relative to `docs/ccsds_standards/`, with no directory separators; line endings are LF with exactly one trailing newline.
- **Coverage.** All 496 PDFs are covered, including the 3 unmapped files; the 496 manifest lines therefore exceed the 493 mapped revisions in the master table — expected, not missing rows.
- **Verification.** In `docs/ccsds_standards/`, run `sha256sum -c ../ccsds-standards.sha256` on Linux/macOS; on Windows compare individual files with `Get-FileHash -Algorithm SHA256` (the manifest format is not directly usable by `Get-FileHash`).
- **Change rule.** Any PDF addition, replacement or deletion requires recomputing the whole table and updating this document; never hand-add, hand-delete or edit lines. Renaming a file alone also breaks verification.
- **Limitation.** Checksums prove only that disk files match the manifest, not that files came from CCSDS officially, nor that content was not modified and re-hashed. The current CCSDS official publication is authoritative; this library is a snapshot.

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-08 | major | Fifth round: management rules add the "time definition" — 301.0-B-4 time codes and ADM/TDM time tags follow the CGPM-2026 freeze table, no leap seconds from 2027-05-20, TAI−UTC=37 s; historical leap seconds still parse, post-freeze 23:59:60 rejected; adds field-level check (standard unrevised) and specific `leap-seconds.md` links; full-NDM V0.1.0 conclusion unchanged |
| 2026-11-08 | major | Fourth round: records that CCSDS has no engineering/project standard; applicable-standards table adds 661.0 (XFDU) reference row (V0.2.0 evaluation, C1, no read/write); version definition adds "NDM is a message standard, XFDU is only a packaging candidate, does not replace `.stkcraft`"; full-NDM V0.1.0 conclusion unchanged |
| 2026-11-08 | major | Third round: NDM family (301.0, 502.0, 503.0, 504.0, 505.0, 508.0, 508.1, 509.0) target versions unified to V0.1.0, deepening/validation only from V0.2.0; RF/OD reference docs stay V0.4.0/V0.5.0 reference; adds version-definition management rule and standards-library cross-link |
| 2026-11-08 | major | Initial version: 496 PDFs / 244 document numbers / 524.9 MB statistics and 100–999 series distribution; read-only, not-in-git, quarterly checks and gap registration rules; 16 applicable-standards table; 244-document-number master table (script-generated from the local-library manifest); gaps and replenishment flow; 496-line SHA-256 checksum notes |