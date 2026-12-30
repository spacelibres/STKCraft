//! Earth-only lighting from one immutable, geocentric mission snapshot.
use crate::*;
use stkcraft_access::{
    AccessError,
    lighting::{Solution, solve},
};
use stkcraft_astro::{LunisolarSource, earth_lighting};
use stkcraft_modules::propagation::lunisolar as model;
use stkcraft_report::lighting::{LightingTable, table};
use stkcraft_trace::function_result;

/// Explicit solar ephemeris selection. A failed DE440s lookup never falls
/// through to the low precision analytic preview.
#[derive(Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum SunSource {
    #[default]
    De440s,
    AnalyticPreview,
}

#[derive(Debug)]
pub struct LightingTimes {
    pub solution: Solution,
    pub table: LightingTable,
    pub state_context: Value,
}

impl MissionSnapshot<'_> {
    /// Intervals for an Earth satellite. Bounds are signed TAI minutes
    /// from the scenario epoch. None uses the exact analysis period.
    pub fn lighting_times(
        &self,
        name: &str,
        span: Option<(f64, f64)>,
        settings: AccessSettings,
        source: SunSource,
    ) -> Result<LightingTimes, EngineError> {
        let mut object_id = None;
        let result: Result<LightingTimes, EngineError> = (|| {
            let scene = self.engine.require_scenario()?;
            let Some(ObjectRef::Satellite(sat)) = scene.object(name) else { return Err(invalid_params("lighting requires a satellite")) };
            if sat.body != BodyId::Earth {
                return Err(invalid_params("lighting requires an Earth satellite"));
            }
            let (a, b) = match span {
                Some(pair) => pair,
                None => scene.analysis_minutes()?,
            };
            if !(a.is_finite() && b.is_finite() && a < b && b - a <= MAX_TRACK_MINUTES) {
                return Err(invalid_params("lighting requires a positive interval of at most seven days"));
            }
            settings.validate()?;
            let first = scene.state_identity(name, a)?;
            object_id = Some(first.object_id);
            let start = first.epoch_tai;
            let stop = scene.time_at(b)?;
            if span.is_none() && (start != scene.start || stop != scene.stop) {
                return Err(invalid_params("analysis period loses TAI nanoseconds"));
            }
            self.engine.check_oem_interval(name, a, b)?;
            let mut context = state_context(self.engine, Frame::Icrf, &first, None, stop)?;
            let sun = match source {
                SunSource::De440s => self.engine.verified_solar_source()?,
                SunSource::AnalyticPreview => LunisolarSource::AnalyticPreview,
            };
            let resolve = |n: &str, axes, t| self.mission_state(n, axes, t);
            let solution = solve(start, stop, settings, |epoch| {
                let offset = epoch.duration_since(scene.epoch).map_err(|_| AccessError::InvalidRequest("TAI offset overflow"))?;
                let minutes = offset.seconds_f64() / 60.;
                let state = stkcraft_scenario::resolve_for_body(scene, &resolve, name, Frame::Icrf, minutes, BodyId::Earth)?;
                if state.identity.epoch_tai != epoch || state.identity.object_id != first.object_id {
                    return Err(AccessError::InvalidRequest("lighting state identity or epoch mismatch"));
                }
                let (position, _) = sun.positions(epoch, false).map_err(|_| AccessError::InvalidRequest("solar ephemeris unavailable"))?;
                earth_lighting(state.position, position).map(|v| v.phase).map_err(|_| AccessError::InvalidRequest("invalid lighting geometry"))
            })?;
            let data = table(scene.epoch, &solution)?;
            let formulas = geometry_references(&[("access.event.bracket", solution.intervals.len() > 1), ("access.window.duration", true)])?;
            context["lighting"] = json!({
                "model":model::LIGHTING_ID,"sunSource":sun.name(),"scenarioEpochTai":scene.epoch,
                "earthRadiusKm":stkcraft_math::WGS84_A_KM,"sunRadiusKm":model::SUN_RADIUS_KM,
                "occultingBody":"earth","shape":"sphere","atmosphere":false,"lightTime":false,
                "geometryPackageSha256":modules::releases::GEOMETRY_SHA256,
                "contactLemma":model::LIGHTING_LEMMA,"proofScope":"angular inequalities only","algorithmStatus":"unproved",
                "stepSeconds":settings.step_seconds,"discoveryStepNs":solution.discovery_step_ns.to_string(),
                "toleranceSeconds":settings.tolerance_seconds,"toleranceNs":solution.tolerance_ns.to_string(),
                "evaluations":solution.evaluations,"refinements":solution.refinements,
                "completeness":"unverified","timing":{"scope":"conditionalOnDetectedCrossing","formulas":formulas},
                "software":env!("CARGO_PKG_VERSION")
            });
            if matches!(source, SunSource::De440s) {
                context["lighting"]["spkSha256"] = json!(model::SPK_SHA256);
                context["lighting"]["lskSha256"] = json!(model::LSK_SHA256);
                context["lighting"]["tdbToTtScale"] = json!(model::TDB_TO_TT_SCALE);
            }
            let mut h = Sha256::new();
            serde_json::to_writer(&mut h, &(&context, &data.intervals, &data.sections)).map_err(|_| EngineError::AnalysisWorker)?;
            context["lighting"]["contextSha256"] = json!(format!("{:x}", h.finalize()));
            Ok(LightingTimes { solution, table: data, state_context: context })
        })();
        function_result("engine::MissionSnapshot::lighting_times", || {
            json!({"input":{"object_id":object_id,"span_min":span,
            "time_scale":"TAI","frame":"ICRF","step_s":settings.step_seconds,"tolerance_s":settings.tolerance_seconds,"sun_source":source},
            "output":result.as_ref().ok().map(|v|json!({"rows":v.solution.intervals.len(),"context":v.state_context.pointer("/lighting/contextSha256")})),
            "error":result.as_ref().err().map(error_class)})
        });
        result
    }
}

