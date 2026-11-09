# CCSDS document-family catalog

> **Last reviewed:** 2026-11-09 · **Last updated:** 2026-11-09 · **Change:** major · **Status:** corpus scope and applicability audit; not conformance certification

Every one of the **245 document numbers / 255 number-color series / 496 files** is accounted for. The 19 functional groups below are a STKCraft reading map, not official CCSDS area assignments. Each purpose statement is our own scope summary. A reading entry is not an official current-edition claim. English text is a draft pending human review.

Read the [analysis guide](ccsds-library-guide.md) for applicability, dependencies and limitations. Filter all files in [CSV](../ccsds-corpus-files.csv) or inspect the [audited metadata](../ccsds-corpus-audit.json); original SHA-256 values remain in the [manifest](../ccsds-standards.sha256).

PDF pages below are 1-based file page numbers. Colors on a family can represent different roles and revisions; inspect each series before adoption. All proposed uses remain subject to the approved project plan.

## 1. Architecture and methods

6 document numbers; 10 PDFs. Proposed use: Design reference.

| Number / colors | Purpose and boundary | Local reading entry / PDF page | Files |
|---|---|---|---:|
| 130.0 / G | Overview of the space communications protocol architecture | `130x0g4e1.pdf` / 9 | 4 |
| 311.0 / M | Multiple viewpoints for describing space data system architectures (RASDS) | `311x0m2.pdf` / 15 | 2 |
| 312.0 / G | Reference architecture for space information management and its lifecycle | `312x0g1.pdf` / 9 | 1 |
| 371.0 / G | Mission operations application and support service architecture | `371x0g1.pdf` / 12 | 1 |
| 611.0 / Y | Historical Panel 2 methodology for developing recommendations | `611x0y1s.pdf` / 8 | 1 |
| 910.2 / G | Terminology and methods for specifying data services | `910x2g1.pdf` / 8 | 1 |

## 2. Time, identity and registries

7 document numbers; 26 PDFs. Proposed use: Foundation dependency.

| Number / colors | Purpose and boundary | Local reading entry / PDF page | Files |
|---|---|---|---:|
| 135.0 / B | Space-link identifiers and allocation for historical protocol interpretation | `135x0b4s.pdf` / 11 | 5 |
| 301.0 / B | Time-code representations and encodings requiring explicit scale and epoch | `301x0b4e1.pdf` / 9 | 3 |
| 313.0 / Y | Roles and governance of the SANA registry authority | `313x0y3.pdf` / 8 | 3 |
| 313.1 / Y | Policies governing CCSDS registries | `313x1y2.pdf` / 9 | 2 |
| 313.2 / Y | Procedures for registry specifications and management | `313x2y2.pdf` / 8 | 2 |
| 315.1 / Y | Policy for URNs in the CCSDS namespace | `315x1y1.pdf` / 8 | 1 |
| 320.0 / B,M | Assignment and management of spacecraft identification codes | `320x0m7c1.pdf` / 10 | 10 |

## 3. Navigation, orbit and attitude

15 document numbers; 38 PDFs. Proposed use: Scientific exchange core or specialist navigation.

| Number / colors | Purpose and boundary | Local reading entry / PDF page | Files |
|---|---|---|---:|
| 500.0 / G | Navigation terminology, definitions and conventions | `500x0g4.pdf` / 9 | 4 |
| 500.1 / G | Delta-DOR measurement characteristics, errors and expected performance | `500x1g2.pdf` / 10 | 2 |
| 500.2 / G | Purpose, selection and relationships of navigation data messages | `500x2g3.pdf` / 8 | 3 |
| 501.0 / B | Historical radio metric and orbit data exchange conventions | `501x0b1s.pdf` / 9 | 1 |
| 502.0 / B | Orbit messages: OPM, OMM, OEM and OCM | `502x0b3e1.pdf` / 12 | 4 |
| 502.1 / Y | Interoperability testing for ODM issue 2, not validation of later OCM features | `502x1y1.pdf` / 8 | 1 |
| 503.0 / B | Tracking measurements with participants, paths and time-tag conventions | `503x0b2c1.pdf` / 11 | 4 |
| 504.0 / B | Attitude messages: APM, AEM and ACM | `504x0b2.pdf` / 11 | 3 |
| 505.0 / B | XML organization and schemas for the navigation message family | `505x0b3e2.pdf` / 10 | 3 |
| 506.0 / M | Inter-agency operational practices for Delta-DOR observations | `506x0m2e1.pdf` / 9 | 2 |
| 506.1 / B | Exchange of raw Delta-DOR observation data | `506x1b1.pdf` / 10 | 1 |
| 506.3 / M | Procedures for updating the Delta-DOR quasar catalog | `506x3m1.pdf` / 9 | 1 |
| 508.0 / B | Conjunction Data Messages for close-approach risk information | `508x0b1e2c2.pdf` / 10 | 4 |
| 508.1 / B | Re-entry Data Messages | `508x1b1c1.pdf` / 10 | 2 |
| 509.0 / B | Pointing Request Messages | `509x0b1c2.pdf` / 12 | 3 |

## 4. Mission operations services and planning

14 document numbers; 18 PDFs. Proposed use: Backend contract candidates.

| Number / colors | Purpose and boundary | Local reading entry / PDF page | Files |
|---|---|---|---:|
| 520.0 / G | Mission Operations service concepts and use cases | `520x0g3.pdf` / 9 | 3 |
| 520.1 / M | Mission Operations service reference model | `520x1m1.pdf` / 11 | 1 |
| 521.0 / B | MAL interaction abstractions, messages and common types | `521x0b3.pdf` / 12 | 3 |
| 521.1 / B | Reusable Common Object Model (COM) | `521x1b1.pdf` / 10 | 1 |
| 522.0 / B | Common services shared by Mission Operations applications | `522x0b1.pdf` / 10 | 1 |
| 522.1 / B | Monitor and control services used with telemetry and command definitions | `522x1b1.pdf` / 11 | 1 |
| 523.1 / M | Java API mapping for MAL interoperability review | `523x1m1.pdf` / 15 | 1 |
| 523.2 / M | C++ API mapping for MAL interoperability review | `523x2m1.pdf` / 15 | 1 |
| 524.1 / B | MAL Space Packet binding and binary encoding | `524x1b1.pdf` / 11 | 1 |
| 524.2 / B | MAL TCP/IP transport and Split Binary encoding | `524x2b1.pdf` / 11 | 1 |
| 524.3 / B | MAL HTTP transport and XML encoding | `524x3b1.pdf` / 11 | 1 |
| 524.4 / B | MAL ZMTP transport binding | `524x4b1e1.pdf` / 10 | 1 |
| 529.0 / G | Planning requests, plan distribution and planning/execution-management exchange concepts | `529x0g1.pdf` / 10 | 1 |
| 540.0 / G | Mission operations and interaction for telerobotics | `540x0g1.pdf` / 9 | 1 |

