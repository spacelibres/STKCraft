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

/// Store or replace all directed connections and both physical endpoints atomically.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ChainEdit {
    /// Unique scenario object name for the new or existing chain.
    #[schemars(with = "String", required)]
    name: Option<IgnoredAny>,
    /// Start and end object IDs with one to eight directed line-of-sight connections. All links must lie on complete, acyclic paths.
    #[schemars(with = "stkcraft_scenario::chain::ChainDefinition", required)]
    definition: Option<IgnoredAny>,
}

#[derive(JsonSchema)]
#[schemars(rename_all = "lowercase")]
enum StrandOrder {
    Longest,
    Shortest,
}

/// Solve all complete paths without writing tracks or results into the project.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ChainAccess {
    /// Name of a stored chain in the active scenario.
    #[schemars(with = "String", required)]
    name: Option<IgnoredAny>,
    /// Include event evidence for the underlying directed connections.
    #[serde(default)]
    #[schemars(with = "bool")]
    include_transitions: Option<IgnoredAny>,
    /// Optional duration routing. At acquisition or loss choose the longest or shortest remaining strand window and hold to its end. Ties favor the first strand.
    #[serde(default)]
    #[schemars(with = "StrandOrder")]
    duration_order: Option<IgnoredAny>,
    /// With durationOrder, sample from the analysis start. Positive canonical decimal u64 nanoseconds. Up to 20000 unique instants including edges.
    #[serde(default)]
    #[schemars(with = "String")]
    sample_step_ns: Option<IgnoredAny>,
    /// Add all complete strand window endpoints inside the half-open range. Requires sampleStepNs. Defaults to false.
    #[serde(default)]
    #[schemars(with = "bool")]
    include_strand_edges: Option<IgnoredAny>,
    /// With durationOrder, return chain.frame at this canonical signed decimal TAI nanosecond offset from the scenario epoch. The stop cursor is outside all windows.
    #[serde(default)]
    #[schemars(with = "String")]
    cursor_offset_ns: Option<IgnoredAny>,
}

/// Replace the whole ordered membership. Empty lists are allowed. Child sensors require explicit IDs.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ConstellationEdit {
    /// Exact constellation name. Creation requires a new name and editing requires an existing group.
    #[schemars(with = "String", required)]
    name: Option<IgnoredAny>,
    /// Unique, positive physical object IDs in this project. Nested groups are unsupported.
    #[schemars(with = "Vec<u32>", required, length(max = 1024))]
    member_ids: Option<IgnoredAny>,
}

#[derive(JsonSchema)]
#[schemars(rename_all = "camelCase")]
enum GroupRole {
    From,
    To,
}

#[derive(JsonSchema)]
#[schemars(rename_all = "camelCase")]
enum GroupRule {
    Any,
    All,
    AtLeast,
}

/// Compare member access on a single timeline, with a shared external anchor.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ConstellationAccess {
    /// Exact name of a stored group containing one to eight explicit members.
    #[schemars(with = "String", required)]
    name: Option<IgnoredAny>,
    /// Physical object outside the constellation.
    #[schemars(with = "u32", required, range(min = 1))]
    anchor_id: Option<IgnoredAny>,
    /// Direction of the constellation in each pair.
    #[schemars(with = "GroupRole", required)]
    role: Option<IgnoredAny>,
    /// Simultaneous member rule. Use minimumObjects only with atLeast.
    #[schemars(with = "GroupRule", required)]
    restriction: Option<IgnoredAny>,
    /// Required only for atLeast. Count distinct members active simultaneously.
    #[serde(default)]
    #[schemars(with = "u32", range(min = 1, max = 8))]
    minimum_objects: Option<IgnoredAny>,
    /// One set of ordinary directed access filters shared by all member tracks.
    #[serde(default)]
    #[schemars(with = "stkcraft_scenario::timeline::TrackFilters")]
    filters: Option<IgnoredAny>,
    /// Include the shared timeline transition evidence in the result.
    #[serde(default)]
    #[schemars(with = "bool")]
    include_transitions: Option<IgnoredAny>,
}

/// Create or replace one project timeline, with no cached results.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TimelineSet {
    /// Named view with one to eight ordered access tracks, display state and relative viewport.
    #[schemars(with = "stkcraft_scenario::timeline::TimelineView", required)]
    view: Option<IgnoredAny>,
}

/// Select an existing view by its exact name.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TimelineName {
    /// Exact name of the project timeline view.
    #[schemars(with = "String", required)]
    name: Option<IgnoredAny>,
}

