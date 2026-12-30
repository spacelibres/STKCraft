//! Shared access predicates and source contract for the producer and replay.
use super::*;
use crate::propagation::lunisolar::{self as model, Lighting};
use serde::{Deserialize, Serialize};

pub const LIGHTING_ACCESS_LEMMA: &str = "Stkcraft.lighting_access";

/// The default requires the pinned planetary and leap-second kernels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum SunSource {
    #[default]
    De440s,
    AnalyticPreview,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum AccessEndpoint {
    From,
    To,
}

/// The six phase sets in STK's publicly documented AgECnstrLighting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum LightingCondition {
    DirectSun,
    Penumbra,
    PenumbraOrDirectSun,
    PenumbraOrUmbra,
    Umbra,
    UmbraOrDirectSun,
}

impl LightingCondition {
    pub const ALL: [Self; 6] =
        [Self::DirectSun, Self::Penumbra, Self::Umbra, Self::PenumbraOrDirectSun, Self::PenumbraOrUmbra, Self::UmbraOrDirectSun];

    /// Use the same phase selection for display and computation in both clients.
    pub fn caption(self, [sun, penumbra, umbra]: [&str; 3]) -> String {
        let text = [(Lighting::Sunlight, sun), (Lighting::Penumbra, penumbra), (Lighting::Umbra, umbra)]
            .into_iter()
            .filter_map(|(phase, label)| self.accepts(phase).then_some(label))
            .collect::<Vec<_>>()
            .join(" + ");
        function_result("modules::LightingCondition::caption", || json!({"input":{"condition":self},"output":{"bytes":text.len()}}));
        text
    }

    pub fn accepts(self, phase: Lighting) -> bool {
        let selected = match self {
            Self::DirectSun => phase == Lighting::Sunlight,
            Self::Penumbra => phase == Lighting::Penumbra,
            Self::Umbra => phase == Lighting::Umbra,
            Self::PenumbraOrDirectSun => phase != Lighting::Umbra,
            Self::PenumbraOrUmbra => phase != Lighting::Sunlight,
            Self::UmbraOrDirectSun => phase != Lighting::Penumbra,
        };
        function_result("modules::LightingCondition::accepts", || json!({"input":{"condition":self,"phase":phase},"output":{"accepted":selected}}));
        selected
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
enum LightingTag {
    Lighting,
}

/// One endpoint on the directed access. The source is common to all
/// filters in a solve. A sensor uses its mount's position.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LightingFilter {
    #[serde(rename = "type")]
    tag: LightingTag,
    pub endpoint: AccessEndpoint,
    pub condition: LightingCondition,
    #[serde(default)]
    pub sun_source: SunSource,
}

impl LightingFilter {
    pub fn new(endpoint: AccessEndpoint, condition: LightingCondition, sun_source: SunSource) -> Self {
        let filter = Self { tag: LightingTag::Lighting, endpoint, condition, sun_source };
        function_result(
            "modules::LightingFilter::new",
            || json!({"input":{"endpoint":endpoint,"condition":condition,"source":sun_source},"output":filter}),
        );
        filter
    }
}

// Serde omission keeps existing unlit records byte-compatible. The
// enclosing geometry trace records the count without recursive logging.
pub(super) const fn is_zero(value: &u64) -> bool {
    *value == 0
}

/// The table describes the local tangent horizon for ground mounts and
/// Earth's apparent disk for spacecraft. No terrain or refraction model.
pub fn lighting_contract(source: SunSource) -> Value {
    let mut result = json!({
        "model":model::LIGHTING_ID, "sunSource":source, "sunRadiusKm":model::SUN_RADIUS_KM,
        "solarFrame":"icrf", "probeFrame":"ecef", "timeScale":"TAI",
        "satellite":"sphereWgs84EquatorialRadius", "surface":"localGeodeticHorizon",
        "atmosphere":false,"terrain":false,"lightTime":false,
        "geometryPackageSha256":crate::releases::GEOMETRY_SHA256,
        "contactLemma":model::LIGHTING_LEMMA,"conditionLemma":LIGHTING_ACCESS_LEMMA,
        "proofScope":"real angle inequalities only","algorithmStatus":"unproved"
    });
    if source == SunSource::De440s {
        result["spkSha256"] = json!(model::SPK_SHA256);
        result["lskSha256"] = json!(model::LSK_SHA256);
        result["tdbToTtScale"] = json!(model::TDB_TO_TT_SCALE);
    }
    function_result(
        "modules::access::lighting_contract",
        || json!({"input":{"source":source},"output":{"model":model::LIGHTING_ID,"pinned":source==SunSource::De440s}}),
    );
    result
}
