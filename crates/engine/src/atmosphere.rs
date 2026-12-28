//! Read-only HPOP experiments through a trusted project host. This entry
//! cannot be selected by a file, a command, a user boolean or an MCP caller.
//! Only the authorized permit implementation may invoke the external tool.

pub use crate::environment::SpaceEnvPermit;
use crate::{Engine, SceneRevision, hash_field};
use serde_json::json;
use sha2::{Digest, Sha256};
use stkcraft_astro::{AstroError, LunisolarSource, State, propagate_hpop_from_sources, tle_epoch_tai};
use stkcraft_frames::FrameError;
use stkcraft_math::Vec3;
pub use stkcraft_modules::atmosphere::gfz::{ApMode, GfzArchive, PinnedJson, WeatherError};
pub use stkcraft_modules::atmosphere::{Activity, Ap, DensityRequest, Model, SpaceEnv};
use stkcraft_modules::atmosphere::{Input, VERSION};
use stkcraft_scenario::{BodyId, ObjectRef, OrbitSource, Propagator, StateIdentity};
use stkcraft_time::Epoch;

/// Local review only. Same time does not imply same position at RK stages.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stage {
    pub epoch_tai: Epoch,
    pub latitude_rad: f64,
    pub longitude_rad: f64,
    pub height_m: f64,
}

/// Greenwich hour angle of the apparent Sun, west positive [0, 2π).
/// The approved host supplies this angle at the exact trial epoch and
/// pins the ephemeris and reduction policy. Mean solar time is unsuitable.
#[derive(Clone, Copy, Debug)]
pub struct ApparentSun {
    pub epoch_tai: Epoch,
    pub greenwich_hour_angle_rad: f64,
    pub source_sha256: [u8; 32],
    pub predicted: bool,
}

