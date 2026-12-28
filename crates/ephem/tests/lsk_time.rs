#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "../../../tests/support/naif.rs"]
mod naif_test_data;
use sha2::{Digest, Sha256};
use stkcraft_ephem::spice::Lsk;
use stkcraft_time::Epoch;

#[test]
fn lsk_reads_both_mean_anomaly_terms_and_the_complete_leap_table() {
    let text = "KPL/LSK\n\\begindata\nDELTET/DELTA_T_A = 32.184\nDELTET/K = 1.657D-3\nDELTET/EB = 1.671D-2\nDELTET/M = ( 6.239996D0 1.99096871D-7 )\nDELTET/DELTA_AT = ( 10 @1972-JAN-1 11 @1972-JUL-1 )\n";
    let kernel = Lsk::parse(text).unwrap();
    assert_eq!(kernel.leap_seconds().len(), 2);
    assert!(!kernel.matches_utc_policy());
    assert_eq!(kernel.leap_seconds()[0].tai_minus_utc, 10);
    assert_eq!(kernel.leap_seconds()[1].effective_utc_unix, 78_796_800);
    let j2000_tt = Epoch::from_tai_nanoseconds(43_135_816_000_000);
    assert!((kernel.time_model().unwrap().et_from_epoch(j2000_tt).unwrap() - (-0.00007273677621567873)).abs() < 1e-14);
}

#[test]
fn lsk_appends_date_vectors_across_blocks_and_resets_on_replacement() {
    let text = "\\begindata\nDELTET/DELTA_AT += (10, @1972-JAN-01)\n\\begintext\n\
                DELTET/DELTA_AT = (99 @1999-DEC-31)\n\\begindata\nDELTET/DELTA_AT += (11, @1972-jul-1)\n";
    let first = Lsk::parse(text).unwrap();
    assert_eq!(first.leap_seconds().len(), 2);
    assert_eq!(first.leap_seconds()[1].effective_utc_unix, 78_796_800);
    let replaced = Lsk::parse(&format!("{text}DELTET/DELTA_AT = ( 37 @2017-JAN-01 )\n")).unwrap();
    assert_eq!(replaced.leap_seconds().len(), 1);
    assert_eq!(replaced.leap_seconds()[0].tai_minus_utc, 37);
    assert!(!replaced.matches_utc_policy());
}

#[test]
fn lsk_distinguishes_missing_table_from_malformed_date_rows() {
    let header = "\\begindata\nDELTET/DELTA_T_A = 32.184\n";
    assert!(Lsk::parse(header).unwrap().leap_seconds().is_empty());
    for bad in [
        "(10, 11)",
        "((10 @1972-JAN-01))",
        "(10 @1972-JAN-01) (11 @1972-JUL-1)",
        "(10 @1972-JAN-01 11 @1972-JAN-01)",
        "(10 @1972-JUL-01 11 @1972-JAN-01)",
        "(10 @2001-FEB-29)",
        "(10 @2001-APR-31)",
        "(10 @2000-JAN-0)",
        "(10 @2000-JAN-1-12:00)",
        "(10 @2000-01-01)",
        "(10 @00-JAN-1)",
        "(10.5 @2000-JAN-1)",
        "(10 @2000-JAN-01 11)",
    ] {
        assert!(Lsk::parse(&format!("{header}DELTET/DELTA_AT = {bad}\n")).is_err(), "{bad}");
    }
}

#[test]
fn lsk_debug_traces_inputs_and_failures_without_kernel_text() {
    use std::sync::{Arc, Mutex};
    use stkcraft_trace::{Sink, Value};
    #[derive(Default)]
    struct Capture(Mutex<Vec<Value>>);
    impl Sink for Capture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _: &'static str, fields: Value) {
            self.0.lock().unwrap().push(fields);
        }
    }
    let rows = Arc::new(Capture::default());
    let _guard = stkcraft_trace::install(rows.clone());
    for (data, valid) in
        [("(10 @1972-JAN-01)", true), ("(10 @2001-FEB-29)", false), ("(10.00000000000000001 @1972-JAN-01)", false), ("(10 @1972-JAN-01", false)]
    {
        assert_eq!(Lsk::parse(&format!("private-fixture\n\\begindata\nDELTET/DELTA_AT = {data}\n")).is_ok(), valid);
    }
    let captured = rows.0.lock().unwrap();
    for name in [
        "ephem::spice::parse_assignments",
        "ephem::Lsk::parse",
        "time::LskLeap::from_delta_at",
        "time::lsk::effective_midnight",
        "time::lsk::exact_offset",
    ] {
        let mut outcomes = [false; 2];
        for row in captured.iter().filter(|row| row["function"] == name) {
            assert!(row["input"]["bytes"].is_u64());
            let failed = row["error"].as_bool().unwrap_or_else(|| row["error"].is_string());
            outcomes[usize::from(failed)] = true;
        }
        assert_eq!(outcomes, [true, true], "{name}");
    }
    for row in captured.iter() {
        let text = row.to_string();
        assert!(!text.contains("private-fixture") && !text.contains("@1972") && !text.contains("@2001"));
    }
}

