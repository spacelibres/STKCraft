#![allow(clippy::unwrap_used)]

use super::*;
use crate::ccsds::ExtraField;
use crate::ndm_xml::{MAX_XML_BYTES, MAX_XML_DEPTH, MAX_XML_ELEMENTS};

// Synthetic data with day-of-year and calendar dates. These numbers are not an orbit oracle.
const SINGLE: &str = r#"<oem id="CCSDS_OEM_VERS" version="2.0">
<header><CREATION_DATE>2026-121T01:00:00Z</CREATION_DATE><ORIGINATOR>LAB &amp; TEST</ORIGINATOR></header>
<body><segment>
<metadata>
 <OBJECT_NAME>PRIVATE-SAT</OBJECT_NAME><OBJECT_ID>2025-123AA</OBJECT_ID>
 <CENTER_NAME>EARTH</CENTER_NAME><REF_FRAME>EME2000</REF_FRAME><TIME_SYSTEM>UTC</TIME_SYSTEM>
 <START_TIME>2026-121T00:00:00Z</START_TIME><STOP_TIME>2026-121T00:01:00Z</STOP_TIME>
</metadata>
<data><COMMENT>free text</COMMENT>
 <stateVector><EPOCH>2026-121T00:00:00Z</EPOCH>
  <X units="km">7000</X><Y>0</Y><Z>-3.5e-1</Z><X_DOT>0</X_DOT><Y_DOT units="km/s">7.5</Y_DOT><Z_DOT>0</Z_DOT>
 </stateVector>
 <stateVector><EPOCH>2026-05-01T00:01:00Z</EPOCH>
  <X>6999</X><Y>450</Y><Z>-1</Z><X_DOT>-0.1</X_DOT><Y_DOT>7</Y_DOT><Z_DOT>-0.01</Z_DOT>
  <X_DDOT units="km/s**2">-8e-3</X_DDOT><Y_DDOT>0</Y_DDOT><Z_DDOT>1e-9</Z_DDOT>
 </stateVector>
</data></segment></body></oem>"#;

const INTERPOLATION: &str = "<INTERPOLATION>HERMITE</INTERPOLATION><INTERPOLATION_DEGREE>3</INTERPOLATION_DEGREE>";

fn multi() -> String {
    let (_, rest) = SINGLE.split_once("<body>").unwrap();
    let (segment, _) = rest.split_once("</body>").unwrap();
    SINGLE
        .replace("2.0\"", "3.0\"")
        .replace("<CREATION_DATE>", "<CLASSIFICATION>OPEN</CLASSIFICATION><CREATION_DATE>")
        .replace("</header>", "<MESSAGE_ID>MSG-1</MESSAGE_ID></header>")
        .replace("</body>", &format!("{}</body>", segment.replace("121T", "122T").replace("05-01T", "05-02T")))
        .replacen(
            "<STOP_TIME>",
            "<USEABLE_START_TIME>2026-121T00:00:10Z</USEABLE_START_TIME><USEABLE_STOP_TIME>2026-121T00:00:50Z</USEABLE_STOP_TIME><STOP_TIME>",
            1,
        )
        .replacen("</metadata>", &format!("{INTERPOLATION}</metadata>"), 1)
}