/// Recompute the view and distinct simultaneous objects when requested. Use intervalReport.sources[].totalNs and intervalReport.timing for exact TAI totals and the formula reference.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TimelineCompute {
    /// Exact name of the project timeline view.
    #[schemars(with = "String", required)]
    name: Option<IgnoredAny>,
    /// Common fromId or common toId on all tracks. Requires minimumObjects.
    #[serde(default)]
    #[schemars(with = "u32", range(min = 1))]
    anchor_id: Option<IgnoredAny>,
    /// Require at least this many distinct opposite endpoints, including hidden pins. Requires anchorId.
    #[serde(default)]
    #[schemars(with = "u32", range(min = 1, max = 8))]
    minimum_objects: Option<IgnoredAny>,
    /// Return intervalReport.transitions with directed sources, simultaneous changes and exact TAI offsets. Defaults to false.
    #[serde(default)]
    #[schemars(with = "bool")]
    include_transitions: Option<IgnoredAny>,
    /// Return intervalReport.intervalExtrema with span, internal gaps and first shortest and longest rows for complete lists. Requires includeTransitions true. Defaults to false.
    #[serde(default)]
    #[schemars(with = "bool")]
    include_interval_extrema: Option<IgnoredAny>,
    /// Return intervalReport.gapExtrema for positive internal gaps between adjacent rows of each complete list. Requires includeTransitions true. Defaults to false.
    #[serde(default)]
    #[schemars(with = "bool")]
    include_gap_extrema: Option<IgnoredAny>,
    /// Inclusive minimum elapsed TAI ns as a canonical unsigned decimal string. Returns intervalReport.durationSelection with original one-based row numbers. Full lanes remain unchanged.
    #[serde(default)]
    #[schemars(with = "String", length(min = 1, max = 39), regex(pattern = r"^(0|[1-9][0-9]{0,38})$"))]
    minimum_duration_ns: Option<IgnoredAny>,
    /// Inclusive maximum elapsed TAI ns as a canonical unsigned decimal string. May be used alone or with minimumDurationNs.
    #[serde(default)]
    #[schemars(with = "String", length(min = 1, max = 39), regex(pattern = r"^(0|[1-9][0-9]{0,38})$"))]
    maximum_duration_ns: Option<IgnoredAny>,
    /// Keep the first N matches on each lane after duration filtering. Exclusive with lastIntervals. See intervalReport.ordinalSelection for original one-based numbers.
    #[serde(default)]
    #[schemars(with = "u32", range(min = 1, max = 20001))]
    first_intervals: Option<IgnoredAny>,
    /// Keep the last N matches in chronological order on each lane after duration filtering. Exclusive with firstIntervals. Full coverage remains unchanged.
    #[serde(default)]
    #[schemars(with = "u32", range(min = 1, max = 20001))]
    last_intervals: Option<IgnoredAny>,
    /// Preserve gaps at least this long and join shorter ones after duration and count selection. Canonical unsigned decimal TAI ns. Exclusive with keepGapsAtMostNs. See intervalReport.gapGrouping.
    #[serde(default)]
    #[schemars(with = "String", length(min = 1, max = 39), regex(pattern = r"^(0|[1-9][0-9]{0,38})$"))]
    keep_gaps_at_least_ns: Option<IgnoredAny>,
    /// Preserve gaps at most this long and join longer ones. Canonical unsigned decimal TAI ns. Exclusive with keepGapsAtLeastNs. Equality and missing original rows always separate groups. Bridged time never changes coverage.
    #[serde(default)]
    #[schemars(with = "String", length(min = 1, max = 39), regex(pattern = r"^(0|[1-9][0-9]{0,38})$"))]
    keep_gaps_at_most_ns: Option<IgnoredAny>,
    /// One-based left operand in intervalReport.sources. Requires rightSource, expectedSourceSetSha256 and includeTransitions true. Returns intervalReport.difference over complete source windows.
    #[serde(default)]
    #[schemars(with = "u32", range(min = 1, max = 8))]
    left_source: Option<IgnoredAny>,
    /// Different one-based right operand from the same canonical source list. The response includes left minus right, right minus left and XOR.
    #[serde(default)]
    #[schemars(with = "u32", range(min = 1, max = 8))]
    right_source: Option<IgnoredAny>,
    /// One-based complete source in intervalReport.sources. Requires timeOffsetNs, expectedSourceSetSha256 and includeTransitions true. Returns intervalReport.fixedTimeOffset for scheduling only.
    #[serde(default)]
    #[schemars(with = "u32", range(min = 1, max = 8))]
    offset_source: Option<IgnoredAny>,
    /// Fixed offset in canonical signed i128 decimal TAI nanoseconds. Positive is later. Clip to the original domain and retain every original row, including exclusions.
    #[serde(default)]
    #[schemars(with = "String", length(min = 1, max = 40), regex(pattern = r"^(0|-?[1-9][0-9]{0,38})$"))]
    time_offset_ns: Option<IgnoredAny>,
    /// Pin intervalReport.sourceSetSha256 from a prior complete solve. A stale source set invalidates comparison and scheduling.
    #[serde(default)]
    #[schemars(with = "String", length(min = 64, max = 64), regex(pattern = r"^[0-9a-f]{64}$"))]
    expected_source_set_sha256: Option<IgnoredAny>,
}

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
    /// Legacy exponential drag with corotating air and zero EOP, off by default.
    /// SpaceEnv requires a separate, authorized host call.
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

