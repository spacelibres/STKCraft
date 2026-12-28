//! SpaceEnv protocol boundary. The host pins a local executable or approved
//! deployment, correlates JSON-RPC IDs and bounds transport and response sizes.
//! Only a verified tool name and its arguments may cross the boundary.

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

use serde_json::{Value, json};
use stkcraft_trace::function_result;

pub const VERSION: &str = "0.1.65";
pub const WORKFLOW: &str = "spaceenv_workflow";
pub const CAPABILITIES: &str = "spaceenv_capabilities";
pub const FIELD_TOOL: &str = "spaceenv_magnetic_field";
pub const SPECTRUM_TOOL: &str = "spaceenv_radiation_spectrum";
pub const MAX_ENERGIES: usize = 256;
pub const STENCIL_MEV: f64 = 0.001;
pub const WMM_HEIGHT_KM: [f64; 2] = [-1., 850.];

/// The selection stays local. The tool and arguments are read-only to
/// prevent edits between review and invocation. Traced by request and reply.
#[derive(Clone, Debug, PartialEq)]
pub struct Request<M> {
    pub(crate) model: M,
    pub(crate) tool: &'static str,
    pub(crate) arguments: Value,
}
impl<M> Request<M> {
    pub const fn tool(&self) -> &'static str {
        self.tool
    }
    pub const fn arguments(&self) -> &Value {
        &self.arguments
    }
}

/// Require structured MCP results. Plain text and driver errors never carry
/// a model result. Missing isError is equivalent to false as specified by MCP.
pub(crate) fn body(result: &Value) -> Option<&Value> {
    let data = result.get("structuredContent").filter(|content| {
        result.get("isError").is_none_or(|flag| flag == false)
            && content.get("status").is_some_and(|s| s == "ok")
            && content.get("library_version").is_some_and(|s| s == VERSION)
    });
    function_result("modules::environment::body", || {
        json!({
            "input":{"structured":result.get("structuredContent").is_some(),"expected_version":VERSION},
            "output":{"accepted":data.is_some()},"error":data.is_none()
        })
    });
    data
}

pub(crate) fn discover<'a>(tool: &'static str, provider_sha256: [u8; 32], workflow: &Value, capabilities: &'a Value) -> Option<&'a Value> {
    let result = (|| {
        if provider_sha256 == [0; 32] {
            return None;
        }
        let workflow = body(workflow)?;
        if workflow.get("skill_name")? != "spacelibre-spaceenv" || workflow.get("skill_markdown")?.as_str()?.is_empty() {
            return None;
        }
        let data = body(capabilities)?;
        let tools = data.get("available_tools")?.as_array()?;
        (tools.len() <= 256 && [WORKFLOW, CAPABILITIES, tool].iter().all(|name| tools.iter().filter(|t| t.as_str() == Some(*name)).count() == 1))
            .then_some(data)
    })();
    function_result("modules::environment::discover", || {
        json!({
            "input":{"tool":tool,"version":VERSION,"provider_sha256":provider_sha256},
            "output":{"compatible":result.is_some()},"error":result.is_none()
        })
    });
    result
}

/// Product families supported by the v0.1.65 adapter. A short model label
/// does not establish a release. Match the exact pre-approved data digest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Product {
    Igrf,
    Wmm2025,
    Ae8Min,
    Ae8Max,
    Ap8Min,
    Ap8Max,
}

impl Product {
    /// Traced by Dataset::discover and Dataset::request.
    pub const fn tool(self) -> &'static str {
        match self {
            Self::Igrf | Self::Wmm2025 => FIELD_TOOL,
            _ => SPECTRUM_TOOL,
        }
    }
    const fn label(self) -> &'static str {
        match self {
            Self::Igrf => "IGRF00",
            Self::Wmm2025 => "WMM-2025",
            Self::Ae8Min => "Ae8Min",
            Self::Ae8Max => "Ae8Max",
            Self::Ap8Min => "Ap8Min",
            Self::Ap8Max => "Ap8Max",
        }
    }
}

