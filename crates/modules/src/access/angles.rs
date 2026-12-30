//! Angular access gates. Boundaries are inclusive, in degrees. Only
//! azimuth may cross north. The solver supplies the actual endpoint axes.
use super::*;
use serde::{Deserialize, Serialize};

pub const ANGLE_ACCESS_LEMMA: &str = "Stkcraft.angle_access";

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum AngleFilter {
    Azimuth {
        endpoint: AccessEndpoint,
        min_deg: f64,
        max_deg: f64,
    },
    SunGroundElevation {
        endpoint: AccessEndpoint,
        min_deg: f64,
        max_deg: f64,
        #[serde(default)]
        sun_source: SunSource,
    },
}

impl AngleFilter {
    /// Plain labels for the two clients. A decreasing azimuth pair spans north.
    pub fn caption(self, [from, to, az, sun]: [&str; 4]) -> String {
        let (end, name, lo, hi) = match self {
            Self::Azimuth { endpoint, min_deg, max_deg } => (endpoint, az, min_deg, max_deg),
            Self::SunGroundElevation { endpoint, min_deg, max_deg, .. } => (endpoint, sun, min_deg, max_deg),
        };
        let endpoint = match end {
            AccessEndpoint::From => from,
            AccessEndpoint::To => to,
        };
        let sep = if lo > hi { " → 0° → " } else { " – " };
        let label = format!("{endpoint} · {name} {lo}°{sep}{hi}°");
        function_result("modules::AngleFilter::caption", || json!({"input":self,"output":{"bytes":label.len()}}));
        label
    }

    pub fn valid(self) -> bool {
        let valid = match self {
            Self::Azimuth { min_deg, max_deg, .. } => (0.0..=360.).contains(&min_deg) && (0.0..=360.).contains(&max_deg),
            Self::SunGroundElevation { min_deg, max_deg, .. } => (-90.0..=90.).contains(&min_deg) && (min_deg..=90.).contains(&max_deg),
        };
        function_result("modules::AngleFilter::valid", || json!({"input":self,"output":{"valid":valid}}));
        valid
    }

    /// Defaults apply only to an omitted side of a nonempty band. Limit
    /// the map and check scalar types before decoding the tagged enum.
    pub fn parse(v: &Value) -> Option<Self> {
        let out = (|| {
            let map = v.as_object()?;
            if map.len() > 5 || (!map.contains_key("minDeg") && !map.contains_key("maxDeg")) {
                return None;
            }
            let endpoint = AccessEndpoint::deserialize(map.get("endpoint")?).ok()?;
            let bound = |key: &str, fallback| map.get(key).map_or(Some(fallback), Value::as_f64);
            let filter = match map.get("type")?.as_str()? {
                "azimuth" if map.keys().all(|k| matches!(k.as_str(), "type" | "endpoint" | "minDeg" | "maxDeg")) => {
                    Self::Azimuth { endpoint, min_deg: bound("minDeg", 0.)?, max_deg: bound("maxDeg", 360.)? }
                }
                "sunGroundElevation" if map.keys().all(|k| matches!(k.as_str(), "type" | "endpoint" | "minDeg" | "maxDeg" | "sunSource")) => {
                    Self::SunGroundElevation {
                        endpoint,
                        min_deg: bound("minDeg", -90.)?,
                        max_deg: bound("maxDeg", 90.)?,
                        sun_source: match map.get("sunSource") {
                            None => SunSource::De440s,
                            Some(v) => SunSource::deserialize(v).ok()?,
                        },
                    }
                }
                _ => return None,
            };
            filter.valid().then_some(filter)
        })();
        function_result(
            "modules::AngleFilter::parse",
            || json!({"input":{"fields":v.as_object().map(|m|m.len())},"output":out,"error":out.is_none()}),
        );
        out
    }

    pub fn accepts(self, angle_deg: Option<f64>) -> bool {
        let accepted = self.valid()
            && angle_deg.is_some_and(|x| match self {
                Self::Azimuth { min_deg: lo, max_deg: hi, .. } => {
                    let within = |v| if lo <= hi { lo <= v && v <= hi } else { lo <= v || v <= hi };
                    (0.0..360.).contains(&x) && (within(x) || (x == 0. && hi == 360.))
                }
                Self::SunGroundElevation { min_deg, max_deg, .. } => (min_deg..=max_deg).contains(&x),
            });
        function_result("modules::AngleFilter::accepts", || json!({"input":{"filter":self,"angle_deg":angle_deg},"output":{"accepted":accepted}}));
        accepted
    }