#[derive(JsonSchema)]
#[schemars(rename_all = "lowercase")]
enum AccessSearchMode {
    Adaptive,
    Fixed,
}

/// Read an inline ASCII interval file into one access constraint. No filesystem access.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct IntervalImport {
    /// Complete STK .int text with UTCG or decimal epoch seconds. Maximum 128 intervals.
    #[schemars(with = "String", length(min = 1, max = 65536))]
    text: IgnoredAny,
    /// Apply at the source (from) or destination (to).
    #[schemars(with = "stkcraft_scenario::timeline::TemporalEndpoint")]
    endpoint: IgnoredAny,
    /// Include or exclude the union of the supplied intervals.
    #[schemars(with = "stkcraft_scenario::timeline::WindowAction")]
    action: IgnoredAny,
}

#[derive(JsonSchema)]
#[schemars(rename_all = "camelCase")]
enum IntervalEncoding {
    Utcg,
    EpochSeconds,
}

/// Encode user-selected signed TAI minute pairs, without writing a file or asserting access.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct IntervalExport {
    /// Start and stop pairs in signed TAI minutes from the current scenario epoch.
    #[schemars(with = "Vec<[f64;2]>", length(min = 1, max = 128))]
    windows_minutes: IgnoredAny,
    /// Use quoted Gregorian UTC (utcg) or seconds past an explicit UTC epoch (epochSeconds).
    #[schemars(with = "IntervalEncoding")]
    format: IgnoredAny,
}

/// Compute access windows between two objects. Inspect stateContext.access.geometry and timing for evaluated formulas. Event radii in TAI ns apply only to detected crossings within their brackets. Search completeness is unverified.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AccessCompute {
    /// Source object name.
    #[schemars(with = "String")]
    from: Option<IgnoredAny>,
    /// Target object name.
    #[schemars(with = "String")]
    to: Option<IgnoredAny>,
    /// Interval start in signed minutes from the scenario epoch. Defaults to scenario start.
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
    /// Event search: adaptive (default) or fixed grid. Both refine observed transitions to toleranceSeconds.
    #[serde(default)]
    #[schemars(with = "AccessSearchMode")]
    search_mode: Option<IgnoredAny>,
    /// Both endpoints enforce site masks and sensor fields of view. Additional constraints accept
    /// "los", "tracking" or objects of type minElevation, range, rangeRate, intervals, duration, azimuth, sunGroundElevation, lighting, los, cone, rect or tracking.
    /// rangeRate accepts minKmS and/or maxKmS, inclusive. Positive km/s means receding.
    /// Elevation and pointing limits apply at the source. At most 64 additional constraints.
    /// Lighting requires type=lighting, endpoint=from|to, condition=directSun|penumbra|umbra|penumbraOrDirectSun|penumbraOrUmbra|umbraOrDirectSun.
    /// Time constraints require endpoint=from|to. Use type=intervals with action=include|exclude and windowsMinutes
    /// containing [start,stop) TAI minute pairs from epoch. Lists are unioned internally and combined by intersection.
    /// Type=duration filters each resulting window by inclusive minSeconds and/or maxSeconds after splitting.
    /// At most eight temporal constraints and 128 pairs per list.
    /// Azimuth (type=azimuth, 0..360 degrees, decreasing across north) or sunGroundElevation (site only, -90..90 degrees)
    /// requires endpoint=from|to and inclusive minDeg and/or maxDeg. Site azimuth starts north through east.
    /// Spacecraft azimuth starts along projected inertial velocity about geocentric nadir. Sensors inherit their mount.
    /// All lighting and sunGroundElevation filters must use the same sunSource, de440s (default) or explicit analyticPreview.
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

