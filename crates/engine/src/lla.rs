//! Geometric WGS84 reports. All velocities arrive in rotating axes from
//! the mission resolver, including its Earth rotation derivative.
use crate::*;
use stkcraft_scenario::OemSample;
use stkcraft_trace::function_result;

const MODEL: &str = "lla-heading-wgs84-v1";

/// Detic coordinates in degrees, kilometres and TAI seconds. Longitude
/// is east positive. Azimuth is clockwise from local geodetic north.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LlaSample {
    pub minutes: f64,
    pub epoch_tai: Epoch,
    pub lat_deg: f64,
    pub lon_deg: Option<f64>,
    pub alt_km: f64,
    pub lat_rate_deg_s: Option<f64>,
    pub lon_rate_deg_s: Option<f64>,
    pub alt_rate_km_s: f64,
    pub azimuth_deg: Option<f64>,
    pub elevation_deg: Option<f64>,
    pub horizontal_speed_km_s: f64,
    pub speed_km_s: f64,
    pub subpoint_speed_km_s: f64,
    /// Centric coordinates of the WGS84 foot, not the spacecraft radius vector.
    pub centric_lat_deg: f64,
    pub centric_lon_deg: Option<f64>,
    pub subpoint_radius_km: f64,
}

#[derive(Clone, Copy, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LlaPoint {
    #[serde(flatten)]
    pub sample: LlaSample,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oem_sample: Option<OemSample>,
}

#[derive(Debug)]
pub struct LlaTrack {
    pub points: Vec<LlaPoint>,
    pub state_context: Value,
}

fn project(point: CartesianSample) -> Result<LlaPoint, EngineError> {
    let result = (|| {
        let [x, y, z] = point.position_km;
        let [vx, vy, vz] = point.velocity_km_s;
        let state = stkcraft_frames::itrf_geodetic(stkcraft_math::Vec3::new(x, y, z), stkcraft_math::Vec3::new(vx, vy, vz))
            .ok_or_else(|| invalid_params("LLA requires a well-defined WGS84 surface normal"))?;
        let m = state.motion;
        let s = LlaSample {
            minutes: point.minutes,
            epoch_tai: point.epoch_tai,
            lat_deg: state.latitude_rad.to_degrees(),
            lon_deg: state.longitude_rad.map(f64::to_degrees),
            alt_km: state.height_km,
            lat_rate_deg_s: m.latitude_rate.map(f64::to_degrees),
            lon_rate_deg_s: m.longitude_rate.map(f64::to_degrees),
            alt_rate_km_s: m.height_rate,
            azimuth_deg: m.azimuth.map(f64::to_degrees),
            elevation_deg: m.elevation.map(f64::to_degrees),
            horizontal_speed_km_s: m.horizontal_speed,
            speed_km_s: m.speed,
            subpoint_speed_km_s: m.subpoint_speed,
            centric_lat_deg: m.centric_latitude.to_degrees(),
            // WGS84 is axially symmetric. Its normal and foot share a meridian.
            centric_lon_deg: state.longitude_rad.map(f64::to_degrees),
            subpoint_radius_km: m.subpoint_radius,
        };
        if [s.lat_rate_deg_s, s.lon_rate_deg_s].into_iter().flatten().any(|v| !v.is_finite()) {
            return Err(invalid_params("LLA angular rate out of range"));
        }
        Ok(LlaPoint { sample: s, oem_sample: point.oem_sample })
    })();
    function_result("engine::lla::project", || {
        json!({"input":{"frame":"ITRF","tai":point.epoch_tai.parts().ok(),
        "position_km":point.position_km,"velocity_km_s":point.velocity_km_s,"oem":point.oem_sample},
        "output":result.as_ref().ok().map(|p|p.sample),"error":result.as_ref().err().map(error_class)})
    });
    result
}

