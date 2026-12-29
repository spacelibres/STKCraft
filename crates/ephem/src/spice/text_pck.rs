//! Text planetary constants. NAIF Kernel Required Reading, "Text Kernels",
//! and PCK Required Reading, "Body Shape". Positive values and exact arity
//! are host requirements for the physical constants accepted here.
use super::{AssignmentMaps, AssignmentMode, SpiceError, parse_assignments, parse_assignments_observed};
use std::collections::{BTreeSet, HashMap};
use stkcraft_trace::{function_result, json};

#[derive(Clone, Debug, Default)]
pub struct TextPck {
    arrays: HashMap<String, Vec<f64>>,
    // A later nonnumeric assignment masks older numeric values. Keep the
    // names for precedence without retaining any of their untrusted text.
    opaque: BTreeSet<String>,
}

impl TextPck {
    /// Inspect one local pool, including file-local incremental assignments.
    pub fn parse(text: &str) -> Result<Self, SpiceError> {
        let result = parse_assignments(text).and_then(Self::from_assignments);
        function_result("ephem::TextPck::parse", || {
            json!({"input":{"bytes":text.len(),"source":"text PCK","append":true},
            "output":{"loaded":result.is_ok()},"error":result.is_err()})
        });
        result
    }

    /// Read an independently attributable source. A variable composed with
    /// other files cannot be attributed to this file's digest alone.
    pub fn parse_standalone(text: &str) -> Result<Self, SpiceError> {
        let result = parse_assignments_observed(text, AssignmentMode::StandalonePck, |_, _, _| {}).and_then(Self::from_assignments);
        function_result("ephem::TextPck::parse_standalone", || {
            json!({"input":{"bytes":text.len(),"source":"text PCK","append":false},
            "output":{"loaded":result.is_ok()},"error":result.is_err()})
        });
        result
    }

    /// Capture only the final numeric GM and RADII tokens in one standalone
    /// kernel. Keep opaque overrides as errors and never expose their contents.
    #[cfg(feature = "pck-evidence")]
    pub fn standalone_tokens(text: &str) -> Result<(Self, std::collections::BTreeMap<String, Vec<String>>), SpiceError> {
        let result = (|| {
            let target = |name: &str| name.starts_with("BODY") && (name.ends_with("_GM") || name.ends_with("_RADII"));
            let mut tokens = std::collections::BTreeMap::<String, Vec<String>>::new();
            let parsed = parse_assignments_observed(text, AssignmentMode::StandalonePck, |name, index, token| {
                if target(name) {
                    let row = tokens.entry(name.to_owned()).or_default();
                    if index == 0 {
                        row.clear();
                    }
                    row.push(token.to_owned());
                }
            })?;
            let kernel = Self::from_assignments(parsed)?;
            if kernel.opaque.iter().any(|name| target(name)) {
                return Err(SpiceError::Malformed("nonnumeric planetary constant in audit"));
            }
            Ok((kernel, tokens))
        })();
        function_result("ephem::TextPck::standalone_tokens", || {
            json!({"input":{"bytes":text.len(),"source":"text PCK","append":false},
            "output":{"fields":result.as_ref().ok().map(|(_,tokens)| tokens.len())},"error":result.is_err()})
        });
        result
    }

    fn from_assignments((arrays, strings): AssignmentMaps) -> Result<Self, SpiceError> {
        let counts = (arrays.len(), strings.len());
        let result = if counts == (0, 0) {
            Err(SpiceError::Malformed("text PCK has no data assignments"))
        } else {
            Ok(Self { arrays, opaque: strings.into_keys().collect() })
        };
        function_result("ephem::TextPck::from_assignments", || {
            json!({"input":{"source":"text PCK","numeric":counts.0,"opaque":counts.1},
            "output":{"loaded":result.is_ok()},"error":result.is_err()})
        });
        result
    }

    /// Raw first element for low-level inspection. Use checked_gm for dynamics.
    pub fn value(&self, name: &str) -> Option<f64> {
        let result = self.array(name).and_then(|a| a.first()).copied();
        function_result(
            "ephem::TextPck::value",
            || json!({"input":{"key_bytes":name.len(),"source":"text PCK"},"output":{"found":result.is_some()}}),
        );
        result
    }

    pub fn array(&self, name: &str) -> Option<&[f64]> {
        let result = self.arrays.get(name).map(Vec::as_slice);
        function_result(
            "ephem::TextPck::array",
            || json!({"input":{"key_bytes":name.len(),"source":"text PCK"},"output":{"count":result.map(<[f64]>::len)}}),
        );
        result
    }

    /// Only an absent name permits trying a lower-priority source.
    fn positive<const N: usize>(&self, body: i32, field: &'static str, unit: &'static str) -> Result<Option<[f64; N]>, SpiceError> {
        let name = format!("BODY{body}_{field}");
        let result = (|| {
            let Some(values) = self.array(&name) else {
                if self.opaque.contains(&name) {
                    return Err(SpiceError::Malformed("expected numeric planetary constant"));
                }
                return Ok(None);
            };
            let exact: [f64; N] = values.try_into().map_err(|_| SpiceError::Malformed("wrong number of planetary constant values"))?;
            if !exact.iter().all(|v| v.is_finite() && *v > 0.) {
                return Err(SpiceError::Malformed("planetary constant must be finite and positive"));
            }
            Ok(Some(exact))
        })();
        function_result("ephem::TextPck::positive", || {
            json!({"input":{"source":"text PCK","body":body,"field":field,"unit":unit,"arity":N},
            "output":{"found":result.as_ref().ok().map(Option::is_some)},"error":result.is_err()})
        });
        result
    }