## 5. Security architecture and protocols

19 document numbers; 31 PDFs. Proposed use: Service security review; link features on demand.

| Number / colors | Purpose and boundary | Local reading entry / PDF page | Files |
|---|---|---|---:|
| 350.0 / G | Application security considerations for space missions | `350x0g3.pdf` / 9 | 3 |
| 350.1 / G | Security threats to space missions | `350x1g3.pdf` / 9 | 3 |
| 350.2 / G | Historical survey of data-link encryption algorithms | `350x2g1s.pdf` / 9 | 1 |
| 350.3 / G | Historical survey of data-link authentication and integrity algorithms | `350x3g1s.pdf` / 9 | 1 |
| 350.4 / G | Engineering guidance for secure system interconnection | `350x4g2.pdf` / 9 | 2 |
| 350.5 / G | Concept and rationale of Space Data Link Security (SDLS) | `350x5g2.pdf` / 9 | 2 |
| 350.6 / G | Key-management concepts and scenarios for space missions | `350x6g1.pdf` / 9 | 1 |
| 350.7 / G | Security guidance for mission planners | `350x7g2.pdf` / 8 | 2 |
| 350.8 / G,M | Glossary of space data system security terms | `350x8m3.pdf` / 9 | 3 |
| 350.9 / G | Rationale for cryptographic algorithm choices in space missions | `350x9g2.pdf` / 8 | 2 |
| 350.11 / G | Concept and rationale for SDLS extended procedures | `350x11g1e1.pdf` / 9 | 1 |
| 351.0 / M | Security architecture and placement of security functions | `351x0m1.pdf` / 10 | 1 |
| 352.0 / B | Cryptographic algorithm requirements with version and option selection | `352x0b2.pdf` / 9 | 2 |
| 354.0 / M | Symmetric key-management mechanisms | `354x0m1.pdf` / 9 | 1 |
| 355.0 / B | Space Data Link Security protocol | `355x0b2.pdf` / 10 | 2 |
| 355.1 / B | Extended management procedures for SDLS | `355x1b1.pdf` / 11 | 1 |
| 356.0 / B | Network Layer Security Adaptation Profile | `356xb1.pdf` / 9 | 1 |
| 357.0 / B | Authentication credentials for space mission systems | `357x0b1.pdf` / 9 | 1 |
| 357.1 / O | Experimental intergovernmental certification authority mechanism | `357x1o1.pdf` / 9 | 1 |

## 6. RF, ranging and optical communications

15 document numbers; 46 PDFs. Proposed use: Communications analysis and simulation extension.

| Number / colors | Purpose and boundary | Local reading entry / PDF page | Files |
|---|---|---|---:|
| 140.1 / G | Real-time weather and atmospheric data for optical communications | `140x1g2.pdf` / 10 | 2 |
| 141.1 / M | Atmospheric characterization and forecasting for optical link operations | `141x1m1e1.pdf` / 11 | 1 |
| 141.10 / O | Experimental 1550 nm high-rate optical physical layer and coding | `141x10.pdf` / 10 | 1 |
| 141.11 / O | Experimental 1064 nm high-rate optical communications | `141x11o1e2.pdf` / 9 | 1 |
| 142.10 / O | Experimental Reed–Solomon product coding and synchronization for optical links | `142x10o1e1.pdf` / 9 | 1 |
| 401.0 / B | RF and modulation recommendations for Earth stations and spacecraft | `401x0b32.pdf` / 25 | 25 |
| 411.0 / G | Historical comparison of ground station and spacecraft RF characteristics | `411x0g3s.pdf` / 13 | 1 |
| 412.0 / G | RF compatibility tests between ground stations and spacecraft | `412x0g1s.pdf` / 8 | 1 |
| 413.0 / G | Bandwidth-efficient modulation methods | `413x0g3e1.pdf` / 10 | 3 |
| 413.1 / G | Combined GMSK telemetry and PN ranging | `413x1g2.pdf` / 14 | 1 |
| 414.0 / G | Concept and rationale for pseudonoise ranging | `414x0g2.pdf` / 10 | 2 |
| 414.1 / B | Pseudonoise ranging system requirements | `414x1b3e1.pdf` / 10 | 3 |
| 415.0 / G | Concept and rationale for CDMA links through relay satellites | `415x0g1.pdf` / 9 | 1 |
| 415.1 / B | CDMA communications links through relay satellites | `415x1b1.pdf` / 11 | 1 |
| 431.1 / B | Variable coded modulation protocol and supported coding/modulation combinations | `431x0b1e1c1.pdf` / 10 | 2 |

## 7. Synchronization and channel coding

17 document numbers; 43 PDFs. Proposed use: Communications analysis and simulation extension.

| Number / colors | Purpose and boundary | Local reading entry / PDF page | Files |
|---|---|---|---:|
| 101.0 / B | Historical telemetry channel coding, including a largely scanned issue | `101x0b6s.pdf` / 12 | 5 |
| 130.1 / G | Concept and rationale for telemetry synchronization and coding | `130x1g3e1.pdf` / 13 | 3 |
| 130.11 / G | Technical rationale for serially concatenated convolutional codes (SCCC) | `130x11g2.pdf` / 13 | 2 |
| 130.12 / G | Rationale for using DVB-S2 with CCSDS space link protocols | `130x12g2.pdf` / 10 | 2 |
| 131.0 / B | Telemetry synchronization and channel coding | `131x0b4s.pdf` / 14 | 4 |
| 131.1 / O | Experimental LDPC coding, distinct from later normative provisions | `131x1o2e2s.pdf` / 7 | 2 |
| 131.2 / B,O | Flexible advanced coding and modulation for high-rate telemetry, with B/O branches | `131x2b1s.pdf` / 12 | 3 |
| 131.3 / B | CCSDS space link protocols over DVB-S2 | `131x3b2e1.pdf` / 10 | 2 |
| 131.4 / M | Guidance on selecting telemetry channel coding profiles | `131x4m1s.pdf` / 10 | 1 |
| 131.5 / O | Experimental erasure-correcting codes for near-Earth and deep-space links | `131x5o1c1.pdf` / 10 | 2 |
| 131.21 / O | Experimental SCCC-X modulation and coding extensions | `131x21o1c1.pdf` / 11 | 2 |
| 131.31 / O | Experimental CCSDS space link protocols over DVB-S2X | `131x31o1c1.pdf` / 11 | 2 |
| 230.1 / G | Rationale for telecommand synchronization and channel coding | `230x1g3e1.pdf` / 13 | 3 |
| 230.2 / G | Next-generation uplink coding and modulation concepts | `230x2g1.pdf` / 9 | 1 |
| 231.0 / B | Telecommand synchronization and channel coding | `231x0b3s.pdf` / 12 | 5 |
| 231.1 / O | Experimental short-block LDPC codes for telecommand | `231x1o1s.pdf` / 11 | 1 |
| 551.1 / O | Experimental combination of diverse-channel reception data to improve reliability; not an orbit covariance model | `551x1o2e2.pdf` / 11 | 3 |