#[cfg(test)]
#[test]
fn subpoint_contract_projection_rejects_ambiguous_normals_and_keeps_poles() -> Result<(), EngineError> {
    use stkcraft_math::{WGS84_A_KM, WGS84_F};
    let at = |position_km| {
        project(CartesianSample { minutes: 0., epoch_tai: Epoch::from_tai_nanoseconds(0), position_km, velocity_km_s: [0.; 3], oem_sample: None })
    };
    let fold = WGS84_A_KM * WGS84_F * (2. - WGS84_F);
    assert!(at([0.; 3]).is_err());
    assert!(at([0.5 * fold, 0., 0.]).is_err());
    let b = WGS84_A_KM * (1. - WGS84_F);
    for sign in [-1., 1.] {
        let p = at([0., 0., sign * b])?.sample;
        assert_eq!(p.lat_deg, sign * 90.);
        assert!(p.alt_km.abs() < 1e-9);
        assert!(p.lon_deg.is_none() && p.centric_lon_deg.is_none());
        assert!(p.lon_rate_deg_s.is_none() && p.lat_rate_deg_s.is_none() && p.azimuth_deg.is_none());
    }
    Ok(())
}

/// The command and environment adapters must agree on the datum and on
/// when a longitude actually exists. Do not round-trip stored sites via ITRF.
pub(crate) struct GeodeticPoint {
    pub identity: stkcraft_scenario::StateIdentity,
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub alt_km: f64,
    pub longitude_defined: bool,
    pub context: Value,
}

impl Engine {
    pub(crate) fn geodetic_point(&self, name: &str, minutes: f64) -> Result<GeodeticPoint, EngineError> {
        let result = (|| {
            if !minutes.is_finite() {
                return Err(invalid_params("minutes: expected a finite number"));
            }
            let scenario = self.require_scenario()?;
            let object = scenario.object(name).ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.to_string())))?;
            let (identity, method, lat_deg, lon_deg, alt_km, longitude_defined) = match object {
                ObjectRef::Facility(_) | ObjectRef::Target(_) => {
                    // A stored site is already specified in its owner's coordinates.
                    // No forward conversion, Earth rotation or inverse was performed.
                    let (lat, lon, h) = scenario.object_subpoint(name, minutes)?;
                    let mut id = scenario.state_identity(name, minutes)?;
                    id.origin = stkcraft_scenario::StateOrigin::BodyFixed(id.parent_body);
                    (id, GeodeticMethod::Stored, lat, lon, h, lat.abs() < 90.)
                }
                ObjectRef::Sensor(_) | ObjectRef::Constellation(_) | ObjectRef::Chain(_) => {
                    return Err(EngineError::Scenario(ScenarioError::NoState(name.to_string())));
                }
                ObjectRef::Satellite(satellite) => {
                    if satellite.body != BodyId::Earth {
                        return Err(invalid_params("geodetic subpoint is available only for Earth-owned satellites"));
                    }
                    let state = self.mission_snapshot().mission_state_body_fixed(name, minutes)?;
                    // A failed inverse must not become a successful JSON response
                    // with null latitude or altitude.
                    let p = state.position;
                    let [lat, lon, alt] = stkcraft_mathlib::formulas::frames::ecef_to_geodetic(p.x, p.y, p.z)
                        .ok_or_else(|| invalid_params("WGS84 inverse failed at this position"))?;
                    (state.identity, GeodeticMethod::Inverse, lat.to_degrees(), lon.to_degrees(), alt, p.x != 0. || p.y != 0.)
                }
            };
            let mut context = state_context(self, Frame::Fixed, &identity, None, identity.epoch_tai)?;
            geodetic_evidence(&mut context, method)?;
            Ok(GeodeticPoint { identity, lat_deg, lon_deg, alt_km, longitude_defined, context })
        })();
        function_result("engine::Engine::geodetic_point", || {
            json!({
                "input":{"minutes_tai":minutes},
                "output":result.as_ref().ok().map(|v|json!({"epoch_tai":v.identity.epoch_tai.parts().ok(),
                    "owner":v.identity.parent_body.naif_id(),"datum":v.context.pointer("/geodetic/datum"),
                    "lat_deg":v.lat_deg,"lon_deg":v.lon_deg,"height_km":v.alt_km,"longitude_defined":v.longitude_defined})),
                "error":result.is_err()
            })
        });
        result
    }
}