// Keep preview and export inputs identical except for the export destination.
// Flattening a common struct would weaken serde's unknown-field checks.
macro_rules! report_parameters {
    ($name:ident $(, $path:ident)?) => {
        /// Orbit, lighting, Earth-fixed LLA, access, AER or object report in text or CSV.
        #[derive(Deserialize, JsonSchema)]
        #[serde(deny_unknown_fields, rename_all = "camelCase")]
        pub struct $name {
            /// Choose orbit, lighting (Earth satellite sunlight, penumbra, umbra), lla (WGS84 rates and velocity heading), access, aer or object.
            #[schemars(with = "String")]
            kind: Option<IgnoredAny>,
            /// Object the report is about.
            #[serde(default)]
            #[schemars(with = "String")]
            target: Option<IgnoredAny>,
            /// Lighting only. Defaults to pinned de440s with naif0012.tls. Explicit analyticPreview is low precision.
            #[serde(default)]
            #[schemars(with = "crate::lighting::SunSource")]
            sun_source: Option<IgnoredAny>,
            /// Report start in signed minutes from the scenario epoch. Defaults to scenario start.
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
            /// AER only. geometry (default), rates (deg/s, deg/s, km/s, positive receding), or summary
            /// (per-window extrema with TAI minutes and time means, deg and km). For summary, sampleSeconds caps the integration panel width.
            #[serde(default)]
            #[schemars(with = "String")]
            series: Option<IgnoredAny>,
            /// Ordered access windows ({startMinutes, endMinutes}) within the requested TAI minute range. Without expectedContextSha256 omit solve inputs.
            /// Up to 10000 positive, ordered, non-overlapping windows. An empty array yields a zero-row report.
            #[serde(default)]
            #[schemars(with = "Vec<Value>")]
            windows: Option<IgnoredAny>,
            /// Access source object (recomputed access or aer).
            #[serde(default)]
            #[schemars(with = "String")]
            from: Option<IgnoredAny>,
            /// Access target object (recomputed access or aer).
            #[serde(default)]
            #[schemars(with = "String")]
            to: Option<IgnoredAny>,
            /// Orbit, LLA or AER sample interval in seconds (at least 1 ns). Orbit defaults to ten equal intervals. LLA and AER default to 60 s. Include the exact end.
            #[serde(default)]
            #[schemars(with = "f64")]
            sample_seconds: Option<IgnoredAny>,
            /// Require the lighting, LLA or recomputed access context SHA-256. AER uses the access context. For access, supplied windows must also match every recomputed endpoint.
            #[serde(default)]
            #[schemars(with = "String")]
            expected_context_sha256: Option<IgnoredAny>,
            /// Access or lighting search step in seconds. Lighting discovery caps the step at 60 s.
            #[serde(default)]
            #[schemars(with = "f64")]
            step_seconds: Option<IgnoredAny>,
            /// Access or lighting event bracket tolerance in seconds.
            #[serde(default)]
            #[schemars(with = "f64")]
            tolerance_seconds: Option<IgnoredAny>,
            /// Recomputed access only (access without windows, checked windows or aer): adaptive (default) or fixed grid.
            #[serde(default)]
            #[schemars(with = "AccessSearchMode")]
            search_mode: Option<IgnoredAny>,
            /// Access constraints as for access.compute, including rangeRate with minKmS and/or maxKmS (positive for recession).
            /// Lighting requires type=lighting, endpoint=from|to, condition=directSun|penumbra|umbra|penumbraOrDirectSun|penumbraOrUmbra|umbraOrDirectSun.
            /// Time constraints require endpoint=from|to. Use type=intervals with action=include|exclude and windowsMinutes
            /// containing [start,stop) TAI minute pairs from epoch. Lists are unioned internally and combined by intersection.
            /// Type=duration filters each resulting window by inclusive minSeconds and/or maxSeconds after splitting.
            /// At most eight temporal constraints and 128 pairs per list.
            /// Azimuth (type=azimuth, 0..360 degrees, decreasing across north) or sunGroundElevation (site only, -90..90 degrees)
            /// requires endpoint=from|to and inclusive minDeg and/or maxDeg. Site azimuth starts north through east.
            /// Spacecraft azimuth starts along projected inertial velocity about geocentric nadir. Sensors inherit their mount.
            /// All lighting and sunGroundElevation filters must use the same sunSource, de440s (default) or explicit analyticPreview.
            #[serde(default)]
            #[schemars(with = "Vec<Value>")]
            constraints: Option<IgnoredAny>,
            $(
                /// Export destination.
                #[serde(default)]
                #[schemars(with = "String")]
                $path: Option<IgnoredAny>,
            )?
        }
    };
}
report_parameters!(ReportPreview);
report_parameters!(ReportGenerate, path);

/// Inspect loaded sources. The full inventory includes local file paths.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KernelList {
    /// Set true for path-free source identities and the ordered set digest, without segment arrays.
    #[serde(default)]
    #[schemars(with = "bool")]
    summary: Option<IgnoredAny>,
}

