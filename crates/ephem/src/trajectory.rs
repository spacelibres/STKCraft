//! Time-tagged, parent-relative states shared by the engine and renderers.
//!
//! Samples are SPK geometric positions in ICRF kilometres. An absent sample is
//! a coverage gap and must never be bridged by a line.

use stkcraft_math::Vec3;

#[derive(Clone, Debug, PartialEq)]
pub struct BodyTrajectorySample {
    pub et: f64,
    pub position_km: Option<Vec3>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BodyTrajectory {
    pub body_id: String,
    pub host_id: String,
    pub epoch_et: f64,
    pub start_et: f64,
    pub stop_et: f64,
    /// Method used only to choose the preview interval, not a measured period.
    pub window_method: &'static str,
    pub samples: Vec<BodyTrajectorySample>,
    /// Paths of the SPK files actually used in the computed states.
    pub sources: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrajectoryUnavailable {
    pub body_id: String,
    /// Fixed class of `reason` for notes and traces, for example `uncovered_at_epoch` (a loaded
    /// SPK describes the body but gives no state at the epoch) or `not_kernel_described`.
    pub reason_class: &'static str,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BodyTrajectories {
    pub host_id: String,
    pub epoch_et: f64,
    pub trajectories: Vec<BodyTrajectory>,
    pub unavailable: Vec<TrajectoryUnavailable>,
}