## 8. Data links, packets and proximity links

28 document numbers; 69 PDFs. Proposed use: Communications protocol module; not ephemeris formats.

| Number / colors | Purpose and boundary | Local reading entry / PDF page | Files |
|---|---|---|---:|
| 100.0 / G | Historical overview of telemetry concepts | `100x0g1s.pdf` / 11 | 1 |
| 102.0 / B | Historical packet telemetry specification, including a scanned issue | `102x0b5s.pdf` / 10 | 3 |
| 103.0 / B | Historical packet telemetry services | `103x0b2s.pdf` / 10 | 2 |
| 130.2 / G | Rationale and services of space data link protocols | `130x2g3.pdf` / 8 | 3 |
| 130.3 / G | Space packet protocol concepts and encapsulation relationships | `130x3g1.pdf` / 8 | 1 |
| 132.0 / B | TM transfer frames and data-link services | `132x0b3.pdf` / 11 | 4 |
| 133.0 / B | Space Packet structures and services | `133x0b2e2.pdf` / 10 | 4 |
| 133.1 / B | Encapsulation of higher-layer protocol data units over space links | `133x1b3e1.pdf` / 10 | 4 |
| 200.0 / G | Overview of telecommand concepts and services | `200x0g6.pdf` / 9 | 1 |
| 201.0 / B | Historical telecommand channel service architecture | `201x0b3s.pdf` / 10 | 2 |
| 202.0 / B | Historical telecommand data-routing service | `202x0b3s.pdf` / 10 | 2 |
| 202.1 / B | Historical COP-1 command operation procedures | `202x1b2s.pdf` / 12 | 2 |
| 203.0 / B | Historical telecommand data-management service architecture | `203x0b2s.pdf` / 10 | 2 |
| 210.0 / G | Proximity-1 scenarios, architecture and rationale | `210x0g2e1.pdf` / 9 | 2 |
| 211.0 / B | Proximity-1 data-link layer | `211x0b6e1.pdf` / 12 | 6 |
| 211.1 / B | Proximity-1 physical layer | `211x1b4e1.pdf` / 10 | 4 |
| 211.2 / B | Proximity-1 coding and synchronization sublayer | `211x2b3.pdf` / 9 | 3 |
| 232.0 / B | TC transfer frames and data-link services | `232x0b4e1c1.pdf` / 11 | 6 |
| 232.1 / B | COP-1 states and procedures for reliable command delivery | `232x1b2e2c1.pdf` / 10 | 3 |
| 700.0 / G | Historical AOS architecture, concepts and performance | `700x0g3.pdf` / 9 | 1 |
| 700.1 / G | Overview and rationale of the Unified Space Data Link Protocol | `700x1g1.pdf` / 8 | 1 |
| 701.0 / B | Historical AOS system architecture specification | `701x0b3s.pdf` / 14 | 2 |
| 705.1 / B | LOTOS abstract data types for historical AOS specifications | `705x1b1s.pdf` / 10 | 1 |
| 705.2 / B | LOTOS formal description of the historical AOS Path service | `705x2b1s.pdf` / 10 | 1 |
| 705.3 / B | LOTOS formal description of historical AOS virtual-channel link control | `705x3b1s.pdf` / 10 | 1 |
| 705.4 / B | LOTOS formal description of historical AOS virtual-channel access | `705x4b1s.pdf` / 10 | 1 |
| 732.0 / B | AOS space data-link protocol; local editions are historically marked | `732x0b3e1s.pdf` / 13 | 4 |
| 732.1 / B | USLP transfer frames and data-link services | `732x1b3e1.pdf` / 13 | 2 |

## 9. Science data compression

9 document numbers; 27 PDFs. Proposed use: Image, payload and telemetry extension.

| Number / colors | Purpose and boundary | Local reading entry / PDF page | Files |
|---|---|---|---:|
| 120.0 / G | Lossless data-compression concepts and options | `120x0g4.pdf` / 10 | 4 |
| 120.1 / G | Image-compression concepts and implementation choices | `120x1g3.pdf` / 12 | 3 |
| 120.2 / G | Low-complexity multispectral and hyperspectral compression rationale | `120x2g2.pdf` / 14 | 2 |
| 120.3 / G | Spectral preprocessing transforms used with compression | `120x3g1.pdf` / 12 | 1 |
| 121.0 / B | Lossless data-compression format and algorithm requirements | `121x0b3.pdf` / 11 | 5 |
| 122.0 / B | Image data compression | `122x0b2e1.pdf` / 11 | 5 |
| 122.1 / B | Spectral preprocessing transforms for multispectral and hyperspectral data | `122x1b1e1.pdf` / 11 | 1 |
| 123.0 / B | Low-complexity lossless and near-lossless multispectral/hyperspectral compression | `123x0b2e2c3.pdf` / 12 | 5 |
| 124.0 / B | Robust compression of fixed-length housekeeping telemetry | `124x0b1.pdf` / 10 | 1 |

## 10. Data description, dictionaries and packaging

21 document numbers; 28 PDFs. Proposed use: Select per exchanged object; explicit legacy support.

