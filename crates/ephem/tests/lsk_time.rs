#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use stkcraft_ephem::spice::Lsk;
use stkcraft_time::Epoch;

#[test]
fn lsk_reads_both_mean_anomaly_terms_and_the_complete_leap_table() {
    let __trace = stkcraft_trace::begin("crates::ephem::tests::lsk_time::lsk_reads_both_mean_anomaly_terms_and_the_complete_leap_table", || {
        stkcraft_trace::json!({})
    });
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let text = "KPL/LSK\n\\begindata\nDELTET/DELTA_T_A = 32.184\nDELTET/K = 1.657D-3\nDELTET/EB = 1.671D-2\nDELTET/M = ( 6.239996D0 1.99096871D-7 )\nDELTET/DELTA_AT = ( 10 @1972-JAN-1 11 @1972-JUL-1 )\n";
        let kernel = Lsk::parse(text).unwrap();
        assert_eq!(kernel.leap_seconds().len(), 2);
        assert!(!kernel.matches_utc_policy());
        assert_eq!(kernel.leap_seconds()[0].tai_minus_utc, 10);
        assert_eq!(kernel.leap_seconds()[1].effective_utc_unix, 78_796_800);
        let j2000_tt = Epoch::from_tai_nanoseconds(43_135_816_000_000);
        assert!((kernel.time_model().unwrap().et_from_epoch(j2000_tt).unwrap() - (-0.00007273677621567873)).abs() < 1e-14);
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn lsk_rejects_invalid_leap_tables_and_incomplete_models() {
    let __trace =
        stkcraft_trace::begin("crates::ephem::tests::lsk_time::lsk_rejects_invalid_leap_tables_and_incomplete_models", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        assert!(Lsk::parse("\\begindata\nDELTET/DELTA_AT = ( 10 @1972-JAN-1 12 @1972-JUL-1 )\n").is_err());
        assert!(Lsk::parse("\\begindata\nDELTET/DELTA_AT = ( 10 @1972-FOO-1 )\n").is_err());
        assert!(Lsk::parse("\\begindata\nDELTET/DELTA_T_A = 32.184\n").unwrap().time_model().is_err());
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
#[ignore = "requires the externally downloaded NAIF naif0012.tls"]
fn external_naif_lsk_has_expected_complete_content() {
    let __trace =
        stkcraft_trace::begin("crates::ephem::tests::lsk_time::external_naif_lsk_has_expected_complete_content", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kernels/naif/naif0012.tls");
        let text = std::fs::read_to_string(path).unwrap();
        let kernel = Lsk::parse(&text).unwrap();
        assert_eq!(kernel.leap_seconds().len(), 28);
        assert_eq!(kernel.leap_seconds().last().unwrap().tai_minus_utc, 37);
        assert!(kernel.time_model().is_ok());
        assert!(kernel.matches_utc_policy());
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}
