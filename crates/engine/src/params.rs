//! Declared parameters of engine commands: a JSON Schema per command, generated with `schemars`,
//! and a check that refuses keys the command does not read.
//!
//! The structs only describe which keys a command accepts. Every field deserializes into
//! [`IgnoredAny`], so the check refuses unknown keys and non-object parameters while types, ranges
//! and nested shapes stay checked by the command itself, exactly as before. Alias keys are listed
//! as their own properties marked `deprecated`, because the commands accept them side by side with
//! the canonical key; `required` names the canonical keys only.
//!
//! Guards: no value from the parameters ever enters an error message or a trace; an error message
//! is capped at [`MAX_ERROR_CHARS`] characters.

// The fields exist only to be described and matched by name; nothing reads them.
#![allow(dead_code)]

use schemars::JsonSchema;
use schemars::generate::SchemaSettings;
use serde::Deserialize;
use serde::de::{DeserializeOwned, IgnoredAny};
use serde_json::{Map, Value, json};

use crate::{EngineError, invalid_params};

/// Longest parameter error message, in characters.
pub const MAX_ERROR_CHARS: usize = 240;

/// A command's declared parameters: its JSON Schema and the check run before the command.
#[derive(Clone, Copy)]
pub struct ParamSpec {
    pub schema: fn() -> Value,
    pub check: fn(&Value) -> Result<(), String>,
}

/// The declaration for parameter struct `T`. DEBUG contract `engine::params::spec`: no inputs; the
/// parameter struct's own name (a fixed Rust type name, never user data) out.
pub fn spec<T: JsonSchema + DeserializeOwned>() -> ParamSpec {
    let declared = ParamSpec { schema: schema_of::<T>, check: check_with::<T> };
    stkcraft_trace::function_result(
        "engine::params::spec",
        || json!({"output": {"params_type": std::any::type_name::<T>().rsplit("::").next().unwrap_or("unknown")}}),
    );
    declared
}

/// JSON Schema (draft 2020-12, inlined, without `$schema` and `title`) for `T`. DEBUG contract
/// `engine::params::schema_of`: no inputs; the property and required-key counts out.
pub fn schema_of<T: JsonSchema>() -> Value {
    let mut settings = SchemaSettings::draft2020_12();
    settings.meta_schema = None;
    settings.inline_subschemas = true;
    let mut schema = settings.into_generator().into_root_schema_for::<T>().to_value();
    if let Some(object) = schema.as_object_mut() {
        object.remove("title");
    }
    stkcraft_trace::function_result(
        "engine::params::schema_of",
        || json!({"output": {"properties": property_count(&schema), "required": required_keys(&schema).len()}}),
    );
    schema
}

/// Refuse keys `T` does not declare. Traced through [`validate_params`], its only runtime caller.
pub fn check_with<T: DeserializeOwned>(params: &Value) -> Result<(), String> {
    T::deserialize(params).map(|_| ()).map_err(|error| error.to_string().chars().take(MAX_ERROR_CHARS).collect())
}

/// The schema's top-level property count. DEBUG contract `engine::params::property_count`: whether
/// the schema has a `properties` object in; the count out. (Calls made while another trace record
/// is built are not recorded again.)
pub fn property_count(schema: &Value) -> usize {
    let properties = schema.get("properties").and_then(Value::as_object);
    let count = properties.map_or(0, Map::len);
    stkcraft_trace::function_result(
        "engine::params::property_count",
        || json!({"input": {"has_properties": properties.is_some()}, "output": {"properties": count}}),
    );
    count
}

/// The schema's required keys, in schema order. DEBUG contract `engine::params::required_keys`:
/// whether the schema has a `required` array in; the key count out (never the key names).
pub fn required_keys(schema: &Value) -> Vec<String> {
    let listed = schema.get("required").and_then(Value::as_array);
    let keys: Vec<String> = listed.map(|keys| keys.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default();
    stkcraft_trace::function_result(
        "engine::params::required_keys",
        || json!({"input": {"has_required": listed.is_some()}, "output": {"required": keys.len()}}),
    );
    keys
}

/// Check `params` against a command's declaration before it runs. `Null` counts as no parameters;
/// any other non-object is refused for a described command. DEBUG contract
/// `engine::validate_params`: the command namespace, whether it is described, the parameter kind
/// (`null`, `object` or `other`) and key count in; `ok`, or the error class `not_an_object` or
/// `unknown_parameter` out. Key names and values are never recorded.
pub fn validate_params(namespace: &str, spec: Option<ParamSpec>, params: &Value) -> Result<(), EngineError> {
    let kind = match params {
        Value::Null => "null",
        Value::Object(_) => "object",
        _ => "other",
    };
    let result = match (spec, params) {
        (None, _) | (Some(_), Value::Null) => Ok(()),
        (Some(_), value) if !value.is_object() => Err(("not_an_object", "params: expected an object".to_string())),
        (Some(spec), value) => (spec.check)(value).map_err(|message| ("unknown_parameter", message)),
    };
    stkcraft_trace::function_result("engine::validate_params", || {
        let input = json!({"namespace": namespace, "described": spec.is_some(), "params_kind": kind, "keys": params.as_object().map_or(0, Map::len)});
        match &result {
            Ok(()) => json!({"input": input, "output": "ok"}),
            Err((class, _)) => json!({"input": input, "error_class": class}),
        }
    });
    result.map_err(|(_, message)| invalid_params(message))
}

/// The command takes no parameters.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NoParams {}

/// Create a new, empty scenario.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ScenarioNew {
    /// Scenario name; default "Scenario".
    #[serde(default)]
    #[schemars(with = "String")]
    name: Option<IgnoredAny>,
}