    /// GM in km³/s². A malformed assignment is an error, including a vector.
    pub fn checked_gm(&self, body: i32) -> Result<Option<f64>, SpiceError> {
        let result = self.positive(body, "GM", "km**3/s**2").map(|a| a.map(|[v]| v));
        function_result("ephem::TextPck::checked_gm", || {
            json!({"input":{"body":body,"source":"text PCK"},
            "output":{"gm_km3_s2":result.as_ref().ok()},"error":result.is_err()})
        });
        result
    }

    /// The three semi-axes in file order, in km. Missing differs from invalid.
    pub fn checked_radii(&self, body: i32) -> Result<Option<[f64; 3]>, SpiceError> {
        let result = self.positive(body, "RADII", "km");
        function_result("ephem::TextPck::checked_radii", || {
            json!({"input":{"body":body,"source":"text PCK"},
            "output":{"radii_km":result.as_ref().ok()},"error":result.is_err()})
        });
        result
    }

    /// Convenience for a single source. Use checked_radii for priority resolution.
    pub fn radii(&self, body: i32) -> Option<[f64; 3]> {
        let result = self.checked_radii(body);
        function_result("ephem::TextPck::radii", || {
            json!({"input":{"body":body,"source":"text PCK"},
            "output":{"radii_km":result.as_ref().ok()},"error":result.is_err()})
        });
        result.ok().flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use stkcraft_trace::{Sink, Value};
    #[derive(Default)]
    struct Trace(Mutex<Vec<Value>>);
    impl Sink for Trace {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _: &'static str, fields: Value) {
            self.0.lock().unwrap().push(fields);
        }
    }
    #[test]
    fn text_pck_tracks_invalid_definitions_and_records_only_safe_data() {
        let sink = Arc::new(Trace::default());
        let guard = stkcraft_trace::install(sink.clone());
        let bytes =
            "\\begindata\nBODY399_GM=4D0\nBODY399_RADII=(5 4 3)\nBODY301_GM=9\nBODY301_GM='do not record'\nBODY301_RADII=(5 4 3 2)\nbody499_GM=3\n";
        #[cfg(feature = "pck-evidence")]
        {
            assert!(TextPck::standalone_tokens(bytes).is_err());
            assert!(TextPck::standalone_tokens("\\begindata\nBODY1_GM+=1").is_err());
            let src = "\\begindata\nBODY2_GM='do not record'\nBODY2_GM=(9 8)\nBODY2_GM=+4d0\nBODY2_RADII=(5,\n.4e1 3.)\nBODY2_OTHER=7";
            let (kernel, values) = TextPck::standalone_tokens(src).unwrap();
            assert_eq!(values.len(), 2);
            assert_eq!(values["BODY2_GM"], ["+4d0"]);
            assert_eq!(values["BODY2_RADII"], ["5", ".4e1", "3."]);
            assert_eq!(kernel.checked_radii(2).unwrap(), Some([5., 4., 3.]));
            assert_eq!(kernel.checked_gm(2).unwrap(), TextPck::parse_standalone(src).unwrap().checked_gm(2).unwrap());
        }
        let pck = TextPck::parse_standalone(bytes).unwrap();
        assert_eq!(pck.checked_gm(399).unwrap(), Some(4.));
        assert_eq!(pck.radii(399), Some([5., 4., 3.]));
        assert_eq!(pck.checked_gm(499).unwrap(), None);
        assert!(pck.checked_gm(301).is_err());
        assert!(pck.radii(301).is_none());
        assert_eq!(pck.value("body499_GM"), Some(3.));
        assert_eq!(pck.value("do not record"), None);
        assert!(TextPck::parse_standalone("no variables").is_err());
        // Empty input fails after parsing. Exercise a syntax error even in
        // builds without the optional evidence collector.
        assert!(TextPck::parse_standalone("\\begindata\nBODY1_GM=(1").is_err());
        assert!(TextPck::parse("no variables").is_err());
        assert!(TextPck::parse(bytes).is_ok());
        drop(guard);
        let records = sink.0.lock().unwrap();
        for error in [false, true] {
            assert!(records.iter().any(|r| r["function"] == "ephem::spice::parse_assignments_observed" && r["error"] == error));
            #[cfg(feature = "pck-evidence")]
            assert!(records.iter().any(|r| r["function"] == "ephem::TextPck::standalone_tokens" && r["error"] == error));
        }
        for name in ["parse", "parse_standalone", "from_assignments", "positive", "radii", "checked_gm", "checked_radii"] {
            for error in [false, true] {
                assert!(records.iter().any(|r| r["function"] == format!("ephem::TextPck::{name}") && r["error"] == error), "{name} {error}");
            }
        }
        for found in [false, true] {
            assert!(records.iter().any(|r| r["function"] == "ephem::TextPck::value" && r["output"]["found"] == found));
            assert!(records.iter().any(|r| r["function"] == "ephem::TextPck::array" && r["output"]["count"].is_number() == found));
        }
        assert!(!format!("{records:?}").contains("do not record"));
    }
}
