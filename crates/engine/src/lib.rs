//! Command registry. Every user-visible behaviour is a CommandSpec; M1 adds object kinds,
//! display settings, undo/redo and the v2 .stkcraft file while keeping the M0 commands.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::collections::{BTreeSet, HashMap};
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub mod diagnostics;
mod knowledge;
#[cfg(test)]
#[path = "../tests/support/time_fixture.rs"]
mod time_fixture;

pub use knowledge::{KnowledgeCheckReport, KnowledgeWriteReport, check_knowledge_files, write_knowledge_files};
use std::time::Duration;

use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use stkcraft_access::{AccessConstraint, AccessRequest, AccessWindow, compute_access_with_resolver};
use stkcraft_ai_api::{
    AiConfig, AiError, HttpProviderFactory, MockProvider, Provider, RagContext, build_rag_context, prepare_messages, resolve_api_key,
};
use stkcraft_ephem::SpkSet;
use stkcraft_ephem::spice::{BinaryPck, Ck, Fk, Lsk, MetaKernel, SpiceError, Spk, SpkState, TextPck};
use stkcraft_ephem::trajectory::{BodyTrajectories, BodyTrajectory, BodyTrajectorySample, TrajectoryUnavailable};
use stkcraft_formats::stk_sc::{self, ImportReport, ImportedKind, ImportedObject};
use stkcraft_report::{
    MAX_CHART_PIXELS, ReportError, ReportKind, ReportRequest, chart_png, chart_svg, generate_with_resolver as generate_report, to_csv, to_txt,
};
use stkcraft_scenario::{
    AccessSettings, BodyId, Boresight, CentralBody, DynamicalConvention, Eop, Frame, GmBinding, HpopIntegrator, HpopOptions, LengthUnit, ObjectRef,
    ObjectState, OrbitElements, OrbitSource, Origin, Propagator, SCENARIO_SCHEMA_VERSION, Satellite, Scenario, ScenarioError, SensorFov, TimeFormat,
    body_slug,
};
use stkcraft_standards::{Citation, Library, LibraryError};
use stkcraft_time::{Epoch, TaiSeconds, TimeSpan};
use thiserror::Error;

const DEFAULT_TRACK_MINUTES: f64 = 60.0;
const DEFAULT_TRACK_STEP_MINUTES: f64 = 1.0;
const MAX_TRACK_MINUTES: f64 = 10_080.0;
const MAX_TRACK_STEP_MINUTES: f64 = 1_440.0;
const MAX_TRACK_SAMPLES: usize = 100_000;
const MAX_UNDO: usize = 50;

/// Geocentric ICRF kernel body positions for one scene epoch.
#[derive(Clone, Debug, Default)]
pub struct SceneStates {
    pub body_positions: HashMap<String, stkcraft_math::Vec3>,
    pub epoch_et: Option<f64>,
}

/// Identity used to reject results from an obsolete scenario or kernel set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneRevision {
    scenario: stkcraft_scenario::ScenarioIdentity,
    revision: u64,
    kernel_generation: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct KernelConstantSource {
    pub path: PathBuf,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct KernelTimeModel {
    pub model: stkcraft_time::SpiceTimeModel,
    pub sha256: String,
    pub load_origin: &'static str,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SourcedRadii {
    pub radii_km: [f64; 3],
    pub source: KernelConstantSource,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SourcedGm {
    pub gm_km3_s2: f64,
    pub source: KernelConstantSource,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BodyConstants {
    pub radii: Option<SourcedRadii>,
    pub gm: Option<SourcedGm>,
}

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("unknown command {0}")]
    UnknownCommand(String),
    #[error("invalid params: {0}")]
    InvalidParams(String),
    #[error("kernel set changed while the SPK was being prepared; retry the load")]
    StaleKernelLoad,
    #[error("no scenario loaded")]
    NoScenario,
    #[error("nothing to undo")]
    NothingToUndo,
    #[error("nothing to redo")]
    NothingToRedo,
    #[error(transparent)]
    Time(#[from] stkcraft_time::TimeError),
    #[error(transparent)]
    Scenario(#[from] ScenarioError),
    #[error(transparent)]
    Access(#[from] stkcraft_access::AccessError),
    #[error(transparent)]
    Report(#[from] ReportError),
    #[error(transparent)]
    StkSc(#[from] stkcraft_formats::stk_sc::StkScError),
    #[error(transparent)]
    Spice(#[from] SpiceError),
    #[error(transparent)]
    Standards(#[from] LibraryError),
    #[error(transparent)]
    Ai(#[from] AiError),
    #[error(transparent)]
    Knowledge(#[from] stkcraft_knowledge::KnowledgeError),
}

fn error_class(error: &EngineError) -> &'static str {
    match error {
        EngineError::UnknownCommand(_) => "unknown_command",
        EngineError::InvalidParams(_) => "invalid_params",
        EngineError::StaleKernelLoad => "stale_kernel_load",
        EngineError::NoScenario => "no_scenario",
        EngineError::NothingToUndo => "nothing_to_undo",
        EngineError::NothingToRedo => "nothing_to_redo",
        EngineError::Time(_) => "time",
        EngineError::Scenario(_) => "scenario",
        EngineError::Access(_) => "access",
        EngineError::Report(_) => "report",
        EngineError::StkSc(_) => "stk_import",
        EngineError::Spice(SpiceError::Io(_)) => "kernel_io",
        EngineError::Spice(SpiceError::Integrity(_)) => "kernel_integrity",
        EngineError::Spice(SpiceError::Malformed(_)) => "kernel_malformed",
        EngineError::Spice(SpiceError::Unsupported(_)) => "kernel_unsupported",
        EngineError::Spice(SpiceError::OutOfRange) => "kernel_out_of_range",
        EngineError::Spice(SpiceError::NoSegment { .. }) => "kernel_missing_segment",
        EngineError::Standards(_) => "standards",
        EngineError::Ai(_) => "ai",
        EngineError::Knowledge(_) => "knowledge",
    }
}

fn safe_error_details(error: &EngineError) -> Value {
    match error {
        EngineError::Spice(SpiceError::Integrity(reason) | SpiceError::Malformed(reason) | SpiceError::Unsupported(reason)) => {
            json!({"reason":reason})
        }
        EngineError::Spice(SpiceError::NoSegment { target, center }) => json!({"target_naif_id":target,"center_naif_id":center}),
        _ => Value::Null,
    }
}

/// Provider selected for `ai.ask`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AiProvider {
    Mock,
    Http,
}

impl AiProvider {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mock => "mock",
            Self::Http => "http",
        }
    }
}

pub type CommandFn = fn(&mut Engine, &Value) -> Result<Value, EngineError>;

#[derive(Clone)]
pub struct CommandSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub menu: &'static str,
    pub run: CommandFn,
}

pub struct Engine {
    pub scenario: Option<Scenario>,
    pub minutes: f64,
    commands: Vec<CommandSpec>,
    undo_stack: Vec<Scenario>,
    redo_stack: Vec<Scenario>,
    kernels: Vec<LoadedKernel>,
    kernel_load_identity: Arc<()>,
    prepared_manual_spk: Option<PreparedManualSpk>,
    verified_gm: HashMap<i32, (GmBinding, Result<f64, String>)>,
    scenario_revision: u64,
    standards: Option<Library>,
    ai_config: AiConfig,
    ai_provider: AiProvider,
    ai_api_key: Option<String>,
    ai_http_factory: Option<HttpProviderFactory>,
    knowledge: Option<stkcraft_knowledge::KnowledgePack>,
    hidden_objects: BTreeSet<String>,
    diagnostics: Option<diagnostics::Diagnostics>,
}

/// One operation's immutable view of its externally verified GM bindings.
pub struct MissionSnapshot<'a> {
    engine: &'a Engine,
    gm: HashMap<i32, (GmBinding, Result<f64, String>)>,
}

/// Identity of an interactive validation request; includes bindings and scenario instance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GmValidationKey {
    revision: u64,
    kernel_generation: usize,
    scenario_identity: stkcraft_scenario::ScenarioIdentity,
    epoch_nanoseconds: i128,
    bindings: Vec<GmBinding>,
}

pub struct GmValidationTask {
    key: GmValidationKey,
}

/// Immutable content-verified GM values. The timestamp records verification, not file freshness.
pub struct ValidatedGm {
    key: GmValidationKey,
    gm: HashMap<i32, (GmBinding, Result<f64, String>)>,
    checked_utc: String,
}

impl GmValidationTask {
    pub fn key(&self) -> &GmValidationKey {
        &self.key
    }
    pub fn validate(self) -> ValidatedGm {
        let gm = verify_gm_bindings(&self.key.bindings);
        ValidatedGm { key: self.key, gm, checked_utc: Utc::now().to_rfc3339() }
    }
}

impl ValidatedGm {
    pub fn key(&self) -> &GmValidationKey {
        &self.key
    }
    pub fn checked_utc(&self) -> &str {
        &self.checked_utc
    }
}

impl MissionSnapshot<'_> {
    pub fn mission_state(&self, name: &str, frame: Frame, minutes: f64) -> Result<ObjectState, ScenarioError> {
        self.engine.mission_state_with_gm(name, frame, minutes, &self.gm)
    }

    pub fn mission_host_position(&self, body: BodyId, minutes: f64) -> Result<stkcraft_math::Vec3, ScenarioError> {
        self.engine.mission_host_position(body, minutes)
    }

    pub fn orbit_periods(&self) -> HashMap<String, f64> {
        self.engine.orbit_periods_with_gm(&self.gm)
    }

    pub fn orbit_gm_bindings(&self) -> HashMap<String, GmBinding> {
        self.engine.orbit_gm_bindings_with_gm(&self.gm)
    }
}

/// An immutable file-backed SPK snapshot for background trajectory sampling.
#[derive(Clone, Debug)]
pub struct BodyTrajectoryQuery {
    pub host_id: String,
    pub epoch_tai: Epoch,
    pub time_source: KernelTimeModel,
    pub epoch_et: f64,
    /// Monotonic while the engine only supports insertion of loaded kernels.
    pub kernel_generation: usize,
    pub scenario_revision: u64,
    kernels: Vec<(String, Spk)>,
    diagnostics: Option<diagnostics::Diagnostics>,
}

impl BodyTrajectoryQuery {
    pub fn sample(&self) -> Result<BodyTrajectories, EngineError> {
        let result = self.sample_inner();
        if let Some(log) = &self.diagnostics {
            match &result {
                Ok(batch) => {
                    let tracks: Vec<_> = batch
                        .trajectories
                        .iter()
                        .map(|track| {
                            let hashes: Vec<_> = track
                                .sources
                                .iter()
                                .filter_map(|path| self.kernels.iter().find(|(name, _)| name == path))
                                .filter_map(|(_, spk)| spk.verified_sha256())
                                .collect();
                            let indices = [0, track.samples.len() / 2, track.samples.len().saturating_sub(1)];
                            let sample_values: Vec<_> = indices
                                .iter()
                                .filter_map(|index| {
                                    track.samples.get(*index).map(
                                        |sample| json!({"index":index,"et_tdb_s":sample.et,"position_km":sample.position_km.map(|p| [p.x,p.y,p.z])}),
                                    )
                                })
                                .collect();
                            json!({"body":track.body_id,"start_et":track.start_et,"stop_et":track.stop_et,
                            "samples":track.samples.len(),"gaps":track.samples.iter().filter(|sample| sample.position_km.is_none()).count(),
                            "representative_samples":sample_values,"source_sha256":hashes,"source_resolution":"trajectory aggregate; not per sample"})
                        })
                        .collect();
                    let missing: Vec<_> = batch.unavailable.iter().map(|item| json!({"body":item.body_id,"reason":item.reason})).collect();
                    log.record(
                        diagnostics::Level::Debug,
                        "trajectory.sample",
                        json!({"function":"BodyTrajectoryQuery::sample_inner","host":batch.host_id,"epoch_tai":self.epoch_tai.parts().ok(),"epoch_et_tdb":batch.epoch_et,
                        "time_kernel":{"sha256":self.time_source.sha256,"load_origin":self.time_source.load_origin},
                        "kernel_generation":self.kernel_generation,"scenario_revision":self.scenario_revision,"frame":"ICRF","origin":"host","units":"km",
                        "tracks":tracks,"unavailable":missing}),
                    );
                    if !batch.unavailable.is_empty()
                        || batch.trajectories.iter().any(|track| track.samples.iter().any(|sample| sample.position_km.is_none()))
                    {
                        log.record(diagnostics::Level::Warn, "trajectory.incomplete", json!({"function":"BodyTrajectoryQuery::sample_inner", "host":batch.host_id,
                            "epoch_et_tdb":batch.epoch_et, "unavailable":missing, "gap_count":batch.trajectories.iter().map(|track| track.samples.iter().filter(|sample| sample.position_km.is_none()).count()).sum::<usize>()}));
                    }
                }
                Err(error) => log.record(
                    diagnostics::Level::Error,
                    "trajectory.error",
                    json!({"host":self.host_id,"epoch_tai":self.epoch_tai.parts().ok(),"epoch_et_tdb":self.epoch_et,
                    "kernel_generation":self.kernel_generation,"error_class":error_class(error),"details":safe_error_details(error)}),
                ),
            }
        }
        result
    }

    fn sample_inner(&self) -> Result<BodyTrajectories, EngineError> {
        const SAMPLES: usize = 129;
        const MAX_CHILDREN: usize = 256;
        const MAX_BOUNDARIES: usize = 200_000;
        const MAX_WINDOW_SECONDS: f64 = 250.0 * 365.25 * 86_400.0;
        let host = stkcraft_ephem::BodyCatalog::get(&self.host_id).ok_or_else(|| invalid_params("unknown trajectory host"))?;
        let epoch_et = self.epoch_et;
        let children: Vec<_> = stkcraft_ephem::BodyCatalog::children(host.id).take(MAX_CHILDREN + 1).collect();
        if children.len() > MAX_CHILDREN {
            return Err(invalid_params("natural-body trajectory count exceeds limit"));
        }
        let loaded = &self.kernels;
        let mut boundaries = Vec::new();
        for (_, kernel) in loaded {
            for segment in kernel.segments() {
                // Unknown coverage changes must never be bridged by a line; bound this index.
                if boundaries.len() > MAX_BOUNDARIES - 2 {
                    return Err(invalid_params("SPK coverage boundary limit exceeded"));
                }
                boundaries.push(segment.start_et);
                boundaries.push(segment.stop_et);
            }
        }
        boundaries.sort_unstable_by(f64::total_cmp);
        boundaries.dedup_by(|a, b| *a == *b);
        let spks: Vec<&Spk> = loaded.iter().map(|(_, spk)| spk).collect();
        let set = SpkSet::new(&spks);
        let mut batch = BodyTrajectories { host_id: host.id.into(), epoch_et, trajectories: Vec::new(), unavailable: Vec::new() };
        for body in children {
            let current = match set.state_between(body.naif_id, host.naif_id, epoch_et) {
                Ok(value) => value,
                Err(SpiceError::NoSegment { .. } | SpiceError::OutOfRange) => {
                    batch.unavailable.push(TrajectoryUnavailable { body_id: body.id.into(), reason: "kernel state unavailable at epoch".into() });
                    continue;
                }
                Err(error) => return Err(error.into()),
            };
            let r = current.position_km.norm();
            let momentum = current.position_km.cross(current.velocity_km_s).norm();
            // JPL MPG ch. 7, equations 7-1 and 7-3: |r×v|/r² is the instantaneous
            // angular speed. Its reciprocal chooses a display window, not an orbit model.
            // https://spsweb.fltops.jpl.nasa.gov/portaldataops/mpg/MPG_Docs/MPG%20Book/Release/Chapter7-OrbitalMechanics.pdf
            let window = std::f64::consts::TAU * r * r / momentum;
            if !r.is_finite() || r <= 0.0 || !momentum.is_finite() || momentum <= 0.0 || !window.is_finite() || window <= 0.0 {
                batch
                    .unavailable
                    .push(TrajectoryUnavailable { body_id: body.id.into(), reason: "sampling window cannot be estimated from state".into() });
                continue;
            }
            let window = window.clamp(60.0, MAX_WINDOW_SECONDS);
            let start_et = epoch_et - window * 0.5;
            let stop_et = epoch_et + window * 0.5;
            if !start_et.is_finite() || !stop_et.is_finite() || start_et >= epoch_et || stop_et <= epoch_et {
                batch.unavailable.push(TrajectoryUnavailable { body_id: body.id.into(), reason: "sampling window is outside time precision".into() });
                continue;
            }
            let mut samples: Vec<BodyTrajectorySample> = Vec::with_capacity(SAMPLES * 2 - 1);
            let mut sources = BTreeSet::new();
            for index in 0..SAMPLES {
                let et = if index == SAMPLES / 2 { epoch_et } else { epoch_et + (index as f64 - 64.0) * (window / 128.0) };
                let position_km = match set.state_between_with_sources(body.naif_id, host.naif_id, et) {
                    Ok((state, indexes)) => {
                        for source in indexes {
                            if let Some((kernel, _)) = loaded.get(source) {
                                sources.insert(kernel.clone());
                            }
                        }
                        let p = state.position_km;
                        if !p.x.is_finite() || !p.y.is_finite() || !p.z.is_finite() {
                            return Err(invalid_params("non-finite natural-body trajectory state"));
                        }
                        Some(p)
                    }
                    Err(SpiceError::NoSegment { .. } | SpiceError::OutOfRange) => None,
                    Err(error) => return Err(error.into()),
                };
                if let Some(previous) = samples.last() {
                    if et <= previous.et {
                        return Err(invalid_params("trajectory sample times lose precision"));
                    }
                    if previous.position_km.is_some() && position_km.is_some() {
                        let first = boundaries.partition_point(|boundary| *boundary < previous.et);
                        if boundaries.get(first).is_some_and(|boundary| *boundary <= et) {
                            let gap_et = previous.et + (et - previous.et) * 0.5;
                            if gap_et <= previous.et || gap_et >= et {
                                return Err(invalid_params("coverage boundary cannot be represented between samples"));
                            }
                            samples.push(BodyTrajectorySample { et: gap_et, position_km: None });
                        }
                    }
                }
                samples.push(BodyTrajectorySample { et, position_km });
            }
            batch.trajectories.push(BodyTrajectory {
                body_id: body.id.into(),
                host_id: host.id.into(),
                epoch_et,
                start_et,
                stop_et,
                window_method: "instantaneous-angular-rate estimate",
                samples,
                sources: sources.into_iter().collect(),
            });
        }
        Ok(batch)
    }
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    /// Revision of the currently loaded kernel set; used to invalidate scene caches.
    pub fn kernel_generation(&self) -> usize {
        self.kernels.len()
    }

    pub fn current_epoch(&self) -> Result<Epoch, EngineError> {
        let scenario = self.require_scenario()?;
        Ok(scenario.epoch.checked_add(TimeSpan::from_seconds_f64(self.minutes * 60.0)?)?)
    }

    pub fn scene_revision(&self) -> Option<SceneRevision> {
        self.scenario.as_ref().map(|scenario| SceneRevision {
            scenario: scenario.identity(),
            revision: self.scenario_revision,
            kernel_generation: self.kernel_generation(),
        })
    }

    /// Select the highest-priority loaded LSK only when its leap table agrees with
    /// the application's UTC policy. A hash identifies bytes, not their publisher.
    pub fn kernel_time_model(&self) -> Result<KernelTimeModel, EngineError> {
        for kernel in self.kernels.iter().rev() {
            if let KernelData::Lsk(lsk) = &kernel.data {
                if !lsk.matches_utc_policy() {
                    return Err(invalid_params("LSK leap table differs from the active UTC policy"));
                }
                return Ok(KernelTimeModel {
                    model: lsk.time_model()?,
                    sha256: kernel.text_sha256.clone().ok_or_else(|| invalid_params("LSK identity unavailable"))?,
                    load_origin: match kernel.origin {
                        KernelLoadOrigin::Manual => "user-supplied",
                        KernelLoadOrigin::Managed => "managed-catalog",
                    },
                });
            }
        }
        Err(invalid_params("LSK time model is unavailable"))
    }

    /// ET is derived from the selected external LSK, never an implicit built-in approximation.
    pub fn spice_et(&self, epoch: Epoch) -> Result<f64, EngineError> {
        let (result, sha256) = match self.kernel_time_model() {
            Ok(source) => (source.model.et_from_epoch(epoch).map_err(EngineError::from), Some(source.sha256)),
            Err(error) => (Err(error), None),
        };
        if let Some(log) = &self.diagnostics {
            log.record(
                diagnostics::Level::Debug,
                "function.spice_et",
                json!({
                    "function":"Engine::spice_et",
                    "input":{"epoch_tai":epoch.parts().ok(), "lsk_sha256":sha256},
                    "output":{"et_tdb_s":result.as_ref().ok(), "error_class":result.as_ref().err().map(error_class)}
                }),
            );
        }
        result
    }

    /// Whether the same external file is already loaded, including a manually loaded kernel.
    pub fn has_kernel_path(&self, path: &Path) -> bool {
        let Ok(path) = path.canonicalize() else { return false };
        self.kernels.iter().any(|kernel| kernel.path == path)
    }

    /// Snapshot file-backed kernels and the exact scenario epoch for sampling without holding the engine lock.
    pub fn prepare_body_trajectories(&self, host_id: &str) -> Result<BodyTrajectoryQuery, EngineError> {
        let epoch_tai = self.current_epoch()?;
        let time_source = self.kernel_time_model()?;
        let epoch_et = time_source.model.et_from_epoch(epoch_tai)?;
        let host = stkcraft_ephem::BodyCatalog::get(host_id).ok_or_else(|| invalid_params("unknown trajectory host"))?;
        let mut kernels = Vec::new();
        for kernel in &self.kernels {
            if let KernelData::Spk(spk) = &kernel.data {
                // Reject owned blobs: cloning them could duplicate a multi-gigabyte kernel.
                if !spk.is_file_backed() {
                    return Err(invalid_params("trajectory snapshot requires file-backed SPK"));
                }
                kernels.push((kernel.path.display().to_string(), spk.clone()));
            }
        }
        Ok(BodyTrajectoryQuery {
            host_id: host.id.to_string(),
            epoch_tai,
            time_source,
            epoch_et,
            kernel_generation: self.kernels.len(),
            scenario_revision: self.scenario_revision,
            kernels,
            diagnostics: self.diagnostics.clone(),
        })
    }

    pub fn scene_body_trajectories(&self, host_id: &str) -> Result<BodyTrajectories, EngineError> {
        self.prepare_body_trajectories(host_id)?.sample()
    }

    pub fn new() -> Self {
        Self {
            scenario: None,
            minutes: 0.0,
            commands: vec![
                CommandSpec { id: "scenario.new", label: "New Scenario", menu: "Scenario", run: cmd_scenario_new },
                CommandSpec { id: "scenario.sample", label: "Load Sample", menu: "Scenario", run: cmd_scenario_sample },
                CommandSpec { id: "scenario.demo", label: "Load Demo Scenario", menu: "Scenario", run: cmd_scenario_demo },
                CommandSpec { id: "scenario.set", label: "Set Scenario", menu: "Scenario", run: cmd_scenario_set },
                CommandSpec { id: "scenario.info", label: "Scenario Info", menu: "Scenario", run: cmd_scenario_info },
                CommandSpec { id: "scenario.save", label: "Save Scenario", menu: "Scenario", run: cmd_scenario_save },
                CommandSpec { id: "scenario.load", label: "Open Scenario", menu: "Scenario", run: cmd_scenario_load },
                CommandSpec { id: "scenario.import.sc", label: "Import STK Scenario", menu: "Scenario", run: cmd_scenario_import_sc },
                CommandSpec { id: "object.list", label: "List Objects", menu: "Scenario", run: cmd_object_list },
                CommandSpec { id: "object.create.satellite", label: "Create Satellite", menu: "Object", run: cmd_object_create_satellite },
                CommandSpec { id: "object.create.facility", label: "Create Facility", menu: "Object", run: cmd_object_create_facility },
                CommandSpec { id: "object.create.target", label: "Create Target", menu: "Object", run: cmd_object_create_target },
                CommandSpec { id: "object.create.sensor", label: "Create Sensor", menu: "Object", run: cmd_object_create_sensor },
                CommandSpec { id: "object.rename", label: "Rename Object", menu: "Object", run: cmd_object_rename },
                CommandSpec { id: "object.remove", label: "Remove Object", menu: "Object", run: cmd_object_remove },
                CommandSpec { id: "object.delete", label: "Delete Object", menu: "Object", run: cmd_object_delete },
                CommandSpec { id: "propagate.track", label: "Propagate Track", menu: "Satellite", run: cmd_propagate_track },
                CommandSpec { id: "satellite.set", label: "Set Satellite", menu: "Satellite", run: cmd_satellite_set },
                CommandSpec { id: "satellite.state", label: "Satellite State", menu: "Satellite", run: cmd_satellite_state },
                CommandSpec { id: "body.set", label: "Set Central Body", menu: "Tools", run: cmd_body_set },
                CommandSpec { id: "frame.set", label: "Set Display Frame", menu: "Tools", run: cmd_frame_set },
                CommandSpec { id: "eop.set", label: "Set Earth Orientation", menu: "Tools", run: cmd_eop_set },
                CommandSpec { id: "object.state", label: "Object State", menu: "Object", run: cmd_object_state },
                CommandSpec { id: "object.info", label: "Object Info", menu: "Object", run: cmd_object_info },
                CommandSpec { id: "object.visible", label: "Set Object Visibility", menu: "Object", run: cmd_object_visible },
                CommandSpec { id: "sensor.set", label: "Set Sensor FOV", menu: "Object", run: cmd_sensor_set },
                CommandSpec { id: "facility.set", label: "Set Facility", menu: "Object", run: cmd_facility_set },
                CommandSpec { id: "target.set", label: "Set Target", menu: "Object", run: cmd_target_set },
                CommandSpec { id: "object.subpoint", label: "Object Subpoint", menu: "Object", run: cmd_object_subpoint },
                CommandSpec { id: "propagator.set", label: "Set Propagator", menu: "Satellite", run: cmd_propagator_set },
                CommandSpec { id: "access.settings", label: "Access Settings", menu: "Access", run: cmd_access_settings },
                CommandSpec { id: "access.compute", label: "Compute Access", menu: "Access", run: cmd_access_compute },
                CommandSpec { id: "report.generate", label: "Generate Report", menu: "Report", run: cmd_report_generate },
                CommandSpec { id: "report.chart", label: "Export Chart", menu: "Report", run: cmd_report_chart },
                CommandSpec { id: "kernel.load", label: "Load SPICE Kernel", menu: "Kernel", run: cmd_kernel_load },
                CommandSpec { id: "kernel.list", label: "List SPICE Kernels", menu: "Kernel", run: cmd_kernel_list },
                CommandSpec { id: "kernel.constants", label: "Body Kernel Constants", menu: "Kernel", run: cmd_kernel_constants },
                CommandSpec { id: "kernel.bind_gm", label: "Bind Host GM", menu: "Kernel", run: cmd_kernel_bind_gm },
                CommandSpec { id: "kernel.state", label: "SPK State", menu: "Kernel", run: cmd_kernel_state },
                CommandSpec { id: "kernel.bodies", label: "SPK Bodies", menu: "Kernel", run: cmd_kernel_bodies },
                CommandSpec { id: "kernel.trajectory", label: "SPK Trajectory", menu: "Kernel", run: cmd_kernel_trajectory },
                CommandSpec { id: "kernel.orientation", label: "Kernel Orientation", menu: "Kernel", run: cmd_kernel_orientation },
                CommandSpec { id: "standards.mount", label: "Mount Standards Library", menu: "Standards", run: cmd_standards_mount },
                CommandSpec { id: "standards.status", label: "Standards Status", menu: "Standards", run: cmd_standards_status },
                CommandSpec { id: "standards.search", label: "Search Standards", menu: "Standards", run: cmd_standards_search },
                CommandSpec { id: "standards.get", label: "Standards Document", menu: "Standards", run: cmd_standards_get },
                CommandSpec { id: "ai.status", label: "AI Status", menu: "AI", run: cmd_ai_status },
                CommandSpec { id: "ai.ask", label: "Ask AI", menu: "AI", run: cmd_ai_ask },
                CommandSpec { id: "knowledge.status", label: "Knowledge Status", menu: "Knowledge", run: knowledge::cmd_knowledge_status },
                CommandSpec { id: "knowledge.list", label: "Knowledge List", menu: "Knowledge", run: knowledge::cmd_knowledge_list },
                CommandSpec { id: "knowledge.search", label: "Search Knowledge", menu: "Knowledge", run: knowledge::cmd_knowledge_search },
                CommandSpec { id: "knowledge.skill", label: "Knowledge Skill", menu: "Knowledge", run: knowledge::cmd_knowledge_skill },
                CommandSpec { id: "knowledge.system", label: "Knowledge System Page", menu: "Knowledge", run: knowledge::cmd_knowledge_system },
                CommandSpec { id: "units.set", label: "Set Length Unit", menu: "Tools", run: cmd_units_set },
                CommandSpec { id: "time.format", label: "Set Time Format", menu: "Tools", run: cmd_time_format },
                CommandSpec { id: "time.set", label: "Set Time", menu: "Tools", run: cmd_time_set },
                CommandSpec { id: "edit.undo", label: "Undo", menu: "Edit", run: cmd_edit_undo },
                CommandSpec { id: "edit.redo", label: "Redo", menu: "Edit", run: cmd_edit_redo },
            ],
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            kernels: Vec::new(),
            kernel_load_identity: Arc::new(()),
            prepared_manual_spk: None,
            verified_gm: HashMap::new(),
            scenario_revision: 0,
            standards: None,
            ai_config: AiConfig::default(),
            ai_provider: AiProvider::Mock,
            ai_api_key: None,
            ai_http_factory: None,
            knowledge: None,
            hidden_objects: BTreeSet::new(),
            diagnostics: None,
        }
    }

    pub fn set_diagnostics(&mut self, diagnostics: diagnostics::Diagnostics) {
        self.diagnostics = Some(diagnostics);
    }

    /// Read UI state without treating a per-frame refresh as a user command.
    pub fn scenario_display_snapshot(&mut self) -> Result<Value, EngineError> {
        cmd_scenario_info(self, &Value::Null)
    }

    /// Record catalog identifiers and a controlled reason, never the user's kernel directory.
    pub fn record_managed_kernel_failure(&self, kernel: &str, sha256: &str, reason: &'static str) {
        if let Some(log) = &self.diagnostics {
            let fields = json!({
            "function":"ManagedKernels::update", "kernel": kernel, "expected_sha256": sha256, "reason": reason,
                "kernel_generation": self.kernel_generation(), "scenario_revision": self.scenario_revision,
            });
            log.record(diagnostics::Level::Debug, "kernel.managed_failure", fields.clone());
            log.record(diagnostics::Level::Error, "kernel.managed_failure", fields);
        }
    }

    /// Record a verified catalog load without exposing its local directory.
    pub fn record_managed_kernel_loaded(&self, kernel: &str, sha256: &str) {
        if let Some(log) = &self.diagnostics {
            let fields = json!({
            "function":"ManagedKernels::update", "kernel": kernel, "sha256": sha256, "kernel_generation": self.kernel_generation(),
                "scenario_revision": self.scenario_revision,
            });
            log.record(diagnostics::Level::Debug, "kernel.managed_loaded", fields.clone());
            log.record(diagnostics::Level::Info, "kernel.managed_loaded", fields);
        }
    }

    /// Catalog identities only: project names and screenshot paths are not logged.
    pub fn record_screenshot_refusal(&self, body: &'static str, kernel_parent: &'static str) {
        if let Some(log) = &self.diagnostics {
            log.record(
                diagnostics::Level::Warn,
                "screenshot.refused",
                json!({"reason":"incompatible_analytic_body", "body":body, "kernel_parent":kernel_parent,
                "scenario_revision":self.scenario_revision, "kernel_generation":self.kernel_generation(),
                "epoch_tai":self.current_epoch().ok().and_then(|epoch| epoch.parts().ok())}),
            );
        }
    }

    /// Record only catalog identities and aggregate counts; never log project object names.
    pub fn record_visualization(
        &self,
        view: &'static str,
        focus: &'static str,
        counts: [usize; 3],
        notices: &[(&'static str, &'static str)],
        note_count: usize,
    ) {
        if let Some(log) = &self.diagnostics {
            let [bodies, objects, paths] = counts;
            let signature =
                format!("{view}:{focus}:{bodies}:{objects}:{paths}:{notices:?}:{note_count}:{}:{}", self.scenario_revision, self.kernel_generation());
            let warnings: Vec<_> =
                notices.iter().map(|(body, parent)| json!({"reason":"incompatible_analytic_body", "body":body, "kernel_parent":parent})).collect();
            log.visualization(
                signature,
                json!({"view":view,"focus":focus,"epoch_tai":self.current_epoch().ok().and_then(|epoch| epoch.parts().ok()),
                "scenario_revision":self.scenario_revision,"kernel_generation":self.kernel_generation(),
                "bodies":bodies,"objects":objects,"paths":paths,"notices":warnings,"unstructured_note_count":note_count}),
            );
        }
    }

    pub fn commands(&self) -> &[CommandSpec] {
        &self.commands
    }

    /// Resolve the same kernel graph and epoch for UI, CLI and control-channel
    /// scenes. Spacecraft states are resolved through `mission_state` directly.
    pub fn scene_states(&self) -> Result<SceneStates, EngineError> {
        let result = self.scene_states_inner();
        if let Err(error) = &result {
            if let Some(log) = &self.diagnostics {
                log.record(
                    diagnostics::Level::Error,
                    "scene.error",
                    json!({"error_class":error_class(error), "details":safe_error_details(error), "kernel_generation":self.kernel_generation()}),
                );
            }
        }
        result
    }

    fn scene_states_inner(&self) -> Result<SceneStates, EngineError> {
        let epoch_tai = self.current_epoch()?;
        let mut states = SceneStates::default();
        {
            let spks: Vec<&Spk> = self
                .kernels
                .iter()
                .filter_map(|kernel| match &kernel.data {
                    KernelData::Spk(spk) => Some(spk),
                    _ => None,
                })
                .collect();
            let et = match self.spice_et(epoch_tai) {
                Ok(value) => Some(value),
                Err(error) if !spks.is_empty() => return Err(error),
                Err(_) => None,
            };
            states.epoch_et = et;
            let set = SpkSet::new(&spks);
            for body in stkcraft_ephem::BodyCatalog::all().iter().filter(|_| !spks.is_empty()) {
                let et = et.ok_or_else(|| invalid_params("LSK time model unavailable"))?;
                match set.state_between(body.naif_id, 399, et) {
                    Ok(state) => {
                        if [state.position_km, state.velocity_km_s].into_iter().any(|v| !v.x.is_finite() || !v.y.is_finite() || !v.z.is_finite()) {
                            return Err(invalid_params(format!("{}: non-finite kernel body state", body.id)));
                        }
                        states.body_positions.insert(body.id.to_string(), state.position_km);
                    }
                    Err(SpiceError::NoSegment { .. }) => {}
                    Err(error) => return Err(error.into()),
                }
            }
        }
        if let Some(log) = &self.diagnostics {
            let mut available: Vec<_> = states.body_positions.keys().cloned().collect();
            available.sort();
            let missing: Vec<_> =
                stkcraft_ephem::BodyCatalog::all().iter().filter(|body| !states.body_positions.contains_key(body.id)).map(|body| body.id).collect();
            let kernels: Vec<_> = self
                .kernels
                .iter()
                .map(|kernel| {
                    json!({"kind":kernel.kind(),"sha256":kernel.text_sha256,
                "origin": match kernel.origin { KernelLoadOrigin::Manual => "user-supplied", KernelLoadOrigin::Managed => "managed-catalog" }})
                })
                .collect();
            // Refresh numeric evidence when simulation time crosses a minute boundary,
            // while avoiding a duplicate snapshot on every rendered frame.
            let minute = epoch_tai.parts().ok().map(|parts| parts.seconds.div_euclid(60));
            let signature = format!("{}:{}:{minute:?}:{available:?}", self.scenario_revision, self.kernel_generation());
            let positions: Vec<_> = available
                .iter()
                .filter_map(|body| states.body_positions.get(body).map(|p| json!({"body":body,"position_km":[p.x,p.y,p.z]})))
                .collect();
            log.scene(
                signature,
                json!({"function":"Engine::scene_states_inner", "time_function":"Engine::spice_et", "epoch_tai":epoch_tai.parts().ok(),"epoch_et_tdb":states.epoch_et,"frame":"ICRF","origin":"earth", "body_positions":positions,
                "units":"km","time_model":self.kernel_time_model().ok().map(|source| json!({"model":"NAIF LSK ET/TDB", "sha256":source.sha256,"origin":source.load_origin,"physical_accuracy":"unverified"})),"scenario_revision":self.scenario_revision,"kernel_generation":self.kernel_generation(),
                "kernels":kernels,"available_bodies":available,"no_kernel_state":missing}),
            );
        }
        Ok(states)
    }

    pub fn execute(&mut self, id: &str, params: &Value) -> Result<Value, EngineError> {
        let Some(spec) = self.commands.iter().find(|command| command.id == id).cloned() else {
            if let Some(log) = &self.diagnostics {
                log.record(
                    diagnostics::Level::Error,
                    "command.finish",
                    json!({"command":"unknown","result":"error","error_class":"unknown_command"}),
                );
            }
            return Err(EngineError::UnknownCommand(id.to_string()));
        };
        #[cfg(not(target_arch = "wasm32"))]
        #[allow(clippy::disallowed_methods)]
        let started = std::time::Instant::now();
        let resets_history = matches!(id, "scenario.new" | "scenario.sample" | "scenario.demo" | "scenario.load");
        let snapshot = if is_history_mutation(id) { self.scenario.clone() } else { None };
        // Lower-layer function traces reach this session log only while the command runs on this thread.
        let trace_scope = self.diagnostics.clone().map(|log| stkcraft_trace::install(std::sync::Arc::new(log)));
        let result = (spec.run)(self, params);
        drop(trace_scope);
        if result.is_ok() {
            if resets_history || is_history_mutation(id) || matches!(id, "edit.undo" | "edit.redo" | "kernel.load") {
                self.scenario_revision = self.scenario_revision.saturating_add(1);
            }
            if resets_history {
                self.reset_history();
                self.hidden_objects.clear();
            } else if let Some(previous) = snapshot {
                push_limited(&mut self.undo_stack, previous);
                self.redo_stack.clear();
            }
        } else if let Some(previous) = snapshot {
            self.scenario = Some(previous);
        }
        if result.is_ok() {
            let names: BTreeSet<String> = self.scenario.as_ref().map(|scenario| scenario.object_names().into_iter().collect()).unwrap_or_default();
            self.hidden_objects.retain(|name| names.contains(name));
        }
        if let Some(log) = &self.diagnostics {
            if id == "kernel.state" {
                let output = result.as_ref().ok();
                log.record(
                    diagnostics::Level::Debug,
                    "function.result",
                    json!({
                        "function":"cmd_kernel_state", "input":{"target":params.get("target").and_then(Value::as_i64),
                            "center":params.get("center").and_then(Value::as_i64), "et_tdb_s":params.get("et").and_then(Value::as_f64)},
                        "result":if result.is_ok() {"ok"} else {"error"}, "error_class":result.as_ref().err().map(error_class),
                        "output":output.map(|value| json!({"position_km":[value["x"],value["y"],value["z"]],
                            "velocity_km_s":[value["vx"],value["vy"],value["vz"]], "velocity_scale":"TDB", "frame":value["frame"]}))
                    }),
                );
            }
            #[cfg(not(target_arch = "wasm32"))]
            let elapsed_ms = Some(started.elapsed().as_millis());
            #[cfg(target_arch = "wasm32")]
            let elapsed_ms: Option<u128> = None;
            log.record(
                if result.is_err() { diagnostics::Level::Error } else if resets_history || is_history_mutation(id) || id == "kernel.load" { diagnostics::Level::Info } else { diagnostics::Level::Debug },
                "command.finish",
                json!({"command":spec.id,"result":if result.is_ok() { "ok" } else { "error" },
                "error_class":result.as_ref().err().map(error_class),"details":result.as_ref().err().map(safe_error_details),"elapsed_ms":elapsed_ms,
                "epoch_tai":self.current_epoch().ok().and_then(|epoch| epoch.parts().ok()),"scenario_revision":self.scenario_revision,"kernel_generation":self.kernel_generation()}),
            );
        }
        result
    }

    pub fn require_scenario(&self) -> Result<&Scenario, EngineError> {
        self.scenario.as_ref().ok_or(EngineError::NoScenario)
    }

    pub fn require_scenario_mut(&mut self) -> Result<&mut Scenario, EngineError> {
        self.scenario.as_mut().ok_or(EngineError::NoScenario)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo_len(&self) -> usize {
        self.undo_stack.len()
    }

    pub fn redo_len(&self) -> usize {
        self.redo_stack.len()
    }

    fn reset_history(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }
}

fn is_history_mutation(id: &str) -> bool {
    matches!(
        id,
        "satellite.set"
            | "scenario.set"
            | "object.create.satellite"
            | "object.create.facility"
            | "object.create.target"
            | "object.create.sensor"
            | "object.rename"
            | "object.remove"
            | "object.delete"
            | "units.set"
            | "time.format"
            | "body.set"
            | "frame.set"
            | "eop.set"
            | "propagator.set"
            | "sensor.set"
            | "facility.set"
            | "target.set"
            | "access.settings"
            | "kernel.bind_gm"
    )
}

fn push_limited(stack: &mut Vec<Scenario>, scenario: Scenario) {
    if stack.len() >= MAX_UNDO {
        stack.remove(0);
    }
    stack.push(scenario);
}

fn invalid_params(message: impl Into<String>) -> EngineError {
    EngineError::InvalidParams(message.into())
}

fn string_param<'a>(params: &'a Value, key: &str) -> Result<&'a str, EngineError> {
    params
        .get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| invalid_params(format!("{key}: expected a non-empty string")))
}

fn f64_param(params: &Value, key: &str, default: f64) -> Result<f64, EngineError> {
    match params.get(key) {
        Some(value) => value.as_f64().ok_or_else(|| invalid_params(format!("{key}: expected a number"))),
        None => Ok(default),
    }
}

fn required_number(params: &Value, keys: &[&str]) -> Result<f64, EngineError> {
    for key in keys {
        if let Some(value) = params.get(*key) {
            return value.as_f64().ok_or_else(|| invalid_params(format!("{key}: expected a number")));
        }
    }
    Err(invalid_params(format!("{}: expected a number", keys.join(" or "))))
}

fn length_unit_param(params: &Value) -> Result<LengthUnit, EngineError> {
    let value = params.get("lengthUnit").ok_or_else(|| invalid_params("lengthUnit: expected km, mi or nmi"))?;
    parse_length_unit(value)
}

fn time_format_param(params: &Value) -> Result<TimeFormat, EngineError> {
    let value = string_param(params, "format")?;
    match value.to_ascii_lowercase().as_str() {
        "iso" => Ok(TimeFormat::Iso),
        "utcg" => Ok(TimeFormat::UtcG),
        "jd" => Ok(TimeFormat::Jd),
        "mjd" => Ok(TimeFormat::Mjd),
        _ => Err(invalid_params("format: expected iso, utcg, jd or mjd")),
    }
}

fn propagator_param(params: &Value) -> Result<Propagator, EngineError> {
    let value = string_param(params, "propagator")?;
    Propagator::parse(value).ok_or_else(|| invalid_params("propagator: expected sgp4, twobody, j2, j4 or hpop"))
}

fn optional_bool(params: &Value, key: &str, default: bool) -> Result<bool, EngineError> {
    match params.get(key) {
        Some(value) => value.as_bool().ok_or_else(|| invalid_params(format!("{key}: expected a boolean"))),
        None => Ok(default),
    }
}

fn optional_u8(params: &Value, key: &str, default: u8) -> Result<u8, EngineError> {
    match params.get(key) {
        Some(value) => {
            let number = value.as_u64().ok_or_else(|| invalid_params(format!("{key}: expected an integer")))?;
            u8::try_from(number).map_err(|_| invalid_params(format!("{key}: out of range")))
        }
        None => Ok(default),
    }
}

fn optional_integrator(params: &Value, default: HpopIntegrator) -> Result<HpopIntegrator, EngineError> {
    match params.get("integrator") {
        Some(value) => {
            let text = value.as_str().ok_or_else(|| invalid_params("integrator: expected rk4 or rkf45"))?;
            HpopIntegrator::parse(text).ok_or_else(|| invalid_params("integrator: expected rk4 or rkf45"))
        }
        None => Ok(default),
    }
}

fn hpop_options(params: &Value) -> Result<HpopOptions, EngineError> {
    let defaults = HpopOptions::default();
    let options = HpopOptions {
        gravity_degree: optional_u8(params, "gravityDegree", defaults.gravity_degree)?,
        drag: optional_bool(params, "drag", false)?,
        srp: optional_bool(params, "srp", false)?,
        third_body: optional_bool(params, "thirdBody", false)?,
        step_seconds: optional_number(params, &["stepSeconds"], defaults.step_seconds)?,
        drag_cd: optional_number(params, &["dragCd", "cd"], defaults.drag_cd)?,
        srp_cr: optional_number(params, &["srpCr", "cr"], defaults.srp_cr)?,
        area_m2: optional_number(params, &["areaM2", "area"], defaults.area_m2)?,
        mass_kg: optional_number(params, &["massKg", "mass"], defaults.mass_kg)?,
        integrator: optional_integrator(params, defaults.integrator)?,
        rel_tol: optional_number(params, &["relTol", "rel_tol"], defaults.rel_tol)?,
    };
    options.validate().map_err(|err| invalid_params(format!("hpop: {err}")))?;
    Ok(options)
}

fn hpop_json(options: HpopOptions) -> Value {
    json!({
        "gravityDegree": options.gravity_degree,
        "drag": options.drag,
        "srp": options.srp,
        "thirdBody": options.third_body,
        "stepSeconds": options.step_seconds,
        "dragCd": options.drag_cd,
        "srpCr": options.srp_cr,
        "areaM2": options.area_m2,
        "massKg": options.mass_kg,
        "integrator": options.integrator.as_str(),
        "relTol": options.rel_tol,
    })
}

fn body_param(params: &Value) -> Result<CentralBody, EngineError> {
    let value = params
        .get("body")
        .or_else(|| params.get("centralBody"))
        .and_then(Value::as_str)
        .ok_or_else(|| invalid_params("body: expected earth, sun or moon"))?;
    match value.to_ascii_lowercase().as_str() {
        "earth" => Ok(CentralBody::Earth),
        "sun" => Ok(CentralBody::Sun),
        "moon" => Ok(CentralBody::Moon),
        _ => Err(invalid_params("body: expected earth, sun or moon")),
    }
}

fn frame_param(params: &Value) -> Result<Frame, EngineError> {
    let value = params
        .get("frame")
        .or_else(|| params.get("displayFrame"))
        .and_then(Value::as_str)
        .ok_or_else(|| invalid_params("frame: expected a frame name"))?;
    Frame::parse(value).map_err(|err| invalid_params(format!("frame: {err}")))
}

fn optional_number(params: &Value, keys: &[&str], default: f64) -> Result<f64, EngineError> {
    for key in keys {
        if let Some(value) = params.get(*key) {
            return value.as_f64().ok_or_else(|| invalid_params(format!("{key}: expected a number")));
        }
    }
    Ok(default)
}

fn frame_name(frame: Frame) -> &'static str {
    frame.as_str()
}

fn eop_json(eop: Option<Eop>) -> Value {
    match eop {
        Some(eop) => json!({"ut1MinusUtcS": eop.ut1_minus_utc_s, "xpArcsec": eop.xp_arcsec, "ypArcsec": eop.yp_arcsec}),
        None => Value::Null,
    }
}

fn fov_json(fov: &SensorFov) -> Value {
    match fov {
        SensorFov::Cone { half_angle_deg } => json!({"type": "cone", "halfAngleDeg": half_angle_deg}),
        SensorFov::Rectangular { half_width_deg, half_height_deg } => {
            json!({"type": "rect", "halfWidthDeg": half_width_deg, "halfHeightDeg": half_height_deg})
        }
    }
}

fn boresight_json(boresight: &Boresight) -> Value {
    match boresight {
        Boresight::Fixed { az_deg, el_deg } => json!({"mode": "fixed", "azDeg": az_deg, "elDeg": el_deg}),
        Boresight::Tracking { target } => json!({"mode": "tracking", "target": target}),
    }
}

fn fov_param(params: &Value) -> Result<SensorFov, EngineError> {
    let kind = string_param(params, "fovType")?;
    match kind.to_ascii_lowercase().as_str() {
        "cone" => Ok(SensorFov::Cone { half_angle_deg: required_number(params, &["halfAngleDeg", "halfAngle"])? }),
        "rect" | "rectangular" => Ok(SensorFov::Rectangular {
            half_width_deg: required_number(params, &["halfWidthDeg", "halfWidth"])?,
            half_height_deg: required_number(params, &["halfHeightDeg", "halfHeight"])?,
        }),
        _ => Err(invalid_params("fovType: expected cone or rect")),
    }
}

fn boresight_param(params: &Value) -> Result<Boresight, EngineError> {
    let mode = string_param(params, "boresight")?;
    match mode.to_ascii_lowercase().as_str() {
        "fixed" => Ok(Boresight::Fixed { az_deg: required_number(params, &["azDeg", "az"])?, el_deg: required_number(params, &["elDeg", "el"])? }),
        "tracking" => Ok(Boresight::Tracking { target: string_param(params, "target")?.to_string() }),
        _ => Err(invalid_params("boresight: expected fixed or tracking")),
    }
}

fn color_param(params: &Value) -> Result<Option<[u8; 3]>, EngineError> {
    let Some(value) = params.get("color") else {
        return Ok(None);
    };
    let values = value.as_array().ok_or_else(|| invalid_params("color: expected three integers in [0, 255]"))?;
    if values.len() != 3 {
        return Err(invalid_params("color: expected three integers in [0, 255]"));
    }
    let mut color = [0_u8; 3];
    for (index, value) in values.iter().enumerate() {
        let number = value.as_u64().filter(|number| *number <= 255).ok_or_else(|| invalid_params("color: expected three integers in [0, 255]"))?;
        color[index] = u8::try_from(number).map_err(|_| invalid_params("color: expected three integers in [0, 255]"))?;
    }
    Ok(Some(color))
}

fn tle_lines(params: &Value) -> Result<(&str, &str), EngineError> {
    if let Some(value) = params.get("tle") {
        let lines = value.as_array().ok_or_else(|| invalid_params("tle: expected an array of two strings"))?;
        if lines.len() != 2 {
            return Err(invalid_params("tle: expected exactly two lines"));
        }
        let line1 = lines.first().and_then(Value::as_str).ok_or_else(|| invalid_params("tle[0]: expected a string"))?;
        let line2 = lines.get(1).and_then(Value::as_str).ok_or_else(|| invalid_params("tle[1]: expected a string"))?;
        Ok((line1, line2))
    } else {
        Ok((string_param(params, "line1")?, string_param(params, "line2")?))
    }
}

fn origin_param(params: &Value) -> Result<Origin, EngineError> {
    let text = params.get("origin").and_then(Value::as_str).unwrap_or("geocentric").trim().to_ascii_lowercase();
    match text.as_str() {
        "geocentric" | "geo" => Ok(Origin::Geocentric),
        "heliocentric" | "helio" => Ok(Origin::Heliocentric),
        "ssb" => Ok(Origin::Ssb),
        _ => Err(invalid_params("origin: expected geocentric, heliocentric or ssb")),
    }
}

fn object_body_param(params: &Value) -> Result<BodyId, EngineError> {
    let parse = |key: &str| -> Result<Option<BodyId>, EngineError> {
        params
            .get(key)
            .map(|value| {
                let text = value.as_str().ok_or_else(|| invalid_params(format!("{key}: expected a body name")))?;
                BodyId::parse(text).ok_or_else(|| invalid_params(format!("{key}: unknown solar-system body")))
            })
            .transpose()
    };
    let body = parse("body")?;
    let parent = parse("parentBody")?;
    if body.is_some() && parent.is_some() && body != parent {
        return Err(invalid_params("body and parentBody specify different hosts"));
    }
    Ok(body.or(parent).unwrap_or(BodyId::Earth))
}

fn optional_orbit_elements(params: &Value) -> Result<Option<OrbitElements>, EngineError> {
    if let Some(value) = params.get("orbit") {
        let object = value.as_object().ok_or_else(|| invalid_params("orbit: expected an object with orbital elements"))?;
        const FIELDS: &[&str] = &[
            "epochTai",
            "frame",
            "dynamicalConvention",
            "semiMajorAxisKm",
            "eccentricity",
            "inclinationDeg",
            "raanDeg",
            "argPerigeeDeg",
            "trueAnomalyDeg",
        ];
        if let Some(key) = object.keys().find(|key| !FIELDS.contains(&key.as_str())) {
            return Err(invalid_params(format!("orbit.{key}: unrecognized field")));
        }
        let number = |key: &str| -> Result<f64, EngineError> {
            object.get(key).and_then(Value::as_f64).ok_or_else(|| invalid_params(format!("orbit.{key}: expected a number")))
        };
        let frame = match object.get("frame").and_then(Value::as_str) {
            Some("icrf") => stkcraft_scenario::ElementFrame::Icrf,
            _ => return Err(invalid_params("orbit.frame: expected icrf")),
        };
        let elements = OrbitElements {
            epoch_tai: parse_scenario_epoch(object.get("epochTai").ok_or_else(|| invalid_params("epochTai: required"))?)?,
            frame,
            dynamical_convention: dynamical_convention(value, "orbit.dynamicalConvention")?,
            semi_major_axis_km: number("semiMajorAxisKm")?,
            eccentricity: number("eccentricity")?,
            inclination_deg: number("inclinationDeg")?,
            raan_deg: number("raanDeg")?,
            arg_perigee_deg: number("argPerigeeDeg")?,
            true_anomaly_deg: number("trueAnomalyDeg")?,
        };
        elements.validate()?;
        return Ok(Some(elements));
    }
    Ok(None)
}

fn dynamical_convention(params: &Value, label: &str) -> Result<DynamicalConvention, EngineError> {
    let value = params.get("dynamicalConvention").cloned().ok_or_else(|| invalid_params(format!("{label}: required")))?;
    serde_json::from_value(value).map_err(|_| invalid_params(format!("{label}: expected geocentricTtScaled or barycentricTdbScaled")))
}

fn optional_spk_target(params: &Value) -> Result<Option<i32>, EngineError> {
    match params.get("spkTarget") {
        Some(value) => {
            let number = value.as_i64().ok_or_else(|| invalid_params("spkTarget: expected an integer"))?;
            i32::try_from(number).map(Some).map_err(|_| invalid_params("spkTarget: expected an i32"))
        }
        None => Ok(None),
    }
}
fn object_json(object: ObjectRef<'_>, unit: LengthUnit) -> Value {
    let color = object.color();
    let mut value = json!({
        "name": object.name(),
        "kind": object.kind().as_str(),
        "type": object.kind().as_str(),
        "parent": object.parent(),
        "color": color,
        "colorHex": format!("#{:02X}{:02X}{:02X}", color[0], color[1], color[2]),
    });
    match object {
        ObjectRef::Satellite(satellite) => {
            if let Some(orbit) = satellite.orbit_summary() {
                value["orbit"] = json!({"inclinationDeg":orbit.inclination_deg,"raanDeg":orbit.raan_deg,"eccentricity":orbit.eccentricity,"argPerigeeDeg":orbit.arg_perigee_deg,"meanAnomalyDeg":orbit.mean_anomaly_deg,"meanMotionRevPerDay":orbit.mean_motion_rev_per_day,"semiMajorAxisKm":orbit.semi_major_axis_km,"semiMajorAxis":unit.from_km(orbit.semi_major_axis_km),"periodMinutes":orbit.period_minutes,"unit":unit.symbol()});
            }
            value["body"] = json!(body_slug(satellite.body));
            value["orbitType"] = json!(match &satellite.orbit_source {
                OrbitSource::Tle { .. } => "tle",
                OrbitSource::Elements(_) => "elements",
                OrbitSource::Spk(_) => "spk",
            });
            value["elements"] = serde_json::to_value(satellite.orbit_source.elements()).unwrap_or(Value::Null);
            value["spkTarget"] = json!(satellite.orbit_source.spk_target());
            if let Some((propagator, hpop)) = satellite.orbit_source.tle_model() {
                value["propagator"] = json!(propagator.as_str());
                value["hpop"] = match hpop {
                    Some(options) => hpop_json(options),
                    None => Value::Null,
                };
            }
        }
        ObjectRef::Facility(facility) => {
            value["body"] = json!(body_slug(facility.body));
            value["latDeg"] = json!(facility.lat_deg);
            value["lonDeg"] = json!(facility.lon_deg);
            value["heightKm"] = json!(facility.height_km);
            value["height"] = json!(unit.from_km(facility.height_km));
            value["elevationMaskDeg"] = json!(facility.elevation_mask_deg);
            value["unit"] = json!(unit.symbol());
        }
        ObjectRef::Target(target) => {
            value["body"] = json!(body_slug(target.body));
            value["latDeg"] = json!(target.lat_deg);
            value["lonDeg"] = json!(target.lon_deg);
            value["heightKm"] = json!(target.height_km);
            value["height"] = json!(unit.from_km(target.height_km));
            value["elevationMaskDeg"] = json!(target.elevation_mask_deg);
            value["unit"] = json!(unit.symbol());
        }
        ObjectRef::Sensor(sensor) => {
            value["parent"] = json!(sensor.parent);
            value["fov"] = fov_json(&sensor.fov);
            value["boresight"] = boresight_json(&sensor.boresight);
            value["halfAngleDeg"] = json!(sensor.half_angle_deg);
            value["azDeg"] = json!(sensor.az_deg);
            value["elDeg"] = json!(sensor.el_deg);
        }
    }
    value
}

fn format_time(scenario: &Scenario, epoch: Epoch) -> Result<String, EngineError> {
    let format = match scenario.display.time_format {
        TimeFormat::Iso => stkcraft_time::TimeFormat::Iso8601,
        TimeFormat::UtcG => stkcraft_time::TimeFormat::UtcG,
        TimeFormat::Jd => stkcraft_time::TimeFormat::JulianDate,
        TimeFormat::Mjd => stkcraft_time::TimeFormat::Mjd,
    };
    Ok(stkcraft_time::format_epoch(epoch, format)?)
}

fn cmd_scenario_new(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = params.get("name").and_then(Value::as_str).unwrap_or("Scenario");
    stkcraft_scenario::validate_object_name(name)?;
    let scenario = Scenario::empty(name);
    engine.scenario = Some(scenario);
    engine.minutes = 0.0;
    cmd_scenario_info(engine, &Value::Null)
}

fn cmd_scenario_demo(engine: &mut Engine, _params: &Value) -> Result<Value, EngineError> {
    let mut scenario = Scenario::sample();
    scenario.name = "Demo Scenario (historical TLE: 2026-11-08)".to_string();
    let satellite = scenario
        .satellites
        .first()
        .map(|satellite| satellite.name.clone())
        .ok_or_else(|| invalid_params("scenario.demo: sample scenario has no satellite"))?;
    scenario.add_facility("Goldstone", 35.426, -116.890, 1.0, None)?;
    scenario.add_facility("Madrid", 40.537, -4.249, 0.85, None)?;
    scenario.add_target("Target-A", 35.0, -117.0, 0.0, None)?;
    scenario.add_sensor_with_fov(
        "Goldstone Sensor",
        "Goldstone",
        SensorFov::Cone { half_angle_deg: 45.0 },
        Boresight::Tracking { target: satellite },
        None,
    )?;
    scenario.set_access_settings(AccessSettings { step_seconds: 30.0, tolerance_seconds: 0.5 })?;
    engine.scenario = Some(scenario);
    engine.minutes = 0.0;
    cmd_scenario_info(engine, &Value::Null)
}
fn cmd_scenario_sample(engine: &mut Engine, _params: &Value) -> Result<Value, EngineError> {
    engine.scenario = Some(Scenario::sample());
    engine.minutes = 0.0;
    cmd_scenario_info(engine, &Value::Null)
}

fn parse_scenario_epoch(value: &Value) -> Result<Epoch, EngineError> {
    match value {
        Value::Object(_) => serde_json::from_value(value.clone()).map_err(|_| invalid_params("epoch: invalid TAI seconds and nanoseconds")),
        Value::String(text) => {
            if let Ok(epoch) = Epoch::from_tai_seconds_decimal(text) {
                return Ok(epoch);
            }
            if let Ok(parsed) = DateTime::parse_from_rfc3339(text) {
                return Ok(Epoch::from_utc(parsed.with_timezone(&Utc))?);
            }
            for format in ["%Y-%m-%dT%H:%M:%S", "%Y-%m-%d %H:%M:%S"] {
                if let Ok(naive) = NaiveDateTime::parse_from_str(text, format) {
                    return Ok(Epoch::from_utc(DateTime::<Utc>::from_naive_utc_and_offset(naive, Utc))?);
                }
            }
            for format in ["%Y-%m-%dT%H:%M:%SZ", "%Y-%m-%dT%H:%M:%S%.fZ", "%Y-%m-%d"] {
                if let Ok(naive) = NaiveDateTime::parse_from_str(text, format) {
                    return Ok(Epoch::from_utc(DateTime::<Utc>::from_naive_utc_and_offset(naive, Utc))?);
                }
            }
            if let Ok(date) = NaiveDate::parse_from_str(text, "%Y-%m-%d") {
                if let Some(naive) = date.and_hms_opt(0, 0, 0) {
                    return Ok(Epoch::from_utc(DateTime::<Utc>::from_naive_utc_and_offset(naive, Utc))?);
                }
            }
            Err(invalid_params("epoch: expected ISO 8601 UTC, decimal TAI seconds, or seconds/nanoseconds object"))
        }
        _ => Err(invalid_params("epoch: expected ISO 8601 UTC, decimal TAI seconds, or seconds/nanoseconds object")),
    }
}

fn scenario_display_value<'a>(params: &'a Value, key: &str) -> Option<&'a Value> {
    params.get("display").and_then(|display| display.get(key)).or_else(|| params.get(key))
}

fn parse_length_unit(value: &Value) -> Result<LengthUnit, EngineError> {
    let text = value.as_str().ok_or_else(|| invalid_params("lengthUnit: expected km, mi or nmi"))?;
    match text.to_ascii_lowercase().as_str() {
        "km" => Ok(LengthUnit::Km),
        "mi" => Ok(LengthUnit::Mi),
        "nmi" => Ok(LengthUnit::Nmi),
        _ => Err(invalid_params("lengthUnit: expected km, mi or nmi")),
    }
}

fn parse_time_format(value: &Value) -> Result<TimeFormat, EngineError> {
    let text = value.as_str().ok_or_else(|| invalid_params("timeFormat: expected iso, utcg, jd or mjd"))?;
    match text.to_ascii_lowercase().as_str() {
        "iso" => Ok(TimeFormat::Iso),
        "utcg" => Ok(TimeFormat::UtcG),
        "jd" => Ok(TimeFormat::Jd),
        "mjd" => Ok(TimeFormat::Mjd),
        _ => Err(invalid_params("timeFormat: expected iso, utcg, jd or mjd")),
    }
}

fn cmd_scenario_set(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = params.get("name").and_then(Value::as_str).map(str::to_string);
    if let Some(name) = name.as_deref() {
        stkcraft_scenario::validate_object_name(name)?;
    }
    let epoch = match params.get("epoch").or_else(|| params.get("epochTai")) {
        Some(value) => Some(parse_scenario_epoch(value)?),
        None => None,
    };
    let duration = match params.get("duration").or_else(|| params.get("durationMinutes")) {
        Some(value) => {
            let minutes = value.as_f64().ok_or_else(|| invalid_params("duration: expected a non-negative number of minutes"))?;
            if !minutes.is_finite() || minutes < 0.0 {
                return Err(invalid_params("duration: expected a non-negative number of minutes"));
            }
            Some(minutes)
        }
        None => None,
    };
    let central_body = match params.get("centralBody").or_else(|| params.get("body")) {
        Some(_) => Some(body_param(params)?),
        None => None,
    };
    let length_unit = match scenario_display_value(params, "lengthUnit") {
        Some(value) => Some(parse_length_unit(value)?),
        None => None,
    };
    let time_format = match scenario_display_value(params, "timeFormat").or_else(|| scenario_display_value(params, "format")) {
        Some(value) => Some(parse_time_format(value)?),
        None => None,
    };
    if name.is_none() && epoch.is_none() && duration.is_none() && central_body.is_none() && length_unit.is_none() && time_format.is_none() {
        return Err(invalid_params("scenario.set: expected name, epoch, duration, centralBody, lengthUnit or timeFormat"));
    }
    let epoch_changed = epoch.is_some();
    let scenario = engine.require_scenario_mut()?;
    if let Some(name) = name {
        scenario.name = name;
    }
    if let Some(epoch) = epoch {
        scenario.epoch = epoch;
    }
    if let Some(minutes) = duration {
        scenario.stop = scenario.start.checked_add(TimeSpan::from_seconds_f64(minutes * 60.0)?)?;
    }
    if let Some(body) = central_body {
        scenario.central_body = body;
    }
    if let Some(unit) = length_unit {
        scenario.display.length_unit = unit;
    }
    if let Some(format) = time_format {
        scenario.display.time_format = format;
    }
    if scenario.start > scenario.stop {
        return Err(EngineError::Scenario(stkcraft_scenario::ScenarioError::Corrupt("scenario time range is invalid".to_string())));
    }
    if epoch_changed {
        engine.minutes = 0.0;
    }
    cmd_scenario_info(engine, &Value::Null)
}

fn cmd_object_visible(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?.to_string();
    if engine.require_scenario()?.object(&name).is_none() {
        return Err(EngineError::Scenario(stkcraft_scenario::ScenarioError::UnknownObject(name)));
    }
    if let Some(value) = params.get("visible") {
        let visible = value.as_bool().ok_or_else(|| invalid_params("visible: expected a boolean"))?;
        if visible {
            engine.hidden_objects.remove(&name);
        } else {
            engine.hidden_objects.insert(name.clone());
        }
    }
    Ok(json!({"name": name, "visible": !engine.hidden_objects.contains(&name)}))
}
fn cmd_scenario_info(engine: &mut Engine, _params: &Value) -> Result<Value, EngineError> {
    let scenario = engine.require_scenario()?;
    let epoch = format_time(scenario, scenario.epoch)?;
    Ok(json!({
        "name": scenario.name,
        "epoch": epoch,
        "epochTai": scenario.epoch.parts()?,
        "startTai": scenario.start.parts()?,
        "stopTai": scenario.stop.parts()?,
        "durationMinutes": scenario.stop.duration_since(scenario.start)?.seconds_f64() / 60.0,
        "objects": scenario.object_names(),
        "objectCount": scenario.total_objects(),
        "minutes": engine.minutes,
        "propagators": scenario.satellites.iter().filter_map(|satellite| satellite.orbit_source.tle_model().map(|(propagator, hpop)| json!({
            "name": satellite.name,
            "propagator": propagator.as_str(),
            "hpop": match hpop { Some(options) => hpop_json(options), None => Value::Null },
        }))).collect::<Vec<_>>(),
        "centralBody": scenario.central_body.as_str(),
        "displayFrame": frame_name(scenario.display_frame),
        "eop": eop_json(scenario.eop.clone()),
        "policyId": scenario.policy_id.clone(),
        "policyVersion": scenario.policy_version,
        "lengthUnit": scenario.display.length_unit.symbol(),
        "timeFormat": scenario.display.time_format.as_str(),
        "gmBindings": scenario.gm_bindings.iter().map(|binding| {
            let status = engine.verified_gm.get(&binding.naif_id)
                .filter(|(verified, _)| verified == binding)
                .map(|(_, result)| match result { Ok(_) => "last check: content matched; user-supplied source; revalidated before use".to_string(), Err(error) => format!("last check: {error}") })
                .unwrap_or_else(|| "unverified".to_string());
            json!({"body":binding.naif_id,"path":binding.path,"sha256":binding.sha256,"variable":binding.variable,"gmBits":binding.gm_bits,"sourceKind":"user-supplied","dynamicalConvention":binding.dynamical_convention,"status":status})
        }).collect::<Vec<_>>(),
        "canUndo": engine.can_undo(),
        "canRedo": engine.can_redo(),
    }))
}

fn cmd_object_list(engine: &mut Engine, _params: &Value) -> Result<Value, EngineError> {
    let scenario = engine.require_scenario()?;
    let unit = scenario.display.length_unit;
    let mut objects = scenario.objects().iter().map(|object| object_json(*object, unit)).collect::<Vec<_>>();
    for object in &mut objects {
        if let Some(name) = object.get("name").and_then(Value::as_str) {
            object["visible"] = json!(!engine.hidden_objects.contains(name));
        }
    }
    Ok(json!({
        "objects": objects,
        "count": objects.len(),
        "centralBody": scenario.central_body.as_str(),
        "displayFrame": frame_name(scenario.display_frame),
        "eop": eop_json(scenario.eop.clone()),
        "policyId": scenario.policy_id.clone(),
        "policyVersion": scenario.policy_version,
        "lengthUnit": unit.symbol(),
        "timeFormat": scenario.display.time_format.as_str(),
    }))
}

fn cmd_object_create_satellite(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    let body = object_body_param(params)?;
    let elements = optional_orbit_elements(params)?;
    let spk_target = optional_spk_target(params)?;
    let tle_supplied = params.get("tle").is_some()
        || params.get("line1").is_some()
        || params.get("line2").is_some()
        || params.get("tle1").is_some()
        || params.get("tle2").is_some();
    if tle_supplied && (elements.is_some() || spk_target.is_some()) {
        return Err(invalid_params("orbit sources are mutually exclusive"));
    }
    if elements.is_some() || spk_target.is_some() {
        if params.get("body").is_none() && params.get("parentBody").is_none() {
            return Err(invalid_params("body: explicit host required for elements or SPK"));
        }
        if params.get("propagator").is_some() {
            return Err(invalid_params("propagator is unavailable for this orbit source"));
        }
        engine.require_scenario_mut()?.add_satellite_orbit(name, body, elements, spk_target, None)?;
    } else {
        if body != BodyId::Earth {
            return Err(invalid_params("TLE requires Earth host"));
        }
        let (line1, line2) = tle_lines(params)?;
        let propagator = if params.get("propagator").is_some() { propagator_param(params)? } else { Propagator::Sgp4 };
        let hpop = if propagator == Propagator::Hpop { Some(hpop_options(params)?) } else { None };
        let scenario = engine.require_scenario_mut()?;
        scenario.add_satellite(name, line1, line2, None)?;
        let satellite = scenario.satellites.last_mut().ok_or_else(|| ScenarioError::Corrupt("satellite disappeared".into()))?;
        if let OrbitSource::Tle { propagator: model, hpop: options, .. } = &mut satellite.orbit_source {
            *model = propagator;
            *options = hpop;
        }
    }
    let scenario = engine.require_scenario()?;
    let object = scenario.object(name).ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.to_string())))?;
    Ok(object_json(object, scenario.display.length_unit))
}

fn cmd_object_create_facility(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    let lat = required_number(params, &["lat", "latDeg"])?;
    let lon = required_number(params, &["lon", "lonDeg"])?;
    let height = required_number(params, &["height", "heightKm"])?;
    let body = object_body_param(params)?;
    engine.require_scenario_mut()?.add_facility_on_body(name, body, lat, lon, height, None)?;
    let scenario = engine.require_scenario()?;
    let object = scenario.object(name).ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.to_string())))?;
    Ok(object_json(object, scenario.display.length_unit))
}

fn cmd_object_create_target(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    let lat = required_number(params, &["lat", "latDeg"])?;
    let lon = required_number(params, &["lon", "lonDeg"])?;
    let height = required_number(params, &["height", "heightKm"])?;
    let body = object_body_param(params)?;
    engine.require_scenario_mut()?.add_target_on_body(name, body, lat, lon, height, None)?;
    let scenario = engine.require_scenario()?;
    let object = scenario.object(name).ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.to_string())))?;
    Ok(object_json(object, scenario.display.length_unit))
}

fn cmd_object_create_sensor(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    let parent = string_param(params, "parent")?;
    if params.get("fovType").is_some() || params.get("boresight").is_some() {
        let fov = fov_param(params)?;
        let boresight = boresight_param(params)?;
        engine.require_scenario_mut()?.add_sensor_with_fov(name, parent, fov, boresight, None)?;
    } else {
        // M0-M3 compatibility: cone half-angle and fixed az/el.
        let half = required_number(params, &["halfAngleDeg", "halfAngle"])?;
        let az = required_number(params, &["azDeg", "az"])?;
        let el = required_number(params, &["elDeg", "el"])?;
        engine.require_scenario_mut()?.add_sensor(name, parent, half, az, el, None)?;
    }
    let scenario = engine.require_scenario()?;
    let object = scenario.object(name).ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.to_string())))?;
    Ok(object_json(object, scenario.display.length_unit))
}

fn cmd_object_rename(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    let new_name = string_param(params, "newName")?;
    let renamed = engine.require_scenario_mut()?.rename_object(name, new_name)?;
    if engine.hidden_objects.remove(name) {
        engine.hidden_objects.insert(new_name.to_string());
    }
    Ok(json!({"renamed": renamed, "objectCount": engine.scenario.as_ref().map_or(0, |scenario| scenario.total_objects())}))
}

fn cmd_object_remove(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    let removed = engine.require_scenario_mut()?.remove_object(name)?;
    let names = removed.iter().map(|object| object.name.clone()).collect::<Vec<_>>();
    let existing: BTreeSet<String> = engine.scenario.as_ref().map(|scenario| scenario.object_names().into_iter().collect()).unwrap_or_default();
    engine.hidden_objects.retain(|hidden| existing.contains(hidden));
    Ok(json!({
        "removed": names,
        "deleted": names.first(),
        "objectCount": engine.scenario.as_ref().map_or(0, |scenario| scenario.total_objects()),
    }))
}

fn cmd_object_delete(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    let removed = engine.require_scenario_mut()?.remove_object(name)?;
    let deleted = removed.first().map(|object| object.name.clone()).unwrap_or_default();
    let existing: BTreeSet<String> = engine.scenario.as_ref().map(|scenario| scenario.object_names().into_iter().collect()).unwrap_or_default();
    engine.hidden_objects.retain(|hidden| existing.contains(hidden));
    Ok(json!({"deleted": deleted, "objectCount": engine.scenario.as_ref().map_or(0, |scenario| scenario.total_objects())}))
}

fn cmd_propagate_track(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    if element_satellite(engine.require_scenario()?, name).is_some() {
        return Err(invalid_params("element track export unavailable: per-sample source provenance is not yet provided"));
    }
    let minutes = f64_param(params, "minutes", DEFAULT_TRACK_MINUTES)?;
    let step = f64_param(params, "step", DEFAULT_TRACK_STEP_MINUTES)?;
    if !minutes.is_finite() || !(0.0..=MAX_TRACK_MINUTES).contains(&minutes) {
        return Err(invalid_params(format!("minutes: expected a finite value in [0, {MAX_TRACK_MINUTES}]")));
    }
    if !step.is_finite() || !(f64::MIN_POSITIVE..=MAX_TRACK_STEP_MINUTES).contains(&step) {
        return Err(invalid_params(format!("step: expected a finite value in (0, {MAX_TRACK_STEP_MINUTES}]")));
    }
    let raw_samples = minutes / step + 1.0;
    if !raw_samples.is_finite() || raw_samples > MAX_TRACK_SAMPLES as f64 {
        return Err(invalid_params(format!("minutes/step: more than {MAX_TRACK_SAMPLES} samples")));
    }
    let sample_count = raw_samples.floor() as usize;
    let scenario = engine.require_scenario()?;
    let unit = scenario.display.length_unit;
    let mission = engine.mission_snapshot();
    let mut points = Vec::with_capacity(sample_count);
    for index in 0..sample_count {
        let track_minutes = index as f64 * step;
        if track_minutes > minutes + 1e-9 {
            break;
        }
        let position = mission.mission_state(name, Frame::Icrf, track_minutes)?.position;
        points.push(json!({
            "minutes": track_minutes,
            "x": unit.from_km(position.x),
            "y": unit.from_km(position.y),
            "z": unit.from_km(position.z),
            "unit": unit.symbol(),
        }));
    }
    Ok(Value::Array(points))
}

fn cmd_scenario_save(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let path = PathBuf::from(string_param(params, "path")?);
    let scenario = engine.require_scenario()?;
    let bytes = scenario.save_to_path(&path)?;
    Ok(json!({
        "path": path.display().to_string(),
        "bytes": bytes,
        "schemaVersion": SCENARIO_SCHEMA_VERSION,
        "centralBody": scenario.central_body.as_str(),
        "displayFrame": frame_name(scenario.display_frame),
        "eop": eop_json(scenario.eop.clone()),
        "policyId": scenario.policy_id.clone(),
        "policyVersion": scenario.policy_version,
    }))
}

fn cmd_scenario_load(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let path = PathBuf::from(string_param(params, "path")?);
    let scenario = Scenario::load_from_path(&path)?;
    let verified_gm = verify_gm_snapshot(&scenario);
    engine.scenario = Some(scenario);
    engine.verified_gm = verified_gm;
    engine.minutes = 0.0;
    cmd_scenario_info(engine, &Value::Null)
}

fn imported_time_json(time: Option<&stkcraft_formats::stk_sc::ImportedTime>) -> Value {
    match time {
        Some(time) => json!({"raw": time.raw, "taiSeconds": time.tai_seconds}),
        None => Value::Null,
    }
}

fn imported_object_json(object: &ImportedObject) -> Value {
    let properties =
        object.properties.iter().map(|(key, value)| (key.clone(), Value::String(value.clone()))).collect::<serde_json::Map<String, Value>>();
    let orbit = match &object.orbit {
        Some(orbit) => json!({
            "semiMajorAxisKm": orbit.semi_major_axis_km,
            "eccentricity": orbit.eccentricity,
            "inclinationDeg": orbit.inclination_deg,
            "raanDeg": orbit.raan_deg,
            "argPerigeeDeg": orbit.arg_perigee_deg,
            "meanAnomalyDeg": orbit.mean_anomaly_deg,
            "epoch": orbit.epoch,
        }),
        None => Value::Null,
    };
    let ground = match &object.ground {
        Some(ground) => json!({"latDeg": ground.lat_deg, "lonDeg": ground.lon_deg, "heightKm": ground.height_km}),
        None => Value::Null,
    };
    let sensor = match &object.sensor {
        Some(sensor) => json!({
            "parent": sensor.parent,
            "halfAngleDeg": sensor.half_angle_deg,
            "azDeg": sensor.az_deg,
            "elDeg": sensor.el_deg,
        }),
        None => Value::Null,
    };
    json!({
        "name": object.name,
        "kind": object.kind.as_str(),
        "source": object.source,
        "fileVersion": object.file_version,
        "parent": object.parent,
        "properties": properties,
        "tle": object.tle,
        "orbit": orbit,
        "ground": ground,
        "sensor": sensor,
        "importable": object.importable,
        "notes": object.notes,
    })
}

fn import_report_json(report: &ImportReport) -> Value {
    let scenario = match &report.scenario {
        Some(scenario) => json!({
            "name": scenario.name,
            "mainFile": scenario.main_file,
            "version": scenario.version,
            "epoch": imported_time_json(scenario.epoch.as_ref()),
            "start": imported_time_json(scenario.start.as_ref()),
            "stop": imported_time_json(scenario.stop.as_ref()),
        }),
        None => Value::Null,
    };
    let objects = report.objects.iter().map(imported_object_json).collect::<Vec<_>>();
    let unknown_items =
        report.unknown_items.iter().map(|item| json!({"path": item.path, "kind": item.kind, "reason": item.reason})).collect::<Vec<_>>();
    let importable = report.objects.iter().filter(|object| object.importable).count();
    json!({
        "root": report.root,
        "mainFile": report.main_file,
        "fidelity": report.fidelity.as_str(),
        "entriesScanned": report.entries_scanned,
        "bytesRead": report.bytes_read,
        "scenario": scenario,
        "objects": objects,
        "unknownItems": unknown_items,
        "counts": {
            "objects": report.objects.len(),
            "importableObjects": importable,
            "unknownItems": report.unknown_items.len(),
        },
    })
}

fn add_imported_object(scenario: &mut Scenario, object: &ImportedObject) -> Result<(), String> {
    match object.kind {
        ImportedKind::Satellite => {
            let tle = object.tle.as_ref().ok_or_else(|| "satellite has no derivable TLE".to_string())?;
            scenario.add_satellite(&object.name, &tle[0], &tle[1], None).map_err(|error| error.to_string())?;
        }
        ImportedKind::Facility => {
            let ground = object.ground.as_ref().ok_or_else(|| "facility has no latitude/longitude".to_string())?;
            scenario.add_facility(&object.name, ground.lat_deg, ground.lon_deg, ground.height_km, None).map_err(|error| error.to_string())?;
        }
        ImportedKind::Target => {
            let ground = object.ground.as_ref().ok_or_else(|| "target has no latitude/longitude".to_string())?;
            scenario.add_target(&object.name, ground.lat_deg, ground.lon_deg, ground.height_km, None).map_err(|error| error.to_string())?;
        }
        ImportedKind::Sensor => {
            let sensor = object.sensor.as_ref().ok_or_else(|| "sensor has no parent/FOV".to_string())?;
            scenario
                .add_sensor(&object.name, &sensor.parent, sensor.half_angle_deg, sensor.az_deg, sensor.el_deg, None)
                .map_err(|error| error.to_string())?;
        }
        ImportedKind::Unknown => return Err("unknown object kind".to_string()),
    }
    Ok(())
}

fn scenario_from_import(report: &ImportReport) -> Result<(Scenario, usize, Vec<String>), EngineError> {
    let imported = report.scenario.as_ref().ok_or_else(|| invalid_params("import: no scenario metadata found"))?;
    let start =
        imported.start.as_ref().and_then(|time| time.tai_seconds).ok_or_else(|| invalid_params("import: scenario start time is not understood"))?;
    let stop =
        imported.stop.as_ref().and_then(|time| time.tai_seconds).ok_or_else(|| invalid_params("import: scenario stop time is not understood"))?;
    if !start.is_finite() || !stop.is_finite() || stop <= start {
        return Err(invalid_params("import: scenario stop time must be after start time"));
    }
    let epoch = imported.epoch.as_ref().and_then(|time| time.tai_seconds).unwrap_or(start).min(start);
    let name = if stkcraft_scenario::validate_object_name(&imported.name).is_ok() { imported.name.clone() } else { "Imported Scenario".to_string() };
    let mut scenario = Scenario::empty(&name);
    scenario.epoch = Epoch::from_tai_seconds_f64(epoch)?;
    scenario.start = Epoch::from_tai_seconds_f64(start)?;
    scenario.stop = Epoch::from_tai_seconds_f64(stop)?;
    let mut issues = Vec::new();
    for object in &report.objects {
        if !object.importable {
            issues.push(format!("{}: object metadata is incomplete", object.name));
            continue;
        }
        if object.kind == ImportedKind::Unknown {
            issues.push(format!("{}: unknown object kind", object.name));
            continue;
        }
        if object.kind != ImportedKind::Satellite && object.kind != ImportedKind::Facility && object.kind != ImportedKind::Target {
            continue;
        }
        if let Err(reason) = add_imported_object(&mut scenario, object) {
            issues.push(format!("{}: {reason}", object.name));
        }
    }
    for object in &report.objects {
        if object.kind != ImportedKind::Sensor || !object.importable {
            continue;
        }
        if let Err(reason) = add_imported_object(&mut scenario, object) {
            issues.push(format!("{}: {reason}", object.name));
        }
    }
    let imported_count = scenario.total_objects();
    Ok((scenario, imported_count, issues))
}

fn cmd_scenario_import_sc(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let path = string_param(params, "path")?;
    let import = optional_bool(params, "import", optional_bool(params, "importScenario", false)?)?;
    let report = stk_sc::scan_sc_dir(Path::new(path))?;
    let mut value = import_report_json(&report);
    if import {
        let (scenario, imported_count, issues) = scenario_from_import(&report)?;
        if imported_count == 0 {
            return Err(invalid_params("import: scenario has no importable objects"));
        }
        engine.scenario = Some(scenario);
        engine.minutes = 0.0;
        engine.reset_history();
        value["imported"] = json!(true);
        value["importedObjects"] = json!(imported_count);
        value["importIssues"] = json!(issues);
        value["scenarioInfo"] = cmd_scenario_info(engine, &Value::Null)?;
    } else {
        value["imported"] = json!(false);
        value["importedObjects"] = json!(0);
        value["importIssues"] = json!([]);
    }
    Ok(value)
}

fn cmd_satellite_set(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?.to_string();
    let has_array = params.get("tle").is_some();
    let has_named = ["tle1", "tle2", "line1", "line2"].iter().any(|key| params.get(*key).is_some());
    if has_array && has_named {
        return Err(invalid_params("TLE representations are mutually exclusive"));
    }
    let tle = if has_array {
        let (line1, line2) = tle_lines(params)?;
        Some(stkcraft_astro::Tle::parse(&name, line1, line2).map_err(|error| invalid_params(format!("tle: {error}")))?)
    } else if has_named {
        let line1 =
            params.get("tle1").or_else(|| params.get("line1")).and_then(Value::as_str).ok_or_else(|| invalid_params("tle1: expected a string"))?;
        let line2 =
            params.get("tle2").or_else(|| params.get("line2")).and_then(Value::as_str).ok_or_else(|| invalid_params("tle2: expected a string"))?;
        Some(stkcraft_astro::Tle::parse(&name, line1, line2).map_err(|error| invalid_params(format!("tle: {error}")))?)
    } else {
        None
    };
    let propagator = if params.get("propagator").is_some() { Some(propagator_param(params)?) } else { None };
    let color = color_param(params)?;
    let body = if params.get("body").is_some() || params.get("parentBody").is_some() { Some(object_body_param(params)?) } else { None };
    let elements = optional_orbit_elements(params)?;
    let spk_target = optional_spk_target(params)?;
    if tle.is_none() && propagator.is_none() && color.is_none() && body.is_none() && elements.is_none() && spk_target.is_none() {
        return Err(invalid_params("satellite.set: expected tle1/tle2, propagator, color, body or orbit"));
    }
    let scenario = engine.require_scenario()?;
    let satellite = scenario.satellite(&name).map_err(|_| EngineError::Scenario(ScenarioError::UnknownObject(name.clone())))?;
    let source_count = usize::from(tle.is_some()) + usize::from(elements.is_some()) + usize::from(spk_target.is_some());
    if source_count > 1 {
        return Err(invalid_params("orbit sources are mutually exclusive"));
    }
    let target_body = body.unwrap_or(satellite.body);
    let source = if let Some(tle) = tle {
        let (propagator, hpop) = satellite.orbit_source.tle_model().unwrap_or((Propagator::Sgp4, None));
        OrbitSource::Tle { tle, propagator, hpop }
    } else if let Some(elements) = elements {
        OrbitSource::Elements(elements)
    } else if let Some(target) = spk_target {
        OrbitSource::Spk(target)
    } else {
        satellite.orbit_source.clone()
    };
    if target_body != satellite.body && source_count == 0 {
        return Err(invalid_params("changing host requires an explicit orbit source"));
    }
    if matches!(source, OrbitSource::Tle { .. }) && target_body != BodyId::Earth {
        return Err(invalid_params("TLE requires Earth host"));
    }
    if !matches!(source, OrbitSource::Tle { .. }) && propagator.is_some() {
        return Err(invalid_params("propagator is unavailable for this orbit source"));
    }
    let scenario = engine.require_scenario_mut()?;
    let satellite = scenario
        .satellites
        .iter_mut()
        .find(|satellite| satellite.name == name)
        .ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.clone())))?;
    satellite.body = target_body;
    satellite.orbit_source = source;
    if let (Some(new_model), OrbitSource::Tle { propagator, hpop, .. }) = (propagator, &mut satellite.orbit_source) {
        *propagator = new_model;
        *hpop = if new_model == Propagator::Hpop { Some(hpop.unwrap_or_default()) } else { None };
    }
    if let Some(color) = color {
        satellite.color = color;
    }
    cmd_object_info(engine, &json!({"name": name}))
}

fn cmd_satellite_state(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    let minutes = f64_param(params, "minutes", engine.minutes)?;
    if !minutes.is_finite() {
        return Err(invalid_params("minutes: expected a finite number"));
    }
    let scenario = engine.require_scenario()?;
    if element_satellite(scenario, name).is_some() {
        return cmd_object_state(engine, &json!({"name": name, "minutes": minutes, "frame":"icrf"}));
    }
    let unit = scenario.display.length_unit;
    let state = engine.mission_state(name, Frame::Icrf, minutes)?;
    Ok(json!({
        "name": name,
        "minutes": minutes,
        "x": unit.from_km(state.position.x),
        "y": unit.from_km(state.position.y),
        "z": unit.from_km(state.position.z),
        "vx": unit.from_km(state.velocity.x),
        "vy": unit.from_km(state.velocity.y),
        "vz": unit.from_km(state.velocity.z),
        "unit": unit.symbol(),
        "velocityUnit": format!("{}/s", unit.symbol()),
        "velocityTimeScale": "TAI",
    }))
}

fn cmd_body_set(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let body = body_param(params)?;
    engine.require_scenario_mut()?.central_body = body;
    let scenario = engine.require_scenario()?;
    Ok(json!({"centralBody": body.as_str(), "displayFrame": frame_name(scenario.display_frame), "eop": eop_json(scenario.eop.clone())}))
}

fn cmd_frame_set(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let frame = frame_param(params)?;
    engine.require_scenario_mut()?.display_frame = frame;
    let scenario = engine.require_scenario()?;
    Ok(json!({"displayFrame": frame_name(frame), "centralBody": scenario.central_body.as_str(), "eop": eop_json(scenario.eop.clone())}))
}

fn cmd_eop_set(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let current = engine.require_scenario()?.eop.clone().unwrap_or_default();
    let ut1_minus_utc_s = optional_number(params, &["ut1MinusUtcS", "ut1"], current.ut1_minus_utc_s)?;
    let xp_arcsec = optional_number(params, &["xpArcsec", "xp"], current.xp_arcsec)?;
    let yp_arcsec = optional_number(params, &["ypArcsec", "yp"], current.yp_arcsec)?;
    let eop = Eop { ut1_minus_utc_s, xp_arcsec, yp_arcsec, source: "user".to_string(), version: "1".to_string() };
    eop.validate().map_err(|err| invalid_params(format!("eop: {err}")))?;
    let payload = eop_json(Some(eop.clone()));
    engine.require_scenario_mut()?.eop = Some(eop);
    Ok(json!({"eop": payload}))
}

/// Resolve the explicitly selected spacecraft kernel through the same graph and epoch.
fn spk_state_wrt_tai(engine: &Engine, mut state: SpkState, tai: Epoch) -> Result<SpkState, EngineError> {
    let rate = engine.kernel_time_model()?.model.rate_from_epoch(tai)?;
    state.velocity_km_s = state.velocity_km_s.scale(rate);
    Ok(state)
}

fn kernel_state(
    engine: &Engine,
    satellite: &Satellite,
    target: i32,
    origin: Origin,
    tai: Epoch,
) -> Result<(SpkState, SpkState, Vec<Value>), EngineError> {
    let loaded: Vec<_> = engine
        .kernels
        .iter()
        .filter_map(|kernel| match &kernel.data {
            KernelData::Spk(spk) => Some((kernel, spk)),
            _ => None,
        })
        .collect();
    let spks: Vec<&Spk> = loaded.iter().map(|(_, spk)| *spk).collect();
    if spks.is_empty() {
        return Err(invalid_params("no SPK kernel loaded"));
    }
    let set = SpkSet::new(&spks);
    let et = engine.spice_et(tai)?;
    let (relative, mut sources) = set.state_between_with_sources(target, satellite.body.naif_id(), et)?;
    let relative = spk_state_wrt_tai(engine, relative, tai)?;
    let center = match origin {
        Origin::Geocentric => 399,
        Origin::Heliocentric => 10,
        Origin::Ssb => 0,
    };
    // A missing SPK path cannot be replaced by an analytically positioned host:
    // its coordinate scaling has not been established as BCRS-compatible.
    let (global, global_sources) = set.state_between_with_sources(target, center, et)?;
    let global = spk_state_wrt_tai(engine, global, tai)?;
    sources.extend(global_sources);
    sources.sort_unstable();
    sources.dedup();
    let sources = spk_source_metadata(&loaded, &sources)?;
    if [global.position_km, global.velocity_km_s, relative.position_km, relative.velocity_km_s]
        .into_iter()
        .any(|v| !v.x.is_finite() || !v.y.is_finite() || !v.z.is_finite())
    {
        return Err(invalid_params("non-finite composed SPK spacecraft state"));
    }
    Ok((global, relative, sources))
}

impl Engine {
    fn refresh_gm_bindings(&mut self) {
        self.verified_gm = self.scenario.as_ref().map(verify_gm_snapshot).unwrap_or_default();
    }

    fn contains_unverified_spk(&self) -> bool {
        self.kernels.iter().any(|kernel| matches!(&kernel.data, KernelData::Spk(spk) if spk.verified_sha256().is_none()))
    }

    fn element_host_state(&self, body: BodyId, tai: Epoch) -> Result<(SpkState, String), ScenarioError> {
        let (host, source) = self.resolved_host_state(body, tai, 0)?;
        if body == BodyId::Earth {
            return Ok((host, "identity (Earth geocentric origin)".into()));
        }
        if source == "analytic" {
            return Ok((host, "analytic (approximate; accuracy unverified)".into()));
        }
        if source != "kernel" || self.contains_unverified_spk() {
            return Err(ScenarioError::InvalidValue("element host source is unavailable or the SPK graph contains unverified files".into()));
        }
        let loaded: Vec<_> = self
            .kernels
            .iter()
            .filter_map(|kernel| match &kernel.data {
                KernelData::Spk(spk) => Some((kernel, spk)),
                _ => None,
            })
            .collect();
        let spks: Vec<_> = loaded.iter().map(|(_, spk)| *spk).collect();
        let et = self.spice_et(tai).map_err(|error| ScenarioError::InvalidValue(error.to_string()))?;
        let (_, indices) = SpkSet::new(&spks)
            .state_between_with_sources(body.naif_id(), 399, et)
            .map_err(|error| ScenarioError::InvalidValue(format!("host source: {error}")))?;
        let mut sources = Vec::new();
        for index in indices {
            let (kernel, spk) = loaded.get(index).ok_or_else(|| ScenarioError::InvalidValue("invalid host SPK source index".into()))?;
            let hash = spk.verified_sha256().ok_or_else(|| ScenarioError::InvalidValue("host SPK is unverified".into()))?;
            sources.push(format!("{}#sha256={hash}", kernel.path.display()));
        }
        if sources.is_empty() {
            return Err(ScenarioError::InvalidValue("host SPK source is unavailable".into()));
        }
        Ok((host, format!("kernel:{}", sources.join(";"))))
    }

    pub fn mission_snapshot(&self) -> MissionSnapshot<'_> {
        MissionSnapshot { engine: self, gm: self.scenario.as_ref().map(verify_gm_snapshot).unwrap_or_default() }
    }

    pub fn prepare_gm_validation(&self) -> Result<GmValidationTask, EngineError> {
        let scenario = self.require_scenario()?;
        stkcraft_scenario::validate_gm_bindings(&scenario.gm_bindings)?;
        if self.scenario_revision == u64::MAX {
            return Err(invalid_params("scenario revision exhausted; interactive GM validation unavailable"));
        }
        Ok(GmValidationTask {
            key: GmValidationKey {
                revision: self.scenario_revision,
                kernel_generation: self.kernel_generation(),
                scenario_identity: scenario.identity(),
                epoch_nanoseconds: scenario.epoch.tai_nanoseconds(),
                bindings: scenario.gm_bindings.clone(),
            },
        })
    }

    pub fn mission_snapshot_from_validation<'a>(&'a self, validated: &ValidatedGm) -> Result<MissionSnapshot<'a>, EngineError> {
        let key = self.prepare_gm_validation()?.key;
        if key != validated.key {
            return Err(invalid_params("PCK validation belongs to a previous scenario or kernel generation"));
        }
        Ok(MissionSnapshot { engine: self, gm: validated.gm.clone() })
    }

    fn verified_host_gm_with(&self, body: BodyId, gm: &HashMap<i32, (GmBinding, Result<f64, String>)>) -> Result<f64, ScenarioError> {
        let scenario = self.scenario.as_ref().ok_or_else(|| ScenarioError::InvalidValue("no scenario loaded".into()))?;
        let binding = scenario
            .gm_bindings
            .iter()
            .find(|binding| binding.naif_id == body.naif_id())
            .ok_or_else(|| ScenarioError::InvalidValue(format!("{}: verified host GM is unavailable", body.name())))?;
        let (_, result) = gm
            .get(&body.naif_id())
            .filter(|(verified, _)| verified == binding)
            .ok_or_else(|| ScenarioError::InvalidValue(format!("{}: PCK GM binding is unverified", body.name())))?;
        result.as_ref().copied().map_err(|error| ScenarioError::InvalidValue(format!("{}: PCK GM unavailable: {error}", body.name())))
    }

    fn verified_element_gm_with(
        &self,
        satellite: &Satellite,
        elements: &OrbitElements,
        gm: &HashMap<i32, (GmBinding, Result<f64, String>)>,
    ) -> Result<f64, ScenarioError> {
        let scenario = self.scenario.as_ref().ok_or_else(|| ScenarioError::InvalidValue("no scenario loaded".into()))?;
        stkcraft_scenario::validate_element_binding(satellite.body, elements, &scenario.gm_bindings)?;
        self.verified_host_gm_with(satellite.body, gm)
    }

    /// The same validated model used by mission_state supplies track sampling periods.
    pub fn mission_orbit_period_minutes(&self, name: &str) -> Result<f64, ScenarioError> {
        self.orbit_period_with_gm(name, &self.mission_snapshot().gm)
    }

    fn orbit_period_with_gm(&self, name: &str, gm: &HashMap<i32, (GmBinding, Result<f64, String>)>) -> Result<f64, ScenarioError> {
        let scenario = self.scenario.as_ref().ok_or_else(|| ScenarioError::InvalidValue("no scenario loaded".into()))?;
        let sat = scenario.satellite(name)?;
        let period = match &sat.orbit_source {
            OrbitSource::Tle { tle, .. } => tle.period_minutes(),
            OrbitSource::Elements(elements) => {
                elements.validate()?;
                let gm = self.verified_element_gm_with(sat, elements, gm)?;
                if elements.dynamical_convention == DynamicalConvention::BarycentricTdbScaled {
                    return Err(ScenarioError::InvalidValue("TDB orbit sampling unavailable until sampling epochs are converted to TAI".into()));
                }
                std::f64::consts::TAU * (elements.semi_major_axis_km.powi(3) / gm).sqrt() / 60.0
            }
            OrbitSource::Spk(_) => return Err(ScenarioError::InvalidValue("SPK orbit period is unavailable".into())),
        };
        if !period.is_finite() || period <= 0.0 {
            return Err(ScenarioError::InvalidValue("invalid orbit period".into()));
        }
        Ok(period)
    }

    pub fn mission_orbit_periods(&self) -> HashMap<String, f64> {
        self.orbit_periods_with_gm(&HashMap::new())
    }

    fn orbit_periods_with_gm(&self, gm: &HashMap<i32, (GmBinding, Result<f64, String>)>) -> HashMap<String, f64> {
        self.scenario
            .as_ref()
            .map(|scenario| {
                scenario
                    .satellites
                    .iter()
                    .filter_map(|satellite| self.orbit_period_with_gm(&satellite.name, gm).ok().map(|period| (satellite.name.clone(), period)))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn mission_orbit_gm_bindings(&self) -> HashMap<String, GmBinding> {
        HashMap::new()
    }

    fn orbit_gm_bindings_with_gm(&self, gm: &HashMap<i32, (GmBinding, Result<f64, String>)>) -> HashMap<String, GmBinding> {
        self.scenario
            .as_ref()
            .map(|scenario| {
                scenario
                    .satellites
                    .iter()
                    .filter_map(|satellite| {
                        let OrbitSource::Elements(elements) = &satellite.orbit_source else { return None };
                        if self.verified_element_gm_with(satellite, elements, gm).is_err() {
                            return None;
                        }
                        scenario
                            .gm_bindings
                            .iter()
                            .find(|binding| binding.naif_id == satellite.body.naif_id())
                            .map(|binding| (satellite.name.clone(), binding.clone()))
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn kernel_host_state(&self, body: BodyId, tai: Epoch) -> Result<Option<SpkState>, ScenarioError> {
        let spks: Vec<&Spk> = self
            .kernels
            .iter()
            .filter_map(|kernel| match &kernel.data {
                KernelData::Spk(spk) => Some(spk),
                _ => None,
            })
            .collect();
        if spks.is_empty() {
            return Ok(None);
        }
        let et = self.spice_et(tai).map_err(|error| ScenarioError::InvalidValue(error.to_string()))?;
        let host = match SpkSet::new(&spks).state_between(body.naif_id(), 399, et) {
            Ok(host) => spk_state_wrt_tai(self, host, tai).map_err(|error| ScenarioError::InvalidValue(error.to_string()))?,
            // Missing coverage preserves the existing analytic host ephemeris.
            Err(SpiceError::NoSegment { .. }) => return Ok(None),
            Err(error) => return Err(ScenarioError::InvalidValue(format!("host kernel state: {error}"))),
        };
        if [host.position_km, host.velocity_km_s].into_iter().any(|v| !v.x.is_finite() || !v.y.is_finite() || !v.z.is_finite()) {
            return Err(ScenarioError::InvalidValue("non-finite host kernel state".into()));
        }
        Ok(Some(host))
    }

    fn resolved_host_state(&self, body: BodyId, tai: Epoch, depth: usize) -> Result<(SpkState, &'static str), ScenarioError> {
        if depth >= 16 {
            return Err(ScenarioError::InvalidValue("host hierarchy exceeds depth limit".into()));
        }
        if body == BodyId::Earth {
            return Ok((
                SpkState {
                    position_km: stkcraft_math::Vec3::ZERO,
                    velocity_km_s: stkcraft_math::Vec3::ZERO,
                    frame: stkcraft_ephem::spice::SPK_STATE_FRAME_ICRF,
                },
                "identity",
            ));
        }
        if let Some(host) = self.kernel_host_state(body, tai)? {
            return Ok((host, "kernel"));
        }
        let analytic = body
            .state(Origin::Geocentric, TaiSeconds(tai.tai_seconds_f64()))
            .map_err(|error| ScenarioError::InvalidValue(format!("analytic host state: {error}")))?;
        let state = SpkState {
            position_km: analytic.position_icrf_km,
            velocity_km_s: analytic.velocity_icrf_km_s,
            frame: stkcraft_ephem::spice::SPK_STATE_FRAME_ICRF,
        };
        if [state.position_km, state.velocity_km_s].into_iter().any(|v| !v.x.is_finite() || !v.y.is_finite() || !v.z.is_finite()) {
            return Err(ScenarioError::InvalidValue("non-finite analytic host state".into()));
        }
        if !self.kernels.iter().any(|kernel| matches!(kernel.data, KernelData::Spk(_))) {
            return Ok((state, "analytic"));
        }
        let id = body.name().to_ascii_lowercase();
        if let Some(parent_id) = stkcraft_ephem::BodyCatalog::get(&id).and_then(|entry| entry.parent) {
            let parent = stkcraft_ephem::BodyCatalog::get(parent_id)
                .and_then(|entry| entry.body_id())
                .ok_or_else(|| ScenarioError::InvalidValue(format!("unsupported parent of {id}")))?;
            let (_, parent_source) = self.resolved_host_state(parent, tai, depth + 1)?;
            if parent_source == "kernel" {
                return Err(ScenarioError::InvalidValue(format!(
                    "{}: analytic child state unavailable with kernel parent; no compatible SPK chain",
                    body.name()
                )));
            }
        }
        Ok((state, "analytic"))
    }

    /// Geocentric ICRF position of a task host at the requested scenario time.
    /// Analytic fallback is approximate and its accuracy is unverified.
    pub fn mission_host_position(&self, body: BodyId, minutes: f64) -> Result<stkcraft_math::Vec3, ScenarioError> {
        let scenario = self.scenario.as_ref().ok_or_else(|| ScenarioError::InvalidValue("no scenario loaded".into()))?;
        let tai = scenario.epoch.checked_add(TimeSpan::from_seconds_f64(minutes * 60.0)?)?;
        self.resolved_host_state(body, tai, 0).map(|(state, _)| state.position_km)
    }

    fn analytic_object_state(&self, name: &str, frame: Frame, minutes: f64) -> Result<ObjectState, ScenarioError> {
        let scenario = self.scenario.as_ref().ok_or_else(|| ScenarioError::InvalidValue("no scenario loaded".into()))?;
        let state = scenario.object_state(name, frame, minutes)?;
        if state.parent_body == BodyId::Earth {
            return Ok(state);
        }
        let tai = scenario.epoch.checked_add(TimeSpan::from_seconds_f64(minutes * 60.0)?)?;
        let (_, source) = self.resolved_host_state(state.parent_body, tai, 0)?;
        if source == "analytic" {
            return Ok(state);
        }
        Err(ScenarioError::InvalidValue(format!(
            "{name}: analytic local state cannot be combined with an SPK host without a verified coordinate convention"
        )))
    }

    /// Resolve a geocentric object state for every consumer at the requested epoch.
    pub fn mission_state(&self, name: &str, frame: Frame, minutes: f64) -> Result<ObjectState, ScenarioError> {
        self.mission_snapshot().mission_state(name, frame, minutes)
    }

    /// Interactive rendering is fail-closed until external PCK verification is asynchronous.
    pub fn interactive_mission_state(&self, name: &str, frame: Frame, minutes: f64) -> Result<ObjectState, ScenarioError> {
        if let Some(scenario) = &self.scenario {
            let object = scenario.object(name);
            let satellite = match object {
                Some(ObjectRef::Satellite(satellite)) => Some(satellite),
                Some(ObjectRef::Sensor(sensor)) => scenario.satellite(&sensor.parent).ok(),
                _ => None,
            };
            if satellite.is_some_and(|satellite| matches!(satellite.orbit_source, OrbitSource::Elements(_))) {
                return Err(ScenarioError::InvalidValue(format!(
                    "{name}: interactive element state unavailable pending background PCK verification"
                )));
            }
        }
        self.mission_state_with_gm(name, frame, minutes, &HashMap::new())
    }

    fn mission_state_with_gm(
        &self,
        name: &str,
        frame: Frame,
        minutes: f64,
        gm: &HashMap<i32, (GmBinding, Result<f64, String>)>,
    ) -> Result<ObjectState, ScenarioError> {
        let scenario = self.scenario.as_ref().ok_or_else(|| ScenarioError::InvalidValue("no scenario loaded".into()))?;
        let object = scenario.object(name).ok_or_else(|| ScenarioError::UnknownObject(name.into()))?;
        if let ObjectRef::Sensor(sensor) = object {
            let parent = scenario.object(&sensor.parent).ok_or_else(|| ScenarioError::InvalidParent(sensor.parent.clone()))?;
            if !matches!(parent, ObjectRef::Satellite(_) | ObjectRef::Facility(_)) {
                return Err(ScenarioError::InvalidParent(sensor.parent.clone()));
            }
            if matches!(parent, ObjectRef::Satellite(satellite) if matches!(satellite.orbit_source, OrbitSource::Spk(_))) {
                return Err(ScenarioError::InvalidValue(
                    "SPK sensor state unavailable until coordinate-scale-aware source provenance is implemented".into(),
                ));
            }
            return self.mission_state_with_gm(&sensor.parent, frame, minutes, gm);
        }
        let ObjectRef::Satellite(satellite) = object else {
            return self.analytic_object_state(name, frame, minutes);
        };
        if let OrbitSource::Elements(elements) = &satellite.orbit_source {
            if frame != Frame::Icrf || !minutes.is_finite() {
                return Err(ScenarioError::InvalidValue("element states require finite time and ICRF frame".into()));
            }
            let tai = scenario.epoch.checked_add(TimeSpan::from_seconds_f64(minutes * 60.0)?)?;
            let gm = self.verified_element_gm_with(satellite, elements, gm)?;
            if elements.dynamical_convention == DynamicalConvention::BarycentricTdbScaled {
                // ObjectState carries no BCRS/GCRS spatial-scale identity; publishing
                // this state would let render and other consumers mix conventions.
                return Err(ScenarioError::InvalidValue(
                    "TDB-scaled elements unavailable until coordinate-scale-aware states are implemented".into(),
                ));
            }
            let current = scenario.epoch.checked_add(TimeSpan::from_seconds_f64(minutes * 60.0)?)?;
            let elapsed = current.duration_since(elements.epoch_tai)?.seconds_f64();
            let (relative_position, relative_velocity) = stkcraft_scenario::orbital_elements_state(elements, gm, elapsed)?;
            let (host, _) = self.element_host_state(satellite.body, tai)?;
            let position = host.position_km + relative_position;
            let velocity = host.velocity_km_s + relative_velocity;
            if [position, velocity].into_iter().any(|v| !v.x.is_finite() || !v.y.is_finite() || !v.z.is_finite()) {
                return Err(ScenarioError::InvalidValue("non-finite composed element state".into()));
            }
            return Ok(ObjectState { position, velocity, frame, body: scenario.central_body, parent_body: satellite.body });
        }
        if satellite.orbit_source.spk_target().is_some() {
            return Err(ScenarioError::InvalidValue(
                "SPK mission state unavailable until coordinate-scale-aware source provenance is implemented".into(),
            ));
        }
        self.analytic_object_state(name, frame, minutes)
    }
}

fn element_satellite<'a>(scenario: &'a Scenario, name: &str) -> Option<&'a Satellite> {
    let satellite = match scenario.object(name)? {
        ObjectRef::Satellite(satellite) => satellite,
        ObjectRef::Sensor(sensor) => scenario.satellite(&sensor.parent).ok()?,
        _ => return None,
    };
    matches!(satellite.orbit_source, OrbitSource::Elements(_)).then_some(satellite)
}

fn cmd_object_state(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    let scenario = engine.require_scenario()?;
    let element_owner = element_satellite(scenario, name);
    let mission = engine.mission_snapshot();
    let frame_text = params.get("frame").or_else(|| params.get("displayFrame")).and_then(Value::as_str).map(|text| text.trim().to_ascii_lowercase());
    let body_fixed = matches!(frame_text.as_deref(), Some("bodyfixed" | "body_fixed" | "body-fixed"));
    let frame = if body_fixed {
        Frame::Icrf
    } else if params.get("frame").is_some() || params.get("displayFrame").is_some() {
        frame_param(params)?
    } else {
        scenario.display_frame
    };
    let origin = origin_param(params)?;
    if origin != Origin::Geocentric
        && !matches!(scenario.object(name), Some(ObjectRef::Satellite(satellite)) if matches!(satellite.orbit_source, OrbitSource::Spk(_)))
    {
        return Err(invalid_params("global origin conversion unavailable: geocentric to barycentric coordinates are not implemented"));
    }
    if body_fixed && origin != Origin::Geocentric {
        return Err(invalid_params("origin: bodyfixed states support only the geocentric origin"));
    }
    if origin != Origin::Geocentric && frame != Frame::Icrf {
        return Err(invalid_params("origin: heliocentric states support only the ICRF frame"));
    }
    let minutes = f64_param(params, "minutes", engine.minutes)?;
    if !minutes.is_finite() {
        return Err(invalid_params("minutes: expected a finite number"));
    }
    let unit = scenario.display.length_unit;
    if body_fixed {
        // Body-fixed kernel spacecraft states are not implemented; never replace
        // an explicitly selected SPK source with the object's orbit elements.
        let satellite = match scenario.object(name) {
            Some(ObjectRef::Satellite(satellite)) => Some(satellite),
            Some(ObjectRef::Sensor(sensor)) => scenario.satellite(&sensor.parent).ok(),
            _ => None,
        };
        if satellite.is_some_and(|satellite| satellite.orbit_source.spk_target().is_some()) {
            return Err(invalid_params("SPK satellites support only the ICRF frame"));
        }
        let state = scenario.object_state_body_fixed(name, minutes)?;
        return Ok(json!({
            "name": name,
            "frame": "bodyfixed",
            "body": body_slug(state.parent_body),
            "parentBody": body_slug(state.parent_body),
            "origin": "geocentric",
            "global": false,
            "minutes": minutes,
            "x": unit.from_km(state.position.x),
            "y": unit.from_km(state.position.y),
            "z": unit.from_km(state.position.z),
            "vx": unit.from_km(state.velocity.x),
            "vy": unit.from_km(state.velocity.y),
            "vz": unit.from_km(state.velocity.z),
            "unit": unit.symbol(),
            "velocityUnit": format!("{}/s", unit.symbol()),
        }));
    }
    let tai = scenario.epoch.checked_add(TimeSpan::from_seconds_f64(minutes * 60.0)?)?;

    if let Some(ObjectRef::Satellite(satellite)) = scenario.object(name)
        && let Some(target) = satellite.orbit_source.spk_target()
    {
        let (global, relative, sources) = kernel_state(engine, satellite, target, origin, tai)?;
        let time_source = engine.kernel_time_model()?;
        let (position, velocity) = if frame == Frame::Icrf {
            (global.position_km, global.velocity_km_s)
        } else {
            let state = mission.mission_state(name, frame, minutes)?;
            (state.position, state.velocity)
        };
        return Ok(json!({
            "name":name, "frame":frame_name(frame), "body":scenario.central_body.as_str(),
            "parentBody":body_slug(satellite.body), "origin":origin.name(), "global":true,
            "minutes":minutes, "x":unit.from_km(position.x), "y":unit.from_km(position.y), "z":unit.from_km(position.z),
            "vx":unit.from_km(velocity.x), "vy":unit.from_km(velocity.y), "vz":unit.from_km(velocity.z),
            "relativeXKm":relative.position_km.x, "relativeYKm":relative.position_km.y, "relativeZKm":relative.position_km.z,
            "relativeVxKmS":relative.velocity_km_s.x, "relativeVyKmS":relative.velocity_km_s.y, "relativeVzKmS":relative.velocity_km_s.z,
            "relativeFrame":"icrf",
            "parentSource":"kernel", "source":"kernel", "kernels":sources,
            "unit":unit.symbol(), "velocityUnit":format!("{}/s",unit.symbol()), "velocityTimeScale":"TAI",
            "coordinateConvention":"unverified",
            "timeConversionModel":"NAIF LSK ET/TDB approximation; physical accuracy unverified",
            "timeKernel":{"sha256":time_source.sha256,"loadOrigin":time_source.load_origin}
        }));
    }
    let state = mission.mission_state(name, frame, minutes)?;
    let mut result = json!({
        "name": name,
        "frame": frame_name(state.frame),
        "body": state.body.as_str(),
        "parentBody": body_slug(state.parent_body),
        "origin": origin.name(),
        "global": state.parent_body != BodyId::Earth || origin != Origin::Geocentric,
        "minutes": minutes,
        "x": unit.from_km(state.position.x),
        "y": unit.from_km(state.position.y),
        "z": unit.from_km(state.position.z),
        "vx": unit.from_km(state.velocity.x),
        "vy": unit.from_km(state.velocity.y),
        "vz": unit.from_km(state.velocity.z),
        "unit": unit.symbol(),
        "velocityUnit": format!("{}/s", unit.symbol()),
        "velocityTimeScale": "TAI",
    });
    if let Some(satellite) = element_owner
        && let Some(binding) = mission.orbit_gm_bindings().get(&satellite.name)
    {
        result["gmSource"] = json!({"body":binding.naif_id,"path":binding.path,"sha256":binding.sha256,"variable":binding.variable,"gmBits":binding.gm_bits,"gm":binding.validate()?,"unit":"km**3/s**2","sourceKind":"user-supplied","dynamicalConvention":binding.dynamical_convention,"integrity":"content-matched"});
        let (_, host_source) = engine.element_host_state(satellite.body, tai)?;
        result["orbitModel"] = json!({"type":"two-body","perturbations":"none","elementEpochTai":satellite.orbit_source.elements().and_then(|v| v.epoch_tai.parts().ok()),"dynamicalConvention":binding.dynamical_convention,"timeConversionModel":if binding.dynamical_convention == DynamicalConvention::BarycentricTdbScaled { "TDB-scaled elements unavailable" } else { "TT-TAI fixed offset" },"hostStateSource":host_source});
    } else {
        let (_, source) = engine.resolved_host_state(state.parent_body, tai, 0)?;
        result["parentSource"] = json!(source);
        if source == "analytic" {
            result["parentAccuracy"] = json!("unverified");
        }
    }
    Ok(result)
}

fn cmd_object_subpoint(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    let minutes = f64_param(params, "minutes", engine.minutes)?;
    if !minutes.is_finite() {
        return Err(invalid_params("minutes: expected a finite number"));
    }
    let scenario = engine.require_scenario()?;
    let (lat_deg, lon_deg, alt_km) = scenario.object_subpoint(name, minutes)?;
    Ok(json!({"name": name, "minutes": minutes, "latDeg": lat_deg, "lonDeg": lon_deg, "altKm": alt_km}))
}

fn cmd_propagator_set(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    let propagator = propagator_param(params)?;
    let hpop = if propagator == Propagator::Hpop { Some(hpop_options(params)?) } else { None };
    {
        let scenario = engine.require_scenario_mut()?;
        let satellite = scenario
            .satellites
            .iter_mut()
            .find(|satellite| satellite.name == name)
            .ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.to_string())))?;
        let OrbitSource::Tle { propagator: model, hpop: options, .. } = &mut satellite.orbit_source else {
            return Err(invalid_params("propagator is unavailable for this orbit source"));
        };
        *model = propagator;
        *options = hpop;
    }
    Ok(json!({"name": name, "propagator": propagator.as_str(), "hpop": match hpop { Some(options) => hpop_json(options), None => Value::Null }}))
}

fn cmd_object_info(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    let scenario = engine.require_scenario()?;
    let object = scenario.object(name).ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.to_string())))?;
    let mut value = object_json(object, scenario.display.length_unit);
    value["visible"] = json!(!engine.hidden_objects.contains(name));
    Ok(value)
}

fn cmd_sensor_set(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    let scenario = engine.require_scenario()?;
    let sensor = scenario
        .sensors
        .iter()
        .find(|sensor| sensor.name == name)
        .ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.to_string())))?;
    let fov = if params.get("fovType").is_some() { fov_param(params)? } else { sensor.fov.clone() };
    let boresight = if params.get("boresight").is_some() { boresight_param(params)? } else { sensor.boresight.clone() };
    if params.get("fovType").is_none() && params.get("boresight").is_none() {
        return Err(invalid_params("sensor.set: expected fovType and/or boresight"));
    }
    engine.require_scenario_mut()?.set_sensor(name, fov, boresight)?;
    let scenario = engine.require_scenario()?;
    let object = scenario.object(name).ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.to_string())))?;
    Ok(object_json(object, scenario.display.length_unit))
}

fn cmd_facility_set(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    let scenario = engine.require_scenario()?;
    let facility = scenario
        .facilities
        .iter()
        .find(|facility| facility.name == name)
        .ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.to_string())))?;
    let lat = optional_number(params, &["lat", "latDeg"], facility.lat_deg)?;
    let lon = optional_number(params, &["lon", "lonDeg"], facility.lon_deg)?;
    let height = optional_number(params, &["height", "heightKm"], facility.height_km)?;
    let elevation_mask = optional_number(params, &["elevationMaskDeg", "elevationMask"], facility.elevation_mask_deg)?;
    let color = color_param(params)?;
    engine.require_scenario_mut()?.set_facility(name, lat, lon, height, elevation_mask, color)?;
    let scenario = engine.require_scenario()?;
    let object = scenario.object(name).ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.to_string())))?;
    Ok(object_json(object, scenario.display.length_unit))
}

fn cmd_target_set(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let name = string_param(params, "name")?;
    let scenario = engine.require_scenario()?;
    let target = scenario
        .targets
        .iter()
        .find(|target| target.name == name)
        .ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.to_string())))?;
    let lat = optional_number(params, &["lat", "latDeg"], target.lat_deg)?;
    let lon = optional_number(params, &["lon", "lonDeg"], target.lon_deg)?;
    let height = optional_number(params, &["height", "heightKm"], target.height_km)?;
    let elevation_mask = optional_number(params, &["elevationMaskDeg", "elevationMask"], target.elevation_mask_deg)?;
    let color = color_param(params)?;
    engine.require_scenario_mut()?.set_target(name, lat, lon, height, elevation_mask, color)?;
    let scenario = engine.require_scenario()?;
    let object = scenario.object(name).ok_or_else(|| EngineError::Scenario(ScenarioError::UnknownObject(name.to_string())))?;
    Ok(object_json(object, scenario.display.length_unit))
}

fn access_constraint(value: &Value) -> Result<AccessConstraint, EngineError> {
    if let Some(text) = value.as_str() {
        return match text.to_ascii_lowercase().as_str() {
            "los" => Ok(AccessConstraint::LineOfSight),
            "tracking" => Ok(AccessConstraint::Tracking),
            _ => Err(invalid_params(format!("constraint: unknown type {text}"))),
        };
    }
    let kind = value
        .get("type")
        .or_else(|| value.get("kind"))
        .and_then(Value::as_str)
        .ok_or_else(|| invalid_params("constraint: expected an object with type"))?;
    match kind.to_ascii_lowercase().as_str() {
        "minelevation" | "min_elevation" | "elevation" => {
            Ok(AccessConstraint::MinElevationDeg(required_number(value, &["minElevationDeg", "minElevation", "value"])?))
        }
        "range" => Ok(AccessConstraint::RangeKm {
            min: required_number(value, &["minKm", "min", "minimumKm"])?,
            max: required_number(value, &["maxKm", "max", "maximumKm"])?,
        }),
        "los" => Ok(AccessConstraint::LineOfSight),
        "cone" => Ok(AccessConstraint::ConeHalfAngleDeg(required_number(value, &["halfAngleDeg", "halfAngle", "value"])?)),
        "rect" | "rectangular" => Ok(AccessConstraint::RectangularFov {
            half_width_deg: required_number(value, &["halfWidthDeg", "halfWidth"])?,
            half_height_deg: required_number(value, &["halfHeightDeg", "halfHeight"])?,
        }),
        "tracking" => Ok(AccessConstraint::Tracking),
        _ => Err(invalid_params(format!("constraint: unknown type {kind}"))),
    }
}

fn access_constraints(params: &Value) -> Result<Vec<AccessConstraint>, EngineError> {
    let Some(value) = params.get("constraints") else {
        return Ok(Vec::new());
    };
    let values = value.as_array().ok_or_else(|| invalid_params("constraints: expected an array"))?;
    values.iter().map(access_constraint).collect()
}

fn cmd_access_settings(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let current = engine.require_scenario()?.access;
    let step_seconds = optional_number(params, &["stepSeconds", "step"], current.step_seconds)?;
    let tolerance_seconds = optional_number(params, &["toleranceSeconds", "tolerance"], current.tolerance_seconds)?;
    let settings = AccessSettings { step_seconds, tolerance_seconds };
    let settings = engine.require_scenario_mut()?.set_access_settings(settings)?;
    Ok(json!({"stepSeconds": settings.step_seconds, "toleranceSeconds": settings.tolerance_seconds}))
}

fn cmd_access_compute(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let from = string_param(params, "from")?;
    let to = string_param(params, "to")?;
    let scenario = engine.require_scenario()?;
    let default_stop = scenario.stop.duration_since(scenario.epoch)?.seconds_f64() / 60.0;
    let start_minutes = optional_number(params, &["startMinutes", "start"], 0.0)?;
    let stop_minutes = optional_number(params, &["stopMinutes", "stop"], default_stop)?;
    let step_s = optional_number(params, &["stepSeconds", "step"], scenario.access.step_seconds)?;
    let tolerance_s = optional_number(params, &["toleranceSeconds", "tolerance"], scenario.access.tolerance_seconds)?;
    let constraints = access_constraints(params)?;
    let request = AccessRequest { from: from.to_string(), to: to.to_string(), start_minutes, stop_minutes, step_s, tolerance_s, constraints };
    let mission = engine.mission_snapshot();
    let windows = compute_access_with_resolver(scenario, &request, &|name, frame, minutes| mission.mission_state(name, frame, minutes))?;
    let windows = windows.iter().map(|window| json!({"startMinutes": window.start_minutes, "endMinutes": window.stop_minutes})).collect::<Vec<_>>();
    Ok(json!({
        "from": from,
        "to": to,
        "startMinutes": start_minutes,
        "stopMinutes": stop_minutes,
        "stepSeconds": step_s,
        "toleranceSeconds": tolerance_s,
        "count": windows.len(),
        "windows": windows,
    }))
}

fn cmd_units_set(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let unit = length_unit_param(params)?;
    engine.require_scenario_mut()?.display.length_unit = unit;
    let scenario = engine.require_scenario()?;
    Ok(json!({
        "lengthUnit": unit.symbol(),
        "timeFormat": scenario.display.time_format.as_str(),
        "policyId": scenario.policy_id.clone(),
        "policyVersion": scenario.policy_version,
    }))
}

fn cmd_time_format(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let format = time_format_param(params)?;
    engine.require_scenario_mut()?.display.time_format = format;
    let scenario = engine.require_scenario()?;
    let epoch = format_time(scenario, scenario.epoch)?;
    Ok(json!({"timeFormat": format.as_str(), "epoch": epoch, "policyId": scenario.policy_id.clone(), "policyVersion": scenario.policy_version}))
}

fn cmd_time_set(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let minutes = params.get("minutes").and_then(Value::as_f64).ok_or_else(|| invalid_params("minutes: expected a number"))?;
    if !minutes.is_finite() {
        return Err(invalid_params("minutes: expected a finite number"));
    }
    engine.minutes = minutes;
    Ok(json!({"minutes": minutes}))
}

fn cmd_edit_undo(engine: &mut Engine, _params: &Value) -> Result<Value, EngineError> {
    let current = engine.scenario.clone().ok_or(EngineError::NoScenario)?;
    let previous = engine.undo_stack.pop().ok_or(EngineError::NothingToUndo)?;
    push_limited(&mut engine.redo_stack, current);
    engine.scenario = Some(previous);
    engine.refresh_gm_bindings();
    let info = cmd_scenario_info(engine, &Value::Null)?;
    Ok(json!({"undone": true, "canUndo": engine.can_undo(), "canRedo": engine.can_redo(), "info": info}))
}

fn cmd_edit_redo(engine: &mut Engine, _params: &Value) -> Result<Value, EngineError> {
    let current = engine.scenario.clone().ok_or(EngineError::NoScenario)?;
    let next = engine.redo_stack.pop().ok_or(EngineError::NothingToRedo)?;
    push_limited(&mut engine.undo_stack, current);
    engine.scenario = Some(next);
    engine.refresh_gm_bindings();
    let info = cmd_scenario_info(engine, &Value::Null)?;
    Ok(json!({"redone": true, "canUndo": engine.can_undo(), "canRedo": engine.can_redo(), "info": info}))
}

/// TAI seconds represented by the engine clock (scenario epoch + minutes).
pub fn engine_tai(engine: &Engine) -> TaiSeconds {
    engine.scenario.as_ref().map(|s| TaiSeconds(s.epoch.tai_seconds_f64() + engine.minutes * 60.0)).unwrap_or_default()
}

fn report_kind_name(kind: ReportKind) -> &'static str {
    match kind {
        ReportKind::Orbit => "orbit",
        ReportKind::Access => "access",
        ReportKind::Object => "object",
    }
}

fn report_kind_param(params: &Value) -> Result<ReportKind, EngineError> {
    let value = string_param(params, "kind")?;
    match value.to_ascii_lowercase().as_str() {
        "orbit" => Ok(ReportKind::Orbit),
        "access" => Ok(ReportKind::Access),
        "object" => Ok(ReportKind::Object),
        _ => Err(invalid_params("kind: expected orbit, access or object")),
    }
}

fn report_request(engine: &Engine, params: &Value) -> Result<ReportRequest, EngineError> {
    let scenario = engine.require_scenario()?;
    let kind = report_kind_param(params)?;
    let target = params.get("target").and_then(Value::as_str).unwrap_or("").to_string();
    let from_minutes = optional_number(params, &["fromMinutes"], 0.0)?;
    let default_stop = scenario.stop.duration_since(scenario.epoch)?.seconds_f64() / 60.0;
    let to_minutes = optional_number(params, &["toMinutes"], default_stop)?;
    Ok(ReportRequest { kind, target, from_minutes, to_minutes })
}

fn report_format_param(params: &Value, default: &str) -> Result<String, EngineError> {
    let value = params.get("format").and_then(Value::as_str).unwrap_or(default).to_ascii_lowercase();
    match value.as_str() {
        "txt" | "csv" => Ok(value),
        _ => Err(invalid_params("format: expected txt or csv")),
    }
}

fn report_windows(engine: &Engine, mission: &MissionSnapshot<'_>, params: &Value, request: &ReportRequest) -> Result<Vec<AccessWindow>, EngineError> {
    if let Some(value) = params.get("windows") {
        let values = value.as_array().ok_or_else(|| invalid_params("windows: expected an array"))?;
        let mut windows = Vec::with_capacity(values.len());
        for value in values {
            let start = value
                .get("startMinutes")
                .or_else(|| value.get("start"))
                .and_then(Value::as_f64)
                .ok_or_else(|| invalid_params("windows: startMinutes must be a number"))?;
            let end = value
                .get("endMinutes")
                .or_else(|| value.get("end"))
                .and_then(Value::as_f64)
                .ok_or_else(|| invalid_params("windows: endMinutes must be a number"))?;
            if !start.is_finite() || !end.is_finite() || end < start {
                return Err(invalid_params("windows: startMinutes/endMinutes must be finite and increasing"));
            }
            windows.push(AccessWindow { start_minutes: start, stop_minutes: end });
        }
        return Ok(windows);
    }
    if request.kind != ReportKind::Access {
        return Ok(Vec::new());
    }
    let scenario = engine.require_scenario()?;
    let from = string_param(params, "from")?;
    let to = string_param(params, "to")?;
    let step_s = optional_number(params, &["stepSeconds"], scenario.access.step_seconds)?;
    let tolerance_s = optional_number(params, &["toleranceSeconds"], scenario.access.tolerance_seconds)?;
    let constraints = access_constraints(params)?;
    let access_request = AccessRequest {
        from: from.to_string(),
        to: to.to_string(),
        start_minutes: request.from_minutes,
        stop_minutes: request.to_minutes,
        step_s,
        tolerance_s,
        constraints,
    };
    Ok(compute_access_with_resolver(scenario, &access_request, &|name, frame, minutes| mission.mission_state(name, frame, minutes))?)
}

fn report_path(params: &Value) -> Result<PathBuf, EngineError> {
    let path = PathBuf::from(string_param(params, "path")?);
    stkcraft_scenario::validate_scenario_path(&path)?;
    Ok(path)
}

fn write_report_bytes(path: &Path, bytes: &[u8]) -> Result<u64, EngineError> {
    std::fs::write(path, bytes).map_err(|error| EngineError::InvalidParams(format!("path: cannot write {}: {error}", path.display())))?;
    u64::try_from(bytes.len()).map_err(|_| invalid_params("report is too large"))
}

fn report_dimension(params: &Value, key: &str, default: u32) -> Result<u32, EngineError> {
    match params.get(key) {
        Some(value) => {
            let number = value.as_u64().ok_or_else(|| invalid_params(format!("{key}: expected an integer in 1..={MAX_CHART_PIXELS}")))?;
            if number == 0 || number > u64::from(MAX_CHART_PIXELS) {
                return Err(invalid_params(format!("{key}: expected an integer in 1..={MAX_CHART_PIXELS}")));
            }
            u32::try_from(number).map_err(|_| invalid_params(format!("{key}: expected an integer in 1..={MAX_CHART_PIXELS}")))
        }
        None => Ok(default),
    }
}

fn cmd_report_generate(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let request = report_request(engine, params)?;
    let format = report_format_param(params, "txt")?;
    let mission = engine.mission_snapshot();
    let windows = report_windows(engine, &mission, params, &request)?;
    let scenario = engine.require_scenario()?;
    let mut report = generate_report(scenario, &windows, &request, &|name, frame, minutes| mission.mission_state(name, frame, minutes))?;
    let gm_source = if request.kind == ReportKind::Orbit { mission.orbit_gm_bindings().remove(&request.target) } else { None };
    if let Some(binding) = gm_source.as_ref() {
        let satellite = scenario.satellite(&request.target)?;
        let OrbitSource::Elements(elements) = satellite.orbit_source else {
            return Err(invalid_params("missing element model"));
        };
        report.columns.extend(
            [
                "frame",
                "origin",
                "parent_body",
                "parent_state_source",
                "orbit_model",
                "element_epoch_tai_s",
                "perturbations",
                "dynamical_convention",
                "velocity_time_scale",
                "time_conversion_model",
                "gm_naif_id",
                "gm_variable",
                "gm_sha256",
                "gm_bits",
                "gm_value",
                "gm_unit",
                "gm_path",
                "gm_source_kind",
            ]
            .into_iter()
            .map(str::to_string),
        );
        for (index, row) in report.rows.iter_mut().enumerate() {
            let minutes = request.from_minutes + (request.to_minutes - request.from_minutes) * index as f64 / 10.0;
            let (_, host_source) =
                engine.element_host_state(satellite.body, scenario.epoch.checked_add(TimeSpan::from_seconds_f64(minutes * 60.0)?)?)?;
            row.extend([
                "ICRF".into(),
                "geocentric".into(),
                body_slug(satellite.body),
                host_source,
                "two-body".into(),
                elements.epoch_tai.to_string(),
                "none".into(),
                match binding.dynamical_convention {
                    DynamicalConvention::GeocentricTtScaled => "geocentricTtScaled",
                    DynamicalConvention::BarycentricTdbScaled => "barycentricTdbScaled",
                }
                .into(),
                "TAI".into(),
                match binding.dynamical_convention {
                    DynamicalConvention::GeocentricTtScaled => "TT-TAI fixed offset",
                    DynamicalConvention::BarycentricTdbScaled => "TDB-scaled elements unavailable",
                }
                .into(),
                binding.naif_id.to_string(),
                binding.variable.clone(),
                binding.sha256.clone(),
                binding.gm_bits.clone(),
                binding.validate()?.to_string(),
                "km**3/s**2".into(),
                binding.path.clone(),
                "user-supplied".into(),
            ]);
        }
    }
    let content = match format.as_str() {
        "csv" => to_csv(&report),
        _ => to_txt(&report),
    };
    let mut result = json!({
        "kind": report_kind_name(request.kind),
        "target": request.target,
        "format": format,
        "title": report.title,
        "columns": report.columns,
        "rows": report.rows,
        "count": report.rows.len(),
        "content": content,
    });
    if let Some(binding) = gm_source {
        result["gmSource"] = json!({"body":binding.naif_id,"path":binding.path,"sha256":binding.sha256,"variable":binding.variable,"gmBits":binding.gm_bits,"gm":binding.validate()?,"unit":"km**3/s**2","sourceKind":"user-supplied","dynamicalConvention":binding.dynamical_convention,"integrity":"content-matched"});
    }
    if params.get("path").is_some() {
        let path = report_path(params)?;
        let bytes = write_report_bytes(&path, content.as_bytes())?;
        result["path"] = json!(path.display().to_string());
        result["bytes"] = json!(bytes);
    }
    Ok(result)
}

fn cmd_report_chart(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let request = report_request(engine, params)?;
    let format = string_param(params, "format")?.to_ascii_lowercase();
    if !matches!(format.as_str(), "svg" | "png") {
        return Err(invalid_params("format: expected svg or png"));
    }
    let width = report_dimension(params, "width", 800)?;
    let height = report_dimension(params, "height", 500)?;
    let mission = engine.mission_snapshot();
    if request.kind == ReportKind::Orbit && mission.orbit_gm_bindings().contains_key(&request.target) {
        return Err(invalid_params("element chart export unavailable: the chart format does not yet preserve GM provenance"));
    }
    let windows = report_windows(engine, &mission, params, &request)?;
    let scenario = engine.require_scenario()?;
    let report = generate_report(scenario, &windows, &request, &|name, frame, minutes| mission.mission_state(name, frame, minutes))?;
    let path = report_path(params)?;
    let bytes = match format.as_str() {
        "svg" => chart_svg(&report, width, height).into_bytes(),
        _ => chart_png(&report, width, height)?,
    };
    let bytes = write_report_bytes(&path, &bytes)?;
    Ok(json!({
        "kind": report_kind_name(request.kind),
        "format": format,
        "path": path.display().to_string(),
        "bytes": bytes,
        "width": width,
        "height": height,
        "title": report.title,
        "count": report.rows.len(),
    }))
}

const MAX_KERNEL_BYTES: u64 = 4_294_967_296;
const MAX_TEXT_KERNEL_BYTES: u64 = 16 * 1024 * 1024;
const MAX_BINARY_KERNEL_MEMORY_BYTES: u64 = 32 * 1024 * 1024;
const MAX_LOADED_KERNELS: usize = 64;
// This is a conservative accounting budget, not a measurement of allocator use.
// Parsing overhead, platform allocations and other crates may consume more memory.
const MAX_KERNEL_RESIDENT_WEIGHT: u64 = 256 * 1024 * 1024;

fn kernel_resident_weight(kernel: &LoadedKernel) -> Result<u64, EngineError> {
    let payload = match &kernel.data {
        KernelData::Spk(spk) => {
            let summaries = u64::try_from(spk.segments().len()).map_err(|_| invalid_params("kernel accounting overflow"))?;
            // Charge the maximum 4 GiB SPK block index irrespective of mutable file metadata.
            summaries
                .checked_mul(2 * std::mem::size_of::<stkcraft_ephem::spice::SpkSegment>() as u64)
                .and_then(|summary| (2u64 * 1024 * 1024).checked_add(summary))
        }
        KernelData::BinaryPck(_) | KernelData::Ck(_) => kernel.bytes.checked_mul(2),
        KernelData::TextPck { .. } | KernelData::Lsk(_) | KernelData::Fk(_) | KernelData::Meta(_) => kernel.bytes.checked_mul(8),
    }
    .ok_or_else(|| invalid_params("kernel accounting overflow"))?;
    payload.checked_add(4096).ok_or_else(|| invalid_params("kernel accounting overflow"))
}

fn check_kernel_capacity(existing: &[LoadedKernel], candidate: &LoadedKernel) -> Result<(), EngineError> {
    if existing.len() >= MAX_LOADED_KERNELS {
        return Err(invalid_params("loaded kernel count limit exceeded"));
    }
    let mut total = kernel_resident_weight(candidate)?;
    for kernel in existing {
        total = total.checked_add(kernel_resident_weight(kernel)?).ok_or_else(|| invalid_params("kernel accounting overflow"))?;
    }
    if total > MAX_KERNEL_RESIDENT_WEIGHT {
        return Err(invalid_params("loaded kernel memory budget exceeded"));
    }
    Ok(())
}

enum KernelData {
    Spk(Spk),
    BinaryPck(BinaryPck),
    TextPck { parsed: TextPck, names: BTreeSet<String> },
    Ck(Ck),
    Lsk(Lsk),
    Fk(()),
    Meta(MetaKernel),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KernelLoadOrigin {
    Manual,
    Managed,
}

struct LoadedKernel {
    origin: KernelLoadOrigin,
    path: PathBuf,
    bytes: u64,
    text_sha256: Option<String>,
    data: KernelData,
}

/// A bounded, hash-verified file-backed SPK prepared without locking an engine.
pub struct VerifiedSpk {
    path: PathBuf,
    bytes: u64,
    sha256: String,
    spk: Spk,
}

/// A single manual kernel.load operation, tied to its originating engine and kernel set.
pub struct ManualSpkLoad {
    identity: Arc<()>,
    generation: usize,
    path: PathBuf,
    sha256: String,
}

/// A file-backed SPK verified on a worker, ready for the original command transaction.
pub struct PreparedManualSpk {
    ticket: ManualSpkLoad,
    verified: VerifiedSpk,
}

impl ManualSpkLoad {
    /// Hash and parse off the engine lock, retaining the verified open file handle.
    pub fn prepare(self) -> Result<PreparedManualSpk, EngineError> {
        let verified = Engine::prepare_verified_spk(&self.path, &self.sha256)?;
        Ok(PreparedManualSpk { ticket: self, verified })
    }
}

impl LoadedKernel {
    fn kind(&self) -> &'static str {
        match self.data {
            KernelData::Spk(_) => "spk",
            KernelData::BinaryPck(_) | KernelData::TextPck { .. } => "pck",
            KernelData::Ck(_) => "ck",
            KernelData::Lsk(_) => "lsk",
            KernelData::Fk(_) => "fk",
            KernelData::Meta(_) => "meta",
        }
    }
}

fn parse_kernel_bytes(bytes: Vec<u8>) -> Result<KernelData, EngineError> {
    if bytes.starts_with(b"DAF/SPK ") {
        return Err(invalid_params("SPK requires a verified file-backed source"));
    }
    if bytes.starts_with(b"DAF/PCK ") {
        return Ok(KernelData::BinaryPck(BinaryPck::parse(bytes)?));
    }
    if bytes.starts_with(b"DAF/CK  ") {
        return Ok(KernelData::Ck(Ck::parse(bytes)?));
    }
    let text = String::from_utf8(bytes).map_err(|_| SpiceError::Malformed("kernel is neither a DAF binary nor UTF-8 text"))?;
    let head = text.chars().take(8192).collect::<String>().to_ascii_uppercase();
    if head.contains("KPL/MK") {
        return Ok(KernelData::Meta(MetaKernel::parse(&text)?));
    }
    if head.contains("KPL/LSK") {
        return Ok(KernelData::Lsk(Lsk::parse(&text)?));
    }
    if head.contains("KPL/FK") {
        Fk::parse(&text)?;
        return Ok(KernelData::Fk(()));
    }
    if head.contains("KPL/PCK") {
        let mut active = false;
        let mut names = BTreeSet::new();
        for line in text.lines().map(str::trim) {
            if line.eq_ignore_ascii_case("\\begindata") {
                active = true;
                continue;
            }
            if line.eq_ignore_ascii_case("\\begintext") {
                active = false;
                continue;
            }
            if !active {
                continue;
            }
            if let Some((name, _)) = line.split_once('=') {
                let name = name.trim();
                if name.ends_with('+') {
                    return Err(SpiceError::Unsupported("incremental PCK assignment requires a combined kernel pool").into());
                }
                names.insert(name.to_string());
            }
        }
        return Ok(KernelData::TextPck { parsed: TextPck::parse(&text)?, names });
    }
    Err(SpiceError::Unsupported("kernel type is not recognised").into())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KernelExpectation {
    Any,
    Spk,
    NonSpk,
}

fn read_kernel_file(path: &Path, expected: KernelExpectation, sha256: Option<&str>) -> Result<LoadedKernel, EngineError> {
    let mut file = std::fs::File::open(path).map_err(|error| SpiceError::Io(error.to_string()))?;
    let metadata = file.metadata().map_err(|error| SpiceError::Io(error.to_string()))?;
    if !metadata.is_file() {
        return Err(invalid_params("path: kernel must be a regular file"));
    }
    let mut header = [0u8; 8];
    let mut read_total = 0usize;
    while read_total < header.len() {
        let read = file.read(&mut header[read_total..]).map_err(|error| SpiceError::Io(error.to_string()))?;
        if read == 0 {
            break;
        }
        read_total += read;
    }
    let is_spk = read_total == header.len() && &header == b"DAF/SPK ";
    if is_spk {
        if expected == KernelExpectation::NonSpk {
            return Err(invalid_params("SPK requires an explicit SHA-256"));
        }
        let expected_sha = sha256.ok_or_else(|| invalid_params("SPK requires an explicit SHA-256"))?;
        if metadata.len() > MAX_KERNEL_BYTES {
            return Err(invalid_params("SPK exceeds size limit"));
        }
        let spk = Spk::from_verified_file(file, expected_sha)?;
        let hash = spk.verified_sha256().ok_or_else(|| invalid_params("SPK verification identity unavailable"))?.to_string();
        let verified_bytes = spk.byte_len();
        return Ok(LoadedKernel {
            origin: KernelLoadOrigin::Manual,
            path: path.to_path_buf(),
            bytes: verified_bytes,
            text_sha256: Some(hash),
            data: KernelData::Spk(spk),
        });
    }
    if expected == KernelExpectation::Spk {
        return Err(invalid_params("expected SPK file, but content is not SPK"));
    }
    let binary = header.starts_with(b"DAF/");
    let limit = if binary { MAX_BINARY_KERNEL_MEMORY_BYTES } else { MAX_TEXT_KERNEL_BYTES };
    if metadata.len() > limit {
        return Err(invalid_params(format!("kernel exceeds memory limit of {limit} bytes")));
    }
    file.rewind().map_err(|error| SpiceError::Io(error.to_string()))?;
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes).map_err(|error| SpiceError::Io(error.to_string()))?;
    if bytes.len() as u64 > limit {
        return Err(invalid_params("kernel exceeds memory limit"));
    }
    let size = bytes.len() as u64;
    let text_sha256 = (!binary).then(|| format!("{:x}", Sha256::digest(&bytes)));
    let data = parse_kernel_bytes(bytes)?;
    if matches!(data, KernelData::Lsk(_)) && sha256.is_none() {
        return Err(invalid_params("LSK requires an explicit SHA-256"));
    }
    if let Some(expected) = sha256 {
        if !text_sha256.as_ref().is_some_and(|actual| actual.eq_ignore_ascii_case(expected)) {
            return Err(SpiceError::Integrity("text kernel SHA-256 mismatch").into());
        }
    }
    Ok(LoadedKernel { origin: KernelLoadOrigin::Manual, path: path.to_path_buf(), bytes: size, text_sha256, data })
}

struct GmPckFile {
    sha256: String,
    parsed: TextPck,
    names: BTreeSet<String>,
}

fn read_gm_pck(path: &Path) -> Result<GmPckFile, EngineError> {
    stkcraft_scenario::validate_scenario_path(path)?;
    let file = std::fs::File::open(path).map_err(|error| invalid_params(format!("PCK unavailable {}: {error}", path.display())))?;
    let metadata = file.metadata().map_err(|error| invalid_params(format!("PCK metadata: {error}")))?;
    if !metadata.is_file() || metadata.len() > MAX_TEXT_KERNEL_BYTES {
        return Err(invalid_params("PCK must be a regular text file no larger than 16 MiB"));
    }
    let mut bytes = Vec::new();
    file.take(MAX_TEXT_KERNEL_BYTES + 1).read_to_end(&mut bytes).map_err(|error| invalid_params(format!("PCK read: {error}")))?;
    if bytes.len() as u64 > MAX_TEXT_KERNEL_BYTES {
        return Err(invalid_params("PCK exceeds 16 MiB"));
    }
    let sha256 = format!("{:x}", Sha256::digest(&bytes));
    let KernelData::TextPck { parsed, names } = parse_kernel_bytes(bytes)? else {
        return Err(invalid_params("expected a text PCK"));
    };
    Ok(GmPckFile { sha256, parsed, names })
}

fn gm_from_pck(file: &GmPckFile, id: i32) -> Result<f64, EngineError> {
    let variable = format!("BODY{id}_GM");
    if !file.names.contains(&variable) {
        return Err(invalid_params(format!("PCK missing {variable}")));
    }
    let values = file.parsed.array(&variable).ok_or_else(|| invalid_params(format!("{variable}: expected numeric GM")))?;
    let [gm] = values else { return Err(invalid_params(format!("{variable}: expected one value"))) };
    if !gm.is_finite() || *gm <= 0.0 {
        return Err(invalid_params(format!("{variable}: expected finite positive GM")));
    }
    Ok(*gm)
}

fn read_pck_gm(path: &Path, id: i32) -> Result<(String, f64), EngineError> {
    let file = read_gm_pck(path)?;
    Ok((file.sha256.clone(), gm_from_pck(&file, id)?))
}

fn verify_gm_snapshot(scenario: &Scenario) -> HashMap<i32, (GmBinding, Result<f64, String>)> {
    verify_gm_bindings(&scenario.gm_bindings)
}

fn verify_gm_bindings(bindings: &[GmBinding]) -> HashMap<i32, (GmBinding, Result<f64, String>)> {
    let mut files: HashMap<&str, Result<GmPckFile, String>> = HashMap::new();
    let mut results = HashMap::new();
    if bindings.len() > 32 {
        return results;
    }
    for binding in bindings.iter().take(32) {
        if results.contains_key(&binding.naif_id) {
            return HashMap::new();
        }
        if !files.contains_key(binding.path.as_str()) && files.len() >= 4 {
            results.insert(binding.naif_id, (binding.clone(), Err("too many PCK files".into())));
            continue;
        }
        let file = files.entry(binding.path.as_str()).or_insert_with(|| read_gm_pck(Path::new(&binding.path)).map_err(|error| error.to_string()));
        let value = match file {
            Ok(file) => binding.validate().map_err(|error| error.to_string()).and_then(|expected| {
                if !file.sha256.eq_ignore_ascii_case(&binding.sha256) {
                    return Err(format!("PCK SHA-256 mismatch for {}", binding.variable));
                }
                let gm = gm_from_pck(file, binding.naif_id).map_err(|error| error.to_string())?;
                if gm.to_bits() != expected.to_bits() {
                    return Err(format!("PCK GM mismatch for {}", binding.variable));
                }
                Ok(gm)
            }),
            Err(error) => Err(error.clone()),
        };
        results.insert(binding.naif_id, (binding.clone(), value));
    }
    results
}

fn cmd_kernel_bind_gm(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    engine.require_scenario()?;
    let id = kernel_integer(params, &["body"])?;
    let convention = dynamical_convention(params, "dynamicalConvention")?;
    if convention == DynamicalConvention::GeocentricTtScaled && id != BodyId::Earth.naif_id() {
        return Err(invalid_params("geocentricTtScaled is supported only for Earth"));
    }
    let path = PathBuf::from(string_param(params, "path")?);
    let path = std::fs::canonicalize(&path).map_err(|error| invalid_params(format!("PCK path: {error}")))?;
    let path_text = path.to_str().ok_or_else(|| invalid_params("PCK path is not Unicode"))?.to_string();
    let (sha256, gm) = read_pck_gm(&path, id)?;
    let expected = string_param(params, "sha256")?;
    if expected.len() != 64 || !expected.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(invalid_params("sha256: expected a 64-digit hexadecimal string"));
    }
    if !sha256.eq_ignore_ascii_case(expected) {
        return Err(invalid_params("PCK SHA-256 does not match requested identity"));
    }
    let binding = GmBinding {
        naif_id: id,
        path: path_text,
        sha256,
        variable: format!("BODY{id}_GM"),
        gm_bits: format!("{:016x}", gm.to_bits()),
        source_kind: "user-supplied".into(),
        dynamical_convention: convention,
    };
    binding.validate()?;
    engine.require_scenario_mut()?.set_gm_binding(binding.clone())?;
    engine.verified_gm.insert(id, (binding.clone(), Ok(gm)));
    Ok(
        json!({"body":id,"variable":binding.variable,"path":binding.path,"sha256":binding.sha256,"gm":gm,"gmBits":binding.gm_bits,"unit":"km**3/s**2","sourceKind":"user-supplied","dynamicalConvention":convention,"integrity":"content-matched"}),
    )
}

impl Engine {
    /// Start the existing kernel.load command without doing file I/O under the engine lock.
    pub fn begin_manual_spk_load(&self, path: &Path, sha256: &str) -> Result<ManualSpkLoad, EngineError> {
        stkcraft_scenario::validate_scenario_path(path)?;
        if sha256.len() != 64 || !sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(invalid_params("SPK SHA-256 must contain exactly 64 hexadecimal digits"));
        }
        Ok(ManualSpkLoad {
            identity: Arc::clone(&self.kernel_load_identity),
            generation: self.kernel_generation(),
            path: path.to_path_buf(),
            sha256: sha256.to_string(),
        })
    }

    /// Finish through the registered kernel.load command. The private slot is one-shot.
    pub fn finish_manual_spk_load(&mut self, prepared: PreparedManualSpk) -> Result<Value, EngineError> {
        if !Arc::ptr_eq(&self.kernel_load_identity, &prepared.ticket.identity) {
            return Err(invalid_params("SPK preparation belongs to a different engine"));
        }
        if self.kernel_generation() != prepared.ticket.generation {
            return Err(EngineError::StaleKernelLoad);
        }
        if self.prepared_manual_spk.is_some() {
            return Err(invalid_params("another prepared SPK command is already pending"));
        }
        self.prepared_manual_spk = Some(prepared);
        let result = self.execute("kernel.load", &json!({"__preparedManualSpk": true}));
        self.prepared_manual_spk = None;
        result
    }

    /// Verify and parse the same open file. The file remains external and file-backed.
    pub fn prepare_verified_spk(path: &Path, expected: &str) -> Result<VerifiedSpk, EngineError> {
        if expected.len() != 64 || !expected.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(invalid_params("SPK SHA-256 must contain exactly 64 hexadecimal digits"));
        }
        let path = path.canonicalize().map_err(|error| SpiceError::Io(error.to_string()))?;
        let file = std::fs::File::open(&path).map_err(|error| SpiceError::Io(error.to_string()))?;
        let metadata = file.metadata().map_err(|error| SpiceError::Io(error.to_string()))?;
        if !metadata.is_file() || metadata.len() > MAX_KERNEL_BYTES {
            return Err(invalid_params("SPK is not a regular file or exceeds the size limit"));
        }
        let spk = Spk::from_verified_file(file, expected)?;
        let sha256 = spk.verified_sha256().ok_or_else(|| invalid_params("SPK verification identity unavailable"))?.to_string();
        let bytes = spk.byte_len();
        Ok(VerifiedSpk { path, bytes, sha256, spk })
    }

    /// Install a prepared kernel once; a duplicate is not silently re-prioritized.
    pub fn install_verified_spk(&mut self, prepared: VerifiedSpk) -> Result<(), EngineError> {
        for kernel in &self.kernels {
            if kernel.path == prepared.path {
                return Err(invalid_params("kernel already loaded; existing priority and provenance retained"));
            }
        }
        let candidate = LoadedKernel {
            origin: KernelLoadOrigin::Managed,
            path: prepared.path,
            bytes: prepared.bytes,
            text_sha256: Some(prepared.sha256),
            data: KernelData::Spk(prepared.spk),
        };
        check_kernel_capacity(&self.kernels, &candidate)?;
        let insert_at = self
            .kernels
            .iter()
            .position(|kernel| kernel.origin == KernelLoadOrigin::Manual || kernel.path > candidate.path)
            .unwrap_or(self.kernels.len());
        self.kernels.insert(insert_at, candidate);
        Ok(())
    }

    /// Load a small, externally stored LSK only after checking its pinned bytes and UTC policy.
    pub fn install_verified_lsk(&mut self, path: &Path, expected_sha256: &str) -> Result<(), EngineError> {
        if expected_sha256.len() != 64 || !expected_sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(invalid_params("invalid LSK SHA-256"));
        }
        let path = path.canonicalize().map_err(|error| SpiceError::Io(error.to_string()))?;
        if self.kernels.iter().any(|kernel| kernel.path == path) {
            return Err(invalid_params("kernel already loaded"));
        }
        let mut candidate = read_kernel_file(&path, KernelExpectation::NonSpk, Some(expected_sha256))?;
        if candidate.bytes > 1024 * 1024 {
            return Err(invalid_params("LSK exceeds managed size limit"));
        }
        if !candidate.text_sha256.as_ref().is_some_and(|actual| actual.eq_ignore_ascii_case(expected_sha256)) {
            return Err(SpiceError::Integrity("LSK SHA-256 mismatch").into());
        }
        let KernelData::Lsk(lsk) = &candidate.data else {
            return Err(invalid_params("expected LSK kernel"));
        };
        if !lsk.matches_utc_policy() {
            return Err(invalid_params("LSK leap table differs from the active UTC policy"));
        }
        lsk.time_model()?;
        candidate.origin = KernelLoadOrigin::Managed;
        check_kernel_capacity(&self.kernels, &candidate)?;
        let insert_at = self
            .kernels
            .iter()
            .position(|kernel| kernel.origin == KernelLoadOrigin::Manual || kernel.path > candidate.path)
            .unwrap_or(self.kernels.len());
        self.kernels.insert(insert_at, candidate);
        Ok(())
    }

    /// Resolve PCK constants independently by variable, preserving their source.
    pub fn body_constants(&self, naif_id: i32) -> Result<BodyConstants, EngineError> {
        let radii_name = format!("BODY{naif_id}_RADII");
        let gm_name = format!("BODY{naif_id}_GM");
        let mut result = BodyConstants::default();
        for kernel in self.kernels.iter().rev() {
            let KernelData::TextPck { parsed, names } = &kernel.data else { continue };
            let source = || -> Result<KernelConstantSource, EngineError> {
                let sha256 = kernel.text_sha256.clone().ok_or_else(|| invalid_params("PCK SHA-256 is unavailable"))?;
                Ok(KernelConstantSource { path: kernel.path.clone(), sha256 })
            };
            if result.radii.is_none() && names.contains(&radii_name) {
                let values = parsed.array(&radii_name).ok_or_else(|| invalid_params(format!("{radii_name}: expected numeric radii")))?;
                let [a, b, c] = values else {
                    return Err(invalid_params(format!("{radii_name}: expected exactly three radii")));
                };
                if ![a, b, c].iter().all(|value| value.is_finite() && **value > 0.0) {
                    return Err(invalid_params(format!("{radii_name}: radii must be finite and positive")));
                }
                result.radii = Some(SourcedRadii { radii_km: [*a, *b, *c], source: source()? });
            }
            if result.gm.is_none() && names.contains(&gm_name) {
                let values = parsed.array(&gm_name).ok_or_else(|| invalid_params(format!("{gm_name}: expected numeric GM")))?;
                let [gm] = values else {
                    return Err(invalid_params(format!("{gm_name}: expected exactly one value")));
                };
                if !gm.is_finite() || *gm <= 0.0 {
                    return Err(invalid_params(format!("{gm_name}: GM must be finite and positive")));
                }
                result.gm = Some(SourcedGm { gm_km3_s2: *gm, source: source()? });
            }
            if result.radii.is_some() && result.gm.is_some() {
                break;
            }
        }
        Ok(result)
    }

    fn insert_kernel(&mut self, path: &Path, expected: KernelExpectation, sha256: Option<&str>) -> Result<&'static str, EngineError> {
        let path = path.canonicalize().map_err(|error| SpiceError::Io(error.to_string()))?;
        if self.kernels.iter().any(|kernel| kernel.path == path) {
            return Err(invalid_params("kernel already loaded; existing priority and provenance retained"));
        }
        if self.kernels.len() >= MAX_LOADED_KERNELS {
            return Err(invalid_params("loaded kernel count limit exceeded"));
        }
        let loaded = read_kernel_file(&path, expected, sha256)?;
        self.commit_manual_kernel(loaded)
    }

    fn commit_manual_kernel(&mut self, loaded: LoadedKernel) -> Result<&'static str, EngineError> {
        if self.kernels.iter().any(|kernel| kernel.path == loaded.path) {
            return Err(invalid_params("kernel already loaded; existing priority and provenance retained"));
        }
        check_kernel_capacity(&self.kernels, &loaded)?;
        let kind = loaded.kind();
        self.kernels.push(loaded);
        Ok(kind)
    }
}

fn kernel_integer(params: &Value, keys: &[&str]) -> Result<i32, EngineError> {
    let value = required_number(params, keys)?;
    if !value.is_finite() || value.fract() != 0.0 || value < f64::from(i32::MIN) || value > f64::from(i32::MAX) {
        return Err(invalid_params(format!("{}: expected an integer", keys.first().copied().unwrap_or("value"))));
    }
    Ok(value as i32)
}

fn optional_kernel_integer(params: &Value, key: &str) -> Result<Option<i32>, EngineError> {
    match params.get(key) {
        Some(value) => {
            let number = value.as_f64().ok_or_else(|| invalid_params(format!("{key}: expected an integer")))?;
            if !number.is_finite() || number.fract() != 0.0 || number < f64::from(i32::MIN) || number > f64::from(i32::MAX) {
                return Err(invalid_params(format!("{key}: expected an integer")));
            }
            Ok(Some(number as i32))
        }
        None => Ok(None),
    }
}

fn cmd_kernel_load(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    if params.get("__preparedManualSpk").is_some() {
        let prepared = engine.prepared_manual_spk.take().ok_or_else(|| invalid_params("prepared SPK is unavailable"))?;
        if !Arc::ptr_eq(&engine.kernel_load_identity, &prepared.ticket.identity) {
            return Err(invalid_params("SPK preparation belongs to a different engine"));
        }
        if engine.kernel_generation() != prepared.ticket.generation {
            return Err(EngineError::StaleKernelLoad);
        }
        let path = prepared.ticket.path;
        let hash = prepared.ticket.sha256;
        let verified = prepared.verified;
        let loaded = LoadedKernel {
            origin: KernelLoadOrigin::Manual,
            path: verified.path,
            bytes: verified.bytes,
            text_sha256: Some(verified.sha256),
            data: KernelData::Spk(verified.spk),
        };
        let kind = engine.commit_manual_kernel(loaded)?;
        return Ok(kernel_load_result(&path, kind, engine.kernels.len(), Some(&hash)));
    }
    let path = PathBuf::from(string_param(params, "path")?);
    stkcraft_scenario::validate_scenario_path(&path)?;
    let expected = match params.get("expectedKind") {
        None => KernelExpectation::Any,
        Some(Value::String(value)) if value == "spk" => KernelExpectation::Spk,
        Some(Value::String(value)) if value == "non-spk" => KernelExpectation::NonSpk,
        Some(_) => return Err(invalid_params("expectedKind: expected spk or non-spk")),
    };
    let sha256 = match params.get("sha256") {
        None => None,
        Some(Value::String(value)) if value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit()) => Some(value.as_str()),
        Some(_) => return Err(invalid_params("sha256: expected a 64-digit hexadecimal string")),
    };
    let kind = engine.insert_kernel(&path, expected, sha256)?;
    Ok(kernel_load_result(&path, kind, engine.kernels.len(), sha256))
}

fn kernel_load_result(path: &Path, kind: &str, count: usize, sha256: Option<&str>) -> Value {
    let mut result = json!({"path": path.display().to_string(), "kind": kind, "count": count});
    if kind == "meta" {
        result["mode"] = json!("metadata-only");
        result["childrenLoaded"] = json!(false);
    }
    if sha256.is_some() {
        result["sha256"] = json!(sha256);
        result["integrity"] = json!("content-matched");
        result["sourceKind"] = json!("user-supplied");
    }
    result
}

fn kernel_segments(kernel: &LoadedKernel) -> Value {
    match &kernel.data {
        KernelData::Spk(spk) => Value::Array(
            spk.segments()
                .iter()
                .map(|segment| {
                    json!({
                        "target": segment.target,
                        "center": segment.center,
                        "frame": segment.frame,
                        "dataType": segment.data_type,
                        "startEt": segment.start_et,
                        "stopEt": segment.stop_et,
                    })
                })
                .collect(),
        ),
        KernelData::BinaryPck(pck) => Value::Array(
            pck.segments()
                .iter()
                .map(|segment| {
                    json!({
                        "body": segment.body,
                        "frame": segment.frame,
                        "dataType": segment.data_type,
                        "startEt": segment.start_et,
                        "stopEt": segment.stop_et,
                    })
                })
                .collect(),
        ),
        KernelData::Ck(ck) => Value::Array(
            ck.segments()
                .iter()
                .map(|segment| {
                    json!({
                        "instrument": segment.instrument,
                        "frame": segment.frame,
                        "dataType": segment.data_type,
                        "startEt": segment.start_et,
                        "stopEt": segment.stop_et,
                    })
                })
                .collect(),
        ),
        KernelData::TextPck { .. } | KernelData::Lsk(_) | KernelData::Fk(_) | KernelData::Meta(_) => Value::Array(Vec::new()),
    }
}

fn kernel_json(kernel: &LoadedKernel) -> Value {
    let mut entry = json!({
        "path": kernel.path.display().to_string(),
        "kind": kernel.kind(),
        "loadOrigin": match kernel.origin { KernelLoadOrigin::Manual => "user-supplied", KernelLoadOrigin::Managed => "managed-catalog" },
        "bytes": kernel.bytes,
        "segments": kernel_segments(kernel),
    });
    if let Some(sha256) = &kernel.text_sha256 {
        entry["sha256"] = json!(sha256);
    }
    if let KernelData::Meta(meta) = &kernel.data {
        let base = kernel.path.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
        entry["kernelPaths"] = json!(meta.kernel_paths);
        entry["resolved"] = json!(meta.resolve(base).iter().map(|path| path.display().to_string()).collect::<Vec<_>>());
    }
    entry
}

fn cmd_kernel_list(engine: &mut Engine, _params: &Value) -> Result<Value, EngineError> {
    let kernels = engine.kernels.iter().map(kernel_json).collect::<Vec<_>>();
    Ok(json!({"count": kernels.len(), "kernels": kernels}))
}

fn cmd_kernel_constants(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let body = kernel_integer(params, &["body"])?;
    let constants = engine.body_constants(body)?;
    Ok(json!({
        "body": body,
        "radii": constants.radii.map(|item| json!({
            "value": item.radii_km, "unit": "km", "source": {"path": item.source.path, "sha256": item.source.sha256}
        })),
        "gm": constants.gm.map(|item| json!({
            "value": item.gm_km3_s2, "unit": "km**3/s**2", "source": {"path": item.source.path, "sha256": item.source.sha256}
        }))
    }))
}

fn spk_source_metadata(loaded: &[(&LoadedKernel, &Spk)], indices: &[usize]) -> Result<Vec<Value>, EngineError> {
    indices.iter().map(|index| {
        let (kernel, spk) = loaded.get(*index).ok_or_else(|| invalid_params("invalid SPK source index"))?;
        let sha256 = spk.verified_sha256().ok_or_else(|| invalid_params("SPK source is not verified"))?;
        Ok(json!({"path":kernel.path,"sha256":sha256,"loadOrigin":match kernel.origin { KernelLoadOrigin::Manual => "user-supplied", KernelLoadOrigin::Managed => "managed-catalog" }}))
    }).collect()
}

fn cmd_kernel_state(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let target = kernel_integer(params, &["target"])?;
    let center = match params.get("center") {
        Some(_) => kernel_integer(params, &["center"])?,
        None => 0,
    };
    let et = required_number(params, &["et"])?;
    if !et.is_finite() {
        return Err(invalid_params("et: expected a finite number"));
    }
    let loaded: Vec<(&LoadedKernel, &Spk)> = engine
        .kernels
        .iter()
        .filter_map(|kernel| match &kernel.data {
            KernelData::Spk(spk) => Some((kernel, spk)),
            _ => None,
        })
        .collect();
    if loaded.is_empty() {
        return Err(invalid_params("no SPK kernel loaded"));
    }
    let spks: Vec<&Spk> = loaded.iter().map(|(_, spk)| *spk).collect();
    let (state, sources) = SpkSet::new(&spks).state_between_with_sources(target, center, et).map_err(|error| match error {
        SpiceError::NoSegment { .. } => {
            invalid_params(format!("no SPK state for target {target} and center {center} at et {et}; data may be outside coverage"))
        }
        other => other.into(),
    })?;
    let source_data = spk_source_metadata(&loaded, &sources)?;
    Ok(json!({
        "target": target, "center": center, "et": et, "frame": state.frame,
        "x": state.position_km.x, "y": state.position_km.y, "z": state.position_km.z,
        "vx": state.velocity_km_s.x, "vy": state.velocity_km_s.y, "vz": state.velocity_km_s.z,
        "unit": "km", "velocityUnit": "km/s", "velocityTimeScale":"TDB", "coordinateConvention":"unverified", "kernels": source_data,
    }))
}

fn cmd_kernel_bodies(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    // A hostile kernel can contain many segments; bound the response and file reads.
    const MAX_LISTED_SEGMENTS: usize = 10_000;
    let et = match params.get("et") {
        Some(value) => {
            let number = value.as_f64().ok_or_else(|| invalid_params("et: expected a finite number"))?;
            if !number.is_finite() {
                return Err(invalid_params("et: expected a finite number"));
            }
            Some(number)
        }
        None => None,
    };
    let mut has_spk = false;
    let mut bodies = Vec::new();
    for kernel in &engine.kernels {
        let KernelData::Spk(spk) = &kernel.data else {
            continue;
        };
        has_spk = true;
        for (segment_index, segment) in spk.segments().iter().enumerate() {
            let sample_et = match et {
                Some(value) => {
                    if value < segment.start_et || value > segment.stop_et {
                        continue;
                    }
                    value
                }
                None => (segment.start_et + segment.stop_et) * 0.5,
            };
            if bodies.len() >= MAX_LISTED_SEGMENTS {
                return Err(invalid_params("SPK segment listing limit exceeded"));
            }
            let state = spk.segment_state(segment_index, sample_et)?;
            let sha256 = spk.verified_sha256().ok_or_else(|| invalid_params("SPK source is not verified"))?;
            bodies.push(json!({
                "target": segment.target,
                "center": segment.center,
                "frame": segment.frame,
                "dataType": segment.data_type,
                "startEt": segment.start_et,
                "stopEt": segment.stop_et,
                "et": sample_et,
                "x": state.position_km.x,
                "y": state.position_km.y,
                "z": state.position_km.z,
                "vx": state.velocity_km_s.x,
                "vy": state.velocity_km_s.y,
                "vz": state.velocity_km_s.z,
                "unit": "km",
                "velocityUnit": "km/s",
                "velocityTimeScale": "TDB",
                "kernel": kernel.path.display().to_string(),
                "sha256": sha256,
                "sourceKind": match kernel.origin { KernelLoadOrigin::Manual => "user-supplied", KernelLoadOrigin::Managed => "managed-catalog" },
                "coordinateConvention": "unverified",
            }));
        }
    }
    if !has_spk {
        return Err(invalid_params("no SPK kernel loaded"));
    }
    if bodies.is_empty() {
        return match et {
            Some(value) => Err(invalid_params(format!("et {value} is outside every loaded SPK segment"))),
            None => Err(invalid_params("no SPK segments are available")),
        };
    }
    Ok(json!({"count": bodies.len(), "et": et, "bodies": bodies}))
}
const MAX_TRAJECTORY_SAMPLES: usize = 10_000;

fn trajectory_coverage(engine: &Engine, target: i32, center: i32) -> (bool, bool, f64, f64) {
    let mut has_spk = false;
    let mut has_match = false;
    let mut start = f64::INFINITY;
    let mut stop = f64::NEG_INFINITY;
    for kernel in &engine.kernels {
        let KernelData::Spk(spk) = &kernel.data else {
            continue;
        };
        has_spk = true;
        for segment in spk.segments() {
            if segment.target != target || segment.center != center {
                continue;
            }
            has_match = true;
            start = start.min(segment.start_et);
            stop = stop.max(segment.stop_et);
        }
    }
    (has_spk, has_match, start, stop)
}

fn cmd_kernel_trajectory(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let target = kernel_integer(params, &["target"])?;
    let center = match params.get("center") {
        Some(_) => kernel_integer(params, &["center"])?,
        None => 0,
    };
    let (has_spk, has_match, coverage_start, coverage_stop) = trajectory_coverage(engine, target, center);
    if !has_spk {
        return Err(invalid_params("no SPK kernel loaded"));
    }
    if !has_match && (params.get("startEt").is_none() || params.get("stopEt").is_none()) {
        return Err(invalid_params("composed SPK trajectories require explicit startEt and stopEt"));
    }
    let start_et = match params.get("startEt") {
        Some(value) => value.as_f64().ok_or_else(|| invalid_params("startEt: expected a finite number"))?,
        None if engine.scenario.is_some() => {
            let current_et = engine.spice_et(engine.current_epoch()?)?;
            if current_et < coverage_start || current_et > coverage_stop {
                return Err(invalid_params("scenario epoch is outside SPK coverage; supply startEt explicitly"));
            }
            current_et
        }
        None => coverage_start,
    };
    let stop_et = match params.get("stopEt") {
        Some(value) => value.as_f64().ok_or_else(|| invalid_params("stopEt: expected a finite number"))?,
        None => coverage_stop,
    };
    let step_seconds = match params.get("stepSeconds").or_else(|| params.get("step")) {
        Some(value) => value.as_f64().ok_or_else(|| invalid_params("stepSeconds: expected a positive number"))?,
        None => 60.0,
    };
    if !start_et.is_finite() || !stop_et.is_finite() || !step_seconds.is_finite() {
        return Err(invalid_params("startEt/stopEt/stepSeconds: expected finite numbers"));
    }
    if stop_et < start_et {
        return Err(invalid_params("stopEt: expected a value at or after startEt"));
    }
    if step_seconds <= 0.0 {
        return Err(invalid_params("stepSeconds: expected a positive number"));
    }
    let raw_samples = ((stop_et - start_et) / step_seconds).floor() + 1.0;
    if !raw_samples.is_finite() || raw_samples < 1.0 {
        return Err(invalid_params("startEt/stopEt/stepSeconds: invalid sampling range"));
    }
    let sample_count = usize::try_from(raw_samples as u64).map_err(|_| invalid_params("trajectory sample count is too large"))?;
    if sample_count > MAX_TRAJECTORY_SAMPLES {
        return Err(invalid_params(format!("trajectory would need {sample_count} samples (limit {MAX_TRAJECTORY_SAMPLES})")));
    }
    let mut samples = Vec::with_capacity(sample_count);
    let loaded: Vec<(&LoadedKernel, &Spk)> = engine
        .kernels
        .iter()
        .filter_map(|kernel| match &kernel.data {
            KernelData::Spk(spk) => Some((kernel, spk)),
            _ => None,
        })
        .collect();
    let spks: Vec<&Spk> = loaded.iter().map(|(_, spk)| *spk).collect();
    let set = SpkSet::new(&spks);
    let mut frame = 0i32;
    let mut names: Vec<String> = Vec::new();
    for index in 0..sample_count {
        let et = start_et + index as f64 * step_seconds;
        let (state, sources) = set.state_between_with_sources(target, center, et).map_err(|error| match error {
            SpiceError::NoSegment { .. } => invalid_params(format!("et {et} is outside the SPK state coverage")),
            other => other.into(),
        })?;
        frame = state.frame;
        let sample_sources = spk_source_metadata(&loaded, &sources)?;
        for source in sources {
            if let Some((kernel, _)) = loaded.get(source) {
                let name = kernel.path.display().to_string();
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        samples.push(json!({
            "et": et,
            "x": state.position_km.x,
            "y": state.position_km.y,
            "z": state.position_km.z,
            "vx": state.velocity_km_s.x,
            "vy": state.velocity_km_s.y,
            "vz": state.velocity_km_s.z,
            "sources": sample_sources,
        }));
    }
    Ok(json!({
        "target": target,
        "center": center,
        "startEt": start_et,
        "stopEt": stop_et,
        "stepSeconds": step_seconds,
        "count": samples.len(),
        "frame": frame,
        "kernels": names,
        "unit": "km",
        "velocityUnit": "km/s",
        "velocityTimeScale": "TDB",
        "coordinateConvention": "unverified",
        "provenance": "per-sample sources",
        "samples": samples,
    }))
}
fn cmd_kernel_orientation(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let et = required_number(params, &["et"])?;
    if !et.is_finite() {
        return Err(invalid_params("et: expected a finite number"));
    }
    let frame = kernel_integer(params, &["frame"])?;
    if let Some(instrument) = optional_kernel_integer(params, "instrument")? {
        let mut has_ck = false;
        let mut out_of_range = false;
        for kernel in &engine.kernels {
            if let KernelData::Ck(ck) = &kernel.data {
                has_ck = true;
                match ck.quaternion_at(instrument, frame, et) {
                    Ok(state) => {
                        return Ok(json!({
                            "kind": "ck",
                            "instrument": instrument,
                            "frame": frame,
                            "et": et,
                            "quaternion": state.quaternion,
                            "angularVelocityRadS": state.angular_velocity_rad_s,
                            "kernel": kernel.path.display().to_string(),
                        }));
                    }
                    Err(SpiceError::OutOfRange) => out_of_range = true,
                    Err(SpiceError::NoSegment { .. }) => {}
                    Err(error) => return Err(error.into()),
                }
            }
        }
        if !has_ck {
            return Err(invalid_params("no CK kernel loaded"));
        }
        if out_of_range {
            return Err(invalid_params("et is outside the CK segment coverage"));
        }
        return Err(invalid_params(format!("no CK segment for instrument {instrument} and frame {frame}")));
    }
    if let Some(body) = optional_kernel_integer(params, "body")? {
        let mut has_pck = false;
        let mut out_of_range = false;
        for kernel in &engine.kernels {
            if let KernelData::BinaryPck(pck) = &kernel.data {
                has_pck = true;
                match pck.orientation_at(body, frame, et) {
                    Ok(state) => {
                        return Ok(json!({
                            "kind": "pck",
                            "body": body,
                            "frame": frame,
                            "et": et,
                            "quaternion": state.quaternion,
                            "eulerAnglesRad": state.euler_angles_rad,
                            "eulerRatesRadS": state.euler_rates_rad_s,
                            "kernel": kernel.path.display().to_string(),
                        }));
                    }
                    Err(SpiceError::OutOfRange) => out_of_range = true,
                    Err(SpiceError::NoSegment { .. }) => {}
                    Err(error) => return Err(error.into()),
                }
            }
        }
        if !has_pck {
            return Err(invalid_params("no binary PCK kernel loaded"));
        }
        if out_of_range {
            return Err(invalid_params("et is outside the PCK segment coverage"));
        }
        return Err(invalid_params(format!("no binary PCK segment for body {body} and frame {frame}")));
    }
    Err(invalid_params("expected body (PCK) or instrument (CK)"))
}

impl Engine {
    /// Enable or disable AI requests (default: disabled).
    pub fn set_ai_enabled(&mut self, enabled: bool) {
        self.ai_config.enabled = enabled;
    }

    /// Select the mock (local, no network) or HTTP (OpenAI-compatible) provider.
    pub fn set_ai_provider(&mut self, provider: AiProvider) {
        self.ai_provider = provider;
    }

    /// Register an application-owned provider implementation. Registration performs no I/O.
    pub fn set_ai_http_factory(&mut self, factory: HttpProviderFactory) {
        self.ai_http_factory = Some(factory);
    }

    /// Mutable access to the AI configuration (endpoint, model, key env, send flags).
    pub fn ai_config_mut(&mut self) -> &mut AiConfig {
        &mut self.ai_config
    }

    /// Optional in-memory key override. The environment variable named by
    /// `AiConfig::api_key_env` takes precedence; the value is never logged or returned.
    pub fn set_ai_api_key(&mut self, key: Option<String>) {
        self.ai_api_key = key.filter(|value| !value.trim().is_empty());
    }
}

fn standards_library(engine: &Engine) -> Result<&Library, EngineError> {
    engine.standards.as_ref().ok_or_else(|| invalid_params("standards library is not mounted"))
}

fn citation_json(citation: &Citation) -> Value {
    json!({
        "path": citation.relative_path,
        "sha256": citation.sha256_hex,
        "title": citation.title,
        "version": citation.version,
        "page": citation.page,
        "license": citation.license.as_str(),
    })
}

fn citation_from_document(document: &stkcraft_standards::Document, page: Option<u32>) -> Value {
    citation_json(&document.citation(page))
}

fn document_json(document: &stkcraft_standards::Document, page: Option<u32>) -> Value {
    let metadata = &document.metadata;
    let excerpt: String = document.text().chars().take(500).collect();
    json!({
        "path": metadata.relative_path,
        "sha256": metadata.sha256_hex(),
        "sizeBytes": metadata.size_bytes,
        "format": metadata.format.as_str(),
        "title": metadata.title,
        "version": metadata.version,
        "license": metadata.license.as_str(),
        "citation": citation_from_document(document, page),
        "textLength": document.text().chars().count(),
        "excerpt": excerpt,
    })
}

fn cmd_standards_mount(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let path = PathBuf::from(string_param(params, "path")?);
    let library = Library::mount(&path)?;
    let stats = library.stats();
    engine.standards = Some(library);
    Ok(json!({
        "mounted": true,
        "documents": stats.documents,
        "skipped": stats.skipped,
        "terms": stats.terms,
        "root": engine.standards.as_ref().map(|library| library.root().display().to_string()),
    }))
}

fn cmd_standards_status(engine: &mut Engine, _params: &Value) -> Result<Value, EngineError> {
    match &engine.standards {
        Some(library) => {
            let stats = library.stats();
            Ok(json!({
                "mounted": true,
                "documents": stats.documents,
                "skipped": stats.skipped,
                "terms": stats.terms,
                "root": library.root().display().to_string(),
            }))
        }
        None => Ok(json!({"mounted": false, "documents": 0, "skipped": 0, "terms": 0})),
    }
}

fn cmd_standards_search(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let query = string_param(params, "query")?;
    let limit = match params.get("limit") {
        Some(value) => {
            let number = value.as_u64().ok_or_else(|| invalid_params("limit: expected an integer in 1..=100"))?;
            if !(1..=100).contains(&number) {
                return Err(invalid_params("limit: expected an integer in 1..=100"));
            }
            usize::try_from(number).map_err(|_| invalid_params("limit: expected an integer in 1..=100"))?
        }
        None => 8,
    };
    let library = standards_library(engine)?;
    let hits = library.search(query, limit);
    let hits = hits
        .iter()
        .map(|hit| {
            json!({
                "path": hit.relative_path,
                "sha256": hit.sha256_hex,
                "title": hit.title,
                "score": hit.score,
                "snippet": hit.snippet,
            })
        })
        .collect::<Vec<_>>();
    Ok(json!({"query": query, "count": hits.len(), "hits": hits}))
}

fn cmd_standards_get(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let library = standards_library(engine)?;
    let page = match params.get("page") {
        Some(value) => {
            let number = value.as_u64().ok_or_else(|| invalid_params("page: expected an integer in 0..=4294967295"))?;
            Some(u32::try_from(number).map_err(|_| invalid_params("page: expected an integer in 0..=4294967295"))?)
        }
        None => None,
    };
    let document = if let Some(path) = params.get("path").and_then(Value::as_str) {
        library.document(path).ok_or_else(|| invalid_params(format!("path: unknown standards document: {path}")))?
    } else if let Some(sha256) = params.get("sha256").and_then(Value::as_str) {
        library.document_by_sha256(sha256).ok_or_else(|| invalid_params(format!("sha256: unknown standards document: {sha256}")))?
    } else {
        return Err(invalid_params("standards.get: expected path or sha256"));
    };
    Ok(document_json(document, page))
}

fn ai_key_available(engine: &Engine) -> bool {
    engine.ai_api_key.as_ref().is_some_and(|value| !value.trim().is_empty())
        || std::env::var(&engine.ai_config.api_key_env).map(|value| !value.trim().is_empty()).unwrap_or(false)
}

fn ai_citations_json(context: Option<&RagContext>) -> Vec<Value> {
    context.map(|context| context.citations().into_iter().map(citation_json).collect::<Vec<_>>()).unwrap_or_default()
}

fn cmd_ai_status(engine: &mut Engine, _params: &Value) -> Result<Value, EngineError> {
    let config = &engine.ai_config;
    Ok(json!({
        "enabled": config.enabled,
        "provider": engine.ai_provider.as_str(),
        "model": config.model,
        "endpoint": config.endpoint,
        "keyAvailable": ai_key_available(engine),
        "standardsMounted": engine.standards.is_some(),
        "sendStandardsText": config.send_standards_text,
        "sendScenarioContext": config.send_scenario_context,
        "consentRequired": true,
    }))
}

fn cmd_ai_ask(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let question = string_param(params, "question")?.trim().to_string();
    if question.is_empty() {
        return Err(invalid_params("question: expected a non-empty string"));
    }
    let consent = params.get("consent").and_then(Value::as_bool).unwrap_or(false);
    if !consent {
        return Err(invalid_params("consent: explicit consent=true is required before asking the AI"));
    }
    if !engine.ai_config.enabled {
        return Err(EngineError::Ai(AiError::Disabled));
    }

    let mut config = engine.ai_config.clone();
    let rag = match engine.standards.as_ref() {
        Some(library) => Some(build_rag_context(library, &question, 5)?),
        None => None,
    };
    let citations = ai_citations_json(rag.as_ref());
    if rag.as_ref().is_some_and(|context| !context.hits.is_empty()) {
        config.send_standards_text = true;
    }
    let messages = prepare_messages(&config, &question, rag.as_ref(), None)?;

    match engine.ai_provider {
        AiProvider::Mock => {
            let text = if engine.standards.is_none() {
                "未挂载资料库；没有可引用的依据。".to_string()
            } else if citations.is_empty() {
                "资料库中没有找到依据。".to_string()
            } else {
                format!("本地 mock AI（未联网）：根据资料库检索到 {} 条相关记录。", citations.len())
            };
            let provider = MockProvider { reply: text };
            let reply = provider.chat(&messages)?;
            Ok(json!({
                "question": question,
                "text": reply,
                "citations": citations,
                "provider": "mock",
                "model": config.model,
                "enabled": true,
                "mock": true,
            }))
        }
        AiProvider::Http => {
            let key = match resolve_api_key(&config, None) {
                Ok(key) => key,
                Err(error) => engine.ai_api_key.clone().ok_or(EngineError::Ai(error))?,
            };
            let factory = engine.ai_http_factory.ok_or_else(|| AiError::Provider("HTTP service not installed by the application".into()))?;
            let provider = factory(&config, key, Duration::from_secs(30))?;
            let reply = provider.chat(&messages)?;
            Ok(json!({
                "question": question,
                "text": reply,
                "citations": citations,
                "provider": "http",
                "model": config.model,
                "enabled": true,
                "mock": false,
            }))
        }
    }
}

#[cfg(test)]
fn fixture_kernel_params(path: &Path) -> Value {
    use std::io::Read;
    let mut file = std::fs::File::open(path).unwrap();
    let mut header = [0u8; 8];
    let count = file.read(&mut header).unwrap();
    if count == 8 && (&header == b"DAF/SPK " || header.starts_with(b"KPL/LSK")) {
        let mut hasher = Sha256::new();
        hasher.update(header);
        let mut buffer = [0u8; 65536];
        loop {
            let read = file.read(&mut buffer).unwrap();
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
        }
        json!({"path":path.display().to_string(), "sha256":format!("{:x}", hasher.finalize()),
            "expectedKind":if &header == b"DAF/SPK " { "spk" } else { "non-spk" }})
    } else {
        json!({"path":path.display().to_string()})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    use stkcraft_scenario::{MAX_SCENARIO_BYTES, SCENARIO_POLICY_VERSION};

    const L1: &str = "1 25544U 98067A   24001.50000000  .00016717  00000-0  30000-3 0  9999";
    const L2: &str = "2 25544  51.6400 100.0000 0005000  90.0000 270.0000 15.50000000 12345";
    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn sample_engine() -> Engine {
        let mut engine = Engine::new();
        engine.execute("scenario.sample", &Value::Null).unwrap();
        engine
    }

    fn with_all_objects() -> Engine {
        let mut engine = sample_engine();
        engine.execute("object.create.facility", &json!({"name": "STATION", "lat": 10.0, "lon": 20.0, "height": 0.5})).unwrap();
        engine.execute("object.create.target", &json!({"name": "TARGET-1", "lat": -10.0, "lon": 30.0, "height": 0.1})).unwrap();
        engine
            .execute("object.create.sensor", &json!({"name": "SENSOR-1", "parent": "STATION", "halfAngleDeg": 45.0, "azDeg": 10.0, "elDeg": 5.0}))
            .unwrap();
        engine
    }

    fn first_satellite(engine: &Engine) -> String {
        engine.scenario.as_ref().and_then(|scenario| scenario.satellites.first().map(|satellite| satellite.name.clone())).unwrap_or_default()
    }

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("stkcraft-engine-m1-{}-{}", std::process::id(), TEST_COUNTER.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn object_value<'a>(list: &'a Value, name: &str) -> Option<&'a Value> {
        list.get("objects")?.as_array()?.iter().find(|object| object.get("name").and_then(Value::as_str) == Some(name))
    }

    #[test]
    fn sample_info_and_list_are_compatible() {
        let mut engine = sample_engine();
        let info = engine.execute("scenario.info", &Value::Null).unwrap();
        assert!(info.get("objects").and_then(Value::as_array).is_some());
        assert!(info.get("epoch").and_then(Value::as_str).is_some());
        assert!(info.get("policyId").and_then(Value::as_str).is_some());
        assert!(info.get("objectCount").and_then(Value::as_u64).is_some());
        let list = engine.execute("object.list", &Value::Null).unwrap();
        let objects = list.get("objects").and_then(Value::as_array).expect("objects");
        assert_eq!(list.get("count").and_then(Value::as_u64), Some(objects.len() as u64));
        assert!(objects.iter().any(|object| object.get("kind").and_then(Value::as_str) == Some("satellite")));
        assert!(objects.iter().all(|object| object.get("type").and_then(Value::as_str).is_some()));
        assert!(list.get("policyVersion").and_then(Value::as_u64).is_some());
    }

    #[test]
    fn state_works_in_km_by_default() {
        let mut engine = sample_engine();
        let name = first_satellite(&engine);
        let state = engine.execute("satellite.state", &json!({"name": name, "minutes": 1.0})).unwrap();
        assert!(state.get("x").and_then(Value::as_f64).is_some());
        assert_eq!(state.get("unit").and_then(Value::as_str), Some("km"));
    }

    #[test]
    fn create_all_object_kinds_and_reject_bad_input() {
        let mut engine = with_all_objects();
        let list = engine.execute("object.list", &Value::Null).unwrap();
        let station = object_value(&list, "STATION").expect("station");
        assert_eq!(station.get("kind").and_then(Value::as_str), Some("facility"));
        assert_eq!(station.get("latDeg").and_then(Value::as_f64), Some(10.0));
        let sensor = object_value(&list, "SENSOR-1").expect("sensor");
        assert_eq!(sensor.get("kind").and_then(Value::as_str), Some("sensor"));
        assert_eq!(sensor.get("parent").and_then(Value::as_str), Some("STATION"));
        assert_eq!(sensor.get("halfAngleDeg").and_then(Value::as_f64), Some(45.0));

        assert!(engine.execute("object.create.facility", &json!({"name": "STATION", "lat": 0.0, "lon": 0.0, "height": 0.0})).is_err());
        assert!(engine.execute("object.create.facility", &json!({"name": "BAD", "lat": 91.0, "lon": 0.0, "height": 0.0})).is_err());
        assert!(engine.execute("object.create.target", &json!({"name": "T", "lat": 0.0, "lon": 0.0, "height": "high"})).is_err());
        assert!(
            engine
                .execute("object.create.sensor", &json!({"name": "S", "parent": "TARGET-1", "halfAngleDeg": 10.0, "azDeg": 0.0, "elDeg": 0.0}))
                .is_err()
        );
        assert!(
            engine
                .execute("object.create.sensor", &json!({"name": "S", "parent": "STATION", "halfAngleDeg": 0.0, "azDeg": 0.0, "elDeg": 0.0}))
                .is_err()
        );
        assert!(engine.execute("object.create.satellite", &json!({"name": "SAT-X", "tle": [L1, L2]})).is_ok());
        assert!(engine.execute("object.create.satellite", &json!({"name": "SAT-X", "tle": [L1, L2]})).is_err());
    }

    #[test]
    fn rename_updates_sensor_parent_and_rejects_duplicates() {
        let mut engine = with_all_objects();
        engine.execute("object.rename", &json!({"name": "STATION", "newName": "STATION-2"})).unwrap();
        let list = engine.execute("object.list", &Value::Null).unwrap();
        let sensor = object_value(&list, "SENSOR-1").expect("sensor");
        assert_eq!(sensor.get("parent").and_then(Value::as_str), Some("STATION-2"));
        assert!(object_value(&list, "STATION").is_none());
        assert!(engine.execute("object.rename", &json!({"name": "TARGET-1", "newName": "STATION-2"})).is_err());
        assert!(engine.execute("object.rename", &json!({"name": "NOPE", "newName": "X"})).is_err());
        assert!(engine.execute("object.rename", &json!({"name": "STATION-2", "newName": "bad/name"})).is_err());
    }

    #[test]
    fn remove_and_delete_keep_m0_shape() {
        let mut engine = with_all_objects();
        assert!(
            engine
                .execute("object.create.sensor", &json!({"name": "SENSOR-2", "parent": "TARGET-1", "halfAngleDeg": 10.0, "azDeg": 0.0, "elDeg": 0.0}))
                .is_err()
        );
        let removed = engine.execute("object.remove", &json!({"name": "STATION"})).unwrap();
        let names = removed.get("removed").and_then(Value::as_array).expect("removed");
        assert!(names.iter().any(|name| name.as_str() == Some("STATION")));
        assert!(names.iter().any(|name| name.as_str() == Some("SENSOR-1")));
        assert!(engine.execute("object.remove", &json!({"name": "STATION"})).is_err());

        let name = first_satellite(&engine);
        engine
            .execute("object.create.sensor", &json!({"name": "SENSOR-3", "parent": name, "halfAngleDeg": 10.0, "azDeg": 0.0, "elDeg": 0.0}))
            .unwrap();
        let deleted = engine.execute("object.delete", &json!({"name": name})).unwrap();
        assert_eq!(deleted.get("deleted").and_then(Value::as_str), Some(name.as_str()));
        assert!(deleted.get("objectCount").and_then(Value::as_u64).is_some());
        assert!(engine.execute("object.delete", &json!({})).is_err());
    }

    #[test]
    fn units_set_converts_positions_and_heights() {
        let mut engine = sample_engine();
        let name = first_satellite(&engine);
        let km_state = engine.execute("satellite.state", &json!({"name": name, "minutes": 0.0})).unwrap();
        let x_km = km_state.get("x").and_then(Value::as_f64).expect("x");
        engine.execute("object.create.facility", &json!({"name": "STATION", "lat": 1.0, "lon": 2.0, "height": 1.0})).unwrap();
        let set = engine.execute("units.set", &json!({"lengthUnit": "mi"})).unwrap();
        assert_eq!(set.get("lengthUnit").and_then(Value::as_str), Some("mi"));
        let mi_state = engine.execute("satellite.state", &json!({"name": name, "minutes": 0.0})).unwrap();
        let x_mi = mi_state.get("x").and_then(Value::as_f64).expect("x");
        assert!((x_mi - x_km * 0.621_371_192_237_334).abs() < 1e-6);
        assert_eq!(mi_state.get("unit").and_then(Value::as_str), Some("mi"));

        let list = engine.execute("object.list", &Value::Null).unwrap();
        assert_eq!(list.get("lengthUnit").and_then(Value::as_str), Some("mi"));
        let station = object_value(&list, "STATION").expect("station");
        let height = station.get("height").and_then(Value::as_f64).expect("height");
        assert!((height - 0.621_371_192_237_334).abs() < 1e-6);
        assert!(engine.execute("units.set", &json!({"lengthUnit": "parsec"})).is_err());
        assert_eq!(engine.execute("units.set", &json!({"lengthUnit": "nmi"})).unwrap().get("lengthUnit").and_then(Value::as_str), Some("nmi"));
        assert!(engine.execute("units.set", &json!({"lengthUnit": "nm"})).is_err());
    }

    #[test]
    fn time_format_changes_info_output() {
        let mut engine = sample_engine();
        let iso = engine.execute("scenario.info", &Value::Null).unwrap();
        let iso_epoch = iso.get("epoch").and_then(Value::as_str).expect("iso epoch");
        assert!(iso_epoch.contains('T'));
        assert!(iso_epoch.ends_with('Z'));

        let utcg = engine.execute("time.format", &json!({"format": "utcg"})).unwrap();
        assert_eq!(utcg.get("timeFormat").and_then(Value::as_str), Some("utcg"));
        let info = engine.execute("scenario.info", &Value::Null).unwrap();
        let text = info.get("epoch").and_then(Value::as_str).expect("utcg epoch");
        assert!(text.contains(' ') && !text.contains('T'));

        let jd = engine.execute("time.format", &json!({"format": "jd"})).unwrap();
        let jd_value = jd.get("epoch").and_then(Value::as_str).expect("jd").parse::<f64>().expect("jd number");
        assert!(jd_value > 2_400_000.0 && jd_value < 3_000_000.0);
        let mjd = engine.execute("time.format", &json!({"format": "mjd"})).unwrap();
        let mjd_value = mjd.get("epoch").and_then(Value::as_str).expect("mjd").parse::<f64>().expect("mjd number");
        assert!(mjd_value > 50_000.0 && mjd_value < 100_000.0);
        assert!(engine.execute("time.format", &json!({"format": "nope"})).is_err());
    }

    #[test]
    fn undo_redo_sequence_and_redo_clearing() {
        let mut engine = sample_engine();
        assert!(!engine.can_undo());
        assert!(engine.execute("edit.undo", &Value::Null).is_err());
        assert!(engine.execute("edit.redo", &Value::Null).is_err());
        let before = engine.scenario.as_ref().map_or(0, |scenario| scenario.total_objects());
        engine.execute("object.create.facility", &json!({"name": "FAC", "lat": 0.0, "lon": 0.0, "height": 0.0})).unwrap();
        assert_eq!(engine.undo_len(), 1);
        let undo = engine.execute("edit.undo", &Value::Null).unwrap();
        assert_eq!(undo.get("undone").and_then(Value::as_bool), Some(true));
        assert_eq!(engine.scenario.as_ref().map_or(0, |scenario| scenario.total_objects()), before);
        assert!(engine.can_redo());
        engine.execute("edit.redo", &Value::Null).unwrap();
        assert_eq!(engine.scenario.as_ref().map_or(0, |scenario| scenario.total_objects()), before + 1);
        engine.execute("edit.undo", &Value::Null).unwrap();
        assert!(engine.can_redo());
        engine.execute("object.create.target", &json!({"name": "T", "lat": 0.0, "lon": 0.0, "height": 0.0})).unwrap();
        assert!(!engine.can_redo(), "a new edit clears redo");
        while engine.can_undo() {
            engine.execute("edit.undo", &Value::Null).unwrap();
        }
        assert!(engine.execute("edit.undo", &Value::Null).is_err());
        assert_eq!(engine.undo_len(), 0);
        assert!(engine.can_redo());
    }

    #[test]
    fn undo_stack_is_capped_at_fifty() {
        let mut engine = sample_engine();
        for index in 0..55 {
            engine.execute("object.create.target", &json!({"name": format!("TARGET-{index}"), "lat": 0.0, "lon": 0.0, "height": 0.0})).unwrap();
        }
        assert_eq!(engine.undo_len(), 50);
        for _ in 0..50 {
            engine.execute("edit.undo", &Value::Null).unwrap();
        }
        assert!(engine.execute("edit.undo", &Value::Null).is_err());
    }

    #[test]
    fn v1_load_rejects_and_preserves_file() {
        let dir = temp_dir();
        let v1_path = dir.join("legacy.stkcraft");
        let v2_path = dir.join("migrated.stkcraft");
        let legacy = format!(
            "{{\"schemaVersion\":1,\"name\":\"Legacy\",\"epochTai\":0.0,\"startTai\":0.0,\"stopTai\":60.0,\"satellites\":[{{\"name\":\"LEGACY-SAT\",\"color\":[1,2,3],\"tle\":[\"{}\",\"{}\"]}}]}}",
            L1, L2
        );
        std::fs::write(&v1_path, legacy).unwrap();
        let mut engine = Engine::new();
        let before = std::fs::read(&v1_path).unwrap();
        assert!(engine.execute("scenario.load", &json!({"path": v1_path.display().to_string()})).is_err());
        assert_eq!(std::fs::read(&v1_path).unwrap(), before);
        assert!(!v2_path.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn save_load_preserves_all_kinds_and_policy() {
        let dir = temp_dir();
        let path = dir.join("mission.stkcraft");
        let mut engine = with_all_objects();
        let before = engine.execute("object.list", &Value::Null).unwrap();
        let saved = engine.execute("scenario.save", &json!({"path": path.display().to_string()})).unwrap();
        assert_eq!(saved.get("policyVersion").and_then(Value::as_u64), Some(u64::from(SCENARIO_POLICY_VERSION)));
        let mut loaded = Engine::new();
        let info = loaded.execute("scenario.load", &json!({"path": path.display().to_string()})).unwrap();
        assert_eq!(info.get("objectCount"), before.get("count"));
        let list = loaded.execute("object.list", &Value::Null).unwrap();
        assert!(object_value(&list, "STATION").is_some());
        assert!(object_value(&list, "SENSOR-1").is_some());
        assert_eq!(list.get("policyId"), before.get("policyId"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn save_load_reject_hostile_files_and_paths() {
        let dir = temp_dir();
        let mut engine = with_all_objects();
        let path = dir.join("valid.stkcraft");
        engine.execute("scenario.save", &json!({"path": path.display().to_string()})).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();

        let unknown_kind = text.replace("\"kind\":\"target\"", "\"kind\":\"ufo\"");
        std::fs::write(dir.join("kind.stkcraft"), unknown_kind).unwrap();
        assert!(engine.execute("scenario.load", &json!({"path": dir.join("kind.stkcraft").display().to_string()})).is_err());

        let bad_parent = text.replace("\"parent\":\"STATION\"", "\"parent\":\"NOPE\"");
        std::fs::write(dir.join("parent.stkcraft"), bad_parent).unwrap();
        assert!(engine.execute("scenario.load", &json!({"path": dir.join("parent.stkcraft").display().to_string()})).is_err());

        let unknown_version = text.replace("\"schemaVersion\":11", "\"schemaVersion\":99");
        std::fs::write(dir.join("version.stkcraft"), unknown_version).unwrap();
        assert!(engine.execute("scenario.load", &json!({"path": dir.join("version.stkcraft").display().to_string()})).is_err());

        let escape = dir.join("..").join("escape.stkcraft");
        assert!(engine.execute("scenario.save", &json!({"path": escape.display().to_string()})).is_err());
        assert!(engine.execute("scenario.load", &json!({"path": escape.display().to_string()})).is_err());

        let huge = dir.join("huge.stkcraft");
        std::fs::File::create(&huge).unwrap().set_len(MAX_SCENARIO_BYTES + 1).unwrap();
        assert!(engine.execute("scenario.load", &json!({"path": huge.display().to_string()})).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn unknown_command_and_time_set_still_work() {
        let mut engine = Engine::new();
        assert!(engine.execute("nope.nope", &Value::Null).is_err());
        assert!(engine.execute("satellite.state", &json!({"name": "x"})).is_err());
        engine.execute("scenario.sample", &Value::Null).unwrap();
        let set = engine.execute("time.set", &json!({"minutes": 2.5})).unwrap();
        assert_eq!(set.get("minutes").and_then(Value::as_f64), Some(2.5));
        assert!(engine.execute("time.set", &json!({"minutes": "x"})).is_err());
    }

    #[test]
    fn report_generate_orbit_txt_csv_and_file() {
        let mut engine = sample_engine();
        let name = first_satellite(&engine);
        let report = engine
            .execute("report.generate", &json!({"kind": "orbit", "target": name, "fromMinutes": 0.0, "toMinutes": 60.0, "format": "txt"}))
            .unwrap();
        assert_eq!(report.get("kind").and_then(Value::as_str), Some("orbit"));
        assert_eq!(report.get("format").and_then(Value::as_str), Some("txt"));
        assert_eq!(report.get("count").and_then(Value::as_u64), Some(11));
        let content = report.get("content").and_then(Value::as_str).unwrap();
        assert!(content.contains("minutes"));
        assert!(content.contains("x_km"));

        let csv = engine
            .execute("report.generate", &json!({"kind": "orbit", "target": name, "fromMinutes": 0.0, "toMinutes": 60.0, "format": "csv"}))
            .unwrap();
        let content = csv.get("content").and_then(Value::as_str).unwrap();
        assert!(content.starts_with("minutes,"));

        let dir = temp_dir();
        let path = dir.join("orbit.csv");
        let written = engine
            .execute(
                "report.generate",
                &json!({"kind": "orbit", "target": name, "fromMinutes": 0.0, "toMinutes": 60.0, "format": "csv", "path": path.display().to_string()}),
            )
            .unwrap();
        assert!(written.get("bytes").and_then(Value::as_u64).unwrap_or(0) > 0);
        let stored = std::fs::read_to_string(&path).unwrap();
        assert!(stored.starts_with("minutes,"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn command_entry_points_match_the_mission_state_service() {
        let mut engine = sample_engine();
        let name = first_satellite(&engine);
        engine.execute("object.create.facility", &json!({"name": "GS", "lat": 0.0, "lon": 0.0, "height": 0.0})).unwrap();
        let minutes = 12.5;
        let state = engine.execute("object.state", &json!({"name": name, "frame": "icrf", "minutes": minutes})).unwrap();
        let computed = engine.execute("access.compute", &json!({"from": "GS", "to": name, "startMinutes": 0.0, "stopMinutes": 1440.0})).unwrap();

        let expected = engine.mission_state(&name, Frame::Icrf, minutes).unwrap();
        for (key, value) in [
            ("x", expected.position.x),
            ("y", expected.position.y),
            ("z", expected.position.z),
            ("vx", expected.velocity.x),
            ("vy", expected.velocity.y),
            ("vz", expected.velocity.z),
        ] {
            let actual = state[key].as_f64().unwrap();
            assert!((actual - value).abs() <= 1e-9 * value.abs().max(1.0), "{key}: command {actual} vs mission state {value}");
        }

        let scenario = engine.require_scenario().unwrap();
        let mission = engine.mission_snapshot();
        let request = AccessRequest {
            from: "GS".into(),
            to: name.clone(),
            start_minutes: 0.0,
            stop_minutes: 1440.0,
            step_s: scenario.access.step_seconds,
            tolerance_s: scenario.access.tolerance_seconds,
            constraints: Vec::new(),
        };
        let direct = compute_access_with_resolver(scenario, &request, &|object, frame, at| mission.mission_state(object, frame, at)).unwrap();
        let windows = computed["windows"].as_array().unwrap();
        assert!(!direct.is_empty(), "the sample satellite must pass over the facility within a day");
        assert_eq!(windows.len(), direct.len());
        for (window, reference) in windows.iter().zip(&direct) {
            assert_eq!(window["startMinutes"].as_f64(), Some(reference.start_minutes));
            assert_eq!(window["endMinutes"].as_f64(), Some(reference.stop_minutes));
        }
    }

    #[test]
    fn access_and_orbit_report_never_use_a_saved_tle_for_an_spk_satellite() {
        let mut engine = sample_engine();
        let name = first_satellite(&engine);
        engine.require_scenario_mut().unwrap().satellites.first_mut().unwrap().orbit_source = OrbitSource::Spk(-4321);
        engine.execute("object.create.facility", &json!({"name":"GS", "lat":0.0, "lon":0.0, "height":0.0})).unwrap();
        let access = engine.execute("access.compute", &json!({"from":"GS", "to":name, "startMinutes":0.0, "stopMinutes":1.0})).unwrap_err();
        assert!(access.to_string().contains("SPK"), "{access}");
        let report = engine.execute("report.generate", &json!({"kind":"orbit", "target":name, "fromMinutes":0.0, "toMinutes":1.0})).unwrap_err();
        assert!(report.to_string().contains("SPK"), "{report}");
    }

    #[test]
    fn report_generate_access_from_windows_and_compute() {
        let mut engine = sample_engine();
        let report = engine
            .execute(
                "report.generate",
                &json!({"kind": "access", "windows": [{"startMinutes": 1.0, "endMinutes": 3.0}, {"startMinutes": 5.0, "endMinutes": 6.5}]}),
            )
            .unwrap();
        assert_eq!(report.get("count").and_then(Value::as_u64), Some(2));
        let rows = report.get("rows").and_then(Value::as_array).unwrap();
        assert_eq!(rows.first().and_then(|row| row.get(2)).and_then(Value::as_str), Some("2.000"));

        engine.execute("object.create.facility", &json!({"name": "GS", "lat": 0.0, "lon": 0.0, "height": 0.0})).unwrap();
        let computed = engine
            .execute(
                "report.generate",
                &json!({"kind": "access", "from": "GS", "to": "ISS (ZARYA)", "fromMinutes": 0.0, "toMinutes": 1440.0, "constraints": [{"type": "elevation", "minElevationDeg": 10.0}]}),
            )
            .unwrap();
        assert!(computed.get("count").and_then(Value::as_u64).unwrap_or(0) > 0, "computed access windows: {computed}");

        let empty = engine.execute("report.generate", &json!({"kind": "access", "windows": []}));
        assert!(empty.is_err());
    }

    #[test]
    fn report_generate_object_and_errors() {
        let mut engine = sample_engine();
        let report = engine.execute("report.generate", &json!({"kind": "object"})).unwrap();
        assert_eq!(report.get("kind").and_then(Value::as_str), Some("object"));
        assert_eq!(report.get("count").and_then(Value::as_u64), Some(2));

        assert!(engine.execute("report.generate", &json!({"kind": "bogus"})).is_err());
        assert!(engine.execute("report.generate", &json!({"kind": "orbit"})).is_err());
        assert!(engine.execute("report.generate", &json!({"kind": "orbit", "target": "NOPE"})).is_err());
        assert!(engine.execute("report.generate", &json!({"kind": "object", "format": "xml"})).is_err());
        assert!(engine.execute("report.generate", &json!({"kind": "object", "windows": "x"})).is_err());

        let dir = temp_dir();
        let escape = dir.join("..").join("escape.csv");
        assert!(engine.execute("report.generate", &json!({"kind": "object", "format": "csv", "path": escape.display().to_string()})).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn report_chart_svg_and_png() {
        let mut engine = sample_engine();
        let name = first_satellite(&engine);
        let dir = temp_dir();
        let svg_path = dir.join("orbit.svg");
        let svg = engine
            .execute(
                "report.chart",
                &json!({"kind": "orbit", "target": name, "fromMinutes": 0.0, "toMinutes": 60.0, "format": "svg", "path": svg_path.display().to_string(), "width": 320, "height": 200}),
            )
            .unwrap();
        assert!(svg.get("bytes").and_then(Value::as_u64).unwrap_or(0) > 0);
        let content = std::fs::read_to_string(&svg_path).unwrap();
        assert!(content.starts_with("<svg"));

        let png_path = dir.join("orbit.png");
        engine
            .execute(
                "report.chart",
                &json!({"kind": "orbit", "target": name, "fromMinutes": 0.0, "toMinutes": 60.0, "format": "png", "path": png_path.display().to_string(), "width": 320, "height": 200}),
            )
            .unwrap();
        let bytes = std::fs::read(&png_path).unwrap();
        assert_eq!(bytes.get(..8), Some([137, 80, 78, 71, 13, 10, 26, 10].as_slice()));

        assert!(
            engine
                .execute("report.chart", &json!({"kind": "orbit", "target": name, "format": "jpg", "path": svg_path.display().to_string()}))
                .is_err()
        );
        assert!(
            engine
                .execute(
                    "report.chart",
                    &json!({"kind": "orbit", "target": name, "format": "png", "path": png_path.display().to_string(), "width": 0})
                )
                .is_err()
        );
        assert!(
            engine
                .execute(
                    "report.chart",
                    &json!({"kind": "orbit", "target": name, "format": "png", "path": png_path.display().to_string(), "width": 5000})
                )
                .is_err()
        );
        assert!(engine.execute("report.chart", &json!({"kind": "object", "format": "svg"})).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn naif_kernel(name: &str) -> Option<PathBuf> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kernels/naif").join(name);
        if path.is_file() { std::fs::canonicalize(&path).ok() } else { None }
    }

    fn push_i32(bytes: &mut [u8], offset: usize, value: i32) {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn push_f64(bytes: &mut [u8], offset: usize, value: f64) {
        bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
    }

    /// Minimal SPK type 9 DAF with one segment: target 42 around center 0, et -60..60.
    fn synthetic_spk() -> Vec<u8> {
        let mut bytes = vec![0u8; 1024 * 9];
        bytes[0..8].copy_from_slice(b"DAF/SPK ");
        push_i32(&mut bytes, 8, 2);
        push_i32(&mut bytes, 12, 6);
        push_i32(&mut bytes, 76, 2);
        push_f64(&mut bytes, 1024, 0.0);
        push_f64(&mut bytes, 1032, 0.0);
        push_f64(&mut bytes, 1040, 1.0);
        let summary = 1048;
        push_f64(&mut bytes, summary, -60.0);
        push_f64(&mut bytes, summary + 8, 60.0);
        push_i32(&mut bytes, summary + 16, 42);
        push_i32(&mut bytes, summary + 20, 0);
        push_i32(&mut bytes, summary + 24, 1);
        push_i32(&mut bytes, summary + 28, 9);
        push_i32(&mut bytes, summary + 32, 1025);
        push_i32(&mut bytes, summary + 36, 1041);
        let data = 8192;
        push_f64(&mut bytes, data, 0.0);
        push_f64(&mut bytes, data + 8, 1.0);
        push_f64(&mut bytes, data + 16, 2.0);
        let states = [(-60.0, 7000.0, 0.0, 0.0, 0.0, 7.5, 0.0), (60.0, 6900.0, 0.0, 0.0, 0.0, 7.4, 0.0)];
        let mut word = data + 24;
        for (time, x, y, z, vx, vy, vz) in states {
            for value in [time, x, y, z, vx, vy, vz] {
                push_f64(&mut bytes, word, value);
                word += 8;
            }
        }
        bytes
    }
    #[test]
    fn kernel_load_list_state_and_orientation() {
        let Some(spk_path) = naif_kernel("de440s.bsp") else {
            return;
        };
        let mut engine = Engine::new();
        let loaded = engine.execute("kernel.load", &fixture_kernel_params((spk_path.display().to_string()).as_ref())).unwrap();
        assert_eq!(loaded.get("kind").and_then(Value::as_str), Some("spk"));
        let list = engine.execute("kernel.list", &Value::Null).unwrap();
        assert_eq!(list.get("count").and_then(Value::as_u64), Some(1));
        let kernel = list.get("kernels").and_then(Value::as_array).and_then(|kernels| kernels.first()).unwrap();
        assert_eq!(kernel.get("kind").and_then(Value::as_str), Some("spk"));
        let segments = kernel.get("segments").and_then(Value::as_array).unwrap();
        assert!(!segments.is_empty());
        assert!(segments.iter().any(|segment| segment.get("target").and_then(Value::as_i64) == Some(3)));

        let Some(pck_path) = naif_kernel("moon_pa_de440_200625.bpc") else {
            return;
        };
        engine.execute("kernel.load", &fixture_kernel_params((pck_path.display().to_string()).as_ref())).unwrap();
        let list = engine.execute("kernel.list", &Value::Null).unwrap();
        let kernels = list.get("kernels").and_then(Value::as_array).unwrap();
        let pck = kernels.iter().find(|kernel| kernel.get("kind").and_then(Value::as_str) == Some("pck")).expect("pck kernel");
        let segment = pck.get("segments").and_then(Value::as_array).and_then(|segments| segments.first()).expect("pck segment");
        let body = segment.get("body").and_then(Value::as_i64).expect("body") as i32;
        let frame = segment.get("frame").and_then(Value::as_i64).expect("frame") as i32;
        let start = segment.get("startEt").and_then(Value::as_f64).expect("start");
        let stop = segment.get("stopEt").and_then(Value::as_f64).expect("stop");
        let et = (start + stop) * 0.5;
        let orientation = engine.execute("kernel.orientation", &json!({"body": body, "frame": frame, "et": et})).unwrap();
        assert_eq!(orientation.get("kind").and_then(Value::as_str), Some("pck"));
        let quaternion = orientation.get("quaternion").and_then(Value::as_array).expect("quaternion");
        assert_eq!(quaternion.len(), 4);
        assert!(quaternion.iter().all(|value| value.as_f64().is_some_and(f64::is_finite)));
    }

    #[test]
    fn kernel_state_with_synthetic_spk() {
        let dir = temp_dir();
        let path = dir.join("synthetic.bsp");
        std::fs::write(&path, synthetic_spk()).unwrap();
        let mut engine = Engine::new();
        let loaded = engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
        assert_eq!(loaded.get("kind").and_then(Value::as_str), Some("spk"));
        let list = engine.execute("kernel.list", &Value::Null).unwrap();
        let segment = list
            .get("kernels")
            .and_then(Value::as_array)
            .and_then(|kernels| kernels.first())
            .and_then(|kernel| kernel.get("segments"))
            .and_then(Value::as_array)
            .and_then(|segments| segments.first())
            .expect("synthetic segment");
        assert_eq!(segment.get("target").and_then(Value::as_i64), Some(42));
        assert_eq!(segment.get("center").and_then(Value::as_i64), Some(0));
        assert_eq!(segment.get("dataType").and_then(Value::as_i64), Some(9));
        let state = engine.execute("kernel.state", &json!({"target": 42, "center": 0, "et": 0.0})).unwrap();
        let x = state.get("x").and_then(Value::as_f64).expect("x");
        assert!((x - 6950.0).abs() < 1.0, "interpolated x: {x}");
        assert_eq!(state.get("unit").and_then(Value::as_str), Some("km"));
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn kernel_count_limit_rejects_manual_and_prepared_install_atomically() {
        let dir = temp_dir();
        let text_path = dir.join("extra.tls");
        std::fs::write(&text_path, "KPL/LSK\n\\begindata\nDELTET/DELTA_T_A = 32.184\n").unwrap();
        let spk_path = dir.join("prepared.bsp");
        let bytes = synthetic_spk();
        std::fs::write(&spk_path, &bytes).unwrap();
        let hash = format!("{:x}", Sha256::digest(&bytes));
        let prepared = Engine::prepare_verified_spk(&spk_path, &hash).unwrap();
        let mut engine = Engine::new();
        for index in 0..64 {
            engine.kernels.push(LoadedKernel {
                origin: KernelLoadOrigin::Manual,
                path: dir.join(format!("existing-{index}")),
                bytes: 1,
                text_sha256: None,
                data: KernelData::Lsk(Lsk::default()),
            });
        }
        assert!(engine.execute("kernel.load", &json!({"path":text_path})).is_err());
        assert_eq!(engine.kernels.len(), 64);
        assert!(engine.install_verified_spk(prepared).is_err());
        assert_eq!(engine.kernels.len(), 64);
    }

    #[test]
    fn kernel_memory_budget_rejects_overflow_and_leaves_collection_intact() {
        let dir = temp_dir();
        let path = dir.join("extra.tls");
        std::fs::write(&path, "KPL/LSK\n\\begindata\nDELTET/DELTA_T_A = 32.184\n").unwrap();
        let mut engine = Engine::new();
        engine.kernels.push(LoadedKernel {
            origin: KernelLoadOrigin::Manual,
            path: dir.join("prior"),
            bytes: MAX_KERNEL_RESIDENT_WEIGHT,
            text_sha256: None,
            data: KernelData::Lsk(Lsk::default()),
        });
        let before = engine.kernels.len();
        let error = engine.execute("kernel.load", &fixture_kernel_params(&path)).unwrap_err();
        assert!(error.to_string().contains("memory budget"));
        assert_eq!(engine.kernels.len(), before);
        let overflow = LoadedKernel {
            origin: KernelLoadOrigin::Manual,
            path: dir.join("overflow"),
            bytes: u64::MAX,
            text_sha256: None,
            data: KernelData::Lsk(Lsk::default()),
        };
        assert!(check_kernel_capacity(&[], &overflow).is_err());
    }

    #[test]
    fn kernel_text_and_meta_files_load() {
        let dir = temp_dir();
        let fk_path = dir.join("frames.tf");
        std::fs::write(&fk_path, "KPL/FK\n\n\\begindata\nFRAME_TEST_FRAME = 99\n").unwrap();
        let lsk_path = dir.join("leapseconds.tls");
        std::fs::write(&lsk_path, "KPL/LSK\n\n\\begindata\nDELTET/DELTA_T_A = 32.184\n").unwrap();
        let mut engine = Engine::new();
        let loaded = engine.execute("kernel.load", &fixture_kernel_params((fk_path.display().to_string()).as_ref())).unwrap();
        assert_eq!(loaded.get("kind").and_then(Value::as_str), Some("fk"));
        let lsk_name = lsk_path.display().to_string();
        let meta_path = dir.join("mission.tm");
        std::fs::write(&meta_path, format!("KPL/MK\n\n\\begindata\nKERNELS_TO_LOAD = ( '{lsk_name}' )\n")).unwrap();
        let loaded = engine.execute("kernel.load", &fixture_kernel_params((meta_path.display().to_string()).as_ref())).unwrap();
        assert_eq!(loaded.get("kind").and_then(Value::as_str), Some("meta"));
        let list = engine.execute("kernel.list", &Value::Null).unwrap();
        let kernels = list.get("kernels").and_then(Value::as_array).unwrap();
        assert!(kernels.iter().any(|kernel| kernel.get("kind").and_then(Value::as_str) == Some("fk")));
        assert!(kernels.iter().any(|kernel| kernel.get("kind").and_then(Value::as_str) == Some("meta")));
        assert_eq!(loaded["mode"], "metadata-only");
        assert!(!kernels.iter().any(|kernel| kernel.get("kind").and_then(Value::as_str) == Some("lsk")));
        let count = kernels.len();
        engine.execute("kernel.load", &fixture_kernel_params((lsk_path.display().to_string()).as_ref())).unwrap();
        let list = engine.execute("kernel.list", &Value::Null).unwrap();
        assert_eq!(list.get("count").and_then(Value::as_u64), Some(count as u64 + 1));
        assert!(engine.execute("kernel.load", &json!({"path": lsk_path.display().to_string()})).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn kernel_errors_are_clear() {
        let mut engine = Engine::new();
        let no_spk = engine.execute("kernel.state", &json!({"target": 399, "et": 0.0}));
        assert!(no_spk.is_err());
        assert!(no_spk.unwrap_err().to_string().contains("no SPK kernel loaded"));
        let no_pck = engine.execute("kernel.orientation", &json!({"body": 301, "frame": 1, "et": 0.0}));
        assert!(no_pck.is_err());
        assert!(engine.execute("kernel.orientation", &json!({"frame": 1, "et": 0.0})).is_err());

        let dir = temp_dir();
        let missing = dir.join("missing.bsp");
        assert!(engine.execute("kernel.load", &json!({"path": missing.display().to_string()})).is_err());
        let escape = dir.join("..").join("escape.bsp");
        assert!(engine.execute("kernel.load", &json!({"path": escape.display().to_string()})).is_err());
        assert!(engine.execute("kernel.load", &json!({"path": dir.display().to_string()})).is_err());

        let corrupt = dir.join("corrupt.bsp");
        let mut bytes = b"DAF/SPK ".to_vec();
        bytes.resize(100, 0);
        std::fs::write(&corrupt, bytes).unwrap();
        assert!(engine.execute("kernel.load", &json!({"path": corrupt.display().to_string()})).is_err());
        let text_path = dir.join("notes.txt");
        std::fs::write(&text_path, "not a SPICE kernel\n").unwrap();
        assert!(engine.execute("kernel.load", &json!({"path": text_path.display().to_string()})).is_err());

        let synthetic_path = dir.join("synthetic.bsp");
        std::fs::write(&synthetic_path, synthetic_spk()).unwrap();
        engine.execute("kernel.load", &fixture_kernel_params((synthetic_path.display().to_string()).as_ref())).unwrap();
        let unknown = engine.execute("kernel.state", &json!({"target": 999, "center": 0, "et": 0.0}));
        assert!(unknown.is_err());
        assert!(unknown.unwrap_err().to_string().contains("no SPK state"));
        let outside = engine.execute("kernel.state", &json!({"target": 42, "center": 0, "et": 1.0e12}));
        assert!(outside.is_err());
        assert!(outside.unwrap_err().to_string().contains("outside"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn http_execution_requires_an_explicit_application_service() {
        let mut engine = Engine::new();
        engine.set_ai_enabled(true);
        engine.set_ai_provider(AiProvider::Http);
        engine.set_ai_api_key(Some("fixture-key".into()));
        engine.ai_config_mut().api_key_env = "STKCRAFT_UNSET_SERVICE_TEST_KEY".into();
        engine.ai_config_mut().endpoint = "http://127.0.0.1:1".into();
        let error = engine.execute("ai.ask", &json!({"question":"fixture", "consent":true})).unwrap_err().to_string();
        assert!(error.contains("not installed"), "engine must not construct an HTTP implementation: {error}");
    }

    #[test]
    fn knowledge_commands_are_consistent_with_sources() {
        let mut engine = Engine::new();
        let status = engine.execute("knowledge.status", &Value::Null).unwrap();
        assert_eq!(status.get("schemaVersion").and_then(Value::as_u64), Some(1));
        assert_eq!(status.get("objects").and_then(Value::as_u64), Some(12));
        assert_eq!(status.get("skills").and_then(Value::as_u64), Some(12));
        assert!(status.get("commands").and_then(Value::as_u64).unwrap_or(0) > 20);
        assert!(status.get("formulas").and_then(Value::as_u64).unwrap_or(0) >= 10);
        assert!(status.get("docs").and_then(Value::as_u64).unwrap_or(0) > 10);

        let list = engine.execute("knowledge.list", &Value::Null).unwrap();
        assert_eq!(list.get("objects").and_then(Value::as_array).map(Vec::len), Some(12));
        assert_eq!(list.get("skills").and_then(Value::as_array).map(Vec::len), Some(12));

        let search = engine.execute("knowledge.search", &json!({"query": "satellite", "limit": 5})).unwrap();
        assert!(search.get("total").and_then(Value::as_u64).unwrap_or(0) > 0, "search: {search}");
        assert!(search.get("hits").and_then(Value::as_array).map(|hits| !hits.is_empty()).unwrap_or(false));
        assert!(engine.execute("knowledge.search", &json!({"limit": 5})).is_err());
        assert!(engine.execute("knowledge.search", &json!({"query": "x", "limit": 51})).is_err());

        let skill = engine.execute("knowledge.skill", &json!({"id": "Satellite"})).unwrap();
        assert_eq!(skill.get("objectType").and_then(Value::as_str), Some("Satellite"));
        assert!(skill.get("properties").and_then(Value::as_array).map(|items| !items.is_empty()).unwrap_or(false));
        assert!(skill.get("commands").and_then(Value::as_array).map(|items| !items.is_empty()).unwrap_or(false));
        assert!(skill.get("formulas").and_then(Value::as_array).map(|items| !items.is_empty()).unwrap_or(false));
        assert!(engine.execute("knowledge.skill", &json!({"id": "NOPE"})).is_err());

        let system = engine.execute("knowledge.system", &Value::Null).unwrap();
        assert_eq!(system.get("uri").and_then(Value::as_str), Some("stkcraft://knowledge/system"));
        assert!(system.get("markdown").and_then(Value::as_str).unwrap_or_default().contains("STKCraft system knowledge"));
    }

    #[test]
    fn knowledge_write_and_check_detect_drift() {
        let dir = temp_dir();
        let root = dir.join("knowledge");
        let written = write_knowledge_files(&root).unwrap();
        assert!(written.files > 0);
        assert!(written.bytes > 0);
        assert!(root.join("pack.json").is_file());
        let checked = check_knowledge_files(&root).unwrap();
        assert!(checked.up_to_date, "missing={:?} changed={:?}", checked.missing, checked.changed);

        let pack_path = root.join("pack.json");
        let mut contents = std::fs::read_to_string(&pack_path).unwrap();
        contents.push(' ');
        std::fs::write(&pack_path, contents).unwrap();
        let drifted = check_knowledge_files(&root).unwrap();
        assert!(!drifted.up_to_date);
        assert!(drifted.changed.iter().any(|path| path == "pack.json"));

        std::fs::remove_file(root.join("skills/index.json")).unwrap();
        let missing = check_knowledge_files(&root).unwrap();
        assert!(missing.missing.iter().any(|path| path == "skills/index.json"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn scenario_epoch_preserves_subseconds_and_rejects_invalid_leaps() {
        let epoch = parse_scenario_epoch(&json!("2000-01-01T00:00:00.750Z")).unwrap();
        assert_eq!(epoch.tai_nanoseconds(), 750_000_000);
        assert!(parse_scenario_epoch(&json!("2027-12-31T23:59:60Z")).is_err());
    }

    #[test]
    fn scenario_new_creates_an_empty_scenario() {
        let mut engine = sample_engine();
        let info = engine.execute("scenario.new", &json!({"name": "Blank"})).unwrap();
        assert_eq!(info.get("name").and_then(Value::as_str), Some("Blank"));
        let scenario = engine.scenario.as_ref().expect("scenario");
        assert_eq!(scenario.total_objects(), 0);
        assert!(scenario.satellites.is_empty() && scenario.facilities.is_empty() && scenario.targets.is_empty() && scenario.sensors.is_empty());
    }

    #[test]
    fn scenario_set_updates_fields_and_is_undoable() {
        let mut engine = sample_engine();
        let original = engine.execute("scenario.info", &Value::Null).unwrap();
        let original_name = original.get("name").and_then(Value::as_str).unwrap_or_default().to_string();
        let info = engine
            .execute(
                "scenario.set",
                &json!({
                    "name": "Mission X",
                    "epoch": "2026-02-01T00:00:00Z",
                    "duration": 120.0,
                    "centralBody": "moon",
                    "display": {"lengthUnit": "mi", "timeFormat": "utcg"}
                }),
            )
            .unwrap();
        assert_eq!(info.get("name").and_then(Value::as_str), Some("Mission X"));
        assert!(info.get("epoch").and_then(Value::as_str).unwrap_or_default().contains("2026-02-01"));
        assert_eq!(info.get("durationMinutes").and_then(Value::as_f64), Some(120.0));
        assert_eq!(info.get("centralBody").and_then(Value::as_str), Some("moon"));
        assert_eq!(info.get("lengthUnit").and_then(Value::as_str), Some("mi"));
        assert_eq!(info.get("timeFormat").and_then(Value::as_str), Some("utcg"));
        assert_eq!(info.get("minutes").and_then(Value::as_f64), Some(0.0));

        assert_eq!(engine.execute("edit.undo", &Value::Null).unwrap().get("undone").and_then(Value::as_bool), Some(true));
        let undone = engine.execute("scenario.info", &Value::Null).unwrap();
        assert_eq!(undone.get("name").and_then(Value::as_str), Some(original_name.as_str()));
        assert_eq!(undone.get("lengthUnit").and_then(Value::as_str), Some("km"));
    }

    #[test]
    fn scenario_set_rejects_invalid_parameters_without_mutating() {
        let mut engine = sample_engine();
        let name = engine.execute("scenario.info", &Value::Null).unwrap().get("name").and_then(Value::as_str).unwrap_or_default().to_string();
        assert!(engine.execute("scenario.set", &json!({})).is_err());
        assert!(engine.execute("scenario.set", &json!({"name": ""})).is_err());
        assert!(engine.execute("scenario.set", &json!({"epoch": "not-a-date"})).is_err());
        assert!(engine.execute("scenario.set", &json!({"duration": -1.0})).is_err());
        assert!(engine.execute("scenario.set", &json!({"centralBody": "mars"})).is_err());
        assert!(engine.execute("scenario.set", &json!({"lengthUnit": "parsec"})).is_err());
        assert!(engine.execute("scenario.set", &json!({"timeFormat": "nope"})).is_err());
        assert!(engine.execute("scenario.set", &json!({"display": {"lengthUnit": 5}})).is_err());
        let info = engine.execute("scenario.info", &Value::Null).unwrap();
        assert_eq!(info.get("name").and_then(Value::as_str), Some(name.as_str()), "failed sets must roll back");
    }

    #[test]
    fn object_visibility_can_be_set_queried_and_follows_rename() {
        let mut engine = sample_engine();
        let name = first_satellite(&engine);
        let hidden = engine.execute("object.visible", &json!({"name": name, "visible": false})).unwrap();
        assert_eq!(hidden.get("visible").and_then(Value::as_bool), Some(false));
        let queried = engine.execute("object.visible", &json!({"name": name})).unwrap();
        assert_eq!(queried.get("visible").and_then(Value::as_bool), Some(false));

        let list = engine.execute("object.list", &Value::Null).unwrap();
        assert_eq!(object_value(&list, &name).and_then(|object| object.get("visible")).and_then(Value::as_bool), Some(false));
        let info = engine.execute("object.info", &json!({"name": name})).unwrap();
        assert_eq!(info.get("visible").and_then(Value::as_bool), Some(false));

        engine.execute("object.visible", &json!({"name": name, "visible": true})).unwrap();
        assert_eq!(engine.execute("object.visible", &json!({"name": name})).unwrap().get("visible").and_then(Value::as_bool), Some(true));

        assert!(engine.execute("object.visible", &json!({"name": "NOPE"})).is_err());
        assert!(engine.execute("object.visible", &json!({"name": name, "visible": "yes"})).is_err());
        assert!(engine.execute("object.visible", &json!({})).is_err());

        engine.execute("object.visible", &json!({"name": name, "visible": false})).unwrap();
        let new_name = format!("{name}-2");
        engine.execute("object.rename", &json!({"name": name, "newName": new_name})).unwrap();
        assert_eq!(engine.execute("object.visible", &json!({"name": new_name})).unwrap().get("visible").and_then(Value::as_bool), Some(false));
        engine.execute("object.remove", &json!({"name": new_name})).unwrap();
        assert!(engine.execute("object.visible", &json!({"name": new_name})).is_err());
    }

    #[test]
    fn scenario_demo_adds_stations_target_sensor_and_access_settings() {
        let mut engine = sample_engine();
        let sample = engine.execute("scenario.info", &Value::Null).unwrap();
        assert_eq!(sample.get("name").and_then(Value::as_str), Some("Sample Scenario (historical TLE: 2026-11-08)"));
        assert_eq!(sample.get("objectCount").and_then(Value::as_u64), Some(2));

        let demo = engine.execute("scenario.demo", &Value::Null).unwrap();
        assert_eq!(demo.get("name").and_then(Value::as_str), Some("Demo Scenario (historical TLE: 2026-11-08)"));
        assert_eq!(demo.get("objectCount").and_then(Value::as_u64), Some(6));
        let names = demo.get("objects").and_then(Value::as_array).expect("objects");
        for name in ["ISS (ZARYA)", "Goldstone", "Madrid", "Target-A", "Goldstone Sensor"] {
            assert!(names.iter().any(|value| value.as_str() == Some(name)), "demo has {name}");
        }
        assert_eq!(demo.get("canUndo").and_then(Value::as_bool), Some(false));

        let list = engine.execute("object.list", &Value::Null).unwrap();
        let goldstone = object_value(&list, "Goldstone").expect("Goldstone");
        assert_eq!(goldstone.get("kind").and_then(Value::as_str), Some("facility"));
        assert_eq!(goldstone.get("latDeg").and_then(Value::as_f64), Some(35.426));
        assert_eq!(goldstone.get("lonDeg").and_then(Value::as_f64), Some(-116.89));
        let madrid = object_value(&list, "Madrid").expect("Madrid");
        assert_eq!(madrid.get("latDeg").and_then(Value::as_f64), Some(40.537));
        assert_eq!(madrid.get("lonDeg").and_then(Value::as_f64), Some(-4.249));
        let target = object_value(&list, "Target-A").expect("Target-A");
        assert_eq!(target.get("kind").and_then(Value::as_str), Some("target"));
        let sensor = object_value(&list, "Goldstone Sensor").expect("sensor");
        assert_eq!(sensor.get("kind").and_then(Value::as_str), Some("sensor"));
        assert_eq!(sensor.get("parent").and_then(Value::as_str), Some("Goldstone"));
        assert_eq!(sensor.get("fov").and_then(|fov| fov.get("type")).and_then(Value::as_str), Some("cone"));
        assert_eq!(sensor.get("fov").and_then(|fov| fov.get("halfAngleDeg")).and_then(Value::as_f64), Some(45.0));
        assert_eq!(sensor.get("boresight").and_then(|b| b.get("mode")).and_then(Value::as_str), Some("tracking"));
        assert_eq!(sensor.get("boresight").and_then(|b| b.get("target")).and_then(Value::as_str), Some("ISS (ZARYA)"));

        let access =
            engine.execute("access.compute", &json!({"from": "Goldstone", "to": "ISS (ZARYA)", "startMinutes": 0.0, "stopMinutes": 1.0})).unwrap();
        let settings = engine.execute("access.settings", &Value::Null).unwrap();
        assert_eq!(settings.get("stepSeconds").and_then(Value::as_f64), Some(30.0));
        assert_eq!(settings.get("toleranceSeconds").and_then(Value::as_f64), Some(0.5));
        assert_eq!(access.get("stepSeconds").and_then(Value::as_f64), Some(30.0));

        let sample_again = engine.execute("scenario.sample", &Value::Null).unwrap();
        assert_eq!(sample_again.get("name").and_then(Value::as_str), Some("Sample Scenario (historical TLE: 2026-11-08)"));
        assert_eq!(sample_again.get("objectCount").and_then(Value::as_u64), Some(2));
    }

    #[test]
    fn kernel_bodies_lists_each_segment_with_its_source() {
        let mut engine = Engine::new();
        assert!(engine.execute("kernel.bodies", &Value::Null).is_err());
        let dir = temp_dir();
        let first = dir.join("first.bsp");
        let second = dir.join("second.bsp");
        std::fs::write(&first, synthetic_spk()).unwrap();
        std::fs::write(&second, synthetic_spk()).unwrap();
        engine.execute("kernel.load", &fixture_kernel_params((first.display().to_string()).as_ref())).unwrap();
        engine.execute("kernel.load", &fixture_kernel_params((second.display().to_string()).as_ref())).unwrap();

        let bodies = engine.execute("kernel.bodies", &json!({"et": 0.0})).unwrap();
        assert_eq!(bodies.get("count").and_then(Value::as_u64), Some(2), "each source must remain visible: {bodies}");
        let body = bodies.get("bodies").and_then(Value::as_array).and_then(|bodies| bodies.first()).expect("body");
        assert_eq!(body.get("target").and_then(Value::as_i64), Some(42));
        assert_eq!(body.get("center").and_then(Value::as_i64), Some(0));
        assert_eq!(body.get("dataType").and_then(Value::as_i64), Some(9));
        let x = body.get("x").and_then(Value::as_f64).expect("x");
        assert!((x - 6950.0).abs() < 1.0, "interpolated x: {x}");
        assert_eq!(body.get("unit").and_then(Value::as_str), Some("km"));
        assert!(body.get("kernel").and_then(Value::as_str).unwrap_or_default().ends_with("first.bsp"));
        assert_eq!(body["sha256"], format!("{:x}", Sha256::digest(synthetic_spk())));
        assert_eq!(body["sourceKind"], "user-supplied");
        assert_eq!(body["velocityTimeScale"], "TDB");
        assert_eq!(body["coordinateConvention"], "unverified");

        let without_et = engine.execute("kernel.bodies", &Value::Null).unwrap();
        assert_eq!(without_et.get("count").and_then(Value::as_u64), Some(2));
        let outside = engine.execute("kernel.bodies", &json!({"et": 1000.0}));
        assert!(outside.is_err());
        assert!(outside.unwrap_err().to_string().contains("outside"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn verified_spk_preparation_is_isolated_and_rejects_changed_bytes() {
        let dir = temp_dir();
        let path = dir.join("verified.bsp");
        let data = synthetic_spk();
        std::fs::write(&path, &data).unwrap();
        let expected = format!("{:x}", Sha256::digest(&data));
        let mut engine = Engine::new();
        assert!(Engine::prepare_verified_spk(&path, &"0".repeat(64)).is_err());
        assert_eq!(engine.kernel_generation(), 0);
        let prepared = Engine::prepare_verified_spk(&path, &expected).unwrap();
        assert_eq!(engine.kernel_generation(), 0, "preparation must not mutate the engine");
        engine.install_verified_spk(prepared).unwrap();
        assert_eq!(engine.kernel_generation(), 1);
        let list = engine.execute("kernel.list", &Value::Null).unwrap();
        assert_eq!(list["kernels"][0]["sha256"], expected);
        let state = engine.execute("kernel.state", &json!({"target":42,"center":0,"et":0.0})).unwrap();
        assert!((state["x"].as_f64().unwrap() - 6950.0).abs() < 1.0);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn manual_spk_background_commit_rejects_stale_and_other_engines() {
        fn is_send<T: Send>() {}
        is_send::<ManualSpkLoad>();
        is_send::<PreparedManualSpk>();
        let dir = temp_dir();
        let path = dir.join("manual.bsp");
        let other = dir.join("managed.bsp");
        let data = synthetic_spk();
        std::fs::write(&path, &data).unwrap();
        std::fs::write(&other, &data).unwrap();
        let hash = format!("{:x}", Sha256::digest(&data));
        let mut engine = Engine::new();
        let ticket = engine.begin_manual_spk_load(&path, &hash).unwrap();
        let prepared = ticket.prepare().unwrap();
        assert_eq!(engine.kernel_generation(), 0);
        let mut foreign = Engine::new();
        assert!(foreign.finish_manual_spk_load(prepared).is_err());
        assert_eq!(foreign.kernel_generation(), 0);
        let prepared = engine.begin_manual_spk_load(&path, &hash).unwrap().prepare().unwrap();
        engine.install_verified_spk(Engine::prepare_verified_spk(&other, &hash).unwrap()).unwrap();
        assert!(matches!(engine.finish_manual_spk_load(prepared), Err(EngineError::StaleKernelLoad)));
        assert_eq!(engine.kernel_generation(), 1);
        let prepared = engine.begin_manual_spk_load(&path, &hash).unwrap().prepare().unwrap();
        let result = engine.finish_manual_spk_load(prepared).unwrap();
        assert_eq!(result["sourceKind"], "user-supplied");
        assert_eq!(result["integrity"], "content-matched");
        assert_eq!(engine.kernel_generation(), 2);
        let list = engine.execute("kernel.list", &Value::Null).unwrap();
        assert_eq!(list["kernels"][1]["loadOrigin"], "user-supplied");
        let prepared = engine.begin_manual_spk_load(&path, &hash).unwrap().prepare().unwrap();
        assert!(engine.finish_manual_spk_load(prepared).is_err());
        assert_eq!(engine.kernel_generation(), 2);
    }

    #[test]
    fn manual_spk_uses_command_transaction_and_rejects_forgery_and_budget() {
        let dir = temp_dir();
        let path = dir.join("manual.bsp");
        let data = synthetic_spk();
        std::fs::write(&path, &data).unwrap();
        let hash = format!("{:x}", Sha256::digest(&data));
        let mut sync = Engine::new();
        let sync_result = sync.execute("kernel.load", &json!({"path": path, "expectedKind":"spk", "sha256": hash})).unwrap();
        let mut background = Engine::new();
        let prepared = background.begin_manual_spk_load(&path, &hash).unwrap().prepare().unwrap();
        let result = background.finish_manual_spk_load(prepared).unwrap();
        assert_eq!(result, sync_result);
        assert_eq!(background.scenario_revision, sync.scenario_revision);
        let previous = background.scenario_revision;
        assert!(background.execute("kernel.load", &json!({"__preparedManualSpk":true})).is_err());
        let duplicate = background.begin_manual_spk_load(&path, &hash).unwrap().prepare().unwrap();
        assert!(background.finish_manual_spk_load(duplicate).is_err());
        assert_eq!(background.scenario_revision, previous);
        assert_eq!(background.kernel_generation(), 1);

        let mut full = Engine::new();
        for index in 0..MAX_LOADED_KERNELS {
            full.kernels.push(LoadedKernel {
                origin: KernelLoadOrigin::Manual,
                path: dir.join(format!("existing-{index}")),
                bytes: 1,
                text_sha256: None,
                data: KernelData::Lsk(Lsk::default()),
            });
        }
        let prepared = full.begin_manual_spk_load(&path, &hash).unwrap().prepare().unwrap();
        assert!(full.finish_manual_spk_load(prepared).is_err());
        assert_eq!(full.kernel_generation(), MAX_LOADED_KERNELS);
        assert_eq!(full.scenario_revision, 0);
        assert!(full.prepared_manual_spk.is_none());

        let mut over_budget = Engine::new();
        over_budget.kernels.push(LoadedKernel {
            origin: KernelLoadOrigin::Manual,
            path: dir.join("existing-budget"),
            bytes: MAX_KERNEL_RESIDENT_WEIGHT,
            text_sha256: None,
            data: KernelData::Lsk(Lsk::default()),
        });
        let prepared = over_budget.begin_manual_spk_load(&path, &hash).unwrap().prepare().unwrap();
        assert!(over_budget.finish_manual_spk_load(prepared).unwrap_err().to_string().contains("memory budget"));
        assert_eq!(over_budget.kernel_generation(), 1);
        assert_eq!(over_budget.scenario_revision, 0);
        assert!(over_budget.prepared_manual_spk.is_none());
    }

    #[test]
    fn manual_spk_rejects_wrong_bytes_and_type_without_mutation() {
        let dir = temp_dir();
        let path = dir.join("wrong.bsp");
        let bytes = b"KPL/LSK\n";
        std::fs::write(&path, bytes).unwrap();
        let hash = format!("{:x}", Sha256::digest(bytes));
        let engine = Engine::new();
        assert!(engine.begin_manual_spk_load(&path, "invalid").is_err());
        assert!(engine.begin_manual_spk_load(&path, &hash).unwrap().prepare().is_err());
        std::fs::write(&path, synthetic_spk()).unwrap();
        assert!(engine.begin_manual_spk_load(&path, &hash).unwrap().prepare().is_err());
        assert_eq!(engine.kernel_generation(), 0);
        assert_eq!(engine.scenario_revision, 0);
    }

    #[test]
    fn managed_duplicate_compares_saved_path_after_file_replacement() {
        let dir = temp_dir();
        let path = dir.join("replaced.bsp");
        let moved = dir.join("original.bsp");
        let bytes = synthetic_spk();
        std::fs::write(&path, &bytes).unwrap();
        let hash = format!("{:x}", Sha256::digest(&bytes));
        let mut engine = Engine::new();
        engine.install_verified_spk(Engine::prepare_verified_spk(&path, &hash).unwrap()).unwrap();
        std::fs::rename(&path, &moved).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        let prepared = Engine::prepare_verified_spk(&path, &hash).unwrap();
        assert!(engine.install_verified_spk(prepared).is_err());
        assert_eq!(engine.kernel_generation(), 1);
    }

    #[test]
    fn managed_install_never_overrides_an_existing_manual_spk() {
        let dir = temp_dir();
        let manual = dir.join("a-manual.bsp");
        let managed = dir.join("z-managed.bsp");
        let first = synthetic_spk();
        let mut second = first.clone();
        push_f64(&mut second, 8192 + 24 + 8, 8000.0);
        push_f64(&mut second, 8192 + 24 + 7 * 8 + 8, 7900.0);
        std::fs::write(&manual, &first).unwrap();
        std::fs::write(&managed, &second).unwrap();
        let mut engine = Engine::new();
        engine.execute("kernel.load", &fixture_kernel_params(&manual)).unwrap();
        let prepared = Engine::prepare_verified_spk(&managed, &format!("{:x}", Sha256::digest(&second))).unwrap();
        engine.install_verified_spk(prepared).unwrap();
        let state = engine.execute("kernel.state", &json!({"target":42,"center":0,"et":0.0})).unwrap();
        assert!((state["x"].as_f64().unwrap() - 6950.0).abs() < 1.0, "manual must retain priority: {state}");
    }

    #[test]
    fn verified_spk_order_is_independent_of_installation_order() {
        let dir = temp_dir();
        let data = synthetic_spk();
        let digest = format!("{:x}", Sha256::digest(&data));
        let first = dir.join("a.bsp");
        let second = dir.join("b.bsp");
        std::fs::write(&first, &data).unwrap();
        std::fs::write(&second, &data).unwrap();
        let mut engine = Engine::new();
        engine.install_verified_spk(Engine::prepare_verified_spk(&second, &digest).unwrap()).unwrap();
        engine.install_verified_spk(Engine::prepare_verified_spk(&first, &digest).unwrap()).unwrap();
        let list = engine.execute("kernel.list", &Value::Null).unwrap();
        assert!(list["kernels"][0]["path"].as_str().unwrap().ends_with("a.bsp"));
        assert!(list["kernels"][1]["path"].as_str().unwrap().ends_with("b.bsp"));
        assert_eq!(engine.kernel_generation(), 2);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn satellite_set_updates_tle_propagation_and_color_then_undoes() {
        let mut engine = sample_engine();
        let name = first_satellite(&engine);
        let original = engine.scenario.as_ref().and_then(|scenario| scenario.satellite(&name).ok()).expect("satellite");
        let original_line1 = original.orbit_source.tle().unwrap().line1.clone();
        let original_color = original.color;
        let info = engine
            .execute(
                "satellite.set",
                &json!({
                    "name": name,
                    "tle1": "1 24876U 97035A   24001.50000000  .00000000  00000-0  00000-0 0  9999",
                    "tle2": "2 24876  55.5000 200.0000 0050000 180.0000 180.0000  2.00560000 12345",
                    "propagator": "j2",
                    "color": [1, 2, 3]
                }),
            )
            .unwrap();
        assert_eq!(info.get("kind").and_then(Value::as_str), Some("satellite"));
        assert_eq!(info.get("propagator").and_then(Value::as_str), Some("j2"));
        assert_eq!(info.get("colorHex").and_then(Value::as_str), Some("#010203"));
        let satellite = engine.scenario.as_ref().and_then(|scenario| scenario.satellite(&name).ok()).expect("satellite");
        assert_eq!(satellite.orbit_source.tle().unwrap().line1, "1 24876U 97035A   24001.50000000  .00000000  00000-0  00000-0 0  9999");
        assert_eq!(satellite.orbit_source.tle_model().unwrap().0, Propagator::J2);

        assert_eq!(engine.execute("edit.undo", &Value::Null).unwrap().get("undone").and_then(Value::as_bool), Some(true));
        let undone = engine.scenario.as_ref().and_then(|scenario| scenario.satellite(&name).ok()).expect("satellite");
        assert_eq!(undone.orbit_source.tle().unwrap().line1, original_line1);
        assert_eq!(undone.orbit_source.tle_model().unwrap().0, Propagator::Sgp4);
        assert_eq!(undone.color, original_color);
    }

    #[test]
    fn satellite_set_rejects_invalid_input_without_mutating() {
        let mut engine = sample_engine();
        let name = first_satellite(&engine);
        let original = engine
            .scenario
            .as_ref()
            .and_then(|scenario| scenario.satellite(&name).ok())
            .expect("satellite")
            .orbit_source
            .tle()
            .unwrap()
            .line1
            .clone();
        assert!(engine.execute("satellite.set", &json!({})).is_err());
        assert!(engine.execute("satellite.set", &json!({"name": "NOPE"})).is_err());
        assert!(
            engine
                .execute("satellite.set", &json!({"name": name, "tle1": "1 24876U 97035A   24001.50000000  .00000000  00000-0  00000-0 0  9999"}))
                .is_err()
        );
        assert!(
            engine
                .execute("satellite.set", &json!({"name": name, "tle2": "2 24876  55.5000 200.0000 0050000 180.0000 180.0000  2.00560000 12345"}))
                .is_err()
        );
        assert!(engine.execute("satellite.set", &json!({"name": name, "tle1": "bad", "tle2": "bad"})).is_err());
        assert!(engine.execute("satellite.set", &json!({"name": name, "propagator": "warp"})).is_err());
        assert!(engine.execute("satellite.set", &json!({"name": name, "color": [300, 0, 0]})).is_err());
        assert!(engine.execute("satellite.set", &json!({"name": name})).is_err());
        let unchanged = engine.scenario.as_ref().and_then(|scenario| scenario.satellite(&name).ok()).expect("satellite");
        assert_eq!(unchanged.orbit_source.tle().unwrap().line1, original);
    }

    #[test]
    fn body_constants_use_independent_pck_precedence_and_record_sources() {
        let dir = temp_dir();
        let first = dir.join("first.tpc");
        let second = dir.join("second.tpc");
        std::fs::write(&first, "KPL/PCK\n\\begindata\nBODY399_GM = 398600.5\nBODY399_RADII = ( 3 2 1 )\n").unwrap();
        std::fs::write(&second, "KPL/PCK\n\\begindata\nBODY399_GM = 398601.5\n").unwrap();
        let mut engine = Engine::new();
        engine.execute("kernel.load", &fixture_kernel_params((first.display().to_string()).as_ref())).unwrap();
        engine.execute("kernel.load", &fixture_kernel_params((second.display().to_string()).as_ref())).unwrap();
        let constants = engine.body_constants(399).unwrap();
        assert_eq!(constants.radii.as_ref().unwrap().radii_km, [3.0, 2.0, 1.0]);
        assert_eq!(constants.gm.as_ref().unwrap().gm_km3_s2, 398601.5);
        assert_eq!(constants.radii.as_ref().unwrap().source.path, first.canonicalize().unwrap());
        assert_eq!(constants.gm.as_ref().unwrap().source.path, second.canonicalize().unwrap());
        assert_eq!(constants.gm.as_ref().unwrap().source.sha256, "3cce2cae75a3d790c08372be108bed74e3a4cec02411fdbfcd248823fc0d4f64");
        assert_eq!(constants.radii.as_ref().unwrap().source.sha256, "e5c807b973eda1a15dabdb42d06023ab2063da5513700326dd8ec8aea360e9ad");
        let result = engine.execute("kernel.constants", &json!({"body":399})).unwrap();
        assert_eq!(result["gm"]["value"].as_f64(), Some(398601.5));
        assert_eq!(result["radii"]["unit"].as_str(), Some("km"));
        let absent = engine.execute("kernel.constants", &json!({"body":999})).unwrap();
        assert!(absent["radii"].is_null() && absent["gm"].is_null());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn body_constants_reject_bad_high_priority_and_cross_kernel_append() {
        for value in ["(1 2)", "(1 2 -3)", "(1 2 3 4)", "'invalid'"] {
            let dir = temp_dir();
            let valid = dir.join("valid.tpc");
            let path = dir.join("bad.tpc");
            std::fs::write(&valid, "KPL/PCK\n\\begindata\nBODY399_RADII = ( 4 3 2 )\n").unwrap();
            std::fs::write(&path, format!("KPL/PCK\n\\begindata\nBODY399_RADII = {value}\n")).unwrap();
            let mut engine = Engine::new();
            engine.execute("kernel.load", &fixture_kernel_params((valid.display().to_string()).as_ref())).unwrap();
            engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
            assert!(engine.body_constants(399).is_err(), "{value}");
            std::fs::remove_dir_all(dir).unwrap();
        }
        let dir = temp_dir();
        let path = dir.join("append.tpc");
        std::fs::write(&path, "KPL/PCK\n\\begindata\nBODY399_RADII += ( 1 2 3 )\n").unwrap();
        let mut engine = Engine::new();
        assert!(engine.execute("kernel.load", &json!({"path":path.display().to_string()})).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn body_constants_reject_invalid_gm_and_oversized_text() {
        for value in ["0", "-2", "(1 2)", "'unknown'"] {
            let dir = temp_dir();
            let path = dir.join("bad-gm.tpc");
            std::fs::write(&path, format!("KPL/PCK\n\\begindata\nBODY399_GM = {value}\n")).unwrap();
            let mut engine = Engine::new();
            engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
            assert!(engine.body_constants(399).is_err(), "{value}");
            std::fs::remove_dir_all(dir).unwrap();
        }
        let dir = temp_dir();
        let path = dir.join("oversized.tpc");
        let file = std::fs::File::create(&path).unwrap();
        file.set_len(MAX_TEXT_KERNEL_BYTES + 1).unwrap();
        drop(file);
        let mut engine = Engine::new();
        assert!(engine.execute("kernel.load", &json!({"path":path.display().to_string()})).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    #[ignore = "requires external NAIF pck00011.tpc and gm_de440.tpc"]
    fn local_body_constants_have_naif_values_and_provenance() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kernels/naif").canonicalize().unwrap();
        let mut engine = Engine::new();
        for file in ["pck00011.tpc", "gm_de440.tpc"] {
            engine.execute("kernel.load", &fixture_kernel_params((root.join(file).display().to_string()).as_ref())).unwrap();
        }
        let earth = engine.body_constants(399).unwrap();
        assert!((earth.gm.as_ref().unwrap().gm_km3_s2 - 398_600.435_507_022_66).abs() < 1e-9);
        assert_eq!(earth.radii.as_ref().unwrap().radii_km, [6378.1366, 6378.1366, 6356.7519]);
        assert_eq!(earth.gm.as_ref().unwrap().source.sha256.len(), 64);
    }

    #[test]
    #[ignore = "requires external NAIF gm_de440.tpc"]
    fn local_mars_gm_binding_matches_pinned_naif_bytes() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kernels/naif/gm_de440.tpc");
        let mut engine = sample_engine();
        let result = engine
            .execute(
                "kernel.bind_gm",
                &json!({"path":path,"body":499,
            "sha256":"924ddf4fb9ead9fe8a1aa55780bcabde40b09d00065d58226e24b68d8092f140"}),
            )
            .unwrap();
        assert_eq!(result["variable"], "BODY499_GM");
        assert!((result["gm"].as_f64().unwrap() - 4.282837362069909E+04).abs() < 1e-9);
        assert_eq!(engine.verified_host_gm_with(BodyId::Mars, &engine.mission_snapshot().gm).unwrap().to_bits(), 4.282837362069909E+04_f64.to_bits());
    }

    #[test]
    fn kernel_trajectory_samples_synthetic_spk() {
        let dir = temp_dir();
        let path = dir.join("trajectory.bsp");
        std::fs::write(&path, synthetic_spk()).unwrap();
        let mut engine = Engine::new();
        engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
        let trajectory =
            engine.execute("kernel.trajectory", &json!({"target": 42, "center": 0, "startEt": -60.0, "stopEt": 60.0, "stepSeconds": 30.0})).unwrap();
        assert_eq!(trajectory.get("count").and_then(Value::as_u64), Some(5));
        assert_eq!(trajectory.get("frame").and_then(Value::as_i64), Some(1));
        assert_eq!(trajectory.get("unit").and_then(Value::as_str), Some("km"));
        let samples = trajectory.get("samples").and_then(Value::as_array).expect("samples");
        assert_eq!(samples.len(), 5);
        assert_eq!(samples.first().and_then(|sample| sample.get("et")).and_then(Value::as_f64), Some(-60.0));
        assert!((samples.first().and_then(|sample| sample.get("x")).and_then(Value::as_f64).unwrap_or(0.0) - 7000.0).abs() < 1e-6);
        assert_eq!(samples.last().and_then(|sample| sample.get("et")).and_then(Value::as_f64), Some(60.0));
        assert!((samples.last().and_then(|sample| sample.get("x")).and_then(Value::as_f64).unwrap_or(0.0) - 6900.0).abs() < 1e-6);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn kernel_trajectory_defaults_and_errors() {
        let mut engine = sample_engine();
        crate::time_fixture::load(&mut engine);
        let dir = temp_dir();
        let path = dir.join("trajectory.bsp");
        std::fs::write(&path, synthetic_spk()).unwrap();
        engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
        assert!(engine.execute("kernel.trajectory", &json!({"target": 42, "center": 0})).unwrap_err().to_string().contains("outside SPK coverage"));
        let defaults = engine.execute("kernel.trajectory", &json!({"target": 42, "center": 0, "startEt": -60.0})).unwrap();
        assert_eq!(defaults.get("startEt").and_then(Value::as_f64), Some(-60.0));
        assert_eq!(defaults.get("stopEt").and_then(Value::as_f64), Some(60.0));
        assert_eq!(defaults.get("stepSeconds").and_then(Value::as_f64), Some(60.0));
        assert_eq!(defaults.get("count").and_then(Value::as_u64), Some(3));

        assert!(engine.execute("kernel.trajectory", &json!({"center": 0})).is_err());
        assert!(engine.execute("kernel.trajectory", &json!({"target": 999, "center": 0})).is_err());
        assert!(engine.execute("kernel.trajectory", &json!({"target": 42, "center": 0, "stepSeconds": 0.0})).is_err());
        assert!(engine.execute("kernel.trajectory", &json!({"target": 42, "center": 0, "startEt": 10.0, "stopEt": 5.0})).is_err());
        assert!(
            engine.execute("kernel.trajectory", &json!({"target": 42, "center": 0, "startEt": -60.0, "stopEt": 60.0, "stepSeconds": 0.001})).is_err()
        );
        let outside = engine.execute("kernel.trajectory", &json!({"target": 42, "center": 0, "startEt": 1000.0, "stopEt": 1000.0}));
        assert!(outside.is_err());
        assert!(outside.unwrap_err().to_string().contains("outside"));

        let mut empty = Engine::new();
        assert!(empty.execute("kernel.trajectory", &json!({"target": 42, "center": 0})).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn kernel_trajectory_default_start_uses_the_scenario_epoch_in_spice_et() {
        let mut engine = sample_engine();
        crate::time_fixture::load(&mut engine);
        let epoch = engine.kernel_time_model().unwrap().model.epoch_from_et(20.0).unwrap();
        engine.scenario.as_mut().unwrap().epoch = epoch;
        engine.minutes = 0.0;
        let dir = temp_dir();
        let path = dir.join("trajectory-time.bsp");
        std::fs::write(&path, synthetic_spk()).unwrap();
        engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
        let trajectory = engine.execute("kernel.trajectory", &json!({"target": 42, "center": 0, "stepSeconds": 10.0})).unwrap();
        let start = trajectory.get("startEt").and_then(Value::as_f64).unwrap();
        assert!((start - 20.0).abs() < 1e-6, "expected ET 20, got {start}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    #[ignore = "requires local kernels/naif/de440s.bsp"]
    fn kernel_trajectory_de440s_smoke() {
        let Some(path) = naif_kernel("de440s.bsp") else {
            return;
        };
        let mut engine = Engine::new();
        engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
        let trajectory =
            engine.execute("kernel.trajectory", &json!({"target": 3, "center": 0, "startEt": 0.0, "stopEt": 3600.0, "stepSeconds": 600.0})).unwrap();
        assert_eq!(trajectory.get("count").and_then(Value::as_u64), Some(7));
    }
    fn standards_fixture() -> PathBuf {
        let dir = temp_dir();
        std::fs::write(dir.join("alpha.txt"), "alpha beta gamma standard text about NDM\n").unwrap();
        std::fs::write(dir.join("handbook.md"), "# Handbook\n\nrevised alpha guidance\n").unwrap();
        dir
    }

    #[test]
    fn standards_mount_status_search_and_get() {
        let mut engine = Engine::new();
        let status = engine.execute("standards.status", &Value::Null).unwrap();
        assert_eq!(status.get("mounted").and_then(Value::as_bool), Some(false));
        assert!(engine.execute("standards.search", &json!({"query": "alpha"})).is_err());
        assert!(engine.execute("standards.get", &json!({"path": "alpha.txt"})).is_err());

        let dir = standards_fixture();
        let mounted = engine.execute("standards.mount", &json!({"path": dir.display().to_string()})).unwrap();
        assert_eq!(mounted.get("mounted").and_then(Value::as_bool), Some(true));
        assert_eq!(mounted.get("documents").and_then(Value::as_u64), Some(2));
        let status = engine.execute("standards.status", &Value::Null).unwrap();
        assert_eq!(status.get("mounted").and_then(Value::as_bool), Some(true));
        assert_eq!(status.get("documents").and_then(Value::as_u64), Some(2));

        let search = engine.execute("standards.search", &json!({"query": "alpha", "limit": 5})).unwrap();
        assert!(search.get("count").and_then(Value::as_u64).unwrap_or(0) > 0, "search: {search}");
        let hit = search.get("hits").and_then(Value::as_array).and_then(|hits| hits.first()).expect("hit");
        let relative = hit.get("path").and_then(Value::as_str).expect("path").to_string();
        let sha256 = hit.get("sha256").and_then(Value::as_str).expect("sha").to_string();
        assert_eq!(sha256.len(), 64);

        let document = engine.execute("standards.get", &json!({"path": relative, "page": 3})).unwrap();
        assert_eq!(document.get("format").and_then(Value::as_str), Some("text"));
        assert_eq!(document.get("sha256").and_then(Value::as_str), Some(sha256.as_str()));
        assert!(document.get("textLength").and_then(Value::as_u64).unwrap_or(0) > 0);
        assert_eq!(document.get("citation").and_then(|c| c.get("page")).and_then(Value::as_u64), Some(3));
        let by_sha = engine.execute("standards.get", &json!({"sha256": sha256})).unwrap();
        assert_eq!(by_sha.get("path").and_then(Value::as_str), Some(relative.as_str()));

        assert!(engine.execute("standards.get", &json!({"path": "missing.txt"})).is_err());
        assert!(engine.execute("standards.get", &json!({})).is_err());
        assert!(engine.execute("standards.search", &json!({"query": "alpha", "limit": 0})).is_err());
        let file = dir.join("alpha.txt");
        assert!(engine.execute("standards.mount", &json!({"path": file.display().to_string()})).is_err());
        assert!(engine.execute("standards.mount", &json!({"path": dir.join("missing").display().to_string()})).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn ai_status_consent_and_mock_ask() {
        let mut engine = Engine::new();
        let status = engine.execute("ai.status", &Value::Null).unwrap();
        assert_eq!(status.get("enabled").and_then(Value::as_bool), Some(false));
        assert_eq!(status.get("provider").and_then(Value::as_str), Some("mock"));
        assert_eq!(status.get("consentRequired").and_then(Value::as_bool), Some(true));
        assert_eq!(status.get("standardsMounted").and_then(Value::as_bool), Some(false));

        let no_consent = engine.execute("ai.ask", &json!({"question": "alpha"}));
        assert!(no_consent.is_err());
        assert!(no_consent.unwrap_err().to_string().contains("consent"));
        let disabled = engine.execute("ai.ask", &json!({"question": "alpha", "consent": true}));
        assert!(disabled.is_err());
        assert!(disabled.unwrap_err().to_string().contains("AI is disabled"));
        assert!(engine.execute("ai.ask", &json!({"consent": true})).is_err());

        let dir = standards_fixture();
        engine.execute("standards.mount", &json!({"path": dir.display().to_string()})).unwrap();
        engine.set_ai_enabled(true);
        let answer = engine.execute("ai.ask", &json!({"question": "alpha", "consent": true})).unwrap();
        assert_eq!(answer.get("provider").and_then(Value::as_str), Some("mock"));
        assert_eq!(answer.get("enabled").and_then(Value::as_bool), Some(true));
        assert!(!answer.get("text").and_then(Value::as_str).unwrap_or_default().is_empty());
        let citations = answer.get("citations").and_then(Value::as_array).expect("citations");
        assert!(!citations.is_empty(), "answer: {answer}");
        assert!(citations.iter().all(|citation| citation.get("sha256").and_then(Value::as_str).map(str::len) == Some(64)));

        let no_evidence = engine.execute("ai.ask", &json!({"question": "zzzznotfound", "consent": true})).unwrap();
        assert_eq!(no_evidence.get("citations").and_then(Value::as_array).map(Vec::len), Some(0));
        assert!(no_evidence.get("text").and_then(Value::as_str).unwrap_or_default().contains("没有找到依据"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[cfg(test)]
mod m2_tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn sample() -> Engine {
        let mut engine = Engine::new();
        engine.execute("scenario.sample", &Value::Null).unwrap();
        engine
    }

    fn satellite(engine: &Engine) -> String {
        engine.scenario.as_ref().and_then(|scenario| scenario.satellites.first().map(|satellite| satellite.name.clone())).unwrap_or_default()
    }

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("stkcraft-engine-m2-{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn object_state_supports_frames_and_body() {
        let mut engine = sample();
        let name = satellite(&engine);
        let icrf = engine.execute("object.state", &json!({"name": name, "frame": "icrf", "minutes": 0.0})).unwrap();
        assert_eq!(icrf.get("frame").and_then(Value::as_str), Some("icrf"));
        assert_eq!(icrf.get("body").and_then(Value::as_str), Some("earth"));
        let radius = icrf
            .get("x")
            .and_then(Value::as_f64)
            .unwrap()
            .hypot(icrf.get("y").and_then(Value::as_f64).unwrap())
            .hypot(icrf.get("z").and_then(Value::as_f64).unwrap());
        assert!((6_000.0..100_000.0).contains(&radius), "radius {radius}");
        let ecef = engine.execute("object.state", &json!({"name": name, "frame": "ecef"})).unwrap();
        assert_eq!(ecef.get("frame").and_then(Value::as_str), Some("ecef"));
        let teme = engine.execute("object.state", &json!({"name": name, "frame": "teme"})).unwrap();
        assert_eq!(teme.get("frame").and_then(Value::as_str), Some("teme"));
        assert!(engine.execute("object.state", &json!({"name": name, "frame": "nope"})).is_err());
        assert!(engine.execute("object.state", &json!({"name": "NOPE"})).is_err());
    }

    #[test]
    fn frame_and_body_set_are_visible() {
        let mut engine = sample();
        let frame = engine.execute("frame.set", &json!({"frame": "ecef"})).unwrap();
        assert_eq!(frame.get("displayFrame").and_then(Value::as_str), Some("ecef"));
        let body = engine.execute("body.set", &json!({"body": "moon"})).unwrap();
        assert_eq!(body.get("centralBody").and_then(Value::as_str), Some("moon"));
        let info = engine.execute("scenario.info", &Value::Null).unwrap();
        assert_eq!(info.get("centralBody").and_then(Value::as_str), Some("moon"));
        assert_eq!(info.get("displayFrame").and_then(Value::as_str), Some("ecef"));
        let list = engine.execute("object.list", &Value::Null).unwrap();
        assert_eq!(list.get("centralBody").and_then(Value::as_str), Some("moon"));
        assert_eq!(list.get("displayFrame").and_then(Value::as_str), Some("ecef"));
        assert!(engine.execute("frame.set", &json!({"frame": "bogus"})).is_err());
        assert!(engine.execute("body.set", &json!({"body": "pluto"})).is_err());
        assert!(engine.execute("frame.set", &json!({})).is_err());
    }

    #[test]
    fn eop_set_accepts_optional_values_and_rejects_out_of_range() {
        let mut engine = sample();
        let set = engine.execute("eop.set", &json!({"ut1MinusUtcS": 0.2, "xp": 0.1, "yp": -0.1})).unwrap();
        let eop = set.get("eop").expect("eop");
        assert!((eop.get("ut1MinusUtcS").and_then(Value::as_f64).unwrap() - 0.2).abs() < 1e-12);
        assert!((eop.get("xpArcsec").and_then(Value::as_f64).unwrap() - 0.1).abs() < 1e-12);
        assert!(engine.execute("eop.set", &json!({"ut1MinusUtcS": 20.0})).is_err());
        assert!(engine.execute("eop.set", &json!({"xp": 5.0})).is_err());
        assert!(engine.execute("eop.set", &json!({"yp": "bad"})).is_err());
        let info = engine.execute("scenario.info", &Value::Null).unwrap();
        assert!(info.get("eop").and_then(Value::as_object).is_some());
        let name = satellite(&engine);
        assert!(engine.execute("object.state", &json!({"name": name, "frame": "ecef"})).is_ok());
    }

    #[test]
    fn facility_state_round_trips_through_frames() {
        let mut engine = sample();
        engine.execute("object.create.facility", &json!({"name": "FAC", "lat": 10.0, "lon": 20.0, "height": 0.5})).unwrap();
        let icrf = engine.execute("object.state", &json!({"name": "FAC", "frame": "icrf"})).unwrap();
        let ecef = engine.execute("object.state", &json!({"name": "FAC", "frame": "ecef"})).unwrap();
        for point in [&icrf, &ecef] {
            assert!(point.get("x").and_then(Value::as_f64).is_some());
            assert!(point.get("y").and_then(Value::as_f64).is_some());
            assert!(point.get("z").and_then(Value::as_f64).is_some());
        }
        let r = ecef
            .get("x")
            .and_then(Value::as_f64)
            .unwrap()
            .hypot(ecef.get("y").and_then(Value::as_f64).unwrap())
            .hypot(ecef.get("z").and_then(Value::as_f64).unwrap());
        assert!((6_300.0..6_500.0).contains(&r), "facility radius {r}");
    }

    #[test]
    fn v2_load_rejects_and_preserves_file() {
        let dir = temp_dir();
        let v3_path = dir.join("v3.stkcraft");
        let v2_path = dir.join("v2.stkcraft");
        let scenario = Scenario::sample();
        let v6 = String::from_utf8(scenario.to_json_bytes().unwrap()).unwrap();
        let mut value: Value = serde_json::from_str(&v6).unwrap();
        value["schemaVersion"] = json!(2);
        if let Some(map) = value.as_object_mut() {
            map.remove("centralBody");
            map.remove("displayFrame");
            map.remove("eop");
            map.remove("access");
        }
        for object in value["objects"].as_array_mut().unwrap() {
            if let Some(map) = object.as_object_mut() {
                map.remove("propagator");
                map.remove("hpop");
            }
        }
        std::fs::write(&v2_path, serde_json::to_vec(&value).unwrap()).unwrap();
        let mut engine = Engine::new();
        let before = std::fs::read(&v2_path).unwrap();
        assert!(engine.execute("scenario.load", &json!({"path": v2_path.display().to_string()})).is_err());
        assert_eq!(std::fs::read(&v2_path).unwrap(), before);
        assert!(!v3_path.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn sensor_state_inherits_host_and_unknown_is_an_error() {
        let mut engine = sample();
        engine.execute("object.create.facility", &json!({"name": "FAC", "lat": 0.0, "lon": 0.0, "height": 0.0})).unwrap();
        engine
            .execute("object.create.sensor", &json!({"name": "SENSOR", "parent": "FAC", "halfAngleDeg": 10.0, "azDeg": 0.0, "elDeg": 0.0}))
            .unwrap();
        let sensor = engine.execute("object.state", &json!({"name":"SENSOR"})).unwrap();
        let host = engine.execute("object.state", &json!({"name":"FAC"})).unwrap();
        for field in ["x", "y", "z", "vx", "vy", "vz"] {
            assert_eq!(sensor.get(field), host.get(field), "sensor host field {field}");
        }
        assert!(engine.execute("object.state", &json!({"name": "NOPE"})).is_err());
    }
}

#[cfg(test)]
mod m3_tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn sample() -> Engine {
        let mut engine = Engine::new();
        engine.execute("scenario.sample", &Value::Null).unwrap();
        engine
    }

    fn satellite(engine: &Engine) -> String {
        engine.scenario.as_ref().and_then(|scenario| scenario.satellites.first().map(|satellite| satellite.name.clone())).unwrap_or_default()
    }

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("stkcraft-engine-m3-{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn object_value<'a>(list: &'a Value, name: &str) -> Option<&'a Value> {
        list.get("objects")?.as_array()?.iter().find(|object| object.get("name").and_then(Value::as_str) == Some(name))
    }

    #[test]
    fn every_propagator_can_be_set_and_produces_state() {
        let mut engine = sample();
        let name = satellite(&engine);
        for propagator in ["sgp4", "twobody", "j2", "j4", "hpop"] {
            let params = if propagator == "hpop" {
                json!({"name": name, "propagator": propagator, "gravityDegree": 4, "drag": true, "srp": true, "thirdBody": true, "stepSeconds": 30.0, "dragCd": 2.5, "srpCr": 1.2, "areaM2": 12.5, "massKg": 750.0})
            } else {
                json!({"name": name, "propagator": propagator})
            };
            let set = engine.execute("propagator.set", &params).unwrap();
            assert_eq!(set.get("propagator").and_then(Value::as_str), Some(propagator));
            if propagator == "hpop" {
                let hpop = set.get("hpop").and_then(Value::as_object).expect("hpop");
                assert_eq!(hpop.get("dragCd").and_then(Value::as_f64), Some(2.5));
                assert_eq!(hpop.get("srpCr").and_then(Value::as_f64), Some(1.2));
                assert_eq!(hpop.get("areaM2").and_then(Value::as_f64), Some(12.5));
                assert_eq!(hpop.get("massKg").and_then(Value::as_f64), Some(750.0));
                assert_eq!(hpop.get("integrator").and_then(Value::as_str), Some("rk4"));
                assert_eq!(hpop.get("relTol").and_then(Value::as_f64), Some(1e-9));
                let list = engine.execute("object.list", &Value::Null).unwrap();
                let object = object_value(&list, &name).expect("satellite");
                let summary = object.get("hpop").and_then(Value::as_object).expect("hpop summary");
                assert!(summary.get("dragCd").and_then(Value::as_f64).is_some());
                let info = engine.execute("scenario.info", &Value::Null).unwrap();
                assert!(info.get("propagators").and_then(Value::as_array).is_some());
            }
            let state = engine.execute("object.state", &json!({"name": name, "minutes": 1.0})).unwrap();
            for key in ["x", "y", "z", "vx", "vy", "vz"] {
                assert!(state.get(key).and_then(Value::as_f64).is_some_and(f64::is_finite), "{propagator} missing {key}");
            }
            let list = engine.execute("object.list", &Value::Null).unwrap();
            let object = object_value(&list, &name).expect("satellite");
            assert_eq!(object.get("propagator").and_then(Value::as_str), Some(propagator));
        }
        let info = engine.execute("scenario.info", &Value::Null).unwrap();
        let propagators = info.get("propagators").and_then(Value::as_array).expect("propagators");
        let hpop_entry = propagators.iter().find(|entry| entry.get("propagator").and_then(Value::as_str) == Some("hpop")).expect("hpop entry");
        let hpop = hpop_entry.get("hpop").and_then(Value::as_object).expect("hpop summary");
        assert!(hpop.get("dragCd").and_then(Value::as_f64).is_some());
        assert!(hpop.get("massKg").and_then(Value::as_f64).is_some());
    }

    #[test]
    fn propagator_set_rejects_bad_values() {
        let mut engine = sample();
        let name = satellite(&engine);
        assert!(engine.execute("propagator.set", &json!({"name": name, "propagator": "nope"})).is_err());
        assert!(engine.execute("propagator.set", &json!({"name": "NOPE", "propagator": "sgp4"})).is_err());
        assert!(engine.execute("propagator.set", &json!({"name": name, "propagator": "hpop", "gravityDegree": 9})).is_err());
        assert!(engine.execute("propagator.set", &json!({"name": name, "propagator": "hpop", "stepSeconds": 0.0})).is_err());
        assert!(engine.execute("propagator.set", &json!({"name": name, "propagator": "hpop", "stepSeconds": 5_000.0})).is_err());
        assert!(engine.execute("propagator.set", &json!({"name": name, "propagator": "hpop", "drag": "yes"})).is_err());
        assert!(engine.execute("propagator.set", &json!({"name": name, "propagator": "hpop", "dragCd": -1.0})).is_err());
        assert!(engine.execute("propagator.set", &json!({"name": name, "propagator": "hpop", "srpCr": 11.0})).is_err());
        assert!(engine.execute("propagator.set", &json!({"name": name, "propagator": "hpop", "areaM2": -1.0})).is_err());
        assert!(engine.execute("propagator.set", &json!({"name": name, "propagator": "hpop", "massKg": 0.0})).is_err());
        assert!(engine.execute("propagator.set", &json!({"name": name, "propagator": "hpop", "integrator": "nope"})).is_err());
        assert!(engine.execute("propagator.set", &json!({"name": name, "propagator": "hpop", "integrator": 7})).is_err());
        assert!(engine.execute("propagator.set", &json!({"name": name, "propagator": "hpop", "relTol": 0.0})).is_err());
        assert!(engine.execute("propagator.set", &json!({"name": name, "propagator": "hpop", "relTol": 1e-2})).is_err());
        assert!(engine.execute("propagator.set", &json!({"name": name, "propagator": "j2", "gravityDegree": "bad"})).is_ok());
    }

    #[test]
    fn subpoint_is_in_range_for_satellite_and_ground_object() {
        let mut engine = sample();
        let name = satellite(&engine);
        let subpoint = engine.execute("object.subpoint", &json!({"name": name, "minutes": 1.0})).unwrap();
        let lat = subpoint.get("latDeg").and_then(Value::as_f64).expect("lat");
        let lon = subpoint.get("lonDeg").and_then(Value::as_f64).expect("lon");
        let alt = subpoint.get("altKm").and_then(Value::as_f64).expect("alt");
        assert!((-90.0..=90.0).contains(&lat));
        assert!((-180.0..=180.0).contains(&lon));
        assert!(alt > 100.0 && alt < 10_000.0);
        engine.execute("object.create.facility", &json!({"name": "FAC", "lat": 10.0, "lon": 20.0, "height": 0.5})).unwrap();
        let facility = engine.execute("object.subpoint", &json!({"name": "FAC"})).unwrap();
        assert_eq!(facility.get("latDeg").and_then(Value::as_f64), Some(10.0));
        assert_eq!(facility.get("lonDeg").and_then(Value::as_f64), Some(20.0));
        assert!(engine.execute("object.subpoint", &json!({"name": "NOPE"})).is_err());
    }

    #[test]
    fn propagator_set_is_undoable() {
        let mut engine = sample();
        let name = satellite(&engine);
        let before = engine.undo_len();
        engine.execute("propagator.set", &json!({"name": name, "propagator": "j4"})).unwrap();
        assert_eq!(engine.undo_len(), before + 1);
        assert_eq!(
            engine
                .scenario
                .as_ref()
                .and_then(|scenario| scenario.satellite(&name).ok())
                .and_then(|satellite| satellite.orbit_source.tle_model().map(|(model, _)| model)),
            Some(Propagator::J4)
        );
        engine.execute("edit.undo", &Value::Null).unwrap();
        assert_eq!(
            engine
                .scenario
                .as_ref()
                .and_then(|scenario| scenario.satellite(&name).ok())
                .and_then(|satellite| satellite.orbit_source.tle_model().map(|(model, _)| model)),
            Some(Propagator::Sgp4)
        );
        engine.execute("edit.redo", &Value::Null).unwrap();
        assert_eq!(
            engine
                .scenario
                .as_ref()
                .and_then(|scenario| scenario.satellite(&name).ok())
                .and_then(|satellite| satellite.orbit_source.tle_model().map(|(model, _)| model)),
            Some(Propagator::J4)
        );
    }

    #[test]
    fn schema_v10_round_trips_and_v3_is_rejected() {
        let dir = temp_dir();
        let path = dir.join("m3.stkcraft");
        let mut engine = sample();
        let name = satellite(&engine);
        engine.execute("propagator.set", &json!({"name": name, "propagator": "hpop", "gravityDegree": 4, "stepSeconds": 45.0})).unwrap();
        let saved = engine.execute("scenario.save", &json!({"path": path.display().to_string()})).unwrap();
        assert_eq!(saved.get("schemaVersion").and_then(Value::as_u64), Some(11));
        let mut loaded = Engine::new();
        loaded.execute("scenario.load", &json!({"path": path.display().to_string()})).unwrap();
        assert_eq!(
            loaded
                .scenario
                .as_ref()
                .and_then(|scenario| scenario.satellite(&name).ok())
                .and_then(|satellite| satellite.orbit_source.tle_model().map(|(model, _)| model)),
            Some(Propagator::Hpop)
        );

        let text = std::fs::read_to_string(&path).unwrap();
        let mut value: Value = serde_json::from_str(&text).unwrap();
        value["schemaVersion"] = json!(3);
        for object in value["objects"].as_array_mut().unwrap() {
            if let Some(map) = object.as_object_mut() {
                map.remove("propagator");
                map.remove("hpop");
            }
        }
        let v3_path = dir.join("v3.stkcraft");
        std::fs::write(&v3_path, serde_json::to_vec(&value).unwrap()).unwrap();
        let before = std::fs::read(&v3_path).unwrap();
        let mut migrated = Engine::new();
        assert!(migrated.execute("scenario.load", &json!({"path": v3_path.display().to_string()})).is_err());
        assert_eq!(std::fs::read(&v3_path).unwrap(), before);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[cfg(test)]
mod m3_config_tests {
    use super::*;

    fn sample() -> Engine {
        let mut engine = Engine::new();
        engine.execute("scenario.sample", &Value::Null).unwrap();
        engine
    }

    fn satellite(engine: &Engine) -> String {
        engine.scenario.as_ref().and_then(|scenario| scenario.satellites.first().map(|satellite| satellite.name.clone())).unwrap_or_default()
    }

    #[test]
    fn custom_drag_config_changes_hpop_trajectory() {
        let mut engine = sample();
        let name = satellite(&engine);
        engine
            .execute(
                "propagator.set",
                &json!({"name": name, "propagator": "hpop", "gravityDegree": 0, "drag": true, "stepSeconds": 10.0, "dragCd": 0.0, "areaM2": 20.0, "massKg": 1000.0}),
            )
            .unwrap();
        let baseline = engine.execute("object.state", &json!({"name": name, "minutes": 60.0})).unwrap();
        engine
            .execute(
                "propagator.set",
                &json!({"name": name, "propagator": "hpop", "gravityDegree": 0, "drag": true, "stepSeconds": 10.0, "dragCd": 5.0, "areaM2": 1000000.0, "massKg": 1.0}),
            )
            .unwrap();
        let custom = engine.execute("object.state", &json!({"name": name, "minutes": 60.0})).unwrap();
        let delta = |key: &str| custom.get(key).and_then(Value::as_f64).unwrap_or(0.0) - baseline.get(key).and_then(Value::as_f64).unwrap_or(0.0);
        let distance = delta("x").hypot(delta("y")).hypot(delta("z"));
        assert!(distance > 1e-12, "drag configuration must change the trajectory, delta {distance} km");
    }

    #[test]
    fn custom_config_echoes_and_undoes() {
        let mut engine = sample();
        let name = satellite(&engine);
        let set = engine
            .execute("propagator.set", &json!({"name": name, "propagator": "hpop", "dragCd": 3.0, "srpCr": 1.1, "areaM2": 50.0, "massKg": 500.0, "integrator": "rkf45", "relTol": 1e-10}))
            .unwrap();
        let hpop = set.get("hpop").and_then(Value::as_object).expect("hpop");
        assert_eq!(hpop.get("dragCd").and_then(Value::as_f64), Some(3.0));
        assert_eq!(hpop.get("srpCr").and_then(Value::as_f64), Some(1.1));
        assert_eq!(hpop.get("areaM2").and_then(Value::as_f64), Some(50.0));
        assert_eq!(hpop.get("massKg").and_then(Value::as_f64), Some(500.0));
        assert_eq!(hpop.get("integrator").and_then(Value::as_str), Some("rkf45"));
        assert_eq!(hpop.get("relTol").and_then(Value::as_f64), Some(1e-10));
        assert!(engine.execute("object.state", &json!({"name": name, "minutes": 1.0})).is_ok());
        engine.execute("edit.undo", &Value::Null).unwrap();
        let after = engine
            .scenario
            .as_ref()
            .and_then(|scenario| scenario.satellite(&name).ok())
            .and_then(|satellite| satellite.orbit_source.tle_model().and_then(|(_, hpop)| hpop));
        assert!(after.is_none());
    }
}

#[cfg(test)]
mod m4_tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn sample() -> Engine {
        let mut engine = Engine::new();
        engine.execute("scenario.sample", &Value::Null).unwrap();
        engine
    }

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("stkcraft-engine-m4-{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn object(engine: &mut Engine, name: &str) -> Value {
        engine.execute("object.info", &json!({"name": name})).unwrap()
    }

    #[test]
    fn facility_and_target_setters_and_info() {
        let mut engine = sample();
        engine.execute("object.create.facility", &json!({"name": "FAC", "lat": 10.0, "lon": 20.0, "height": 0.5})).unwrap();
        let info = object(&mut engine, "FAC");
        assert_eq!(info.get("kind").and_then(Value::as_str), Some("facility"));
        assert_eq!(info.get("latDeg").and_then(Value::as_f64), Some(10.0));
        assert_eq!(info.get("elevationMaskDeg").and_then(Value::as_f64), Some(0.0));

        engine.execute("facility.set", &json!({"name": "FAC", "lat": 11.0, "elevationMaskDeg": 10.0, "color": [9, 8, 7]})).unwrap();
        let info = object(&mut engine, "FAC");
        assert_eq!(info.get("latDeg").and_then(Value::as_f64), Some(11.0));
        assert_eq!(info.get("elevationMaskDeg").and_then(Value::as_f64), Some(10.0));
        assert_eq!(info.get("color").and_then(Value::as_array).map(Vec::len), Some(3));
        assert!(engine.execute("facility.set", &json!({"name": "FAC", "elevationMaskDeg": 91.0})).is_err());
        assert!(engine.execute("facility.set", &json!({"name": "FAC", "color": [1, 2]})).is_err());
        assert!(engine.execute("facility.set", &json!({"name": "FAC", "color": [1, 2, 300]})).is_err());

        engine.execute("object.create.target", &json!({"name": "TGT", "lat": 1.0, "lon": 2.0, "height": 0.1})).unwrap();
        engine.execute("target.set", &json!({"name": "TGT", "lon": 3.0, "elevationMaskDeg": 5.0})).unwrap();
        let info = object(&mut engine, "TGT");
        assert_eq!(info.get("lonDeg").and_then(Value::as_f64), Some(3.0));
        assert_eq!(info.get("elevationMaskDeg").and_then(Value::as_f64), Some(5.0));
    }

    #[test]
    fn sensor_set_fov_and_boresight() {
        let mut engine = sample();
        engine.execute("object.create.facility", &json!({"name": "FAC", "lat": 10.0, "lon": 20.0, "height": 0.5})).unwrap();
        engine.execute("object.create.target", &json!({"name": "TGT", "lat": 1.0, "lon": 2.0, "height": 0.1})).unwrap();
        engine
            .execute(
                "object.create.sensor",
                &json!({"name": "SENSOR", "parent": "FAC", "fovType": "rect", "halfWidthDeg": 20.0, "halfHeightDeg": 10.0, "boresight": "tracking", "target": "TGT"}),
            )
            .unwrap();
        let info = object(&mut engine, "SENSOR");
        assert_eq!(info.get("kind").and_then(Value::as_str), Some("sensor"));
        assert_eq!(info.get("fov").and_then(|fov| fov.get("type")).and_then(Value::as_str), Some("rect"));
        assert_eq!(info.get("boresight").and_then(|b| b.get("mode")).and_then(Value::as_str), Some("tracking"));
        assert_eq!(info.get("halfAngleDeg").and_then(Value::as_f64), Some(20.0));

        engine
            .execute(
                "sensor.set",
                &json!({"name": "SENSOR", "fovType": "cone", "halfAngleDeg": 30.0, "boresight": "fixed", "azDeg": 45.0, "elDeg": 10.0}),
            )
            .unwrap();
        let info = object(&mut engine, "SENSOR");
        assert_eq!(info.get("fov").and_then(|fov| fov.get("type")).and_then(Value::as_str), Some("cone"));
        assert_eq!(info.get("fov").and_then(|fov| fov.get("halfAngleDeg")).and_then(Value::as_f64), Some(30.0));
        assert_eq!(info.get("boresight").and_then(|b| b.get("mode")).and_then(Value::as_str), Some("fixed"));
        assert_eq!(info.get("azDeg").and_then(Value::as_f64), Some(45.0));

        assert!(engine.execute("sensor.set", &json!({"name": "SENSOR", "fovType": "rect", "halfWidthDeg": 1.0})).is_err());
        assert!(engine.execute("sensor.set", &json!({"name": "SENSOR", "boresight": "tracking", "target": "NOPE"})).is_err());
        assert!(engine.execute("sensor.set", &json!({"name": "SENSOR", "boresight": "tracking", "target": "SENSOR"})).is_err());
        assert!(engine.execute("sensor.set", &json!({"name": "SENSOR"})).is_err());
        assert!(engine.execute("sensor.set", &json!({"name": "NOPE", "fovType": "cone", "halfAngleDeg": 10.0})).is_err());
    }

    #[test]
    fn sensor_set_is_undoable() {
        let mut engine = sample();
        engine.execute("object.create.facility", &json!({"name": "FAC", "lat": 0.0, "lon": 0.0, "height": 0.0})).unwrap();
        engine
            .execute("object.create.sensor", &json!({"name": "SENSOR", "parent": "FAC", "halfAngleDeg": 10.0, "azDeg": 0.0, "elDeg": 0.0}))
            .unwrap();
        engine.execute("sensor.set", &json!({"name": "SENSOR", "fovType": "cone", "halfAngleDeg": 30.0})).unwrap();
        assert_eq!(object(&mut engine, "SENSOR").get("halfAngleDeg").and_then(Value::as_f64), Some(30.0));
        engine.execute("edit.undo", &Value::Null).unwrap();
        assert_eq!(object(&mut engine, "SENSOR").get("halfAngleDeg").and_then(Value::as_f64), Some(10.0));
    }

    #[test]
    fn v4_legacy_sensor_is_rejected() {
        let dir = temp_dir();
        let path = dir.join("v5.stkcraft");
        let v4_path = dir.join("v4.stkcraft");
        let mut engine = sample();
        engine.execute("object.create.facility", &json!({"name": "FAC", "lat": 0.0, "lon": 0.0, "height": 0.0})).unwrap();
        engine
            .execute("object.create.sensor", &json!({"name": "SENSOR", "parent": "FAC", "halfAngleDeg": 25.0, "azDeg": 10.0, "elDeg": 5.0}))
            .unwrap();
        engine.execute("scenario.save", &json!({"path": path.display().to_string()})).unwrap();
        let mut value: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        value["schemaVersion"] = json!(4);
        for object in value["objects"].as_array_mut().unwrap() {
            if object.get("kind").and_then(Value::as_str) == Some("sensor") {
                object["halfAngleDeg"] = json!(25.0);
                object["azDeg"] = json!(10.0);
                object["elDeg"] = json!(5.0);
                if let Some(map) = object.as_object_mut() {
                    map.remove("fov");
                    map.remove("boresight");
                }
            }
            if let Some(map) = object.as_object_mut() {
                map.remove("elevationMaskDeg");
            }
        }
        std::fs::write(&v4_path, serde_json::to_vec(&value).unwrap()).unwrap();
        let before = std::fs::read(&v4_path).unwrap();
        let mut loaded = Engine::new();
        assert!(loaded.execute("scenario.load", &json!({"path": v4_path.display().to_string()})).is_err());
        assert_eq!(std::fs::read(&v4_path).unwrap(), before);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[cfg(test)]
mod m5_tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn sample() -> Engine {
        let mut engine = Engine::new();
        engine.execute("scenario.sample", &Value::Null).unwrap();
        engine
    }

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("stkcraft-engine-m5-{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn facility_under_iss(engine: &mut Engine) {
        let subpoint = engine.execute("object.subpoint", &json!({"name": "ISS (ZARYA)", "minutes": 0.0})).unwrap();
        let lat = subpoint.get("latDeg").and_then(Value::as_f64).expect("lat");
        let lon = subpoint.get("lonDeg").and_then(Value::as_f64).expect("lon");
        engine.execute("object.create.facility", &json!({"name": "GS", "lat": lat, "lon": lon, "height": 0.0})).unwrap();
    }

    #[test]
    fn access_settings_read_modify_and_validate() {
        let mut engine = sample();
        let defaults = engine.execute("access.settings", &Value::Null).unwrap();
        assert_eq!(defaults.get("stepSeconds").and_then(Value::as_f64), Some(60.0));
        assert_eq!(defaults.get("toleranceSeconds").and_then(Value::as_f64), Some(1.0));
        let changed = engine.execute("access.settings", &json!({"stepSeconds": 10.0, "toleranceSeconds": 0.5})).unwrap();
        assert_eq!(changed.get("stepSeconds").and_then(Value::as_f64), Some(10.0));
        assert_eq!(changed.get("toleranceSeconds").and_then(Value::as_f64), Some(0.5));
        assert!(engine.execute("access.settings", &json!({"stepSeconds": 0.0})).is_err());
        assert!(engine.execute("access.settings", &json!({"stepSeconds": 60.0, "toleranceSeconds": 61.0})).is_err());
        engine.execute("edit.undo", &Value::Null).unwrap();
        let after = engine.execute("access.settings", &Value::Null).unwrap();
        assert_eq!(after.get("stepSeconds").and_then(Value::as_f64), Some(60.0));
    }

    #[test]
    fn access_compute_finds_window_and_is_deterministic() {
        let mut engine = sample();
        facility_under_iss(&mut engine);
        let request = json!({"from": "GS", "to": "ISS (ZARYA)", "startMinutes": -2.0, "stopMinutes": 2.0, "constraints": [{"type": "minElevation", "minElevationDeg": 5.0}]});
        let first = engine.execute("access.compute", &request).unwrap();
        let second = engine.execute("access.compute", &request).unwrap();
        assert_eq!(first, second);
        assert!(first.get("count").and_then(Value::as_u64).unwrap_or(0) > 0);
        let windows = first.get("windows").and_then(Value::as_array).expect("windows");
        assert!(!windows.is_empty());
        assert!(windows[0].get("startMinutes").and_then(Value::as_f64).is_some());
        assert!(windows[0].get("endMinutes").and_then(Value::as_f64).is_some());
    }

    #[test]
    fn access_compute_empty_window_and_constraint_variants() {
        let mut engine = sample();
        facility_under_iss(&mut engine);
        let empty = engine.execute("access.compute", &json!({"from": "GS", "to": "ISS (ZARYA)", "startMinutes": -2.0, "stopMinutes": 2.0, "constraints": [{"type": "range", "minKm": 0.0, "maxKm": 0.001}]})).unwrap();
        assert_eq!(empty.get("count").and_then(Value::as_u64), Some(0));
        let variants = json!([
            {"type": "los"},
            {"type": "cone", "halfAngleDeg": 180.0},
            {"type": "rect", "halfWidthDeg": 180.0, "halfHeightDeg": 180.0},
            {"type": "tracking"},
            {"type": "range", "minKm": 0.0, "maxKm": 100000.0},
            {"type": "minElevation", "minElevationDeg": -90.0}
        ]);
        assert!(
            engine
                .execute(
                    "access.compute",
                    &json!({"from": "GS", "to": "ISS (ZARYA)", "startMinutes": -1.0, "stopMinutes": 1.0, "constraints": variants})
                )
                .is_ok()
        );
        assert!(engine.execute("access.compute", &json!({"from": "GS", "to": "GS", "startMinutes": -1.0, "stopMinutes": 1.0})).is_err());
        assert!(engine.execute("access.compute", &json!({"from": "GS", "to": "NOPE", "startMinutes": -1.0, "stopMinutes": 1.0})).is_err());
        assert!(engine.execute("access.compute", &json!({"from": "GS", "to": "ISS (ZARYA)", "constraints": [{"type": "unknown"}]})).is_err());
        assert!(
            engine
                .execute(
                    "access.compute",
                    &json!({"from": "GS", "to": "ISS (ZARYA)", "constraints": [{"type": "minElevation", "minElevationDeg": 91.0}]})
                )
                .is_err()
        );
        assert!(engine.execute("access.compute", &json!({"from": "GS", "to": "ISS (ZARYA)", "startMinutes": 2.0, "stopMinutes": 1.0})).is_err());
    }

    #[test]
    fn unloaded_scenario_access_is_an_error() {
        let mut engine = Engine::new();
        assert!(engine.execute("access.settings", &Value::Null).is_err());
        assert!(engine.execute("access.compute", &json!({"from": "A", "to": "B"})).is_err());
    }

    #[test]
    fn v5_file_is_rejected() {
        let dir = temp_dir();
        let path = dir.join("v6.stkcraft");
        let v5_path = dir.join("v5.stkcraft");
        let mut engine = sample();
        engine.execute("access.settings", &json!({"stepSeconds": 15.0, "toleranceSeconds": 0.5})).unwrap();
        engine.execute("scenario.save", &json!({"path": path.display().to_string()})).unwrap();
        let mut value: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        value["schemaVersion"] = json!(5);
        if let Some(map) = value.as_object_mut() {
            map.remove("access");
        }
        std::fs::write(&v5_path, serde_json::to_vec(&value).unwrap()).unwrap();
        let before = std::fs::read(&v5_path).unwrap();
        let mut loaded = Engine::new();
        assert!(loaded.execute("scenario.load", &json!({"path": v5_path.display().to_string()})).is_err());
        assert_eq!(std::fs::read(&v5_path).unwrap(), before);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[cfg(test)]
mod m9_tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    const TLE1: &str = "1 25544U 98067A   24001.50000000  .00016717  00000-0  30000-3 0  9999";
    const TLE2: &str = "2 25544  51.6400 100.0000 0005000  90.0000 270.0000 15.50000000 12345";

    fn fixture(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("stkcraft-engine-sc-{}-{}-{label}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(dir: &Path, name: &str, text: &str) {
        fs::write(dir.join(name), text).unwrap();
    }

    fn clean_fixture(label: &str) -> PathBuf {
        let dir = fixture(label);
        write(
            &dir,
            "Demo.sc",
            "stk.v.12.0\nBEGIN Scenario\n Name \"Imported Demo\"\n BeginTime \"1 Jan 2026 00:00:00.000\"\n EndTime \"1 Jan 2026 01:00:00.000\"\nEND Scenario\n",
        );
        write(
            &dir,
            "Sat1.sat",
            &format!("stk.v.12.0\nBEGIN Satellite\n Name \"Sat1\"\n Propagator \"SGP4\"\n TLE1 \"{TLE1}\"\n TLE2 \"{TLE2}\"\nEND Satellite\n"),
        );
        write(&dir, "Gs.fac", "stk.v.12.0\nBEGIN Facility\n Name \"Gs\"\n Latitude 10.0\n Longitude 20.0\n Height 0.2\nEND Facility\n");
        write(&dir, "Tgt.tgt", "stk.v.12.0\nBEGIN Target\n Name \"Tgt\"\n Latitude -5.0\n Longitude 30.0\nEND Target\n");
        write(
            &dir,
            "Sensor1.sen",
            "stk.v.12.0\nBEGIN Sensor\n Name \"Sensor1\"\n Parent \"Sat1\"\n HalfAngle 12.0\n Azimuth 10.0\n Elevation 5.0\nEND Sensor\n",
        );
        write(&dir, "Workbook.wb", "recorded only\n");
        dir
    }

    #[test]
    fn report_only_scan_does_not_replace_scenario() {
        let dir = clean_fixture("report");
        let mut engine = Engine::new();
        engine.execute("scenario.sample", &Value::Null).unwrap();
        let report = engine.execute("scenario.import.sc", &json!({"path": dir.display().to_string()})).unwrap();
        assert_eq!(report.get("fidelity").and_then(Value::as_str), Some("A"));
        assert_eq!(report.get("imported").and_then(Value::as_bool), Some(false));
        assert_eq!(report.get("counts").and_then(|counts| counts.get("objects")).and_then(Value::as_u64), Some(4));
        let objects = report.get("objects").and_then(Value::as_array).unwrap();
        let satellite = objects.iter().find(|object| object.get("name").and_then(Value::as_str) == Some("Sat1")).unwrap();
        assert_eq!(satellite.get("kind").and_then(Value::as_str), Some("satellite"));
        assert_eq!(satellite.get("importable").and_then(Value::as_bool), Some(true));
        let sensor = objects.iter().find(|object| object.get("name").and_then(Value::as_str) == Some("Sensor1")).unwrap();
        assert_eq!(sensor.get("parent").and_then(Value::as_str), Some("Sat1"));
        assert!(
            report
                .get("unknownItems")
                .and_then(Value::as_array)
                .unwrap()
                .iter()
                .any(|item| item.get("kind").and_then(Value::as_str) == Some("workbook"))
        );
        let info = engine.execute("scenario.info", &Value::Null).unwrap();
        assert_eq!(info.get("name").and_then(Value::as_str), Some("Sample Scenario (historical TLE: 2026-11-08)"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn import_replaces_scenario_with_object_tree() {
        let dir = clean_fixture("import");
        let mut engine = Engine::new();
        let report = engine.execute("scenario.import.sc", &json!({"path": dir.display().to_string(), "import": true})).unwrap();
        assert_eq!(report.get("imported").and_then(Value::as_bool), Some(true));
        assert_eq!(report.get("importedObjects").and_then(Value::as_u64), Some(4));
        assert_eq!(report.get("fidelity").and_then(Value::as_str), Some("A"));
        let info = engine.execute("scenario.info", &Value::Null).unwrap();
        assert_eq!(info.get("name").and_then(Value::as_str), Some("Imported Demo"));
        assert_eq!(info.get("objectCount").and_then(Value::as_u64), Some(4));
        let objects = engine.execute("object.list", &Value::Null).unwrap();
        assert_eq!(objects.get("count").and_then(Value::as_u64), Some(4));
        let state = engine.execute("satellite.state", &json!({"name": "Sat1", "minutes": 0.0})).unwrap();
        assert!(state.get("x").and_then(Value::as_f64).is_some());
        assert!(!engine.can_undo(), "import starts a fresh history");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn import_errors_are_clean_and_do_not_mutate() {
        let dir = fixture("errors");
        write(
            &dir,
            "Empty.sc",
            "stk.v.12.0\nBEGIN Scenario\n Name \"Empty\"\n BeginTime \"2026-01-01T00:00:00Z\"\n EndTime \"2026-01-01T01:00:00Z\"\nEND Scenario\n",
        );
        let mut engine = Engine::new();
        engine.execute("scenario.sample", &Value::Null).unwrap();
        assert!(engine.execute("scenario.import.sc", &json!({"path": dir.display().to_string(), "import": true})).is_err());
        let info = engine.execute("scenario.info", &Value::Null).unwrap();
        assert_eq!(info.get("name").and_then(Value::as_str), Some("Sample Scenario (historical TLE: 2026-11-08)"));
        assert!(engine.execute("scenario.import.sc", &json!({"path": dir.join("missing").display().to_string()})).is_err());
        assert!(engine.execute("scenario.import.sc", &json!({})).is_err());
        let report = engine.execute("scenario.import.sc", &json!({"path": dir.display().to_string()})).unwrap();
        assert_eq!(report.get("fidelity").and_then(Value::as_str), Some("C"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn degraded_fixture_reports_unknowns_and_imports_what_it_can() {
        let dir = clean_fixture("degraded");
        write(&dir, "Notes.txt", "unstructured notes\n");
        write(&dir, "Partial.sat", "stk.v.12.0\nBEGIN Satellite\n Name \"Partial\"\nEND Satellite\n");
        let mut engine = Engine::new();
        let report = engine.execute("scenario.import.sc", &json!({"path": dir.display().to_string()})).unwrap();
        assert_eq!(report.get("fidelity").and_then(Value::as_str), Some("B"));
        assert!(
            report
                .get("unknownItems")
                .and_then(Value::as_array)
                .unwrap()
                .iter()
                .any(|item| item.get("kind").and_then(Value::as_str) == Some("unknownFile"))
        );
        let imported = engine.execute("scenario.import.sc", &json!({"path": dir.display().to_string(), "import": true})).unwrap();
        assert_eq!(imported.get("importedObjects").and_then(Value::as_u64), Some(4));
        assert!(
            imported
                .get("importIssues")
                .and_then(Value::as_array)
                .unwrap()
                .iter()
                .any(|issue| issue.as_str().is_some_and(|issue| issue.contains("Partial")))
        );
        let _ = fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod body_engine_tests {
    use super::*;

    fn object_value<'a>(list: &'a Value, name: &str) -> Option<&'a Value> {
        list.get("objects")?.as_array()?.iter().find(|object| object.get("name").and_then(Value::as_str) == Some(name))
    }

    fn sample_engine() -> Engine {
        let mut engine = Engine::new();
        engine.execute("scenario.sample", &Value::Null).unwrap();
        engine
    }

    #[test]
    fn cross_body_objects_and_global_state() {
        let mut engine = sample_engine();
        let satellite = engine
            .execute(
                "object.create.satellite",
                &json!({"name": "MARS-ORBITER", "body": "mars", "orbit": {"semiMajorAxisKm": 8000.0, "eccentricity": 0.02, "inclinationDeg": 25.0, "raanDeg": 40.0, "argPerigeeDeg": 60.0, "epochTai":{"seconds":0,"nanoseconds":0}, "frame":"icrf","dynamicalConvention":"barycentricTdbScaled", "trueAnomalyDeg": 10.0}}),
            )
            .unwrap();
        assert_eq!(satellite.get("body").and_then(Value::as_str), Some("mars"));
        assert_eq!(satellite.get("orbitType").and_then(Value::as_str), Some("elements"));
        engine.execute("object.create.facility", &json!({"name": "MARS-BASE", "body": "mars", "lat": 10.0, "lon": 20.0, "height": 0.5})).unwrap();
        engine.execute("object.create.target", &json!({"name": "MARS-TARGET", "body": "mars", "lat": -5.0, "lon": 30.0, "height": 0.0})).unwrap();

        assert!(engine.execute("object.state", &json!({"name":"MARS-ORBITER"})).unwrap_err().to_string().contains("verified host GM is unavailable"));
        let facility_state = engine.execute("object.state", &json!({"name": "MARS-BASE", "minutes": 0.0})).unwrap();
        assert_eq!(facility_state.get("parentBody").and_then(Value::as_str), Some("mars"));
        assert!(engine.execute("object.state", &json!({"name": "MARS-BASE", "frame": "ecef"})).is_err());

        let list = engine.execute("object.list", &Value::Null).unwrap();
        assert_eq!(object_value(&list, "MARS-ORBITER").and_then(|object| object.get("body")).and_then(Value::as_str), Some("mars"));

        let updated = engine
            .execute(
                "satellite.set",
                &json!({"name": "MARS-ORBITER", "orbit": {"semiMajorAxisKm": 9000.0, "eccentricity": 0.01, "inclinationDeg": 10.0, "raanDeg": 0.0, "argPerigeeDeg": 0.0, "epochTai":{"seconds":0,"nanoseconds":0}, "frame":"icrf","dynamicalConvention":"barycentricTdbScaled", "trueAnomalyDeg": 0.0}}),
            )
            .unwrap();
        assert_eq!(updated.get("body").and_then(Value::as_str), Some("mars"));
        let orbit = updated.get("elements").expect("elements");
        assert_eq!(orbit.get("semiMajorAxisKm").and_then(Value::as_f64), Some(9000.0));
    }

    #[test]
    fn body_and_orbit_validation_is_enforced() {
        let mut engine = sample_engine();
        assert!(engine.execute("object.create.satellite", &json!({"name": "EARTH-ORBIT", "body":"earth", "orbit": {"semiMajorAxisKm": 7000.0, "eccentricity": 0.0, "inclinationDeg": 0.0, "raanDeg": 0.0, "argPerigeeDeg": 0.0, "epochTai":{"seconds":0,"nanoseconds":0}, "frame":"icrf","dynamicalConvention":"barycentricTdbScaled", "trueAnomalyDeg": 0.0}})).is_ok());
        assert!(engine.execute("object.state", &json!({"name": "EARTH-ORBIT"})).is_err());
        assert!(engine.execute("object.create.satellite", &json!({"name": "MARS-TLE", "body": "mars", "line1": "1 25544U 98067A   24001.50000000  .00016717  00000-0  30000-3 0  9999", "line2": "2 25544  51.6400 100.0000 0005000  90.0000 270.0000 15.50000000 12345"})).is_err());
        assert!(engine.execute("object.create.satellite", &json!({"name": "MARS-NO-ORBIT", "body": "mars"})).is_err());
        assert!(engine.execute("object.create.satellite", &json!({"name": "MARS-BAD-ORBIT", "body": "mars", "orbit": {"semiMajorAxisKm": -1.0, "eccentricity": 0.0, "inclinationDeg": 0.0, "raanDeg": 0.0, "argPerigeeDeg": 0.0, "epochTai":{"seconds":0,"nanoseconds":0}, "frame":"icrf","dynamicalConvention":"barycentricTdbScaled", "trueAnomalyDeg": 0.0}})).is_err());
        assert!(engine.execute("object.create.facility", &json!({"name": "BAD", "body": "nibiru", "lat": 0.0, "lon": 0.0, "height": 0.0})).is_err());
        let name = engine
            .execute("scenario.sample", &Value::Null)
            .unwrap()
            .get("objects")
            .and_then(Value::as_array)
            .and_then(|objects| objects.first())
            .and_then(Value::as_str)
            .unwrap()
            .to_string();
        assert!(engine.execute("satellite.set", &json!({"name": name, "body": "mars"})).is_err());
    }
    #[test]
    fn satellite_set_switches_between_earth_and_non_earth() {
        let mut engine = sample_engine();
        let name = engine
            .execute("scenario.sample", &Value::Null)
            .unwrap()
            .get("objects")
            .and_then(Value::as_array)
            .and_then(|objects| objects.first())
            .and_then(Value::as_str)
            .unwrap()
            .to_string();
        let mars = engine
            .execute(
                "satellite.set",
                &json!({
                    "name": name,
                    "body": "mars",
                    "orbit": {"semiMajorAxisKm": 8000.0, "eccentricity": 0.02, "inclinationDeg": 25.0, "raanDeg": 40.0, "argPerigeeDeg": 60.0, "epochTai":{"seconds":0,"nanoseconds":0}, "frame":"icrf","dynamicalConvention":"barycentricTdbScaled", "trueAnomalyDeg": 10.0}
                }),
            )
            .unwrap();
        assert_eq!(mars.get("body").and_then(Value::as_str), Some("mars"));
        assert_eq!(mars.get("orbitType").and_then(Value::as_str), Some("elements"));
        assert!(mars.get("elements").is_some_and(|elements| !elements.is_null()));

        let earth = engine
            .execute(
                "satellite.set",
                &json!({
                    "name": name,
                    "body": "earth",
                    "tle1": "1 24876U 97035A   24001.50000000  .00000000  00000-0  00000-0 0  9999",
                    "tle2": "2 24876  55.5000 200.0000 0050000 180.0000 180.0000  2.00560000 12345"
                }),
            )
            .unwrap();
        assert_eq!(earth.get("body").and_then(Value::as_str), Some("earth"));
        assert_eq!(earth.get("orbitType").and_then(Value::as_str), Some("tle"));
        assert!(earth.get("elements").is_none_or(|elements| elements.is_null()));
        assert!(earth.get("spkTarget").is_none_or(|target| target.is_null()));
        let satellite = engine.scenario.as_ref().and_then(|scenario| scenario.satellite(&name).ok()).expect("satellite");
        assert_eq!(satellite.body, BodyId::Earth);
        assert!(satellite.orbit_source.elements().is_none());
        assert!(satellite.orbit_source.tle().unwrap().line1.starts_with("1 24876U"));
    }
    #[test]
    fn terrestrial_states_reject_unimplemented_barycentric_conversion() {
        let mut engine = sample_engine();
        let name = engine.scenario.as_ref().unwrap().satellites[0].name.clone();
        let geo = engine.execute("object.state", &json!({"name": name, "minutes": 0.0})).unwrap();
        assert_eq!(geo.get("origin").and_then(Value::as_str), Some("geocentric"));
        assert!(engine.execute("object.state", &json!({"name": name, "minutes": 0.0, "origin": "heliocentric"})).is_err());
        assert!(engine.execute("object.state", &json!({"name": name, "origin": "ssb"})).is_err());
        assert!(engine.execute("object.state", &json!({"name": name, "origin": "bogus"})).is_err());
        assert!(engine.execute("object.state", &json!({"name": name, "origin": "heliocentric", "frame": "ecef"})).is_err());
        engine.execute("object.create.facility", &json!({"name":"GROUND","lat":0.0,"lon":0.0,"height":0.0})).unwrap();
        engine.execute("object.create.sensor", &json!({"name":"SENSOR","parent":"GROUND","halfAngleDeg":10.0,"azDeg":0.0,"elDeg":0.0})).unwrap();
        for object in ["GROUND", "SENSOR"] {
            for origin in ["ssb", "heliocentric"] {
                assert!(engine.execute("object.state", &json!({"name": object, "origin": origin})).is_err());
            }
        }
    }
    fn push_i32(bytes: &mut [u8], offset: usize, value: i32) {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn push_f64(bytes: &mut [u8], offset: usize, value: f64) {
        bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
    }

    /// Synthetic SPK type 9 with Earth (399) relative to SSB (0), covering the sample epoch.
    fn synthetic_spk_earth_ssb() -> Vec<u8> {
        let mut bytes = vec![0u8; 1024 * 9];
        bytes[0..8].copy_from_slice(b"DAF/SPK ");
        push_i32(&mut bytes, 8, 2);
        push_i32(&mut bytes, 12, 6);
        push_i32(&mut bytes, 76, 2);
        push_f64(&mut bytes, 1024, 0.0);
        push_f64(&mut bytes, 1032, 0.0);
        push_f64(&mut bytes, 1040, 1.0);
        let summary = 1048;
        push_f64(&mut bytes, summary, -1.0e9);
        push_f64(&mut bytes, summary + 8, 1.0e9);
        push_i32(&mut bytes, summary + 16, 399);
        push_i32(&mut bytes, summary + 20, 0);
        push_i32(&mut bytes, summary + 24, 1);
        push_i32(&mut bytes, summary + 28, 9);
        push_i32(&mut bytes, summary + 32, 1025);
        push_i32(&mut bytes, summary + 36, 1041);
        let data = 8192;
        push_f64(&mut bytes, data, 0.0);
        push_f64(&mut bytes, data + 8, 1.0);
        push_f64(&mut bytes, data + 16, 2.0);
        let states = [(-1.0e9, 1.5e8, 0.0, 0.0, 0.0, 29.78, 0.0), (1.0e9, 1.5e8, 0.0, 0.0, 0.0, 29.78, 0.0)];
        let mut word = data + 24;
        for (time, x, y, z, vx, vy, vz) in states {
            for value in [time, x, y, z, vx, vy, vz] {
                push_f64(&mut bytes, word, value);
                word += 8;
            }
        }
        bytes
    }

    /// Synthetic SPK type 9 edge target->center with broad coverage at the sample epoch.
    fn synthetic_spk_edge(target: i32, center: i32, x: f64, y: f64, z: f64) -> Vec<u8> {
        let mut bytes = vec![0u8; 1024 * 9];
        bytes[0..8].copy_from_slice(b"DAF/SPK ");
        push_i32(&mut bytes, 8, 2);
        push_i32(&mut bytes, 12, 6);
        push_i32(&mut bytes, 76, 2);
        push_f64(&mut bytes, 1024, 0.0);
        push_f64(&mut bytes, 1032, 0.0);
        push_f64(&mut bytes, 1040, 1.0);
        let summary = 1048;
        push_f64(&mut bytes, summary, -1.0e9);
        push_f64(&mut bytes, summary + 8, 1.0e9);
        push_i32(&mut bytes, summary + 16, target);
        push_i32(&mut bytes, summary + 20, center);
        push_i32(&mut bytes, summary + 24, 1);
        push_i32(&mut bytes, summary + 28, 9);
        push_i32(&mut bytes, summary + 32, 1025);
        push_i32(&mut bytes, summary + 36, 1041);
        let data = 8192;
        push_f64(&mut bytes, data, 0.0);
        push_f64(&mut bytes, data + 8, 1.0);
        push_f64(&mut bytes, data + 16, 2.0);
        let states = [(-1.0e9, x, y, z, 0.0, 0.0, 0.0), (1.0e9, x, y, z, 0.0, 0.0, 0.0)];
        let mut word = data + 24;
        for (time, px, py, pz, vx, vy, vz) in states {
            for value in [time, px, py, pz, vx, vy, vz] {
                push_f64(&mut bytes, word, value);
                word += 8;
            }
        }
        bytes
    }

    #[test]
    fn spk_is_shared_by_object_state_orbit_report_and_access() {
        let mut engine = sample_engine();
        crate::time_fixture::load(&mut engine);
        let name = engine.require_scenario().unwrap().satellites.first().unwrap().name.clone();
        engine.require_scenario_mut().unwrap().satellites.first_mut().unwrap().orbit_source = OrbitSource::Spk(-42);
        let scenario = engine.require_scenario().unwrap();
        let ecef = stkcraft_frames::transform(
            Frame::Icrf,
            Frame::Ecef,
            stkcraft_math::Vec3::new(7000.0, 0.0, 0.0),
            scenario.epoch,
            &scenario.eop.clone().unwrap_or_default(),
        )
        .unwrap();
        let (lat, lon, _) = stkcraft_frames::ecef_to_geodetic(ecef);
        engine.execute("object.create.facility", &json!({"name":"GS", "lat":lat.to_degrees(), "lon":lon.to_degrees(), "height":0.0})).unwrap();
        let path = std::env::temp_dir().join(format!("stkcraft-state-service-{}.bsp", std::process::id()));
        let mut kernel = synthetic_spk_edge(-42, 399, 7000.0, 0.0, 0.0);
        let tai = TaiSeconds(engine.require_scenario().unwrap().epoch.tai_seconds_f64());
        let et = engine.spice_et(Epoch::from_tai_seconds_f64(tai.0).unwrap()).unwrap();
        // The sample starts only 0.1 s inside coverage; velocity conversion must
        // not require a kernel state before the segment starts.
        push_f64(&mut kernel, 1048, et - 0.1);
        std::fs::write(&path, kernel).unwrap();
        engine.execute("kernel.load", &fixture_kernel_params((path).as_ref())).unwrap();
        let state = engine.execute("object.state", &json!({"name":name, "frame":"icrf", "origin":"geocentric"})).unwrap();
        assert!((state["x"].as_f64().unwrap() - 7000.0).abs() < 1e-6);
        assert!(engine.execute("satellite.state", &json!({"name":name, "minutes":0.0})).is_err());
        assert!(engine.execute("propagate.track", &json!({"name":name, "minutes":1.0, "step":0.5})).is_err());
        engine.execute("object.create.sensor", &json!({"name":"PAYLOAD", "parent":name, "halfAngleDeg":30.0, "azDeg":0.0, "elDeg":0.0})).unwrap();
        assert!(engine.execute("object.state", &json!({"name":"PAYLOAD", "frame":"icrf", "origin":"geocentric"})).is_err());
        assert!(engine.mission_state(&name, Frame::Ecef, 0.0).is_err());
        assert!(engine.execute("object.state", &json!({"name":name, "frame":"ecef"})).is_err());
        let output_path = std::env::temp_dir().join(format!("stkcraft-spk-export-{}.txt", std::process::id()));
        std::fs::write(&output_path, b"unchanged").unwrap();
        assert!(
            engine
                .execute("report.generate", &json!({"kind":"orbit", "target":name, "fromMinutes":0.0, "toMinutes":1.0,"path":output_path}))
                .is_err()
        );
        assert_eq!(std::fs::read(&output_path).unwrap(), b"unchanged");
        assert!(
            engine
                .execute(
                    "report.chart",
                    &json!({"kind":"orbit", "target":name, "fromMinutes":0.0, "toMinutes":1.0,"format":"svg","path":output_path})
                )
                .is_err()
        );
        assert_eq!(std::fs::read(&output_path).unwrap(), b"unchanged");
        assert!(engine.execute("access.compute", &json!({"from":"GS", "to":name, "startMinutes":0.0, "stopMinutes":1.0})).is_err());
        let moving_path = std::env::temp_dir().join(format!("stkcraft-moving-service-{}.bsp", std::process::id()));
        let mut moving = synthetic_spk_edge(-44, 399, 7000.0, 0.0, 0.0);
        push_f64(&mut moving, 1048, et - 0.1);
        push_f64(&mut moving, 8192 + 24 + 5 * 8, 7.0);
        push_f64(&mut moving, 8192 + 24 + 7 * 8 + 5 * 8, 7.0);
        std::fs::write(&moving_path, moving).unwrap();
        engine.execute("kernel.load", &fixture_kernel_params((moving_path).as_ref())).unwrap();
        engine.require_scenario_mut().unwrap().satellites.first_mut().unwrap().orbit_source = OrbitSource::Spk(-44);
        assert!(engine.mission_state(&name, Frame::Ecef, 0.0).is_err());
        let moving_state = engine.execute("object.state", &json!({"name":name, "frame":"icrf"})).unwrap();
        let rate = engine.kernel_time_model().unwrap().model.rate_from_epoch(engine.current_epoch().unwrap()).unwrap();
        assert!((moving_state["vy"].as_f64().unwrap() - 7.0 * rate).abs() < 1e-12);
        engine.require_scenario_mut().unwrap().satellites.first_mut().unwrap().orbit_source = OrbitSource::Spk(-43);
        assert!(engine.execute("report.generate", &json!({"kind":"orbit", "target":name, "fromMinutes":0.0, "toMinutes":1.0})).is_err());
        assert!(engine.execute("access.compute", &json!({"from":"GS", "to":name, "startMinutes":0.0, "stopMinutes":1.0})).is_err());
        std::fs::remove_file(path).unwrap();
        std::fs::remove_file(moving_path).unwrap();
    }

    #[test]
    fn mission_state_reports_when_no_scenario_is_loaded() {
        let error = Engine::new().mission_state("missing", Frame::Icrf, 0.0).unwrap_err().to_string();
        assert!(error.contains("no scenario"), "{error}");
    }

    #[test]
    fn gm_validation_rejects_unbounded_or_invalid_public_bindings_before_copy() {
        let mut engine = sample_engine();
        let binding = GmBinding {
            dynamical_convention: DynamicalConvention::BarycentricTdbScaled,
            naif_id: 399,
            path: "C:/pck.tpc".into(),
            sha256: "a".repeat(64),
            variable: "BODY399_GM".into(),
            gm_bits: format!("{:016x}", 398600.0_f64.to_bits()),
            source_kind: "user-supplied".into(),
        };
        engine.scenario.as_mut().unwrap().gm_bindings = vec![binding.clone(); 33];
        assert!(engine.prepare_gm_validation().is_err());
        let mut invalid = binding.clone();
        invalid.sha256 = "invalid".into();
        engine.scenario.as_mut().unwrap().gm_bindings = vec![invalid];
        assert!(engine.prepare_gm_validation().is_err());
        let mut paths = Vec::new();
        for (index, id) in [10, 199, 299, 399, 499].into_iter().enumerate() {
            let mut item = binding.clone();
            item.naif_id = id;
            item.variable = format!("BODY{id}_GM");
            item.path = format!("C:/kernel-{index}.tpc");
            paths.push(item);
        }
        engine.scenario.as_mut().unwrap().gm_bindings = paths;
        assert!(engine.prepare_gm_validation().is_err());
    }

    #[test]
    fn gm_validation_rejects_scenario_replacement_with_identical_contents() {
        let mut engine = sample_engine();
        let old = engine.prepare_gm_validation().unwrap().validate();
        assert!(engine.mission_snapshot_from_validation(&old).is_ok());
        engine.scenario = engine.scenario.clone();
        assert!(engine.mission_snapshot_from_validation(&old).is_err());
    }

    #[test]
    fn multiple_hosts_share_one_external_pck_identity() {
        let dir = std::env::temp_dir().join(format!("stkcraft-gm-multiple-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("multi.tpc");
        let bytes = b"KPL/PCK\n\\begindata\nBODY499_GM = 4000\nBODY699_GM = 9000\n";
        std::fs::write(&path, bytes).unwrap();
        let hash = format!("{:x}", Sha256::digest(bytes));
        let mut engine = sample_engine();
        for id in [499, 699] {
            engine.execute("kernel.bind_gm", &json!({"body":id,"path":path,"sha256":hash,"dynamicalConvention":"barycentricTdbScaled"})).unwrap();
        }
        let snapshot = engine.mission_snapshot();
        assert_eq!(engine.verified_host_gm_with(BodyId::Mars, &snapshot.gm).unwrap(), 4000.0);
        assert_eq!(engine.verified_host_gm_with(BodyId::Saturn, &snapshot.gm).unwrap(), 9000.0);
    }

    #[test]
    fn gm_binding_requires_explicit_supported_dynamical_convention() {
        let dir = std::env::temp_dir().join(format!("stkcraft-gm-convention-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("gm.tpc");
        let bytes = b"KPL/PCK\n\\begindata\nBODY499_GM = 4000\n";
        std::fs::write(&path, bytes).unwrap();
        let hash = format!("{:x}", Sha256::digest(bytes));
        let mut engine = sample_engine();
        for convention in [None, Some("unknown"), Some("geocentricTtScaled")] {
            let mut params = json!({"body":499,"path":path,"sha256":hash});
            if let Some(convention) = convention {
                params["dynamicalConvention"] = json!(convention);
            }
            assert!(engine.execute("kernel.bind_gm", &params).is_err());
            assert!(engine.scenario.as_ref().unwrap().gm_bindings.is_empty());
        }
    }

    #[test]
    fn tdb_element_states_and_exports_fail_closed_even_with_verified_earth_gm() {
        let dir = std::env::temp_dir().join(format!("stkcraft-tdb-scale-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let pck = dir.join("gm.tpc");
        let bytes = b"KPL/PCK\n\\begindata\nBODY399_GM = 4000\n";
        std::fs::write(&pck, bytes).unwrap();
        let hash = format!("{:x}", Sha256::digest(bytes));
        let mut engine = sample_engine();
        engine.execute("kernel.bind_gm", &json!({"body":399,"path":pck,"sha256":hash,"dynamicalConvention":"barycentricTdbScaled"})).unwrap();
        engine
            .execute(
                "object.create.satellite",
                &json!({"name":"TDB-PROBE","body":"earth","orbit":{
                    "epochTai":{"seconds":0,"nanoseconds":0},"frame":"icrf","dynamicalConvention":"barycentricTdbScaled","semiMajorAxisKm":1000.0,
                    "eccentricity":0.0,"inclinationDeg":0.0,"raanDeg":0.0,"argPerigeeDeg":0.0,"trueAnomalyDeg":0.0
                }}),
            )
            .unwrap();
        engine
            .execute("object.create.sensor", &json!({"name":"TDB-SENSOR","parent":"TDB-PROBE","halfAngleDeg":10.0,"azDeg":0.0,"elDeg":0.0}))
            .unwrap();
        engine.execute("object.create.facility", &json!({"name":"GROUND","lat":0.0,"lon":0.0,"height":0.0})).unwrap();
        let scenario = engine.require_scenario().unwrap();
        assert!(!scenario.facilities.is_empty());
        assert!(scenario.satellites.iter().any(|satellite| satellite.orbit_source.tle().is_some()));
        for name in ["TDB-PROBE", "TDB-SENSOR"] {
            assert!(engine.mission_state(name, Frame::Icrf, 0.0).is_err());
            assert!(engine.execute("object.state", &json!({"name":name,"frame":"icrf"})).is_err());
        }
        assert!(engine.mission_orbit_period_minutes("TDB-PROBE").is_err());
        let output = dir.join("report.txt");
        std::fs::write(&output, b"unchanged").unwrap();
        assert!(
            engine.execute("report.generate", &json!({"kind":"orbit","target":"TDB-PROBE","fromMinutes":0.0,"toMinutes":1.0,"path":output})).is_err()
        );
        assert_eq!(std::fs::read(&output).unwrap(), b"unchanged");
        assert!(
            engine
                .execute("report.chart", &json!({"kind":"orbit","target":"TDB-PROBE","fromMinutes":0.0,"toMinutes":1.0,"format":"svg","path":output}))
                .is_err()
        );
        assert_eq!(std::fs::read(&output).unwrap(), b"unchanged");
        assert!(engine.execute("propagate.track", &json!({"name":"TDB-PROBE","minutes":1.0,"step":1.0})).is_err());
    }

    #[test]
    fn element_state_rejects_unverified_or_modified_host_spk() {
        let mut engine = sample_engine();
        crate::time_fixture::load(&mut engine);
        let epoch = engine.require_scenario().unwrap().epoch.tai_seconds_f64();
        let name = engine.require_scenario().unwrap().satellites[0].name.clone();
        let sat = engine.require_scenario_mut().unwrap().satellites.first_mut().unwrap();
        sat.body = BodyId::Mars;
        sat.orbit_source = OrbitSource::Elements(OrbitElements {
            dynamical_convention: DynamicalConvention::BarycentricTdbScaled,
            epoch_tai: stkcraft_time::Epoch::from_tai_seconds_f64(epoch).unwrap(),
            frame: stkcraft_scenario::ElementFrame::Icrf,
            semi_major_axis_km: 1000.0,
            eccentricity: 0.0,
            inclination_deg: 0.0,
            raan_deg: 0.0,
            arg_perigee_deg: 0.0,
            true_anomaly_deg: 0.0,
        });
        let dir = std::env::temp_dir().join(format!("stkcraft-gm-spk-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let pck = dir.join("gm.tpc");
        let pck_bytes = b"KPL/PCK\n\\begindata\nBODY499_GM = 4000\n";
        std::fs::write(&pck, pck_bytes).unwrap();
        engine
            .execute(
                "kernel.bind_gm",
                &json!({"body":499,"path":pck,"dynamicalConvention":"barycentricTdbScaled","sha256":format!("{:x}", Sha256::digest(pck_bytes))}),
            )
            .unwrap();
        engine.require_scenario_mut().unwrap().add_sensor("PROBE-SENSOR", &name, 5.0, 0.0, 0.0, None).unwrap();
        let spk_path = dir.join("host.bsp");
        let spk_bytes = synthetic_spk_edge(499, 399, 1000.0, 2000.0, 3000.0);
        std::fs::write(&spk_path, &spk_bytes).unwrap();
        let mut unverified = sample_engine();
        unverified.scenario = engine.scenario.clone();
        assert!(unverified.execute("kernel.load", &json!({"path":spk_path})).unwrap_err().to_string().contains("SHA-256"));
        assert_eq!(unverified.execute("kernel.list", &Value::Null).unwrap()["count"], 0);
        let spk = Engine::prepare_verified_spk(&spk_path, &format!("{:x}", Sha256::digest(&spk_bytes))).unwrap();
        engine.install_verified_spk(spk).unwrap();
        assert!(engine.mission_state(&name, Frame::Icrf, 0.0).unwrap_err().to_string().contains("coordinate-scale-aware"));
        assert!(engine.element_host_state(BodyId::Mars, Epoch::from_tai_seconds_f64(epoch).unwrap()).is_ok());
        let mut changed = spk_bytes;
        changed[8192 + 24] ^= 1;
        std::fs::write(&spk_path, changed).unwrap();
        assert!(engine.mission_state(&name, Frame::Icrf, 0.0).is_err());
        assert!(engine.element_host_state(BodyId::Mars, Epoch::from_tai_seconds_f64(epoch).unwrap()).is_err());
    }

    #[test]
    fn bound_pck_gm_drives_elements_independently_of_kernel_load_order_and_survives_reload() {
        let mut engine = sample_engine();
        let epoch = engine.require_scenario().unwrap().epoch.tai_seconds_f64();
        let name = engine.require_scenario().unwrap().satellites[0].name.clone();
        let sat = engine.require_scenario_mut().unwrap().satellites.first_mut().unwrap();
        sat.body = BodyId::Earth;
        sat.orbit_source = OrbitSource::Elements(OrbitElements {
            dynamical_convention: DynamicalConvention::GeocentricTtScaled,
            epoch_tai: stkcraft_time::Epoch::from_tai_seconds_f64(epoch).unwrap(),
            frame: stkcraft_scenario::ElementFrame::Icrf,
            semi_major_axis_km: 1000.0,
            eccentricity: 0.0,
            inclination_deg: 0.0,
            raan_deg: 0.0,
            arg_perigee_deg: 0.0,
            true_anomaly_deg: 0.0,
        });
        let dir = std::env::temp_dir().join(format!("stkcraft-gm-binding-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let first = dir.join("gm-a.tpc");
        let second = dir.join("gm-b.tpc");
        let project = dir.join("bound.stkcraft");
        std::fs::write(&first, "KPL/PCK\n\\begindata\nBODY399_GM = 4000\n").unwrap();
        std::fs::write(&second, "KPL/PCK\n\\begindata\nBODY399_GM = 9000\n").unwrap();
        assert!(engine.mission_state(&name, Frame::Icrf, 0.0).is_err());
        let first_hash = format!("{:x}", Sha256::digest(std::fs::read(&first).unwrap()));
        assert!(engine.execute("kernel.bind_gm", &json!({"body":399,"path":first})).is_err());
        engine.execute("kernel.bind_gm", &json!({"body":399,"path":first,"sha256":first_hash,"dynamicalConvention":"geocentricTtScaled"})).unwrap();
        engine.require_scenario_mut().unwrap().add_sensor("PROBE-SENSOR", &name, 5.0, 0.0, 0.0, None).unwrap();
        let sensor_state = engine.execute("object.state", &json!({"name":"PROBE-SENSOR", "frame":"icrf"})).unwrap();
        assert_eq!(sensor_state["gmSource"]["variable"], "BODY399_GM");
        assert!(engine.execute("propagate.track", &json!({"name":name,"minutes":1.0,"step":1.0})).is_err());
        assert!(engine.interactive_mission_state(&name, Frame::Icrf, 0.0).unwrap_err().to_string().contains("background PCK verification"));
        let bound_before = engine.scenario.as_ref().unwrap().gm_bindings.clone();
        for invalid in [json!(null), json!(7), json!("not-a-hash")] {
            assert!(engine.execute("kernel.bind_gm", &json!({"body":399,"path":first,"sha256":invalid})).is_err());
            assert_eq!(engine.scenario.as_ref().unwrap().gm_bindings, bound_before);
        }
        assert!(
            engine
                .execute(
                    "kernel.bind_gm",
                    &json!({"body":399,"path":second,"sha256":"0000000000000000000000000000000000000000000000000000000000000000"})
                )
                .is_err()
        );
        assert_eq!(engine.scenario.as_ref().unwrap().gm_bindings, bound_before);
        let snapshot = engine.mission_snapshot();
        let before = snapshot.mission_state(&name, Frame::Icrf, 0.0).unwrap();
        std::fs::write(&first, "KPL/PCK\n\\begindata\nBODY399_GM = 5000\n").unwrap();
        let stable = snapshot.mission_state(&name, Frame::Icrf, 0.0).unwrap();
        assert_eq!(before.position, stable.position);
        assert!(engine.mission_state(&name, Frame::Icrf, 0.0).unwrap_err().to_string().contains("SHA-256 mismatch"));
        drop(snapshot);
        let undo = engine.execute("edit.undo", &json!({})).unwrap();
        assert!(undo["info"]["gmBindings"].as_array().unwrap().is_empty());
        let redo = engine.execute("edit.redo", &json!({})).unwrap();
        assert!(redo["info"]["gmBindings"][0]["status"].as_str().unwrap().contains("SHA-256 mismatch"));
        std::fs::write(&first, "KPL/PCK\n\\begindata\nBODY399_GM = 4000\n").unwrap();
        engine.execute("kernel.load", &fixture_kernel_params((second).as_ref())).unwrap();
        let elapsed = 250.0 * std::f64::consts::PI;
        let tai = TaiSeconds(epoch + elapsed);
        let host = engine.resolved_host_state(BodyId::Earth, Epoch::from_tai_seconds_f64(tai.0).unwrap(), 0).unwrap().0;
        let state = engine.mission_state(&name, Frame::Icrf, elapsed / 60.0).unwrap();
        let relative = state.position - host.position_km;
        let velocity = state.velocity - host.velocity_km_s;
        assert!((relative - stkcraft_math::Vec3::new(0.0, 1000.0, 0.0)).norm() < 1e-5, "{relative:?}");
        assert!((velocity - stkcraft_math::Vec3::new(-2.0, 0.0, 0.0)).norm() < 1e-8, "{velocity:?}");
        engine.execute("scenario.save", &json!({"path":project})).unwrap();
        let mut reopened = Engine::new();
        reopened.execute("kernel.load", &fixture_kernel_params((second).as_ref())).unwrap();
        reopened.execute("scenario.load", &json!({"path":project})).unwrap();
        let restored = reopened.mission_state(&name, Frame::Icrf, elapsed / 60.0).unwrap();
        assert!((restored.position - state.position).norm() < 1e-6);
        assert!((reopened.mission_orbit_period_minutes(&name).unwrap() - 1000.0 * std::f64::consts::PI / 60.0).abs() < 1e-10);
        let report = reopened.execute("report.generate", &json!({"kind":"orbit", "target":name, "fromMinutes":0.0,"toMinutes":1.0})).unwrap();
        let state_response = reopened.execute("object.state", &json!({"name":name, "frame":"icrf"})).unwrap();
        assert_eq!(report["gmSource"], state_response["gmSource"]);
        assert!(report["content"].as_str().unwrap().contains(report["gmSource"]["sha256"].as_str().unwrap()));
        assert!(
            reopened
                .execute(
                    "report.chart",
                    &json!({"kind":"orbit", "target":name, "fromMinutes":0.0, "toMinutes":1.0,
            "format":"png", "path":dir.join("chart.png")})
                )
                .unwrap_err()
                .to_string()
                .contains("provenance")
        );
        for origin in ["heliocentric", "ssb"] {
            assert!(reopened.execute("object.state", &json!({"name":name, "frame":"icrf", "origin":origin})).is_err());
        }
        assert!(reopened.execute("access.compute", &json!({"from":"Goldstone","to":name,"startMinutes":0.0,"stopMinutes":1.0})).is_err());
        let mut bad_document: Value = serde_json::from_slice(&std::fs::read(&project).unwrap()).unwrap();
        bad_document["gmBindings"][0]["gmBits"] = json!(format!("{:016x}", 5000.0_f64.to_bits()));
        let mismatch = dir.join("mismatch.stkcraft");
        std::fs::write(&mismatch, serde_json::to_vec(&bad_document).unwrap()).unwrap();
        let mut mismatched = Engine::new();
        let info = mismatched.execute("scenario.load", &json!({"path":mismatch})).unwrap();
        assert!(info["gmBindings"][0]["status"].as_str().unwrap().contains("GM mismatch"));
        assert!(mismatched.mission_state(&name, Frame::Icrf, 0.0).is_err());
        bad_document["gmBindings"][0]["path"] = json!(dir.join("missing.tpc"));
        let missing = dir.join("missing.stkcraft");
        std::fs::write(&missing, serde_json::to_vec(&bad_document).unwrap()).unwrap();
        let mut absent = Engine::new();
        let info = absent.execute("scenario.load", &json!({"path":missing})).unwrap();
        assert!(info["gmBindings"][0]["status"].as_str().unwrap().contains("unavailable"));
        assert!(absent.mission_state(&name, Frame::Icrf, 0.0).is_err());
        std::fs::write(&first, "KPL/PCK\n\\begindata\nBODY399_GM = 5000\n").unwrap();
        let mut tampered = Engine::new();
        let info = tampered.execute("scenario.load", &json!({"path":project})).unwrap();
        assert!(info["gmBindings"][0]["status"].as_str().unwrap().contains("SHA-256 mismatch"));
        assert!(tampered.mission_state(&name, Frame::Icrf, 0.0).is_err());
    }

    #[test]
    fn surface_states_reject_kernel_host_and_elements_require_verified_gm() {
        let mut engine = sample_engine();
        let satellite_name = engine.require_scenario().unwrap().satellites.first().unwrap().name.clone();
        engine
            .execute(
                "satellite.set",
                &json!({"name":&satellite_name, "body":body_slug(BodyId::Mars), "orbit":OrbitElements {
            dynamical_convention: DynamicalConvention::BarycentricTdbScaled,
            epoch_tai: stkcraft_time::Epoch::from_tai_nanoseconds(0),
                    frame: stkcraft_scenario::ElementFrame::Icrf,
                    semi_major_axis_km: 8000.0,
                    eccentricity: 0.0,
                    inclination_deg: 0.0,
                    raan_deg: 0.0,
                    arg_perigee_deg: 0.0,
                    true_anomaly_deg: 0.0,
                } }),
            )
            .unwrap();
        engine.execute("object.create.facility", &json!({"name":"MARS-BASE", "body":"mars", "latDeg":0.0, "lonDeg":0.0, "heightKm":0.0})).unwrap();
        assert!(engine.mission_state(&satellite_name, Frame::Icrf, 0.0).unwrap_err().to_string().contains("verified host GM is unavailable"));
        let path = std::env::temp_dir().join(format!("stkcraft-mars-host-{}.bsp", std::process::id()));
        std::fs::write(&path, synthetic_spk_edge(499, 399, 1000.0, 2000.0, 3000.0)).unwrap();
        engine.execute("kernel.load", &fixture_kernel_params((path).as_ref())).unwrap();
        for minutes in [0.0, 2.0] {
            assert!(engine.mission_state("MARS-BASE", Frame::Icrf, minutes).is_err());
        }
        assert!(engine.mission_state(&satellite_name, Frame::Icrf, 0.0).unwrap_err().to_string().contains("verified host GM is unavailable"));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn invalid_host_kernel_state_is_not_replaced_by_analytic_data() {
        let mut engine = sample_engine();
        engine.execute("object.create.facility", &json!({"name":"MARS-BASE", "body":"mars", "latDeg":0.0, "lonDeg":0.0, "heightKm":0.0})).unwrap();
        let path = std::env::temp_dir().join(format!("stkcraft-mars-invalid-host-{}.bsp", std::process::id()));
        let mut bytes = synthetic_spk_edge(499, 399, 1000.0, 2000.0, 3000.0);
        push_f64(&mut bytes, 8192 + 24 + 8, f64::NAN);
        std::fs::write(&path, bytes).unwrap();
        engine.execute("kernel.load", &fixture_kernel_params((path).as_ref())).unwrap();
        assert!(engine.mission_state("MARS-BASE", Frame::Icrf, 0.0).is_err());
        assert!(engine.scene_states().is_err(), "invalid kernel data must not silently become an analytic scene");
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn missing_child_kernel_does_not_mix_analytic_state_with_kernel_parent() {
        let mut engine = sample_engine();
        crate::time_fixture::load(&mut engine);
        engine.execute("object.create.facility", &json!({"name":"MARS-BASE", "body":"mars", "latDeg":0.0, "lonDeg":0.0, "heightKm":0.0})).unwrap();
        engine
            .execute("object.create.sensor", &json!({"name":"MARS-SENSOR", "parent":"MARS-BASE", "halfAngleDeg":10.0,"azDeg":0.0,"elDeg":0.0}))
            .unwrap();
        let tai = TaiSeconds(engine.require_scenario().unwrap().epoch.tai_seconds_f64());
        let (earth, earth_source) = engine.resolved_host_state(BodyId::Earth, Epoch::from_tai_seconds_f64(tai.0).unwrap(), 0).unwrap();
        assert_eq!(earth.position_km, stkcraft_math::Vec3::ZERO);
        assert_eq!(earth.velocity_km_s, stkcraft_math::Vec3::ZERO);
        assert_eq!(earth_source, "identity");
        let (analytic_mars, source) = engine.resolved_host_state(BodyId::Mars, Epoch::from_tai_seconds_f64(tai.0).unwrap(), 0).unwrap();
        assert_eq!(source, "analytic");
        assert_eq!(analytic_mars.position_km, BodyId::Mars.state(Origin::Geocentric, tai).unwrap().position_icrf_km);
        assert!(engine.mission_state("MARS-BASE", Frame::Icrf, 0.0).is_ok());
        assert!(engine.mission_state("MARS-SENSOR", Frame::Icrf, 0.0).is_ok());
        let facility = engine.execute("object.state", &json!({"name":"MARS-BASE", "frame":"icrf"})).unwrap();
        assert_eq!(facility["parentSource"], "analytic");
        assert_eq!(facility["parentAccuracy"], "unverified");
        let earth_satellite = engine.require_scenario().unwrap().satellites[0].name.clone();
        let earth_before = engine.mission_state(&earth_satellite, Frame::Icrf, 0.0).unwrap();

        let dir = std::env::temp_dir().join(format!("stkcraft-host-boundary-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let sun = dir.join("sun.bsp");
        std::fs::write(&sun, synthetic_spk_edge(10, 399, 1000.0, 2000.0, 3000.0)).unwrap();
        engine.execute("kernel.load", &fixture_kernel_params(&sun)).unwrap();
        assert!(engine.mission_host_position(BodyId::Mars, 0.0).is_err());
        assert!(engine.mission_state("MARS-BASE", Frame::Icrf, 0.0).is_err());
        assert!(engine.mission_state("MARS-SENSOR", Frame::Icrf, 0.0).is_err());
        assert_eq!(engine.resolved_host_state(BodyId::Earth, Epoch::from_tai_seconds_f64(tai.0).unwrap(), 0).unwrap().1, "identity");
        assert_eq!(engine.mission_state(&earth_satellite, Frame::Icrf, 0.0).unwrap().position, earth_before.position);

        let mars = dir.join("mars.bsp");
        std::fs::write(&mars, synthetic_spk_edge(499, 10, 4000.0, 5000.0, 6000.0)).unwrap();
        engine.execute("kernel.load", &fixture_kernel_params(&mars)).unwrap();
        let (resolved, source) = engine.resolved_host_state(BodyId::Mars, Epoch::from_tai_seconds_f64(tai.0).unwrap(), 0).unwrap();
        assert_eq!(source, "kernel");
        let et = engine.spice_et(Epoch::from_tai_seconds_f64(tai.0).unwrap()).unwrap();
        let native = engine.execute("kernel.state", &json!({"target":499,"center":399,"et":et})).unwrap();
        let expected = stkcraft_math::Vec3::new(native["x"].as_f64().unwrap(), native["y"].as_f64().unwrap(), native["z"].as_f64().unwrap());
        assert!((resolved.position_km - expected).norm() < 1e-9);
    }

    #[test]
    fn kernel_host_cannot_be_composed_with_unverified_surface_states() {
        let mut engine = sample_engine();
        crate::time_fixture::load(&mut engine);
        engine.execute("object.create.facility", &json!({"name":"MARS-BASE","body":"mars","latDeg":0.0,"lonDeg":0.0,"heightKm":0.0})).unwrap();
        engine.execute("object.create.target", &json!({"name":"MARS-TARGET","body":"mars","latDeg":1.0,"lonDeg":2.0,"heightKm":0.0})).unwrap();
        engine
            .execute("object.create.sensor", &json!({"name":"MARS-SENSOR","parent":"MARS-BASE","halfAngleDeg":10.0,"azDeg":0.0,"elDeg":0.0}))
            .unwrap();
        for name in ["MARS-BASE", "MARS-TARGET", "MARS-SENSOR"] {
            let state = engine.execute("object.state", &json!({"name":name,"frame":"icrf"})).unwrap();
            assert_eq!(state["parentSource"], "analytic");
            assert_eq!(state["parentAccuracy"], "unverified");
        }
        let path = std::env::temp_dir().join(format!("stkcraft-surface-host-{}.bsp", std::process::id()));
        std::fs::write(&path, synthetic_spk_edge(499, 399, 1000.0, 2000.0, 3000.0)).unwrap();
        engine.execute("kernel.load", &fixture_kernel_params(&path)).unwrap();
        assert!(engine.mission_host_position(BodyId::Mars, 0.0).is_ok());
        for name in ["MARS-BASE", "MARS-TARGET", "MARS-SENSOR"] {
            assert!(engine.mission_state(name, Frame::Icrf, 0.0).is_err(), "{name} must not mix unverified local and SPK host coordinates");
            assert!(engine.execute("object.state", &json!({"name":name,"frame":"icrf"})).is_err());
        }
        let earth_satellite = engine.require_scenario().unwrap().satellites[0].name.clone();
        assert!(engine.mission_state(&earth_satellite, Frame::Icrf, 0.0).is_ok());
    }

    #[test]
    fn analytic_planet_and_spacecraft_reject_a_kernel_resolved_ancestor() {
        let mut engine = sample_engine();
        let name = engine.require_scenario().unwrap().satellites.first().unwrap().name.clone();
        engine
            .execute(
                "satellite.set",
                &json!({"name":&name, "body":body_slug(BodyId::Mars), "orbit":OrbitElements {
            dynamical_convention: DynamicalConvention::BarycentricTdbScaled,
            epoch_tai: stkcraft_time::Epoch::from_tai_nanoseconds(0),
                    frame: stkcraft_scenario::ElementFrame::Icrf,
                    semi_major_axis_km: 8000.0,
                    eccentricity: 0.0,
                    inclination_deg: 0.0,
                    raan_deg: 0.0,
                    arg_perigee_deg: 0.0,
                    true_anomaly_deg: 0.0,
                } }),
            )
            .unwrap();
        let path = std::env::temp_dir().join(format!("stkcraft-sun-parent-{}.bsp", std::process::id()));
        std::fs::write(&path, synthetic_spk_edge(10, 399, 1000.0, 2000.0, 3000.0)).unwrap();
        engine.execute("kernel.load", &fixture_kernel_params((path).as_ref())).unwrap();
        for minutes in [0.0, 2.0] {
            assert!(engine.mission_host_position(BodyId::Mars, minutes).is_err());
            assert!(engine.mission_state(&name, Frame::Icrf, minutes).unwrap_err().to_string().contains("verified host GM is unavailable"));
        }
        let probe_path = std::env::temp_dir().join(format!("stkcraft-sun-parent-probe-{}.bsp", std::process::id()));
        std::fs::write(&probe_path, synthetic_spk_edge(-42, 499, 8000.0, 0.0, 0.0)).unwrap();
        engine.execute("kernel.load", &fixture_kernel_params((probe_path).as_ref())).unwrap();
        engine.require_scenario_mut().unwrap().satellites.first_mut().unwrap().orbit_source = OrbitSource::Spk(-42);
        for minutes in [0.0, 2.0] {
            assert!(
                engine.execute("object.state", &json!({"name":name, "frame":"icrf", "minutes":minutes})).is_err(),
                "a missing SPK host connection cannot use an analytically fabricated state"
            );
        }
        std::fs::remove_file(probe_path).unwrap();
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn kernel_backed_moon_still_requires_verified_gm_for_elements() {
        let mut engine = sample_engine();
        crate::time_fixture::load(&mut engine);
        let name = engine.require_scenario().unwrap().satellites.first().unwrap().name.clone();
        engine
            .execute(
                "satellite.set",
                &json!({"name":&name, "body":body_slug(BodyId::Phobos), "orbit":OrbitElements {
            dynamical_convention: DynamicalConvention::BarycentricTdbScaled,
            epoch_tai: stkcraft_time::Epoch::from_tai_nanoseconds(0),
                    frame: stkcraft_scenario::ElementFrame::Icrf,
                    semi_major_axis_km: 100.0,
                    eccentricity: 0.0,
                    inclination_deg: 0.0,
                    raan_deg: 0.0,
                    arg_perigee_deg: 0.0,
                    true_anomaly_deg: 0.0,
                } }),
            )
            .unwrap();
        assert!(engine.mission_state(&name, Frame::Icrf, 0.0).is_err(), "a schematic moon position must not be used");
        let path = std::env::temp_dir().join(format!("stkcraft-phobos-host-{}.bsp", std::process::id()));
        std::fs::write(&path, synthetic_spk_edge(401, 399, 1000.0, 2000.0, 3000.0)).unwrap();
        engine.execute("kernel.load", &fixture_kernel_params((path).as_ref())).unwrap();
        assert!(engine.mission_state(&name, Frame::Icrf, 0.0).is_err());
        assert!(
            engine.execute("report.generate", &json!({"kind":"orbit", "target":name, "fromMinutes":0.0, "toMinutes":1.0, "format":"csv"})).is_err()
        );
        let scene = engine.scene_states().unwrap();
        assert!((scene.body_positions.get("phobos").unwrap().to_owned() - stkcraft_math::Vec3::new(1000.0, 2000.0, 3000.0)).norm() < 0.001);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn spacecraft_spk_state_uses_one_kernel_graph_and_shared_tdb_epoch() {
        let mut engine = sample_engine();
        crate::time_fixture::load(&mut engine);
        assert!(engine.scene_states().unwrap().body_positions.is_empty());
        engine.execute("object.create.satellite", &json!({"name":"PROBE", "body":"mars", "spkTarget":-42})).unwrap();
        let tai = engine.current_epoch().unwrap();
        let et = engine.spice_et(tai).unwrap();
        let mut probe = synthetic_spk_edge(-42, 499, 0.0, 20.0, 30.0);
        // Linear x(t)=ET and vx=1 makes a mistaken TAI-as-ET query observable.
        push_f64(&mut probe, 8192 + 24 + 8, -1.0e9);
        push_f64(&mut probe, 8192 + 24 + 4 * 8, 1.0);
        push_f64(&mut probe, 8192 + 24 + 7 * 8 + 8, 1.0e9);
        push_f64(&mut probe, 8192 + 24 + 7 * 8 + 4 * 8, 1.0);
        let local = std::env::temp_dir().join(format!("stkcraft-probe-local-{}.bsp", std::process::id()));
        let host = std::env::temp_dir().join(format!("stkcraft-probe-host-{}.bsp", std::process::id()));
        std::fs::write(&local, probe).unwrap();
        std::fs::write(&host, synthetic_spk_edge(499, 399, 1000.0, 2000.0, 3000.0)).unwrap();
        engine.execute("kernel.load", &fixture_kernel_params((local).as_ref())).unwrap();
        assert!(engine.execute("object.state", &json!({"name":"PROBE"})).is_err(), "missing SPK host chain must not be replaced by analytic data");
        engine.execute("kernel.load", &fixture_kernel_params((host).as_ref())).unwrap();
        let global = engine.execute("object.state", &json!({"name":"PROBE"})).unwrap();
        assert_eq!(global["parentSource"], "kernel");
        let spks: Vec<_> = engine
            .kernels
            .iter()
            .filter_map(|kernel| match &kernel.data {
                KernelData::Spk(spk) => Some(spk),
                _ => None,
            })
            .collect();
        let set = SpkSet::new(&spks);
        let expected = set.state_between(-42, 399, et).unwrap();
        let relative = set.state_between(-42, 499, et).unwrap();
        assert!((global["x"].as_f64().unwrap() - expected.position_km.x).abs() < 1e-6);
        let rate = engine.kernel_time_model().unwrap().model.rate_from_epoch(tai).unwrap();
        assert!((global["vx"].as_f64().unwrap() - expected.velocity_km_s.x * rate).abs() < 1e-12);
        assert_eq!(global["velocityTimeScale"], "TAI");
        assert!((global["relativeXKm"].as_f64().unwrap() - relative.position_km.x).abs() < 1e-6);
        let host_expected = set.state_between(499, 399, et).unwrap().position_km;
        let native = engine.execute("kernel.state", &json!({"target":-42,"center":399,"et":et})).unwrap();
        assert_eq!(native["velocityTimeScale"], "TDB");
        assert_eq!(native["coordinateConvention"], "unverified");
        assert_eq!(global["coordinateConvention"], "unverified");
        assert!((native["vx"].as_f64().unwrap() - expected.velocity_km_s.x).abs() < 1e-12);
        let before = engine.scenario.as_ref().unwrap().to_json_bytes().unwrap();
        let scene = engine.scene_states().unwrap();
        assert!((scene.body_positions.get("mars").unwrap().to_owned() - host_expected).norm() < 1e-6);
        assert!(engine.mission_state("PROBE", Frame::Icrf, 0.0).is_err());
        assert_eq!(engine.scenario.as_ref().unwrap().to_json_bytes().unwrap(), before);

        assert!(engine.execute("object.state", &json!({"name":"PROBE","origin":"ssb"})).is_err());
        engine.execute("satellite.set", &json!({"name":"PROBE","spkTarget":-43})).unwrap();
        assert!(engine.execute("object.state", &json!({"name":"PROBE"})).is_err());
        assert!(engine.mission_state("PROBE", Frame::Icrf, 0.0).is_err());
        let before = engine.scenario.as_ref().unwrap().to_json_bytes().unwrap();
        assert!(engine.execute("satellite.set", &json!({"name":"PROBE", "body":"mars", "spkTarget":-43, "orbit":{
            "epochTai":{"seconds":0,"nanoseconds":0},"frame":"icrf","dynamicalConvention":"barycentricTdbScaled","semiMajorAxisKm":8000.0,"eccentricity":0.0,"inclinationDeg":0.0,"raanDeg":0.0,"argPerigeeDeg":0.0,"trueAnomalyDeg":0.0
        }})).is_err());
        assert_eq!(engine.scenario.as_ref().unwrap().to_json_bytes().unwrap(), before);
        assert!(engine.execute("object.state", &json!({"name":"PROBE","frame":"bodyfixed"})).is_err());
        std::fs::remove_file(local).unwrap();
        std::fs::remove_file(host).unwrap();
    }

    #[test]
    fn scene_trajectory_keeps_epoch_and_coverage_gaps() {
        let mut engine = sample_engine();
        crate::time_fixture::load(&mut engine);
        let et = engine.spice_et(engine.current_epoch().unwrap()).unwrap();
        let dir = std::env::temp_dir().join(format!("stkcraft-scene-track-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("moon.bsp");
        let mut bytes = synthetic_spk_edge(301, 399, 384_400.0, 0.0, 0.0);
        push_f64(&mut bytes, 1048, et - 100.0);
        push_f64(&mut bytes, 1056, et + 100.0);
        push_f64(&mut bytes, 8192 + 24 + 5 * 8, 1.0);
        push_f64(&mut bytes, 8192 + 24 + 56 + 5 * 8, 1.0);
        std::fs::write(&path, bytes).unwrap();
        engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
        let tracks = engine.scene_body_trajectories("earth").unwrap();
        let moon = tracks.trajectories.iter().find(|track| track.body_id == "moon").unwrap();
        assert_eq!(moon.host_id, "earth");
        assert_eq!(moon.samples.len(), 129);
        assert_eq!(moon.samples[64].et, et);
        assert!(moon.samples[64].position_km.is_some());
        assert!(moon.samples.first().unwrap().position_km.is_none());
        assert!(moon.samples.last().unwrap().position_km.is_none());
        assert_eq!(moon.sources.len(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn scene_trajectory_uses_latest_covering_kernel() {
        let mut engine = sample_engine();
        crate::time_fixture::load(&mut engine);
        let dir = std::env::temp_dir().join(format!("stkcraft-scene-priority-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut snapshot = None;
        for (name, radius) in [("early.bsp", 384_400.0), ("late.bsp", 400_000.0)] {
            let path = dir.join(name);
            let mut bytes = synthetic_spk_edge(301, 399, radius, 0.0, 0.0);
            push_f64(&mut bytes, 8192 + 24 + 5 * 8, 1.0);
            push_f64(&mut bytes, 8192 + 24 + 56 + 5 * 8, 1.0);
            std::fs::write(&path, bytes).unwrap();
            engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
            if name == "early.bsp" {
                snapshot = Some(engine.prepare_body_trajectories("earth").unwrap());
            }
        }
        let snapshot = snapshot.unwrap();
        assert_eq!(snapshot.kernel_generation, 2);
        let old = snapshot.sample().unwrap();
        let old_moon = old.trajectories.iter().find(|track| track.body_id == "moon").unwrap();
        assert!((old_moon.samples[64].position_km.unwrap().norm() - 384_400.0).abs() < 1e-6);
        assert_eq!(engine.prepare_body_trajectories("earth").unwrap().kernel_generation, 3);
        let tracks = engine.scene_body_trajectories("earth").unwrap();
        let moon = tracks.trajectories.iter().find(|track| track.body_id == "moon").unwrap();
        assert!((moon.samples[64].position_km.unwrap().norm() - 400_000.0).abs() < 1e-6);
        assert_eq!(moon.sources.len(), 1);
        assert!(moon.sources[0].ends_with("late.bsp"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn scene_trajectory_never_bridges_narrow_coverage_gaps() {
        let mut engine = sample_engine();
        crate::time_fixture::load(&mut engine);
        let et = engine.spice_et(engine.current_epoch().unwrap()).unwrap();
        let dir = std::env::temp_dir().join(format!("stkcraft-narrow-gap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, start, stop) in [("early.bsp", -1.0e9, et + 300.0), ("late.bsp", et + 301.0, 1.0e9)] {
            let path = dir.join(name);
            let mut bytes = synthetic_spk_edge(301, 399, 384_400.0, 0.0, 0.0);
            push_f64(&mut bytes, 1048, start);
            push_f64(&mut bytes, 1056, stop);
            push_f64(&mut bytes, 8192 + 24 + 5 * 8, 1.0);
            push_f64(&mut bytes, 8192 + 24 + 56 + 5 * 8, 1.0);
            std::fs::write(&path, bytes).unwrap();
            engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
        }
        let batch = engine.scene_body_trajectories("earth").unwrap();
        let moon = batch.trajectories.iter().find(|track| track.body_id == "moon").unwrap();
        let current = moon.samples.iter().position(|point| point.et == et).unwrap();
        assert!(moon.samples[current].position_km.is_some());
        assert!(moon.samples[current + 1].position_km.is_none(), "gap must split valid endpoints");
        assert!(moon.samples[current + 2].position_km.is_some());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn scene_trajectory_reports_missing_sources_and_invalid_host() {
        let mut engine = sample_engine();
        crate::time_fixture::load(&mut engine);
        let batch = engine.scene_body_trajectories("earth").unwrap();
        assert!(batch.trajectories.is_empty());
        assert!(batch.unavailable.iter().any(|body| body.body_id == "moon"));
        assert!(engine.scene_body_trajectories("unknown").is_err());
        assert!(Engine::new().scene_body_trajectories("earth").is_err());
    }

    #[test]
    #[ignore = "requires local NASA DE440s and SAT441 kernels"]
    fn scene_trajectory_samples_real_titan_kernel_states() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kernels/naif");
        let mut engine = sample_engine();
        for name in ["de440s.bsp", "sat441.bsp"] {
            let path = root.join(name).canonicalize().expect("local kernel is required");
            engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
        }
        let tracks = engine.scene_body_trajectories("saturn").unwrap();
        let titan = tracks
            .trajectories
            .iter()
            .find(|track| track.body_id == "titan")
            .unwrap_or_else(|| panic!("Titan unavailable: {:?}", tracks.unavailable));
        assert_eq!(titan.samples.len(), 129);
        assert_eq!(titan.samples[64].et, tracks.epoch_et);
        let middle = titan.samples[64].position_km.unwrap();
        let reference = engine.execute("kernel.state", &json!({"target": 606, "center": 699, "et": tracks.epoch_et})).unwrap();
        let position = stkcraft_math::Vec3::new(reference["x"].as_f64().unwrap(), reference["y"].as_f64().unwrap(), reference["z"].as_f64().unwrap());
        assert!((middle - position).norm() < 1e-6);
        assert!((1.0e6..1.5e6).contains(&middle.norm()));
        assert!(titan.sources.iter().any(|source| source.ends_with("sat441.bsp")));
        assert!(titan.samples.iter().all(|sample| sample.position_km.is_some()));
    }

    #[test]
    fn setting_tle_never_changes_host_implicitly() {
        let mut engine = sample_engine();
        engine.execute("object.create.satellite", &json!({"name":"PROBE", "body":"mars", "spkTarget":-42})).unwrap();
        let before = engine.require_scenario().unwrap().to_json_bytes().unwrap();
        let lines = [
            "1 24876U 97035A   24001.50000000  .00000000  00000-0  00000-0 0  9999",
            "2 24876  55.5000 200.0000 0050000 180.0000 180.0000  2.00560000 12345",
        ];
        assert!(engine.execute("satellite.set", &json!({"name":"PROBE", "tle":lines})).is_err());
        assert_eq!(engine.require_scenario().unwrap().to_json_bytes().unwrap(), before);
        engine.execute("satellite.set", &json!({"name":"PROBE", "body":"earth", "tle":lines})).unwrap();
        assert_eq!(engine.require_scenario().unwrap().satellite("PROBE").unwrap().body, BodyId::Earth);
    }

    #[test]
    fn create_tle_applies_requested_propagator() {
        let mut engine = sample_engine();
        let created = engine
            .execute(
                "object.create.satellite",
                &json!({"name":"J2-SAT", "propagator":"j2", "tle":[
                    "1 24876U 97035A   24001.50000000  .00000000  00000-0  00000-0 0  9999",
                    "2 24876  55.5000 200.0000 0050000 180.0000 180.0000  2.00560000 12345"
                ]}),
            )
            .unwrap();
        assert_eq!(created["propagator"], "j2");
    }

    #[test]
    fn create_non_tle_rejects_propagator_without_mutating() {
        let mut engine = sample_engine();
        let before = engine.require_scenario().unwrap().to_json_bytes().unwrap();
        for params in [
            json!({"name":"PROBE", "body":"mars", "spkTarget":-42, "propagator":"j2"}),
            json!({"name":"ELEMENTS", "body":"mars", "propagator":"j2", "orbit": {
                "epochTai":{"seconds":0,"nanoseconds":0},"frame":"icrf","dynamicalConvention":"barycentricTdbScaled","semiMajorAxisKm":5000.0,"eccentricity":0.1,
                "inclinationDeg":1.0,"raanDeg":2.0,"argPerigeeDeg":3.0,"trueAnomalyDeg":4.0
            }}),
        ] {
            assert!(engine.execute("object.create.satellite", &params).is_err());
            assert_eq!(engine.require_scenario().unwrap().to_json_bytes().unwrap(), before);
        }
    }

    #[test]
    fn spk_only_satellite_does_not_expose_fake_orbit_summary() {
        let mut engine = sample_engine();
        engine.execute("object.create.satellite", &json!({"name":"SPK-ONLY", "body":"mars", "spkTarget":-1001})).unwrap();
        let value = engine.execute("object.info", &json!({"name":"SPK-ONLY"})).unwrap();
        assert!(value.get("orbit").is_none_or(Value::is_null), "SPK has no orbit elements: {value}");
        assert!(value.get("propagator").is_none());
        assert!(engine.execute("propagator.set", &json!({"name":"SPK-ONLY", "propagator":"sgp4"})).is_err());
    }

    #[test]
    fn satellite_rejects_conflicting_element_and_spk_sources() {
        let mut engine = sample_engine();
        let before = engine.require_scenario().unwrap().to_json_bytes().unwrap();
        let result = engine.execute("object.create.satellite", &json!({"name":"CONFLICT", "body":"mars", "spkTarget":-1001, "orbit": {
            "semiMajorAxisKm":5000.0,"eccentricity":0.1,"inclinationDeg":1.0,"raanDeg":2.0,"argPerigeeDeg":3.0,"epochTai":{"seconds":0,"nanoseconds":0}, "frame":"icrf","dynamicalConvention":"barycentricTdbScaled", "trueAnomalyDeg":4.0
        }}));
        assert!(result.is_err(), "conflicting data sources must be rejected");
        assert_eq!(engine.require_scenario().unwrap().to_json_bytes().unwrap(), before);
        let name = engine.require_scenario().unwrap().satellites[0].name.clone();
        let result = engine.execute("satellite.set", &json!({"name":name, "body":"mars", "spkTarget":-1001, "orbit": {
            "semiMajorAxisKm":5000.0,"eccentricity":0.1,"inclinationDeg":1.0,"raanDeg":2.0,"argPerigeeDeg":3.0,"epochTai":{"seconds":0,"nanoseconds":0},"frame":"icrf","dynamicalConvention":"barycentricTdbScaled","trueAnomalyDeg":4.0
        }}));
        assert!(result.is_err());
        assert_eq!(engine.require_scenario().unwrap().to_json_bytes().unwrap(), before);
    }

    #[test]
    fn orbital_element_inputs_reject_unrecognized_units() {
        let mut engine = sample_engine();
        let before = engine.require_scenario().unwrap().total_objects();
        let result = engine.execute(
            "object.create.satellite",
            &json!({
                "name":"AMBIGUOUS", "body":"mars", "orbit":{
                    "epochTai":{"seconds":0,"nanoseconds":0},"frame":"icrf","dynamicalConvention":"barycentricTdbScaled","semiMajorAxisKm":5000.0,"eccentricity":0.1,
                    "inclinationDeg":1.0,"raanDeg":2.0,"argPerigeeDeg":3.0,"trueAnomalyDeg":4.0,"units":"m"
                }
            }),
        );
        assert!(result.is_err(), "unknown unit declarations must not be silently ignored");
        assert_eq!(engine.require_scenario().unwrap().total_objects(), before);
    }

    #[test]
    fn non_tle_sources_require_an_explicit_valid_host() {
        let mut engine = sample_engine();
        let before = engine.require_scenario().unwrap().total_objects();
        for params in [
            json!({"name":"NO-HOST","spkTarget":-42}),
            json!({"name":"BAD-HOST","body":42,"spkTarget":-42}),
            json!({"name":"CONFLICT-HOST","body":"earth","parentBody":"mars","spkTarget":-42}),
        ] {
            assert!(engine.execute("object.create.satellite", &params).is_err(), "{params}");
            assert_eq!(engine.require_scenario().unwrap().total_objects(), before);
        }
    }

    #[test]
    fn element_source_requires_and_persists_epoch_and_frame() {
        let mut engine = sample_engine();
        let mut params = json!({"name":"ELEMENTS", "body":"mars", "orbit": {
            "semiMajorAxisKm":5000.0,"eccentricity":0.1,"inclinationDeg":1.0,"raanDeg":2.0,"argPerigeeDeg":3.0,"trueAnomalyDeg":4.0
        }});
        let before = engine.require_scenario().unwrap().to_json_bytes().unwrap();
        assert!(engine.execute("object.create.satellite", &params).is_err());
        assert_eq!(engine.require_scenario().unwrap().to_json_bytes().unwrap(), before);
        params["orbit"]["epochTai"] = json!({"seconds":12345,"nanoseconds":500000000});
        params["orbit"]["dynamicalConvention"] = json!("barycentricTdbScaled");
        params["orbit"]["frame"] = json!("ecef");
        assert!(engine.execute("object.create.satellite", &params).is_err());
        params["orbit"]["frame"] = json!("icrf");
        engine.execute("object.create.satellite", &params).unwrap();
        let bytes = engine.require_scenario().unwrap().to_json_bytes().unwrap();
        let loaded = Scenario::from_json_bytes(&bytes).unwrap();
        let source = loaded.satellite("ELEMENTS").unwrap().orbit_source.elements().unwrap();
        assert_eq!(source.epoch_tai, Epoch::from_tai_nanoseconds(12_345_500_000_000));
        assert_eq!(source.frame, stkcraft_scenario::ElementFrame::Icrf);
        assert!(engine.execute("object.state", &json!({"name":"ELEMENTS"})).is_err());
    }

    #[test]
    fn kernel_queries_respect_priority_and_compose_sources() {
        let mut engine = Engine::new();
        let dir = std::env::temp_dir().join(format!("stkcraft-priority-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, target, center, x) in [("old.bsp", 42, 0, 10.0), ("new.bsp", 42, 3, 30.0), ("parent.bsp", 3, 0, 40.0)] {
            let path = dir.join(name);
            std::fs::write(&path, synthetic_spk_edge(target, center, x, 0.0, 0.0)).unwrap();
            engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
        }
        let state = engine.execute("kernel.state", &json!({"target": 42, "center": 0, "et": 0.0})).unwrap();
        assert!((state["x"].as_f64().unwrap() - 70.0).abs() < 1e-6);
        assert_eq!(state["kernels"].as_array().unwrap().len(), 2);
        for source in state["kernels"].as_array().unwrap() {
            let path = Path::new(source["path"].as_str().unwrap());
            assert_eq!(source["sha256"], format!("{:x}", Sha256::digest(std::fs::read(path).unwrap())));
            assert_eq!(source["loadOrigin"], "user-supplied");
        }
        let trajectory =
            engine.execute("kernel.trajectory", &json!({"target": 42, "center": 0, "startEt": 0.0, "stopEt": 10.0, "stepSeconds": 10.0})).unwrap();
        assert!((trajectory["samples"][0]["x"].as_f64().unwrap() - 70.0).abs() < 1e-6);
        assert_eq!(trajectory["kernels"].as_array().unwrap().len(), 2);
        for sample in trajectory["samples"].as_array().unwrap() {
            assert_eq!(sample["sources"], state["kernels"]);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn kernel_trajectory_reports_source_change_at_coverage_boundary() {
        let mut engine = Engine::new();
        let dir = std::env::temp_dir().join(format!("stkcraft-trajectory-provenance-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let managed_path = dir.join("earlier.bsp");
        let manual_path = dir.join("later.bsp");
        let earlier = synthetic_spk_edge(42, 0, 10.0, 0.0, 0.0);
        let mut later = synthetic_spk_edge(42, 0, 20.0, 0.0, 0.0);
        push_f64(&mut later, 1048, 1.0);
        std::fs::write(&managed_path, &earlier).unwrap();
        std::fs::write(&manual_path, &later).unwrap();
        let earlier_hash = format!("{:x}", Sha256::digest(&earlier));
        let later_hash = format!("{:x}", Sha256::digest(&later));
        engine.install_verified_spk(Engine::prepare_verified_spk(&managed_path, &earlier_hash).unwrap()).unwrap();
        engine.execute("kernel.load", &json!({"path":manual_path,"sha256":later_hash})).unwrap();
        let trajectory = engine.execute("kernel.trajectory", &json!({"target":42,"center":0,"startEt":0.0,"stopEt":1.0,"stepSeconds":1.0})).unwrap();
        let samples = trajectory["samples"].as_array().unwrap();
        assert_eq!(samples.len(), 2);
        assert_eq!(samples[0]["et"], 0.0);
        assert_eq!(samples[1]["et"], 1.0);
        assert!((samples[0]["x"].as_f64().unwrap() - 10.0).abs() < 1e-9);
        assert!((samples[1]["x"].as_f64().unwrap() - 20.0).abs() < 1e-9);
        assert_eq!(
            samples[0]["sources"],
            json!([{
                "path":managed_path.canonicalize().unwrap(),
                "sha256":earlier_hash,
                "loadOrigin":"managed-catalog"
            }])
        );
        assert_eq!(
            samples[1]["sources"],
            json!([{
                "path":manual_path.canonicalize().unwrap(),
                "sha256":later_hash,
                "loadOrigin":"user-supplied"
            }])
        );
    }

    #[test]
    #[ignore = "requires local NAIF de440s.bsp and sat441.bsp"]
    fn local_saturn_titan_state_matches_scene_and_sampled_trajectory() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kernels/naif");
        let base = root.join("de440s.bsp");
        let saturn = root.join("sat441.bsp");
        assert!(base.is_file() && saturn.is_file(), "local NAIF kernels are required");
        let mut engine = sample_engine();
        for path in [base, saturn] {
            let path = path.canonicalize().unwrap();
            engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
        }
        let et = engine.spice_et(engine.current_epoch().unwrap()).unwrap();
        let state = engine.execute("kernel.state", &json!({"target": 606, "center": 699, "et": et})).unwrap();
        let expected = stkcraft_math::Vec3::new(state["x"].as_f64().unwrap(), state["y"].as_f64().unwrap(), state["z"].as_f64().unwrap());
        let scene = engine.scene_states().unwrap();
        let relative = scene.body_positions["titan"] - scene.body_positions["saturn"];
        assert!((relative - expected).norm() < 1e-5);
        assert!((1.0e6..1.5e6).contains(&relative.norm()));
        let track = engine
            .execute("kernel.trajectory", &json!({"target": 606, "center": 699, "startEt": et, "stopEt": et + 3600.0, "stepSeconds": 3600.0}))
            .unwrap();
        assert_eq!(track["count"].as_u64(), Some(2));
        assert!((track["samples"][0]["x"].as_f64().unwrap() - expected.x).abs() < 1e-5);
    }

    #[test]
    fn object_state_ssb_composes_across_loaded_kernels() {
        let mut engine = sample_engine();
        crate::time_fixture::load(&mut engine);
        let name = engine.scenario.as_ref().unwrap().satellites[0].name.clone();
        engine.require_scenario_mut().unwrap().satellites[0].orbit_source = OrbitSource::Spk(-42);
        let first = std::env::temp_dir().join(format!("stkcraft-ssb-a-{}.bsp", std::process::id()));
        let second = std::env::temp_dir().join(format!("stkcraft-ssb-b-{}.bsp", std::process::id()));
        let probe = std::env::temp_dir().join(format!("stkcraft-ssb-probe-{}.bsp", std::process::id()));
        std::fs::write(&first, synthetic_spk_edge(399, 301, 1000.0, 0.0, 0.0)).unwrap();
        std::fs::write(&second, synthetic_spk_edge(301, 0, 500.0, 0.0, 0.0)).unwrap();
        std::fs::write(&probe, synthetic_spk_edge(-42, 399, 7000.0, 0.0, 0.0)).unwrap();
        engine.execute("kernel.load", &fixture_kernel_params(&probe)).unwrap();
        engine.execute("kernel.load", &fixture_kernel_params((first.display().to_string()).as_ref())).unwrap();
        assert!(engine.execute("object.state", &json!({"name": name, "origin": "ssb"})).is_err());
        engine.execute("kernel.load", &fixture_kernel_params((second.display().to_string()).as_ref())).unwrap();
        let ssb = engine.execute("object.state", &json!({"name": name, "origin": "ssb"})).unwrap();
        assert_eq!(ssb.get("origin").and_then(Value::as_str), Some("ssb"));
        assert_eq!(ssb.get("global").and_then(Value::as_bool), Some(true));
        assert!((ssb["x"].as_f64().unwrap() - 8500.0).abs() < 1e-6);
        assert_eq!(ssb["kernels"].as_array().unwrap().len(), 3);
        engine.execute("object.create.sensor", &json!({"name":"SPK-SENSOR","parent":name,"halfAngleDeg":10.0,"azDeg":0.0,"elDeg":0.0})).unwrap();
        for origin in ["ssb", "heliocentric"] {
            assert!(engine.execute("object.state", &json!({"name":"SPK-SENSOR", "origin":origin})).is_err());
        }
        for frame in ["ecef", "bodyfixed"] {
            assert!(engine.execute("object.state", &json!({"name":"SPK-SENSOR", "frame":frame})).is_err());
        }
        std::fs::remove_file(first).unwrap();
        std::fs::remove_file(second).unwrap();
        std::fs::remove_file(probe).unwrap();
    }
    #[test]
    fn object_state_ssb_requires_kernel_and_adds_earth_offset() {
        let mut engine = sample_engine();
        crate::time_fixture::load(&mut engine);
        let name = engine.scenario.as_ref().unwrap().satellites[0].name.clone();
        engine.require_scenario_mut().unwrap().satellites[0].orbit_source = OrbitSource::Spk(-42);
        let missing = engine.execute("object.state", &json!({"name": name, "origin": "ssb"}));
        assert!(missing.is_err());
        assert!(missing.unwrap_err().to_string().contains("SPK"), "clear no-kernel error");

        let path = std::env::temp_dir().join(format!("stkcraft-ssb-{}.bsp", std::process::id()));
        let probe = std::env::temp_dir().join(format!("stkcraft-ssb-probe-earth-{}.bsp", std::process::id()));
        std::fs::write(&path, synthetic_spk_earth_ssb()).unwrap();
        std::fs::write(&probe, synthetic_spk_edge(-42, 399, 7000.0, 0.0, 0.0)).unwrap();
        engine.execute("kernel.load", &fixture_kernel_params((path.display().to_string()).as_ref())).unwrap();
        engine.execute("kernel.load", &fixture_kernel_params(&probe)).unwrap();
        let geo = engine.execute("object.state", &json!({"name": name, "minutes": 0.0})).unwrap();
        let ssb = engine.execute("object.state", &json!({"name": name, "minutes": 0.0, "origin": "ssb"})).unwrap();
        assert_eq!(ssb.get("origin").and_then(Value::as_str), Some("ssb"));
        assert_eq!(ssb.get("global").and_then(Value::as_bool), Some(true));
        let dx = ssb.get("x").and_then(Value::as_f64).unwrap_or(0.0) - geo.get("x").and_then(Value::as_f64).unwrap_or(0.0);
        assert!(dx.abs() > 1.0e6, "SSB state should add the Earth-SSB offset: {dx}");
        assert!(engine.execute("object.state", &json!({"name": name, "origin": "ssb", "frame": "ecef"})).is_err());
        std::fs::remove_file(path).unwrap();
        std::fs::remove_file(probe).unwrap();
    }
    #[test]
    fn object_state_bodyfixed_matches_render_rotation_for_earth_and_mars() {
        let mut engine = sample_engine();
        let name = engine.scenario.as_ref().unwrap().satellites[0].name.clone();
        let time = engine.scenario.as_ref().unwrap().epoch;
        let eop = engine.scenario.as_ref().unwrap().eop.clone().unwrap_or_default();
        let geo = engine.scenario.as_ref().unwrap().object_state_in_origin(&name, Frame::Icrf, 0.0, Origin::Geocentric).unwrap();
        let expected = stkcraft_frames::transform(Frame::Icrf, Frame::Itrf, geo.position, time, &eop).unwrap();
        let fixed = engine.execute("object.state", &json!({"name": name, "frame": "bodyfixed"})).unwrap();
        assert_eq!(fixed.get("frame").and_then(Value::as_str), Some("bodyfixed"));
        assert_eq!(fixed.get("body").and_then(Value::as_str), Some("earth"));
        let x = fixed.get("x").and_then(Value::as_f64).unwrap_or(0.0);
        assert!((x - expected.x).abs() < 1e-6, "Earth bodyfixed must match ITRF render path");

        engine.execute("object.create.facility", &json!({"name": "EARTH-BASE", "lat": 35.0, "lon": -116.0, "height": 1.0})).unwrap();
        let facility = engine.execute("object.state", &json!({"name": "EARTH-BASE", "frame": "bodyfixed"})).unwrap();
        assert_eq!(facility.get("frame").and_then(Value::as_str), Some("bodyfixed"));
        assert_eq!(facility.get("body").and_then(Value::as_str), Some("earth"));

        engine
            .execute(
                "object.create.satellite",
                &json!({"name": "MARS-ORBITER", "body": "mars", "orbit": {"semiMajorAxisKm": 8000.0, "eccentricity": 0.02, "inclinationDeg": 25.0, "raanDeg": 40.0, "argPerigeeDeg": 60.0, "epochTai":{"seconds":0,"nanoseconds":0}, "frame":"icrf","dynamicalConvention":"barycentricTdbScaled", "trueAnomalyDeg": 10.0}}),
            )
            .unwrap();
        engine.execute("object.create.facility", &json!({"name": "MARS-BASE", "body": "mars", "lat": 10.0, "lon": 20.0, "height": 0.5})).unwrap();
        assert!(engine.execute("object.state", &json!({"name":"MARS-ORBITER", "frame":"bodyfixed"})).is_err());
        let mars_facility = engine.execute("object.state", &json!({"name": "MARS-BASE", "frame": "bodyfixed"})).unwrap();
        assert_eq!(mars_facility.get("body").and_then(Value::as_str), Some("mars"));

        assert!(engine.execute("object.state", &json!({"name": name, "frame": "bodyfixed", "origin": "heliocentric"})).is_err());
        assert!(engine.execute("object.state", &json!({"name": name, "frame": "bodyfixed", "origin": "ssb"})).is_err());
    }
}