impl Stage {
    /// USNO, The Equation of Time. Apparent noon has zero local hour
    /// angle. The atmospheric longitude convention is east positive.
    /// This prepares a local input only. Per-stage approval is still required.
    pub fn gfz_forcing(self, archive: &GfzArchive, mode: ApMode, sun: ApparentSun) -> Result<Forcing, WeatherError> {
        use std::f64::consts::{FRAC_PI_2, PI, TAU};
        let result = (|| {
            if sun.epoch_tai != self.epoch_tai
                || !(0.0..TAU).contains(&sun.greenwich_hour_angle_rad)
                || !(-PI..=PI).contains(&self.longitude_rad)
                || !(0.0..FRAC_PI_2).contains(&self.latitude_rad.abs())
            {
                return Err(WeatherError::SolarTime);
            }
            if !(0.0..=stkcraft_modules::atmosphere::NRL_MAX_M).contains(&self.height_m) {
                return Err(WeatherError::Altitude);
            }
            let utc = self.epoch_tai.to_utc().map_err(|_| WeatherError::Time)?;
            let last = (12. + (sun.greenwich_hour_angle_rad + self.longitude_rad) * 24. / TAU).rem_euclid(24.);
            let (activity, source_sha256) = archive.activity(utc, mode, last, sun.source_sha256)?;
            Ok(Forcing { stage: self, drivers: Drivers::Nrlmsise00(activity), source_sha256, predicted: sun.predicted })
        })();
        stkcraft_trace::function_result("engine::Stage::gfz_forcing", || {
            json!({
                "input":{"tai":self.epoch_tai.parts().ok(),"latitude_rad":self.latitude_rad,"east_longitude_rad":self.longitude_rad,"height_m":self.height_m,
                    "sun_tai":sun.epoch_tai.parts().ok(),"greenwich_hour_angle_rad":sun.greenwich_hour_angle_rad,"solar_sha256":sun.source_sha256,
                    "mode":format!("{mode:?}"),"model":stkcraft_modules::atmosphere::gfz::ID},
                "output":result.as_ref().ok().map(|f|json!({"source_sha256":f.source_sha256,"predicted":f.predicted})),
                "error":result.as_ref().err().map(|e|format!("{e:?}"))
            })
        });
        result
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Drivers {
    Nrlmsise00(Activity),
    /// The host supplies geometric height with a documented datum. Do not
    /// silently treat WGS84 ellipsoid height as height above mean sea level.
    Us1976 {
        geometric_altitude_m: f64,
    },
}

pub struct Forcing {
    pub stage: Stage,
    pub drivers: Drivers,
    /// Pin the local driver dataset and policy, including solar time or datum.
    pub source_sha256: [u8; 32],
    pub predicted: bool,
}

pub struct Review<'a> {
    pub service: SpaceEnv,
    pub revision: &'a SceneRevision,
    pub object_id: u32,
    pub forcing: &'a Forcing,
    pub request: &'a DensityRequest,
    pub ordinal: u32,
}

/// Implement locally. Resolve drivers without transmitting the stage, then
/// recheck project access, recipient, input scope and expiry on each call.
/// Integration starts at the actual TLE epoch, possibly before scene start.
/// Consent must cover the actual trial point, including rejected steps.
pub trait SpaceEnvHost {
    type Permit: SpaceEnvPermit;
    fn forcing(&mut self, model: Model, stage: Stage) -> Option<Forcing>;
    fn authorize(&mut self, review: Review<'_>) -> Option<Self::Permit>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AtmosphereError {
    #[error("scene revision or object source changed")]
    Stale,
    #[error("Earth HPOP TLE with drag and a nonzero interval required")]
    Orbit,
    #[error("explicit Earth orientation required")]
    Orientation,
    #[error("invalid model domain, UTC or geodetic coordinates")]
    Domain,
    #[error("missing, mismatched or prohibited drivers")]
    Drivers,
    #[error("atmosphere disclosure denied")]
    Denied,
    #[error("atmospheric service unavailable or reply does not match")]
    Unavailable,
    #[error("atmospheric query budget exhausted")]
    Budget,
    #[error("HPOP integration failed")]
    Integration,
    #[error("atmospheric replay does not match")]
    Replay,
}

#[derive(Clone, Copy)]
pub struct Experiment<'a> {
    pub revision: &'a SceneRevision,
    pub target: &'a StateIdentity,
    pub minutes: f64,
    pub service: SpaceEnv,
    pub max_samples: u32,
    pub allow_predicted_drivers: bool,
    pub replay_sha256: Option<[u8; 32]>,
}

/// TEME, km and km per TAI second. This result never replaces a project
/// orbit. Keep the original source files and host replies for reproduction.
#[derive(Debug, PartialEq)]
pub struct AtmosphereRun {
    pub provider_sha256: [u8; 32],
    pub state: State,
    pub epoch_tai: Epoch,
    pub model: Model,
    pub samples: u32,
    pub predicted_drivers: bool,
    pub predicted_eop: bool,
    pub replay_sha256: [u8; 32],
}

impl Engine {
    pub fn hpop_with_spaceenv(&self, trial: Experiment<'_>, host: &mut impl SpaceEnvHost) -> Result<AtmosphereRun, AtmosphereError> {
        use AtmosphereError as Error;
        use std::cell::Cell;

        let service = trial.service;
        let model = service.model();
        let mut samples = 0_u32;
        let result = (|| {
            let scene = self.scenario.as_ref().ok_or(Error::Stale)?;
            if self.scene_revision().as_ref() != Some(trial.revision) {
                return Err(Error::Stale);
            }
            let object_id = trial.target.object_id;
            let Some(ObjectRef::Satellite(satellite)) = scene.object_by_id(object_id) else { return Err(Error::Orbit) };
            let current = scene.state_identity(&satellite.name, trial.minutes).map_err(|_| Error::Orbit)?;
            current.check(trial.target).map_err(|_| Error::Stale)?;
            let epoch_tai = current.epoch_tai;
            let OrbitSource::Tle { tle, propagator: Propagator::Hpop, hpop: Some(options) } = &satellite.orbit_source else {
                return Err(Error::Orbit);
            };
            if satellite.body != BodyId::Earth || !options.drag || options.validate().is_err() || epoch_tai < scene.start || epoch_tai > scene.stop {
                return Err(Error::Orbit);
            }
            let initial = tle_epoch_tai(tle).map_err(|_| Error::Orbit)?;
            let elapsed = epoch_tai.duration_since(initial).map_err(|_| Error::Orbit)?.seconds_f64();
            if elapsed.abs() <= 1e-9 {
                return Err(Error::Orbit);
            }
            let eop = trial.revision.eop.ok_or(Error::Orientation)?;
            let mut digest = Sha256::new();
            hash_field(&mut digest, b"stkcraft.hpop.spaceenv.v1");
            hash_field(&mut digest, VERSION.as_bytes());
            if stkcraft_astro::HpopConfig::EGM96_DEGREES.contains(&options.gravity_degree) {
                use crate::modules::propagation::egm96;
                hash_field(&mut digest, egm96::MODEL_ID.as_bytes());
                hash_field(&mut digest, egm96::SUBSET_SHA256.as_bytes());
            }
            let source = if options.srp || options.third_body {
                use crate::modules::propagation::lunisolar;
                for pin in lunisolar::PINS {
                    hash_field(&mut digest, pin.as_bytes());
                }
                self.lunisolar_source(options).map_err(|_| Error::Orbit)?
            } else {
                LunisolarSource::AnalyticPreview
            };
            hash_field(&mut digest, model.tool().as_bytes());
            digest.update(service.provider_sha256());
            digest.update(eop);
            hash_field(&mut digest, &serde_json::to_vec(&(&current.inputs, epoch_tai)).map_err(|_| Error::Orbit)?);
            let predicted_eop = Cell::new(false);
            let missing_eop = Cell::new(false);
            let at = |tai| {
                let orientation = scene.orientation_at(tai).map_err(|_| {
                    missing_eop.set(true);
                    FrameError::InvalidEop("atmospheric EOP unavailable")
                })?;
                if orientation.quality.is_some_and(|q| q.ut1_predicted || q.polar_predicted) {
                    predicted_eop.set(true);
                }
                Ok(orientation.value)
            };
            let mut predicted_drivers = false;
            let mut failure = None;
            let mut sample = |tai: Epoch, p: Vec3| {
                let resolved = (|| {
                    if samples >= trial.max_samples {
                        return Err(Error::Budget);
                    }
                    let [latitude_rad, longitude_rad, h] =
                        stkcraft_mathlib::formulas::frames::ecef_to_geodetic(p.x, p.y, p.z).ok_or(Error::Domain)?;
                    if p.x == 0. && p.y == 0. && model == Model::Nrlmsise00 {
                        return Err(Error::Domain);
                    }
                    let height_m = h * 1000.;
                    if !height_m.is_finite() {
                        return Err(Error::Domain);
                    }
                    let stage = Stage { epoch_tai: tai, latitude_rad, longitude_rad, height_m };
                    let forcing = host.forcing(model, stage).ok_or(Error::Drivers)?;
                    if forcing.stage != stage || forcing.source_sha256 == [0; 32] || (forcing.predicted && !trial.allow_predicted_drivers) {
                        return Err(Error::Drivers);
                    }
                    let input = match forcing.drivers {
                        Drivers::Nrlmsise00(activity) => {
                            let utc = tai.model_utc().map_err(|_| Error::Domain)?;
                            Input::Nrlmsise00 {
                                day_of_year: utc.day_of_year,
                                utc_seconds: utc.seconds_of_day,
                                latitude_rad,
                                longitude_rad,
                                altitude_m: height_m,
                                activity,
                            }
                        }
                        Drivers::Us1976 { geometric_altitude_m } => Input::Us1976 { geometric_altitude_m },
                    };
                    let request = service.request(input).ok_or(Error::Domain)?;
                    let permit = host
                        .authorize(Review { service, revision: trial.revision, object_id, forcing: &forcing, request: &request, ordinal: samples })
                        .ok_or(Error::Denied)?;
                    let response = permit.call(&request).ok_or(Error::Unavailable)?;
                    let density = request.density_kg_m3(&response).ok_or(Error::Unavailable)?;
                    predicted_drivers |= forcing.predicted;
                    digest.update(forcing.source_sha256);
                    digest.update([u8::from(forcing.predicted)]);
                    hash_field(&mut digest, &serde_json::to_vec(&(tai, p.x, p.y, p.z, request.arguments())).map_err(|_| Error::Domain)?);
                    digest.update(density.to_bits().to_be_bytes());
                    samples += 1;
                    Ok(density)
                })();
                resolved.map_err(|error| {
                    failure = Some(error);
                    AstroError::Propagation("SpaceEnv stage unavailable")
                })
            };
            let state =
                propagate_hpop_from_sources(tle, &options.into_astro(), elapsed / 60., scene.earth_rotation(), &at, Some(&mut sample), source)
                    .map_err(|_| failure.unwrap_or(if missing_eop.get() { Error::Orientation } else { Error::Integration }))?;
            // A changed final integration formula may keep every trial
            // position and density identical. Bind the returned state too.
            for vector in [state.position_km, state.velocity_km_s] {
                for component in [vector.x, vector.y, vector.z] {
                    digest.update(component.to_bits().to_be_bytes());
                }
            }
            digest.update(samples.to_be_bytes());
            digest.update([u8::from(predicted_eop.get())]);
            let replay_sha256 = digest.finalize().into();
            if trial.replay_sha256.is_some_and(|expected| expected != replay_sha256) {
                return Err(Error::Replay);
            }
            Ok(AtmosphereRun {
                provider_sha256: service.provider_sha256(),
                state,
                epoch_tai,
                model,
                samples,
                predicted_drivers,
                predicted_eop: predicted_eop.get(),
                replay_sha256,
            })
        })();
        stkcraft_trace::function_result("engine::Engine::hpop_with_spaceenv", || {
            json!({
                "input":{"model":model.tool(),"version":VERSION,"provider_sha256":service.provider_sha256(),"minutes_tai":trial.minutes,"sample_limit":trial.max_samples,
                    "replay":trial.replay_sha256.is_some(),"allow_predicted_drivers":trial.allow_predicted_drivers},
                "output":result.as_ref().ok().map(|run|json!({"tai":run.epoch_tai.parts().ok(),"frame":"TEME",
                    "km":[run.state.position_km.x,run.state.position_km.y,run.state.position_km.z],
                    "km_s":[run.state.velocity_km_s.x,run.state.velocity_km_s.y,run.state.velocity_km_s.z],
                    "predicted_eop":run.predicted_eop,"predicted_drivers":run.predicted_drivers})),
                "accepted_samples":samples,"error":result.as_ref().err().map(ToString::to_string)
            })
        });
        result
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "unit_tests/atmosphere.rs"]
mod tests;
