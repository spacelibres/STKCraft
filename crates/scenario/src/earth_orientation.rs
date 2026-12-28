//! A project can identify an external daily table but cannot authorize a read.
use super::*;
use stkcraft_frames::{EopSample, Finals2000A};
use stkcraft_trace::json;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DailyEop {
    pub sha256: String,
    pub allow_predicted: bool,
}

/// Bulletin A flags and bracketing knots contributing to a single Earth rotation.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyQuality {
    pub polar_predicted: bool,
    pub ut1_predicted: bool,
    pub lower_mjd_utc: f64,
    pub upper_mjd_utc: f64,
}

/// Instantaneous inputs. These do not certify the support of a velocity or a path.
#[derive(Clone, Debug)]
pub struct OrientationAt {
    pub epoch_tai: EpochParts,
    pub rotation: EarthRotation,
    pub value: Eop,
    pub eop_source: &'static str,
    pub quality: Option<DailyQuality>,
    daily: Option<DailyEop>,
}

impl OrientationAt {
    /// Path-free metadata shared by engine queries, screenshots and PNG text chunks.
    pub fn record(&self) -> serde_json::Value {
        let daily = self.daily.as_ref().map(|d| {
            let mut policy = json!({"product":"finals2000A","bulletin":"A","model":"linear-tai-v1",
            "sha256":d.sha256,"allowPredicted":d.allow_predicted});
            if let EarthRotation::Iers2010(_) = self.rotation {
                policy["rotationModel"] = json!(self.rotation.model());
                policy["series"] = json!(stkcraft_frames::CIO_TABLES);
            }
            policy
        });
        let record = json!({"epochTai":self.epoch_tai,"eopSource":self.eop_source,"dailyEop":daily,
            "quality":self.quality,"ut1MinusUtcS":self.value.ut1_minus_utc_s,
            "xpArcsec":self.value.xp_arcsec,"ypArcsec":self.value.yp_arcsec,"accuracy":"unverified"});
        stkcraft_trace::function_result("scenario::OrientationAt::record", || {
            json!({
                "input":{"epoch_tai":self.epoch_tai,"daily":self.daily.is_some()},"output":record
            })
        });
        record
    }
}

impl Scenario {
    /// Selection traced at orientation_at and each model-dependent transform.
    pub const fn earth_rotation(&self) -> &EarthRotation {
        &self.rotation
    }

    /// Resolve once so values, flags and source identity refer to the same TAI instant.
    pub fn orientation_at(&self, t: Epoch) -> Result<OrientationAt, ScenarioError> {
        let result: Result<OrientationAt, ScenarioError> = (|| {
            let (value, quality) = match self.daily_sample(t)? {
                Some(s) => (
                    s.value,
                    Some(DailyQuality {
                        polar_predicted: s.polar_predicted,
                        ut1_predicted: s.ut1_predicted,
                        lower_mjd_utc: s.lower_mjd,
                        upper_mjd_utc: s.upper_mjd,
                    }),
                ),
                None => (self.eop.clone().unwrap_or_default(), None),
            };
            value.validate()?;
            Ok(OrientationAt {
                epoch_tai: t.parts()?,
                rotation: self.rotation.clone(),
                value,
                eop_source: self.eop_source(),
                quality,
                daily: self.daily.clone(),
            })
        })();
        stkcraft_trace::function_result("scenario::Scenario::orientation_at", || {
            json!({
                "input":{"epoch_tai":t.parts().ok(),"rotation":self.rotation.model(),"sha256":self.daily.as_ref().map(|d|&d.sha256)},
                "output":result.as_ref().ok().map(|o|json!({"source":o.eop_source,"quality":o.quality,"xp_arcsec":o.value.xp_arcsec,
                    "yp_arcsec":o.value.yp_arcsec,"ut1_minus_utc_s":o.value.ut1_minus_utc_s})),"error":result.is_err()
            })
        });
        result
    }

    /// Separate source identity from availability. A project never stores a path or daily records.
    pub fn daily_eop(&self) -> Option<(&DailyEop, Option<&Finals2000A>)> {
        let selection = self.daily.as_ref().map(|d| (d, self.daily_table.as_deref()));
        stkcraft_trace::function_result("scenario::Scenario::daily_eop", || {
            json!({
               "input":{"selected":self.daily.is_some()},"output":{"sha256":self.daily.as_ref().map(|d|&d.sha256),"loaded":self.daily_table.is_some()}
            })
        });
        selection
    }