pub(crate) fn generate(engine: &mut Engine, p: &Value) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        if !p.as_object().is_some_and(|m| {
            m.keys().all(|k| {
                matches!(
                    k.as_str(),
                    "kind"
                        | "target"
                        | "fromMinutes"
                        | "toMinutes"
                        | "stepSeconds"
                        | "toleranceSeconds"
                        | "format"
                        | "path"
                        | "expectedContextSha256"
                        | "sunSource"
                )
            })
        }) {
            return Err(invalid_params("unexpected lighting report option"));
        }
        let name = string_param(p, "target")?;
        let source = match p.get("sunSource") {
            Some(value) => serde_json::from_value(value.clone()).map_err(|_| invalid_params("sunSource requires de440s or analyticPreview"))?,
            None => SunSource::default(),
        };
        if p.get("format").is_some_and(|v| !v.is_string()) {
            return Err(invalid_params("invalid report format"));
        }
        let format = report_format_param(p, "txt")?;
        let expected = p
            .get("expectedContextSha256")
            .map(|v| {
                v.as_str()
                    .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                    .ok_or_else(|| invalid_params("expectedContextSha256 requires SHA-256"))
            })
            .transpose()?;
        let scene = engine.require_scenario()?;
        let settings = AccessSettings {
            step_seconds: optional_number(p, &["stepSeconds"], scene.access.step_seconds)?,
            tolerance_seconds: optional_number(p, &["toleranceSeconds"], scene.access.tolerance_seconds)?,
        };
        let span = if p.get("fromMinutes").is_some() || p.get("toMinutes").is_some() {
            let (a, b) = scene.analysis_minutes()?;
            if (p.get("fromMinutes").is_none() && scene.time_at(a)? != scene.start)
                || (p.get("toMinutes").is_none() && scene.time_at(b)? != scene.stop)
            {
                return Err(invalid_params("analysis bound loses TAI nanoseconds"));
            }
            Some((optional_number(p, &["fromMinutes"], a)?, optional_number(p, &["toMinutes"], b)?))
        } else {
            None
        };
        let LightingTimes { table: LightingTable { report, intervals, sections }, state_context: context, solution } =
            engine.mission_snapshot().lighting_times(name, span, settings, source)?;
        let hash = context.pointer("/lighting/contextSha256").and_then(Value::as_str).ok_or(EngineError::AnalysisWorker)?;
        if expected.is_some_and(|s| !hash.eq_ignore_ascii_case(s)) {
            return Err(EngineError::StaleAnalysis);
        }
        let model = context.pointer("/lighting/sunSource").and_then(Value::as_str).ok_or(EngineError::AnalysisWorker)?;
        let id = context.pointer("/sources/0/objectId").and_then(Value::as_u64).ok_or(EngineError::AnalysisWorker)?;
        let mut content = format!(
            "# {} objectId={id} geocentric ICRF sunSource={model} sphericalEarth geometricSun accuracy=unverified completeness=unverified\n# epochTaiNs={} discoveryStepNs={} toleranceNs={} contextSha256={hash} blankRadius=clipped durationBounds=conditional\n",
            model::LIGHTING_ID,
            scene.epoch.tai_nanoseconds(),
            solution.discovery_step_ns,
            solution.tolerance_ns
        );
        if matches!(source, SunSource::De440s) {
            content.push_str(&format!("# spkSha256={} lskSha256={}\n", model::SPK_SHA256, model::LSK_SHA256));
        }
        content.push_str(&daily_eop_comment(&context));
        content.push_str(&if format == "csv" { to_csv(&report) } else { to_txt(&report) });
        let mut response = json!({"kind":"lighting","target":name,"format":format,"count":intervals.len(),"eopSource":eop_source(scene)});
        response["title"] = Value::String(report.title);
        response["columns"] = json!(report.columns);
        response["rows"] = json!(report.rows);
        response["intervals"] = Value::Array(intervals);
        response["sections"] = sections;
        response["stateContext"] = context;
        if p.get("path").is_some() {
            let path = report_path(p)?;
            engine.check_source_output(&path)?;
            response["bytes"] = json!(engine.analysis.write_output(&path, content.as_bytes())?);
            response["path"] = json!(path.display().to_string());
        }
        response["content"] = Value::String(content);
        Ok(response)
    })();
    function_result("engine::lighting::generate", || {
        json!({"input":{"pinned":p.get("expectedContextSha256").is_some(),"export":p.get("path").is_some(),
        "time_scale":"TAI","frame":"ICRF"},"output":result.as_ref().ok().map(|v|json!({"rows":v.get("count"),
        "context":v.pointer("/stateContext/lighting/contextSha256")})),"error":result.as_ref().err().map(error_class)})
    });
    result
}
