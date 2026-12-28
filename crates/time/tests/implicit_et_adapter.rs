#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use std::sync::{Arc, Mutex};

use stkcraft_time::{Epoch, SpiceTimeModel, TimeError};
use stkcraft_trace::{Sink, Value, install};

#[derive(Default)]
struct Records(Mutex<Vec<Value>>);

impl Sink for Records {
    fn debug_enabled(&self) -> bool {
        true
    }
    fn record_debug(&self, _: &'static str, fields: Value) {
        self.0.lock().unwrap().push(fields);
    }
}

#[test]
fn implicit_route_preserves_host_bounds_error_mapping_and_debug_units() {
    let records = Arc::new(Records::default());
    let _scope = install(records.clone());
    let model = SpiceTimeModel::new(32.184, 0.001657, 0.01671, 6.239996, 1.99096871e-7).unwrap();
    assert!(matches!(SpiceTimeModel::new(32.184, 1., 0., 0., 0.5), Err(TimeError::OutOfRange)));
    for sign in [-1, 1] {
        let limit = 10_000_000_000_000_i128;
        let edge = Epoch::from_tai_nanoseconds(sign * limit * 1_000_000_000);
        let outside = Epoch::from_tai_nanoseconds(sign * (limit + 1) * 1_000_000_000);
        assert!(model.et_from_epoch(edge).unwrap().is_finite());
        assert!(model.rate_from_epoch(edge).unwrap().is_finite());
        assert!(matches!(model.et_from_epoch(outside), Err(TimeError::OutOfRange)));
        assert!(matches!(model.rate_from_epoch(outside), Err(TimeError::OutOfRange)));
    }
    let j2000 = Epoch::from_tai_nanoseconds(43_135_816_000_000);
    let et = model.et_from_epoch(j2000).unwrap();
    assert_eq!(model.epoch_from_et(et).unwrap(), j2000);
    assert!(matches!(model.epoch_from_et(f64::INFINITY), Err(TimeError::OutOfRange)));
    // The provider regression demonstrates the two adjacent binary64 values.
    let cycle = SpiceTimeModel::new(32.184, 1., 0., 8.470329472543003e-22, -0.49).unwrap();
    assert!(matches!(cycle.et_from_epoch(j2000), Err(TimeError::OutOfRange)));
    assert!(matches!(cycle.rate_from_epoch(j2000), Err(TimeError::OutOfRange)));
    let entries = records.0.lock().unwrap();
    for (name, unit) in [
        ("new", "validated"),
        ("evaluate", "et_j2000_s"),
        ("et_from_epoch", "et_j2000_s"),
        ("rate_from_epoch", "d_et_d_tai"),
        ("epoch_from_et", "mission_tai"),
    ] {
        let id = format!("time::SpiceTimeModel::{name}");
        let matching = || entries.iter().filter(|v| v["function"] == id);
        assert!(matching().any(|v| v["error"].is_null() && !v["output"][unit].is_null()), "{id}");
        assert!(matching().any(|v| v["error"].is_string()), "{id}");
        assert!(matching().all(|v| v["source"] == "stkcraft-time/implicit_et" && v["input"].is_object()));
    }
    assert!(entries.iter().any(|v| v["error"] == "NonConvergent"));
}