/// Create a satellite from a TLE (`tle` or `line1`/`line2`, Earth only), from `orbit` elements or
/// from an SPK target.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SatelliteCreate {
    /// Object name.
    #[schemars(with = "String")]
    name: Option<IgnoredAny>,
    /// Dynamical owner body, for example earth; a TLE needs earth.
    #[schemars(with = "String")]
    body: Option<IgnoredAny>,
    /// Older name for `body`; if both are given they must name the same body.
    #[serde(default)]
    #[schemars(with = "String", extend("deprecated" = true))]
    parent_body: Option<IgnoredAny>,
    /// Osculating elements: epochTai, frame "icrf", dynamicalConvention, semiMajorAxisKm,
    /// eccentricity, inclinationDeg, raanDeg, argPerigeeDeg, trueAnomalyDeg (all required).
    #[serde(default)]
    #[schemars(with = "Map<String, Value>")]
    orbit: Option<IgnoredAny>,
    /// NAIF id of an SPK segment that gives the trajectory.
    #[serde(default)]
    #[schemars(with = "i32")]
    spk_target: Option<IgnoredAny>,
    /// The two TLE lines.
    #[serde(default)]
    #[schemars(with = "Vec<String>")]
    tle: Option<IgnoredAny>,
    /// TLE line 1, used when `tle` is absent.
    #[serde(default)]
    #[schemars(with = "String")]
    line1: Option<IgnoredAny>,
    /// TLE line 2, used when `tle` is absent.
    #[serde(default)]
    #[schemars(with = "String")]
    line2: Option<IgnoredAny>,
    /// Marks a TLE source only; the lines are read from `tle` or `line1`/`line2`.
    #[serde(default)]
    #[schemars(with = "String", extend("deprecated" = true))]
    tle1: Option<IgnoredAny>,
    /// Marks a TLE source only; the lines are read from `tle` or `line1`/`line2`.
    #[serde(default)]
    #[schemars(with = "String", extend("deprecated" = true))]
    tle2: Option<IgnoredAny>,
    /// TLE propagator: sgp4 (default), twobody, j2, j4 or hpop; not allowed with orbit or spkTarget.
    #[serde(default)]
    #[schemars(with = "String")]
    propagator: Option<IgnoredAny>,
    /// HPOP gravity degree.
    #[serde(default)]
    #[schemars(with = "u8")]
    gravity_degree: Option<IgnoredAny>,
    /// HPOP atmospheric drag; default false.
    #[serde(default)]
    #[schemars(with = "bool")]
    drag: Option<IgnoredAny>,
    /// HPOP solar radiation pressure; default false.
    #[serde(default)]
    #[schemars(with = "bool")]
    srp: Option<IgnoredAny>,
    /// HPOP third-body gravity; default false.
    #[serde(default)]
    #[schemars(with = "bool")]
    third_body: Option<IgnoredAny>,
    /// HPOP integrator step, seconds.
    #[serde(default)]
    #[schemars(with = "f64")]
    step_seconds: Option<IgnoredAny>,
    /// HPOP drag coefficient.
    #[serde(default)]
    #[schemars(with = "f64")]
    drag_cd: Option<IgnoredAny>,
    /// Older name for `dragCd`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    cd: Option<IgnoredAny>,
    /// HPOP radiation pressure coefficient.
    #[serde(default)]
    #[schemars(with = "f64")]
    srp_cr: Option<IgnoredAny>,
    /// Older name for `srpCr`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    cr: Option<IgnoredAny>,
    /// HPOP cross-section area, m².
    #[serde(default)]
    #[schemars(with = "f64")]
    area_m2: Option<IgnoredAny>,
    /// Older name for `areaM2`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    area: Option<IgnoredAny>,
    /// HPOP spacecraft mass, kg.
    #[serde(default)]
    #[schemars(with = "f64")]
    mass_kg: Option<IgnoredAny>,
    /// Older name for `massKg`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    mass: Option<IgnoredAny>,
    /// HPOP integrator: rk4 or rkf45.
    #[serde(default)]
    #[schemars(with = "String")]
    integrator: Option<IgnoredAny>,
    /// HPOP adaptive integrator relative tolerance.
    #[serde(default)]
    #[schemars(with = "f64")]
    rel_tol: Option<IgnoredAny>,
    /// Older name for `relTol`.
    #[serde(default, rename = "rel_tol")]
    #[schemars(with = "f64", extend("deprecated" = true))]
    rel_tol_snake: Option<IgnoredAny>,
}