/// Query an SPK state at an ephemeris time.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct KernelState {
    /// Require this kernel.list summary digest before evaluating. Omit paths from the pinned result.
    #[serde(default)]
    #[schemars(with = "String", length(min = 64, max = 64))]
    expected_kernel_set_sha256: Option<IgnoredAny>,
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
    /// Include each method's registered inputSchema. Availability in a particular transport is checked separately.
    #[serde(default)]
    #[schemars(with = "bool")]
    include_schemas: Option<IgnoredAny>,
}

/// Mount a folder of standards read-only.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct StandardsMount {
    /// Folder to mount.
    #[schemars(with = "String")]
    path: Option<IgnoredAny>,
    /// Explicit user redistribution declarations for 1 to 5 indexed SHA-256 identities. Resets on remount.
    #[serde(default)]
    #[schemars(with = "Vec<String>", length(min = 1, max = 5))]
    redistributable_sha256: Option<IgnoredAny>,
}

/// Search the mounted standards library.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct StandardsSearch {
    /// Nonempty search text, at most 4096 UTF-8 bytes.
    #[schemars(with = "String")]
    query: Option<IgnoredAny>,
    /// Maximum hits, 1 to 100. Defaults to 8.
    #[serde(default)]
    #[schemars(with = "u32", range(min = 1, max = 100))]
    limit: Option<IgnoredAny>,
}

/// Read one document of the mounted standards library by path or SHA-256. Both must identify the same content if supplied.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct StandardsGet {
    /// Document path inside the library.
    #[serde(default)]
    #[schemars(with = "String")]
    path: Option<IgnoredAny>,
    /// Document SHA-256, also accepted as a pin alongside the path.
    #[serde(default)]
    #[schemars(with = "String")]
    sha256: Option<IgnoredAny>,
    /// One-based physical PDF page. Other formats have no pages.
    #[serde(default)]
    #[schemars(with = "u32", range(min = 1))]
    page: Option<IgnoredAny>,
}

/// Ask the configured AI provider a question; nothing is sent without consent.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AiAsk {
    /// Nonempty question, at most 4096 UTF-8 bytes.
    #[schemars(with = "String")]
    question: Option<IgnoredAny>,
    /// Must be true: explicit consent to send the question out.
    #[serde(default)]
    #[schemars(with = "bool")]
    consent: Option<IgnoredAny>,
    /// Optional one-shot scope of 1 to 5 approved redistributable document digests for HTTP. Defaults to question only.
    #[serde(default)]
    #[schemars(with = "Vec<String>", length(min = 1, max = 5))]
    standards_sha256: Option<IgnoredAny>,
}

/// Exact TAI time from 2000-01-01T00:00:00Z. Fraction is always nonnegative.
#[derive(JsonSchema)]
#[serde(deny_unknown_fields)]
struct ScenarioInstant {
    seconds: i64,
    #[schemars(range(max = 999999999))]
    nanoseconds: u32,
}

/// Change scenario properties. Pair start and stop in one representation or use
/// start with duration. Explicit periods must be strictly increasing.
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
    /// UTC start as YYYY-MM-DDTHH:MM:SS[.fffffffff]Z. Use stopUtc or duration.
    #[serde(default)]
    #[schemars(with = "String")]
    start_utc: Option<IgnoredAny>,
    /// UTC end with Z, paired with startUtc. Up to nine fractional digits.
    #[serde(default)]
    #[schemars(with = "String")]
    stop_utc: Option<IgnoredAny>,
    /// Exact TAI start. Use stopTai or duration.
    #[serde(default)]
    #[schemars(with = "ScenarioInstant")]
    start_tai: Option<IgnoredAny>,
    /// Exact TAI end paired with startTai.
    #[serde(default)]
    #[schemars(with = "ScenarioInstant")]
    stop_tai: Option<IgnoredAny>,
    /// Signed TAI minutes from the resulting epoch. Use stopMinutes or duration.
    #[serde(default)]
    #[schemars(with = "f64")]
    start_minutes: Option<IgnoredAny>,
    /// Signed TAI minutes from the same epoch, paired with startMinutes.
    #[serde(default)]
    #[schemars(with = "f64")]
    stop_minutes: Option<IgnoredAny>,
    /// Scenario duration, TAI minutes. Positive with a start, otherwise nonnegative from the current start.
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

#[derive(JsonSchema)]
#[schemars(rename_all = "UPPERCASE")]
enum OemFallbackMethod {
    Linear,
    Lagrange,
    Hermite,
}

#[derive(JsonSchema)]
#[schemars(deny_unknown_fields)]
struct OemFallback {
    method: OemFallbackMethod,
    /// LINEAR 1, LAGRANGE 1..63 or HERMITE odd 3..63.
    #[schemars(range(min = 1, max = 63))]
    degree: u32,
}

