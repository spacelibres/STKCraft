//! Command registry. Every user-visible behaviour is a CommandSpec; M1 adds object kinds,
//! display settings, undo/redo and the v2 .stkcraft file while keeping the M0 commands.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::collections::{BTreeSet, HashMap};
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::Arc;

mod analysis;
mod project;
pub use project::{NativeProjectError, ProjectOems, ProjectSources};
pub mod compute;
pub use compute::LocalClient;
pub use stkcraft_modules as modules;
mod lighting;
mod lla;
pub use lighting::{LightingTimes, SunSource};
mod track;
pub use analysis::{AnalysisJob, CompletedAnalysis, PendingAnalysis};
pub use lla::{LlaPoint, LlaSample, LlaTrack};
pub use track::{CartesianSample, CartesianTrack};
pub mod atmosphere;
pub mod diagnostics;
pub mod environment;
pub mod intervals;
mod knowledge;
#[cfg(not(target_arch = "wasm32"))]
pub mod managed;
mod params;
pub mod safety;
// Command handlers live in `commands/<domain>.rs`; the registry below refers to them by name.
mod commands;
use commands::*;
#[cfg(test)]
#[path = "../tests/support/time_fixture.rs"]
mod time_fixture;

pub use knowledge::{KnowledgeCheckReport, KnowledgeWriteReport, check_knowledge_files, write_knowledge_files};
pub use params::ParamSpec;
use std::time::Duration;

use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use stkcraft_access::{AccessConstraint, AccessRequest, AccessSolution, AccessWindow, EventBoundary, SearchMode, solve_access_with_resolver};
use stkcraft_ai_api::{
    AiConfig, AiError, HttpProviderFactory, MockProvider, Provider, RagContext, build_rag_context, prepare_messages, resolve_api_key,
};
use stkcraft_ephem::SpkSet;
use stkcraft_ephem::spice::{BinaryPck, Ck, Fk, Lsk, MetaKernel, SpiceError, Spk, SpkState, TextPck};
use stkcraft_ephem::trajectory::{BodyTrajectories, BodyTrajectory, BodyTrajectorySample, TrajectoryUnavailable};
use stkcraft_formats::stk_sc::{self, ImportReport, ImportedKind, ImportedObject};
pub use stkcraft_report::MAX_REPORT_ROWS;
pub use stkcraft_report::access::Sample as AccessSample;
pub use stkcraft_report::aer::{PassSummary as AerPassSummary, RateSample as AerRateSample, Sample as AerSample};
pub use stkcraft_report::lighting::{Lighting as LightingPhase, Playback as LightingPlayback};
pub use stkcraft_report::orbit::Sample as OrbitSample;
#[cfg(test)]
use stkcraft_report::orbit_sample_minutes;
use stkcraft_report::{MAX_CHART_PIXELS, ReportError, ReportKind, ReportRequest, generate_with_resolver as generate_report, to_csv, to_txt};
pub use stkcraft_scenario::Frame;
use stkcraft_scenario::{
    AccessSettings, BodyId, Boresight, CentralBody, DynamicalConvention, Eop, GmBinding, HpopIntegrator, HpopOptions, LengthUnit, ObjectRef,
    ObjectState, OrbitElements, OrbitSource, Origin, Propagator, SCENARIO_SCHEMA_VERSION, Satellite, Scenario, ScenarioError, SensorFov, TimeFormat,
    body_slug,
};
use stkcraft_standards::{Citation, Library, LibraryError};
use stkcraft_time::{Epoch, TimeSpan};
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
    /// Catalog ids that a loaded SPK describes but that have no SPK chain to Earth at this ET.
    /// The host resolver refuses them, so scenes must hide them instead of drawing an analytic state.
    pub kernel_unavailable: BTreeSet<String>,
}

/// Identity used to reject results from an obsolete scenario, kernel set or EOP.
/// `kernel_set` and `eop` are content identities: equal data gives equal digests,
/// whichever engine or edit history produced it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneRevision {
    scenario: stkcraft_scenario::ScenarioIdentity,
    // Embedders can shift the public TAI epoch and limits together while
    // preserving both offsets. Never relabel a completed run with new dates.
    timeline: [stkcraft_time::Epoch; 3],
    sampling_bits: [u64; 2],
    revision: u64,
    kernel_generation: usize,
    kernel_set: [u8; 32],
    eop: Option<[u8; 32]>,
    // Binding content is covered by the scenario revision. Background
    // verification can also withdraw individual sources without an edit.
    published_gm: Option<BTreeSet<i32>>,
}

impl SceneRevision {
    /// SHA-256 over the loaded kernels' kind, origin and content hash in priority order; paths are excluded.
    pub fn kernel_set_sha256(&self) -> String {
        hex_digest(&self.kernel_set)
    }

    /// SHA-256 over the scenario EOP values, source and version; `None` when the scenario has no EOP.
    pub fn eop_sha256(&self) -> Option<String> {
        self.eop.as_ref().map(hex_digest)
    }
}

fn hex_digest(digest: &[u8; 32]) -> String {
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Length-prefixed so adjacent fields cannot be re-split into a different identity.
fn hash_field(hasher: &mut Sha256, bytes: &[u8]) {
    hasher.update((bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

fn kernel_set_identity(kernels: &[Arc<LoadedKernel>]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hash_field(&mut hasher, b"stkcraft.kernel_set.v1");
    hasher.update((kernels.len() as u64).to_le_bytes());
    for kernel in kernels {
        hash_field(&mut hasher, kernel.kind().as_bytes());
        hash_field(&mut hasher, kernel.origin_label().as_bytes());
        hash_field(&mut hasher, kernel.content_sha256.as_bytes());
    }
    let digest = hasher.finalize().into();
    stkcraft_trace::function_result("engine::kernel_set_identity", || {
        json!({
            "input":{"kernels":kernels.len()},"output":{"sha256":hex_digest(&digest)}
        })
    });
    digest
}

/// Adding +0.0 maps -0.0 to +0.0 (IEEE 754, round to nearest), and every NaN maps to one
/// pattern, so values that describe the same orientation hash alike.
fn canonical_bits(value: f64) -> u64 {
    if value.is_nan() { f64::NAN.to_bits() } else { (value + 0.0).to_bits() }
}

/// Pure; traced at the `Engine::scene_revision` boundary (`scene.revision` DEBUG record).
fn eop_identity(eop: Option<&Eop>) -> Option<[u8; 32]> {
    let eop = eop?;
    let mut hasher = Sha256::new();
    hash_field(&mut hasher, b"stkcraft.eop.v1");
    for value in [eop.ut1_minus_utc_s, eop.xp_arcsec, eop.yp_arcsec] {
        hasher.update(canonical_bits(value).to_le_bytes());
    }
    hash_field(&mut hasher, eop.source.as_bytes());
    hash_field(&mut hasher, eop.version.as_bytes());
    Some(hasher.finalize().into())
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
    #[error("another analysis is in progress")]
    AnalysisBusy,
    #[error("analysis cancelled")]
    AnalysisCancelled,
    #[error("analysis inputs changed, compute again")]
    StaleAnalysis,
    #[error("analysis worker unavailable")]
    AnalysisWorker,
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

/// Stable, non-sensitive failure class for all command transports and diagnostics.
pub fn error_class(error: &EngineError) -> &'static str {
    let class = match error {
        EngineError::AnalysisBusy => "analysis_busy",
        EngineError::AnalysisCancelled => "analysis_cancelled",
        EngineError::StaleAnalysis => "stale_analysis",
        EngineError::AnalysisWorker => "analysis_worker",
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
    };
    stkcraft_trace::function_result("engine::error_class", || json!({"input":{"error":true},"output":{"class":class}}));
    class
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

/// What running a command may do, seen from its caller. MCP tool annotations, the knowledge pack's
/// read-only flag and the AI rule "read-only commands run, everything else needs the user's
/// confirmation" all come from this one declaration; nothing is inferred from the command id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Reads the session and scenario only: changes neither, writes no file, sends nothing out.
    ReadOnly,
    /// Changes scenario or session state in a way another command can reverse.
    Mutating,
    /// Replaces or removes scenario content: a new, loaded or imported scenario, removed objects.
    Destructive,
    /// Writes a file or sends data outside the application (save, report or chart file, AI request).
    External,
}

impl Effect {
    /// Stable name for the knowledge pack, MCP and diagnostics.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ReadOnly => "read_only",
            Self::Mutating => "mutating",
            Self::Destructive => "destructive",
            Self::External => "external",
        }
    }

    /// Whether a caller may run the command without the user's confirmation.
    pub const fn is_read_only(self) -> bool {
        matches!(self, Self::ReadOnly)
    }
}

#[derive(Clone)]
pub struct CommandSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub menu: &'static str,
    pub effect: Effect,
    pub run: CommandFn,
    /// Declared parameters: the JSON Schema and the unknown-key check run before the command;
    /// `None` while the command is not described yet.
    pub params: Option<ParamSpec>,
}

pub struct Engine {
    pub scenario: Option<Scenario>,
    pub minutes: f64,
    commands: Vec<CommandSpec>,
    undo_stack: Vec<Scenario>,
    redo_stack: Vec<Scenario>,
    kernels: Vec<Arc<LoadedKernel>>,
    // Process-local attitude source, separate from the orbital kernel set.
    pointing: Option<Box<PointingSource>>,
    analysis: analysis::Slot,
    /// Verified OEM ephemerides of this session by verified file identity and interpolation policy, or why a referenced file is unavailable.
    oem_sources: HashMap<stkcraft_scenario::OemSource, Result<Arc<stkcraft_formats::oem::OemEphemeris>, String>>,
    // Scope host paths to the complete identities in the original detached
    // snapshot. Undo/redo preserves those identities and never serializes paths.
    project_files: Arc<project::BoundFiles>,
    kernel_load_identity: Arc<()>,
    cio: Option<Arc<stkcraft_frames::IersCio>>,
    prepared_manual_spk: Option<PreparedManualSpk>,
    gm_policy: GmSnapshotPolicy,
    scenario_revision: u64,
    standards: Option<Library>,
    standards_revision: u64,
    ai_config: AiConfig,
    ai_provider: AiProvider,
    ai_api_key: Option<String>,
    ai_http_factory: Option<HttpProviderFactory>,
    knowledge: Option<stkcraft_knowledge::KnowledgePack>,
    // Session-only, shared by history snapshots of one project. Names may be reused.
    hidden_objects: BTreeSet<u32>,
    diagnostics: Option<diagnostics::Diagnostics>,
}

/// Where a session's mission snapshots take verified PCK GM from. Headless sessions verify the bound
/// files synchronously for each operation. A GUI session publishes its one background verification
/// and every consumer in that process (views, panels, an in-process control channel) uses only it,
/// refusing element states until it is current, so the UI thread never reads PCK files.
enum GmSnapshotPolicy {
    Synchronous,
    Published(Option<Arc<ValidatedGm>>),
}

/// Reason a GUI-session consumer gets while its background PCK verification is not current.
const GM_PENDING: &str = "pending background PCK verification";

/// Verified GM per NAIF id: the binding and its verification result.
type GmByNaifId = HashMap<i32, (GmBinding, Result<f64, String>)>;

/// A moved document can keep its scenario identity, revision and kernel
/// generation. Its old verification must not authorize a different session.
#[derive(Clone, Debug)]
struct VerificationScope(Arc<()>);

impl PartialEq for VerificationScope {
    fn eq(&self, other: &Self) -> bool {
        let same = Arc::ptr_eq(&self.0, &other.0);
        stkcraft_trace::function_result("engine::VerificationScope::eq", || {
            json!({
                "input":{"source":"engine_session"},"output":{"same_session":same}
            })
        });
        same
    }
}
impl Eq for VerificationScope {}

fn pending_gm(bindings: &[GmBinding]) -> GmByNaifId {
    bindings.iter().map(|binding| (binding.naif_id, (binding.clone(), Err(GM_PENDING.to_string())))).collect()
}

/// One operation's immutable view of its externally verified GM bindings.
pub struct MissionSnapshot<'a> {
    engine: &'a Engine,
    gm: HashMap<i32, (GmBinding, Result<f64, String>)>,
}

/// Identity of an interactive validation request; includes bindings and scenario instance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GmValidationKey {
    scope: VerificationScope,
    revision: u64,
    kernel_generation: usize,
    scenario_identity: stkcraft_scenario::ScenarioIdentity,
    epoch_nanoseconds: i128,
    bindings: Vec<GmBinding>,
}

