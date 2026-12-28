//! Synthetic CCSDS 502.0-B-3 §3.2.4 data. No physical error model is implied.
use stkcraft_formats::{ccsds, ndm_xml};

const BASE: &str = "CCSDS_OPM_VERS = 3.0
CREATION_DATE = 2020-01-02T00:00:00Z
ORIGINATOR = LOCAL
OBJECT_NAME = TEST
OBJECT_ID = 2020-001A
CENTER_NAME = EARTH
REF_FRAME = ICRF
TIME_SYSTEM = UTC
EPOCH = 2020-01-02T00:00:00Z
X = 1
Y = 2
Z = 3
VX = 4
VY = 5
VZ = 6
";

fn entries() -> Vec<(String, String)> {
    let axes = ["X", "Y", "Z", "X_DOT", "Y_DOT", "Z_DOT"];
    let mut fields = Vec::new();
    for (i, row) in axes.iter().enumerate() {
        for (j, col) in axes[..=i].iter().enumerate() {
            let value = if i == j { "1" } else { "0" };
            fields.push((format!("C{row}_{col}"), value.to_owned()));
        }
    }
    fields
}

fn kvn() -> String {
    let mut text = BASE.replace("VX =", "X_DOT =").replace("VY =", "Y_DOT =").replace("VZ =", "Z_DOT =");
    text.push_str("COV_REF_FRAME = RTN\n");
    for (name, value) in entries() {
        text.push_str(&format!("{name} = {value}\n"));
    }
    text
}

#[test]
fn opm_retains_reference_epoch_separately_from_state_epoch() {
    let source = kvn().replace("REF_FRAME = ICRF", "REF_FRAME = ICRF\nREF_FRAME_EPOCH = 2019-12-31T23:59:59Z");
    let kv = ccsds::parse_opm(&source).unwrap();
    let xml = ndm_xml::write_opm_xml(&ccsds::parse_opm(&kvn()).unwrap())
        .replace("</REF_FRAME>", "</REF_FRAME>\n<REF_FRAME_EPOCH>2019-12-31T23:59:59Z</REF_FRAME_EPOCH>");
    let parsed = ndm_xml::parse_opm_xml(&xml).unwrap();
    assert_eq!(parsed, kv);
    assert_eq!(parsed.state.epoch, "2020-01-02T00:00:00Z");
    assert_eq!(ndm_xml::parse_opm_xml(&ndm_xml::write_opm_xml(&kv)).unwrap(), kv);
    let out = ccsds::write_opm(&parsed);
    assert!(out.find("REF_FRAME_EPOCH").unwrap() < out.find("TIME_SYSTEM").unwrap());
    assert_eq!(ccsds::parse_opm(&out).unwrap(), parsed);
    assert!(ndm_xml::parse_opm_xml(&xml.replace("<REF_FRAME_EPOCH>", "<REF_FRAME_EPOCH units=\"km\">")).is_err());
    assert!(ndm_xml::parse_opm_xml(&xml.replace("<REF_FRAME>", "<REF_FRAME units=\"m\">")).is_err());
}

#[test]
fn missing_is_never_zero_and_an_absent_block_stays_absent() {
    let none = ccsds::parse_opm(BASE).unwrap();
    assert!(none.covariance.is_none());
    assert_eq!(none.covariance_frame(), None);
    let empty = ndm_xml::write_opm_xml(&none);
    assert!(ndm_xml::parse_opm_xml(&empty).unwrap().covariance.is_none());
    assert!(ccsds::parse_opm(&format!("{BASE}CX_X = 0\n")).is_err());
    assert!(ccsds::parse_opm(&format!("{BASE}COV_REF_FRAME = RTN\n")).is_err());
    for block in ["<covarianceMatrix/>", "<covarianceMatrix><CX_X>0</CX_X></covarianceMatrix>"] {
        assert!(ndm_xml::parse_opm_xml(&empty.replace("</data>", &format!("{block}</data>"))).is_err());
    }
    let whole = kvn();
    let xml = ndm_xml::write_opm_xml(&ccsds::parse_opm(&whole).unwrap());
    for (name, v) in entries() {
        let line = format!("{name} = {v}\n");
        let xml_line = xml.lines().find(|line| line.contains(&format!("<{name}>"))).unwrap();
        assert!(ccsds::parse_opm(&whole.replace(&line, "")).is_err(), "{name}");
        assert!(ndm_xml::parse_opm_xml(&xml.replace(xml_line, "")).is_err(), "{name}");
        assert!(ccsds::parse_opm(&format!("{whole}{line}")).is_err());
        assert!(ndm_xml::parse_opm_xml(&xml.replace(xml_line, &xml_line.repeat(2))).is_err());
    }
}