/// Import a CCSDS OEM ephemeris file as a satellite.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ObjectImportOem {
    /// Only for segments lacking both interpolation fields. Omit for exact samples only.
    #[serde(default)]
    #[schemars(with = "OemFallback")]
    missing_interpolation: Option<IgnoredAny>,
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
    /// Satellite or facility carrying the sensor.
    #[schemars(with = "String")]
    parent: Option<IgnoredAny>,
    /// Field of view: cone, rect or rectangular; when given, boresight is required too.
    #[serde(default)]
    #[schemars(with = "String")]
    fov_type: Option<IgnoredAny>,
    /// Use fixed (azDeg, elDeg), tracking (target), nadirEci or nadirEcf with fovType. Geocentric nadir requires an Earth satellite. Height follows transverse ICRF or ECEF velocity respectively.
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
    /// For tracking, name a satellite, facility or target distinct from the parent.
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
    /// Use fixed, tracking, nadirEci or nadirEcf. Omit to keep the current mode. Both nadir profiles require an Earth satellite and accept no target or angles.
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
    /// For tracking, name a satellite, facility or target distinct from the parent.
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

/// Simultaneous geometric target minus observer. No access or signal corrections.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RelativeState {
    /// Include satellite-primary RIC and NTC projections and numerical rotating rates. One point gives no sampled rates.
    #[serde(default)]
    #[schemars(with = "bool")]
    orbital_frames: Option<IgnoredAny>,
    /// Observer name, Earth-owned.
    #[schemars(with = "String")]
    from: Option<IgnoredAny>,
    /// Target name, Earth-owned and distinct from the observer.
    #[schemars(with = "String")]
    to: Option<IgnoredAny>,
    /// Inertial axes icrf (default), gcrf or j2000.
    #[serde(default)]
    #[schemars(with = "String")]
    frame: Option<IgnoredAny>,
    /// Signed TAI minute offset from the scenario epoch. Defaults to the cursor.
    #[serde(default)]
    #[schemars(with = "f64")]
    minutes: Option<IgnoredAny>,
    /// Strictly increasing TAI minute offsets from the scenario epoch. Excludes minutes.
    #[serde(default)]
    #[schemars(with = "Vec<f64>", length(min = 1, max = 64))]
    times_minutes: Option<IgnoredAny>,
}

/// Satellite osculating elements from the mission state and verified Earth GM.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ClassicalElements {
    /// Earth satellite name.
    #[schemars(with = "String")]
    name: Option<IgnoredAny>,
    /// Inertial axes icrf (default), j2000 or gcrf.
    #[serde(default)]
    #[schemars(with = "String")]
    frame: Option<IgnoredAny>,
    /// Single signed TAI minute offset. Defaults to the current cursor.
    #[serde(default)]
    #[schemars(with = "f64")]
    minutes: Option<IgnoredAny>,
    /// Strictly increasing TAI minute offsets from the scenario epoch. Excludes minutes.
    #[serde(default)]
    #[schemars(with = "Vec<f64>", length(min = 1, max = 64))]
    times_minutes: Option<IgnoredAny>,
}

/// Position or Earth-fixed WGS84 motion. Inspect epochTai, longitudeDefined and stateContext.geodetic. A basic polar longitude is stored or conventional.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Subpoint {
    /// Object name.
    #[schemars(with = "String")]
    name: Option<IgnoredAny>,
    /// Signed TAI minutes from the epoch. Defaults to current time.
    #[serde(default)]
    #[schemars(with = "f64")]
    minutes: Option<IgnoredAny>,
    /// True adds Earth-only ITRF rates and velocity heading in deg, deg/s, km and km/s. Required for sensors, using their host position. Undefined angles are null.
    #[serde(default)]
    #[schemars(with = "bool")]
    kinematics: Option<IgnoredAny>,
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

/// Geocentric Cartesian states or legacy ICRF positions from the reference epoch.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PropagateTrack {
    /// Name of a satellite, facility, target or center-mounted sensor. Element and SPK tracks are unavailable.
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
    /// Request geocentric positions (km) and velocities (km/s) every 1 ns to 86400 TAI seconds.
    /// Includes the stop. At most 10000 points over 7 days. Omit legacy minutes and step.
    /// Requires an Earth site, TLE, Earth OEM or a sensor on one of these sources.
    #[serde(default)]
    #[schemars(with = "f64")]
    sample_seconds: Option<IgnoredAny>,
    /// With sampleSeconds, signed TAI minutes from the epoch. Supply both bounds or neither for the analysis period.
    #[serde(default)]
    #[schemars(with = "f64")]
    from_minutes: Option<IgnoredAny>,
    /// Inclusive end in signed TAI minutes. Requires fromMinutes and sampleSeconds.
    #[serde(default)]
    #[schemars(with = "f64")]
    to_minutes: Option<IgnoredAny>,
    /// With sampleSeconds, global axes (icrf by default, j2000, gcrf, ecef, itrf, fixed, tod, mod or teme).
    #[serde(default)]
    #[schemars(with = "String")]
    frame: Option<IgnoredAny>,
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

