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
