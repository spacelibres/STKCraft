//! Native CK snapshots. The host binds identity and time. GeoCalc owns
//! segment priority, native encoded-tick evaluation and quaternion checks.
//! NAIF CK Required Reading and CKGP / CKGPAV specify the rotation direction
//! and the distinction between a miss and a query failure.
use super::{CkBinding, CkDescriptorTime, ClockSource, SpiceError, Type1Clock};
use crate::spice::{MAX_BINARY_KERNEL_MEMORY_BYTES, daf::MAX_DAF_SUMMARIES};
use sha2::{Digest, Sha256};
use stkcraft_mathlib::exact::within_distance;
use stkcraft_modules::geometry::CkKernel;
use stkcraft_trace::{function_result, json};

/// A verified CK image tied to the clock used to interpret its ticks.
/// Descriptors can overlap or contain gaps. Query the native reader to
/// establish availability. No path lookup or clock selection occurs later.
pub struct CkSnapshot<'a> {
    clock: std::borrow::Cow<'a, Type1Clock>,
    binding: CkBinding,
    kernel: CkKernel,
    rate_kernel: Option<CkKernel>,
    single_frame: bool,
    pub(super) times: Vec<CkDescriptorTime>,
}

/// A tick-domain lookup and a diagnostic projection via SCT2E / SCE2C.
/// Only the original tick is used to search the CK, even on a miss.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CkTickQuery {
    pub encoded_ticks: f64,
    /// Request time in TDB seconds past J2000, independent of a selected sample.
    pub clock_et_tdb_s: f64,
    /// None when the forward projection has no valid continuous inverse.
    pub round_trip_ticks: Option<f64>,
    /// Numerical equality of encoded ticks. This does not certify CK coverage.
    pub ticks_preserved: bool,
    pub pointing: Option<CkPointing>,
}

/// ET request and clock conversion are retained even on a CK miss.
/// The signed offsets are for reporting. Acceptance uses exact integer
/// comparisons of the finite binary64 epochs, before any subtraction rounds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CkEpochQuery {
    /// TDB seconds past J2000 supplied by the caller.
    pub request_et_tdb_s: f64,
    pub max_et_offset_s: f64,
    /// Continuous inverse SCLK result before CK selection.
    pub encoded_ticks: f64,
    pub clock_et_tdb_s: f64,
    /// Clock round trip minus original request, in seconds.
    pub clock_round_trip_s: f64,
    /// Matched ET minus original request in seconds. None on a miss.
    pub et_offset_s: Option<f64>,
    pub pointing: Option<CkPointing>,
}