/// Create a ground facility on an explicit owner body.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct FacilityCreate {
    /// Object name.
    #[schemars(with = "String")]
    name: Option<IgnoredAny>,
    /// Geodetic latitude, degrees.
    #[schemars(with = "f64")]
    lat: Option<IgnoredAny>,
    /// Geodetic longitude, degrees.
    #[schemars(with = "f64")]
    lon: Option<IgnoredAny>,
    /// Height above the body's ellipsoid, km.
    #[schemars(with = "f64")]
    height: Option<IgnoredAny>,
    /// Dynamical owner body, for example earth.
    #[schemars(with = "String")]
    body: Option<IgnoredAny>,
    /// Older name for `lat`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    lat_deg: Option<IgnoredAny>,
    /// Older name for `lon`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    lon_deg: Option<IgnoredAny>,
    /// Older name for `height`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    height_km: Option<IgnoredAny>,
    /// Older name for `body`; if both are given they must name the same body.
    #[serde(default)]
    #[schemars(with = "String", extend("deprecated" = true))]
    parent_body: Option<IgnoredAny>,
}

/// Compute access windows between two objects.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AccessCompute {
    /// Source object name.
    #[schemars(with = "String")]
    from: Option<IgnoredAny>,
    /// Target object name.
    #[schemars(with = "String")]
    to: Option<IgnoredAny>,
    /// Interval start, minutes after the scenario epoch; default 0.
    #[serde(default)]
    #[schemars(with = "f64")]
    start_minutes: Option<IgnoredAny>,
    /// Interval stop, minutes after the scenario epoch; default the scenario stop.
    #[serde(default)]
    #[schemars(with = "f64")]
    stop_minutes: Option<IgnoredAny>,
    /// Sampling step, seconds; default the scenario's access step.
    #[serde(default)]
    #[schemars(with = "f64")]
    step_seconds: Option<IgnoredAny>,
    /// Event time tolerance, seconds; default the scenario's access tolerance.
    #[serde(default)]
    #[schemars(with = "f64")]
    tolerance_seconds: Option<IgnoredAny>,
    /// Constraints: "los" or "tracking", or objects with type minElevation, range, los, cone, rect
    /// or tracking and their limits.
    #[serde(default)]
    #[schemars(with = "Vec<Value>")]
    constraints: Option<IgnoredAny>,
    /// Older name for `startMinutes`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    start: Option<IgnoredAny>,
    /// Older name for `stopMinutes`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    stop: Option<IgnoredAny>,
    /// Older name for `stepSeconds`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    step: Option<IgnoredAny>,
    /// Older name for `toleranceSeconds`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    tolerance: Option<IgnoredAny>,
}

/// Generate an orbit, access or object report as text or CSV, optionally written to a file.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ReportGenerate {
    /// Report kind: orbit, access or object.
    #[schemars(with = "String")]
    kind: Option<IgnoredAny>,
    /// Object the report is about.
    #[serde(default)]
    #[schemars(with = "String")]
    target: Option<IgnoredAny>,
    /// Report start, minutes after the scenario epoch; default 0.
    #[serde(default)]
    #[schemars(with = "f64")]
    from_minutes: Option<IgnoredAny>,
    /// Report stop, minutes after the scenario epoch; default the scenario stop.
    #[serde(default)]
    #[schemars(with = "f64")]
    to_minutes: Option<IgnoredAny>,
    /// Output format: txt (default) or csv.
    #[serde(default)]
    #[schemars(with = "String")]
    format: Option<IgnoredAny>,
    /// Precomputed access windows ({startMinutes, endMinutes}); when given, access is not recomputed.
    #[serde(default)]
    #[schemars(with = "Vec<Value>")]
    windows: Option<IgnoredAny>,
    /// Access source object (kind access without windows).
    #[serde(default)]
    #[schemars(with = "String")]
    from: Option<IgnoredAny>,
    /// Access target object (kind access without windows).
    #[serde(default)]
    #[schemars(with = "String")]
    to: Option<IgnoredAny>,
    /// Access sampling step, seconds.
    #[serde(default)]
    #[schemars(with = "f64")]
    step_seconds: Option<IgnoredAny>,
    /// Access event time tolerance, seconds.
    #[serde(default)]
    #[schemars(with = "f64")]
    tolerance_seconds: Option<IgnoredAny>,
    /// Access constraints, as for access.compute.
    #[serde(default)]
    #[schemars(with = "Vec<Value>")]
    constraints: Option<IgnoredAny>,
    /// File to write; when given, the report is written there.
    #[serde(default)]
    #[schemars(with = "String")]
    path: Option<IgnoredAny>,
}

/// Query an SPK state at an ephemeris time.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct KernelState {
    /// NAIF id of the target body.
    #[schemars(with = "i32")]
    target: Option<IgnoredAny>,
    /// NAIF id of the center body; default 0 (solar system barycenter).
    #[serde(default)]
    #[schemars(with = "i32")]
    center: Option<IgnoredAny>,
    /// Ephemeris time, TDB seconds past J2000.
    #[schemars(with = "f64")]
    et: Option<IgnoredAny>,
}

/// Search commands, objects, skills, formulas and documents in the knowledge pack.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct KnowledgeSearch {
    /// Search text.
    #[schemars(with = "String")]
    query: Option<IgnoredAny>,
    /// Maximum hits, 0 to 50; default 20.
    #[serde(default)]
    #[schemars(with = "u32")]
    limit: Option<IgnoredAny>,
}

/// Read one object skill by object type or skill id.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct KnowledgeSkill {
    /// Object type or skill id, for example Satellite.
    #[schemars(with = "String")]
    id: Option<IgnoredAny>,
}

/// Mount a folder of standards read-only.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct StandardsMount {
    /// Folder to mount.
    #[schemars(with = "String")]
    path: Option<IgnoredAny>,
}