#[test]
fn state_and_covariance_keep_their_own_frames_and_units() {
    let text = kvn()
        .replace("X_DOT = 4", "X_DOT = 4 [km/s]")
        .replace("CX_X = 1", "CX_X = 1 [km**2]")
        .replace("CX_DOT_Y = 0", "CX_DOT_Y = 0 [km**2/s]")
        .replace("CZ_DOT_Z_DOT = 1", "CZ_DOT_Z_DOT = 1 [km**2/s**2]");
    let source = ccsds::parse_opm(&text).unwrap();
    assert_eq!(source.state.velocity, [4., 5., 6.]);
    assert_eq!(source.ref_frame, "ICRF");
    assert_eq!(source.covariance_frame(), Some("RTN"));
    let inherited = ccsds::parse_opm(&text.replace("COV_REF_FRAME = RTN\n", "")).unwrap();
    assert_eq!(inherited.covariance_frame(), Some("ICRF"));
    let mut ambiguous = source.clone();
    ambiguous.extra.extend(source.extra.clone());
    assert_eq!(ambiguous.covariance_frame(), None);
    assert!(source.extra.iter().any(|e| e.key == "COV_REF_FRAME" && e.value == "RTN"));
    let xml = ndm_xml::write_opm_xml(&source);
    assert!(xml.contains("<COV_REF_FRAME>RTN</COV_REF_FRAME>"));
    let reread = ndm_xml::parse_opm_xml(&xml.replace("<CX_X>", "<CX_X units=\"km**2\">")).unwrap();
    assert_eq!(reread, source);
    let out = ccsds::write_opm(&reread);
    assert!(out.find("COV_REF_FRAME").unwrap() < out.find("CX_X").unwrap());
    assert_eq!(ccsds::parse_opm(&out).unwrap(), source);
    for (good, bad) in [("km**2/s**2", "km**2/s"), ("km**2/s]", "m**2/s]"), ("km/s]", "m/s]"), ("km**2]", "km]")] {
        assert!(ccsds::parse_opm(&text.replace(good, bad)).is_err());
    }
    for name in ["CX_X", "CX_DOT_Y", "CZ_DOT_Z_DOT", "X_DOT"] {
        assert!(ndm_xml::parse_opm_xml(&xml.replace(&format!("<{name}>"), &format!("<{name} units=\"m\">"))).is_err());
    }
}

#[test]
fn legacy_aliases_are_read_only_and_conflicts_are_rejected() {
    let text = kvn();
    let legacy = text.replace("X_DOT", "VX").replace("Y_DOT", "VY").replace("Z_DOT", "VZ");
    let opm = ccsds::parse_opm(&legacy).unwrap();
    let xml = ndm_xml::write_opm_xml(&opm);
    assert!(xml.contains("<CZ_DOT_Z_DOT>") && xml.contains("<X_DOT>"));
    assert_eq!(ndm_xml::parse_opm_xml(&xml.replace("X_DOT", "VX").replace("Y_DOT", "VY").replace("Z_DOT", "VZ")).unwrap(), opm);
    assert_eq!(ccsds::parse_opm(&text).unwrap(), opm);
    assert!(ccsds::write_opm(&opm).contains("CZ_DOT_Z_DOT = "));
    for extra in ["VX = 4", "CVZ_VZ = 1", "COV_REF_FRAME = ICRF"] {
        assert!(ccsds::parse_opm(&format!("{text}{extra}\n")).is_err());
    }
    for (end, extra) in [
        ("</stateVector>", "<VX>4</VX>"),
        ("</covarianceMatrix>", "<CVZ_VZ>1</CVZ_VZ>"),
        ("</data>", "<covarianceMatrix/>"),
        ("</metadata>", "<REF_FRAME>RTN</REF_FRAME>"),
        ("</covarianceMatrix>", "<COV_REF_FRAME>ICRF</COV_REF_FRAME>"),
    ] {
        assert!(ndm_xml::parse_opm_xml(&xml.replace(end, &format!("{extra}{end}"))).is_err());
    }
}

#[test]
fn reject_wrong_order_negative_variance_and_decimal_underflow() {
    let text = kvn();
    let xml = ndm_xml::write_opm_xml(&ccsds::parse_opm(&text).unwrap());
    for bad in ["-1", "NaN", "1e-400", "1e99"] {
        assert!(ccsds::parse_opm(&text.replace("CX_X = 1", &format!("CX_X = {bad}"))).is_err());
        assert!(ndm_xml::parse_opm_xml(&xml.replace("<CX_X>1</CX_X>", &format!("<CX_X>{bad}</CX_X>"))).is_err());
    }
    assert!(ccsds::parse_opm(&text.replace("X_DOT = 4", "X_DOT = -1e-400")).is_err());
    assert!(ndm_xml::parse_opm_xml(&xml.replace("<X_DOT>4</X_DOT>", "<X_DOT>-1e-400</X_DOT>")).is_err());
    assert!(ccsds::parse_opm(&text.replace("CX_X = 1\nCY_X = 0", "CY_X = 0\nCX_X = 1")).is_err());
    assert!(ndm_xml::parse_opm_xml(&xml.replace("CX_X", "TEMP").replace("CY_X", "CX_X").replace("TEMP", "CY_X")).is_err());
}