#[derive(JsonSchema)]
enum RotationModel {
    #[schemars(rename = "p03-meeus4-gast-v1")]
    Equinox,
    #[schemars(rename = "iers2010-5.2abd-v1")]
    Cio,
}

/// Load a local finals2000A daily file. Reopening a project requires the same digest and policy.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct EopLoad {
    /// Local file. Persist the SHA-256, prediction policy and rotation model only.
    #[schemars(with = "String")]
    path: Option<IgnoredAny>,
    /// Expected SHA-256 of exact file bytes, in hexadecimal.
    #[schemars(with = "String")]
    sha256: Option<IgnoredAny>,
    /// Allow predicted UT1 and polar motion. Defaults to the saved policy, otherwise false.
    #[serde(default)]
    #[schemars(with = "bool")]
    allow_predicted: Option<IgnoredAny>,
    /// Use the saved model by default. Selecting CIO requires verified host tables.
    #[serde(default)]
    #[schemars(with = "RotationModel")]
    rotation_model: Option<IgnoredAny>,
    /// Explicitly change a saved digest, prediction policy or rotation model.
    #[serde(default)]
    #[schemars(with = "bool")]
    replace: Option<IgnoredAny>,
}

#[derive(JsonSchema)]
#[schemars(rename_all = "lowercase")]
enum EarthRotationMode {
    Mission,
    Compare,
}

/// Sample at one instant. With neither time argument, sample the current cursor.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct EopAt {
    /// Include the mission Earth attitude or compare with host-provided IERS 2010 series at the same epoch.
    #[serde(default)]
    #[schemars(with = "EarthRotationMode")]
    rotation: Option<IgnoredAny>,
    /// TAI minutes from the scenario epoch. Exclusive with epoch.
    #[serde(default)]
    #[schemars(with = "f64")]
    minutes: Option<IgnoredAny>,
    /// UTC RFC 3339 or TAI seconds as a string. Exclusive with minutes.
    #[serde(default)]
    #[schemars(with = "String")]
    epoch: Option<IgnoredAny>,
}

/// Set constant Earth orientation. Replacing a daily file requires all three values.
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
    /// Legacy exponential drag with corotating air and zero EOP, off by default.
    /// SpaceEnv requires a separate, authorized host call.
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