/// Search the mounted standards library.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct StandardsSearch {
    /// Search text.
    #[schemars(with = "String")]
    query: Option<IgnoredAny>,
    /// Maximum hits, 1 to 100; default 8.
    #[serde(default)]
    #[schemars(with = "u32")]
    limit: Option<IgnoredAny>,
}

/// Read one document of the mounted standards library by path or SHA-256 (path wins).
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct StandardsGet {
    /// Document path inside the library.
    #[serde(default)]
    #[schemars(with = "String")]
    path: Option<IgnoredAny>,
    /// Document SHA-256, used when path is absent.
    #[serde(default)]
    #[schemars(with = "String")]
    sha256: Option<IgnoredAny>,
    /// Page number to return.
    #[serde(default)]
    #[schemars(with = "u32")]
    page: Option<IgnoredAny>,
}

/// Ask the configured AI provider a question; nothing is sent without consent.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AiAsk {
    /// The question.
    #[schemars(with = "String")]
    question: Option<IgnoredAny>,
    /// Must be true: explicit consent to send the question out.
    #[serde(default)]
    #[schemars(with = "bool")]
    consent: Option<IgnoredAny>,
}

/// Change scenario properties: name, epoch, duration, central body and display units; at least
/// one must be given.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ScenarioSet {
    /// Scenario name.
    #[serde(default)]
    #[schemars(with = "String")]
    name: Option<IgnoredAny>,
    /// Scenario epoch: decimal TAI seconds, an RFC 3339 / ISO date-time, or {seconds, nanoseconds}.
    #[serde(default)]
    #[schemars(with = "Value")]
    epoch: Option<IgnoredAny>,
    /// Older name for `epoch`.
    #[serde(default)]
    #[schemars(with = "Value", extend("deprecated" = true))]
    epoch_tai: Option<IgnoredAny>,
    /// Scenario duration, minutes (finite, at least 0).
    #[serde(default)]
    #[schemars(with = "f64")]
    duration: Option<IgnoredAny>,
    /// Older name for `duration`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    duration_minutes: Option<IgnoredAny>,
    /// Scenario central body, for example earth.
    #[serde(default)]
    #[schemars(with = "String")]
    central_body: Option<IgnoredAny>,
    /// Older name for `centralBody`; wins when both are given.
    #[serde(default)]
    #[schemars(with = "String", extend("deprecated" = true))]
    body: Option<IgnoredAny>,
    /// Display settings: lengthUnit (km, mi or nmi) and timeFormat or format (iso, utcg, jd or mjd).
    #[serde(default)]
    #[schemars(with = "Map<String, Value>")]
    display: Option<IgnoredAny>,
    /// Display length unit: km, mi or nmi (used when display.lengthUnit is absent).
    #[serde(default)]
    #[schemars(with = "String")]
    length_unit: Option<IgnoredAny>,
    /// Display time format: iso, utcg, jd or mjd (used when display.timeFormat is absent).
    #[serde(default)]
    #[schemars(with = "String")]
    time_format: Option<IgnoredAny>,
    /// Older name for `timeFormat`.
    #[serde(default)]
    #[schemars(with = "String", extend("deprecated" = true))]
    format: Option<IgnoredAny>,
}

/// Save or open a scenario file.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ScenarioPath {
    /// Scenario file path (.stkcraft).
    #[schemars(with = "String")]
    path: Option<IgnoredAny>,
}

/// Import an STK scenario folder read-only and report what was mapped.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ScenarioImportSc {
    /// The .sc scenario folder or file.
    #[schemars(with = "String")]
    path: Option<IgnoredAny>,
    /// Replace the current scenario with the import; default false (report only).
    #[serde(default)]
    #[schemars(with = "bool")]
    import: Option<IgnoredAny>,
    /// Older name for `import`.
    #[serde(default)]
    #[schemars(with = "bool", extend("deprecated" = true))]
    import_scenario: Option<IgnoredAny>,
}

/// Import a CCSDS OEM ephemeris file as a satellite.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ObjectImportOem {
    /// OEM file path.
    #[schemars(with = "String")]
    path: Option<IgnoredAny>,
    /// Expected SHA-256 of the file, 64 hex digits.
    #[serde(default)]
    #[schemars(with = "String")]
    sha256: Option<IgnoredAny>,
    /// Satellite name; default the OEM OBJECT_NAME, made unique.
    #[serde(default)]
    #[schemars(with = "String")]
    name: Option<IgnoredAny>,
}

/// Create a ground target on an explicit owner body.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TargetCreate {
    /// Object name.
    #[schemars(with = "String")]
    name: Option<IgnoredAny>,
    /// Geodetic latitude, degrees.
    #[schemars(with = "f64")]
    lat: Option<IgnoredAny>,
    /// Geodetic longitude, degrees.
    #[schemars(with = "f64")]
    lon: Option<IgnoredAny>,
    /// Height above the body's ellipsoid, km.
    #[schemars(with = "f64")]
    height: Option<IgnoredAny>,
    /// Dynamical owner body, for example earth.
    #[schemars(with = "String")]
    body: Option<IgnoredAny>,
    /// Older name for `lat`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    lat_deg: Option<IgnoredAny>,
    /// Older name for `lon`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    lon_deg: Option<IgnoredAny>,
    /// Older name for `height`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    height_km: Option<IgnoredAny>,
    /// Older name for `body`; if both are given they must name the same body.
    #[serde(default)]
    #[schemars(with = "String", extend("deprecated" = true))]
    parent_body: Option<IgnoredAny>,
}