impl MissionSnapshot<'_> {
    /// Evaluate a single instant without sampling outside the ephemeris.
    /// Time is signed TAI minutes from the scenario epoch.
    pub fn lla_state(&self, name: &str, minutes: f64) -> Result<(LlaPoint, Value), EngineError> {
        let result = (|| {
            let scene = self.engine.require_scenario()?;
            let resolve = |n: &str, frame, t| self.mission_state(n, frame, t);
            let state = stkcraft_scenario::resolve_for_body(scene, &resolve, name, Frame::Itrf, minutes, BodyId::Earth)?;
            let tai = state.identity.epoch_tai;
            let mut context = state_context(self.engine, Frame::Itrf, &state.identity, None, tai)?;
            let p = state.position;
            let v = state.velocity;
            let point = project(CartesianSample {
                minutes,
                epoch_tai: tai,
                position_km: [p.x, p.y, p.z],
                velocity_km_s: [v.x, v.y, v.z],
                oem_sample: state.identity.oem_sample,
            })?;
            evidence(&mut context, scene.epoch, std::slice::from_ref(&point), None)?;
            Ok((point, context))
        })();
        function_result("engine::MissionSnapshot::lla_state", || {
            json!({"input":{"minutes":minutes,"time_scale":"TAI","frame":"ITRF"},
            "output":result.as_ref().ok().map(|(p,c)|json!({"values":p.sample,"source":c.pointer("/sources/0/inputSha256"),"context":c.pointer("/lla/contextSha256")})),
            "error":result.as_ref().err().map(error_class)})
        });
        result
    }

    /// Inclusive signed TAI bounds. None uses the exact scenario period.
    /// Shares the source restrictions and row budget of cartesian_track.
    pub fn lla_track(&self, name: &str, span: Option<(f64, f64)>, sample_seconds: f64) -> Result<LlaTrack, EngineError> {
        let result = (|| {
            let cart = self.cartesian_track(name, Frame::Itrf, span, sample_seconds)?;
            let points = cart.points.into_iter().map(project).collect::<Result<Vec<_>, _>>()?;
            let mut context = cart.state_context;
            if let Some(map) = context.as_object_mut() {
                map.remove("track");
            }
            evidence(&mut context, self.engine.require_scenario()?.epoch, &points, Some(sample_seconds))?;
            Ok(LlaTrack { points, state_context: context })
        })();
        function_result("engine::MissionSnapshot::lla_track", || {
            json!({"input":{"span_min":span,"time_scale":"TAI","frame":"ITRF","sample_s":sample_seconds},
            "output":result.as_ref().ok().map(|t|json!({"rows":t.points.len(),"source":t.state_context.pointer("/sources/0/inputSha256"),
            "context":t.state_context.pointer("/lla/contextSha256")})),"error":result.as_ref().err().map(error_class)})
        });
        result
    }
}

fn evidence(context: &mut Value, epoch: Epoch, points: &[LlaPoint], step: Option<f64>) -> Result<(), EngineError> {
    let result = (|| {
        let start = points.first().ok_or(EngineError::AnalysisWorker)?.sample.minutes;
        let stop = points.last().ok_or(EngineError::AnalysisWorker)?.sample.minutes;
        context["lla"] = json!({"algorithm":MODEL,"formula":"frames.geodetic.motion","localHorizontal":stkcraft_modules::horizontal::contract(),"datum":"WGS84","height":"ellipsoidal",
            "epochTai":epoch.parts()?,"fromMinutes":start,"toMinutes":stop,"sampleSeconds":step,
            "grid":if step.is_some(){"start-plus-exact-end"}else{"instant"},"angleUnit":"deg","angularRateUnit":"deg/s",
            "lengthUnit":"km","speedUnit":"km/s","heading":"fixed-velocity-clockwise-from-geodetic-north",
            "subpointSpeed":"normal-foot-on-ellipsoid","centricCoordinates":"normal-foot-on-ellipsoid","undefined":"null","lightTime":false});
        // Bind the exact projection references before hashing, once per track.
        geodetic_evidence(context, GeodeticMethod::Kinematic)?;
        // Pin the physical inputs, interpolation windows and exact instants.
        let mut digest = Sha256::new();
        digest.update(serde_json::to_vec(&context).map_err(|_| EngineError::AnalysisWorker)?);
        for p in points {
            digest.update(serde_json::to_vec(&(p.sample.epoch_tai, p.oem_sample)).map_err(|_| EngineError::AnalysisWorker)?);
        }
        context["lla"]["contextSha256"] = json!(format!("{:x}", digest.finalize()));
        Ok(())
    })();
    function_result("engine::lla::evidence", || {
        json!({"input":{"epoch_tai":epoch.parts().ok(),"rows":points.len(),"sample_s":step,"projection":"kinematic",
        "frame":"ITRF","source":context.pointer("/sources/0/inputSha256")},"output":{"context":context.pointer("/lla/contextSha256"),"direction_model":context.pointer("/lla/localHorizontal/id")},"error":result.as_ref().err().map(error_class)})
    });
    result
}

