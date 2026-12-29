//! Native CK snapshots. The host binds identity and time. GeoCalc owns
//! segment priority, native encoded-tick evaluation and quaternion checks.
//! NAIF CK Required Reading and CKGP / CKGPAV specify the rotation direction
//! and the distinction between a miss and a query failure.
use super::{CkBinding, CkDescriptorTime, ClockSource, SpiceError, Type1Clock};
use crate::spice::{MAX_BINARY_KERNEL_MEMORY_BYTES, daf::MAX_DAF_SUMMARIES};
use sha2::{Digest, Sha256};
use stkcraft_modules::geometry::CkKernel;
use stkcraft_trace::{function_result, json};

/// A verified CK image tied to the clock used to interpret its ticks.
/// Descriptors can overlap or contain gaps. Query the native reader to
/// establish availability. No path lookup or clock selection occurs later.
pub struct CkSnapshot<'a> {
    clock: std::borrow::Cow<'a, Type1Clock>,
    binding: CkBinding,
    kernel: CkKernel,
    pub(super) times: Vec<CkDescriptorTime>,
}

/// A single native pointing in the explicitly selected reference frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CkPointing {
    pub binding: CkBinding,
    pub clock: ClockSource,
    pub encoded_ticks: f64,
    /// TDB seconds since J2000 using the bound SCLK and its selected LSK.
    pub et_tdb_s: f64,
    /// Dimensionless, maps reference-frame components to instrument components.
    pub reference_to_instrument: [[f64; 3]; 3],
    /// Instrument relative to reference, expressed in reference axes.
    pub angular_velocity_rad_s: Option<[f64; 3]>,
}

impl Type1Clock {
    pub(super) fn descriptor_time(
        &self,
        binding: CkBinding,
        segment_index: usize,
        data_type: i32,
        has_rates: bool,
        encoded_ticks: [f64; 2],
    ) -> Result<CkDescriptorTime, SpiceError> {
        let result = (|| {
            let [start, end] = encoded_ticks;
            let et_tdb_s = [self.tick_to_et(start)?, self.tick_to_et(end)?];
            if et_tdb_s[1] < et_tdb_s[0] {
                return Err(SpiceError::Malformed("clock reverses CK descriptor bounds"));
            }
            Ok(CkDescriptorTime { binding, clock: self.source, segment_index, data_type, has_rates, encoded_ticks, et_tdb_s })
        })();
        function_result("ephem::Type1Clock::descriptor_time", || {
            json!({
                "input":{"segment":segment_index,"type":data_type,"rates":has_rates,"encoded_ticks":encoded_ticks,
                    "ck_sha256":binding.ck_sha256,"instrument":binding.instrument,"frame":binding.frame,"spacecraft":binding.spacecraft_id,
                    "sclk_sha256":self.source.sclk_sha256,"lsk_sha256":self.source.lsk_sha256},
                "output":{"et_tdb_j2000_s":result.as_ref().ok().map(|v|v.et_tdb_s)},"error":result.is_err()
            })
        });
        result
    }

    /// Verify original bytes using an independently trusted digest. Accept
    /// explicit IEEE CK (ND=2, NI=6) within the host's in-memory limit.
    /// All selected descriptor endpoints must be representable by this clock.
    pub fn ck_snapshot(&self, image: Vec<u8>, binding: CkBinding) -> Result<CkSnapshot<'_>, SpiceError> {
        let len = image.len();
        let result = (|| {
            if binding.spacecraft_id != self.source.spacecraft_id {
                return Err(SpiceError::Integrity("CK binding selects a different spacecraft clock"));
            }
            if len as u64 > MAX_BINARY_KERNEL_MEMORY_BYTES {
                return Err(SpiceError::Unsupported("CK exceeds snapshot limit"));
            }
            if <[u8; 32]>::from(Sha256::digest(&image)) != binding.ck_sha256 {
                return Err(SpiceError::Integrity("CK snapshot digest mismatch"));
            }
            if image.get(..8) != Some(b"DAF/CK  ") || !matches!(image.get(88..96), Some(b"LTL-IEEE" | b"BIG-IEEE")) {
                return Err(SpiceError::Unsupported("expected explicit IEEE CK"));
            }
            let kernel = CkKernel::from_bytes(image).map_err(|_| SpiceError::Malformed("invalid CK directory"))?.with_checked_quaternions();
            if kernel.segments().len() > MAX_DAF_SUMMARIES {
                return Err(SpiceError::Malformed("too many CK descriptors"));
            }
            let mut times = Vec::new();
            for (index, segment) in kernel.segments().iter().enumerate() {
                if segment.start_ticks < 0. {
                    return Err(SpiceError::Malformed("negative CK descriptor tick"));
                }
                if (segment.instrument, segment.reference_frame) == (binding.instrument, binding.frame) {
                    times.push(self.descriptor_time(
                        binding,
                        index,
                        segment.data_type,
                        segment.has_angular_velocity,
                        [segment.start_ticks, segment.end_ticks],
                    )?);
                }
            }
            if times.is_empty() {
                return Err(SpiceError::OutOfRange);
            }
            Ok(CkSnapshot { clock: std::borrow::Cow::Borrowed(self), binding, kernel, times })
        })();
        function_result("ephem::Type1Clock::ck_snapshot", || {
            json!({
                "input":{"bytes":len,"ck_sha256":binding.ck_sha256,"spacecraft":binding.spacecraft_id,"instrument":binding.instrument,
                    "frame":binding.frame,"sclk_sha256":self.source.sclk_sha256,"lsk_sha256":self.source.lsk_sha256,
                    "geometry":stkcraft_modules::releases::GEOMETRY_REVISION},
                "output":{"segments":result.as_ref().ok().map(|s|s.times.len())},"error":result.is_err()
            })
        });
        result
    }
}