/// Create a sensor on a parent object, either as a cone with a fixed boresight or with explicit
/// fovType and boresight.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SensorCreate {
    /// Sensor name.
    #[schemars(with = "String")]
    name: Option<IgnoredAny>,
    /// Name of the object carrying the sensor.
    #[schemars(with = "String")]
    parent: Option<IgnoredAny>,
    /// Field of view: cone, rect or rectangular; when given, boresight is required too.
    #[serde(default)]
    #[schemars(with = "String")]
    fov_type: Option<IgnoredAny>,
    /// Boresight: fixed (azDeg, elDeg) or tracking (target); when given, fovType is required too.
    #[serde(default)]
    #[schemars(with = "String")]
    boresight: Option<IgnoredAny>,
    /// Cone half angle, degrees.
    #[serde(default)]
    #[schemars(with = "f64")]
    half_angle_deg: Option<IgnoredAny>,
    /// Older name for `halfAngleDeg`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    half_angle: Option<IgnoredAny>,
    /// Rectangular half width, degrees.
    #[serde(default)]
    #[schemars(with = "f64")]
    half_width_deg: Option<IgnoredAny>,
    /// Older name for `halfWidthDeg`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    half_width: Option<IgnoredAny>,
    /// Rectangular half height, degrees.
    #[serde(default)]
    #[schemars(with = "f64")]
    half_height_deg: Option<IgnoredAny>,
    /// Older name for `halfHeightDeg`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    half_height: Option<IgnoredAny>,
    /// Fixed boresight azimuth, degrees.
    #[serde(default)]
    #[schemars(with = "f64")]
    az_deg: Option<IgnoredAny>,
    /// Older name for `azDeg`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    az: Option<IgnoredAny>,
    /// Fixed boresight elevation, degrees.
    #[serde(default)]
    #[schemars(with = "f64")]
    el_deg: Option<IgnoredAny>,
    /// Older name for `elDeg`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    el: Option<IgnoredAny>,
    /// Tracked object name (boresight tracking).
    #[serde(default)]
    #[schemars(with = "String")]
    target: Option<IgnoredAny>,
}

/// Change an existing sensor's field of view and/or boresight.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SensorSet {
    /// Sensor name.
    #[schemars(with = "String")]
    name: Option<IgnoredAny>,
    /// Field of view: cone or rect; keeps the current one when absent.
    #[serde(default)]
    #[schemars(with = "String")]
    fov_type: Option<IgnoredAny>,
    /// Cone half angle, degrees.
    #[serde(default)]
    #[schemars(with = "f64")]
    half_angle_deg: Option<IgnoredAny>,
    /// Older name for `halfAngleDeg`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    half_angle: Option<IgnoredAny>,
    /// Rectangular half width, degrees.
    #[serde(default)]
    #[schemars(with = "f64")]
    half_width_deg: Option<IgnoredAny>,
    /// Older name for `halfWidthDeg`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    half_width: Option<IgnoredAny>,
    /// Rectangular half height, degrees.
    #[serde(default)]
    #[schemars(with = "f64")]
    half_height_deg: Option<IgnoredAny>,
    /// Older name for `halfHeightDeg`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    half_height: Option<IgnoredAny>,
    /// Boresight: fixed or tracking; keeps the current one when absent.
    #[serde(default)]
    #[schemars(with = "String")]
    boresight: Option<IgnoredAny>,
    /// Fixed boresight azimuth, degrees.
    #[serde(default)]
    #[schemars(with = "f64")]
    az_deg: Option<IgnoredAny>,
    /// Older name for `azDeg`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    az: Option<IgnoredAny>,
    /// Fixed boresight elevation, degrees.
    #[serde(default)]
    #[schemars(with = "f64")]
    el_deg: Option<IgnoredAny>,
    /// Older name for `elDeg`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    el: Option<IgnoredAny>,
    /// Tracked object name (boresight tracking).
    #[serde(default)]
    #[schemars(with = "String")]
    target: Option<IgnoredAny>,
}

/// Rename an object.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ObjectRename {
    /// Current object name.
    #[schemars(with = "String")]
    name: Option<IgnoredAny>,
    /// New object name.
    #[schemars(with = "String")]
    new_name: Option<IgnoredAny>,
}

/// One object, by name.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ObjectName {
    /// Object name.
    #[schemars(with = "String")]
    name: Option<IgnoredAny>,
}

/// One object at a scenario time.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ObjectAtTime {
    /// Object name.
    #[schemars(with = "String")]
    name: Option<IgnoredAny>,
    /// Minutes after the scenario epoch; default the current scenario time.
    #[serde(default)]
    #[schemars(with = "f64")]
    minutes: Option<IgnoredAny>,
}

/// Show, hide or query an object's visibility.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ObjectVisible {
    /// Object name.
    #[schemars(with = "String")]
    name: Option<IgnoredAny>,
    /// New visibility; when absent the current visibility is returned.
    #[serde(default)]
    #[schemars(with = "bool")]
    visible: Option<IgnoredAny>,
}

