//! Text planetary constants. NAIF Kernel Required Reading, "Text Kernels",
//! and PCK Required Reading, "Body Shape". Positive values and exact arity
//! are host requirements for the physical constants accepted here.
use super::{AssignmentMaps, SpiceError, parse_assignments};
use std::collections::{BTreeSet, HashMap};
use stkcraft_modules::geometry;
use stkcraft_trace::{function_result, json};

#[derive(Clone, Default)]
pub struct TextPck {
    standalone: Option<geometry::TextPck>,
    arrays: HashMap<String, Vec<f64>>,
    // A later nonnumeric assignment masks older numeric values. Keep the
    // names for precedence without retaining any of their untrusted text.
    opaque: BTreeSet<String>,
}

// Keep original tokens, variable names and opaque values out of debug reports.
impl std::fmt::Debug for TextPck {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let standalone = self.standalone.is_some();
        let result = f.debug_struct("TextPck").field("standalone", &standalone).finish_non_exhaustive();
        function_result("ephem::TextPck::fmt", || json!({"input":{"standalone":standalone},"output":{"ok":result.is_ok()},"error":result.is_err()}));
        result
    }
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
        let result = (|| {
            // Existing in-memory callers may pass just a data section. Never
            // reinterpret a different file header or expand an oversized input.
            if text.len() > geometry::TextPck::MAX_BYTES {
                return Err(SpiceError::Malformed("oversized text PCK"));
            }
            let prefixed;
            let source = if text.lines().map(str::trim).find(|s| !s.is_empty()) == Some("\\begindata") {
                prefixed = format!("KPL/PCK\n{text}");
                &prefixed
            } else {
                text
            };
            let pck = geometry::TextPck::parse_standalone(source).map_err(|_| SpiceError::Malformed("invalid standalone text PCK"))?;
            Ok(Self { standalone: Some(pck), ..Self::default() })
        })();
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
            let kernel = Self::parse_standalone(text)?;
            let tokens = kernel
                .standalone_records()?
                .into_iter()
                .map(|r| (r.name.to_owned(), r.tokens.to_vec()))
                .collect::<std::collections::BTreeMap<_, _>>();
            Ok((kernel, tokens))
        })();
        function_result("ephem::TextPck::standalone_tokens", || {
            json!({"input":{"bytes":text.len(),"source":"text PCK","append":false},
            "output":{"fields":result.as_ref().ok().map(|(_,tokens)| tokens.len())},"error":result.is_err()})
        });
        result
    }

    /// In-memory standalone data for a selected field. Token spellings stay
    /// local. The incremental pool does not carry standalone provenance.
    pub fn standalone_source(&self) -> Option<&geometry::TextPck> {
        let out = self.standalone.as_ref();
        function_result("ephem::TextPck::standalone_source", || json!({"input":{"source":"text PCK"},"output":{"available":out.is_some()}}));
        out
    }

    /// Borrow sorted final assignments. Signed and zero words are evidence
    /// only. Never use an unchecked value as a physical constant.
    #[cfg(feature = "pck-evidence")]
    pub fn standalone_records(&self) -> Result<Vec<geometry::PckConstantRecord<'_>>, SpiceError> {
        let result = self
            .standalone_source()
            .ok_or(SpiceError::Unsupported("standalone PCK required"))
            .and_then(|p| p.constant_records().map_err(|_| SpiceError::Malformed("invalid final planetary constant")));
        function_result("ephem::TextPck::standalone_records", || {
            json!({"input":{"source":"GeoCalc standalone PCK","standalone":self.standalone.is_some()},
            "output":{"fields":result.as_ref().ok().map(Vec::len)},"error":result.is_err()})
        });
        result
    }

    fn from_assignments((arrays, strings): AssignmentMaps) -> Result<Self, SpiceError> {
        let counts = (arrays.len(), strings.len());
        let result = if counts == (0, 0) {
            Err(SpiceError::Malformed("text PCK has no data assignments"))
        } else {
            Ok(Self { standalone: None, arrays, opaque: strings.into_keys().collect() })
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
        let result = match &self.standalone {
            Some(p) => p.array(name),
            None => self.arrays.get(name).map(Vec::as_slice),
        };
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
        let result = match &self.standalone {
            Some(p) => p.checked_gm(body).map_err(|_| SpiceError::Malformed("invalid GM in text PCK")),
            None => self.positive(body, "GM", "km**3/s**2").map(|a| a.map(|[v]| v)),
        };
        function_result("ephem::TextPck::checked_gm", || {
            json!({"input":{"body":body,"source":"text PCK"},
            "output":{"gm_km3_s2":result.as_ref().ok()},"error":result.is_err()})
        });
        result
    }

    /// The three semi-axes in file order, in km. Missing differs from invalid.
    pub fn checked_radii(&self, body: i32) -> Result<Option<[f64; 3]>, SpiceError> {
        let result = match &self.standalone {
            Some(p) => p.checked_radii(body).map_err(|_| SpiceError::Malformed("invalid RADII in text PCK")),
            None => self.positive(body, "RADII", "km"),
        };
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
    fn text_pck_standalone_requires_a_pck_source_and_bounded_records() {
        for bad in [
            "KPL/FK\n\\begindata\nBODY1_GM=1".to_owned(),
            format!("KPL/PCK\n\\begindata\nBODY1_GM=1{}", " ".repeat(133)),
            "KPL/PCK\n\\begindata\nDATE=@2000-JAN-01\nBODY1_GM=1".to_owned(),
        ] {
            assert!(TextPck::parse_standalone(&bad).is_err());
        }
        let text = "KPL/PCK\n\\begindata\nOTHER=(2 3)\nBODY1_GM=1d1\nBODY1_RADII=(4 3 2)";
        let kernel = TextPck::parse_standalone(text).unwrap();
        assert_eq!(kernel.checked_gm(1).unwrap(), Some(10.0));
        assert_eq!(kernel.checked_radii(1).unwrap(), Some([4., 3., 2.]));
        assert_eq!(kernel.array("OTHER"), Some([2., 3.].as_slice()));
        assert!(!format!("{kernel:?}").contains("BODY1_GM"));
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
        let local = TextPck::parse(bytes).unwrap();
        assert!(local.standalone_source().is_none());
        assert!(pck.standalone_source().is_some());
        #[cfg(feature = "pck-evidence")]
        assert!(local.standalone_records().is_err());
        assert!(TextPck::parse("\\begindata\nBODY1_GM=(1").is_err());
        assert_eq!(local.checked_gm(399).unwrap(), Some(4.));
        assert!(local.checked_gm(301).is_err());
        assert!(local.checked_radii(301).is_err());
        assert_eq!(pck.checked_radii(100).unwrap(), None);
        assert!(!format!("{pck:?}").contains("do not record"));
        drop(guard);
        let records = sink.0.lock().unwrap();
        for error in [false, true] {
            assert!(records.iter().any(|r| r["function"] == "ephem::spice::parse_assignments" && r["error"] == error));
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