impl Type1Clock {
    /// Move the clock into the verified snapshot for a long-lived host.
    /// Validation and the native reader are shared with borrowed queries.
    pub fn into_ck_snapshot(self, image: Vec<u8>, binding: CkBinding) -> Result<CkSnapshot<'static>, SpiceError> {
        let input_len = image.len();
        let source = self.source;
        let result = (|| {
            let CkSnapshot { kernel, times, .. } = self.ck_snapshot(image, binding)?;
            Ok(CkSnapshot { clock: std::borrow::Cow::Owned(self), binding, kernel, times })
        })();
        function_result("ephem::Type1Clock::into_ck_snapshot", || {
            json!({"input":{"bytes":input_len,"ck_sha256":binding.ck_sha256,"sclk_sha256":source.sclk_sha256,
                "lsk_sha256":source.lsk_sha256,"spacecraft":binding.spacecraft_id,"instrument":binding.instrument,"frame":binding.frame},
                "output":{"segments":result.as_ref().ok().map(|s|s.times.len())},"error":result.is_err()})
        });
        result
    }
}

impl CkSnapshot<'_> {
    /// File order and indices are retained. Endpoints alone do not prove coverage.
    pub fn descriptors(&self) -> &[CkDescriptorTime] {
        function_result("ephem::CkSnapshot::descriptors", || {
            json!({
                "input":{"ck_sha256":self.binding.ck_sha256,"instrument":self.binding.instrument,"frame":self.binding.frame},
                "output":{"segments":self.times.len(),"units":["encoded ticks","TDB s past J2000"]},"error":false
            })
        });
        &self.times
    }

    /// Zero tolerance in encoded ticks. A miss returns None. Requesting
    /// rates excludes segments without angular velocity. If segment priority
    /// selects a different frame, fail instead of silently relabelling it.
    pub fn pointing(&self, ticks: f64, require_rates: bool) -> Result<Option<CkPointing>, SpiceError> {
        let binding = self.binding;
        let clock = self.clock.source;
        let result = (|| {
            let et_tdb_s = self.clock.tick_to_et(ticks)?;
            let Some(p) = self
                .kernel
                .pointing(binding.instrument, ticks, 0., require_rates)
                .map_err(|_| SpiceError::Malformed("CK pointing evaluation failed"))?
            else {
                return Ok(None);
            };
            if p.reference_frame != binding.frame {
                return Err(SpiceError::Unsupported("selected CK segment requires frame conversion"));
            }
            if p.clock != ticks
                || p.angular_velocity.is_some() != require_rates
                || p.rotation.iter().flatten().chain(p.angular_velocity.iter().flatten()).any(|v| !v.is_finite())
            {
                return Err(SpiceError::Malformed("inconsistent CK pointing"));
            }
            Ok(Some(CkPointing {
                binding,
                clock,
                encoded_ticks: p.clock,
                et_tdb_s,
                reference_to_instrument: p.rotation,
                angular_velocity_rad_s: p.angular_velocity,
            }))
        })();
        function_result("ephem::CkSnapshot::pointing", || {
            json!({
                "input":{"encoded_ticks":ticks,"tolerance_ticks":0,"require_rates":require_rates,"spacecraft":binding.spacecraft_id,
                    "instrument":binding.instrument,"frame":binding.frame,"ck_sha256":binding.ck_sha256,"sclk_sha256":clock.sclk_sha256,
                    "lsk_sha256":clock.lsk_sha256,"geometry":stkcraft_modules::releases::GEOMETRY_REVISION},
                "output":{"found":result.as_ref().ok().map(Option::is_some),"pointing":result.as_ref().ok().and_then(|p|p.as_ref()).map(|p|json!({
                    "reference_to_instrument":p.reference_to_instrument,"angular_velocity_rad_s":p.angular_velocity_rad_s,
                    "et_tdb_j2000_s":p.et_tdb_s,"encoded_ticks":p.encoded_ticks}))},"error":result.is_err()
            })
        });
        result
    }
}