/// A single pointing in the requested output axes. The host binding always
/// identifies the native frame, even after a constant inertial transformation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CkPointing {
    pub binding: CkBinding,
    pub clock: ClockSource,
    pub requested_ticks: f64,
    pub tolerance_ticks: f64,
    /// Selected tick minus request, in encoded ticks (not seconds).
    pub tick_offset: f64,
    /// Exact distance between the binary64 ticks exceeds the supplied radius.
    /// Both a rounded endpoint and a rounded subtraction can hide an excess.
    pub delta_exceeds_tolerance: bool,
    pub reference_frame: i32,
    /// Actual tick selected by GeoCalc, which can differ from the request.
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
            // GeoCalc's native query mode shares a search cache across clones. A previous
            // rates-only search can otherwise mask a higher-priority segment
            // without rates. Retain two readers only for mixed instruments.
            let kernel = CkKernel::from_bytes(image.clone()).map_err(|_| SpiceError::Malformed("invalid CK directory"))?.with_checked_quaternions();
            if kernel.segments().len() > MAX_DAF_SUMMARIES {
                return Err(SpiceError::Malformed("too many CK descriptors"));
            }
            let mut times = Vec::new();
            let (mut with_rates, mut without_rates, mut single_frame) = (false, false, true);
            for (index, segment) in kernel.segments().iter().enumerate() {
                if segment.start_ticks < 0. {
                    return Err(SpiceError::Malformed("negative CK descriptor tick"));
                }
                if segment.instrument != binding.instrument {
                    continue;
                }
                with_rates |= segment.has_angular_velocity;
                without_rates |= !segment.has_angular_velocity;
                if segment.reference_frame == binding.frame {
                    times.push(self.descriptor_time(
                        binding,
                        index,
                        segment.data_type,
                        segment.has_angular_velocity,
                        [segment.start_ticks, segment.end_ticks],
                    )?);
                } else {
                    single_frame = false;
                }
            }
            if times.is_empty() {
                return Err(SpiceError::OutOfRange);
            }
            let rate_kernel = if with_rates && without_rates {
                Some(CkKernel::from_bytes(image).map_err(|_| SpiceError::Malformed("invalid CK rate directory"))?.with_checked_quaternions())
            } else {
                None
            };
            Ok(CkSnapshot { clock: std::borrow::Cow::Borrowed(self), binding, kernel, rate_kernel, single_frame, times })
        })();
        function_result("ephem::Type1Clock::ck_snapshot", || {
            json!({
                "input":{"bytes":len,"ck_sha256":binding.ck_sha256,"spacecraft":binding.spacecraft_id,"instrument":binding.instrument,
                    "frame":binding.frame,"sclk_sha256":self.source.sclk_sha256,"lsk_sha256":self.source.lsk_sha256,
                    "geometry":stkcraft_modules::releases::GEOMETRY_REVISION},
                "output":{"segments":result.as_ref().ok().map(|s|s.times.len()),"separate_rate_search":result.as_ref().ok().map(|s|s.rate_kernel.is_some()),
                    "single_frame":result.as_ref().ok().map(|s|s.single_frame)},"error":result.is_err()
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
            let CkSnapshot { kernel, rate_kernel, single_frame, times, .. } = self.ck_snapshot(image, binding)?;
            Ok(CkSnapshot { clock: std::borrow::Cow::Owned(self), binding, kernel, rate_kernel, single_frame, times })
        })();
        function_result("ephem::Type1Clock::into_ck_snapshot", || {
            json!({"input":{"bytes":input_len,"ck_sha256":binding.ck_sha256,"sclk_sha256":source.sclk_sha256,
                "lsk_sha256":source.lsk_sha256,"spacecraft":binding.spacecraft_id,"instrument":binding.instrument,"frame":binding.frame},
                "output":{"segments":result.as_ref().ok().map(|s|s.times.len())},"error":result.is_err()})
        });
        result
    }
}

