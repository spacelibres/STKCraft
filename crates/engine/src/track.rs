//! Time-dependent Cartesian states for Rust callers and propagate.track.
use crate::*;
use stkcraft_scenario::{OemSample, StateInputs, resolve_for_body};

/// One geocentric position and its derivative in the requested axes.
/// The OEM window, when present, belongs to this instant alone.
#[derive(Debug, Clone, Copy, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CartesianSample {
    pub minutes: f64,
    pub epoch_tai: Epoch,
    pub position_km: [f64; 3],
    pub velocity_km_s: [f64; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oem_sample: Option<OemSample>,
}

#[derive(Debug)]
pub struct CartesianTrack {
    pub frame: Frame,
    pub points: Vec<CartesianSample>,
    /// Same source digests, TAI bounds and daily EOP evidence as the command.
    pub state_context: Value,
}

impl MissionSnapshot<'_> {
    /// Sample an Earth-owned object on the orbit report grid, including the stop.
    /// Supply signed TAI minutes from the scenario epoch or None for the analysis period.
    /// Step in TAI seconds. At most MAX_REPORT_ROWS samples, including both bounds.
    pub fn cartesian_track(
        &self,
        name: &str,
        frame: Frame,
        interval_minutes: Option<(f64, f64)>,
        sample_seconds: f64,
    ) -> Result<CartesianTrack, EngineError> {
        let mut source = None;
        let mut span = interval_minutes;
        let result: Result<CartesianTrack, EngineError> = (|| {
            let scene = self.engine.require_scenario()?;
            if frame.is_local() {
                return Err(invalid_params("frame: Cartesian tracks require global axes"));
            }
            let (start, stop) = match interval_minutes {
                Some(pair) => pair,
                None => scene.analysis_minutes()?,
            };
            span = Some((start, stop));
            if !(0.0..=MAX_TRACK_MINUTES).contains(&(stop - start)) || sample_seconds > MAX_TRACK_STEP_MINUTES * 60. {
                return Err(invalid_params("Cartesian tracks allow up to 7 days and a step of at most 86400 seconds"));
            }
            let first = scene.state_identity(name, start)?;
            source = Some((first.object_id, first.position_source_id));
            // Host ephemerides and element orbits require per-sample host and GM evidence.
            if first.parent_body != BodyId::Earth || matches!(first.inputs, StateInputs::Elements { .. } | StateInputs::Spk { .. }) {
                return Err(invalid_params("Cartesian tracks require Earth surface, TLE or Earth OEM sources"));
            }
            let end = scene.time_at(stop)?;
            // A distant epoch can lose nanoseconds at the public f64 minute boundary.
            if interval_minutes.is_none() && (first.epoch_tai != scene.start || end != scene.stop) {
                return Err(invalid_params("analysis period cannot be represented exactly as TAI minutes"));
            }
            let request = ReportRequest { kind: ReportKind::Orbit, target: name.to_owned(), from_minutes: start, to_minutes: stop };
            let times = stkcraft_report::orbit::grid(scene, &request, Some(sample_seconds))?;
            self.engine.check_oem_interval(name, start, stop)?;
            let mut state_context = state_context(self.engine, frame, &first, None, end)?;
            state_context["track"] = json!({"mode":"cartesian","sampleSeconds":sample_seconds,"fromMinutes":start,
                "requestedStopMinutes":stop,"lastSampleMinutes":stop,"positionUnit":"km","velocityUnit":"km/s","inclusiveStop":true});
            let resolve = |n: &str, axes, t| self.mission_state(n, axes, t);
            let mut points = Vec::with_capacity(times.len());
            for minutes in times {
                let state = resolve_for_body(scene, &resolve, name, frame, minutes, BodyId::Earth)?;
                points.push(CartesianSample {
                    minutes,
                    epoch_tai: state.identity.epoch_tai,
                    position_km: [state.position.x, state.position.y, state.position.z],
                    velocity_km_s: [state.velocity.x, state.velocity.y, state.velocity.z],
                    oem_sample: state.identity.oem_sample,
                });
            }
            Ok(CartesianTrack { frame, points, state_context })
        })();
        stkcraft_trace::function_result("engine::MissionSnapshot::cartesian_track", || {
            json!({"input":{"object_id":source.map(|s|s.0),"position_source_id":source.map(|s|s.1),
                "analysis_period":interval_minutes.is_none(),"span_min":span,"sample_s":sample_seconds,
                "time_scale":"TAI","frame":frame.as_str(),"origin":"geocentric"},
                "output":result.as_ref().ok().map(|v|json!({"points":v.points.len(),"units":["km","km/s"],
                    "input_sha256":v.state_context.pointer("/sources/0/inputSha256"),"eop_sha256":v.state_context.get("eopSha256")})),
                "error":result.as_ref().err().map(error_class)})
        });
        result
    }
}