#[test]
fn lsk_rejects_invalid_leap_tables_and_incomplete_models() {
    assert!(Lsk::parse("\\begindata\nDELTET/DELTA_AT = ( 10 @1972-JAN-1 12 @1972-JUL-1 )\n").is_err());
    assert!(Lsk::parse("\\begindata\nDELTET/DELTA_AT = ( 10 @1972-FOO-1 )\n").is_err());
    assert!(Lsk::parse("\\begindata\nDELTET/DELTA_T_A = 32.184\n").unwrap().time_model().is_err());
}

#[test]
#[ignore = "requires the externally downloaded NAIF naif0012.tls"]
fn external_naif_lsk_has_expected_complete_content() {
    let (path, digest) = naif_test_data::required("naif0012.tls");
    let text = std::fs::read_to_string(path).unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(text.as_bytes())), digest);
    let kernel = Lsk::parse(&text).unwrap();
    assert_eq!(kernel.leap_seconds().len(), 28);
    assert_eq!(kernel.leap_seconds().last().unwrap().tai_minus_utc, 37);
    assert!(kernel.time_model().is_ok());
    assert!(kernel.matches_utc_policy());
}

#[test]
#[ignore = "requires the externally downloaded NAIF naif0012.tls"]
fn lsk_split_points_match_the_time_provider_and_mission_policy() {
    use stkcraft_modules::time::{Calendar, LeapSecondTable, checked_jdn_to_calendar};
    let (path, digest) = naif_test_data::required("naif0012.tls");
    let raw = std::fs::read_to_string(path).unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(raw.as_bytes())), digest);
    let baseline = Lsk::parse(&raw).unwrap();
    let table = LeapSecondTable::from_lsk(&raw).unwrap();
    let fields: Vec<_> = table
        .entries()
        .iter()
        .map(|row| {
            let (y, m, d) = checked_jdn_to_calendar(row.jdn, Calendar::Gregorian).unwrap();
            let date = stkcraft_time::utc_date(y, m.into(), d.into()).unwrap();
            format!("{} @{}", row.delta_at, date.format("%Y-%b-%d"))
        })
        .collect();
    assert_eq!(fields.len(), 28);
    for split in 1..fields.len() {
        let (a, b) = fields.split_at(split);
        let text = format!(
            "KPL/LSK\n\\begindata\nDELTET/DELTA_T_A={}\nDELTET/K={}\nDELTET/EB={}\nDELTET/M=({} {})\n\
            DELTET/DELTA_AT = ({})\n\\begintext\n\\begindata\nDELTET/DELTA_AT += ({})\n",
            table.delta_t_a,
            table.k,
            table.eb,
            table.m0,
            table.m1,
            a.join("\n"),
            b.join("\n")
        );
        let host = Lsk::parse(&text).unwrap();
        assert_eq!(LeapSecondTable::from_lsk(&text).unwrap().entries(), table.entries());
        assert_eq!(host.leap_seconds(), baseline.leap_seconds());
        assert!(host.matches_utc_policy());
    }
}

// Migration fingerprint measured before replacing the host solver (2b48f57).
// This is a same-platform compatibility check, not a portable libm accuracy test.
#[test]
#[ignore = "requires naif0012.tls, pinned STKCRAFT_IERS_A and the Windows MSVC reference environment"]
fn replay_implicit_et_migration() {
    use std::{fs::File, io::Read, time::Duration};
    use stkcraft_frames::{Finals2000A, MAX_FINALS_BYTES};
    use stkcraft_time::TimeSpan;

    let (path, digest) = naif_test_data::required("naif0012.tls");
    let mut lsk = String::new();
    File::open(path).unwrap().take(16 * 1024 * 1024 + 1).read_to_string(&mut lsk).unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(lsk.as_bytes())), digest);
    let model = Lsk::parse(&lsk).unwrap().time_model().unwrap();
    let mut bytes = Vec::new();
    File::open(std::env::var_os("STKCRAFT_IERS_A").expect("path to the pinned finals2000A.all file"))
        .unwrap()
        .take(MAX_FINALS_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .unwrap();
    let data = Finals2000A::parse(&bytes).unwrap();
    assert_eq!(data.sha256(), "f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961");
    let (start, _, rows) = data.coverage().unwrap();
    assert_eq!(rows, 20_031);
    let first = start.to_utc().unwrap();
    let mut h = Sha256::new();
    let mut a = start;
    for day in 1..rows {
        // Step between UTC midnights before measuring the continuous TAI interval.
        let b = Epoch::from_utc(first + Duration::from_secs(day as u64 * 86_400)).unwrap();
        let width = b.duration_since(a).unwrap().as_nanoseconds();
        for ns in [0, 1, width / 2, width - 1] {
            let epoch = a.checked_add(TimeSpan::from_nanoseconds(ns)).unwrap();
            let et = model.et_from_epoch(epoch).unwrap();
            let rate = model.rate_from_epoch(epoch).unwrap();
            let inverse = model.epoch_from_et(et).unwrap().to_module().unwrap();
            h.update(et.to_le_bytes());
            h.update(rate.to_le_bytes());
            h.update(inverse.sec().to_le_bytes());
            h.update(inverse.nanos().to_le_bytes());
        }
        a = b;
    }
    assert_eq!(format!("{:x}", h.finalize()), "abfb505b405af5f47e35aa7f278896afba8c995fd0ef318ea303198b92824d7d");
}