| Number / colors | Purpose and boundary | Local reading entry / PDF page | Files |
|---|---|---|---:|
| 610.0 / G | System operation and implementation aspects of SFDUs | `610x0g5.pdf` / 10 | 1 |
| 620.0 / B | SFDU structures and construction rules | `620x0b2.pdf` / 10 | 1 |
| 621.0 / G | SFDU concepts and tutorial | `621x0g1.pdf` / 8 | 1 |
| 622.0 / B | SFDU referencing environments and syntax for external objects | `622x0b1.pdf` / 9 | 1 |
| 630.0 / B | Control Authority procedures for SFDU data descriptions | `630x0b1.pdf` / 8 | 1 |
| 631.0 / G | Tutorial on implementing and using SFDU Control Authorities | `631x0g2.pdf` / 9 | 1 |
| 632.0 / B | Data structures for Control Authority management of descriptions | `632x0b1.pdf` / 8 | 1 |
| 641.0 / B,G | Parameter Value Language (PVL) representation | `641x0b2.pdf` / 9 | 3 |
| 642.1 / G | Factors in choosing description languages for information interchange | `642x1g1s.pdf` / 8 | 1 |
| 643.0 / B | ASCII English descriptions within the SFDU environment | `643x0b1.pdf` / 8 | 1 |
| 644.0 / B | EAST data-description language specification | `644x0b3.pdf` / 12 | 3 |
| 645.0 / G | EAST data-description language tutorial | `645x0g1.pdf` / 11 | 1 |
| 646.0 / G | Numerical representation conventions referenced by EAST | `646x0g1.pdf` / 7 | 1 |
| 647.1 / B | Abstract syntax for DEDSL data-entity dictionaries | `647x1b1.pdf` / 10 | 1 |
| 647.2 / B | PVL representation of DEDSL dictionaries | `647x2b1.pdf` / 9 | 1 |
| 647.3 / B | XML/DTD representation of DEDSL dictionaries | `647x3b1.pdf` / 9 | 1 |
| 647.4 / O | Experimental XML/XSD representation of DEDSL dictionaries | `647x4o1.pdf` / 11 | 1 |
| 660.0 / B,G | XTCE telemetry/command database metadata: structure, encoding and calibration semantics | `660x0b2.pdf` / 19 | 3 |
| 660.1 / G | XTCE element descriptions and intended use | `660x1g2.pdf` / 14 | 2 |
| 660.2 / G | Overview of XTCE mission-database exchange | `660x2g2.pdf` / 8 | 1 |
| 661.0 / B | XFDU packaging of data, metadata and their relationships | `661x0b1.pdf` / 11 | 1 |

## 11. Long-term preservation and trustworthy archives

7 document numbers; 14 PDFs. Proposed use: Data-service governance reference.

| Number / colors | Purpose and boundary | Local reading entry / PDF page | Files |
|---|---|---|---:|
| 650.0 / B,M | OAIS information packages, responsibilities and long-term preservation functions | `650x0m3.pdf` / 12 | 5 |
| 651.0 / M | Abstract methodology for producer-to-archive interaction | `651x0m1.pdf` / 10 | 1 |
| 651.1 / B | PAIS interface for submitted information objects and packages | `651x1b1.pdf` / 11 | 1 |
| 651.2 / G | Tutorial on applying and implementing PAIS | `651x2g1.pdf` / 11 | 1 |
| 652.0 / M | Requirements for auditing and certifying trustworthy digital repositories | `652x0m2.pdf` / 9 | 2 |
| 652.1 / M | Requirements for bodies auditing and certifying digital repositories | `652x1m3.pdf` / 10 | 3 |
| 653.0 / M | Preparing information and context for long-term reuse | `653x0m1.pdf` / 10 | 1 |

## 12. File delivery

8 document numbers; 16 PDFs. Proposed use: Adopt when inter-agency interoperability requires it.

| Number / colors | Purpose and boundary | Local reading entry / PDF page | Files |
|---|---|---|---:|
| 720.1 / G | Overview and concepts of CFDP file delivery | `720x1g4.pdf` / 9 | 3 |
| 720.2 / G | CFDP implementation and option-selection guidance | `720x2g4.pdf` / 10 | 3 |
| 720.3 / G | Results of CFDP inter-agency interoperability testing | `720x3g1.pdf` / 8 | 1 |
| 720.4 / Y | Common inter-agency tests for CFDP core procedures | `720x4y1.pdf` / 7 | 1 |
| 720.5 / Y | Common inter-agency tests for CFDP extended procedures | `720x5y1.pdf` / 7 | 1 |
| 720.6 / Y | Tests for the CFDP store-and-forward overlay | `720x6y1.pdf` / 8 | 1 |
| 727.0 / B | CFDP file-delivery protocol and services for the space environment | `727x0b5e1.pdf` / 12 | 5 |
| 927.1 / B | Terrestrial Generic File Transfer for files and associated metadata | `927x1b1e1.pdf` / 10 | 1 |

## 13. Space internetworking and DTN

17 document numbers; 22 PDFs. Proposed use: Network simulation and specialist interoperability.

| Number / colors | Purpose and boundary | Local reading entry / PDF page | Files |
|---|---|---|---:|
| 702.1 / B | IP over CCSDS space links | `702x1b1c2.pdf` / 10 | 3 |
| 713.0 / B | Historical SCPS network protocol | `713x0b1s.pdf` / 10 | 1 |
| 713.5 / B | Historical SCPS security protocol | `713x5b1sc1.pdf` / 9 | 2 |
| 714.0 / B | SCPS transport protocol | `714x0b2.pdf` / 9 | 3 |
| 717.0 / B | Historical SCPS file protocol | `717x0b1s.pdf` / 10 | 1 |
| 730.0 / G | Historical Next Generation Space Internet concepts | `730x0g1s.pdf` / 9 | 1 |
| 730.1 / G | Solar System Internetwork architecture | `730x1g1.pdf` / 11 | 1 |
| 730.2 / G | Streaming and video over Bundle Protocol | `730x2g1.pdf` / 9 | 1 |
| 732.5 / O | Experimental NGSI network resource reservation and provisioning | `732x5o1s.pdf` / 9 | 1 |
| 733.0 / O | Experimental IP mobility for spacecraft | `733x0o1s.pdf` / 9 | 1 |
| 733.5 / O | Experimental NGSI end-to-end communications security | `733x5o1s.pdf` / 9 | 1 |
| 734.0 / G | Space DTN requirements, scenarios and rationale | `734x0g1e1.pdf` / 10 | 1 |
| 734.2 / B | CCSDS Bundle Protocol based on RFC 5050 | `734x2b1.pdf` / 11 | 1 |
| 734.3 / B | Schedule-Aware Bundle Routing (SABR) | `734x3b1.pdf` / 9 | 1 |
| 735.0 / G | AMS asynchronous message service structure and rationale | `735x0g1.pdf` / 10 | 1 |
| 735.1 / B | AMS asynchronous message service and protocols | `735x1b1.pdf` / 10 | 1 |
| 740.0 / G | Historical protocol profiles for Mars mission interoperability | `740x0g1e1s.pdf` / 10 | 1 |

