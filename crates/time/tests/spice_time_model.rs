#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use chrono::{DateTime, Utc};
use stkcraft_time::{Epoch, SpiceTimeModel};

#[test]
fn naif_time_equations_match_independent_evaluation() {
    let __trace =
        stkcraft_trace::begin(
            "crates::time::tests::spice_time_model::naif_time_equations_match_independent_evaluation",
            || stkcraft_trace::json!({}),
        );
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        // NAIF time.req, nominal example LSK parameters. ET is TDB seconds past J2000.
        let model = SpiceTimeModel::new(32.184, 0.001657, 0.01671, 6.239996, 1.99096871e-7).unwrap();
        let j2000_tt = Epoch::from_tai_nanoseconds(43_135_816_000_000);
        assert!((model.et_from_epoch(j2000_tt).unwrap() - (-0.00007273677621567873)).abs() < 1e-14);
        assert!((model.rate_from_epoch(j2000_tt).unwrap() - 1.000_000_000_335_087_7).abs() < 1e-15);
        let midnight = Epoch::from_tai_nanoseconds(0);
        assert!((model.et_from_epoch(midnight).unwrap() - (-43135.816087188054)).abs() < 1e-10);
        let test_epoch = Epoch::from_tai_nanoseconds(847_195_205_000_000_000);
        assert!((model.et_from_epoch(test_epoch).unwrap() - 847152069.1825726).abs() < 3e-7);
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn spice_model_rejects_invalid_coefficients_and_nonfinite_input() {
    let __trace =
        stkcraft_trace::begin("crates::time::tests::spice_time_model::spice_model_rejects_invalid_coefficients_and_nonfinite_input", || {
            stkcraft_trace::json!({})
        });
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        assert!(SpiceTimeModel::new(32.184, f64::NAN, 0.01671, 6.239996, 1.99096871e-7).is_err());
        assert!(SpiceTimeModel::new(32.184, 0.001657, 1.0, 6.239996, 1.99096871e-7).is_err());
        let model = SpiceTimeModel::new(32.184, 0.001657, 0.01671, 6.239996, 1.99096871e-7).unwrap();
        assert!(model.epoch_from_et(f64::NAN).is_err());
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}

#[test]
fn published_naif_utc_to_et_reference() {
    let __trace = stkcraft_trace::begin("crates::time::tests::spice_time_model::published_naif_utc_to_et_reference", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        // https://naif.jpl.nasa.gov/pub/naif/toolkit_docs/IDL/icy/cspice_unitim.html
        let utc = DateTime::parse_from_rfc3339("2003-12-19T16:48:00Z").unwrap().with_timezone(&Utc);
        let model = SpiceTimeModel::new(32.184, 0.001657, 0.01671, 6.239996, 1.99096871e-7).unwrap();
        let et = model.et_from_epoch(Epoch::from_utc(utc).unwrap()).unwrap();
        assert!((et - 125_124_544.183_560_61).abs() < 1e-6, "{et}");
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
    __result
}