    /// Explicitly select the original equinox model with daily inputs.
    pub fn set_daily_eop(&mut self, table: Finals2000A, allow_predicted: bool) {
        self.rotation = EarthRotation::Equinox;
        self.daily = Some(DailyEop { sha256: table.sha256().to_owned(), allow_predicted });
        self.daily_table = Some(Arc::new(table));
        self.eop = None;
        stkcraft_trace::function_result("scenario::Scenario::set_daily_eop", || {
            json!({
               "input":{"allow_predicted":allow_predicted},"output":{"sha256":self.daily.as_ref().map(|d|&d.sha256),"rotation":self.rotation.model(),"loaded":true}
            })
        });
    }

    /// Select nominal IERS 2010 pole motion and daily UT1 and polar motion as one binding.
    pub fn set_daily_cio(&mut self, table: Finals2000A, allow_predicted: bool, series: Arc<stkcraft_frames::IersCio>) {
        self.daily = Some(DailyEop { sha256: table.sha256().to_owned(), allow_predicted });
        self.daily_table = Some(Arc::new(table));
        self.rotation = EarthRotation::Iers2010(Some(series));
        self.eop = None;
        stkcraft_trace::function_result("scenario::Scenario::set_daily_cio", || {
            json!({
                "input":{"allow_predicted":allow_predicted,"series":stkcraft_frames::CIO_TABLES},
                "output":{"sha256":self.daily.as_ref().map(|d|&d.sha256),"rotation":self.rotation.model(),"loaded":true}
            })
        });
    }

    pub fn set_constant_eop(&mut self, eop: Eop) -> Result<(), ScenarioError> {
        let result = eop.validate().map_err(ScenarioError::from);
        stkcraft_trace::function_result("scenario::Scenario::set_constant_eop", || {
            json!({
               "input":{"ut1_minus_utc_s":eop.ut1_minus_utc_s,"xp_arcsec":eop.xp_arcsec,"yp_arcsec":eop.yp_arcsec},
               "output":{"accepted":result.is_ok()},"error":result.is_err()
            })
        });
        result?;
        self.daily = None;
        self.daily_table = None;
        self.rotation = EarthRotation::Equinox;
        self.eop = Some(eop);
        Ok(())
    }

    pub fn daily_sample(&self, t: Epoch) -> Result<Option<EopSample>, ScenarioError> {
        let result = (|| {
            let Some(d) = &self.daily else { return Ok(None) };
            if self.eop.is_some() {
                return Err(ScenarioError::InvalidValue("conflicting EOP sources".into()));
            }
            let table = self
                .daily_table
                .as_ref()
                .ok_or_else(|| ScenarioError::InvalidValue("daily EOP unavailable; rebind the pinned file with eop.load".into()))?;
            Ok(Some(table.sample(t, d.allow_predicted)?))
        })();
        stkcraft_trace::function_result("scenario::Scenario::daily_sample", || {
            json!({
                "input":{"epoch_tai":t.parts().ok(),"sha256":self.daily.as_ref().map(|d|&d.sha256)},
                "output":{"daily":result.as_ref().ok().map(Option::is_some)},"error":result.is_err()
            })
        });
        result
    }

    pub fn eop_at(&self, t: Epoch) -> Result<Eop, ScenarioError> {
        let result = self.daily_sample(t).map(|sample| match sample {
            Some(s) => s.value,
            None => self.eop.clone().unwrap_or_default(),
        });
        stkcraft_trace::function_result("scenario::Scenario::eop_at", || {
            json!({
                "input":{"epoch_tai":t.parts().ok(),"sha256":self.daily.as_ref().map(|d|&d.sha256)},
                "output":result.as_ref().ok().map(|v|json!({"ut1_minus_utc_s":v.ut1_minus_utc_s,"xp_arcsec":v.xp_arcsec,"yp_arcsec":v.yp_arcsec})),
                "error":result.is_err()
            })
        });
        result
    }
}