/// Independently approved local inputs. The digest is lowercase hex for
/// the complete parsed file. Neither paths nor a server-selected default.
#[derive(Clone, Copy)]
pub struct Selection<'a> {
    pub product: Product,
    pub id: &'a str,
    pub sha256: &'a str,
}

#[derive(Debug, Clone, PartialEq)]
enum Domain {
    Field { years: [f64; 2], heights_km: [f64; 2] },
    Spectrum { first_mev: f64, last_mev: f64, max_count: usize },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Dataset {
    field_echo: FieldEcho,
    provider_sha256: [u8; 32],
    product: Product,
    domain: Domain,
    // Copy only the bounded, flat registration described by the protocol.
    registration: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpectrumKind {
    Integral,
    Differential,
}

#[derive(Clone, Copy, Debug)]
pub enum Input<'a> {
    /// UTC year fraction and WGS84 ellipsoidal coordinates.
    Field { decimal_year: f64, latitude_deg: f64, longitude_deg: f64, height_km: f64 },
    /// Historical coordinates supplied with their own provenance. No IGRF
    /// or geographic position is an acceptable substitute.
    Spectrum { native_l: f64, native_b_over_b0: f64, energies_mev: &'a [f64], kind: SpectrumKind },
}

pub type RegisteredRequest = Request<Dataset>;

/// A host may explicitly approve one adjacent binary64 value for continuous
/// magnetic inputs when a JSON number is parsed differently by the service.
/// The response retains all four evaluated values even in exact mode.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum FieldEcho {
    #[default]
    Exact,
    AdjacentBinary64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EvaluatedFieldPoint {
    pub decimal_year: f64,
    pub latitude_deg: f64,
    pub longitude_deg: f64,
    pub height_km: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FluxPoint {
    pub energy_mev: f64,
    /// None is the explicit unavailable_or_below_resolution state only.
    /// Integral units m^-2 s^-1. Differential units m^-2 s^-1 MeV^-1.
    pub flux: Option<f64>,
}

#[derive(Debug, PartialEq)]
pub enum ModelOutput {
    /// Earth internal field only. WGS84 geodetic north, east, down in tesla.
    InternalField { evaluated: EvaluatedFieldPoint, ned_t: [f64; 3], total_t: f64 },
    /// Historical omnidirectional model. This is not a dose or observation.
    Spectrum { kind: SpectrumKind, points: Vec<FluxPoint> },
}

impl Dataset {
    /// Check both namespaces to prevent a single local alias from selecting
    /// different inputs. Fail closed on malformed or changed registrations.
    pub fn discover(provider_sha256: [u8; 32], selection: Selection<'_>, workflow: &Value, capabilities: &Value) -> Option<Self> {
        let Selection { product, id, sha256 } = selection;
        let result = (|| {
            let caps = discover(product.tool(), provider_sha256, workflow, capabilities)?;
            let valid_id = |s: &str| (1..=64).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'));
            if !valid_id(id)
                || sha256.len() != 64
                || !sha256.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
                || sha256.bytes().all(|c| c == b'0')
            {
                return None;
            }
            let coefficients = caps.get("coefficient_inputs")?.as_array()?;
            let maps = caps.get("radiation_inputs")?.as_array()?;
            if coefficients.len().checked_add(maps.len())? > 256 {
                return None;
            }
            let mut seen = std::collections::BTreeSet::new();
            for row in coefficients.iter().chain(maps) {
                let key = row.get("id")?.as_str()?;
                if !valid_id(key) || !seen.insert(key) {
                    return None;
                }
            }
            let list = if product.tool() == FIELD_TOOL { coefficients } else { maps };
            let row = list.iter().find(|row| row.get("id").and_then(Value::as_str) == Some(id))?;
            let bytes = row.get("bytes")?.as_u64()?;
            if !(1..=134_217_728).contains(&bytes) || row.get("sha256")? != sha256 || row.get("model")? != product.label() {
                return None;
            }
            let mut record = json!({"id":id,"sha256":sha256,"model":product.label(),"bytes":bytes});
            let pair = |key: &str| -> Option<[f64; 2]> {
                let [a, b] = row.get(key)?.as_array()?.as_slice() else { return None };
                let (a, b) = (a.as_f64()?, b.as_f64()?);
                (a.is_finite() && b.is_finite() && a < b).then_some([a, b])
            };
            let domain = match product {
                Product::Igrf | Product::Wmm2025 => {
                    let years = pair("validity_decimal_year")?;
                    let format = row.get("format")?.as_str()?;
                    let heights_km = match (product, format) {
                        // Preserve the actual spelling in the 0.1.65 protocol.
                        (Product::Igrf, "IgfrCof") => pair("geodetic_height_range_km")?,
                        // MIL-PRF-89500B. Missing WMM limits are not unlimited.
                        (Product::Wmm2025, "WmmCof") if years == [2025., 2030.] && row.get("geodetic_height_range_km")?.is_null() => WMM_HEIGHT_KM,
                        _ => return None,
                    };
                    record["format"] = json!(format);
                    record["validity_decimal_year"] = row.get("validity_decimal_year")?.clone();
                    record["geodetic_height_range_km"] = row.get("geodetic_height_range_km")?.clone();
                    Domain::Field { years, heights_km }
                }
                _ => {
                    let max_count = usize::try_from(caps.get("limits")?.get("spectrum_thresholds")?.as_u64()?).ok()?;
                    if !(1..=MAX_ENERGIES).contains(&max_count) {
                        return None;
                    }
                    let nodes = row.get("energy_nodes_mev")?.as_array()?;
                    if !(2..=MAX_ENERGIES).contains(&nodes.len()) {
                        return None;
                    }
                    let mut previous = 0.;
                    for node in nodes {
                        let energy = node.as_f64()?;
                        if !energy.is_finite() || energy <= previous {
                            return None;
                        }
                        previous = energy;
                    }
                    record["energy_nodes_mev"] = Value::Array(nodes.clone());
                    Domain::Spectrum { first_mev: nodes.first()?.as_f64()?, last_mev: previous, max_count }
                }
            };
            if &record != row {
                return None;
            }
            Some(Self { provider_sha256, product, domain, registration: record, field_echo: FieldEcho::Exact })
        })();
        function_result("modules::environment::Dataset::discover", || {
            json!({
                "input":{"provider_sha256":provider_sha256,"model":product.label(),"tool":product.tool(),"version":VERSION},
                "output":{"data_sha256":result.as_ref().map(|_|sha256)},"error":result.is_none()
            })
        });
        result
    }

    /// Traced at discovery and request validation. Registration is local
    /// evidence, never included in the outbound tool parameters.
    pub const fn with_field_echo(mut self, policy: FieldEcho) -> Self {
        self.field_echo = policy;
        self
    }
    pub const fn field_echo(&self) -> FieldEcho {
        self.field_echo
    }
    pub const fn registration(&self) -> &Value {
        &self.registration
    }
    pub const fn provider_sha256(&self) -> [u8; 32] {
        self.provider_sha256
    }
    pub const fn product(&self) -> Product {
        self.product
    }

    pub fn request(&self, input: Input<'_>) -> Option<RegisteredRequest> {
        let result = (|| {
            let id = self.registration.get("id")?.as_str()?;
            let arguments = match (&self.domain, input) {
                (
                    Domain::Field { years: [lo, hi], heights_km: [bottom, top] },
                    Input::Field { decimal_year, latitude_deg, longitude_deg, height_km },
                ) => {
                    if !(*lo..=*hi).contains(&decimal_year)
                        || (self.product == Product::Wmm2025 && decimal_year == *hi)
                        || !(*bottom..=*top).contains(&height_km)
                        || !(-90.0..=90.0).contains(&latitude_deg)
                        || !(-180.0..=180.0).contains(&longitude_deg)
                    {
                        return None;
                    }
                    json!({"coefficient_id":id,"decimal_year":decimal_year,"latitude_deg":latitude_deg,"longitude_deg":longitude_deg,"height_km":height_km})
                }
                (Domain::Spectrum { first_mev, last_mev, max_count }, Input::Spectrum { native_l, native_b_over_b0, energies_mev, kind }) => {
                    let l_range = match self.product {
                        Product::Ae8Min | Product::Ae8Max => 1.2..=12.,
                        Product::Ap8Min | Product::Ap8Max => 1.0..=11.,
                        _ => return None,
                    };
                    let differential = kind == SpectrumKind::Differential;
                    let half = if differential { STENCIL_MEV } else { 0. };
                    if !l_range.contains(&native_l)
                        || !(1.0..=1000.).contains(&native_b_over_b0)
                        || !(1..=*max_count).contains(&energies_mev.len())
                        || !energies_mev.iter().all(|e| e.is_finite() && e - half >= *first_mev && e + half <= *last_mev)
                    {
                        return None;
                    }
                    json!({"map_id":id,"native_l":native_l,"native_b_over_b0":native_b_over_b0,"energies_mev":energies_mev,"differential":differential})
                }
                _ => return None,
            };
            Some(Request { model: self.clone(), tool: self.product.tool(), arguments })
        })();
        function_result("modules::environment::Dataset::request", || {
            json!({
                "input":{"tool":self.product.tool(),"version":VERSION,"data_sha256":self.registration.get("sha256"),
                    "adjacent_field_echo":self.field_echo==FieldEcho::AdjacentBinary64,
                    "count":match input {Input::Field{..}=>1,Input::Spectrum{energies_mev,..}=>energies_mev.len()}},
                "output":{"prepared":result.is_some()},"error":result.is_none()
            })
        });
        result
    }
}

impl RegisteredRequest {
    /// Traced by request and model_output. Always enforce the ID and digest
    /// from discovery even when two inputs have identical energy nodes.
    pub const fn dataset(&self) -> &Dataset {
        &self.model
    }

    pub fn model_output(&self, reply: &Value) -> Option<ModelOutput> {
        let result = (|| {
            let data = body(reply)?;
            if data.get("input")? != self.model.registration() {
                return None;
            }
            let args = &self.arguments;
            match self.tool {
                FIELD_TOOL => {
                    let p = data.get("position")?;
                    if data.get("frame")? != "geodetic NED" || data.get("model_kind")? != "internal_only" || p.get("ellipsoid")? != "WGS84" {
                        return None;
                    }
                    let checked = |source: &Value, key: &str| -> Option<f64> {
                        let sent = args.get(key)?.as_f64()?;
                        let got = source.get(key)?.as_f64()?;
                        // Never shift an exact zero, cross a sign or year
                        // boundary, or move a defined meridian onto a pole.
                        let adjacent = self.model.field_echo == FieldEcho::AdjacentBinary64
                            && sent.is_normal()
                            && got.is_normal()
                            && sent.to_bits().abs_diff(got.to_bits()) == 1
                            && (key != "decimal_year" || (sent.fract() != 0. && got.fract() != 0. && sent.floor() == got.floor()))
                            && (key != "latitude_deg" || (sent.abs() < 90. && got.abs() < 90.));
                        (got == sent || adjacent).then_some(got)
                    };
                    let evaluated = EvaluatedFieldPoint {
                        decimal_year: checked(data, "decimal_year")?,
                        latitude_deg: checked(p, "latitude_deg")?,
                        longitude_deg: checked(p, "longitude_deg")?,
                        height_km: checked(p, "height_km")?,
                    };
                    // The same model limits apply to actual and requested coordinates.
                    if self.model.field_echo == FieldEcho::AdjacentBinary64 {
                        self.model.request(Input::Field {
                            decimal_year: evaluated.decimal_year,
                            latitude_deg: evaluated.latitude_deg,
                            longitude_deg: evaluated.longitude_deg,
                            height_km: evaluated.height_km,
                        })?;
                    }
                    let vector = |key: &str| -> Option<[f64; 3]> {
                        let [n, e, d] = data.get(key)?.as_array()?.as_slice() else { return None };
                        Some([n.as_f64()?, e.as_f64()?, d.as_f64()?])
                    };
                    let ned_t = vector("field_t")?;
                    let [n, e, d] = ned_t;
                    let total_t = data.get("total_t")?.as_f64()?;
                    // Redundant values test response consistency only. This
                    // tolerance covers arithmetic rounding, not field accuracy.
                    let agrees = |x: f64, y: f64| x.is_finite() && y.is_finite() && (x - y).abs() <= 16. * f64::EPSILON * x.abs().max(y.abs());
                    if !agrees(n.hypot(e).hypot(d), total_t)
                        || total_t < 0.
                        || !ned_t.into_iter().zip(vector("field_nt")?).all(|(t, nt)| agrees(t * 1e9, nt))
                    {
                        return None;
                    }
                    Some(ModelOutput::InternalField { evaluated, ned_t, total_t })
                }
                SPECTRUM_TOOL => {
                    let (kind, unit, quantity, key, other) = if args.get("differential")?.as_bool()? {
                        (
                            SpectrumKind::Differential,
                            "m^-2 s^-1 MeV^-1",
                            "omnidirectional fixed-stencil differential flux",
                            "flux_m2_s_mev",
                            "flux_m2_s",
                        )
                    } else {
                        (SpectrumKind::Integral, "m^-2 s^-1", "omnidirectional integral flux above threshold", "flux_m2_s", "flux_m2_s_mev")
                    };
                    if data.get("energy_unit")? != "MeV"
                        || data.get("flux_unit")? != unit
                        || data.get("quantity")? != quantity
                        || data.get("native_l")? != args.get("native_l")?
                        || data.get("native_b_over_b0")? != args.get("native_b_over_b0")?
                    {
                        return None;
                    }
                    let values = data.get("values")?.as_array()?;
                    let requested = args.get("energies_mev")?.as_array()?;
                    if values.len() != requested.len() {
                        return None;
                    }
                    let mut points = Vec::with_capacity(requested.len());
                    for (energy, row) in requested.iter().zip(values) {
                        if row.get("energy_mev")? != energy || row.get(other).is_some() {
                            return None;
                        }
                        let flux = row.get(key)?;
                        let value = match row.get("status")?.as_str()? {
                            "available" => {
                                let v = flux.as_f64()?;
                                if !v.is_finite() || v < 0. {
                                    return None;
                                }
                                if kind == SpectrumKind::Integral {
                                    let log = row.get("log10_flux_cm2_s")?.as_f64()?;
                                    if v == 0. || !log.is_finite() || ((v.log10() - 4.) - log).abs() > 64. * f64::EPSILON * log.abs().max(1.) {
                                        return None;
                                    }
                                }
                                Some(v)
                            }
                            "unavailable_or_below_resolution"
                                if flux.is_null() && (kind == SpectrumKind::Differential || row.get("log10_flux_cm2_s")?.is_null()) =>
                            {
                                None
                            }
                            _ => return None,
                        };
                        points.push(FluxPoint { energy_mev: energy.as_f64()?, flux: value });
                    }
                    Some(ModelOutput::Spectrum { kind, points })
                }
                _ => None,
            }
        })();
        function_result("modules::environment::RegisteredRequest::model_output", || {
            json!({
                "input":{"tool":self.tool,"version":VERSION,"data_sha256":self.model.registration.get("sha256")},
                "output":result.as_ref().map(|m|match m{
                    ModelOutput::InternalField{evaluated,ned_t,total_t}=>json!({"geodetic_ned_t":ned_t,"total_t":total_t,
                        "utc_decimal_year":evaluated.decimal_year,"latitude_deg":evaluated.latitude_deg,"longitude_deg":evaluated.longitude_deg,"height_km":evaluated.height_km}),
                    ModelOutput::Spectrum{kind,points}=>json!({"differential":*kind==SpectrumKind::Differential,"count":points.len(),"missing":points.iter().filter(|p|p.flux.is_none()).count()})
                }),"error":result.is_none()
            })
        });
        result
    }
}