// Both public query forms keep the same opt-in, path-free diagnostic contract.
macro_rules! trace_pointing {
    ($name:literal, $snapshot:expr, $ticks:expr, $tolerance:expr, $frame:expr, $rates:expr, $result:expr) => {
        function_result($name, || {
            let (binding,clock,ticks,tolerance,output_frame,require_rates,result) = ($snapshot.binding,$snapshot.clock.source,$ticks,$tolerance,$frame,$rates,&$result);
            json!({
                "input":{"encoded_ticks":ticks,"tolerance_ticks":tolerance,"output_frame":output_frame,"require_rates":require_rates,"spacecraft":binding.spacecraft_id,
                    "instrument":binding.instrument,"frame":binding.frame,"ck_sha256":binding.ck_sha256,"sclk_sha256":clock.sclk_sha256,
                    "lsk_sha256":clock.lsk_sha256,"geometry":stkcraft_modules::releases::GEOMETRY_REVISION},
                "output":{"found":result.as_ref().ok().map(Option::is_some),"pointing":result.as_ref().ok().and_then(|p|p.as_ref()).map(|p|json!({
                    "reference_to_instrument":p.reference_to_instrument,"angular_velocity_rad_s":p.angular_velocity_rad_s,
                    "et_tdb_j2000_s":p.et_tdb_s,"encoded_ticks":p.encoded_ticks,"tick_offset":p.tick_offset,
                    "delta_exceeds_tolerance":p.delta_exceeds_tolerance}))},"error":result.is_err()
            })
        });
    };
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
        let result = self.pointing_in(ticks, 0., require_rates, self.binding.frame);
        trace_pointing!("ephem::CkSnapshot::pointing", self, ticks, 0, self.binding.frame, require_rates, result);
        result
    }

    /// Query by TDB seconds past J2000 via the bound type-1 clock. The
    /// tick tolerance controls CK search only. Both the clock round trip
    /// and the selected epoch must independently meet the inclusive ET
    /// limit. A failed check is an error, never a miss or a fallback search.
    pub fn pointing_at_et(
        &self,
        request_et_tdb_s: f64,
        tolerance_ticks: f64,
        max_et_offset_s: f64,
        require_rates: bool,
        output_frame: i32,
    ) -> Result<CkEpochQuery, SpiceError> {
        let result = (|| {
            if !request_et_tdb_s.is_finite() || !max_et_offset_s.is_finite() || max_et_offset_s < 0. {
                return Err(SpiceError::Unsupported("expected finite ET and a nonnegative finite ET limit"));
            }
            // Compare both epochs to the original ET before rounding a difference.
            let checked_offset = |epoch: f64, reason: &'static str| {
                if !within_distance(epoch, request_et_tdb_s, max_et_offset_s).ok_or(SpiceError::OutOfRange)? {
                    return Err(SpiceError::Unsupported(reason));
                }
                Ok(epoch - request_et_tdb_s)
            };
            let encoded_ticks = self.clock.et_to_tick(request_et_tdb_s)?;
            // The inverse can cross a coefficient boundary. Never assume
            // the forward result equals the original epoch (ck_et_gap).
            let clock_et_tdb_s = self.clock.tick_to_et(encoded_ticks)?;
            let clock_round_trip_s = checked_offset(clock_et_tdb_s, "SCLK round trip exceeds maxEtOffsetSeconds")?;
            let pointing = self.pointing_in(encoded_ticks, tolerance_ticks, require_rates, output_frame)?;
            let et_offset_s = pointing.map(|p| checked_offset(p.et_tdb_s, "CK epoch exceeds maxEtOffsetSeconds")).transpose()?;
            Ok(CkEpochQuery { request_et_tdb_s, max_et_offset_s, encoded_ticks, clock_et_tdb_s, clock_round_trip_s, et_offset_s, pointing })
        })();
        function_result("ephem::CkSnapshot::pointing_at_et", || {
            json!({
                "input":{"request_et_tdb_j2000_s":request_et_tdb_s,"tolerance_ticks":tolerance_ticks,"max_et_offset_s":max_et_offset_s,
                    "require_rates":require_rates,"frame":self.binding.frame,"output_frame":output_frame,
                    "spacecraft":self.binding.spacecraft_id,"instrument":self.binding.instrument,"ck_sha256":self.binding.ck_sha256,
                    "sclk_sha256":self.clock.source.sclk_sha256,"lsk_sha256":self.clock.source.lsk_sha256},
                "output":result.as_ref().ok().map(|q|json!({"encoded_ticks":q.encoded_ticks,"clock_et_tdb_j2000_s":q.clock_et_tdb_s,
                    "clock_round_trip_s":q.clock_round_trip_s,"found":q.pointing.is_some(),"et_offset_s":q.et_offset_s,
                    "matched_et_tdb_j2000_s":q.pointing.map(|p|p.et_tdb_s)})),
                "error":result.is_err()
            })
        });
        result
    }

    /// Audit whether changing the time domain would preserve the input.
    /// An unavailable inverse does not invalidate a native tick query.
    pub fn pointing_at_ticks(&self, ticks: f64, tolerance: f64, require_rates: bool, output_frame: i32) -> Result<CkTickQuery, SpiceError> {
        let result: Result<_, SpiceError> = (|| {
            let pointing = self.pointing_in(ticks, tolerance, require_rates, output_frame)?;
            let clock_et_tdb_s = match pointing {
                Some(p) if p.encoded_ticks == ticks => p.et_tdb_s,
                _ => self.clock.tick_to_et(ticks)?,
            };
            let round_trip_ticks = self.clock.et_to_tick(clock_et_tdb_s).ok();
            let ticks_preserved = round_trip_ticks == Some(ticks);
            Ok(CkTickQuery { encoded_ticks: ticks, clock_et_tdb_s, round_trip_ticks, ticks_preserved, pointing })
        })();
        function_result("ephem::CkSnapshot::pointing_at_ticks", || {
            let (binding, clock) = (self.binding, self.clock.source);
            json!({
                "input":{"encoded_ticks":ticks,"tolerance_ticks":tolerance,"output_frame":output_frame,"require_rates":require_rates,
                    "spacecraft":binding.spacecraft_id,"instrument":binding.instrument,"frame":binding.frame,"ck_sha256":binding.ck_sha256,
                    "sclk_sha256":clock.sclk_sha256,"lsk_sha256":clock.lsk_sha256},
                "output":result.as_ref().ok().map(|q|json!({"clock_et_tdb_j2000_s":q.clock_et_tdb_s,
                    "round_trip_ticks":q.round_trip_ticks,"ticks_preserved":q.ticks_preserved,"found":q.pointing.is_some(),
                    "matched_ticks":q.pointing.map(|p|p.encoded_ticks)})), "error":result.is_err()
            })
        });
        result
    }

    /// Search in continuous encoded SCLK ticks. CKGP and CKGPAV can select
    /// a nearby record in a higher priority segment. Report its own epoch.
    /// Only built-in inertial axes can be selected instead of the native axes.
    pub fn pointing_in(&self, ticks: f64, tolerance: f64, require_rates: bool, output_frame: i32) -> Result<Option<CkPointing>, SpiceError> {
        let binding = self.binding;
        let clock = self.clock.source;
        let result = (|| {
            let (lower, upper) = (ticks - tolerance, ticks + tolerance);
            if ticks < 0. || tolerance < 0. || !lower.is_finite() || !upper.is_finite() {
                return Err(SpiceError::OutOfRange);
            }
            let requested_et = self.clock.tick_to_et(ticks)?;
            let reader = if require_rates { self.rate_kernel.as_ref().unwrap_or(&self.kernel) } else { &self.kernel };
            let native = output_frame == binding.frame;
            // A conversion must not hide a winning segment in a different
            // native frame. The provider returns only the converted frame ID.
            let candidate = if native {
                reader.pointing(binding.instrument, ticks, tolerance, require_rates)
            } else if !self.single_frame || !(1..=21).contains(&binding.frame) || !(1..=21).contains(&output_frame) {
                return Err(SpiceError::Unsupported("CK conversion requires one native inertial frame and a built-in inertial output"));
            } else if require_rates {
                reader.ckgpav(binding.instrument, ticks, tolerance, output_frame)
            } else {
                reader.ckgp(binding.instrument, ticks, tolerance, output_frame)
            };
            let Some(p) = candidate.map_err(|_| SpiceError::Malformed("CK pointing evaluation failed"))? else {
                return Ok(None);
            };
            if p.reference_frame != output_frame {
                return Err(SpiceError::Unsupported("selected CK segment requires frame conversion"));
            }
            // Audit the closed binary64 window, without adding an epsilon.
            // Subtracting the returned tick again can round differently.
            if !(lower..=upper).contains(&p.clock)
                || p.angular_velocity.is_some() != require_rates
                || p.rotation.iter().flatten().chain(p.angular_velocity.iter().flatten()).any(|v| !v.is_finite())
            {
                return Err(SpiceError::Malformed("inconsistent CK pointing"));
            }
            let et_tdb_s = if p.clock == ticks { requested_et } else { self.clock.tick_to_et(p.clock)? };
            let tick_offset = p.clock - ticks;
            Ok(Some(CkPointing {
                binding,
                clock,
                requested_ticks: ticks,
                tolerance_ticks: tolerance,
                tick_offset,
                delta_exceeds_tolerance: !within_distance(p.clock, ticks, tolerance).ok_or(SpiceError::OutOfRange)?,
                reference_frame: output_frame,
                encoded_ticks: p.clock,
                et_tdb_s,
                reference_to_instrument: p.rotation,
                angular_velocity_rad_s: p.angular_velocity,
            }))
        })();
        trace_pointing!("ephem::CkSnapshot::pointing_in", self, ticks, tolerance, output_frame, require_rates, result);
        result
    }
}