/// Write an orbit, access or aer report as an SVG or PNG chart file.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ReportChart {
    /// Orbit charts use position (default) or velocity in ICRF. AER charts use geometry (default) or rates in deg/s and km/s.
    #[serde(default)]
    #[schemars(with = "String")]
    series: Option<IgnoredAny>,
    /// Report kind: orbit, access or aer.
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
    /// Chart start in signed minutes from the scenario epoch. Defaults to scenario start.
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
    /// Ordered access windows ({startMinutes, endMinutes}) within the requested TAI minute range. Without expectedContextSha256 omit solve inputs.
    /// Charts require 1 to 10000 positive, ordered, non-overlapping windows.
    #[serde(default)]
    #[schemars(with = "Vec<Value>")]
    windows: Option<IgnoredAny>,
    /// Access source object (recomputed access or aer).
    #[serde(default)]
    #[schemars(with = "String")]
    from: Option<IgnoredAny>,
    /// Access target object (recomputed access or aer).
    #[serde(default)]
    #[schemars(with = "String")]
    to: Option<IgnoredAny>,
    /// Orbit or AER sample interval in seconds (at least 1 ns). Orbit defaults to ten equal intervals. AER defaults to 60 s. Include the exact end.
    #[serde(default)]
    #[schemars(with = "f64")]
    sample_seconds: Option<IgnoredAny>,
    /// Recompute access or AER and require this access context SHA-256. For access, supplied windows must also match every recomputed endpoint.
    #[serde(default)]
    #[schemars(with = "String")]
    expected_context_sha256: Option<IgnoredAny>,
    /// Access search step, seconds. Independent of AER report cadence.
    #[serde(default)]
    #[schemars(with = "f64")]
    step_seconds: Option<IgnoredAny>,
    /// Access event time tolerance, seconds.
    #[serde(default)]
    #[schemars(with = "f64")]
    tolerance_seconds: Option<IgnoredAny>,
    /// Recomputed access only (access without windows, checked windows or aer): adaptive (default) or fixed grid.
    #[serde(default)]
    #[schemars(with = "AccessSearchMode")]
    search_mode: Option<IgnoredAny>,
    /// Access constraints as for access.compute, including rangeRate with minKmS and/or maxKmS (positive for recession).
    /// Lighting requires type=lighting, endpoint=from|to, condition=directSun|penumbra|umbra|penumbraOrDirectSun|penumbraOrUmbra|umbraOrDirectSun.
    /// Time constraints require endpoint=from|to. Use type=intervals with action=include|exclude and windowsMinutes
    /// containing [start,stop) TAI minute pairs from epoch. Lists are unioned internally and combined by intersection.
    /// Type=duration filters each resulting window by inclusive minSeconds and/or maxSeconds after splitting.
    /// At most eight temporal constraints and 128 pairs per list.
    /// Azimuth (type=azimuth, 0..360 degrees, decreasing across north) or sunGroundElevation (site only, -90..90 degrees)
    /// requires endpoint=from|to and inclusive minDeg and/or maxDeg. Site azimuth starts north through east.
    /// Spacecraft azimuth starts along projected inertial velocity about geocentric nadir. Sensors inherit their mount.
    /// All lighting and sunGroundElevation filters must use the same sunSource, de440s (default) or explicit analyticPreview.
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
    /// Expected kernel kind. Use spk, binary-pck or text-pck with an independent digest, or non-spk for legacy loading.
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
    /// Require the ordered kernel.list summary digest before selecting GM and radii. Pinned results omit paths.
    #[serde(default)]
    #[schemars(with = "String", length(min = 64, max = 64))]
    expected_kernel_set_sha256: Option<IgnoredAny>,
    /// NAIF id of the body.
    #[schemars(with = "i32")]
    body: Option<IgnoredAny>,
    /// Compare 1 to 31 additional unique body IDs in order. Requires expectedKernelSetSha256.
    #[serde(default)]
    #[schemars(with = "Vec<i32>", length(min = 1, max = 31))]
    compare_with: Option<IgnoredAny>,
    /// With compareWith, fail the entire request if any GM or set of radii is absent.
    #[serde(default)]
    #[schemars(with = "bool")]
    require_complete: Option<IgnoredAny>,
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

/// Query a host-selected CK. The default is zero tolerance in the native axes.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schemars(extend(
    "oneOf" = [{"required":["encodedTicks"]},{"required":["requestEtTdbSeconds"]}],
    "dependentRequired" = {"maxEtOffsetSeconds":["requestEtTdbSeconds"]}
))]
pub struct KernelPointing {
    /// Identity from kernel.list pointingSource.sha256, distinct from the orbit kernel set.
    #[schemars(with = "String", length(min = 64, max = 64))]
    expected_source_sha256: IgnoredAny,
    /// Replay guard from a previous response. A different request or result is stale.
    #[serde(default)]
    #[schemars(with = "String", length(min = 64, max = 64))]
    expected_result_sha256: Option<IgnoredAny>,
    /// Continuous encoded spacecraft clock ticks. Excludes requestEtTdbSeconds.
    #[serde(default)]
    #[schemars(with = "f64", range(min = 0.0))]
    encoded_ticks: Option<IgnoredAny>,
    /// TDB seconds past J2000 for this clock. Excludes encodedTicks.
    #[serde(default)]
    #[schemars(with = "f64")]
    request_et_tdb_seconds: Option<IgnoredAny>,
    /// ET-only inclusive absolute limit for both the clock round trip and the hit. Defaults to zero seconds.
    #[serde(default)]
    #[schemars(with = "f64", range(min = 0.0))]
    max_et_offset_seconds: Option<IgnoredAny>,
    /// Nonnegative tolerance in continuous encoded ticks. Defaults to zero.
    #[serde(default)]
    #[schemars(with = "f64", range(min = 0.0))]
    tolerance_ticks: Option<IgnoredAny>,
    /// Native frame by default. Conversions require a single inertial source and built-in axes 1 through 21.
    #[serde(default)]
    #[schemars(with = "i32")]
    output_frame: Option<IgnoredAny>,
    /// Only search segments that supply angular velocity. Default false.
    #[serde(default)]
    #[schemars(with = "bool")]
    require_rates: Option<IgnoredAny>,
}

/// A body's or instrument's orientation from the loaded kernels.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct KernelOrientation {
    /// Require this kernel.list summary digest before evaluating. Omit paths from the pinned result.
    #[serde(default)]
    #[schemars(with = "String", length(min = 64, max = 64))]
    expected_kernel_set_sha256: Option<IgnoredAny>,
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
    /// PCK frame class ID, not a body center ID. Used when instrument is absent.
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
