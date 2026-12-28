//! Binary PCK orientation. A PCK class identifies body-fixed axes, not a body center.
//! NAIF PCK Required Reading, PCKR02, PCKE02 and PCKMAT. The rotation returned
//! here is the inverse of the native base-to-class rotation.
use super::{CachedDafReader, DafStorage, FileSource, RecordSource, SpiceError, daf_summaries, evaluate_record};
use std::{fs::File, path::Path, sync::Arc};
use stkcraft_trace::{function_result, json};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PckSegment {
    pub start_et: f64,
    pub stop_et: f64,
    /// PCK frame class ID. Retained name for Rust compatibility.
    pub body: i32,
    pub frame: i32,
    pub data_type: i32,
    pub begin_word: i32,
    pub end_word: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PckState {
    /// Body-fixed axes to the descriptor base frame, scalar first (w, x, y, z).
    pub quaternion: [f64; 4],
    /// Type 2 uses the record's unwrapped 3-1-3 angles in file order.
    pub euler_angles_rad: [f64; 3],
    /// Time derivatives of the three angles per ET second, not an angular velocity vector.
    pub euler_rates_rad_s: [f64; 3],
    pub frame: i32,
}

#[derive(Clone, Debug)]
pub struct BinaryPck {
    storage: DafStorage,
    segments: Vec<PckSegment>,
    legacy_degrees: bool,
}

impl BinaryPck {
    pub fn parse(bytes: Vec<u8>) -> Result<Self, SpiceError> {
        let len = bytes.len();
        let result = Self::from_storage(DafStorage::Owned(bytes), false);
        function_result("ephem::BinaryPck::parse", || {
            json!({
                "input":{"bytes":len,"family":"BinaryPck","units":"ET s"},
                "output":{"segments":result.as_ref().ok().map(|p| p.segments.len())},"error":result.is_err()
            })
        });
        result
    }

    /// Explicit compatibility for old, untagged fixtures with degree-valued
    /// angles and fixed records. Native type 3 uses a different directory
    /// and body-axis angular rates and cannot be evaluated this way.
    pub fn parse_legacy_fixed_degrees(bytes: Vec<u8>) -> Result<Self, SpiceError> {
        let len = bytes.len();
        let result = Self::from_storage(DafStorage::Owned(bytes), true);
        function_result("ephem::BinaryPck::parse_legacy_fixed_degrees", || {
            json!({
                "input":{"bytes":len,"unit":"deg","source":"legacy fixture"},"output":{"loaded":result.is_ok()},"error":result.is_err()
            })
        });
        result
    }

    /// Reuse the file and block checks used by SPK without re-opening a path.
    pub fn from_verified_file(file: File, expected_sha256: &str) -> Result<Self, SpiceError> {
        let result = FileSource::from_verified_file(file, expected_sha256).and_then(|f| Self::from_storage(DafStorage::File(Arc::new(f)), false));
        function_result("ephem::BinaryPck::from_verified_file", || {
            json!({
                "input":{"source":"PCK","pin_chars":expected_sha256.len()},
                "output":{"loaded":result.is_ok()},"error":result.is_err()
            })
        });
        result
    }

    fn from_storage(storage: DafStorage, legacy_degrees: bool) -> Result<Self, SpiceError> {
        let result = (|| {
            let raw = daf_summaries(&storage, b"DAF/PCK ", 5)?;
            let mut format = [0; 8];
            storage.read_at(88, &mut format)?;
            // Only in-memory synthetic fixtures may omit the binary format tag.
            let allowed = match &format {
                b"LTL-IEEE" => !legacy_degrees,
                [0, 0, 0, 0, 0, 0, 0, 0] => matches!(&storage, DafStorage::Owned(_)),
                _ => false,
            };
            if !allowed {
                return Err(SpiceError::Unsupported("PCK binary format does not match selected reader"));
            }
            let mut segments = Vec::with_capacity(raw.len());
            for summary in raw {
                let &[body, frame, data_type, _, _] = summary.ints.as_slice() else {
                    return Err(SpiceError::Malformed("incomplete PCK descriptor"));
                };
                segments.push(PckSegment {
                    start_et: summary.start,
                    stop_et: summary.stop,
                    body,
                    frame,
                    data_type,
                    begin_word: summary.begin_word,
                    end_word: summary.end_word,
                });
            }
            Ok(segments)
        })();
        function_result("ephem::BinaryPck::from_storage", || {
            json!({
                "input":{"source":"PCK","bytes":storage.len(),"legacy_degrees":legacy_degrees},
                "output":{"segments":result.as_ref().ok().map(Vec::len)},"error":result.is_err()
            })
        });
        result.map(|segments| Self { storage, segments, legacy_degrees })
    }

    pub fn from_path(path: &Path) -> Result<Self, SpiceError> {
        let result = super::daf::read_snapshot(path).and_then(Self::parse);
        function_result("ephem::BinaryPck::from_path", || {
            json!({
                "input":{"source":"local PCK"},"output":{"loaded":result.is_ok()},"error":result.is_err()
            })
        });
        result
    }

    pub fn segments(&self) -> &[PckSegment] {
        &self.segments
    }

    /// Original verified digest and byte count from the same opened handle.
    pub fn verified_source(&self) -> Option<(&str, u64)> {
        let result = match &self.storage {
            DafStorage::File(source) => source.verified.as_ref().map(|blocks| (blocks.sha256.as_str(), self.storage.len())),
            DafStorage::Owned(_) => None,
        };
        function_result("ephem::BinaryPck::verified_source", || {
            json!({
                "input":{"family":"PCK"},"output":{"sha256":result.map(|v|v.0),"bytes":result.map(|v|v.1)},"error":false
            })
        });
        result
    }

    /// Supply the PCK frame class ID, declared base frame and TDB seconds past J2000.
    /// Resolve priority before checking the base. Do not use an older segment
    /// when the winning descriptor needs a different frame or has invalid data.
    pub fn orientation_at(&self, body: i32, frame: i32, et: f64) -> Result<PckState, SpiceError> {
        let mut selected = None;
        let result = (|| {
            if !et.is_finite() {
                return Err(SpiceError::Malformed("non-finite query time"));
            }
            let mut found = false;
            for segment in self.segments.iter().rev().filter(|s| s.body == body) {
                found = true;
                if !(segment.start_et..=segment.stop_et).contains(&et) {
                    continue;
                }
                selected = Some(segment.begin_word);
                if segment.frame != frame {
                    return Err(SpiceError::Unsupported("selected PCK segment requires a different base frame"));
                }
                return self.evaluate(segment, et);
            }
            if found { Err(SpiceError::OutOfRange) } else { Err(SpiceError::NoSegment { target: body, center: frame }) }
        })();
        function_result("ephem::BinaryPck::orientation_at", || {
            json!({
                "input":{"class_id":body,"base_frame":frame,"et_tdb_s":et,"legacy_degrees":self.legacy_degrees},
                "output":{"begin_word":selected,"quaternion_wxyz":result.as_ref().ok().map(|s|s.quaternion)},"error":result.is_err()
            })
        });
        result
    }

    fn evaluate(&self, segment: &PckSegment, et: f64) -> Result<PckState, SpiceError> {
        let result = (|| {
            if segment.data_type != 2 && !(self.legacy_degrees && segment.data_type == 3) {
                return Err(SpiceError::Unsupported("native binary PCK orientation supports type 2 only"));
            }
            let total = (segment.end_word - segment.begin_word + 1) as usize;
            let reader = CachedDafReader::new(&self.storage);
            let word = |index: usize| reader.read_word(segment.begin_word + index as i32);
            let source = RecordSource::Pck(segment, self.legacy_degrees);
            // An invalid selected record must not trigger fallback to an earlier file.
            let record = evaluate_record(source, et, total, word).map_err(|error| match error {
                SpiceError::OutOfRange => SpiceError::Malformed("selected PCK record does not cover its descriptor"),
                other => other,
            })?;
            let (angles, rates, rotation) = if self.legacy_degrees {
                let [ra, dec, w] = record.values.map(f64::to_radians);
                let half_pi = std::f64::consts::FRAC_PI_2;
                ([ra, dec, w], record.rates.map(f64::to_radians), [half_pi + ra, half_pi - dec, w])
            } else {
                (record.values, record.rates, record.values)
            };
            let q = stkcraft_frames::pck_axes_to_base(rotation).ok_or(SpiceError::Malformed("invalid PCK rotation"))?;
            Ok(PckState { quaternion: [q.w, q.x, q.y, q.z], euler_angles_rad: angles, euler_rates_rad_s: rates, frame: segment.frame })
        })();
        function_result("ephem::BinaryPck::evaluate", || {
            json!({
                "input":{"body":segment.body,"frame":segment.frame,"et_tdb_s":et,"type":segment.data_type,"begin_word":segment.begin_word,"legacy_degrees":self.legacy_degrees},
                "output":result.as_ref().ok().map(|s|json!({"angles_rad":s.euler_angles_rad,"rates_rad_per_et_s":s.euler_rates_rad_s})),
                "error":result.is_err()
            })
        });
        result
    }
}