#[test]
fn explicit_zero_and_smallest_subnormal_survive_both_formats() {
    let text = kvn().replace("CY_X = 0", "CY_X = -5e-324").replace("CZ_X = 0", "CZ_X = 0e-500");
    let opm = ccsds::parse_opm(&text).unwrap();
    let matrix = &opm.covariance.as_ref().unwrap().matrix;
    assert_eq!(matrix[0][1].to_bits(), (-f64::from_bits(1)).to_bits());
    assert_eq!(matrix[2][0], 0.);
    let xml = ndm_xml::write_opm_xml(&opm);
    let back = ndm_xml::parse_opm_xml(&xml).unwrap();
    assert_eq!(back, opm);
    assert_eq!(ccsds::parse_opm(&ccsds::write_opm(&back)).unwrap(), opm);
    assert!(ndm_xml::parse_opm_xml(&xml.replace("<REF_FRAME>ICRF", "<REF_FRAME>ICRF\nY = 1")).is_err());
    assert!(ndm_xml::parse_opm_xml(&xml.replace("<COV_REF_FRAME>RTN", "<COV_REF_FRAME>RTN\nX = 1")).is_err());
    assert!(ndm_xml::parse_opm_xml(&xml.replace("<CX_X>1", "<CX_X><COMMENT>2</COMMENT>1")).is_err());
    assert!(ndm_xml::parse_opm_xml(&xml.replace("<CX_X>1", "<CX_X units=\"km**2\">1")).is_ok());
    assert!(ndm_xml::parse_opm_xml(&xml.replace("<COV_REF_FRAME>", "<COV_REF_FRAME units=\"m\">")).is_err());
}

#[test]
fn diagnostics_report_structure_and_failures_without_observations_or_labels() {
    #[derive(Default)]
    struct Capture(std::sync::Mutex<Vec<stkcraft_trace::Value>>);
    impl stkcraft_trace::Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _: &'static str, fields: stkcraft_trace::Value) {
            self.0.lock().unwrap().push(fields);
        }
    }
    let capture = std::sync::Arc::new(Capture::default());
    let text = kvn().replace("RTN", "PRIVATE_LABEL").replace("X = 1\nY = 2", "X = 7896.25\nY = 2");
    let mut good = ccsds::parse_opm(&text).unwrap();
    let xml = ndm_xml::write_opm_xml(&good);
    for input in [text.replace("7896.25", "1e-500"), text.replace("Y = 2\n", ""), format!("{BASE}CX_X = 0\n"), text] {
        let _guard = stkcraft_trace::install(capture.clone());
        let _ = ccsds::parse_opm(&input);
    }
    for input in [xml.replace("<Y>2", "<Y>NaN"), xml.replace("</metadata>", "<REF_FRAME>ICRF</REF_FRAME></metadata>"), xml] {
        let _guard = stkcraft_trace::install(capture.clone());
        let _ = ndm_xml::parse_opm_xml(&input);
    }
    {
        let _guard = stkcraft_trace::install(capture.clone());
        assert_eq!(good.covariance_frame(), Some("PRIVATE_LABEL"));
        good.extra.extend(good.extra.clone());
        assert_eq!(good.covariance_frame(), None);
    }
    let records = capture.0.lock().unwrap();
    for function in [
        "ccsds::parse_opm",
        "ndm_xml::parse_opm_xml",
        "ndm_xml::opm_container",
        "ndm_xml::opm_fields",
        "ccsds::orbital_number",
        "ccsds::opm::Numbers::state",
        "ccsds::opm::Numbers::record",
        "ccsds::opm::Numbers::covariance",
        "ccsds::Opm::covariance_frame",
    ] {
        let mut seen = [false; 2];
        for row in records.iter().filter(|r| r["function"] == format!("formats::{function}")) {
            let err = row.get("error_class").or_else(|| row.get("error")).unwrap();
            seen[usize::from(!err.is_null() && err != false)] = true;
        }
        assert_eq!(seen, [true, true], "{function}");
    }
    assert!(records.iter().any(|r| r["function"] == "formats::ccsds::opm::canonical" && r["output"]["legacy_alias"] == true));
    let out = format!("{records:?}");
    for secret in ["PRIVATE_LABEL", "7896.25", "2020-001A", "1e-500"] {
        assert!(!out.contains(secret));
    }
}