    /// A band can lie wholly inside one step. Test both edges on the
    /// shorter sampled arc. Large excursions or reversals can still be missed.
    pub fn crosses(self, a: Option<f64>, b: Option<f64>) -> bool {
        let crossed = match (a, b) {
            (Some(x), Some(y)) => {
                let (lo, hi) = (x.min(y), x.max(y));
                match self {
                    Self::SunGroundElevation { min_deg, max_deg, .. } => [min_deg, max_deg].into_iter().any(|edge| lo < edge && edge < hi),
                    Self::Azimuth { min_deg, max_deg, .. } => {
                        let span = hi - lo;
                        span == 180.
                            || [min_deg, max_deg].into_iter().any(|edge| {
                                let e = if edge == 360. { 0. } else { edge };
                                if span < 180. { lo < e && e < hi } else { e < lo || hi < e }
                            })
                    }
                }
            }
            _ => a.is_some() != b.is_some(),
        };
        function_result("modules::AngleFilter::crosses", || json!({"input":{"filter":self,"a_deg":a,"b_deg":b},"output":{"crossed":crossed}}));
        crossed
    }
}

pub fn angle_contract() -> Value {
    let result = json!({"model":"access-angles-v1","unit":"deg","referenceFrame":"ecef","timeScale":"TAI",
        "site":"geodeticNorthTowardEast","spacecraft":"projectedIcrfVelocityAboutGeocentricNadir",
        "sunGroundElevation":"solarCenterAboveGeodeticHorizon","sensor":"mount","bounds":"inclusive",
        "wrappedAzimuth":"acrossNorth","undefinedAzimuth":"reject","discovery":"shorterSampledArc",
        "geometryPackageSha256":crate::releases::GEOMETRY_SHA256,"lightTime":false,"refraction":false,
        "lemma":ANGLE_ACCESS_LEMMA,"proofScope":"real inequalities only","algorithmStatus":"unproved"});
    function_result("modules::access::angle_contract", || json!({"input":{"lemma":ANGLE_ACCESS_LEMMA},"output":{"model":result.get("model")}}));
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angular_limits_are_closed_and_wrap_only_at_north() {
        let az = |min_deg, max_deg| AngleFilter::Azimuth { endpoint: AccessEndpoint::From, min_deg, max_deg };
        let wrapped = az(350., 10.);
        for x in [350., 359., 0., 1., 10.] {
            assert!(wrapped.accepts(Some(x)));
        }
        for x in [None, Some(180.), Some(-1.), Some(360.), Some(f64::NAN)] {
            assert!(!wrapped.accepts(x));
        }
        assert!(az(350., 360.).accepts(Some(0.)));
        assert!(az(360., 360.).accepts(Some(0.)));
        assert!(!az(0., 0.).accepts(Some(1.)));
        assert!(!az(90., 270.).crosses(Some(359.), Some(1.)));
        assert!(wrapped.crosses(Some(349.), Some(11.)));
        assert!(wrapped.crosses(Some(11.), Some(349.)));
        assert!(wrapped.crosses(None, Some(1.)));
        assert!(!wrapped.crosses(None, None));
        assert!(az(28., 29.).crosses(Some(30.), Some(20.)));
        assert!(wrapped.caption(["A", "B", "Az", "Sun"]).contains("→ 0° →"));
    }

    #[test]
    fn bounded_directional_input_and_source_defaults() {
        let parse = AngleFilter::parse;
        let v = json!({"type":"sunGroundElevation","endpoint":"to","maxDeg":-6.});
        let f = parse(&v).unwrap();
        assert!(matches!(f, AngleFilter::SunGroundElevation { sun_source: SunSource::De440s, endpoint: AccessEndpoint::To, .. }));
        assert!(f.accepts(Some(-90.)) && f.accepts(Some(-6.)));
        assert!(!f.accepts(Some(-5.999)) && f.crosses(Some(-7.), Some(-5.)));
        assert!(parse(&json!({"type":"azimuth","endpoint":"from","minDeg":270.})).unwrap().accepts(Some(0.)));
        for (key, val) in [
            ("type", json!("sunElevation")),
            ("minDeg", json!(-5.)),
            ("minDeg", json!(-91.)),
            ("maxDeg", json!(91.)),
            ("maxDeg", Value::Null),
            ("endpoint", json!("both")),
            ("sunSource", json!("auto")),
            ("unknown", json!(false)),
        ] {
            let mut input = v.clone();
            input[key] = val;
            assert!(parse(&input).is_none(), "{input}");
        }
        for v in [
            json!({"type":"azimuth","minDeg":1.}),
            json!({"type":"azimuth","endpoint":"from"}),
            json!({"type":"azimuth","endpoint":"from","minDeg":-1.}),
            json!({"type":"azimuth","endpoint":"from","minDeg":1.,"sunSource":"de440s"}),
        ] {
            assert!(parse(&v).is_none());
        }
    }
}
