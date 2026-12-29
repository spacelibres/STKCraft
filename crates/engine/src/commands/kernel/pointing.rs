//! Explicit host capability for native CK. Never infer an instrument from a
//! scenario object or interpret an ET second value as encoded ticks.
use crate::*;
use stkcraft_ephem::spice::CkSnapshot;
use stkcraft_modules::{releases, time::SclkTimeSystem};

pub(crate) struct PointingSource {
    pub(super) identity: Value,
    native_frame: i32,
    snapshot: CkSnapshot<'static>,
}

impl Engine {
    /// Install one immutable, verified native CK for the lifetime of this host.
    /// Replacing a clock or selector requires a new host. No file or scenario
    /// command can install a source on behalf of a client.
    pub fn bind_pointing(&mut self, snapshot: CkSnapshot<'static>) -> Result<String, EngineError> {
        let descriptors = snapshot.descriptors();
        let first = descriptors.first().copied();
        let count = descriptors.len();
        let result = (|| {
            if self.pointing.is_some() {
                return Err(invalid_params("native CK already bound"));
            }
            let row = first.ok_or_else(|| invalid_params("empty CK selection"))?;
            let binding = row.binding;
            let clock = row.clock;
            // The digest identifies the *evaluation*, including clock assignment,
            // selectors and provider versions. CK bytes alone are ambiguous.
            let mut hash = Sha256::new();
            for field in [
                b"stkcraft.ck.checked.v2".as_slice(),
                &binding.ck_sha256,
                &clock.sclk_sha256,
                clock.lsk_sha256.as_ref().map_or(&[][..], |v| v.as_slice()),
                &binding.spacecraft_id.to_le_bytes(),
                &binding.instrument.to_le_bytes(),
                &binding.frame.to_le_bytes(),
                releases::GEOMETRY_SHA256.as_bytes(),
                releases::TIME_SHA256.as_bytes(),
            ] {
                hash_field(&mut hash, field);
            }
            let pin = hex_digest(&hash.finalize().into());
            let identity = json!({"sha256":pin,"ckSha256":hex_digest(&binding.ck_sha256),
                "sclkSha256":hex_digest(&clock.sclk_sha256),"lskSha256":clock.lsk_sha256.as_ref().map(hex_digest),
                "spacecraft":binding.spacecraft_id,"instrument":binding.instrument,"frame":binding.frame,
                "clockSystem":match clock.parallel {SclkTimeSystem::Tdb => "TDB", SclkTimeSystem::Tdt => "TDT"},
                "descriptors":count,"geometryPackageSha256":releases::GEOMETRY_SHA256,
                "timePackageSha256":releases::TIME_SHA256,"quaternionPolicy":"checked","rateSearch":"independent"});
            self.pointing = Some(Box::new(PointingSource { identity, native_frame: binding.frame, snapshot }));
            Ok(pin)
        })();
        stkcraft_trace::function_result("engine::Engine::bind_pointing", || {
            json!({
                "input":{"descriptors":count,"binding":first.map(|row|json!({"ck":row.binding.ck_sha256,
                    "sclk":row.clock.sclk_sha256,"lsk":row.clock.lsk_sha256,"spacecraft":row.binding.spacecraft_id,
                    "instrument":row.binding.instrument,"frame":row.binding.frame}))},
                "output":{"source_sha256":result.as_ref().ok()},"error":result.as_ref().err().map(error_class)
            })
        });
        result
    }

    /// Used by session catalogs to exclude tools without a host capability.
    pub fn has_pointing_source(&self) -> bool {
        let bound = self.pointing.is_some();
        stkcraft_trace::function_result("engine::Engine::has_pointing_source", || {
            json!({
                "input":{"source":self.pointing.as_ref().map(|p|p.identity.get("sha256"))},
                "output":{"bound":bound},"error":false
            })
        });
        bound
    }
}