/// A satellite's ground track.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PropagateTrack {
    /// Satellite name.
    #[schemars(with = "String")]
    name: Option<IgnoredAny>,
    /// Track length, minutes, 0 to 10080; default 60.
    #[serde(default)]
    #[schemars(with = "f64")]
    minutes: Option<IgnoredAny>,
    /// Sample step, minutes, above 0 and up to 1440; default 1.
    #[serde(default)]
    #[schemars(with = "f64")]
    step: Option<IgnoredAny>,
}

/// Change a satellite's orbit source (TLE, orbit elements or SPK target), propagator, owner body or
/// colour; at least one must be given.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SatelliteSet {
    /// Satellite name.
    #[schemars(with = "String")]
    name: Option<IgnoredAny>,
    /// The two TLE lines; not together with tle1/tle2/line1/line2.
    #[serde(default)]
    #[schemars(with = "Vec<String>")]
    tle: Option<IgnoredAny>,
    /// TLE line 1.
    #[serde(default)]
    #[schemars(with = "String")]
    tle1: Option<IgnoredAny>,
    /// TLE line 2.
    #[serde(default)]
    #[schemars(with = "String")]
    tle2: Option<IgnoredAny>,
    /// Older name for `tle1`.
    #[serde(default)]
    #[schemars(with = "String", extend("deprecated" = true))]
    line1: Option<IgnoredAny>,
    /// Older name for `tle2`.
    #[serde(default)]
    #[schemars(with = "String", extend("deprecated" = true))]
    line2: Option<IgnoredAny>,
    /// TLE propagator: sgp4, twobody, j2, j4 or hpop (HPOP options take their defaults here).
    #[serde(default)]
    #[schemars(with = "String")]
    propagator: Option<IgnoredAny>,
    /// Display colour, three integers 0 to 255.
    #[serde(default)]
    #[schemars(with = "Vec<u8>")]
    color: Option<IgnoredAny>,
    /// Dynamical owner body.
    #[serde(default)]
    #[schemars(with = "String")]
    body: Option<IgnoredAny>,
    /// Older name for `body`; if both are given they must name the same body.
    #[serde(default)]
    #[schemars(with = "String", extend("deprecated" = true))]
    parent_body: Option<IgnoredAny>,
    /// Osculating elements, as for object.create.satellite.
    #[serde(default)]
    #[schemars(with = "Map<String, Value>")]
    orbit: Option<IgnoredAny>,
    /// NAIF id of an SPK segment that gives the trajectory.
    #[serde(default)]
    #[schemars(with = "i32")]
    spk_target: Option<IgnoredAny>,
}

/// An object's state vector at a scenario time.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ObjectState {
    /// Object name.
    #[schemars(with = "String")]
    name: Option<IgnoredAny>,
    /// Output frame (icrf, j2000, gcrf, ecef, itrf, tod, mod, teme, ned, enu or bodyfixed); default
    /// the scenario display frame.
    #[serde(default)]
    #[schemars(with = "String")]
    frame: Option<IgnoredAny>,
    /// Older name for `frame`.
    #[serde(default)]
    #[schemars(with = "String", extend("deprecated" = true))]
    display_frame: Option<IgnoredAny>,
    /// Origin: geocentric (default; other origins are refused for now).
    #[serde(default)]
    #[schemars(with = "String")]
    origin: Option<IgnoredAny>,
    /// Minutes after the scenario epoch; default the current scenario time.
    #[serde(default)]
    #[schemars(with = "f64")]
    minutes: Option<IgnoredAny>,
}

/// Set the scenario central body.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct BodySet {
    /// Central body, for example earth or mars.
    #[schemars(with = "String")]
    body: Option<IgnoredAny>,
    /// Older name for `body`.
    #[serde(default)]
    #[schemars(with = "String", extend("deprecated" = true))]
    central_body: Option<IgnoredAny>,
}

/// Set the scenario display frame.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct FrameSet {
    /// Display frame: icrf, j2000, gcrf, ecef, itrf, tod, mod, teme, ned or enu.
    #[schemars(with = "String")]
    frame: Option<IgnoredAny>,
    /// Older name for `frame`.
    #[serde(default)]
    #[schemars(with = "String", extend("deprecated" = true))]
    display_frame: Option<IgnoredAny>,
}

/// Set Earth orientation parameters; each value defaults to the current one.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct EopSet {
    /// UT1 − UTC, seconds.
    #[serde(default)]
    #[schemars(with = "f64")]
    ut1_minus_utc_s: Option<IgnoredAny>,
    /// Older name for `ut1MinusUtcS`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    ut1: Option<IgnoredAny>,
    /// Polar motion x, arcseconds.
    #[serde(default)]
    #[schemars(with = "f64")]
    xp_arcsec: Option<IgnoredAny>,
    /// Older name for `xpArcsec`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    xp: Option<IgnoredAny>,
    /// Polar motion y, arcseconds.
    #[serde(default)]
    #[schemars(with = "f64")]
    yp_arcsec: Option<IgnoredAny>,
    /// Older name for `ypArcsec`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    yp: Option<IgnoredAny>,
}