## 14. Onboard interfaces and electronic data sheets

17 document numbers; 18 PDFs. Proposed use: Device and digital-twin extension.

| Number / colors | Purpose and boundary | Local reading entry / PDF page | Files |
|---|---|---|---:|
| 850.0 / G | SOIS onboard interface services architecture and rationale | `850x0g2.pdf` / 11 | 2 |
| 851.0 / M | Onboard subnetwork packet service interface | `851x0m1.pdf` / 9 | 1 |
| 852.0 / M | Onboard subnetwork memory-access service interface | `852x0m1.pdf` / 9 | 1 |
| 853.0 / M | Onboard subnetwork synchronization service interface | `853x0m1.pdf` / 9 | 1 |
| 854.0 / M | Onboard subnetwork device-discovery service interface | `854x0m1.pdf` / 9 | 1 |
| 855.0 / M | Onboard subnetwork test service interface | `855x0m1.pdf` / 9 | 1 |
| 870.0 / G | Electronic data sheets and dictionaries of terms | `870x0g1.pdf` / 10 | 1 |
| 870.10 / Y | Mapping study between MO services and SOIS electronic data sheets | `870x10y1.pdf` / 11 | 1 |
| 871.0 / M | Historical SOIS device-access service | `871x0m1s.pdf` / 10 | 1 |
| 871.1 / M | Historical SOIS device data-pooling service | `871x1m1s.pdf` / 11 | 1 |
| 871.2 / M | Historical SOIS device-virtualization service | `871x2m1s.pdf` / 10 | 1 |
| 871.3 / M | Historical SOIS device-enumeration service | `871x3m1s.pdf` / 10 | 1 |
| 872.0 / M | Historical SOIS time-access service | `872x0m1s.pdf` / 11 | 1 |
| 873.0 / M | Historical SOIS file and packet store services | `873x0m1s.pdf` / 11 | 1 |
| 875.0 / M | Historical SOIS message-transfer service | `875x0m1s.pdf` / 11 | 1 |
| 876.0 / B | XML electronic data sheets describing onboard device and component data interfaces | `876x0b1.pdf` / 11 | 1 |
| 876.1 / M | Shared dictionary of terms for electronic data sheets | `876x1m1.pdf` / 10 | 1 |

## 15. Wireless networks and RFID

5 document numbers; 8 PDFs. Proposed use: Onboard wireless and inventory simulation extension.

| Number / colors | Purpose and boundary | Local reading entry / PDF page | Files |
|---|---|---|---:|
| 880.0 / G | Wireless networking use cases and technology choices for space missions | `880x0g3.pdf` / 11 | 3 |
| 881.0 / M | RFID-based inventory management for space missions | `881x0m1.pdf` / 10 | 1 |
| 881.1 / B | RFID tag encoding for space missions | `881x1b1.pdf` / 10 | 1 |
| 882.0 / M | Low-data-rate wireless communications for monitoring, control and ground testing | `882x0m1.pdf` / 10 | 1 |
| 883.0 / B | High-data-rate wireless proximity networking architecture and protocols | `883x0b2.pdf` / 10 | 2 |

## 16. Ground cross support and resource scheduling

10 document numbers; 12 PDFs. Proposed use: Ground-station coordination and planning module.

| Number / colors | Purpose and boundary | Local reading entry / PDF page | Files |
|---|---|---|---:|
| 901.0 / G | Architecture for inter-agency space communications cross support | `901x0g1.pdf` / 12 | 1 |
| 901.1 / M | Architectural requirements for space communications cross support | `901x1m1.pdf` / 12 | 1 |
| 901.3 / M | Functional Resource Model for abstract communications functions and monitoring/control parameters | `901x3m1e1.pdf` / 16 | 1 |
| 901.31 / Y | SANA registration process for Functional Resources | `901x31y1.pdf` / 9 | 1 |
| 902.0 / G | Extensible service management for communications cross support | `902x0g1.pdf` / 11 | 1 |
| 902.1 / B | Simple Schedule Format for ground-station and relay-satellite apertures | `902x1b1c1.pdf` / 10 | 2 |
| 902.2 / B | Communications Planning Information formats for stations, relays and related assets | `902x2b1.pdf` / 10 | 1 |
| 902.13 / M | Abstract Event definition tailored by other cross-support specifications | `902x13m1e1c1.pdf` / 10 | 2 |
| 910.11 / B | Historical cross-support service management specification | `910x11b1s.pdf` / 26 | 1 |
| 910.14 / G | Historical cross-support service management operations concept | `910x14g1s.pdf` / 12 | 1 |

## 17. SLE ground link extension and APIs

18 document numbers; 50 PDFs. Proposed use: Ground-station protocol integration; not a generic compute service.

| Number / colors | Purpose and boundary | Local reading entry / PDF page | Files |
|---|---|---|---:|
| 910.0 / G,Y | Executive overview of extending space-link services on the ground | `910x0g2s.pdf` / 8 | 2 |
| 910.3 / G | Concept and rationale of SLE cross-support services | `910x3g3.pdf` / 9 | 2 |
| 910.4 / B | Historical SLE cross-support reference model | `910x4b2e1s.pdf` / 11 | 2 |
| 911.1 / B,R | RAF delivery of all telemetry frames of selected quality | `911x1b5e1.pdf` / 9 | 6 |
| 911.2 / B,R | RCF delivery of frames from a selected master or virtual channel | `911x2b4e1.pdf` / 9 | 5 |
| 911.5 / B | ROCF delivery of operational control fields | `911x5b4e1.pdf` / 9 | 4 |
| 912.1 / B,R | Forward CLTU telecommand transfer service | `912x1b5e1.pdf` / 10 | 7 |
| 912.3 / B | Historical Forward Space Packet transfer service | `912x3b3s.pdf` / 12 | 3 |
| 912.11 / O | Experimental enhanced Forward CLTU service | `912x11o1.pdf` / 10 | 1 |
| 913.1 / B | IP transport for SLE transfer services | `913x1b2.pdf` / 10 | 2 |
| 914.0 / M | Core C++ API for SLE transfer services | `914x0m2c1.pdf` / 11 | 3 |
| 914.1 / G | Concept and rationale of the SLE API | `914x1g1.pdf` / 8 | 1 |
| 914.2 / G | Application programming guide for the SLE API | `914x2g2.pdf` / 9 | 2 |
| 915.1 / M | C++ API for RAF | `915x1m2.pdf` / 9 | 2 |
| 915.2 / M | C++ API for RCF | `915x2m2.pdf` / 9 | 2 |
| 915.5 / M | C++ API for ROCF | `915x5m2.pdf` / 9 | 2 |
| 916.1 / M | C++ API for Forward CLTU | `916x1m2.pdf` / 9 | 2 |
| 916.3 / M | C++ API for Forward Space Packet | `916x3m2.pdf` / 10 | 2 |

