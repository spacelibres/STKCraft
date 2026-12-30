//! Project-owned edit decisions. Access windows and events are never inputs.
use super::{ObjectInfo, Scenario, ScenarioError, validate_object_name};
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize, de};
use serde_json::{Value, json};
use stkcraft_modules::access::{AccessEndpoint, LightingFilter};
pub use stkcraft_modules::access::{AngleFilter, LightingCondition, SunSource};
use stkcraft_trace::function_result;

pub const MAX_VIEWS: usize = 16;
pub const MAX_TRACKS: usize = 8;
pub const MAX_PINNED_INTERVALS: usize = 20_000;
pub const MAX_ZOOM_POWER: u8 = 12;

// Serde structs also accept positional arrays. Require a map at each JSON
// boundary so a misplaced field can never silently change a constraint.
#[derive(Deserialize)]
#[serde(transparent, bound(deserialize = "T: Deserialize<'de>"))]
struct Entry<T>(#[serde(deserialize_with = "named_fields")] T);

pub(super) fn named_fields<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<T, D::Error> {
    struct Fields<T>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>> de::Visitor<'de> for Fields<T> {
        type Value = T;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            let r = f.write_str("a timeline object with named fields");
            function_result("scenario::timeline::Fields::expecting", || json!({"input":{"object":true},"output":{"formatted":r.is_ok()}}));
            r
        }
        fn visit_map<M: de::MapAccess<'de>>(self, m: M) -> Result<T, M::Error> {
            let r = T::deserialize(de::value::MapAccessDeserializer::new(m));
            function_result(
                "scenario::timeline::Fields::visit_map",
                || json!({"input":{"object":true},"output":{"decoded":r.is_ok()},"error":r.is_err()}),
            );
            r
        }
    }
    let r = d.deserialize_map(Fields::<T>(std::marker::PhantomData));
    function_result(
        "scenario::timeline::named_fields",
        || json!({"input":{"require_object":true},"output":{"decoded":r.is_ok()},"error":r.is_err()}),
    );
    r
}

/// Stop at the first excess item without allocating from an untrusted size hint.
pub(super) fn bounded<'de, D: Deserializer<'de>, T: Deserialize<'de>, const N: usize>(d: D) -> Result<Vec<T>, D::Error> {
    let r = bounded_items::<D, Entry<T>, N>(d).map(|rows| rows.into_iter().map(|row| row.0).collect::<Vec<_>>());
    function_result(
        "scenario::timeline::bounded",
        || json!({"input":{"limit":N},"output":{"entries":r.as_ref().ok().map(Vec::len)},"error":r.is_err()}),
    );
    r
}

/// Scalar IDs share the allocation bound. Object rows still require named fields above.
pub(super) fn bounded_items<'de, D: Deserializer<'de>, T: Deserialize<'de>, const N: usize>(d: D) -> Result<Vec<T>, D::Error> {
    struct List<T, const LIMIT: usize>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>, const LIMIT: usize> de::Visitor<'de> for List<T, LIMIT> {
        type Value = Vec<T>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            let r = write!(f, "a list with up to {LIMIT} entries");
            function_result("scenario::timeline::List::expecting", || json!({"input":{"limit":LIMIT},"output":{"formatted":r.is_ok()}}));
            r
        }
        fn visit_seq<A: de::SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut entries = Vec::new();
            let r = (|| {
                while entries.len() < LIMIT {
                    let Some(item) = seq.next_element()? else { return Ok(()) };
                    entries.push(item);
                }
                if seq.next_element::<de::IgnoredAny>()?.is_some() {
                    return Err(de::Error::custom("too many project entries"));
                }
                Ok(())
            })();
            function_result(
                "scenario::timeline::List::visit_seq",
                || json!({"input":{"limit":LIMIT},"output":{"entries":entries.len()},"error":r.is_err()}),
            );
            r.map(|()| entries)
        }
    }
    let r = d.deserialize_seq(List::<T, N>(std::marker::PhantomData));
    function_result(
        "scenario::timeline::bounded_items",
        || json!({"input":{"limit":N},"output":{"entries":r.as_ref().ok().map(Vec::len)},"error":r.is_err()}),
    );
    r
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TimelineView {
    pub name: String,
    #[serde(deserialize_with = "bounded::<_,_,MAX_TRACKS>")]
    #[schemars(with = "Vec<TimelineTrack>", length(min = 1, max = 8))]
    pub tracks: Vec<TimelineTrack>,
    pub compact: bool,
    /// Left edge as a fraction of the full scenario duration.
    pub left: f64,
    #[schemars(range(max = 12))]
    pub zoom_power: u8,
    /// Zero-based row, including hidden rows.
    pub selected: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TimelineTrack {
    pub from_id: u32,
    pub to_id: u32,
    #[serde(deserialize_with = "named_fields")]
    #[schemars(with = "TrackFilters")]
    pub filters: TrackFilters,
    pub visible: bool,
    #[schemars(range(max = 7))]
    pub swatch: usize,
}

/// The two directed endpoints share a single, explicit solar model.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TrackLighting {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<LightingCondition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<LightingCondition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_ground_elevation_deg: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_ground_elevation_deg: Option<[f64; 2]>,
    #[serde(default)]
    pub sun_source: SunSource,
}