/// Change a facility's or target's position, elevation mask or colour; each keeps its current value
/// when absent.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SiteSet {
    /// Object name.
    #[schemars(with = "String")]
    name: Option<IgnoredAny>,
    /// Geodetic latitude, degrees.
    #[serde(default)]
    #[schemars(with = "f64")]
    lat: Option<IgnoredAny>,
    /// Older name for `lat`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    lat_deg: Option<IgnoredAny>,
    /// Geodetic longitude, degrees.
    #[serde(default)]
    #[schemars(with = "f64")]
    lon: Option<IgnoredAny>,
    /// Older name for `lon`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    lon_deg: Option<IgnoredAny>,
    /// Height above the body's ellipsoid, km.
    #[serde(default)]
    #[schemars(with = "f64")]
    height: Option<IgnoredAny>,
    /// Older name for `height`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    height_km: Option<IgnoredAny>,
    /// Minimum elevation for access, degrees.
    #[serde(default)]
    #[schemars(with = "f64")]
    elevation_mask_deg: Option<IgnoredAny>,
    /// Older name for `elevationMaskDeg`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    elevation_mask: Option<IgnoredAny>,
    /// Display colour, three integers 0 to 255.
    #[serde(default)]
    #[schemars(with = "Vec<u8>")]
    color: Option<IgnoredAny>,
}

/// Change a TLE satellite's propagator; HPOP options are read only for hpop.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PropagatorSet {
    /// Satellite name.
    #[schemars(with = "String")]
    name: Option<IgnoredAny>,
    /// Propagator: sgp4, twobody, j2, j4 or hpop.
    #[schemars(with = "String")]
    propagator: Option<IgnoredAny>,
    /// HPOP gravity degree.
    #[serde(default)]
    #[schemars(with = "u8")]
    gravity_degree: Option<IgnoredAny>,
    /// HPOP atmospheric drag; default false.
    #[serde(default)]
    #[schemars(with = "bool")]
    drag: Option<IgnoredAny>,
    /// HPOP solar radiation pressure; default false.
    #[serde(default)]
    #[schemars(with = "bool")]
    srp: Option<IgnoredAny>,
    /// HPOP third-body gravity; default false.
    #[serde(default)]
    #[schemars(with = "bool")]
    third_body: Option<IgnoredAny>,
    /// HPOP integrator step, seconds.
    #[serde(default)]
    #[schemars(with = "f64")]
    step_seconds: Option<IgnoredAny>,
    /// HPOP drag coefficient.
    #[serde(default)]
    #[schemars(with = "f64")]
    drag_cd: Option<IgnoredAny>,
    /// Older name for `dragCd`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    cd: Option<IgnoredAny>,
    /// HPOP radiation pressure coefficient.
    #[serde(default)]
    #[schemars(with = "f64")]
    srp_cr: Option<IgnoredAny>,
    /// Older name for `srpCr`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    cr: Option<IgnoredAny>,
    /// HPOP cross-section area, m².
    #[serde(default)]
    #[schemars(with = "f64")]
    area_m2: Option<IgnoredAny>,
    /// Older name for `areaM2`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    area: Option<IgnoredAny>,
    /// HPOP spacecraft mass, kg.
    #[serde(default)]
    #[schemars(with = "f64")]
    mass_kg: Option<IgnoredAny>,
    /// Older name for `massKg`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    mass: Option<IgnoredAny>,
    /// HPOP integrator: rk4 or rkf45.
    #[serde(default)]
    #[schemars(with = "String")]
    integrator: Option<IgnoredAny>,
    /// HPOP adaptive integrator relative tolerance.
    #[serde(default)]
    #[schemars(with = "f64")]
    rel_tol: Option<IgnoredAny>,
    /// Older name for `relTol`.
    #[serde(default, rename = "rel_tol")]
    #[schemars(with = "f64", extend("deprecated" = true))]
    rel_tol_snake: Option<IgnoredAny>,
}

/// Change the scenario's access sampling step and event tolerance.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AccessSettings {
    /// Access sampling step, seconds; keeps the current value when absent.
    #[serde(default)]
    #[schemars(with = "f64")]
    step_seconds: Option<IgnoredAny>,
    /// Older name for `stepSeconds`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    step: Option<IgnoredAny>,
    /// Access event time tolerance, seconds; keeps the current value when absent.
    #[serde(default)]
    #[schemars(with = "f64")]
    tolerance_seconds: Option<IgnoredAny>,
    /// Older name for `toleranceSeconds`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    tolerance: Option<IgnoredAny>,
}