## 18. Cross Support Transfer Services

7 document numbers; 11 PDFs. Proposed use: Ground monitoring, tracking and frame transfer.

| Number / colors | Purpose and boundary | Local reading entry / PDF page | Files |
|---|---|---|---:|
| 920.0 / G | Concept of the CSTS specification framework | `920x0g1.pdf` / 10 | 1 |
| 921.1 / B | Reusable procedures, operations and states for CSTS specifications | `921x1b2e1.pdf` / 14 | 2 |
| 921.2 / M | Guidance for specifying services using the CSTS framework | `921x2m1e1c1.pdf` / 11 | 2 |
| 922.1 / B | Monitored-data queries and cyclic reports from communications facilities | `922x1b2.pdf` / 12 | 2 |
| 922.2 / B | Immediate or deferred delivery service for tracking measurements | `922x2b2.pdf` / 12 | 2 |
| 922.3 / B | Ground delivery of forward transfer frames and CADUs | `922x3b1.pdf` / 14 | 1 |
| 922.27 / O | Experimental return CFDP PDU transfer service | `922x27o1.pdf` / 11 | 1 |

## 19. Voice and motion imagery

5 document numbers; 9 PDFs. Proposed use: Media and crewed-mission extension.

| Number / colors | Purpose and boundary | Local reading entry / PDF page | Files |
|---|---|---|---:|
| 704.0 / B | Historical AOS audio, video and still-image services | `704x0b1s.pdf` / 12 | 1 |
| 706.1 / G | Motion imagery applications and interoperability rationale | `706x1g2s.pdf` / 10 | 2 |
| 706.2 / G | Voice communications in crewed and satellite operations | `706x2g2.pdf` / 9 | 2 |
| 766.1 / B | Digital motion imagery interoperability for space missions | `766x1b3.pdf` / 9 | 3 |
| 766.2 / B | Real-time and near-real-time voice/audio communications for space missions | `766x2b1.pdf` / 10 | 1 |

## Number-color series

This section separately accounts for all 255 series. Counts include earlier editions, translations and corrections. Local reading entries were selected for orientation, excluding correction-only or translated files where an English full publication exists; current status still requires official verification.