pub struct GmValidationTask {
    key: GmValidationKey,
    files: Arc<project::BoundFiles>,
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
        let gm = verify_gm_bindings(&self.key.bindings, &self.files);
        stkcraft_trace::function_result("engine::GmValidationTask::validate", || {
            let verified = gm.values().filter(|(_, value)| value.is_ok()).count();
            json!({"input":{"bindings":self.key.bindings.len(),"selected":self.files.gm.len(),"source":"PCK","units":"km^3/s^2"},
                "output":{"verified":verified},"error":verified!=self.key.bindings.len()})
        });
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
        let result = self.engine.analysis.checkpoint().and_then(|()| self.engine.mission_state_with_gm(name, frame, minutes, &self.gm));
        stkcraft_trace::function_result("engine::MissionSnapshot::mission_state", || {
            json!({
                "input":{"minutes":minutes,"time_scale":"TAI","frame":format!("{frame:?}")},
                "output":{"resolved":result.is_ok(),"units":"km,km/s"},"error":result.is_err()
            })
        });
        result
    }

    /// Body-fixed state relative to the object's dynamical owner, from this snapshot's GM.
    pub fn mission_state_body_fixed(&self, name: &str, minutes: f64) -> Result<ObjectState, ScenarioError> {
        self.engine.mission_state_body_fixed_with_gm(name, minutes, &self.gm)
    }

    /// Host-state source label of an element satellite at `minutes`: the same host query its
    /// mission state is composed from. Used for report provenance columns.
    pub fn orbit_host_source(&self, name: &str, minutes: f64) -> Result<String, ScenarioError> {
        let result = self.engine.analysis.checkpoint().and_then(|()| self.engine.orbit_host_source(name, minutes));
        stkcraft_trace::function_result("engine::MissionSnapshot::orbit_host_source", || {
            json!({
                "input":{"minutes":minutes,"time_scale":"TAI","frame":"icrf"},
                "output":result.as_ref().ok().map(|v|host_source_class(v)),"error":result.as_ref().err().map(scenario_error_class)
            })
        });
        result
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
                                .map(|(_, spk)| verified_spk_hash(spk).ok())
                                .collect();
                            let unverified_sources = hashes.iter().filter(|hash| hash.is_none()).count();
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
                            "representative_samples":sample_values,"source_sha256":hashes,"unverified_sources":unverified_sources,"source_resolution":"trajectory aggregate; not per sample"})
                        })
                        .collect();
                    let missing: Vec<_> =
                        batch.unavailable.iter().map(|item| json!({"body":item.body_id,"class":item.reason_class,"reason":item.reason})).collect();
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
        const MAX_WINDOW_SECONDS: f64 = 250.0 * 365.25 * 86_400.0;
        let host = stkcraft_ephem::BodyCatalog::get(&self.host_id).ok_or_else(|| invalid_params("unknown trajectory host"))?;
        let epoch_et = self.epoch_et;
        let children: Vec<_> = stkcraft_ephem::BodyCatalog::children(host.id).take(MAX_CHILDREN + 1).collect();
        if children.len() > MAX_CHILDREN {
            return Err(invalid_params("natural-body trajectory count exceeds limit"));
        }
        let loaded = &self.kernels;
        let spks: Vec<&Spk> = loaded.iter().map(|(_, spk)| spk).collect();
        // Unknown coverage changes must never be bridged by a line.
        let boundaries = spk_coverage_boundaries(&spks)?;
        let set = SpkSet::new(&spks);
        let mut batch = BodyTrajectories { host_id: host.id.into(), epoch_et, trajectories: Vec::new(), unavailable: Vec::new() };
        for body in children {
            let current = match set.state_between(body.naif_id, host.naif_id, epoch_et) {
                Ok(value) => value,
                Err(SpiceError::NoSegment { .. } | SpiceError::OutOfRange) => {
                    // The window is sized from the epoch state, so no trajectory is sampled; say whether
                    // loaded SPK data describes the body (at other times or through another edge).
                    let (reason_class, reason) = if kernel_described_coverage(&spks, body.naif_id).is_some() {
                        (
                            "uncovered_at_epoch",
                            "kernel state unavailable at epoch; loaded SPK data describes this body at other times or through another edge",
                        )
                    } else {
                        ("not_kernel_described", "kernel state unavailable at epoch; no loaded SPK describes this body")
                    };
                    batch.unavailable.push(TrajectoryUnavailable { body_id: body.id.into(), reason_class, reason: reason.into() });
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
                batch.unavailable.push(TrajectoryUnavailable {
                    body_id: body.id.into(),
                    reason_class: "window_unestimable",
                    reason: "sampling window cannot be estimated from state".into(),
                });
                continue;
            }
            let window = window.clamp(60.0, MAX_WINDOW_SECONDS);
            let start_et = epoch_et - window * 0.5;
            let stop_et = epoch_et + window * 0.5;
            if !start_et.is_finite() || !stop_et.is_finite() || start_et >= epoch_et || stop_et <= epoch_et {
                batch.unavailable.push(TrajectoryUnavailable {
                    body_id: body.id.into(),
                    reason_class: "window_precision",
                    reason: "sampling window is outside time precision".into(),
                });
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
    /// A count is a sound stale-load guard because kernels are append-only (no unload or
    /// replace exists); `SceneRevision` carries the content identity of the set.
    pub fn kernel_generation(&self) -> usize {
        self.kernels.len()
    }

    pub fn current_epoch(&self) -> Result<Epoch, EngineError> {
        let scenario = self.require_scenario()?;
        Ok(scenario.epoch.checked_add(TimeSpan::from_seconds_f64(self.minutes * 60.0)?)?)
    }

    /// DEBUG contract: one deduplicated `scene.revision` record per distinct revision, with
    /// counts and digests only; paths, object names and EOP values or source text are never recorded.
    pub fn scene_revision(&self) -> Option<SceneRevision> {
        let result = self.scenario.as_ref().map(|scenario| SceneRevision {
            scenario: scenario.identity(),
            timeline: [scenario.epoch, scenario.start, scenario.stop],
            sampling_bits: [scenario.access.step_seconds.to_bits(), scenario.access.tolerance_seconds.to_bits()],
            revision: self.scenario_revision,
            kernel_generation: self.kernel_generation(),
            kernel_set: kernel_set_identity(&self.kernels),
            eop: scenario
                .daily_eop()
                .map(|(daily, table)| {
                    let mut hash = Sha256::new();
                    hash_field(&mut hash, b"stkcraft.finals2000a.bulletin-a.linear-tai.v1");
                    hash_field(&mut hash, daily.sha256.as_bytes());
                    hash.update([u8::from(daily.allow_predicted), u8::from(table.is_some())]);
                    // Preserve the identity of legacy archives. A CIO result
                    // cannot be reused across model or coefficient revisions.
                    if let stkcraft_frames::EarthRotation::Iers2010(series) = scenario.earth_rotation() {
                        hash_field(&mut hash, stkcraft_frames::CIO_MODEL.as_bytes());
                        for (_, digest) in stkcraft_frames::CIO_TABLES {
                            hash_field(&mut hash, digest.as_bytes());
                        }
                        hash.update([u8::from(series.is_some())]);
                    }
                    hash.finalize().into()
                })
                .or_else(|| eop_identity(scenario.eop.as_ref())),
            published_gm: match &self.gm_policy {
                // Equal NAIF ids alone do not authenticate a verification for this
                // scenario. Use the same eligibility rule as current_gm.
                GmSnapshotPolicy::Published(Some(snapshot)) if self.prepare_gm_validation().is_ok_and(|task| task.key == snapshot.key) => {
                    Some(snapshot.gm.iter().filter_map(|(id, (_, value))| value.is_ok().then_some(*id)).collect())
                }
                _ => None,
            },
        });
        if let Some(log) = &self.diagnostics {
            let kernel_set = result.as_ref().map(SceneRevision::kernel_set_sha256);
            let eop = result.as_ref().and_then(SceneRevision::eop_sha256);
            let published_gm = result.as_ref().and_then(|r| r.published_gm.as_ref());
            let timing = result.as_ref().map(|r| (r.timeline, r.sampling_bits));
            let signature = format!("{timing:?}:{}:{kernel_set:?}:{eop:?}:{published_gm:?}", self.scenario_revision);
            log.revision(
                signature,
                json!({"function":"Engine::scene_revision", "outcome": if result.is_some() { "revision" } else { "no_scenario" },
                "time_scale":"TAI","timing":self.scenario.as_ref().map(|s|json!({"epoch":s.epoch.parts().ok(),
                    "start":s.start.parts().ok(),"stop":s.stop.parts().ok(),"step_s":s.access.step_seconds,"tolerance_s":s.access.tolerance_seconds})),
                "scenario_revision":self.scenario_revision, "kernel_count":self.kernels.len(), "kernel_set_sha256":kernel_set,
                "eop_present":eop.is_some(), "eop_sha256":eop, "published_gm_count":published_gm.map(BTreeSet::len)}),
            );
        }
        result
    }

    /// Select the highest-priority loaded LSK only when its leap table agrees with
    /// the application's UTC policy. A hash identifies bytes, not their publisher.
    pub fn kernel_time_model(&self) -> Result<KernelTimeModel, EngineError> {
        let result = (|| {
            for kernel in self.kernels.iter().rev() {
                if let KernelData::Lsk(lsk) = &kernel.data {
                    return Ok(KernelTimeModel {
                        model: checked_lsk_time_model(lsk)?,
                        sha256: kernel.text_sha256.clone().ok_or_else(|| invalid_params("LSK identity unavailable"))?,
                        load_origin: match kernel.origin {
                            KernelLoadOrigin::Manual => "user-supplied",
                            KernelLoadOrigin::Managed => "managed-catalog",
                        },
                    });
                }
            }
            Err(invalid_params("LSK time model is unavailable"))
        })();
        stkcraft_trace::function_result("engine::Engine::kernel_time_model", || {
            json!({"input":{"kernels":self.kernels.len(),"policy":stkcraft_time::POLICY_ID},
                "output":result.as_ref().ok().map(|m|json!({"sha256":m.sha256,"origin":m.load_origin,"scale":"TDB"})),
                "error":result.as_ref().err().map(error_class)})
        });
        result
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

    /// Protect active sources when writing scene-derived files. For a
    /// possible hard link or renamed copy, inspect only the proposed output.
    pub fn check_source_output(&self, path: &Path) -> Result<(), EngineError> {
        let result = (|| {
            self.check_session_output(path)?;
            self.check_kernel_output(path)?;
            if let Some(scene) = &self.scenario {
                scene.check_oem_output(path)?;
            }
            Ok(())
        })();
        stkcraft_trace::function_result("engine::Engine::check_source_output", || {
            json!({
                "input":{"kernels":self.kernels.len(),"has_scenario":self.scenario.is_some()},
                "output":{"allowed":result.is_ok()},"error":result.as_ref().err().map(error_class)
            })
        });
        result
    }

    /// Paths selected by the host must remain read-only even when the bytes
    /// change and no longer match the saved digest. Never resolve paths from
    /// the portable document here. Ordinary native sessions have no bindings.
    fn check_session_output(&self, path: &Path) -> Result<(), EngineError> {
        let result = (|| {
            self.check_standards_output(path)?;
            let files = &self.project_files;
            if files.oem.is_empty() && files.eop.is_none() && files.gm.is_empty() && files.cio.is_empty() {
                return Ok(());
            }
            let io = |e: std::io::Error| invalid_params(format!("session output verification failed: {}", e.kind()));
            let resolve = |p: &Path| match p.canonicalize() {
                Ok(real) => Ok(real),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => std::path::absolute(p).map_err(io),
                Err(e) => Err(io(e)),
            };
            let target = resolve(path)?;
            // A hard link can still reach a protected input after its bytes
            // change and its recorded digest no longer identifies it.
            #[cfg(any(unix, windows))]
            let identity = |p: &Path| match file_id::get_file_id(p) {
                Ok(id) => Ok(Some(id)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(io(e)),
            };
            #[cfg(any(unix, windows))]
            let destination_id = identity(path)?;
            for source in files.oem.values().chain(files.eop.iter()).chain(files.gm.values().map(|(_, p)| p)).chain(files.cio.iter()) {
                #[cfg(any(unix, windows))]
                let alias = destination_id.is_some() && identity(source)? == destination_id;
                #[cfg(not(any(unix, windows)))]
                let alias = false;
                if source == path || resolve(source)? == target || alias {
                    return Err(invalid_params("output would overwrite a host-selected project source"));
                }
            }
            Ok(())
        })();
        stkcraft_trace::function_result("engine::Engine::check_session_output", || {
            json!({
                "input":{"oem_identities":self.project_files.oem.len(),"daily_eop":self.project_files.eop.is_some(),
                    "gm_bindings":self.project_files.gm.len(),"cio_files":self.project_files.cio.len(),"path_bytes":path.as_os_str().len()},
                "output":{"allowed":result.is_ok()},"error":result.as_ref().err().map(error_class)
            })
        });
        result
    }

    /// Changes even when the same directory is mounted again with different permissions.
    pub fn standards_revision(&self) -> u64 {
        stkcraft_trace::function_result("engine::Engine::standards_revision", || {
            json!({
                "input":{"mounted":self.standards.is_some()},"output":{"revision":self.standards_revision}
            })
        });
        self.standards_revision
    }

    /// Compare same-sized candidates to indexed references to reject external hard links.
    fn check_standards_output(&self, path: &Path) -> Result<(), EngineError> {
        let mut inspected = false;
        let result = (|| {
            let _protected = self.analysis.check_library_path(path)?;
            let Some(library) = &self.standards else { return Ok(()) };
            let failed = || invalid_params("path: cannot verify a mounted reference");
            let meta = match path.symlink_metadata() {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
                other => other.map_err(|_| failed())?,
            };
            if !meta.is_file() {
                return Err(failed());
            }
            let bytes = meta.len();
            if library.documents().iter().any(|doc| doc.metadata.size_bytes == bytes) {
                inspected = true;
                let mut hash = Sha256::new();
                let mut reader = std::fs::File::open(path).map_err(|_| failed())?.take(bytes.saturating_add(1));
                let copied = std::io::copy(&mut reader, &mut hash).map_err(|_| failed())?;
                if copied != bytes || library.document_by_sha256(&format!("{:x}", hash.finalize())).is_some() {
                    return Err(invalid_params("path: output matches a mounted reference"));
                }
            }
            Ok(())
        })();
        stkcraft_trace::function_result(
            "engine::Engine::check_standards_output",
            || json!({"input":{"mounted":self.standards.is_some()},"output":{"digest_checked":inspected,"allowed":result.is_ok()},"error":result.as_ref().err().map(error_class)}),
        );
        result
    }

    fn check_kernel_output(&self, path: &Path) -> Result<(), EngineError> {
        let mut inspected = false;
        let result = (|| {
            if self.kernels.is_empty() {
                return Ok(());
            }
            let io = |e: std::io::Error| invalid_params(format!("output verification failed: {}", e.kind()));
            let refused = || invalid_params("output would overwrite a loaded kernel");
            let target = match path.canonicalize() {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
                other => other.map_err(io)?,
            };
            if self.kernels.iter().any(|k| k.path == target) {
                return Err(refused());
            }
            let metadata = target.metadata().map_err(io)?;
            if !metadata.is_file() {
                return Err(invalid_params("output must be a regular file"));
            }
            let bytes = metadata.len();
            if self.kernels.iter().any(|k| k.bytes == bytes) {
                if bytes > MAX_KERNEL_BYTES {
                    return Err(refused());
                }
                inspected = true;
                let mut hash = Sha256::new();
                let mut reader = std::fs::File::open(target).map_err(io)?.take(bytes + 1);
                let copied = std::io::copy(&mut reader, &mut hash).map_err(io)?;
                let digest = format!("{:x}", hash.finalize());
                if copied != bytes || self.kernels.iter().any(|k| k.content_sha256.eq_ignore_ascii_case(&digest)) {
                    return Err(refused());
                }
            }
            Ok(())
        })();
        stkcraft_trace::function_result("engine::Engine::check_kernel_output", || {
            json!({
                "input":{"kernels":self.kernels.len()},"output":{"checked_digest":inspected,"allowed":result.is_ok()},
                "error":result.as_ref().err().map(error_class)
            })
        });
        result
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

    /// DEBUG contract `engine::Engine::new`: no inputs; the number of registered commands and the
    /// count per declared effect out.
    pub fn new() -> Self {
        let engine = Self::with_registered_commands();
        stkcraft_trace::function_result("engine::Engine::new", || {
            let count = |effect: Effect| engine.commands.iter().filter(|spec| spec.effect == effect).count();
            json!({"output": {
                "commands": engine.commands.len(),
                "read_only": count(Effect::ReadOnly),
                "mutating": count(Effect::Mutating),
                "destructive": count(Effect::Destructive),
                "external": count(Effect::External)
            }})
        });
        engine
    }

    /// The engine with every command registered and its effect declared; traced by [`Engine::new`].
    fn with_registered_commands() -> Self {
        Self {
            scenario: None,
            minutes: 0.0,
            commands: vec![
                CommandSpec {
                    id: "scenario.new",
                    label: "New Scenario",
                    menu: "Scenario",
                    effect: Effect::Destructive,
                    run: cmd_scenario_new,
                    params: Some(params::spec::<params::ScenarioNew>()),
                },
                CommandSpec {
                    id: "scenario.sample",
                    label: "Load Sample",
                    menu: "Scenario",
                    effect: Effect::Destructive,
                    run: cmd_scenario_sample,
                    params: Some(params::spec::<params::NoParams>()),
                },
                CommandSpec {
                    id: "scenario.demo",
                    label: "Load Demo Scenario",
                    menu: "Scenario",
                    effect: Effect::Destructive,
                    run: cmd_scenario_demo,
                    params: Some(params::spec::<params::NoParams>()),
                },
                CommandSpec {
                    id: "scenario.set",
                    label: "Set Scenario",
                    menu: "Scenario",
                    effect: Effect::Mutating,
                    run: cmd_scenario_set,
                    params: Some(params::spec::<params::ScenarioSet>()),
                },
                CommandSpec {
                    id: "scenario.info",
                    label: "Scenario Info",
                    menu: "Scenario",
                    effect: Effect::ReadOnly,
                    run: cmd_scenario_info,
                    params: Some(params::spec::<params::NoParams>()),
                },
                CommandSpec {
                    id: "scenario.save",
                    label: "Save Scenario",
                    menu: "Scenario",
                    effect: Effect::External,
                    run: cmd_scenario_save,
                    params: Some(params::spec::<params::ScenarioPath>()),
                },
                CommandSpec {
                    id: "scenario.load",
                    label: "Open Scenario",
                    menu: "Scenario",
                    effect: Effect::Destructive,
                    run: cmd_scenario_load,
                    params: Some(params::spec::<params::ScenarioPath>()),
                },
                CommandSpec {
                    id: "scenario.import.sc",
                    label: "Import STK Scenario",
                    menu: "Scenario",
                    effect: Effect::Destructive,
                    run: cmd_scenario_import_sc,
                    params: Some(params::spec::<params::ScenarioImportSc>()),
                },
                CommandSpec {
                    id: "object.import.oem",
                    label: "Import OEM Ephemeris",
                    menu: "Scenario",
                    effect: Effect::Mutating,
                    run: cmd_object_import_oem,
                    params: Some(params::spec::<params::ObjectImportOem>()),
                },
                CommandSpec {
                    id: "oem.reverify",
                    label: "Re-verify OEM Files",
                    menu: "Scenario",
                    effect: Effect::Mutating,
                    run: cmd_oem_reverify,
                    params: Some(params::spec::<params::NoParams>()),
                },
                CommandSpec {
                    id: "object.list",
                    label: "List Objects",
                    menu: "Scenario",
                    effect: Effect::ReadOnly,
                    run: cmd_object_list,
                    params: Some(params::spec::<params::NoParams>()),
                },
                CommandSpec {
                    id: "object.create.satellite",
                    label: "Create Satellite",
                    menu: "Object",
                    effect: Effect::Mutating,
                    run: cmd_object_create_satellite,
                    params: Some(params::spec::<params::SatelliteCreate>()),
                },
                CommandSpec {
                    id: "object.create.facility",
                    label: "Create Facility",
                    menu: "Object",
                    effect: Effect::Mutating,
                    run: cmd_object_create_facility,
                    params: Some(params::spec::<params::FacilityCreate>()),
                },
                CommandSpec {
                    id: "object.create.target",
                    label: "Create Target",
                    menu: "Object",
                    effect: Effect::Mutating,
                    run: cmd_object_create_target,
                    params: Some(params::spec::<params::TargetCreate>()),
                },
                CommandSpec {
                    id: "object.create.sensor",
                    label: "Create Sensor",
                    menu: "Object",
                    effect: Effect::Mutating,
                    run: cmd_object_create_sensor,
                    params: Some(params::spec::<params::SensorCreate>()),
                },
                CommandSpec {
                    id: "object.create.chain",
                    label: "Create Chain",
                    menu: "Object",
                    effect: Effect::Mutating,
                    run: cmd_create_chain,
                    params: Some(params::spec::<params::ChainEdit>()),
                },
                CommandSpec {
                    id: "chain.set",
                    label: "Set Chain Connections",
                    menu: "Object",
                    effect: Effect::Mutating,
                    run: cmd_set_chain,
                    params: Some(params::spec::<params::ChainEdit>()),
                },
                CommandSpec {
                    id: "chain.access",
                    label: "Compute Chain Access",
                    menu: "Access",
                    effect: Effect::ReadOnly,
                    run: cmd_chain_access,
                    params: Some(params::spec::<params::ChainAccess>()),
                },
                CommandSpec {
                    id: "object.create.constellation",
                    label: "Create Constellation",
                    menu: "Object",
                    effect: Effect::Mutating,
                    run: cmd_create_constellation,
                    params: Some(params::spec::<params::ConstellationEdit>()),
                },
                CommandSpec {
                    id: "constellation.set",
                    label: "Set Constellation Members",
                    menu: "Object",
                    effect: Effect::Mutating,
                    run: cmd_set_constellation,
                    params: Some(params::spec::<params::ConstellationEdit>()),
                },
                CommandSpec {
                    id: "constellation.access",
                    label: "Compute Constellation Access",
                    menu: "Access",
                    effect: Effect::ReadOnly,
                    run: cmd_constellation_access,
                    params: Some(params::spec::<params::ConstellationAccess>()),
                },
                CommandSpec {
                    id: "object.rename",
                    label: "Rename Object",
                    menu: "Object",
                    effect: Effect::Mutating,
                    run: cmd_object_rename,
                    params: Some(params::spec::<params::ObjectRename>()),
                },
                CommandSpec {
                    id: "object.remove",
                    label: "Remove Object",
                    menu: "Object",
                    effect: Effect::Destructive,
                    run: cmd_object_remove,
                    params: Some(params::spec::<params::ObjectName>()),
                },
                CommandSpec {
                    id: "object.delete",
                    label: "Delete Object",
                    menu: "Object",
                    effect: Effect::Destructive,
                    run: cmd_object_delete,
                    params: Some(params::spec::<params::ObjectName>()),
                },
                CommandSpec {
                    id: "propagate.track",
                    label: "Propagate Track",
                    menu: "Satellite",
                    effect: Effect::ReadOnly,
                    run: cmd_propagate_track,
                    params: Some(params::spec::<params::PropagateTrack>()),
                },
                CommandSpec {
                    id: "satellite.set",
                    label: "Set Satellite",
                    menu: "Satellite",
                    effect: Effect::Mutating,
                    run: cmd_satellite_set,
                    params: Some(params::spec::<params::SatelliteSet>()),
                },
                CommandSpec {
                    id: "satellite.state",
                    label: "Satellite State",
                    menu: "Satellite",
                    effect: Effect::ReadOnly,
                    run: cmd_satellite_state,
                    params: Some(params::spec::<params::ObjectAtTime>()),
                },
                CommandSpec {
                    id: "body.set",
                    label: "Set Central Body",
                    menu: "Tools",
                    effect: Effect::Mutating,
                    run: cmd_body_set,
                    params: Some(params::spec::<params::BodySet>()),
                },
                CommandSpec {
                    id: "frame.set",
                    label: "Set Display Frame",
                    menu: "Tools",
                    effect: Effect::Mutating,
                    run: cmd_frame_set,
                    params: Some(params::spec::<params::FrameSet>()),
                },
                CommandSpec {
                    id: "eop.load",
                    label: "Bind Bulletin A Daily Earth Orientation",
                    menu: "Tools",
                    effect: Effect::Mutating,
                    run: cmd_eop_load,
                    params: Some(params::spec::<params::EopLoad>()),
                },
                CommandSpec {
                    id: "eop.at",
                    label: "Sample Earth Orientation",
                    menu: "Tools",
                    effect: Effect::ReadOnly,
                    run: cmd_eop_at,
                    params: Some(params::spec::<params::EopAt>()),
                },
                CommandSpec {
                    id: "eop.set",
                    label: "Set Earth Orientation",
                    menu: "Tools",
                    effect: Effect::Mutating,
                    run: cmd_eop_set,
                    params: Some(params::spec::<params::EopSet>()),
                },
                CommandSpec {
                    id: "object.state",
                    label: "Object State",
                    menu: "Object",
                    effect: Effect::ReadOnly,
                    run: cmd_object_state,
                    params: Some(params::spec::<params::ObjectState>()),
                },
                CommandSpec {
                    id: "object.info",
                    label: "Object Info",
                    menu: "Object",
                    effect: Effect::ReadOnly,
                    run: cmd_object_info,
                    params: Some(params::spec::<params::ObjectName>()),
                },
                CommandSpec {
                    id: "object.visible",
                    label: "Set Object Visibility",
                    menu: "Object",
                    effect: Effect::Mutating,
                    run: cmd_object_visible,
                    params: Some(params::spec::<params::ObjectVisible>()),
                },
                CommandSpec {
                    id: "sensor.pointing",
                    label: "Sensor Pointing Axes",
                    menu: "Object",
                    effect: Effect::ReadOnly,
                    run: cmd_sensor_pointing,
                    params: Some(params::spec::<params::ObjectAtTime>()),
                },
                CommandSpec {
                    id: "sensor.set",
                    label: "Set Sensor FOV",
                    menu: "Object",
                    effect: Effect::Mutating,
                    run: cmd_sensor_set,
                    params: Some(params::spec::<params::SensorSet>()),
                },
                CommandSpec {
                    id: "facility.set",
                    label: "Set Facility",
                    menu: "Object",
                    effect: Effect::Mutating,
                    run: cmd_facility_set,
                    params: Some(params::spec::<params::SiteSet>()),
                },
                CommandSpec {
                    id: "target.set",
                    label: "Set Target",
                    menu: "Object",
                    effect: Effect::Mutating,
                    run: cmd_target_set,
                    params: Some(params::spec::<params::SiteSet>()),
                },
                CommandSpec {
                    id: "object.relative",
                    label: "Geometric Relative State",
                    menu: "Object",
                    effect: Effect::ReadOnly,
                    run: cmd_object_relative,
                    params: Some(params::spec::<params::RelativeState>()),
                },
                CommandSpec {
                    id: "object.elements",
                    label: "Classical Osculating Elements",
                    menu: "Satellite",
                    effect: Effect::ReadOnly,
                    run: cmd_object_elements,
                    params: Some(params::spec::<params::ClassicalElements>()),
                },
                CommandSpec {
                    id: "object.subpoint",
                    label: "Object Subpoint",
                    menu: "Object",
                    effect: Effect::ReadOnly,
                    run: cmd_object_subpoint,
                    params: Some(params::spec::<params::Subpoint>()),
                },
                CommandSpec {
                    id: "propagator.set",
                    label: "Set Propagator",
                    menu: "Satellite",
                    effect: Effect::Mutating,
                    run: cmd_propagator_set,
                    params: Some(params::spec::<params::PropagatorSet>()),
                },
                CommandSpec {
                    id: "timeline.set",
                    label: "Save Timeline View",
                    menu: "Timeline",
                    effect: Effect::Mutating,
                    run: cmd_timeline_set,
                    params: Some(params::spec::<params::TimelineSet>()),
                },
                CommandSpec {
                    id: "timeline.list",
                    label: "List Timeline Views",
                    menu: "Timeline",
                    effect: Effect::ReadOnly,
                    run: cmd_timeline_list,
                    params: Some(params::spec::<params::NoParams>()),
                },
                CommandSpec {
                    id: "timeline.remove",
                    label: "Remove Timeline View",
                    menu: "Timeline",
                    effect: Effect::Destructive,
                    run: cmd_timeline_remove,
                    params: Some(params::spec::<params::TimelineName>()),
                },
                CommandSpec {
                    id: "timeline.compute",
                    label: "Recompute Timeline View",
                    menu: "Timeline",
                    effect: Effect::ReadOnly,
                    run: cmd_timeline_compute,
                    params: Some(params::spec::<params::TimelineCompute>()),
                },
                CommandSpec {
                    id: "access.settings",
                    label: "Access Settings",
                    menu: "Access",
                    effect: Effect::Mutating,
                    run: cmd_access_settings,
                    params: Some(params::spec::<params::AccessSettings>()),
                },
                CommandSpec {
                    id: "access.intervals.import",
                    label: "Read Interval List",
                    menu: "Access",
                    effect: Effect::ReadOnly,
                    run: cmd_interval_import,
                    params: Some(params::spec::<params::IntervalImport>()),
                },
                CommandSpec {
                    id: "access.intervals.export",
                    label: "Encode Interval List",
                    menu: "Access",
                    effect: Effect::ReadOnly,
                    run: cmd_interval_export,
                    params: Some(params::spec::<params::IntervalExport>()),
                },
                CommandSpec {
                    id: "access.compute",
                    label: "Compute Access",
                    menu: "Access",
                    effect: Effect::ReadOnly,
                    run: cmd_access_compute,
                    params: Some(params::spec::<params::AccessCompute>()),
                },
                CommandSpec {
                    id: "report.preview",
                    label: "Preview Report",
                    menu: "Report",
                    effect: Effect::ReadOnly,
                    run: cmd_report_preview,
                    params: Some(params::spec::<params::ReportPreview>()),
                },
                CommandSpec {
                    id: "report.generate",
                    label: "Generate Report",
                    menu: "Report",
                    effect: Effect::External,
                    run: cmd_report_generate,
                    params: Some(params::spec::<params::ReportGenerate>()),
                },
                CommandSpec {
                    id: "report.chart",
                    label: "Export Chart",
                    menu: "Report",
                    effect: Effect::External,
                    run: cmd_report_chart,
                    params: Some(params::spec::<params::ReportChart>()),
                },
                CommandSpec {
                    id: "kernel.load",
                    label: "Load SPICE Kernel",
                    menu: "Kernel",
                    effect: Effect::Mutating,
                    run: cmd_kernel_load,
                    params: Some(params::spec::<params::KernelLoad>()),
                },
                CommandSpec {
                    id: "kernel.list",
                    label: "List SPICE Kernels",
                    menu: "Kernel",
                    effect: Effect::ReadOnly,
                    run: cmd_kernel_list,
                    params: Some(params::spec::<params::KernelList>()),
                },
                CommandSpec {
                    id: "kernel.constants",
                    label: "Body Kernel Constants",
                    menu: "Kernel",
                    effect: Effect::ReadOnly,
                    run: cmd_kernel_constants,
                    params: Some(params::spec::<params::KernelConstants>()),
                },
                CommandSpec {
                    id: "kernel.bind_gm",
                    label: "Bind Host GM",
                    menu: "Kernel",
                    effect: Effect::Mutating,
                    run: cmd_kernel_bind_gm,
                    params: Some(params::spec::<params::KernelBindGm>()),
                },
                CommandSpec {
                    id: "kernel.state",
                    label: "SPK State",
                    menu: "Kernel",
                    effect: Effect::ReadOnly,
                    run: cmd_kernel_state,
                    params: Some(params::spec::<params::KernelState>()),
                },
                CommandSpec {
                    id: "kernel.bodies",
                    label: "SPK Bodies",
                    menu: "Kernel",
                    effect: Effect::ReadOnly,
                    run: cmd_kernel_bodies,
                    params: Some(params::spec::<params::KernelBodies>()),
                },
                CommandSpec {
                    id: "kernel.trajectory",
                    label: "SPK Trajectory",
                    menu: "Kernel",
                    effect: Effect::ReadOnly,
                    run: cmd_kernel_trajectory,
                    params: Some(params::spec::<params::KernelTrajectory>()),
                },
                CommandSpec {
                    id: "kernel.pointing",
                    label: "Native CK Pointing",
                    menu: "Kernel",
                    effect: Effect::ReadOnly,
                    run: cmd_kernel_pointing,
                    params: Some(params::spec::<params::KernelPointing>()),
                },
                CommandSpec {
                    id: "kernel.orientation",
                    label: "Kernel Orientation",
                    menu: "Kernel",
                    effect: Effect::ReadOnly,
                    run: cmd_kernel_orientation,
                    params: Some(params::spec::<params::KernelOrientation>()),
                },
                CommandSpec {
                    id: "standards.mount",
                    label: "Mount Standards Library",
                    menu: "Standards",
                    effect: Effect::Mutating,
                    run: cmd_standards_mount,
                    params: Some(params::spec::<params::StandardsMount>()),
                },
                CommandSpec {
                    id: "standards.status",
                    label: "Standards Status",
                    menu: "Standards",
                    effect: Effect::ReadOnly,
                    run: cmd_standards_status,
                    params: Some(params::spec::<params::NoParams>()),
                },
                CommandSpec {
                    id: "standards.search",
                    label: "Search Standards",
                    menu: "Standards",
                    effect: Effect::ReadOnly,
                    run: cmd_standards_search,
                    params: Some(params::spec::<params::StandardsSearch>()),
                },
                CommandSpec {
                    id: "standards.get",
                    label: "Standards Document",
                    menu: "Standards",
                    effect: Effect::ReadOnly,
                    run: cmd_standards_get,
                    params: Some(params::spec::<params::StandardsGet>()),
                },
                CommandSpec {
                    id: "ai.status",
                    label: "AI Status",
                    menu: "AI",
                    effect: Effect::ReadOnly,
                    run: cmd_ai_status,
                    params: Some(params::spec::<params::NoParams>()),
                },
                CommandSpec {
                    id: "ai.ask",
                    label: "Ask AI",
                    menu: "AI",
                    effect: Effect::External,
                    run: cmd_ai_ask,
                    params: Some(params::spec::<params::AiAsk>()),
                },
                CommandSpec {
                    id: "knowledge.status",
                    label: "Knowledge Status",
                    menu: "Knowledge",
                    effect: Effect::ReadOnly,
                    run: knowledge::cmd_knowledge_status,
                    params: Some(params::spec::<params::NoParams>()),
                },
                CommandSpec {
                    id: "knowledge.list",
                    label: "Knowledge List",
                    menu: "Knowledge",
                    effect: Effect::ReadOnly,
                    run: knowledge::cmd_knowledge_list,
                    params: Some(params::spec::<params::NoParams>()),
                },
                CommandSpec {
                    id: "knowledge.search",
                    label: "Search Knowledge",
                    menu: "Knowledge",
                    effect: Effect::ReadOnly,
                    run: knowledge::cmd_knowledge_search,
                    params: Some(params::spec::<params::KnowledgeSearch>()),
                },
                CommandSpec {
                    id: "knowledge.skill",
                    label: "Knowledge Skill",
                    menu: "Knowledge",
                    effect: Effect::ReadOnly,
                    run: knowledge::cmd_knowledge_skill,
                    params: Some(params::spec::<params::KnowledgeSkill>()),
                },
                CommandSpec {
                    id: "knowledge.system",
                    label: "Knowledge System Page",
                    menu: "Knowledge",
                    effect: Effect::ReadOnly,
                    run: knowledge::cmd_knowledge_system,
                    params: Some(params::spec::<params::NoParams>()),
                },
                CommandSpec {
                    id: "units.set",
                    label: "Set Length Unit",
                    menu: "Tools",
                    effect: Effect::Mutating,
                    run: cmd_units_set,
                    params: Some(params::spec::<params::UnitsSet>()),
                },
                CommandSpec {
                    id: "time.format",
                    label: "Set Time Format",
                    menu: "Tools",
                    effect: Effect::Mutating,
                    run: cmd_time_format,
                    params: Some(params::spec::<params::TimeFormat>()),
                },
                CommandSpec {
                    id: "time.set",
                    label: "Set Time",
                    menu: "Tools",
                    effect: Effect::Mutating,
                    run: cmd_time_set,
                    params: Some(params::spec::<params::TimeSet>()),
                },
                CommandSpec {
                    id: "edit.undo",
                    label: "Undo",
                    menu: "Edit",
                    effect: Effect::Mutating,
                    run: cmd_edit_undo,
                    params: Some(params::spec::<params::NoParams>()),
                },
                CommandSpec {
                    id: "edit.redo",
                    label: "Redo",
                    menu: "Edit",
                    effect: Effect::Mutating,
                    run: cmd_edit_redo,
                    params: Some(params::spec::<params::NoParams>()),
                },
            ],
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            kernels: Vec::new(),
            pointing: None,
            analysis: analysis::Slot::default(),
            oem_sources: HashMap::new(),
            project_files: Arc::default(),
            kernel_load_identity: Arc::new(()),
            cio: None,
            prepared_manual_spk: None,
            gm_policy: GmSnapshotPolicy::Synchronous,
            scenario_revision: 0,
            standards: None,
            standards_revision: 0,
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
            "function":"Engine::record_managed_kernel_failure", "kernel": kernel, "expected_sha256": sha256, "reason": reason, "error":reason,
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
            "function":"Engine::record_managed_kernel_loaded", "kernel": kernel, "sha256": sha256, "output":"loaded", "kernel_generation": self.kernel_generation(),
                "scenario_revision": self.scenario_revision,
            });
            log.record(diagnostics::Level::Debug, "kernel.managed_loaded", fields.clone());
            log.record(diagnostics::Level::Info, "kernel.managed_loaded", fields);
        }
    }

    /// Catalog identities only: project names and screenshot paths are not logged.
    /// `reason` is a fixed code (`incompatible_analytic_body` or `kernel_state_unavailable`);
    /// `kernel_body` is the kernel parent or the kernel-described ancestor without a state.
    pub fn record_screenshot_refusal(&self, reason: &'static str, body: &'static str, kernel_body: &'static str) {
        if let Some(log) = &self.diagnostics {
            log.record(
                diagnostics::Level::Warn,
                "screenshot.refused",
                json!({"reason":reason, "body":body, "kernel_parent":kernel_body,
                "scenario_revision":self.scenario_revision, "kernel_generation":self.kernel_generation(),
                "epoch_tai":self.current_epoch().ok().and_then(|epoch| epoch.parts().ok())}),
            );
        }
    }

    /// Install this session's DEBUG log as the thread's trace sink for an interactive operation
    /// that runs outside `execute` (for example the GUI scene export), as `execute` does for a
    /// command. Without `--debug-log` there is no log and nothing is installed; dropping the guard
    /// removes the sink.
    pub fn debug_trace_scope(&self) -> Option<stkcraft_trace::SinkGuard> {
        self.diagnostics.clone().map(|log| stkcraft_trace::install(std::sync::Arc::new(log)))
    }

    /// Record only catalog identities and aggregate counts; never log project object names.
    pub fn record_visualization(
        &self,
        view: &'static str,
        focus: &'static str,
        counts: [usize; 3],
        notices: &[(&'static str, &'static str, &'static str)],
        note_count: usize,
    ) {
        if let Some(log) = &self.diagnostics {
            let [bodies, objects, paths] = counts;
            let signature =
                format!("{view}:{focus}:{bodies}:{objects}:{paths}:{notices:?}:{note_count}:{}:{}", self.scenario_revision, self.kernel_generation());
            let warnings: Vec<_> =
                notices.iter().map(|(reason, body, parent)| json!({"reason":reason, "body":body, "kernel_parent":parent})).collect();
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

    /// JSON Schema of a command's declared parameters; `None` for an unknown or undescribed
    /// command. DEBUG contract `engine::Engine::param_schema`: the command namespace in; the property
    /// and required-key counts out, or `not_described`.
    pub fn param_schema(&self, id: &str) -> Option<Value> {
        let schema = self.commands.iter().find(|spec| spec.id == id).and_then(|spec| spec.params).map(|declared| (declared.schema)());
        stkcraft_trace::function_result("engine::Engine::param_schema", || {
            let input = json!({"namespace": id.split('.').next().unwrap_or("misc")});
            match &schema {
                Some(schema) => {
                    json!({"input": input, "output": {"properties": params::property_count(schema), "required": params::required_keys(schema).len()}})
                }
                None => json!({"input": input, "error_class": "not_described"}),
            }
        });
        schema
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
                    // Same rule as the host resolver: a kernel-described body without a chain at this
                    // ET is unavailable, never an analytic fallback; an undescribed body is omitted.
                    Err(SpiceError::NoSegment { .. }) => {
                        if kernel_described_coverage(&spks, body.naif_id).is_some() {
                            states.kernel_unavailable.insert(body.id.to_string());
                        }
                    }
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
            let kernel_unavailable: Vec<_> = states.kernel_unavailable.iter().cloned().collect();
            let signature = format!("{}:{}:{minute:?}:{available:?}:{kernel_unavailable:?}", self.scenario_revision, self.kernel_generation());
            let positions: Vec<_> = available
                .iter()
                .filter_map(|body| states.body_positions.get(body).map(|p| json!({"body":body,"position_km":[p.x,p.y,p.z]})))
                .collect();
            log.scene(
                signature,
                json!({"function":"Engine::scene_states_inner", "time_function":"Engine::spice_et", "epoch_tai":epoch_tai.parts().ok(),"epoch_et_tdb":states.epoch_et,"frame":"ICRF","origin":"earth", "body_positions":positions,
                "units":"km","time_model":self.kernel_time_model().ok().map(|source| json!({"model":"NAIF LSK ET/TDB", "sha256":source.sha256,"origin":source.load_origin,"physical_accuracy":"unverified"})),"scenario_revision":self.scenario_revision,"kernel_generation":self.kernel_generation(),
                "kernels":kernels,"available_bodies":available,"no_kernel_state":missing,"kernel_unavailable":kernel_unavailable}),
            );
        }
        Ok(states)
    }

    pub fn execute(&mut self, id: &str, params: &Value) -> Result<Value, EngineError> {
        let _scope = self.debug_trace_scope();
        let Some(spec) = self.commands.iter().find(|command| command.id == id).cloned() else {
            stkcraft_trace::function_result("engine::Engine::execute", || {
                json!({
                    "input":{"command":"unknown"},"output":{"revision":self.scenario_revision},"error_class":"unknown_command"
                })
            });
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
        // Declared parameters are checked before anything runs or is snapshotted: an unknown key or a
        // non-object is refused, and the session stays exactly as it was.
        if let Err(error) = params::validate_params(id.split('.').next().unwrap_or("misc"), spec.params, params) {
            stkcraft_trace::function_result("engine::Engine::execute", || {
                json!({
                    "input":{"command":spec.id},"output":{"revision":self.scenario_revision},"error_class":error_class(&error)
                })
            });
            if let Some(log) = &self.diagnostics {
                log.record(
                    diagnostics::Level::Error,
                    "command.finish",
                    json!({"command":spec.id,"result":"error","error_class":error_class(&error),"scenario_revision":self.scenario_revision}),
                );
            }
            return Err(error);
        }
        // A clone has a fresh identity. Edit the clone and keep the exact
        // original for rollback, including its published source validation.
        let previous_minutes = self.minutes;
        // View edits validate before mutation. Snapshot only the history side
        // so a metadata edit preserves the source identity of live access.
        let metadata = matches!(id, "timeline.set" | "timeline.remove");
        let snapshot = if metadata {
            self.scenario.clone()
        } else if is_history_mutation(id) {
            self.scenario.as_mut().map(|current| {
                let staged = current.clone();
                std::mem::replace(current, staged)
            })
        } else {
            None
        };
        // Direct library calls must not bypass a detached solver or its
        // unpublished result. The worker has a separate, unoccupied slot.
        let mut result = if self.analysis.busy.load(std::sync::atomic::Ordering::Acquire) && AnalysisJob::supports(spec.id) {
            Err(EngineError::AnalysisBusy)
        } else {
            (spec.run)(self, params)
        };
        let resets_history = resets_history
            || (id == "scenario.import.sc" && result.as_ref().ok().and_then(|v| v.get("imported")).and_then(Value::as_bool) == Some(true));
        if result.is_ok() {
            if resets_history || is_history_mutation(id) || matches!(id, "edit.undo" | "edit.redo" | "kernel.load") {
                self.scenario_revision = self.scenario_revision.saturating_add(1);
            }
            if let Some(previous) = snapshot {
                let discarded = !self.redo_stack.is_empty() || self.undo_stack.len() >= MAX_UNDO;
                push_limited(&mut self.undo_stack, previous);
                self.redo_stack.clear();
                // scenario.set produces its summary before the snapshot is
                // committed. Publish the history state visible to the next call.
                if id == "scenario.set"
                    && let Ok(Value::Object(summary)) = &mut result
                {
                    summary.insert("canUndo".into(), json!(self.can_undo()));
                    summary.insert("canRedo".into(), json!(self.can_redo()));
                }
                // Only discarded history can make a hidden ID unreachable. Do no tree
                // scans on read-only commands, playback, or ordinary undo/redo.
                if discarded && !self.hidden_objects.is_empty() {
                    let mut stale = self.hidden_objects.clone();
                    for scene in self.scenario.iter().chain(self.undo_stack.iter().rev()) {
                        for object in scene.objects() {
                            stale.remove(&object.id());
                        }
                        if stale.is_empty() {
                            break;
                        }
                    }
                    self.hidden_objects.retain(|id| !stale.contains(id));
                }
            }
        } else if !metadata && let Some(previous) = snapshot {
            self.scenario = Some(previous);
            self.minutes = previous_minutes;
        }
        stkcraft_trace::function_result("engine::Engine::execute", || {
            json!({
                "input":{"command":spec.id},"output":{"revision":self.scenario_revision,"can_undo":self.can_undo(),"can_redo":self.can_redo()},"error_class":result.as_ref().err().map(error_class)
            })
        });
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
        let counts = (self.undo_stack.len(), self.redo_stack.len(), self.hidden_objects.len());
        if !self.project_files.cio.is_empty() {
            self.cio = None;
        }
        self.project_files = Arc::default();
        // Includes imports that replace the active scene outside scenario.load.
        self.hidden_objects.clear();
        self.undo_stack.clear();
        self.redo_stack.clear();
        stkcraft_trace::function_result("engine::Engine::reset_history", || {
            json!({
                "input":{"undo_depth":counts.0,"redo_depth":counts.1,"hidden":counts.2},
                "output":{"undo_depth":self.undo_stack.len(),"redo_depth":self.redo_stack.len(),"hidden":self.hidden_objects.len(),
                    "snapshot_oem":!self.project_files.oem.is_empty(),"snapshot_eop":self.project_files.eop.is_some(),"snapshot_gm":self.project_files.gm.len(),"snapshot_cio":self.project_files.cio.len()}
            })
        });
    }
}

fn is_history_mutation(id: &str) -> bool {
    let mutation = matches!(
        id,
        "satellite.set"
            | "scenario.set"
            | "object.create.satellite"
            | "object.create.facility"
            | "object.create.target"
            | "object.create.sensor"
            | "object.create.chain"
            | "chain.set"
            | "object.create.constellation"
            | "constellation.set"
            | "object.rename"
            | "object.remove"
            | "object.delete"
            | "units.set"
            | "time.format"
            | "body.set"
            | "frame.set"
            | "eop.set"
            | "eop.load"
            | "propagator.set"
            | "sensor.set"
            | "facility.set"
            | "target.set"
            | "access.settings"
            | "kernel.bind_gm"
            | "object.import.oem"
    );
    stkcraft_trace::function_result(
        "engine::is_history_mutation",
        || json!({"input":{"command":mutation.then_some(id),"id_bytes":id.len()},"output":{"mutation":mutation}}),
    );
    mutation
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
    let result: Result<HpopOptions, EngineError> = (|| {
        let defaults = HpopOptions::default();
        let options = HpopOptions {
            gravity_degree: optional_u8(params, "gravityDegree", defaults.gravity_degree)?,
            drag: optional_bool(params, "drag", defaults.drag)?,
            srp: optional_bool(params, "srp", defaults.srp)?,
            third_body: optional_bool(params, "thirdBody", defaults.third_body)?,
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
    })();
    stkcraft_trace::function_result("engine::hpop_options", || {
        json!({"input":{"degree":params.get("gravityDegree").and_then(Value::as_u64),"step_s":params.get("stepSeconds").and_then(Value::as_f64),
            "integrator_supplied":params.get("integrator").is_some()},"output":result.as_ref().ok(),"error":result.as_ref().err().map(error_class)})
    });
    result
}

/// Display central body parameter, parsed through the typed `CentralBody::parse`.
fn body_param(params: &Value) -> Result<CentralBody, EngineError> {
    let value = params.get("body").or_else(|| params.get("centralBody")).and_then(Value::as_str);
    let result = value
        .and_then(CentralBody::parse)
        .ok_or_else(|| invalid_params("body: expected one of the 32 typed bodies, such as earth, sun, moon, mars or titan"));
    // The input is untrusted text, so neither it nor the error text is traced.
    stkcraft_trace::function_result("engine::body_param", || match &result {
        Ok(body) => json!({"input": {"present": value.is_some()}, "output": {"central_body": body.as_str(), "naif_id": body.body_id().naif_id()}}),
        Err(error) => json!({"input": {"present": value.is_some()}, "error_class": error_class(error)}),
    });
    result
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

/// EOP policy behind an Earth-rotation result: `provided` when the scenario has EOP, `zero_default`
/// when UT1-UTC = 0 and no polar motion are used because none was set. Replies carry it as
/// `eopSource` so the default is never silent. DEBUG contract `engine::eop_source`: whether EOP is
/// set in; the class out. EOP values, object names and paths are never recorded.
pub(crate) fn eop_source(scenario: &stkcraft_scenario::Scenario) -> &'static str {
    let has_eop = scenario.eop.is_some() || scenario.daily_eop().is_some();
    let source = scenario.eop_source();
    stkcraft_trace::function_result("engine::eop_source", || json!({"input": {"has_eop": has_eop}, "output": {"source": source}}));
    source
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
    let value = match boresight {
        Boresight::NadirEci | Boresight::NadirEcf => {
            json!({"mode":boresight.mode(),"velocityFrame":boresight.velocity_frame().map(Frame::as_str),"velocityTimeScale":"TAI"})
        }
        Boresight::Fixed { az_deg, el_deg } => json!({"mode": "fixed", "azDeg": az_deg, "elDeg": el_deg}),
        Boresight::Tracking { target } => json!({"mode": "tracking", "target": target}),
    };
    stkcraft_trace::function_result(
        "engine::boresight_json",
        || json!({"input":{"mode":boresight.mode()},"output":{"velocity_frame":value.get("velocityFrame"),"has_target":value.get("target").is_some()}}),
    );
    value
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

// Apply to both an explicit nadir law and a FOV-only edit retaining one.
fn validate_nadir_fields(params: &Value) -> Result<(), EngineError> {
    let angles = ["az", "el", "azDeg", "elDeg"].iter().any(|k| params.get(*k).is_some());
    let target = params.get("target").is_some() || params.get("targetId").is_some();
    let result = if angles || target { Err(invalid_params("nadir cannot carry fixed angles or a tracking target")) } else { Ok(()) };
    stkcraft_trace::function_result(
        "engine::validate_nadir_fields",
        || json!({"input":{"angles_deg_present":angles,"target_present":target},"output":{"valid":result.is_ok()},"error":result.is_err()}),
    );
    result
}

fn boresight_param(params: &Value) -> Result<Boresight, EngineError> {
    let result = (|| {
        let mode = string_param(params, "boresight")?;
        match mode.to_ascii_lowercase().as_str() {
            choice @ ("nadireci" | "nadirecf") => {
                validate_nadir_fields(params)?;
                Ok(if choice == "nadireci" { Boresight::NadirEci } else { Boresight::NadirEcf })
            }
            "fixed" => {
                Ok(Boresight::Fixed { az_deg: required_number(params, &["azDeg", "az"])?, el_deg: required_number(params, &["elDeg", "el"])? })
            }
            "tracking" => Ok(Boresight::Tracking { target: string_param(params, "target")?.to_string() }),
            _ => Err(invalid_params("boresight: expected fixed, tracking, nadirEci or nadirEcf")),
        }
    })();
    stkcraft_trace::function_result(
        "engine::boresight_param",
        || json!({"input":{"has_mode":params.get("boresight").is_some(),"has_target":params.get("target").is_some()},"output":{"mode":result.as_ref().ok().map(Boresight::mode)},"error":result.is_err()}),
    );
    result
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

/// Why an object-creation owner (`body` / `parentBody`) was refused. Recorded in the DEBUG trace
/// instead of the raw text, which is arbitrary user input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OwnerParamRefusal {
    Missing,
    NotString,
    Unknown,
    Unsupported,
    Conflict,
}

impl OwnerParamRefusal {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::NotString => "not_string",
            Self::Unknown => "unknown",
            Self::Unsupported => "unsupported",
            Self::Conflict => "conflict",
        }
    }
}

/// Explicit dynamical owner of a created satellite, facility or target. There is no implicit
/// Earth default: a missing owner is refused, matching project files, which require `body`.
fn object_body_param(params: &Value) -> Result<BodyId, EngineError> {
    let body_present = params.get("body").is_some();
    let parent_body_present = params.get("parentBody").is_some();
    let result = object_body_param_untraced(params);
    stkcraft_trace::function_result("engine::object_body_param", || {
        let input = json!({"body_present": body_present, "parent_body_present": parent_body_present});
        match &result {
            Ok(body) => json!({"input": input, "output": {"naif_id": body.naif_id()}}),
            Err((refusal, _)) => json!({"input": input, "refusal": refusal.as_str()}),
        }
    });
    result.map_err(|(_, error)| error)
}

fn object_body_param_untraced(params: &Value) -> Result<BodyId, (OwnerParamRefusal, EngineError)> {
    let parse = |key: &str| -> Result<Option<BodyId>, (OwnerParamRefusal, EngineError)> {
        params
            .get(key)
            .map(|value| {
                let text = value.as_str().ok_or_else(|| (OwnerParamRefusal::NotString, invalid_params(format!("{key}: expected a body name"))))?;
                stkcraft_scenario::parse_owner_body(text).map_err(|error| match error {
                    stkcraft_scenario::OwnerBodyError::Unknown => {
                        (OwnerParamRefusal::Unknown, invalid_params(format!("{key}: unknown solar-system body")))
                    }
                    stkcraft_scenario::OwnerBodyError::Unsupported(id) => (
                        OwnerParamRefusal::Unsupported,
                        invalid_params(format!("{key}: {id} is in the catalogue but is not supported as a dynamical owner")),
                    ),
                })
            })
            .transpose()
    };
    let body = parse("body")?;
    let parent = parse("parentBody")?;
    if body.is_some() && parent.is_some() && body != parent {
        return Err((OwnerParamRefusal::Conflict, invalid_params("body and parentBody specify different hosts")));
    }
    body.or(parent).ok_or_else(|| (OwnerParamRefusal::Missing, invalid_params("body: explicit dynamical owner required (for example \"earth\")")))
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
    let object_id = object.id();
    let mut value = json!({
        "objectId": object_id,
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
                OrbitSource::Oem(_) => "oem",
            });
            value["elements"] = serde_json::to_value(satellite.orbit_source.elements()).unwrap_or(Value::Null);
            value["spkTarget"] = json!(satellite.orbit_source.spk_target());
            if let Some(source) = satellite.orbit_source.oem() {
                value["oem"] = json!({
                    "file": Path::new(&source.path).file_name().and_then(|name| name.to_str()),
                    "sha256": source.sha256,
                    "segments": source.segments,
                    "missingInterpolation":source.missing_interpolation,
                    "coverage": {"startTai": source.coverage_start_tai, "stopTai": source.coverage_stop_tai},
                });
            }
            if let Some((propagator, hpop)) = satellite.orbit_source.resolved_tle_model() {
                value["propagator"] = json!(propagator.as_str());
                value["hpop"] = json!(hpop);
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
        ObjectRef::Chain(chain) => {
            value["definition"] = json!(chain.definition);
        }
        ObjectRef::Constellation(group) => {
            value["memberIds"] = json!(group.member_ids);
        }
        ObjectRef::Sensor(sensor) => {
            value["parentId"] = json!(sensor.parent_id());
            value["fov"] = fov_json(&sensor.fov);
            value["boresight"] = boresight_json(&sensor.boresight);
            if let Some(target_id) = sensor.target_id() {
                value["boresight"]["targetId"] = json!(target_id);
            }
            value["halfAngleDeg"] = json!(sensor.half_angle_deg);
            // Do not expose the internal legacy placeholders as measured angles.
            if sensor.boresight.velocity_frame().is_none() {
                value["azDeg"] = json!(sensor.az_deg);
                value["elDeg"] = json!(sensor.el_deg);
            }
        }
    }
    stkcraft_trace::function_result("engine::object_json", || {
        let mut output = json!({
            "identified":object_id != 0,
            "parent_link":value.get("parentId").is_some(),
            "tracking":value.get("boresight").and_then(|b| b.get("targetId")).is_some()
        });
        // Keep unrelated object traces limited to their existing identity fields.
        if let Some(model) = value.get("propagator").filter(|model| model.is_string()) {
            output["propagator"] = model.clone();
            output["hpop"] = json!(value.get("hpop"));
        }
        json!({
            "input":{"kind":object.kind().as_str(),"length_unit":unit.symbol()},
            "output":output
        })
    });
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

impl Engine {
    fn contains_unverified_spk(&self) -> bool {
        self.kernels.iter().any(|kernel| matches!(&kernel.data, KernelData::Spk(spk) if verified_spk_hash(spk).is_err()))
    }

    fn element_host_state(&self, body: BodyId, tai: Epoch) -> Result<(SpkState, String), ScenarioError> {
        let response: Result<(SpkState, String), ScenarioError> = (|| {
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
            let loaded = self.spk_entries();
            let spks: Vec<_> = loaded.iter().map(|(_, spk)| *spk).collect();
            let et = self.spice_et(tai).map_err(|error| ScenarioError::InvalidValue(error.to_string()))?;
            let (_, indices) = SpkSet::new(&spks)
                .state_between_with_sources(body.naif_id(), 399, et)
                .map_err(|error| ScenarioError::InvalidValue(format!("host source: {error}")))?;
            let mut sources = Vec::new();
            for index in indices {
                let (_, spk) = loaded.get(index).ok_or_else(|| ScenarioError::InvalidValue("invalid host SPK source index".into()))?;
                let hash = verified_spk_hash(spk).map_err(|error| ScenarioError::InvalidValue(format!("host SPK: {error}")))?;
                sources.push(format!("sha256={hash}"));
            }
            if sources.is_empty() {
                return Err(ScenarioError::InvalidValue("host SPK source is unavailable".into()));
            }
            Ok((host, format!("kernel:{}", sources.join(";"))))
        })();
        stkcraft_trace::function_result("engine::element_host_state", || {
            json!({
                 "input":{"owner_naif_id":body.naif_id(),"epoch_tai":tai.parts().ok(),"frame":"icrf","origin":"geocentric"},"output":response.as_ref().ok().map(|v|json!({"source_class":host_source_class(&v.1),"units":["km","km/s"]})),"error_class":response.as_ref().err().map(scenario_error_class)
            })
        });
        response
    }

    pub fn mission_snapshot(&self) -> MissionSnapshot<'_> {
        MissionSnapshot { engine: self, gm: self.current_gm().0 }
    }

    /// Switch this session to the GUI policy: GM comes only from a published background
    /// verification. Until one is published every element state is refused as pending.
    pub fn enable_published_gm(&mut self) {
        let changed = matches!(self.gm_policy, GmSnapshotPolicy::Synchronous);
        if changed {
            self.gm_policy = GmSnapshotPolicy::Published(None);
            if let Some(scene) = &mut self.scenario {
                scene.invalidate_state_sources();
            }
        }
        stkcraft_trace::function_result("engine::enable_published_gm", || {
            json!({
                "input":{"synchronous":changed},"output":{"policy":"published","changed":changed}
            })
        });
    }

    /// Publish a background verification; it is used while its key matches the scenario. No effect
    /// in a synchronous (headless) session.
    pub fn publish_gm_validation(&mut self, validated: Arc<ValidatedGm>) {
        let count = validated.gm.len();
        let mut changed = false;
        if let GmSnapshotPolicy::Published(slot) = &mut self.gm_policy
            && slot.as_ref().is_none_or(|prev| !Arc::ptr_eq(prev, &validated))
        {
            *slot = Some(validated);
            changed = true;
            if let Some(scene) = &mut self.scenario {
                scene.invalidate_state_sources();
            }
        }
        stkcraft_trace::function_result("engine::publish_gm_validation", || {
            json!({
                "input":{"bindings":count},"output":{"changed":changed}
            })
        });
    }

    /// Withdraw the published verification; element states are pending until the next one.
    pub fn clear_published_gm(&mut self) {
        let changed = match &mut self.gm_policy {
            GmSnapshotPolicy::Published(slot) => slot.take().is_some(),
            GmSnapshotPolicy::Synchronous => false,
        };
        if changed && let Some(scene) = &mut self.scenario {
            scene.invalidate_state_sources();
        }
        stkcraft_trace::function_result("engine::clear_published_gm", || {
            json!({
                "input":{"had_snapshot":changed},"output":{"withdrawn":changed}
            })
        });
    }

    /// GM of this session's mission snapshots from its single source. DEBUG contract
    /// `engine::gm_snapshot`: binding count in; the source class (synchronous, published, pending or
    /// stale) and the number of verified bindings out. Paths, object names and GM values are never
    /// recorded.
    pub(crate) fn current_gm(&self) -> (GmByNaifId, &'static str) {
        let bindings: &[GmBinding] = self.scenario.as_ref().map_or(&[][..], |scenario| scenario.gm_bindings.as_slice());
        let (gm, class) = match &self.gm_policy {
            GmSnapshotPolicy::Synchronous => (verify_gm_bindings(bindings, &self.project_files), "synchronous"),
            GmSnapshotPolicy::Published(Some(validated)) if self.prepare_gm_validation().is_ok_and(|task| task.key == validated.key) => {
                (validated.gm.clone(), "published")
            }
            GmSnapshotPolicy::Published(published) => (pending_gm(bindings), if published.is_some() { "stale" } else { "pending" }),
        };
        let verified = gm.values().filter(|(_, result)| result.is_ok()).count();
        stkcraft_trace::function_result(
            "engine::gm_snapshot",
            || json!({"input": {"bindings": bindings.len()}, "output": {"class": class, "verified": verified}}),
        );
        (gm, class)
    }

    pub fn prepare_gm_validation(&self) -> Result<GmValidationTask, EngineError> {
        let result: Result<GmValidationTask, EngineError> = (|| {
            let scenario = self.require_scenario()?;
            stkcraft_scenario::validate_gm_bindings(&scenario.gm_bindings)?;
            if self.scenario_revision == u64::MAX {
                return Err(invalid_params("scenario revision exhausted; interactive GM validation unavailable"));
            }
            Ok(GmValidationTask {
                files: self.project_files.clone(),
                key: GmValidationKey {
                    scope: VerificationScope(self.kernel_load_identity.clone()),
                    revision: self.scenario_revision,
                    kernel_generation: self.kernel_generation(),
                    scenario_identity: scenario.identity(),
                    epoch_nanoseconds: scenario.epoch.tai_nanoseconds(),
                    bindings: scenario.gm_bindings.clone(),
                },
            })
        })();
        stkcraft_trace::function_result("engine::Engine::prepare_gm_validation", || {
            json!({
                "input":{"source":"PCK","revision":self.scenario_revision,"selected":self.project_files.gm.len()},
                "output":{"bindings":result.as_ref().ok().map(|v|v.key.bindings.len())},"error":result.as_ref().err().map(error_class)
            })
        });
        result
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
            OrbitSource::Oem(_) => return Err(ScenarioError::InvalidValue("OEM orbit period is unavailable for a sampled ephemeris".into())),
        };
        if !period.is_finite() || period <= 0.0 {
            return Err(ScenarioError::InvalidValue("invalid orbit period".into()));
        }
        Ok(period)
    }

    /// GM-independent orbit periods for the interactive scene while no verified GM snapshot exists:
    /// the same rule as `interactive_mission_state`. Only TLE satellites have a period here; element
    /// satellites need a verified snapshot (`MissionSnapshot::orbit_periods`) and SPK satellites have
    /// none, so both are excluded by orbit-source kind. DEBUG contract
    /// `engine::interactive_orbit_periods`: satellite count and time scale in; TLE period and
    /// excluded element, SPK and invalid counts out. Object names are never recorded.
    pub fn interactive_orbit_periods(&self) -> HashMap<String, f64> {
        let mut periods = HashMap::new();
        let (mut excluded_elements, mut excluded_spk, mut excluded_oem, mut invalid) = (0_usize, 0_usize, 0_usize, 0_usize);
        let satellites = self.scenario.as_ref().map_or(&[][..], |scenario| scenario.satellites.as_slice());
        for satellite in satellites {
            match &satellite.orbit_source {
                OrbitSource::Tle { tle, .. } => {
                    let period = tle.period_minutes();
                    if period.is_finite() && period > 0.0 {
                        periods.insert(satellite.name.clone(), period);
                    } else {
                        invalid += 1;
                    }
                }
                OrbitSource::Elements(_) => excluded_elements += 1,
                OrbitSource::Spk(_) => excluded_spk += 1,
                OrbitSource::Oem(_) => excluded_oem += 1,
            }
        }
        stkcraft_trace::function_result("engine::interactive_orbit_periods", || {
            json!({"input": {"satellite_count": satellites.len(), "time_scale": "TAI"},
                "output": {"tle_periods": periods.len(), "excluded_elements": excluded_elements, "excluded_spk": excluded_spk,
                    "excluded_oem": excluded_oem, "invalid_periods": invalid}})
        });
        periods
    }

    /// Orbit periods and GM sources of a scene from exactly one source: a mission snapshot, or
    /// without one the GM-independent interactive rule (TLE periods only, no GM sources). There is
    /// no other default; every scene goes through here. DEBUG contract `engine::scene_orbit_inputs`:
    /// the source class (snapshot or interactive) in; period and GM source counts out. Object names
    /// are never recorded.
    pub fn scene_orbit_inputs(&self, mission: Option<&MissionSnapshot<'_>>) -> (HashMap<String, f64>, HashMap<String, GmBinding>) {
        let (class, periods, sources) = match mission {
            Some(mission) => ("snapshot", mission.orbit_periods(), mission.orbit_gm_bindings()),
            None => ("interactive", self.interactive_orbit_periods(), HashMap::new()),
        };
        stkcraft_trace::function_result(
            "engine::scene_orbit_inputs",
            || json!({"input": {"gm_source": class}, "output": {"periods": periods.len(), "gm_bindings": sources.len()}}),
        );
        (periods, sources)
    }

    /// Scene inputs from one engine snapshot: `scene_states()` (kernel positions, unavailable
    /// bodies, ET), `scene_orbit_inputs(mission)` and, only when kernel positions exist, body
    /// trajectories sampled about each of `trajectory_hosts` (an empty list leaves sampling to the
    /// caller). DEBUG contract `engine::scene_inputs`: GM source class, host count, kernel generation
    /// and scenario epoch (TAI) in; position, unavailable, trajectory, period and GM source counts out,
    /// or an error class. Names, paths and error texts are never recorded.
    pub fn scene_inputs(
        &self,
        mission: Option<&MissionSnapshot<'_>>,
        trajectory_hosts: &[&str],
    ) -> Result<stkcraft_scenario::SceneInputs, EngineError> {
        let result = self.scene_inputs_untraced(mission, trajectory_hosts);
        stkcraft_trace::function_result("engine::scene_inputs", || {
            let input = json!({"gm_source": if mission.is_some() { "snapshot" } else { "interactive" }, "hosts": trajectory_hosts.len(),
                "kernel_generation": self.kernel_generation(), "epoch_tai": self.current_epoch().ok().and_then(|epoch| epoch.parts().ok()),
                "time_scale": "TAI"});
            match &result {
                Ok(inputs) => json!({"input": input, "output": {"body_count": inputs.body_positions.len(),
                    "kernel_unavailable_count": inputs.kernel_unavailable_bodies.len(), "trajectories": inputs.body_trajectories.len(),
                    "periods": inputs.orbit_periods_minutes.len(), "gm_bindings": inputs.orbit_gm_sources.len()}}),
                Err(error) => json!({"input": input, "error_class": error_class(error)}),
            }
        });
        result
    }

    fn scene_inputs_untraced(
        &self,
        mission: Option<&MissionSnapshot<'_>>,
        trajectory_hosts: &[&str],
    ) -> Result<stkcraft_scenario::SceneInputs, EngineError> {
        let states = self.scene_states()?;
        let mut body_trajectories = Vec::new();
        if !states.body_positions.is_empty() {
            for host in trajectory_hosts {
                body_trajectories.push(self.scene_body_trajectories(host)?);
            }
        }
        let (orbit_periods_minutes, orbit_gm_sources) = self.scene_orbit_inputs(mission);
        Ok(stkcraft_scenario::SceneInputs {
            body_positions: states.body_positions,
            epoch_et: states.epoch_et,
            kernel_unavailable_bodies: states.kernel_unavailable,
            body_trajectories,
            orbit_periods_minutes,
            orbit_gm_sources,
        })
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

    /// Kernel host state relative to Earth: `Ok(None)` only when no loaded SPK describes the body.
    fn kernel_host_state(&self, body: BodyId, tai: Epoch) -> Result<Option<SpkState>, ScenarioError> {
        let mut lsk_sha256 = None;
        let mut sample = None;
        let result = (|| {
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
            let source = self.kernel_time_model().map_err(|error| ScenarioError::InvalidValue(error.to_string()))?;
            lsk_sha256 = Some(source.sha256);
            let evaluation = source.model.evaluate(tai).map_err(|error| ScenarioError::InvalidValue(error.to_string()))?;
            sample = Some(evaluation);
            let et = evaluation.et_seconds;
            let host = match SpkSet::new(&spks).state_between(body.naif_id(), 399, et) {
                Ok(mut host) => {
                    // The SPK derivative is per ET second. Apply the matching
                    // scale once, using the same LSK and fixed point as the position.
                    host.velocity_km_s = host.velocity_km_s.scale(evaluation.d_et_d_tai);
                    host
                }
                Err(SpiceError::NoSegment { .. }) => {
                    // A body that no loaded SPK describes keeps the labelled analytic ephemeris. A body
                    // that a loaded SPK does describe never falls back silently outside that kernel's
                    // coverage: the caller must load covering data or remove the kernel.
                    let naif = body.naif_id();
                    return match kernel_described_coverage(&spks, naif) {
                        None => Ok(None),
                        // The body's own segments can cover this ET while another edge of its chain to
                        // Earth does not; say which, so the span is not read as "data covers this time".
                        Some((start, stop)) => Err(ScenarioError::InvalidValue(match chain_gap_class(&spks, naif, start, stop, et) {
                            "own_segment_covers" => format!(
                                "{}: no loaded SPK chain to Earth at ET {et:.3} s; loaded segments for NAIF {naif} cover this ET (span ET {start:.3} to {stop:.3} s) but another edge of its chain to Earth does not; load SPK data covering the intermediate edges; analytic fallback is not used for a kernel-described body",
                                body.name()
                            ),
                            "inside_own_gap" => format!(
                                "{}: no loaded SPK chain to Earth at ET {et:.3} s; loaded segments for NAIF {naif} span ET {start:.3} to {stop:.3} s but none covers this ET (a gap between its own segments); load SPK data covering this time; analytic fallback is not used for a kernel-described body",
                                body.name()
                            ),
                            _ => format!(
                                "{}: no loaded SPK chain to Earth at ET {et:.3} s; loaded segments for NAIF {naif} span ET {start:.3} to {stop:.3} s; analytic fallback is not used for a kernel-described body",
                                body.name()
                            ),
                        })),
                    };
                }
                Err(error) => return Err(ScenarioError::InvalidValue(format!("host kernel state: {error}"))),
            };
            if [host.position_km, host.velocity_km_s].into_iter().any(|v| !v.x.is_finite() || !v.y.is_finite() || !v.z.is_finite()) {
                return Err(ScenarioError::InvalidValue("non-finite host kernel state".into()));
            }
            Ok(Some(host))
        })();
        stkcraft_trace::function_result("engine::kernel_host_state", || {
            let input = json!({
                "naif_id": body.naif_id(), "epoch_tai": tai.parts().ok(), "time_scale": "TAI",
                "lsk_sha256": lsk_sha256,"et_j2000_s":sample.map(|v|v.et_seconds),"d_et_d_tai":sample.map(|v|v.d_et_d_tai)
            });
            match &result {
                Ok(Some(state)) => json!({
                    "input": input,
                    "output": {
                        "outcome": "kernel", "frame": "ICRF", "origin": "Earth", "velocity_scale":"TAI",
                        "position_km": [state.position_km.x, state.position_km.y, state.position_km.z],
                        "velocity_km_s": [state.velocity_km_s.x, state.velocity_km_s.y, state.velocity_km_s.z],
                    },
                }),
                Ok(None) => json!({"input": input, "output": {"outcome": "absent"}}),
                Err(error) => json!({"input": input, "error": error.to_string()}),
            }
        });
        result
    }

    fn resolved_host_state(&self, body: BodyId, tai: Epoch, depth: usize) -> Result<(SpkState, &'static str), ScenarioError> {
        let result = self.resolved_host_state_untraced(body, tai, depth);
        stkcraft_trace::function_result("engine::resolved_host_state", || {
            let input = json!({"naif_id": body.naif_id(), "epoch_tai": tai.parts().ok(), "time_scale": "TAI", "depth": depth});
            match &result {
                Ok((state, source)) => json!({
                    "input": input,
                    "output": {
                        "source": source, "frame": "ICRF", "origin": "Earth",
                        "position_km": [state.position_km.x, state.position_km.y, state.position_km.z],
                        "velocity_km_s": [state.velocity_km_s.x, state.velocity_km_s.y, state.velocity_km_s.z],
                    },
                }),
                Err(error) => json!({"input": input, "error": error.to_string()}),
            }
        });
        result
    }

    fn resolved_host_state_untraced(&self, body: BodyId, tai: Epoch, depth: usize) -> Result<(SpkState, &'static str), ScenarioError> {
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
        let analytic = body.state(Origin::Geocentric, tai).map_err(|error| ScenarioError::InvalidValue(format!("analytic host state: {error}")))?;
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
        // One parent table: the typed hierarchy, which ephem tests prove agrees with the catalogue.
        if let Some(parent) = body.parent() {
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

    /// Body-fixed state relative to the object's dynamical owner through the mission service.
    pub fn mission_state_body_fixed(&self, name: &str, minutes: f64) -> Result<ObjectState, ScenarioError> {
        self.mission_snapshot().mission_state_body_fixed(name, minutes)
    }

    /// DEBUG contract `engine::mission_state_body_fixed`: object kind, minutes and time scale in;
    /// owner NAIF id, body-fixed position and velocity in km, or an error class out. Object
    /// names are never recorded. `body_fixed_position_with_gm` is covered at this boundary.
    fn mission_state_body_fixed_with_gm(
        &self,
        name: &str,
        minutes: f64,
        gm: &HashMap<i32, (GmBinding, Result<f64, String>)>,
    ) -> Result<ObjectState, ScenarioError> {
        let result = self.mission_state_body_fixed_untraced(name, minutes, gm);
        stkcraft_trace::function_result("engine::mission_state_body_fixed", || {
            let kind = self.scenario.as_ref().and_then(|scenario| scenario.object(name)).map(|object| match object {
                ObjectRef::Satellite(_) => "satellite",
                ObjectRef::Facility(_) => "facility",
                ObjectRef::Target(_) => "target",
                ObjectRef::Sensor(_) => "sensor",
                ObjectRef::Chain(_) => "chain",
                ObjectRef::Constellation(_) => "constellation",
            });
            let input = json!({"object_kind": kind, "minutes": minutes, "time_scale": "TAI"});
            match &result {
                Ok(state) => json!({"input": input, "output": {"owner_naif_id": state.parent_body.naif_id(), "frame": "bodyfixed", "units": "km",
                    "position_km": [state.position.x, state.position.y, state.position.z],
                    "velocity_km_s": [state.velocity.x, state.velocity.y, state.velocity.z]}}),
                Err(error) => json!({"input": input, "error_class": scenario_error_class(error)}),
            }
        });
        result
    }

    fn mission_state_body_fixed_untraced(
        &self,
        name: &str,
        minutes: f64,
        gm: &HashMap<i32, (GmBinding, Result<f64, String>)>,
    ) -> Result<ObjectState, ScenarioError> {
        let result: Result<ObjectState, ScenarioError> = (|| {
            let scenario = self.scenario.as_ref().ok_or_else(|| ScenarioError::InvalidValue("no scenario loaded".into()))?;
            if !minutes.is_finite() {
                return Err(ScenarioError::InvalidValue("time is not finite".into()));
            }
            if let Some(site) = scenario.surface_state_body_fixed(name, minutes)? {
                return Ok(site);
            }
            // Respect the propagated velocity and OEM coverage endpoints. An Earth
            // satellite's owner-fixed frame already has an ITRF resolver.
            let mut identity = scenario.state_identity(name, minutes)?;
            if identity.parent_body == BodyId::Earth {
                let mut state = self.mission_state_with_gm(name, Frame::Itrf, minutes, gm)?;
                state.frame = Frame::Fixed;
                state.identity.origin = stkcraft_scenario::StateOrigin::BodyFixed(BodyId::Earth);
                return Ok(state);
            }
            if matches!(identity.inputs, stkcraft_scenario::StateInputs::Oem { .. }) {
                // Keep the actual OEM velocity and differentiate the rotation
                // alone. No off-node query or extrapolation at segment boundaries.
                let mut state = self.mission_state_with_gm(name, Frame::Icrf, minutes, gm)?;
                let tai = state.identity.epoch_tai;
                let body = state.parent_body;
                let (host, _) = self.element_host_state(body, tai)?;
                let r = state.position - host.position_km;
                let v = state.velocity - host.velocity_km_s;
                let frame = stkcraft_scenario::BodyFrame::body_fixed(body);
                let rotation = |time| frame.rotation_from_icrf(time).map_err(|e| ScenarioError::InvalidValue(format!("body-fixed frame: {e}")));
                let now = rotation(tai)?;
                let before = rotation(tai.checked_add(TimeSpan::from_nanoseconds(-500_000_000))?)?.mul_vec(r);
                let after = rotation(tai.checked_add(TimeSpan::from_nanoseconds(500_000_000))?)?.mul_vec(r);
                state.position = now.mul_vec(r);
                state.velocity = now.mul_vec(v) + (after - before);
                if [state.position, state.velocity].into_iter().any(|u| !u.x.is_finite() || !u.y.is_finite() || !u.z.is_finite()) {
                    return Err(ScenarioError::InvalidValue("invalid OEM body-fixed state".into()));
                }
                state.frame = Frame::Fixed;
                state.identity.origin = stkcraft_scenario::StateOrigin::BodyFixed(body);
                return Ok(state);
            }
            let dt_minutes = 0.5 / 60.0;
            let (position, owner) = self.body_fixed_position_with_gm(name, minutes, gm)?;
            let (before, _) = self.body_fixed_position_with_gm(name, minutes - dt_minutes, gm)?;
            let (after, _) = self.body_fixed_position_with_gm(name, minutes + dt_minutes, gm)?;
            identity.origin = stkcraft_scenario::StateOrigin::BodyFixed(owner);
            Ok(ObjectState { identity, position, velocity: after - before, frame: Frame::Fixed, parent_body: owner })
        })();
        stkcraft_trace::function_result("engine::Engine::mission_state_body_fixed_untraced", || {
            json!({
                "input":{"minutes":minutes,"time_scale":"TAI","frame":"bodyfixed","gm_bindings":gm.len()},
                "output":result.as_ref().ok().map(|s|json!({"object_id":s.identity.object_id,"position_source_id":s.identity.position_source_id,"owner_naif_id":s.parent_body.naif_id(),
                 "epoch_tai":s.identity.epoch_tai.parts().ok(),"frame":s.frame.as_str(),"units":["km","km/s"]})),
                "error_class":result.as_ref().err().map(scenario_error_class)
            })
        });
        result
    }

    /// The ICRF mission state minus the host state it was built from, rotated once into the owner's frame.
    fn body_fixed_position_with_gm(
        &self,
        name: &str,
        minutes: f64,
        gm: &HashMap<i32, (GmBinding, Result<f64, String>)>,
    ) -> Result<(stkcraft_math::Vec3, BodyId), ScenarioError> {
        let result: Result<(stkcraft_math::Vec3, BodyId), ScenarioError> = (|| {
            let scenario = self.scenario.as_ref().ok_or_else(|| ScenarioError::InvalidValue("no scenario loaded".into()))?;
            let state = self.mission_state_with_gm(name, Frame::Icrf, minutes, gm)?;
            let owner = state.parent_body;
            let tai = scenario.epoch.checked_add(TimeSpan::from_seconds_f64(minutes * 60.0)?)?;
            let satellite = match scenario.object(name) {
                Some(ObjectRef::Satellite(satellite)) => Some(satellite),
                Some(ObjectRef::Sensor(sensor)) => scenario.satellite(&sensor.parent).ok(),
                _ => None,
            };
            let host = if satellite.is_some_and(|satellite| matches!(satellite.orbit_source, OrbitSource::Elements(_) | OrbitSource::Oem(_))) {
                self.element_host_state(owner, tai)?.0
            } else {
                self.resolved_host_state(owner, tai, 0)?.0
            };
            let relative = state.position - host.position_km;
            let position = if owner == BodyId::Earth {
                scenario.earth_rotation().transform_at(Frame::Icrf, Frame::Itrf, relative, tai, |t| scenario.eop_at(t))?
            } else {
                stkcraft_scenario::BodyFrame::body_fixed(owner)
                    .transform_from_icrf(relative, tai)
                    .map_err(|error| ScenarioError::InvalidValue(format!("body-fixed frame: {error}")))?
            };
            Ok((position, owner))
        })();
        stkcraft_trace::function_result(
            "engine::Engine::body_fixed_position_with_gm",
            || stkcraft_trace::json!({"input":{"name_bytes":name.len(),"minutes_tai":minutes,"gm_bindings":gm.len()},"output":result.as_ref().ok().map(|(p,body)|json!({"body":body.naif_id(),"frame":"bodyfixed","km":[p.x,p.y,p.z]})),"error":result.is_err()}),
        );
        result
    }

    /// DEBUG contract `engine::orbit_host_source`: minutes, time scale and owner NAIF id in; the
    /// source class (identity, analytic or kernel) out, or an error class. The full label can name
    /// kernel files, so only its class is recorded; object names are never recorded.
    fn orbit_host_source(&self, name: &str, minutes: f64) -> Result<String, ScenarioError> {
        let result = self.orbit_host_source_untraced(name, minutes);
        stkcraft_trace::function_result("engine::orbit_host_source", || {
            let owner = self.scenario.as_ref().and_then(|scenario| scenario.satellite(name).ok()).map(|satellite| satellite.body.naif_id());
            let input = json!({"minutes": minutes, "time_scale": "TAI", "owner_naif_id": owner});
            match &result {
                Ok(source) => json!({"input": input, "output": {"source_class": host_source_class(source)}}),
                Err(error) => json!({"input": input, "error_class": scenario_error_class(error)}),
            }
        });
        result
    }

    fn orbit_host_source_untraced(&self, name: &str, minutes: f64) -> Result<String, ScenarioError> {
        let scenario = self.scenario.as_ref().ok_or_else(|| ScenarioError::InvalidValue("no scenario loaded".into()))?;
        if !minutes.is_finite() {
            return Err(ScenarioError::InvalidValue("time is not finite".into()));
        }
        let satellite = scenario.satellite(name)?;
        if !matches!(satellite.orbit_source, OrbitSource::Elements(_)) {
            return Err(ScenarioError::InvalidValue("host provenance is reported only for element satellites".into()));
        }
        let tai = scenario.epoch.checked_add(TimeSpan::from_seconds_f64(minutes * 60.0)?)?;
        Ok(self.element_host_state(satellite.body, tai)?.1)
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

    // The SPK content and axes, active LSK, and TT-scaled constants must
    // belong to the same model even if another kernel was loaded later.
    fn lunisolar_source(&self, options: &HpopOptions) -> Result<stkcraft_astro::LunisolarSource<'_>, ScenarioError> {
        use crate::modules::propagation::lunisolar as model;
        let result = self.verified_solar_source();
        stkcraft_trace::function_result("engine::Engine::lunisolar_source", || {
            json!({
                "input":{"model":model::ID,"srp":options.srp,"third_body":options.third_body,"kernels":self.kernels.len()},
                "output":result.as_ref().ok().map(|source|json!({"source":source.name(),"spk_sha256":model::SPK_SHA256,
                    "lsk_sha256":model::LSK_SHA256,"gm_sha256":model::GM_SHA256})),"error":result.is_err()
            })
        });
        result
    }

    fn verified_solar_source(&self) -> Result<stkcraft_astro::LunisolarSource<'_>, ScenarioError> {
        use crate::modules::propagation::lunisolar as model;
        let result = (|| {
            let spk = self
                .kernels
                .iter()
                .find_map(|kernel| match &kernel.data {
                    KernelData::Spk(spk) if spk.verified_sha256() == Some(model::SPK_SHA256) && spk.frame1_axes() == Frame::Icrf => Some(spk),
                    _ => None,
                })
                .ok_or_else(|| ScenarioError::InvalidValue("solar model requires verified DE440s (de440s.bsp) on ICRF axes".into()))?;
            let lsk = self
                .kernel_time_model()
                .map_err(|_| ScenarioError::InvalidValue("solar model requires verified naif0012.tls as the active LSK".into()))?;
            if lsk.sha256 != model::LSK_SHA256 {
                return Err(ScenarioError::InvalidValue("solar model requires naif0012.tls as the active LSK".into()));
            }
            Ok(stkcraft_astro::LunisolarSource::De440s { spk, time: lsk.model })
        })();
        stkcraft_trace::function_result("engine::Engine::verified_solar_source", || {
            json!({
                "input":{"frame":"ICRF","kernels":self.kernels.len()},
                "output":result.as_ref().ok().map(|source|json!({"source":source.name(),"spk_sha256":model::SPK_SHA256,
                    "lsk_sha256":model::LSK_SHA256})),"error":result.is_err()
            })
        });
        result
    }

    fn mission_state_with_gm(
        &self,
        name: &str,
        frame: Frame,
        minutes: f64,
        gm: &HashMap<i32, (GmBinding, Result<f64, String>)>,
    ) -> Result<ObjectState, ScenarioError> {
        let result = (|| {
            let scenario = self.scenario.as_ref().ok_or_else(|| ScenarioError::InvalidValue("no scenario loaded".into()))?;
            let object = scenario.object(name).ok_or_else(|| ScenarioError::UnknownObject(name.into()))?;
            let requested_id = object.id();
            let object = if let ObjectRef::Sensor(sensor) = object {
                let parent = scenario.bound_sensor_links(sensor)?.parent;
                if matches!(parent, ObjectRef::Satellite(satellite) if matches!(satellite.orbit_source, OrbitSource::Spk(_))) {
                    return Err(ScenarioError::InvalidValue(
                        "SPK sensor state unavailable until coordinate-scale-aware source provenance is implemented".into(),
                    ));
                }
                parent
            } else {
                object
            };
            let ObjectRef::Satellite(satellite) = object else {
                return self.analytic_object_state(name, frame, minutes);
            };
            if let Some(source) = satellite.orbit_source.oem() {
                // Center-mounted sensors share the full state and interpolation
                // evidence. Only the requested object's ID differs from the mount.
                let mut state = self.oem_state(satellite, source, frame, minutes)?;
                state.identity.object_id = requested_id;
                return Ok(state);
            }
            if let OrbitSource::Elements(elements) = &satellite.orbit_source {
                if !minutes.is_finite() {
                    return Err(ScenarioError::InvalidValue("element states require a finite time".into()));
                }
                let mut state = if frame == Frame::Icrf {
                    self.element_icrf_state_with_gm(satellite, elements, minutes, gm)?
                } else {
                    self.element_frame_state_with_gm(satellite, elements, frame, minutes, gm)?
                };
                // A sensor has its own ID but inherits the mount's position source.
                state.identity.object_id = requested_id;
                return Ok(state);
            }
            if satellite.orbit_source.spk_target().is_some() {
                return Err(ScenarioError::InvalidValue(
                    "SPK mission state unavailable until coordinate-scale-aware source provenance is implemented".into(),
                ));
            }
            if let Some((Propagator::Hpop, Some(options))) = satellite.orbit_source.resolved_tle_model()
                && (options.srp || options.third_body)
            {
                return scenario.object_state_with_ephemeris(name, frame, minutes, Origin::Geocentric, self.lunisolar_source(&options)?);
            }
            self.analytic_object_state(name, frame, minutes)
        })();
        stkcraft_trace::function_result("engine::Engine::mission_state_with_gm", || {
            stkcraft_trace::json!({
            "input":{"object_id":self.scenario.as_ref().and_then(|s|s.object(name)).map(ObjectRef::id),
                     "minutes":minutes,"time_scale":"TAI","frame":frame.as_str(),"gm_bindings":gm.len()},
            "output":result.as_ref().ok().map(|s|json!({"parent_naif_id":s.parent_body.naif_id(),"position_source_id":s.identity.position_source_id,
                "oem_segment":s.identity.oem_sample.map(|m|m.segment_index),"units":["km","km/s"]})),"error_class":result.as_ref().err().map(scenario_error_class)
            })
        });
        result
    }

    /// ICRF state of an element satellite: verified GM, Kepler state relative to the owner, plus
    /// the owner's host state. Every other frame of an element satellite is derived from this.
    fn element_icrf_state_with_gm(
        &self,
        satellite: &stkcraft_scenario::Satellite,
        elements: &stkcraft_scenario::OrbitElements,
        minutes: f64,
        gm: &HashMap<i32, (GmBinding, Result<f64, String>)>,
    ) -> Result<ObjectState, ScenarioError> {
        let result: Result<ObjectState, ScenarioError> = (|| {
            let scenario = self.scenario.as_ref().ok_or_else(|| ScenarioError::InvalidValue("no scenario loaded".into()))?;
            if !minutes.is_finite() {
                return Err(ScenarioError::InvalidValue("element states require a finite time".into()));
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
            let elapsed = tai.duration_since(elements.epoch_tai)?.seconds_f64();
            let (relative_position, relative_velocity) = stkcraft_scenario::orbital_elements_state(elements, gm, elapsed)?;
            let (host, _) = self.element_host_state(satellite.body, tai)?;
            let position = host.position_km + relative_position;
            let velocity = host.velocity_km_s + relative_velocity;
            if [position, velocity].into_iter().any(|v| !v.x.is_finite() || !v.y.is_finite() || !v.z.is_finite()) {
                return Err(ScenarioError::InvalidValue("non-finite composed element state".into()));
            }
            Ok(ObjectState {
                identity: scenario.state_identity(&satellite.name, minutes)?,
                position,
                velocity,
                frame: Frame::Icrf,
                parent_body: satellite.body,
            })
        })();
        stkcraft_trace::function_result("engine::Engine::element_icrf_state_with_gm", || {
            json!({
                "input":{"minutes":minutes,"time_scale":"TAI","owner_naif_id":satellite.body.naif_id(),"gm_bindings":gm.len(),"frame":"icrf"},
                "output":result.as_ref().ok().map(|s|json!({"object_id":s.identity.object_id,"position_source_id":s.identity.position_source_id,"owner_naif_id":s.parent_body.naif_id(),
                 "epoch_tai":s.identity.epoch_tai.parts().ok(),"frame":s.frame.as_str(),"units":["km","km/s"]})),
                "error_class":result.as_ref().err().map(scenario_error_class)
            })
        });
        result
    }

    /// DEBUG contract `engine::element_frame_state`: frame, minutes, time scale (TAI) and owner
    /// NAIF id in; position (km) and velocity (km/s) in that frame, or an error class out. Object
    /// names are never recorded.
    fn element_frame_state_with_gm(
        &self,
        satellite: &stkcraft_scenario::Satellite,
        elements: &stkcraft_scenario::OrbitElements,
        frame: Frame,
        minutes: f64,
        gm: &HashMap<i32, (GmBinding, Result<f64, String>)>,
    ) -> Result<ObjectState, ScenarioError> {
        let result = self.element_frame_state_untraced(satellite, elements, frame, minutes, gm);
        stkcraft_trace::function_result("engine::element_frame_state", || {
            let input = json!({"frame": format!("{frame:?}").to_ascii_lowercase(), "minutes": minutes, "time_scale": "TAI",
                "owner_naif_id": satellite.body.naif_id()});
            match &result {
                Ok(state) => json!({"input": input, "output": {"units": "km",
                    "position_km": [state.position.x, state.position.y, state.position.z],
                    "velocity_km_s": [state.velocity.x, state.velocity.y, state.velocity.z]}}),
                Err(error) => json!({"input": input, "error_class": scenario_error_class(error)}),
            }
        });
        result
    }

    /// For elements the position is rotated from the
    /// composed ICRF state, and the velocity is a 1 s TAI central difference in the target frame.
    /// Only Earth-owned satellites are geocentric, so other owners stay ICRF-only.
    fn element_frame_state_untraced(
        &self,
        satellite: &stkcraft_scenario::Satellite,
        elements: &stkcraft_scenario::OrbitElements,
        frame: Frame,
        minutes: f64,
        gm: &HashMap<i32, (GmBinding, Result<f64, String>)>,
    ) -> Result<ObjectState, ScenarioError> {
        let result: Result<ObjectState, ScenarioError> = (|| {
            if satellite.body != BodyId::Earth {
                return Err(ScenarioError::InvalidValue("non-Earth objects support only the ICRF frame".into()));
            }
            let scenario = self.scenario.as_ref().ok_or_else(|| ScenarioError::InvalidValue("no scenario loaded".into()))?;
            let position_at = |at: f64, tai: Epoch| -> Result<stkcraft_math::Vec3, ScenarioError> {
                let icrf = self.element_icrf_state_with_gm(satellite, elements, at, gm)?;
                scenario.earth_rotation().transform_at(Frame::Icrf, frame, icrf.position, tai, |t| scenario.eop_at(t))
            };
            let tai = scenario.time_at(minutes)?;
            let half = stkcraft_frames::ROTATION_HALF_STEP;
            let dt_minutes = half.seconds_f64() / 60.0;
            let position = position_at(minutes, tai)?;
            let before = position_at(minutes - dt_minutes, tai.checked_sub(half)?)?;
            let after = position_at(minutes + dt_minutes, tai.checked_add(half)?)?;
            Ok(ObjectState {
                identity: scenario.state_identity(&satellite.name, minutes)?,
                position,
                velocity: after - before,
                frame,
                parent_body: satellite.body,
            })
        })();
        stkcraft_trace::function_result("engine::Engine::element_frame_state_untraced", || {
            json!({
                "input":{"minutes":minutes,"time_scale":"TAI","frame":frame.as_str(),"owner_naif_id":satellite.body.naif_id()},
                "output":result.as_ref().ok().map(|s|json!({"object_id":s.identity.object_id,"position_source_id":s.identity.position_source_id,"owner_naif_id":s.parent_body.naif_id(),
                 "epoch_tai":s.identity.epoch_tai.parts().ok(),"frame":s.frame.as_str(),"units":["km","km/s"]})),
                "error_class":result.as_ref().err().map(scenario_error_class)
            })
        });
        result
    }

    /// State of an OEM satellite from its verified ephemeris, only inside the OEM coverage.
    /// DEBUG contract `engine::oem_state`: frame, minutes, time scale (TAI) and owner NAIF id in;
    /// position (km) and velocity (km/s) in that frame, or an error class out. Object names and
    /// paths are never recorded.
    fn oem_state(
        &self,
        satellite: &Satellite,
        source: &stkcraft_scenario::OemSource,
        frame: Frame,
        minutes: f64,
    ) -> Result<ObjectState, ScenarioError> {
        let result = if frame == Frame::Icrf {
            self.oem_icrf_state(satellite, source, minutes)
        } else {
            self.oem_frame_state(satellite, source, frame, minutes)
        };
        stkcraft_trace::function_result("engine::oem_state", || {
            let input = json!({"frame": format!("{frame:?}").to_ascii_lowercase(), "minutes": minutes, "time_scale": "TAI",
                "owner_naif_id": satellite.body.naif_id()});
            match &result {
                Ok(state) => json!({"input": input, "output": {"units": "km",
                    "position_km": [state.position.x, state.position.y, state.position.z],
                    "velocity_km_s": [state.velocity.x, state.velocity.y, state.velocity.z]}}),
                Err(error) => json!({"input": input, "error_class": scenario_error_class(error)}),
            }
        });
        result
    }

    /// ICRF state: the owner's host state plus the interpolated OEM state relative to the OEM center.
    fn oem_icrf_state(&self, satellite: &Satellite, source: &stkcraft_scenario::OemSource, minutes: f64) -> Result<ObjectState, ScenarioError> {
        let result: Result<ObjectState, ScenarioError> = (|| {
            let scenario = self.scenario.as_ref().ok_or_else(|| ScenarioError::InvalidValue("no scenario loaded".into()))?;
            if !minutes.is_finite() {
                return Err(ScenarioError::InvalidValue("OEM states require a finite time".into()));
            }
            let tai = scenario.epoch.checked_add(TimeSpan::from_seconds_f64(minutes * 60.0)?)?;
            let ephemeris = match self.oem_sources.get(source) {
                Some(Ok(ephemeris)) => ephemeris,
                Some(Err(reason)) => return Err(ScenarioError::InvalidValue(format!("{}: OEM file unavailable: {reason}", satellite.name))),
                None => {
                    return Err(ScenarioError::InvalidValue(format!(
                        "{}: OEM file is not verified in this session; run oem.reverify",
                        satellite.name
                    )));
                }
            };
            let state = ephemeris.state_at(tai).map_err(|error| match error.kind {
                stkcraft_formats::oem::OemErrorKind::OutsideCoverage => {
                    ScenarioError::InvalidValue(format!("{}: outside OEM coverage {}", satellite.name, oem_coverage_text(source)))
                }
                // Inside the overall coverage but between two segments: name the gap, not the whole window.
                stkcraft_formats::oem::OemErrorKind::CoverageGap { previous_stop, next_start } => ScenarioError::InvalidValue(format!(
                    "{}: no OEM data between segments from {} to {} (OEM coverage {})",
                    satellite.name,
                    oem_utc_text(previous_stop),
                    oem_utc_text(next_start),
                    oem_coverage_text(source)
                )),
                _ => ScenarioError::InvalidValue(format!("{}: {error}", satellite.name)),
            })?;
            if state.center != satellite.body {
                return Err(ScenarioError::InvalidValue(format!("{}: OEM center differs from the satellite's body", satellite.name)));
            }
            let (host, _) = self.element_host_state(satellite.body, tai)?;
            let [x, y, z] = state.position_km;
            let [vx, vy, vz] = state.velocity_kms;
            let position = host.position_km + stkcraft_math::Vec3::new(x, y, z);
            let velocity = host.velocity_km_s + stkcraft_math::Vec3::new(vx, vy, vz);
            if [position, velocity].into_iter().any(|v| !v.x.is_finite() || !v.y.is_finite() || !v.z.is_finite()) {
                return Err(ScenarioError::InvalidValue("non-finite composed OEM state".into()));
            }
            let segment = ephemeris.segments.get(state.segment).ok_or_else(|| ScenarioError::InvalidValue("unknown OEM segment".into()))?;
            use stkcraft_formats::oem::OemInterpolation;
            use stkcraft_scenario::{OemMethod, OemPolicy, OemSample};
            let method = match segment.method {
                OemInterpolation::SamplesOnly => None,
                OemInterpolation::Linear => Some(OemMethod::Linear),
                OemInterpolation::Hermite => Some(OemMethod::Hermite),
                OemInterpolation::Lagrange => Some(OemMethod::Lagrange),
            };
            let mut identity = scenario.state_identity(&satellite.name, minutes)?;
            identity.oem_sample = Some(OemSample {
                segment_index: state.segment,
                window_start: state.window_start,
                window_size: state.window_size,
                model: method.map(|method| OemPolicy { method, degree: segment.degree }),
                user_selected: segment.user_selected,
            });
            Ok(ObjectState { identity, position, velocity, frame: Frame::Icrf, parent_body: satellite.body })
        })();
        stkcraft_trace::function_result("engine::Engine::oem_icrf_state", || {
            json!({
                "input":{"minutes":minutes,"time_scale":"TAI","owner_naif_id":satellite.body.naif_id(),"frame":"icrf","source":"oem","missing_interpolation":source.missing_interpolation,"sha256_prefix":source.sha256.get(..12).filter(|s|s.bytes().all(|b|b.is_ascii_hexdigit()))},
                "output":result.as_ref().ok().map(|s|json!({"object_id":s.identity.object_id,"position_source_id":s.identity.position_source_id,"owner_naif_id":s.parent_body.naif_id(),
                 "epoch_tai":s.identity.epoch_tai.parts().ok(),"frame":s.frame.as_str(),"units":["km","km/s"]})),
                "error_class":result.as_ref().err().map(scenario_error_class)
            })
        });
        result
    }

    /// Other (geocentric, Earth-owned) frames: the position rotated from the ICRF state, and the
    /// velocity d(R r)/dt = R v + (dR/dt) r, where dR/dt r is a 1 s TAI central difference of the
    /// frame rotation applied to the fixed ICRF position. Only the frame is evaluated at t +/- 0.5 s,
    /// never the OEM, so states hold right up to the coverage bounds.
    fn oem_frame_state(
        &self,
        satellite: &Satellite,
        source: &stkcraft_scenario::OemSource,
        frame: Frame,
        minutes: f64,
    ) -> Result<ObjectState, ScenarioError> {
        let result: Result<ObjectState, ScenarioError> = (|| {
            if satellite.body != BodyId::Earth {
                return Err(ScenarioError::InvalidValue("non-Earth objects support only the ICRF frame".into()));
            }
            let scenario = self.scenario.as_ref().ok_or_else(|| ScenarioError::InvalidValue("no scenario loaded".into()))?;
            let icrf = self.oem_icrf_state(satellite, source, minutes)?;
            let (position, velocity) =
                scenario
                    .earth_rotation()
                    .transform_state_at(Frame::Icrf, frame, icrf.position, icrf.velocity, icrf.identity.epoch_tai, |t| scenario.eop_at(t))?;
            Ok(ObjectState { position, velocity, frame, ..icrf })
        })();
        stkcraft_trace::function_result("engine::Engine::oem_frame_state", || {
            json!({
                "input":{"minutes":minutes,"time_scale":"TAI","owner_naif_id":satellite.body.naif_id(),"frame":frame.as_str(),"source":"oem"},
                "output":result.as_ref().ok().map(|s|json!({"object_id":s.identity.object_id,"position_source_id":s.identity.position_source_id,"owner_naif_id":s.parent_body.naif_id(),
                 "epoch_tai":s.identity.epoch_tai.parts().ok(),"frame":s.frame.as_str(),"units":["km","km/s"]})),
                "error_class":result.as_ref().err().map(scenario_error_class)
            })
        });
        result
    }
}

/// Coverage of an OEM source in UTC for error messages; a formatter inside `engine::oem_state`.
fn oem_coverage_text(source: &stkcraft_scenario::OemSource) -> String {
    let text = |parts: stkcraft_time::EpochParts| Epoch::from_parts(parts).map(oem_utc_text).unwrap_or_else(|_| "unknown".to_string());
    format!("{} to {}", text(source.coverage_start_tai), text(source.coverage_stop_tai))
}

/// One epoch in UTC for OEM error messages; a formatter inside `engine::oem_state`.
fn oem_utc_text(epoch: Epoch) -> String {
    epoch.to_utc().map(|time| time.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()).unwrap_or_else(|_| "unknown".to_string())
}

/// ET span of the loaded segments that describe a body: as segment target, or as the centre of a
/// natural body. `None` means no loaded SPK describes it, so its labelled analytic ephemeris may be
/// used; `Some` means the body is kernel-described and never falls back to the analytic model.
/// Shared by the host resolver and the scene so both apply one rule; callers trace the outcome.
fn kernel_described_coverage(spks: &[&Spk], naif: i32) -> Option<(f64, f64)> {
    spks.iter().flat_map(|spk| spk.segments().iter()).filter(|segment| segment_describes(segment, naif)).fold(
        None,
        |range: Option<(f64, f64)>, segment| match range {
            None => Some((segment.start_et, segment.stop_et)),
            Some((start, stop)) => Some((start.min(segment.start_et), stop.max(segment.stop_et))),
        },
    )
}

/// Most distinct segment start/stop times `spk_coverage_boundaries` indexes.
pub(crate) const MAX_COVERAGE_BOUNDARIES: usize = 200_000;

/// Sorted, distinct start and stop ETs (TDB seconds) of every loaded SPK segment. Coverage, and so
/// the SPK route at a time, can change only at these times, so body trajectories and
/// `kernel.trajectory` split their samples with this one index. Bounded by
/// `MAX_COVERAGE_BOUNDARIES`. DEBUG contract `engine::spk_coverage_boundaries`: kernel and segment
/// counts in; the boundary count or the error class out. No paths.
pub(crate) fn spk_coverage_boundaries(spks: &[&Spk]) -> Result<Vec<f64>, EngineError> {
    let segments: usize = spks.iter().map(|spk| spk.segments().len()).sum();
    let result = (|| {
        let mut boundaries = Vec::new();
        for segment in spks.iter().flat_map(|spk| spk.segments().iter()) {
            if boundaries.len() > MAX_COVERAGE_BOUNDARIES - 2 {
                return Err(invalid_params("SPK coverage boundary limit exceeded"));
            }
            boundaries.push(segment.start_et);
            boundaries.push(segment.stop_et);
        }
        boundaries.sort_unstable_by(f64::total_cmp);
        boundaries.dedup_by(|a, b| *a == *b);
        Ok(boundaries)
    })();
    stkcraft_trace::function_result("engine::spk_coverage_boundaries", || {
        let input = json!({"kernels": spks.len(), "segments": segments, "time_scale": "TDB"});
        match &result {
            Ok(boundaries) => json!({"input": input, "output": {"boundaries": boundaries.len()}}),
            Err(error) => json!({"input": input, "error_class": error_class(error)}),
        }
    });
    result
}

/// Whether a loaded segment describes body `naif`: as its target, or as the centre of a natural
/// body. The one filter for the kernel-described span and for the chain-gap class.
fn segment_describes(segment: &stkcraft_ephem::spice::SpkSegment, naif: i32) -> bool {
    segment.target == naif || (segment.center == naif && segment.target > 0)
}

/// Why a kernel-described body has no SPK chain to Earth at `et`, given the hull `start_et..stop_et`
/// of its own segments (`kernel_described_coverage`):
/// - `own_segment_covers`: one of its own segments covers `et`, so another edge of the chain ends;
/// - `inside_own_gap`: `et` lies inside the hull but between its own segments, so its own data has a
///   gap there (the hull alone would wrongly blame another edge);
/// - `outside_own_coverage`: `et` lies outside the hull.
///
/// DEBUG contract `engine::chain_gap_class`: query ET, the hull (TDB seconds) and the number of the
/// body's own segments in; the class out. No names or paths.
fn chain_gap_class(spks: &[&Spk], naif: i32, start_et: f64, stop_et: f64, et: f64) -> &'static str {
    let own: Vec<(f64, f64)> = spks
        .iter()
        .flat_map(|spk| spk.segments().iter())
        .filter(|segment| segment_describes(segment, naif))
        .map(|segment| (segment.start_et, segment.stop_et))
        .collect();
    let class = if own.iter().any(|(start, stop)| et >= *start && et <= *stop) {
        "own_segment_covers"
    } else if et >= start_et && et <= stop_et {
        "inside_own_gap"
    } else {
        "outside_own_coverage"
    };
    stkcraft_trace::function_result(
        "engine::chain_gap_class",
        || json!({"input": {"et": et, "start_et": start_et, "stop_et": stop_et, "own_segments": own.len(), "time_scale": "TDB"}, "output": {"class": class}}),
    );
    class
}

/// Class of an element host-state label for traces; kernel labels name files and are not recorded.
fn host_source_class(source: &str) -> &'static str {
    if source.starts_with("identity") {
        "identity"
    } else if source.starts_with("analytic") {
        "analytic"
    } else if source.starts_with("kernel:") {
        "kernel"
    } else {
        "other"
    }
}

/// Error class for traces: scenario errors may carry object names, which are never recorded.
fn scenario_error_class(error: &ScenarioError) -> &'static str {
    match error {
        ScenarioError::UnknownObject(_) => "unknown_object",
        ScenarioError::InvalidParent(_) => "invalid_parent",
        ScenarioError::NoState(_) => "no_state",
        ScenarioError::Time(_) => "time",
        ScenarioError::Frames(_) => "frames",
        _ => "invalid_value",
    }
}

const MAX_KERNEL_BYTES: u64 = 4_294_967_296;
const MAX_TEXT_KERNEL_BYTES: u64 = 16 * 1024 * 1024;
use stkcraft_ephem::spice::MAX_BINARY_KERNEL_MEMORY_BYTES;
const MAX_LOADED_KERNELS: usize = 64;
// This is a conservative accounting budget, not a measurement of allocator use.
// Parsing overhead, platform allocations and other crates may consume more memory.
const MAX_KERNEL_RESIDENT_WEIGHT: u64 = 256 * 1024 * 1024;

fn kernel_resident_weight(kernel: &LoadedKernel) -> Result<u64, EngineError> {
    // Verified SPK and PCK retain their block index and descriptors, not all file bytes.
    // Charge the maximum 4 GiB index independently of mutable path metadata.
    let indexed =
        |size: usize| u64::try_from(size).ok().and_then(|size| size.checked_mul(2)).and_then(|summary| (2u64 * 1024 * 1024).checked_add(summary));
    let result = match &kernel.data {
        KernelData::Spk(spk) => indexed(std::mem::size_of_val(spk.segments())),
        KernelData::BinaryPck(pck) if pck.verified_source().is_some() => indexed(std::mem::size_of_val(pck.segments())),
        KernelData::BinaryPck(_) | KernelData::Ck(_) => kernel.bytes.checked_mul(2),
        KernelData::TextPck { .. } | KernelData::Lsk(_) | KernelData::Fk(_) | KernelData::Meta(_) => kernel.bytes.checked_mul(8),
    }
    .and_then(|size| size.checked_add(4096))
    .ok_or_else(|| invalid_params("kernel accounting overflow"));
    stkcraft_trace::function_result("engine::kernel_resident_weight", || {
        json!({
            "input":{"kind":kernel.kind(),"bytes":kernel.bytes},"output":{"weight_bytes":result.as_ref().ok()},"error":result.is_err()
        })
    });
    result
}

fn check_kernel_capacity(existing: &[Arc<LoadedKernel>], candidate: &LoadedKernel) -> Result<(), EngineError> {
    let result = (|| {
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
    })();
    stkcraft_trace::function_result("engine::check_kernel_capacity", || {
        json!({
            "input":{"loaded":existing.len(),"candidate_bytes":candidate.bytes},"output":{"accepted":result.is_ok()},"error":result.as_ref().err().map(error_class)
        })
    });
    result
}

// Both load origins must apply the same mission policy. A syntactically valid
// external LSK may be inspected without being fit to drive mission time.
fn checked_lsk_time_model(lsk: &Lsk) -> Result<stkcraft_time::SpiceTimeModel, EngineError> {
    let result = if lsk.matches_utc_policy() {
        lsk.time_model().map_err(EngineError::from)
    } else {
        Err(invalid_params("LSK leap table differs from the active UTC policy"))
    };
    stkcraft_trace::function_result("engine::checked_lsk_time_model", || {
        json!({"input":{"entries":lsk.leap_seconds().len(),"policy":stkcraft_time::POLICY_ID,"source":"LSK","scale":"UTC/TAI/TDB"},
               "output":{"valid":result.is_ok()},"error":result.as_ref().err().map(error_class)})
    });
    result
}

fn validate_managed_lsk(kernel: &LoadedKernel) -> Result<(), EngineError> {
    let result = (|| {
        if kernel.bytes > 1024 * 1024 {
            return Err(invalid_params("LSK exceeds managed size limit"));
        }
        let KernelData::Lsk(lsk) = &kernel.data else {
            return Err(invalid_params("expected LSK kernel"));
        };
        checked_lsk_time_model(lsk)?;
        Ok(())
    })();
    stkcraft_trace::function_result("engine::validate_managed_lsk", || {
        json!({
            "input":{"bytes":kernel.bytes,"sha256":kernel.content_sha256,"time_scale":"UTC/TAI/TDB"},
            "output":{"valid":result.is_ok()},"error":result.as_ref().err().map(error_class)
        })
    });
    result
}

enum KernelData {
    Spk(Spk),
    BinaryPck(BinaryPck),
    TextPck { parsed: TextPck },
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
    /// Digest shown by the full list and diagnostics for text and verified
    /// file-backed kernels. Unpinned binary snapshots keep the legacy omission.
    text_sha256: Option<String>,
    /// SHA-256 of the loaded bytes for every kind, binary PCK/CK included; feeds `SceneRevision`.
    content_sha256: String,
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
    fn origin_label(&self) -> &'static str {
        match self.origin {
            KernelLoadOrigin::Manual => "user-supplied",
            KernelLoadOrigin::Managed => "managed-catalog",
        }
    }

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
    let len = bytes.len();
    let result: Result<KernelData, EngineError> = (|| {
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
        // This loader requires a standalone identifier. Descriptive text can
        // cite unrelated kernels and must never decide the file's type.
        let header = text.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default();
        if header.eq_ignore_ascii_case("KPL/MK") {
            return Ok(KernelData::Meta(MetaKernel::parse(&text)?));
        }
        if header.eq_ignore_ascii_case("KPL/LSK") {
            return Ok(KernelData::Lsk(Lsk::parse(&text)?));
        }
        if header.eq_ignore_ascii_case("KPL/FK") {
            Fk::parse(&text)?;
            return Ok(KernelData::Fk(()));
        }
        if header.eq_ignore_ascii_case("KPL/PCK") {
            return Ok(KernelData::TextPck { parsed: TextPck::parse_standalone(&text)? });
        }
        Err(SpiceError::Unsupported("kernel type is not recognised").into())
    })();
    stkcraft_trace::function_result("engine::parse_kernel_bytes", || {
        json!({"input":{"bytes":len},
        "output":{"loaded":result.is_ok(),"text_pck":matches!(&result,Ok(KernelData::TextPck{..}))},
        "error":result.as_ref().err().map(error_class)})
    });
    result
}

/// File load refusal for an SPK without a caller-supplied SHA-256. The GUI matches this text to
/// point users at the manual SPK fields, so it is one constant.
const SPK_HASH_REQUIRED: &str = "SPK requires an explicit SHA-256";
const LSK_HASH_REQUIRED: &str = "LSK requires an explicit SHA-256";
const EXPECTED_SPK: &str = "expected SPK file, but content is not SPK";
const UNVERIFIED_SPK: &str = "loaded SPK has no verified SHA-256";

/// The verified full-file SHA-256 of a loaded SPK.
///
/// Every path that puts an SPK into an engine verifies it first: file loads (`read_kernel_file`
/// requires `sha256`), `prepare_verified_spk`/`install_verified_spk` and the prepared manual SPK.
/// The guard stays so that a future insertion path cannot use unverified data silently: state
/// queries, host provenance and segment listings refuse instead of reporting a source without an
/// identity. DEBUG contract `engine::verified_spk_hash`: outcome `verified` with the SHA-256, or
/// `unverified`; no paths.
pub(crate) fn verified_spk_hash(spk: &Spk) -> Result<&str, SpiceError> {
    let result = spk.verified_sha256().ok_or(SpiceError::Integrity(UNVERIFIED_SPK));
    stkcraft_trace::function_result("engine::verified_spk_hash", || match &result {
        Ok(hash) => json!({"outcome": "verified", "sha256": hash}),
        Err(_) => json!({"outcome": "unverified", "error_class": "kernel_integrity"}),
    });
    result
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KernelExpectation {
    Any,
    Spk,
    BinaryPck,
    TextPck,
    NonSpk,
}

/// DEBUG contract `engine::read_kernel_file`: the expectation class and whether a SHA-256 was
/// given in; the loaded kind and byte count, or a refusal class, out. Paths, names and error text
/// are never recorded. Every SPK it returns is verified (`verified_spk_hash`).
/// `kernel_read_refusal_class` is covered at this boundary.
fn read_kernel_file(path: &Path, expected: KernelExpectation, sha256: Option<&str>) -> Result<LoadedKernel, EngineError> {
    let result = read_kernel_file_untraced(path, expected, sha256);
    stkcraft_trace::function_result("engine::read_kernel_file", || {
        let expected_class = match expected {
            KernelExpectation::Any => "any",
            KernelExpectation::Spk => "spk",
            KernelExpectation::BinaryPck => "binary_pck",
            KernelExpectation::TextPck => "text_pck",
            KernelExpectation::NonSpk => "non_spk",
        };
        let input = json!({"expected": expected_class, "hash_given": sha256.is_some()});
        match &result {
            Ok(loaded) => json!({
                "input": input,
                "outcome": if matches!(loaded.data, KernelData::Spk(_)) { "loaded_spk" } else { "loaded_other" },
                "output": {"kind": loaded.kind(), "bytes": loaded.bytes},
            }),
            Err(error) => json!({"input": input, "outcome": kernel_read_refusal_class(expected, error)}),
        }
    });
    result
}

/// Refusal class of `read_kernel_file`, from the error variant and the exact refusal constants.
fn kernel_read_refusal_class(expected: KernelExpectation, error: &EngineError) -> &'static str {
    match error {
        EngineError::InvalidParams(message) if message == SPK_HASH_REQUIRED && expected == KernelExpectation::NonSpk => "refused_spk_in_non_spk_slot",
        EngineError::InvalidParams(message) if message == SPK_HASH_REQUIRED || message == LSK_HASH_REQUIRED => "refused_missing_hash",
        EngineError::InvalidParams(message) if message == EXPECTED_SPK => "refused_not_spk",
        EngineError::Spice(SpiceError::Integrity(_)) => "refused_integrity",
        _ => error_class(error),
    }
}

fn read_kernel_file_untraced(path: &Path, expected: KernelExpectation, sha256: Option<&str>) -> Result<LoadedKernel, EngineError> {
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
    if expected == KernelExpectation::TextPck && (sha256.is_none() || header.starts_with(b"DAF/")) {
        return Err(invalid_params("text-pck requires a text PCK and an independently reviewed SHA-256"));
    }
    if expected == KernelExpectation::BinaryPck {
        if &header != b"DAF/PCK " {
            return Err(invalid_params("expected a binary PCK file"));
        }
        let expected_sha = sha256.ok_or_else(|| invalid_params("binary-pck requires an independently reviewed SHA-256"))?;
        let pck = BinaryPck::from_verified_file(file, expected_sha)?;
        let (hash, bytes) = pck.verified_source().ok_or(SpiceError::Integrity("missing PCK identity"))?;
        return Ok(LoadedKernel {
            origin: KernelLoadOrigin::Manual,
            path: path.to_path_buf(),
            bytes,
            content_sha256: hash.to_owned(),
            text_sha256: Some(hash.to_owned()),
            data: KernelData::BinaryPck(pck),
        });
    }
    if is_spk {
        if expected == KernelExpectation::NonSpk {
            return Err(invalid_params(SPK_HASH_REQUIRED));
        }
        let expected_sha = sha256.ok_or_else(|| invalid_params(SPK_HASH_REQUIRED))?;
        if metadata.len() > MAX_KERNEL_BYTES {
            return Err(invalid_params("SPK exceeds size limit"));
        }
        let spk = Spk::from_verified_file(file, expected_sha)?;
        let hash = verified_spk_hash(&spk)?.to_string();
        let verified_bytes = spk.byte_len();
        return Ok(LoadedKernel {
            origin: KernelLoadOrigin::Manual,
            path: path.to_path_buf(),
            bytes: verified_bytes,
            content_sha256: hash.clone(),
            text_sha256: Some(hash),
            data: KernelData::Spk(spk),
        });
    }
    if expected == KernelExpectation::Spk {
        return Err(invalid_params(EXPECTED_SPK));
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
    let content_sha256 = format!("{:x}", Sha256::digest(&bytes));
    let text_sha256 = (!binary).then(|| content_sha256.clone());
    if let Some(expected) = sha256
        && !text_sha256.as_ref().is_some_and(|actual| actual.eq_ignore_ascii_case(expected))
    {
        return Err(SpiceError::Integrity("text kernel SHA-256 mismatch").into());
    }
    let data = parse_kernel_bytes(bytes)?;
    if expected == KernelExpectation::TextPck && !matches!(&data, KernelData::TextPck { .. }) {
        return Err(invalid_params("expected a text PCK"));
    }
    if matches!(data, KernelData::Lsk(_)) && sha256.is_none() {
        return Err(invalid_params(LSK_HASH_REQUIRED));
    }
    Ok(LoadedKernel { origin: KernelLoadOrigin::Manual, path: path.to_path_buf(), bytes: size, text_sha256, content_sha256, data })
}

struct GmPckFile {
    sha256: String,
    parsed: TextPck,
}

fn read_gm_pck(path: &Path) -> Result<GmPckFile, EngineError> {
    let result: Result<GmPckFile, EngineError> = (|| {
        stkcraft_scenario::validate_scenario_path(path)?;
        if !local_source_path(path) || !path.is_file() {
            return Err(invalid_params("PCK unavailable or not a regular local file"));
        }
        let file = std::fs::File::open(path).map_err(|_| invalid_params("PCK unavailable"))?;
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
        let KernelData::TextPck { parsed } = parse_kernel_bytes(bytes)? else {
            return Err(invalid_params("expected a text PCK"));
        };
        Ok(GmPckFile { sha256, parsed })
    })();
    stkcraft_trace::function_result("engine::read_gm_pck", || {
        json!({
            "input":{"source":"text_PCK","path_bytes":path.as_os_str().len(),"limit_bytes":MAX_TEXT_KERNEL_BYTES},
            "output":{"sha256_prefix":result.as_ref().ok().and_then(|f| f.sha256.get(..12))},
            "error_class":result.as_ref().err().map(error_class)
        })
    });
    result
}

fn gm_from_pck(file: &GmPckFile, id: i32) -> Result<f64, EngineError> {
    let result = file
        .parsed
        .checked_gm(id)
        .map_err(|e| invalid_params(format!("BODY{id}_GM: {e}")))
        .and_then(|value| value.ok_or_else(|| invalid_params(format!("PCK missing BODY{id}_GM"))));
    stkcraft_trace::function_result("engine::gm_from_pck", || {
        json!({
            "input":{"body":id,"sha256":file.sha256},"output":{"gm_km3_s2":result.as_ref().ok()},
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

fn read_pck_gm(path: &Path, id: i32) -> Result<(String, f64), EngineError> {
    let file = read_gm_pck(path)?;
    Ok((file.sha256.clone(), gm_from_pck(&file, id)?))
}

fn verify_gm_bindings(bindings: &[GmBinding], selected: &project::BoundFiles) -> GmByNaifId {
    let result = (|| {
        let mut files: HashMap<&Path, Result<GmPckFile, String>> = HashMap::new();
        let mut results = HashMap::new();
        if bindings.len() > stkcraft_scenario::MAX_GM_BINDINGS {
            return results;
        }
        for binding in bindings {
            if results.contains_key(&binding.naif_id) {
                return HashMap::new();
            }
            // A detached identity must never resolve relative to the working directory.
            // A changed convention, GM bit pattern or body invalidates the host association.
            let detached = binding.path.strip_prefix(GmBinding::DETACHED_PREFIX) == Some(binding.sha256.as_str());
            let path = if detached {
                let Some((_, path)) = selected.gm.get(&binding.naif_id).filter(|(expected, _)| expected == binding) else {
                    results.insert(binding.naif_id, (binding.clone(), Err("detached PCK GM source".into())));
                    continue;
                };
                path.as_path()
            } else {
                Path::new(&binding.path)
            };
            if !files.contains_key(path) && files.len() >= stkcraft_scenario::MAX_GM_FILES {
                results.insert(binding.naif_id, (binding.clone(), Err("too many PCK files".into())));
                continue;
            }
            let file = files.entry(path).or_insert_with(|| {
                read_gm_pck(path).map_err(|error| if detached { "provisioned PCK unavailable".into() } else { error.to_string() })
            });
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
    })();
    stkcraft_trace::function_result("engine::verify_gm_bindings", || {
        let verified = result.values().filter(|(_, value)| value.is_ok()).count();
        json!({"input":{"bindings":bindings.len(),"selected":selected.gm.len(),"source":"PCK","units":"km^3/s^2"},"output":{"verified":verified},"error":verified!=bindings.len()})
    });
    result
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
        let sha256 = verified_spk_hash(&spk)?.to_string();
        let bytes = spk.byte_len();
        Ok(VerifiedSpk { path, bytes, sha256, spk })
    }

    /// Install a prepared kernel once; a duplicate is not silently re-prioritized.
    pub fn install_verified_spk(&mut self, prepared: VerifiedSpk) -> Result<(), EngineError> {
        let previous = self.kernels.len();
        let response: Result<(), EngineError> = (|| {
            for kernel in &self.kernels {
                if kernel.path == prepared.path {
                    return Err(invalid_params("kernel already loaded; existing priority and provenance retained"));
                }
            }
            let candidate = LoadedKernel {
                origin: KernelLoadOrigin::Managed,
                path: prepared.path,
                bytes: prepared.bytes,
                content_sha256: prepared.sha256.clone(),
                text_sha256: Some(prepared.sha256),
                data: KernelData::Spk(prepared.spk),
            };
            check_kernel_capacity(&self.kernels, &candidate)?;
            let insert_at = self
                .kernels
                .iter()
                .position(|kernel| kernel.origin == KernelLoadOrigin::Manual || kernel.path > candidate.path)
                .unwrap_or(self.kernels.len());
            self.insert_state_kernel(insert_at, candidate);
            Ok(())
        })();
        stkcraft_trace::function_result("engine::install_verified_spk", || {
            json!({
                 "input":{"kind":"spk","previous_count":previous},"output":response.as_ref().ok().map(|_|json!({"loaded_count":self.kernels.len()})),"error_class":response.as_ref().err().map(error_class)
            })
        });
        response
    }

    /// Load a small, externally stored LSK only after checking its pinned bytes and UTC policy.
    pub fn install_verified_lsk(&mut self, path: &Path, expected_sha256: &str) -> Result<(), EngineError> {
        let previous = self.kernels.len();
        let response: Result<(), EngineError> = (|| {
            if expected_sha256.len() != 64 || !expected_sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return Err(invalid_params("invalid LSK SHA-256"));
            }
            let path = path.canonicalize().map_err(|error| SpiceError::Io(error.to_string()))?;
            if self.kernels.iter().any(|kernel| kernel.path == path) {
                return Err(invalid_params("kernel already loaded"));
            }
            let mut candidate = read_kernel_file(&path, KernelExpectation::NonSpk, Some(expected_sha256))?;
            if !candidate.text_sha256.as_ref().is_some_and(|actual| actual.eq_ignore_ascii_case(expected_sha256)) {
                return Err(SpiceError::Integrity("LSK SHA-256 mismatch").into());
            }
            validate_managed_lsk(&candidate)?;
            candidate.origin = KernelLoadOrigin::Managed;
            check_kernel_capacity(&self.kernels, &candidate)?;
            let insert_at = self
                .kernels
                .iter()
                .position(|kernel| kernel.origin == KernelLoadOrigin::Manual || kernel.path > candidate.path)
                .unwrap_or(self.kernels.len());
            self.insert_state_kernel(insert_at, candidate);
            Ok(())
        })();
        stkcraft_trace::function_result("engine::install_verified_lsk", || {
            json!({
                 "input":{"kind":"lsk","previous_count":previous},"output":response.as_ref().ok().map(|_|json!({"loaded_count":self.kernels.len()})),"error_class":response.as_ref().err().map(error_class)
            })
        });
        response
    }

    /// Resolve PCK constants independently by variable, preserving their source.
    pub fn body_constants(&self, naif_id: i32) -> Result<BodyConstants, EngineError> {
        let result: Result<BodyConstants, EngineError> = (|| {
            let mut resolved = BodyConstants::default();
            for kernel in self.kernels.iter().rev() {
                let KernelData::TextPck { parsed } = &kernel.data else { continue };
                let source = || -> Result<KernelConstantSource, EngineError> {
                    let sha256 = kernel.text_sha256.clone().ok_or_else(|| invalid_params("PCK SHA-256 is unavailable"))?;
                    Ok(KernelConstantSource { path: kernel.path.clone(), sha256 })
                };
                // Each variable has its own highest-priority definition.
                // Only absence permits continuing. Bad definitions are terminal.
                if resolved.radii.is_none()
                    && let Some(radii_km) = parsed.checked_radii(naif_id).map_err(|e| invalid_params(format!("BODY{naif_id}_RADII: {e}")))?
                {
                    resolved.radii = Some(SourcedRadii { radii_km, source: source()? });
                }
                if resolved.gm.is_none()
                    && let Some(gm_km3_s2) = parsed.checked_gm(naif_id).map_err(|e| invalid_params(format!("BODY{naif_id}_GM: {e}")))?
                {
                    resolved.gm = Some(SourcedGm { gm_km3_s2, source: source()? });
                }
                if resolved.radii.is_some() && resolved.gm.is_some() {
                    break;
                }
            }
            Ok(resolved)
        })();
        stkcraft_trace::function_result("engine::Engine::body_constants", || {
            json!({
                "input":{"body":naif_id,"kernels":self.kernels.len(),"source":"text PCK"},
                "output":result.as_ref().ok().map(|r|json!({
                    "radii_km":r.radii.as_ref().map(|v|v.radii_km),"radii_sha256":r.radii.as_ref().map(|v|&v.source.sha256),
                    "gm_km3_s2":r.gm.as_ref().map(|v|v.gm_km3_s2),"gm_sha256":r.gm.as_ref().map(|v|&v.source.sha256)})),
                "error":result.as_ref().err().map(error_class)
            })
        });
        result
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

    /// Rotate the source generation only after a successful insertion.
    /// A rejected load must leave cached states and in-flight work valid.
    fn insert_state_kernel(&mut self, index: usize, loaded: LoadedKernel) {
        let kind = loaded.kind();
        let previous = self.kernels.len();
        self.kernels.insert(index.min(previous), Arc::new(loaded));
        if let Some(scene) = &mut self.scenario {
            scene.invalidate_state_sources();
        }
        stkcraft_trace::function_result("engine::insert_state_kernel", || {
            json!({
                "input":{"kind":kind,"previous_count":previous},"output":{"loaded_count":self.kernels.len(),"invalidated":self.scenario.is_some()}
            })
        });
    }

    fn commit_manual_kernel(&mut self, loaded: LoadedKernel) -> Result<&'static str, EngineError> {
        let previous = self.kernels.len();
        let kind = loaded.kind();
        let response = (|| {
            if self.kernels.iter().any(|kernel| kernel.path == loaded.path) {
                return Err(invalid_params("kernel already loaded; existing priority and provenance retained"));
            }
            check_kernel_capacity(&self.kernels, &loaded)?;
            self.insert_state_kernel(previous, loaded);
            Ok(kind)
        })();
        stkcraft_trace::function_result("engine::commit_manual_kernel", || {
            json!({
                "input":{"kind":kind,"previous_count":previous},"output":{"loaded_count":self.kernels.len()},"error_class":response.as_ref().err().map(error_class)
            })
        });
        response
    }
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

#[cfg(test)]
#[path = "../../../tests/support/naif.rs"]
mod naif_test_data;

#[cfg(test)]
fn load_naif_kernel(engine: &mut Engine, name: &str) -> Value {
    let (path, expected) = naif_test_data::required(name);
    let kind = if name.ends_with(".bsp") {
        "spk"
    } else if name.ends_with(".bpc") {
        "binary-pck"
    } else {
        "non-spk"
    };
    let params = json!({"path":path,"expectedKind":kind,"sha256":expected});
    let reply = engine.execute("kernel.load", &params).unwrap();
    let loaded = engine.kernels.iter().find(|k| k.path == path).unwrap();
    assert_eq!(loaded.content_sha256, expected, "kernel identity mismatch for {name}");
    reply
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
#[path = "unit_tests/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "unit_tests/m2_tests.rs"]
mod m2_tests;

#[cfg(test)]
#[path = "../../../tests/support/trace.rs"]
mod propagation_trace;

#[cfg(test)]
#[path = "unit_tests/m3_tests.rs"]
mod m3_tests;

#[cfg(test)]
#[path = "unit_tests/m3_config_tests.rs"]
mod m3_config_tests;

#[cfg(test)]
#[path = "unit_tests/m4_tests.rs"]
mod m4_tests;

#[cfg(test)]
#[path = "unit_tests/m5_tests.rs"]
mod m5_tests;

#[cfg(test)]
#[path = "unit_tests/m9_tests.rs"]
mod m9_tests;

#[cfg(test)]
#[path = "unit_tests/body_engine_tests.rs"]
mod body_engine_tests;

#[cfg(test)]
#[path = "unit_tests/scene_revision_tests.rs"]
mod scene_revision_tests;

#[cfg(test)]
#[path = "unit_tests/owner_chain_tests.rs"]
mod owner_chain_tests;

#[cfg(test)]
#[path = "unit_tests/body_fixed_state_tests.rs"]
mod body_fixed_state_tests;

#[cfg(test)]
#[path = "unit_tests/subpoint_tests.rs"]
mod subpoint_tests;

#[cfg(test)]
#[path = "unit_tests/report_provenance_tests.rs"]
mod report_provenance_tests;

#[cfg(test)]
#[path = "unit_tests/element_frame_tests.rs"]
mod element_frame_tests;

#[cfg(test)]
#[path = "unit_tests/owner_required_tests.rs"]
mod owner_required_tests;

#[cfg(test)]
#[path = "unit_tests/interactive_orbit_tests.rs"]
mod interactive_orbit_tests;

#[cfg(test)]
#[path = "unit_tests/eop_source_tests.rs"]
mod eop_source_tests;

#[cfg(test)]
#[path = "unit_tests/gm_snapshot_policy_tests.rs"]
mod gm_snapshot_policy_tests;

#[cfg(test)]
#[path = "unit_tests/scene_inputs_tests.rs"]
mod scene_inputs_tests;

#[cfg(test)]
#[path = "unit_tests/command_effect_tests.rs"]
mod command_effect_tests;

#[cfg(test)]
#[path = "unit_tests/param_spec_tests.rs"]
mod param_spec_tests;