impl TrackLighting {
    pub fn active(self) -> bool {
        let active = self.from.is_some() || self.to.is_some() || self.from_ground_elevation_deg.is_some() || self.to_ground_elevation_deg.is_some();
        function_result("scenario::TrackLighting::active", || json!({"input":self,"output":{"active":active}}));
        active
    }
}

// MapAccessDeserializer passes a map to its target. Deserialize the inner
// struct first so the missing-field default is the only inactive form.
fn named_lighting<'de, D: Deserializer<'de>>(d: D) -> Result<Option<TrackLighting>, D::Error> {
    let result = named_fields::<_, TrackLighting>(d).map(Some);
    function_result("scenario::timeline::named_lighting", || json!({"input":{"map":true},"output":result.as_ref().ok(),"error":result.is_err()}));
    result
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TrackFilters {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_azimuth_deg: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_azimuth_deg: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_elevation_deg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range_km: Option<[f64; 2]>,
    /// Inclusive signed lower bound in km/s. Positive is receding.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_range_rate_km_s: Option<f64>,
    /// Inclusive signed upper bound in km/s. Negative is approaching.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_range_rate_km_s: Option<f64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub los: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cone_half_angle_deg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rect_half_angles_deg: Option<[f64; 2]>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tracking: bool,
    #[serde(default, deserialize_with = "named_lighting", skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<TrackLighting>")]
    pub lighting: Option<TrackLighting>,
}

/// Stable JSON for both the ordered timeline filters and the signed
/// access context. Omit the unused bound entirely, preserving zero.
pub fn range_rate_filter(min: Option<f64>, max: Option<f64>) -> Value {
    let mut item = json!({"type":"rangeRate"});
    if let Some(v) = min {
        item["minKmS"] = json!(v);
    }
    if let Some(v) = max {
        item["maxKmS"] = json!(v);
    }
    function_result("scenario::timeline::range_rate_filter", || json!({"input":{"min_km_s":min,"max_km_s":max},"output":item}));
    item
}

impl TrackFilters {
    /// Canonical order after the other filters. Keep both endpoints even
    /// when equal numerical bounds refer to different coordinate systems.
    pub fn angles(self) -> [Option<AngleFilter>; 4] {
        let light = self.lighting.unwrap_or_default();
        let az = |endpoint, [min_deg, max_deg]: [f64; 2]| AngleFilter::Azimuth { endpoint, min_deg, max_deg };
        let sun =
            |endpoint, [min_deg, max_deg]: [f64; 2]| AngleFilter::SunGroundElevation { endpoint, min_deg, max_deg, sun_source: light.sun_source };
        let angles = [
            self.from_azimuth_deg.map(|v| az(AccessEndpoint::From, v)),
            self.to_azimuth_deg.map(|v| az(AccessEndpoint::To, v)),
            light.from_ground_elevation_deg.map(|v| sun(AccessEndpoint::From, v)),
            light.to_ground_elevation_deg.map(|v| sun(AccessEndpoint::To, v)),
        ];
        function_result("scenario::TrackFilters::angles", || json!({"input":self,"output":angles}));
        angles
    }

    /// Match the actual ordered constraint list. Two lanes may have identical
    /// endpoints but different masks. A rectangular sensor also records its axes.
    pub fn matches_access_context(self, context: &Value) -> bool {
        let wanted = self.constraints();
        let actual = context.pointer("/access/constraints").and_then(Value::as_array);
        let matches = self.valid()
            && actual.is_some_and(|items| {
                items.len() == wanted.len()
                    && wanted.into_iter().zip(items).all(|(mut spec, observed)| {
                        if spec.get("type").and_then(Value::as_str) == Some("rect") {
                            let axes = match context.pointer("/access/from/axesModel") {
                                None => stkcraft_frames::SENSOR_AXES_MODEL,
                                Some(Value::String(value))
                                    if matches!(value.as_str(), stkcraft_frames::SENSOR_AXES_MODEL | stkcraft_frames::NADIR_AXES_MODEL) =>
                                {
                                    value.as_str()
                                }
                                _ => return false,
                            };
                            let Some(fields) = spec.as_object_mut() else {
                                return false;
                            };
                            fields.insert("axesModel".to_owned(), json!(axes));
                        }
                        spec == *observed
                    })
            });
        function_result(
            "scenario::timeline::TrackFilters::matches_access_context",
            || json!({"input":{"filters":self,"observed":actual.map(Vec::len)},"output":{"matches":matches},"error":(!matches).then_some("constraint_mismatch")}),
        );
        matches
    }

    pub(super) fn valid(self) -> bool {
        let half = |a: &f64| (0.0..=180.0).contains(a);
        let valid = self.min_elevation_deg.is_none_or(|a| (-90.0..=90.0).contains(&a))
            && self.lighting.is_none_or(TrackLighting::active)
            && self.angles().into_iter().flatten().all(AngleFilter::valid)
            && self.range_km.is_none_or(|[lo, hi]| lo >= 0.0 && lo <= hi && hi.is_finite())
            && self.min_range_rate_km_s.is_none_or(f64::is_finite)
            && self.max_range_rate_km_s.is_none_or(f64::is_finite)
            && self.min_range_rate_km_s.zip(self.max_range_rate_km_s).is_none_or(|(lo, hi)| lo <= hi)
            && self.cone_half_angle_deg.as_ref().is_none_or(half)
            && self.rect_half_angles_deg.is_none_or(|a| a.iter().all(half));
        function_result("scenario::timeline::TrackFilters::valid", || json!({"input":self,"output":{"valid":valid}}));
        valid
    }
    /// Single translation shared by interactive access, replay and reports.
    pub fn constraints(self) -> Vec<Value> {
        let mut items = Vec::new();
        if let Some(deg) = self.min_elevation_deg {
            items.push(json!({"type":"minElevation","minElevationDeg":deg}));
        }
        if let Some([lo, hi]) = self.range_km {
            items.push(json!({"type":"range","minKm":lo,"maxKm":hi}));
        }
        if self.min_range_rate_km_s.is_some() || self.max_range_rate_km_s.is_some() {
            items.push(range_rate_filter(self.min_range_rate_km_s, self.max_range_rate_km_s));
        }
        if self.los {
            items.push(json!("los"));
        }
        if let Some(deg) = self.cone_half_angle_deg {
            items.push(json!({"type":"cone","halfAngleDeg":deg}));
        }
        if let Some([w, h]) = self.rect_half_angles_deg {
            items.push(json!({"type":"rect","halfWidthDeg":w,"halfHeightDeg":h}));
        }
        if self.tracking {
            items.push(json!("tracking"));
        }
        if let Some(light) = self.lighting {
            for (endpoint, value) in [(AccessEndpoint::From, light.from), (AccessEndpoint::To, light.to)] {
                if let Some(condition) = value {
                    items.push(json!(LightingFilter::new(endpoint, condition, light.sun_source)));
                }
            }
        }
        items.extend(self.angles().into_iter().flatten().map(|f| json!(f)));
        function_result("scenario::timeline::TrackFilters::constraints", || json!({"input":self,"output":{"count":items.len()}}));
        items
    }
}

impl TimelineView {
    pub fn validate(&self, scene: &Scenario) -> Result<(), ScenarioError> {
        let result = (|| {
            validate_object_name(&self.name)?;
            if !(1..=MAX_TRACKS).contains(&self.tracks.len())
                || self.selected >= self.tracks.len()
                || self.zoom_power > MAX_ZOOM_POWER
                || !(0.0..=1.0 - 2_f64.powi(-i32::from(self.zoom_power))).contains(&self.left)
            {
                return Err(ScenarioError::InvalidValue("invalid timeline viewport or selection".into()));
            }
            let ids: std::collections::HashSet<_> = scene
                .objects()
                .into_iter()
                .filter(|o| !matches!(o, super::ObjectRef::Constellation(_) | super::ObjectRef::Chain(_)))
                .map(|o| o.id())
                .collect();
            for (i, t) in self.tracks.iter().enumerate() {
                if t.from_id == 0
                    || t.to_id == 0
                    || t.from_id == t.to_id
                    || !ids.contains(&t.from_id)
                    || !ids.contains(&t.to_id)
                    || !t.filters.valid()
                    || t.swatch >= MAX_TRACKS
                    || self
                        .tracks
                        .iter()
                        .take(i)
                        .any(|p| p.swatch == t.swatch || (p.from_id == t.from_id && p.to_id == t.to_id && p.filters == t.filters))
                {
                    return Err(ScenarioError::InvalidValue("invalid or duplicate timeline track".into()));
                }
            }
            Ok(())
        })();
        function_result("scenario::timeline::TimelineView::validate", || {
            json!({"input":{"tracks":self.tracks.len(),"objects":scene.total_objects(),
            "selected":self.selected,"zoom_power":self.zoom_power,"left":self.left},"output":{"valid":result.is_ok()},"error":result.is_err()})
        });
        result
    }
}

impl Scenario {
    pub fn timeline_views(&self) -> &[TimelineView] {
        function_result(
            "scenario::Scenario::timeline_views",
            || json!({"input":{"objects":self.total_objects()},"output":{"views":self.timeline_views.len()}}),
        );
        &self.timeline_views
    }

    /// Validate the entire definition before replacing any previous entry.
    pub fn set_timeline_view(&mut self, view: TimelineView) -> Result<(), ScenarioError> {
        let tracks = view.tracks.len();
        let result = (|| {
            view.validate(self)?;
            if let Some(old) = self.timeline_views.iter_mut().find(|v| v.name == view.name) {
                *old = view;
            } else if self.timeline_views.len() < MAX_VIEWS {
                self.timeline_views.push(view);
            } else {
                return Err(ScenarioError::InvalidValue("timeline view limit reached".into()));
            }
            Ok(())
        })();
        function_result(
            "scenario::Scenario::set_timeline_view",
            || json!({"input":{"tracks":tracks},"output":{"views":self.timeline_views.len()},"error":result.is_err()}),
        );
        result
    }

    pub fn remove_timeline_view(&mut self, name: &str) -> Result<(), ScenarioError> {
        let before = self.timeline_views.len();
        self.timeline_views.retain(|v| v.name != name);
        let removed = before != self.timeline_views.len();
        function_result(
            "scenario::Scenario::remove_timeline_view",
            || json!({"input":{"name_bytes":name.len()},"output":{"removed":removed},"error":!removed}),
        );
        if removed { Ok(()) } else { Err(ScenarioError::InvalidValue("unknown timeline view".into())) }
    }

    pub(super) fn prune_timeline_views(&mut self, removed: &[ObjectInfo]) {
        let before = self.timeline_views.len();
        if before != 0 {
            let gone: std::collections::HashSet<_> = removed.iter().map(|o| o.object_id).collect();
            self.timeline_views.retain_mut(|view| {
                let selected = view.tracks.get(view.selected).map(|t| t.swatch);
                view.tracks.retain(|t| !gone.contains(&t.from_id) && !gone.contains(&t.to_id));
                view.selected = view.tracks.iter().position(|t| Some(t.swatch) == selected).unwrap_or_default();
                !view.tracks.is_empty()
            });
        }
        function_result(
            "scenario::Scenario::prune_timeline_views",
            || json!({"input":{"removed":removed.len(),"views":before},"output":{"views":self.timeline_views.len()}}),
        );
    }
}