| Series | Local reading entry | PDFs |
|---|---|---:|
| 100.0-G | `100x0g1s.pdf` | 1 |
| 101.0-B | `101x0b6s.pdf` | 5 |
| 102.0-B | `102x0b5s.pdf` | 3 |
| 103.0-B | `103x0b2s.pdf` | 2 |
| 120.0-G | `120x0g4.pdf` | 4 |
| 120.1-G | `120x1g3.pdf` | 3 |
| 120.2-G | `120x2g2.pdf` | 2 |
| 120.3-G | `120x3g1.pdf` | 1 |
| 121.0-B | `121x0b3.pdf` | 5 |
| 122.0-B | `122x0b2e1.pdf` | 5 |
| 122.1-B | `122x1b1e1.pdf` | 1 |
| 123.0-B | `123x0b2e2c3.pdf` | 5 |
| 124.0-B | `124x0b1.pdf` | 1 |
| 130.0-G | `130x0g4e1.pdf` | 4 |
| 130.1-G | `130x1g3e1.pdf` | 3 |
| 130.2-G | `130x2g3.pdf` | 3 |
| 130.3-G | `130x3g1.pdf` | 1 |
| 130.11-G | `130x11g2.pdf` | 2 |
| 130.12-G | `130x12g2.pdf` | 2 |
| 131.0-B | `131x0b4s.pdf` | 4 |
| 131.1-O | `131x1o2e2s.pdf` | 2 |
| 131.2-B | `131x2b1s.pdf` | 1 |
| 131.2-O | `131x2o1c1s.pdf` | 2 |
| 131.3-B | `131x3b2e1.pdf` | 2 |
| 131.4-M | `131x4m1s.pdf` | 1 |
| 131.5-O | `131x5o1c1.pdf` | 2 |
| 131.21-O | `131x21o1c1.pdf` | 2 |
| 131.31-O | `131x31o1c1.pdf` | 2 |
| 132.0-B | `132x0b3.pdf` | 4 |
| 133.0-B | `133x0b2e2.pdf` | 4 |
| 133.1-B | `133x1b3e1.pdf` | 4 |
| 135.0-B | `135x0b4s.pdf` | 5 |
| 140.1-G | `140x1g2.pdf` | 2 |
| 141.1-M | `141x1m1e1.pdf` | 1 |
| 141.10-O | `141x10.pdf` | 1 |
| 141.11-O | `141x11o1e2.pdf` | 1 |
| 142.10-O | `142x10o1e1.pdf` | 1 |
| 200.0-G | `200x0g6.pdf` | 1 |
| 201.0-B | `201x0b3s.pdf` | 2 |
| 202.0-B | `202x0b3s.pdf` | 2 |
| 202.1-B | `202x1b2s.pdf` | 2 |
| 203.0-B | `203x0b2s.pdf` | 2 |
| 210.0-G | `210x0g2e1.pdf` | 2 |
| 211.0-B | `211x0b6e1.pdf` | 6 |
| 211.1-B | `211x1b4e1.pdf` | 4 |
| 211.2-B | `211x2b3.pdf` | 3 |
| 230.1-G | `230x1g3e1.pdf` | 3 |
| 230.2-G | `230x2g1.pdf` | 1 |
| 231.0-B | `231x0b3s.pdf` | 5 |
| 231.1-O | `231x1o1s.pdf` | 1 |
| 232.0-B | `232x0b4e1c1.pdf` | 6 |
| 232.1-B | `232x1b2e2c1.pdf` | 3 |
| 301.0-B | `301x0b4e1.pdf` | 3 |
| 311.0-M | `311x0m2.pdf` | 2 |
| 312.0-G | `312x0g1.pdf` | 1 |
| 313.0-Y | `313x0y3.pdf` | 3 |
| 313.1-Y | `313x1y2.pdf` | 2 |
| 313.2-Y | `313x2y2.pdf` | 2 |
| 315.1-Y | `315x1y1.pdf` | 1 |
| 320.0-B | `320x0b6c1s.pdf` | 8 |
| 320.0-M | `320x0m7c1.pdf` | 2 |
| 350.0-G | `350x0g3.pdf` | 3 |
| 350.1-G | `350x1g3.pdf` | 3 |
| 350.2-G | `350x2g1s.pdf` | 1 |
| 350.3-G | `350x3g1s.pdf` | 1 |
| 350.4-G | `350x4g2.pdf` | 2 |
| 350.5-G | `350x5g2.pdf` | 2 |
| 350.6-G | `350x6g1.pdf` | 1 |
| 350.7-G | `350x7g2.pdf` | 2 |
| 350.8-G | `350x8g1s.pdf` | 1 |
| 350.8-M | `350x8m3.pdf` | 2 |
| 350.9-G | `350x9g2.pdf` | 2 |
| 350.11-G | `350x11g1e1.pdf` | 1 |
| 351.0-M | `351x0m1.pdf` | 1 |
| 352.0-B | `352x0b2.pdf` | 2 |
| 354.0-M | `354x0m1.pdf` | 1 |
| 355.0-B | `355x0b2.pdf` | 2 |
| 355.1-B | `355x1b1.pdf` | 1 |
| 356.0-B | `356xb1.pdf` | 1 |
| 357.0-B | `357x0b1.pdf` | 1 |
| 357.1-O | `357x1o1.pdf` | 1 |
| 371.0-G | `371x0g1.pdf` | 1 |
| 401.0-B | `401x0b32.pdf` | 25 |
| 411.0-G | `411x0g3s.pdf` | 1 |
| 412.0-G | `412x0g1s.pdf` | 1 |
| 413.0-G | `413x0g3e1.pdf` | 3 |
| 413.1-G | `413x1g2.pdf` | 1 |
| 414.0-G | `414x0g2.pdf` | 2 |
| 414.1-B | `414x1b3e1.pdf` | 3 |
| 415.0-G | `415x0g1.pdf` | 1 |
| 415.1-B | `415x1b1.pdf` | 1 |
| 431.1-B | `431x0b1e1c1.pdf` | 2 |
| 500.0-G | `500x0g4.pdf` | 4 |
| 500.1-G | `500x1g2.pdf` | 2 |
| 500.2-G | `500x2g3.pdf` | 3 |
| 501.0-B | `501x0b1s.pdf` | 1 |
| 502.0-B | `502x0b3e1.pdf` | 4 |
| 502.1-Y | `502x1y1.pdf` | 1 |
| 503.0-B | `503x0b2c1.pdf` | 4 |
| 504.0-B | `504x0b2.pdf` | 3 |
| 505.0-B | `505x0b3e2.pdf` | 3 |
| 506.0-M | `506x0m2e1.pdf` | 2 |
| 506.1-B | `506x1b1.pdf` | 1 |
| 506.3-M | `506x3m1.pdf` | 1 |
| 508.0-B | `508x0b1e2c2.pdf` | 4 |
| 508.1-B | `508x1b1c1.pdf` | 2 |
| 509.0-B | `509x0b1c2.pdf` | 3 |
| 520.0-G | `520x0g3.pdf` | 3 |
| 520.1-M | `520x1m1.pdf` | 1 |
| 521.0-B | `521x0b3.pdf` | 3 |
| 521.1-B | `521x1b1.pdf` | 1 |
| 522.0-B | `522x0b1.pdf` | 1 |
| 522.1-B | `522x1b1.pdf` | 1 |
| 523.1-M | `523x1m1.pdf` | 1 |
| 523.2-M | `523x2m1.pdf` | 1 |
| 524.1-B | `524x1b1.pdf` | 1 |
| 524.2-B | `524x2b1.pdf` | 1 |
| 524.3-B | `524x3b1.pdf` | 1 |
| 524.4-B | `524x4b1e1.pdf` | 1 |
| 529.0-G | `529x0g1.pdf` | 1 |
| 540.0-G | `540x0g1.pdf` | 1 |
| 551.1-O | `551x1o2e2.pdf` | 3 |
| 610.0-G | `610x0g5.pdf` | 1 |
| 611.0-Y | `611x0y1s.pdf` | 1 |
| 620.0-B | `620x0b2.pdf` | 1 |
| 621.0-G | `621x0g1.pdf` | 1 |
| 622.0-B | `622x0b1.pdf` | 1 |
| 630.0-B | `630x0b1.pdf` | 1 |
| 631.0-G | `631x0g2.pdf` | 1 |
| 632.0-B | `632x0b1.pdf` | 1 |
| 641.0-B | `641x0b2.pdf` | 2 |
| 641.0-G | `641x0g2.pdf` | 1 |
| 642.1-G | `642x1g1s.pdf` | 1 |
| 643.0-B | `643x0b1.pdf` | 1 |
| 644.0-B | `644x0b3.pdf` | 3 |
| 645.0-G | `645x0g1.pdf` | 1 |
| 646.0-G | `646x0g1.pdf` | 1 |
| 647.1-B | `647x1b1.pdf` | 1 |
| 647.2-B | `647x2b1.pdf` | 1 |
| 647.3-B | `647x3b1.pdf` | 1 |
| 647.4-O | `647x4o1.pdf` | 1 |
| 650.0-B | `650x0b1s.pdf` | 2 |
| 650.0-M | `650x0m3.pdf` | 3 |
| 651.0-M | `651x0m1.pdf` | 1 |
| 651.1-B | `651x1b1.pdf` | 1 |
| 651.2-G | `651x2g1.pdf` | 1 |
| 652.0-M | `652x0m2.pdf` | 2 |
| 652.1-M | `652x1m3.pdf` | 3 |
| 653.0-M | `653x0m1.pdf` | 1 |
| 660.0-B | `660x0b2.pdf` | 2 |
| 660.0-G | `660x0g1s.pdf` | 1 |
| 660.1-G | `660x1g2.pdf` | 2 |
| 660.2-G | `660x2g2.pdf` | 1 |
| 661.0-B | `661x0b1.pdf` | 1 |
| 700.0-G | `700x0g3.pdf` | 1 |
| 700.1-G | `700x1g1.pdf` | 1 |
| 701.0-B | `701x0b3s.pdf` | 2 |
| 702.1-B | `702x1b1c2.pdf` | 3 |
| 704.0-B | `704x0b1s.pdf` | 1 |
| 705.1-B | `705x1b1s.pdf` | 1 |
| 705.2-B | `705x2b1s.pdf` | 1 |
| 705.3-B | `705x3b1s.pdf` | 1 |
| 705.4-B | `705x4b1s.pdf` | 1 |
| 706.1-G | `706x1g2s.pdf` | 2 |
| 706.2-G | `706x2g2.pdf` | 2 |
| 713.0-B | `713x0b1s.pdf` | 1 |
| 713.5-B | `713x5b1sc1.pdf` | 2 |
| 714.0-B | `714x0b2.pdf` | 3 |
| 717.0-B | `717x0b1s.pdf` | 1 |
| 720.1-G | `720x1g4.pdf` | 3 |
| 720.2-G | `720x2g4.pdf` | 3 |
| 720.3-G | `720x3g1.pdf` | 1 |
| 720.4-Y | `720x4y1.pdf` | 1 |
| 720.5-Y | `720x5y1.pdf` | 1 |
| 720.6-Y | `720x6y1.pdf` | 1 |
| 727.0-B | `727x0b5e1.pdf` | 5 |
| 730.0-G | `730x0g1s.pdf` | 1 |
| 730.1-G | `730x1g1.pdf` | 1 |
| 730.2-G | `730x2g1.pdf` | 1 |
| 732.0-B | `732x0b3e1s.pdf` | 4 |
| 732.1-B | `732x1b3e1.pdf` | 2 |
| 732.5-O | `732x5o1s.pdf` | 1 |
| 733.0-O | `733x0o1s.pdf` | 1 |
| 733.5-O | `733x5o1s.pdf` | 1 |
| 734.0-G | `734x0g1e1.pdf` | 1 |
| 734.2-B | `734x2b1.pdf` | 1 |
| 734.3-B | `734x3b1.pdf` | 1 |
| 735.0-G | `735x0g1.pdf` | 1 |
| 735.1-B | `735x1b1.pdf` | 1 |
| 740.0-G | `740x0g1e1s.pdf` | 1 |
| 766.1-B | `766x1b3.pdf` | 3 |
| 766.2-B | `766x2b1.pdf` | 1 |
| 850.0-G | `850x0g2.pdf` | 2 |
| 851.0-M | `851x0m1.pdf` | 1 |
| 852.0-M | `852x0m1.pdf` | 1 |
| 853.0-M | `853x0m1.pdf` | 1 |
| 854.0-M | `854x0m1.pdf` | 1 |
| 855.0-M | `855x0m1.pdf` | 1 |
| 870.0-G | `870x0g1.pdf` | 1 |
| 870.10-Y | `870x10y1.pdf` | 1 |
| 871.0-M | `871x0m1s.pdf` | 1 |
| 871.1-M | `871x1m1s.pdf` | 1 |
| 871.2-M | `871x2m1s.pdf` | 1 |
| 871.3-M | `871x3m1s.pdf` | 1 |
| 872.0-M | `872x0m1s.pdf` | 1 |
| 873.0-M | `873x0m1s.pdf` | 1 |
| 875.0-M | `875x0m1s.pdf` | 1 |
| 876.0-B | `876x0b1.pdf` | 1 |
| 876.1-M | `876x1m1.pdf` | 1 |
| 880.0-G | `880x0g3.pdf` | 3 |
| 881.0-M | `881x0m1.pdf` | 1 |
| 881.1-B | `881x1b1.pdf` | 1 |
| 882.0-M | `882x0m1.pdf` | 1 |
| 883.0-B | `883x0b2.pdf` | 2 |
| 901.0-G | `901x0g1.pdf` | 1 |
| 901.1-M | `901x1m1.pdf` | 1 |
| 901.3-M | `901x3m1e1.pdf` | 1 |
| 901.31-Y | `901x31y1.pdf` | 1 |
| 902.0-G | `902x0g1.pdf` | 1 |
| 902.1-B | `902x1b1c1.pdf` | 2 |
| 902.2-B | `902x2b1.pdf` | 1 |
| 902.13-M | `902x13m1e1c1.pdf` | 2 |
| 910.0-G | `910x0g2s.pdf` | 1 |
| 910.0-Y | `910x0y1s.pdf` | 1 |
| 910.2-G | `910x2g1.pdf` | 1 |
| 910.3-G | `910x3g3.pdf` | 2 |
| 910.4-B | `910x4b2e1s.pdf` | 2 |
| 910.11-B | `910x11b1s.pdf` | 1 |
| 910.14-G | `910x14g1s.pdf` | 1 |
| 911.1-B | `911x1b5e1.pdf` | 5 |
| 911.1-R | `911x1r1x7.pdf` | 1 |
| 911.2-B | `911x2b4e1.pdf` | 4 |
| 911.2-R | `911x2r1x7.pdf` | 1 |
| 911.5-B | `911x5b4e1.pdf` | 4 |
| 912.1-B | `912x1b5e1.pdf` | 6 |
| 912.1-R | `912X1R1.99h.pdf` | 1 |
| 912.3-B | `912x3b3s.pdf` | 3 |
| 912.11-O | `912x11o1.pdf` | 1 |
| 913.1-B | `913x1b2.pdf` | 2 |
| 914.0-M | `914x0m2c1.pdf` | 3 |
| 914.1-G | `914x1g1.pdf` | 1 |
| 914.2-G | `914x2g2.pdf` | 2 |
| 915.1-M | `915x1m2.pdf` | 2 |
| 915.2-M | `915x2m2.pdf` | 2 |
| 915.5-M | `915x5m2.pdf` | 2 |
| 916.1-M | `916x1m2.pdf` | 2 |
| 916.3-M | `916x3m2.pdf` | 2 |
| 920.0-G | `920x0g1.pdf` | 1 |
| 921.1-B | `921x1b2e1.pdf` | 2 |
| 921.2-M | `921x2m1e1c1.pdf` | 2 |
| 922.1-B | `922x1b2.pdf` | 2 |
| 922.2-B | `922x2b2.pdf` | 2 |
| 922.3-B | `922x3b1.pdf` | 1 |
| 922.27-O | `922x27o1.pdf` | 1 |
| 927.1-B | `927x1b1e1.pdf` | 1 |

## Revision history

| Date | Change | Summary |
|---|---|---|
| 2026-11-09 | major | Audited all 496 files; added 245 family summaries and 255 series; corrected filename identities; documented review limits |