pub(crate) fn cmd_kernel_pointing(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result = (|| {
        let source = engine.pointing.as_ref().ok_or_else(|| invalid_params("no native CK bound by host"))?;
        let expected = params
            .get("expectedSourceSha256")
            .and_then(Value::as_str)
            .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or_else(|| invalid_params("expectedSourceSha256 must be a SHA-256 digest"))?;
        if !source.identity["sha256"].as_str().is_some_and(|s| s.eq_ignore_ascii_case(expected)) {
            return Err(EngineError::StaleAnalysis);
        }
        let expected_result = params
            .get("expectedResultSha256")
            .map(|v| {
                v.as_str()
                    .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                    .ok_or_else(|| invalid_params("expectedResultSha256 must be a SHA-256 digest"))
            })
            .transpose()?;
        let rates = optional_bool(params, "requireRates", false)?;
        let tolerance = optional_number(params, &["toleranceTicks"], 0.)?;
        let output = super::optional_kernel_integer(params, "outputFrame")?.unwrap_or(source.native_frame);
        if tolerance < 0. || !tolerance.is_finite() {
            return Err(invalid_params("expected a nonnegative finite toleranceTicks"));
        }
        // Reconstruct only validated arguments. Never echo arbitrary client
        // fields or exchange an ET budget for a derived tick request.
        let mut replay = json!({"expectedSourceSha256":source.identity["sha256"],"toleranceTicks":tolerance,
            "outputFrame":output,"requireRates":rates});
        // CK6 native gap selection can retain a rounded rate. A source pin
        // alone cannot establish that two reader histories agree. Bind the
        // normalized request and the binary64 results, independent of JSON
        // formatting and map order. This is a consistency check, not a grant.
        let mut digest = Sha256::new();
        hash_field(&mut digest, b"stkcraft.ck.result.v1");
        hash_field(&mut digest, expected.to_ascii_lowercase().as_bytes());
        digest.update(output.to_le_bytes());
        digest.update([u8::from(rates)]);
        digest.update(tolerance.to_le_bytes());
        let (tick, hit, timing) = match (params.get("encodedTicks"), params.get("requestEtTdbSeconds")) {
            (Some(_), None) => {
                if params.get("maxEtOffsetSeconds").is_some() {
                    return Err(invalid_params("maxEtOffsetSeconds requires requestEtTdbSeconds"));
                }
                let tick = required_number(params, &["encodedTicks"])?;
                if tick < 0. || !(tick + tolerance).is_finite() {
                    return Err(invalid_params("expected nonnegative encodedTicks with finite bounds"));
                }
                let q = source.snapshot.pointing_at_ticks(tick, tolerance, rates, output)?;
                replay["encodedTicks"] = json!(tick);
                digest.update([0]);
                digest.update(q.clock_et_tdb_s.to_le_bytes());
                digest.update([u8::from(q.round_trip_ticks.is_some())]);
                if let Some(back) = q.round_trip_ticks {
                    digest.update(back.to_le_bytes());
                }
                (
                    tick,
                    q.pointing,
                    json!({"tickProjection":{"etTdbSeconds":q.clock_et_tdb_s,
                    "roundTripTicks":q.round_trip_ticks,"ticksPreserved":q.ticks_preserved}}),
                )
            }
            (None, Some(_)) => {
                let et = required_number(params, &["requestEtTdbSeconds"])?;
                let limit = optional_number(params, &["maxEtOffsetSeconds"], 0.)?;
                if limit < 0. {
                    return Err(invalid_params("expected nonnegative maxEtOffsetSeconds"));
                }
                let q = source.snapshot.pointing_at_et(et, tolerance, limit, rates, output)?;
                replay["requestEtTdbSeconds"] = json!(q.request_et_tdb_s);
                replay["maxEtOffsetSeconds"] = json!(q.max_et_offset_s);
                digest.update([1]);
                for value in [q.request_et_tdb_s, q.max_et_offset_s, q.clock_et_tdb_s] {
                    digest.update(value.to_le_bytes());
                }
                (
                    q.encoded_ticks,
                    q.pointing,
                    json!({"requestEtTdbSeconds":q.request_et_tdb_s,
                    "clockEtTdbSeconds":q.clock_et_tdb_s,"clockRoundTripSeconds":q.clock_round_trip_s,
                    "maxEtOffsetSeconds":q.max_et_offset_s,"etOffsetSeconds":q.et_offset_s}),
                )
            }
            _ => return Err(invalid_params("supply exactly one of encodedTicks and requestEtTdbSeconds")),
        };
        digest.update(tick.to_le_bytes());
        digest.update([u8::from(hit.is_some())]);
        if let Some(p) = hit {
            digest.update([u8::from(p.delta_exceeds_tolerance)]);
            for value in [p.encoded_ticks, p.et_tdb_s]
                .into_iter()
                .chain(p.reference_to_instrument.into_iter().flatten())
                .chain(p.angular_velocity_rad_s.into_iter().flatten())
            {
                digest.update(value.to_le_bytes());
            }
        }
        let fingerprint = hex_digest(&digest.finalize().into());
        if expected_result.is_some_and(|s| !s.eq_ignore_ascii_case(&fingerprint)) {
            return Err(EngineError::StaleAnalysis);
        }
        replay["expectedResultSha256"] = json!(fingerprint);
        let mut response = json!({"source":source.identity,"found":hit.is_some(),"encodedTicks":tick,"toleranceTicks":tolerance,
            "outputFrame":output,"matchedTicks":hit.map(|p|p.encoded_ticks),"tickOffset":hit.map(|p|p.tick_offset),
            "windowTicks":[tick-tolerance,tick+tolerance],"deltaExceedsTolerance":hit.map(|p|p.delta_exceeds_tolerance),
            "requireRates":rates,"etTdbSeconds":hit.map(|p|p.et_tdb_s),
            "referenceToInstrument":hit.map(|p|p.reference_to_instrument),
            "angularVelocityRadS":hit.and_then(|p|p.angular_velocity_rad_s),
            "angularVelocityFrame":"reference","certified":false,"replayParams":replay});
        if let (Some(fields), Value::Object(timing)) = (response.as_object_mut(), timing) {
            fields.extend(timing);
        }
        Ok(response)
    })();
    stkcraft_trace::function_result("engine::cmd_kernel_pointing", || {
        json!({
            "input":{"source":engine.pointing.as_ref().map(|p|&p.identity),"encoded_ticks":params.get("encodedTicks").and_then(Value::as_f64),
                "request_et_tdb_j2000_s":params.get("requestEtTdbSeconds").and_then(Value::as_f64),
                "max_et_offset_s":params.get("maxEtOffsetSeconds").and_then(Value::as_f64),
                "expected_result_supplied":params.get("expectedResultSha256").is_some(),
                "require_rates":params.get("requireRates").and_then(Value::as_bool),
                "tolerance_ticks":params.get("toleranceTicks").and_then(Value::as_f64),
                "output_frame":params.get("outputFrame").and_then(Value::as_f64)},
            "output":result.as_ref().ok(),"error":result.as_ref().err().map(error_class)
        })
    });
    result
}