/// Write an orbit, access or object report as an SVG or PNG chart file.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ReportChart {
    /// Report kind: orbit, access or object.
    #[schemars(with = "String")]
    kind: Option<IgnoredAny>,
    /// Chart format: svg or png.
    #[schemars(with = "String")]
    format: Option<IgnoredAny>,
    /// Chart file to write.
    #[schemars(with = "String")]
    path: Option<IgnoredAny>,
    /// Object the report is about.
    #[serde(default)]
    #[schemars(with = "String")]
    target: Option<IgnoredAny>,
    /// Chart start, minutes after the scenario epoch; default 0.
    #[serde(default)]
    #[schemars(with = "f64")]
    from_minutes: Option<IgnoredAny>,
    /// Chart stop, minutes after the scenario epoch; default the scenario stop.
    #[serde(default)]
    #[schemars(with = "f64")]
    to_minutes: Option<IgnoredAny>,
    /// Image width, pixels; default 800.
    #[serde(default)]
    #[schemars(with = "u32")]
    width: Option<IgnoredAny>,
    /// Image height, pixels; default 500.
    #[serde(default)]
    #[schemars(with = "u32")]
    height: Option<IgnoredAny>,
    /// Precomputed access windows ({startMinutes, endMinutes}); when given, access is not recomputed.
    #[serde(default)]
    #[schemars(with = "Vec<Value>")]
    windows: Option<IgnoredAny>,
    /// Access source object (kind access without windows).
    #[serde(default)]
    #[schemars(with = "String")]
    from: Option<IgnoredAny>,
    /// Access target object (kind access without windows).
    #[serde(default)]
    #[schemars(with = "String")]
    to: Option<IgnoredAny>,
    /// Access sampling step, seconds.
    #[serde(default)]
    #[schemars(with = "f64")]
    step_seconds: Option<IgnoredAny>,
    /// Access event time tolerance, seconds.
    #[serde(default)]
    #[schemars(with = "f64")]
    tolerance_seconds: Option<IgnoredAny>,
    /// Access constraints, as for access.compute.
    #[serde(default)]
    #[schemars(with = "Vec<Value>")]
    constraints: Option<IgnoredAny>,
}

/// Load a SPICE kernel read-only, optionally verified by SHA-256.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct KernelLoad {
    /// Kernel file path.
    #[schemars(with = "String")]
    path: Option<IgnoredAny>,
    /// Expected kernel kind: spk or non-spk.
    #[serde(default)]
    #[schemars(with = "String")]
    expected_kind: Option<IgnoredAny>,
    /// Expected SHA-256 of the file, 64 hex digits.
    #[serde(default)]
    #[schemars(with = "String")]
    sha256: Option<IgnoredAny>,
    /// Engine-internal marker that finishes a prepared SPK load; not part of the public schema.
    #[serde(default, rename = "__preparedManualSpk")]
    #[schemars(skip)]
    prepared_manual_spk: Option<IgnoredAny>,
}

/// A body's constants from the loaded text kernels.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct KernelConstants {
    /// NAIF id of the body.
    #[schemars(with = "i32")]
    body: Option<IgnoredAny>,
}

/// Bind a body's GM from a verified kernel file.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct KernelBindGm {
    /// NAIF id of the body.
    #[schemars(with = "i32")]
    body: Option<IgnoredAny>,
    /// GM convention: geocentricTtScaled (body 399 only) or barycentricTdbScaled.
    #[schemars(with = "String")]
    dynamical_convention: Option<IgnoredAny>,
    /// Kernel file path.
    #[schemars(with = "String")]
    path: Option<IgnoredAny>,
    /// Expected SHA-256 of the file, 64 hex digits.
    #[schemars(with = "String")]
    sha256: Option<IgnoredAny>,
}

/// The bodies covered by the loaded SPK segments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct KernelBodies {
    /// Ephemeris time, TDB seconds past J2000; default each segment's midpoint.
    #[serde(default)]
    #[schemars(with = "f64")]
    et: Option<IgnoredAny>,
}

/// Sample an SPK trajectory.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct KernelTrajectory {
    /// NAIF id of the target body.
    #[schemars(with = "i32")]
    target: Option<IgnoredAny>,
    /// NAIF id of the center body; default 0 (solar system barycenter).
    #[serde(default)]
    #[schemars(with = "i32")]
    center: Option<IgnoredAny>,
    /// Start, ephemeris time in TDB seconds past J2000; default the scenario time or segment start.
    #[serde(default)]
    #[schemars(with = "f64")]
    start_et: Option<IgnoredAny>,
    /// Stop, ephemeris time in TDB seconds past J2000; default the segment stop.
    #[serde(default)]
    #[schemars(with = "f64")]
    stop_et: Option<IgnoredAny>,
    /// Sample step, seconds; default 60.
    #[serde(default)]
    #[schemars(with = "f64")]
    step_seconds: Option<IgnoredAny>,
    /// Older name for `stepSeconds`.
    #[serde(default)]
    #[schemars(with = "f64", extend("deprecated" = true))]
    step: Option<IgnoredAny>,
}

/// A body's or instrument's orientation from the loaded kernels.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct KernelOrientation {
    /// Ephemeris time, TDB seconds past J2000.
    #[schemars(with = "f64")]
    et: Option<IgnoredAny>,
    /// NAIF id of the reference frame.
    #[schemars(with = "i32")]
    frame: Option<IgnoredAny>,
    /// NAIF id of an instrument; when given, body is not read.
    #[serde(default)]
    #[schemars(with = "i32")]
    instrument: Option<IgnoredAny>,
    /// NAIF id of a body (when no instrument is given).
    #[serde(default)]
    #[schemars(with = "i32")]
    body: Option<IgnoredAny>,
}

/// Set the display length unit.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct UnitsSet {
    /// Length unit: km, mi or nmi.
    #[schemars(with = "String")]
    length_unit: Option<IgnoredAny>,
}

/// Set the display time format.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TimeFormat {
    /// Time format: iso, utcg, jd or mjd.
    #[schemars(with = "String")]
    format: Option<IgnoredAny>,
}

/// Set the current scenario time.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TimeSet {
    /// Minutes after the scenario epoch.
    #[schemars(with = "f64")]
    minutes: Option<IgnoredAny>,
}