#[test]
fn both_roots_two_versions_and_optional_fields_round_trip() {
    for xml in [SINGLE.to_owned(), multi()] {
        let wrapped = format!("\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<ndm>{xml}</ndm>");
        let oem = parse_oem_xml(&xml).unwrap();
        assert_eq!(parse_oem_xml(&wrapped).unwrap(), oem);
        assert_eq!(oem.originator, "LAB & TEST");
        let first = &oem.segments[0];
        assert_eq!(first.states[0].position, [7000.0, 0.0, -0.35]);
        assert_eq!(first.states[1].velocity, [-0.1, 7.0, -0.01]);
        assert_eq!(first.accelerations, [None, Some([-0.008, 0.0, 1e-9])]);
        if xml == SINGLE {
            assert_eq!(oem.version, "2.0");
            assert_eq!(first.interpolation, None);
            assert_eq!(first.interpolation_degree, None);
        } else {
            assert_eq!(oem.version, "3.0");
            assert_eq!(oem.segments.len(), 2);
            assert_eq!(first.interpolation.as_deref(), Some("HERMITE"));
            assert_eq!(first.interpolation_degree, Some(3));
            assert_eq!(first.useable_start_time.as_deref(), Some("2026-121T00:00:10Z"));
            assert_eq!(first.useable_stop_time.as_deref(), Some("2026-121T00:00:50Z"));
            assert_eq!(oem.extra[0].value, "OPEN");
            assert_eq!(oem.extra[1].value, "MSG-1");
        }
        let out = write_oem_xml(&oem).unwrap();
        assert!(out.contains(r#"<X_DDOT units="km/s**2">"#));
        assert!(out.contains("LAB &amp; TEST"));
        assert_eq!(out, write_oem_xml(&oem).unwrap());
        assert_eq!(parse_oem_xml(&out).unwrap(), oem);
        let kvn = crate::ccsds::write_oem(&oem);
        assert_eq!(crate::ccsds::parse_oem(&kvn).unwrap(), oem);
    }
}

#[test]
fn structure_case_namespaces_and_units_are_exact() {
    for (from, to) in [
        ("<oem ", "<oem xmlns='urn:other' "),
        ("<oem ", "<s:oem "),
        ("</oem>", "</x:oem>"),
        ("<X units", "<X bogus:units"),
        ("<Y>", "<y>"),
        ("<Y>", "<Y a='1'>"),
        ("<Y>", "<Y>2</Y><Y>"),
        ("<Y>", "<Y><COMMENT/>"),
        ("<metadata>", "<metadata>extra"),
        ("<metadata>", "<metadata><unknown/>"),
        ("<header>", "<header/><header>"),
        ("<body>", "<body foo='x'>"),
        ("<OBJECT_NAME>", "<OBJECT_NAME units='km'>"),
        ("<COMMENT>", "<COMMENT><bad/>"),
        ("<Z_DOT>0</Z_DOT>", ""),
        ("<Y_DDOT>0</Y_DDOT>", ""),
        ("<Y>0</Y><Z>-3.5e-1</Z>", "<Z>0</Z><Y>0</Y>"),
        ("units=\"km\"", "units='km' units='km'"),
        ("units=\"km\"", "units='m'"),
        ("units=\"km/s\"", "units='KM/s'"),
        ("units=\"km/s**2\"", "units='km/s^2'"),
        ("7000", "NaN"),
        ("7000", "1e22"),
        ("7000", "-1e-9999"),
        ("version=\"2.0\"", ""),
        ("version=\"2.0\"", "version='4.0'"),
        (" version=\"2.0\"", "version='2.0'"),
        ("CCSDS_OEM_VERS", "CCSDS_OMM_VERS"),
    ] {
        assert!(parse_oem_xml(&SINGLE.replacen(from, to, 1)).is_err(), "{from} -> {to}");
    }
    assert!(parse_oem_xml(&format!("<ndm>{SINGLE}{SINGLE}</ndm>")).is_err());
    assert!(parse_oem_xml(&format!("<ndm><omm/>{SINGLE}</ndm>")).is_err());
    assert!(matches!(parse_oem_xml(&SINGLE.replace("</header>", "<MESSAGE_ID>MSG-2</MESSAGE_ID></header>")), Err(FormatError::Unsupported(_))));
    assert!(matches!(parse_oem_xml(&SINGLE.replace("</data>", "<covarianceMatrix/></data>")), Err(FormatError::Unsupported(_))));
    assert!(matches!(
        parse_oem_xml(&SINGLE.replace("<TIME_SYSTEM>", "<REF_FRAME_EPOCH>2026-121T01:00:00Z</REF_FRAME_EPOCH><TIME_SYSTEM>")),
        Err(FormatError::Unsupported(_))
    ));
}

#[test]
fn bad_epochs_identity_interpolation_and_bounds_are_rejected() {
    for (from, to) in [
        ("2026-121T01", "2026-366T01"),
        ("2026-05-01T00:01:00Z", "2026-121T00:00:00Z"),
        ("2026-05-01T00:01:00Z", "2026-121T00:01:00.01Z"),
        ("2026-05-01T00:01:00Z", "2026-121T00:01:60Z"),
        ("<OBJECT_ID>2025-123AA</OBJECT_ID>", ""),
        ("2025-123AA", " "),
        ("UTC", "TCB"),
        ("UTC", "LOCAL"),
        ("</metadata>", "<INTERPOLATION>LINEAR</INTERPOLATION></metadata>"),
        ("</metadata>", "<INTERPOLATION_DEGREE>1</INTERPOLATION_DEGREE></metadata>"),
    ] {
        assert!(parse_oem_xml(&SINGLE.replacen(from, to, 1)).is_err(), "{from} -> {to}");
    }
    for (from, to) in
        [("PRIVATE-SAT", "ANOTHER"), ("2025-123AA", "B"), ("UTC", "TAI"), ("2026-121T00:00:50Z", "2026-121T00:00:02Z"), ("DEGREE>3", "DEGREE>0")]
    {
        assert!(parse_oem_xml(&multi().replacen(from, to, 1)).is_err(), "{from} -> {to}");
    }
    let overlap = multi().replace("2026-122T", "2026-121T").replace("2026-05-02T", "2026-05-01T");
    assert!(parse_oem_xml(&overlap).is_err());
}

#[test]
fn hostile_markup_and_size_are_bounded() {
    for prefix in ["<!DOCTYPE oem>", "<?xml-stylesheet href='remote'?>", "<?xml version='1.0' encoding='UTF-16'?>", "<?xml version='1.1'?>"] {
        assert!(parse_oem_xml(&format!("{prefix}{SINGLE}")).is_err());
    }
    for entity in ["&unknown;", "&#x00;", "&#11;", "\u{01}", "]]>", "<?remote?>"] {
        assert!(parse_oem_xml(&SINGLE.replace("PRIVATE-SAT", entity)).is_err());
    }
    assert!(matches!(parse_oem_xml(&" ".repeat(MAX_XML_BYTES + 1)), Err(FormatError::TooLarge)));
    assert!(parse_oem_xml(&"<a>".repeat(MAX_XML_DEPTH + 1)).is_err());
    assert!(parse_oem_xml(&format!("<ndm>{SINGLE}{}</ndm>", "<a/>".repeat(MAX_XML_ELEMENTS))).is_err());
    let source = SINGLE.replace("PRIVATE-SAT", "&PRIVATE-ENTITY;");
    assert!(!parse_oem_xml(&source).unwrap_err().to_string().contains("PRIVATE-ENTITY"));
    assert!(parse_oem_xml(&SINGLE.replace("<Y>", "<Y\u{A0}>")).is_err());
    assert!(parse_oem_xml(&SINGLE.replace("<data>", "<data>\u{A0}")).is_err());
    assert!(matches!(parse_oem_xml(&SINGLE.replace("PRIVATE-SAT", &"S".repeat(MAX_TEXT + 1))), Err(FormatError::Limit(_))));
    let excess = SINGLE.replace("</body>", &format!("{}</body>", "<segment/>".repeat(MAX_OEM_SEGMENTS)));
    assert!(matches!(parse_oem_xml(&excess), Err(FormatError::Limit(_))));
}

#[test]
fn writer_refuses_values_it_cannot_represent() {
    let valid = parse_oem_xml(SINGLE).unwrap();
    let bad = |edit: fn(&mut Oem)| {
        let mut copy = valid.clone();
        edit(&mut copy);
        assert!(write_oem_xml(&copy).is_err());
    };
    bad(|oem| oem.segments[0].object_id = None);
    bad(|oem| oem.segments[0].object_name.push('\0'));
    bad(|oem| oem.originator.push('\n'));
    bad(|oem| oem.originator = "O".repeat(MAX_TEXT + 1));
    bad(|oem| oem.version = "2.0\" bad=\"".into());
    bad(|oem| oem.segments[0].accelerations.clear());
    bad(|oem| oem.segments[0].states[0].position[1] = f64::INFINITY);
    bad(|oem| oem.segments[0].states[0].epoch = "ignored".into());
    bad(|oem| oem.extra.push(ExtraField { key: "OTHER".into(), value: "VALUE".into() }));
    bad(|oem| oem.segments[0].extra.push(ExtraField { key: "OTHER".into(), value: "VALUE".into() }));
    bad(|oem| oem.segments.clear());
}

#[test]
fn xml_traces_record_shape_and_failures_without_input_text() {
    use std::sync::{Arc, Mutex};
    use stkcraft_trace::{Sink, Value};

    #[derive(Default)]
    struct Capture(Mutex<Vec<Value>>);
    impl Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _event: &'static str, fields: Value) {
            self.0.lock().unwrap().push(fields);
        }
    }
    let sink = Arc::new(Capture::default());
    {
        let _guard = stkcraft_trace::install(sink.clone());
        assert!(super::super::parse_document("  <ndm/>").is_ok());
        assert!(super::super::parse_document("<").is_err());
        assert!(parse_oem_xml("<PRIVATE:oem/>").is_err());
        assert!(parse_oem_xml("<oem/>").is_err());
        assert!(parse_oem_xml(&SINGLE.replace("UTC", "PRIVATE")).is_err());
        let mut oem = parse_oem_xml(SINGLE).unwrap();
        assert!(write_oem_xml(&oem).is_ok());
        oem.segments[0].ref_frame = "PRIVATE".into();
        oem.segments[0].time_system = "PRIVATE".into();
        oem.version = "PRIVATE".into();
        assert!(write_oem_xml(&oem).is_err());
    }
    let records = sink.0.lock().unwrap();
    for suffix in
        ["parse_document", "XmlParser::read_name", "oem::document", "oem::check_shape", "oem::read_segment", "parse_oem_xml", "write_oem_xml"]
    {
        let name = format!("formats::ndm_xml::{suffix}");
        let select = |ok| records.iter().any(|record| record["function"] == name && record["error_class"].is_null() == ok);
        assert!(select(true) && select(false), "expected both paths for {name}");
    }
    assert!(records.iter().any(|r| r["function"] == "formats::ndm_xml::XmlParser::new" && r["input"]["unqualified"] == true));
    assert!(records.iter().any(|r| r["function"] == "formats::ndm_xml::XmlParser::skip_whitespace" && r["output"]["byte_offset"] == 2));
    assert!(records.iter().any(|r| r["function"] == "formats::ndm_xml::parse_oem_xml" && r["output"]["states"] == 2));
    assert!(records.iter().any(|r| r["function"] == "formats::ndm_xml::write_oem_xml" && r["input"]["first_time_system"] == "UTC"));
    assert!(records.iter().any(|r| r["function"] == "formats::ndm_xml::oem::read_segment" && r["output"]["frame"] == "EME2000"));
    assert!(records.iter().all(|r| !r.to_string().contains("PRIVATE") && !r.to_string().contains("LAB")));
}