pub(crate) fn subpoint(engine: &Engine, params: &Value) -> Result<Value, EngineError> {
    let result = (|| {
        let name = string_param(params, "name")?;
        let minutes = optional_number(params, &["minutes"], engine.minutes)?;
        let (point, context) = engine.mission_snapshot().lla_state(name, minutes)?;
        let mut out = serde_json::to_value(point).map_err(|_| EngineError::AnalysisWorker)?;
        out["name"] = json!(name);
        out["body"] = json!("earth");
        out["datum"] = json!("WGS84");
        out["longitudeDefined"] = json!(point.sample.lon_deg.is_some());
        out["eopSource"] = json!(context.get("eopSource"));
        out["stateContext"] = context;
        Ok(out)
    })();
    function_result("engine::lla::subpoint", || {
        json!({"input":{"minutes":params.get("minutes").and_then(Value::as_f64).unwrap_or(engine.minutes),"time_scale":"TAI","frame":"ITRF"},
        "output":result.as_ref().ok().map(|v|json!({"tai":v.get("epochTai"),"context":v.pointer("/stateContext/lla/contextSha256"),"longitude_defined":v.get("longitudeDefined")})),
        "error":result.as_ref().err().map(error_class)})
    });
    result
}

fn table(points: &[LlaPoint]) -> Result<stkcraft_report::Report, EngineError> {
    let result = (|| {
        let mut rows = Vec::with_capacity(points.len());
        let angle = |v: Option<f64>| v.map(|x| x.to_string()).unwrap_or_default();
        for p in points {
            let s = p.sample;
            let t = s.epoch_tai.parts()?;
            rows.push(vec![
                s.minutes.to_string(),
                t.seconds.to_string(),
                t.nanoseconds.to_string(),
                s.lat_deg.to_string(),
                angle(s.lon_deg),
                s.alt_km.to_string(),
                angle(s.lat_rate_deg_s),
                angle(s.lon_rate_deg_s),
                s.alt_rate_km_s.to_string(),
                angle(s.azimuth_deg),
                angle(s.elevation_deg),
                s.horizontal_speed_km_s.to_string(),
                s.speed_km_s.to_string(),
                s.subpoint_speed_km_s.to_string(),
                s.centric_lat_deg.to_string(),
                angle(s.centric_lon_deg),
                s.subpoint_radius_km.to_string(),
            ]);
        }
        Ok(stkcraft_report::Report {
            title: "WGS84 LLA and velocity heading".into(),
            columns: [
                "minutes",
                "tai_seconds",
                "tai_nanoseconds",
                "lat_deg",
                "lon_deg",
                "alt_km",
                "lat_rate_deg_s",
                "lon_rate_deg_s",
                "alt_rate_km_s",
                "azimuth_deg",
                "elevation_deg",
                "horizontal_speed_km_s",
                "speed_km_s",
                "subpoint_speed_km_s",
                "centric_lat_deg",
                "centric_lon_deg",
                "subpoint_radius_km",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect(),
            rows,
        })
    })();
    function_result("engine::lla::table", || {
        json!({"input":{"samples":points.len(),"frame":"ITRF","time_scale":"TAI"},
        "output":{"rows":result.as_ref().ok().map(|t|t.rows.len())},"error":result.as_ref().err().map(error_class)})
    });
    result
}

pub(crate) fn generate(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result = (|| {
        if !params.as_object().is_some_and(|p| {
            p.keys().all(|k| {
                matches!(k.as_str(), "kind" | "target" | "fromMinutes" | "toMinutes" | "sampleSeconds" | "format" | "path" | "expectedContextSha256")
            })
        }) {
            return Err(invalid_params("LLA requires target and does not accept access or chart options"));
        }
        let name = string_param(params, "target")?;
        if params.get("format").is_some_and(|x| !x.is_string()) {
            return Err(invalid_params("format must be a string"));
        }
        let format = report_format_param(params, "txt")?;
        let seconds = optional_number(params, &["sampleSeconds"], 60.)?;
        let expected = params
            .get("expectedContextSha256")
            .map(|v| {
                v.as_str()
                    .filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
                    .ok_or_else(|| invalid_params("expectedContextSha256: expected SHA-256"))
            })
            .transpose()?;
        let scene = engine.require_scenario()?;
        let span = if params.get("fromMinutes").is_some() || params.get("toMinutes").is_some() {
            let (start, stop) = scene.analysis_minutes()?;
            let a = optional_number(params, &["fromMinutes"], start)?;
            let b = optional_number(params, &["toMinutes"], stop)?;
            if (params.get("fromMinutes").is_none() && scene.time_at(a)? != scene.start)
                || (params.get("toMinutes").is_none() && scene.time_at(b)? != scene.stop)
            {
                return Err(invalid_params("analysis bound cannot be represented exactly as TAI minutes"));
            }
            Some((a, b))
        } else {
            None
        };
        let LlaTrack { points, state_context: context } = engine.mission_snapshot().lla_track(name, span, seconds)?;
        let hash = context.pointer("/lla/contextSha256").and_then(Value::as_str).ok_or(EngineError::AnalysisWorker)?;
        if expected.is_some_and(|s| !hash.eq_ignore_ascii_case(s)) {
            return Err(EngineError::StaleAnalysis);
        }
        let report = table(&points)?;
        let eop = eop_source(scene);
        let mut content = String::new();
        if eop == "zero_default" {
            content.push_str(&format!("# {ZERO_EOP_REPORT_LINE}\n"));
        }
        content.push_str(&daily_eop_comment(&context));
        // A standalone export must still identify the corresponding scoped claims.
        let proofs = context.pointer("/geodetic/formulas").and_then(Value::as_array).ok_or(EngineError::AnalysisWorker)?;
        content.push_str(&format!(
            "# localHorizontal={} packageSha256={}\n",
            stkcraft_modules::horizontal::MODEL,
            stkcraft_modules::releases::GEOMETRY_SHA256
        ));
        for row in proofs {
            let formula = row["id"].as_str().ok_or(EngineError::AnalysisWorker)?;
            let sha = row["inputsSha256"].as_str().ok_or(EngineError::AnalysisWorker)?;
            content.push_str(&format!("# formula={formula} inputsSha256={sha} algorithmStatus=unproved\n"));
        }
        let epoch = scene.epoch.parts()?;
        let id = context.pointer("/sources/0/objectId").and_then(Value::as_u64).ok_or(EngineError::AnalysisWorker)?;
        content.push_str(&format!("# {MODEL} WGS84 ITRF ellipsoidal TAI min deg deg/s km km/s unverified objectId={id} epochTaiSeconds={} epochTaiNanoseconds={} sampleSeconds={seconds} eopSource={eop} contextSha256={hash} undefined=blank\n",epoch.seconds,epoch.nanoseconds));
        content.push_str(&if format == "csv" { to_csv(&report) } else { to_txt(&report) });
        let mut value = json!({"kind":"lla","target":name,"format":format,"count":points.len(),"eopSource":eop});
        value["samples"] = serde_json::to_value(&points).map_err(|_| EngineError::AnalysisWorker)?;
        value["columns"] = json!(report.columns);
        value["rows"] = json!(report.rows);
        value["title"] = Value::String(report.title);
        value["stateContext"] = context;
        if params.get("path").is_some() {
            let path = report_path(params)?;
            engine.check_source_output(&path)?;
            let bytes = engine.analysis.write_output(&path, content.as_bytes())?;
            value["bytes"] = json!(bytes);
            value["path"] = json!(path.display().to_string());
        }
        value["content"] = Value::String(content);
        Ok(value)
    })();
    function_result("engine::lla::generate", || {
        json!({"input":{"sample_s":params.get("sampleSeconds").and_then(Value::as_f64),
        "frame":"ITRF","time_scale":"TAI","pinned":params.get("expectedContextSha256").is_some(),"export":params.get("path").is_some()},
        "output":result.as_ref().ok().map(|v|json!({"rows":v.get("count"),"context":v.pointer("/stateContext/lla/contextSha256")})),
        "error":result.as_ref().err().map(error_class)})
    });
    result
}
