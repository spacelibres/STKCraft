//! Numeric fields shared by the KVN and NDM/XML adapters. CCSDS 502.0-B-3
//! §3.2.4, especially §3.2.4.10. This layer does not transform frames or
//! infer measurement uncertainty from an orbit state.

use super::{COVARIANCE_FIELDS, Covariance, Opm, StateVector, checked_covariance_entries, covariance_name};
use stkcraft_trace::{function_result, json};

pub(crate) const COMPONENTS: [&str; 6] = ["X", "Y", "Z", "X_DOT", "Y_DOT", "Z_DOT"];
const OLD: [&str; 6] = ["X", "Y", "Z", "VX", "VY", "VZ"];

// Normalize historical names before checking duplicates. Only exact axis pairs
// are aliases. Do not rewrite user extensions containing a velocity substring.
pub(crate) fn canonical(key: &str) -> &str {
    let axis = |s: &str| OLD.iter().position(|&name| name == s);
    let alias = (|| {
        if let Some(index) = axis(key) {
            return COMPONENTS.get(index).copied();
        }
        let (row, col) = key.strip_prefix('C')?.split_once('_')?;
        let (i, j) = (axis(row)?, axis(col)?);
        (i >= 3 && j <= i).then(|| covariance_name(i, j))
    })();
    let name = alias.unwrap_or(key);
    function_result("formats::ccsds::opm::canonical", || {
        json!({
            "input":{"key_bytes":key.len()},"output":{"legacy_alias":name != key},"error":false
        })
    });
    name
}

#[derive(Default)]
pub(crate) struct Numbers {
    state: [Option<f64>; 6],
    matrix: [[Option<f64>; 6]; 6],
    supplied: usize,
}

impl Numbers {
    /// Store one recognized Cartesian or covariance field. An unrecognized
    /// KVN extension remains available to the caller without numeric coercion.
    pub(crate) fn record(&mut self, key: &str, text: &str, units: Option<&str>) -> Result<bool, &'static str> {
        let component = COMPONENTS.iter().position(|&name| name == key);
        let cell = super::covariance_key(key);
        let expected = match (component, cell) {
            (Some(0..=2), _) => Some("km"),
            (Some(_), _) => Some("km/s"),
            (_, Some((0..=2, _))) => Some("km**2"),
            (_, Some((_, 0..=2))) => Some("km**2/s"),
            (_, Some(_)) => Some("km**2/s**2"),
            _ => None,
        };
        let result = (|| {
            let Some(unit) = expected else { return Ok(false) };
            if units.is_some_and(|u| u != unit) {
                return Err("incompatible OPM units");
            }
            let value = super::orbital_number(text)?;
            if let Some(index) = component {
                let slot = self.state.get_mut(index).ok_or("invalid state index")?;
                if slot.is_some() {
                    return Err("duplicate state component");
                }
                *slot = Some(value);
            } else if let Some((row, col)) = cell {
                // Counting in prescribed order excludes duplicates, gaps and
                // permuted entries before any symmetry operation.
                if COVARIANCE_FIELDS.get(self.supplied).map(|f| f.0) != Some(key) {
                    return Err("duplicate or out-of-order covariance component");
                }
                if row == col && value < 0. {
                    return Err("negative variance");
                }
                let slot = self.matrix.get_mut(row).and_then(|r| r.get_mut(col)).ok_or("invalid covariance index")?;
                *slot = Some(value);
                self.supplied += 1;
            }
            Ok(true)
        })();
        function_result("formats::ccsds::opm::Numbers::record", || {
            json!({
                "input":{"state_index":component,"cell":cell,"expected_units":expected,"explicit_units":units.is_some()},
                "output":{"recorded":result.as_ref().ok()},"error":result.as_ref().err()
            })
        });
        result
    }

    pub(crate) fn state(&self, epoch: String) -> Result<StateVector, &'static str> {
        let result = (|| {
            let mut values = [0.; 6];
            for ((slot, field), name) in values.iter_mut().zip(self.state).zip(COMPONENTS) {
                *slot = field.ok_or(name)?;
            }
            let [x, y, z, vx, vy, vz] = values;
            Ok(StateVector { epoch, position: [x, y, z], velocity: [vx, vy, vz] })
        })();
        function_result("formats::ccsds::opm::Numbers::state", || {
            json!({
                "input":{"count":self.state.iter().flatten().count(),"units":["km","km/s"]},
                "output":{"complete":result.is_ok()},"error":result.as_ref().err()
            })
        });
        result
    }

    pub(crate) fn covariance(&self, declared: bool) -> Result<Option<Covariance>, &'static str> {
        let result = (|| {
            if !declared && self.supplied == 0 {
                return Ok(None);
            }
            let values = checked_covariance_entries(&self.matrix).ok_or("expected all 21 covariance components")?;
            let mut matrix = [[0.; 6]; 6];
            for ((_, i, j), v) in COVARIANCE_FIELDS.into_iter().zip(values) {
                for (row, col) in [(i, j), (j, i)] {
                    *matrix.get_mut(row).and_then(|r| r.get_mut(col)).ok_or("invalid covariance index")? = v;
                }
            }
            Ok(Some(Covariance { matrix }))
        })();
        function_result("formats::ccsds::opm::Numbers::covariance", || {
            json!({
                "input":{"declared":declared,"supplied":self.supplied,"source":"CCSDS 502.0-B-3 3.2.4.10"},
                "output":{"present":result.as_ref().ok().map(Option::is_some)},"error":result.as_ref().err()
            })
        });
        result
    }
}

impl Opm {
    /// The covariance frame label, using REF_FRAME only if COV_REF_FRAME
    /// was omitted. No conversion, frame support or PSD claim is implied.
    pub fn covariance_frame(&self) -> Option<&str> {
        let mut frames = self.extra.iter().filter(|e| e.key == "COV_REF_FRAME");
        let explicit = frames.next();
        let result = self.covariance.as_ref().and_then(|_| {
            let name = explicit.map_or(self.ref_frame.as_str(), |e| e.value.as_str());
            (!name.trim().is_empty() && frames.next().is_none()).then_some(name)
        });
        function_result("formats::ccsds::Opm::covariance_frame", || {
            json!({
                "input":{"matrix":self.covariance.is_some(),"explicit":explicit.is_some()},
                "output":{"resolved":result.is_some()},"error":self.covariance.is_some() && result.is_none()
            })
        });
        result
    }
}
