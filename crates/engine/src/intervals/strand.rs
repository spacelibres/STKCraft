//! Retain the engine error contract for existing Rust callers.
use super::*;
use stkcraft_report::chain::ProjectionError;

impl From<ProjectionError> for EngineError {
    fn from(error: ProjectionError) -> Self {
        let result = match error {
            ProjectionError::Invalid => Self::AnalysisWorker,
            ProjectionError::Stale => Self::StaleAnalysis,
            ProjectionError::Parameter(message) => invalid_params(message),
            ProjectionError::Report(err) => Self::Report(err),
            ProjectionError::Scenario(err) => Self::Scenario(err),
        };
        function_result("engine::EngineError::from_projection_error", || json!({"input":{"source":"chain"},"output":{"class":error_class(&result)}}));
        result
    }
}

/// Rebuild the complete chain from its supplied link windows before display.
/// The caller still checks the scenario revision and per-link source identity.
/// This consistency check never authenticates imported windows.
pub fn checked_chain_route(chain: &stkcraft_scenario::chain::Chain, output: &Value, order: DurationOrder) -> Result<DurationRoute, EngineError> {
    let result = checked_chain_analysis(chain, output, order, None);
    function_result("engine::intervals::checked_chain_route", || {
        json!({
            "input":{"object_id":chain.object_id,"order":format!("{order:?}"),"time_scale":"TAI"},
            "output":{"segments":result.as_ref().ok().map(|r|r.steps.len())},"error":result.as_ref().err().map(error_class)
        })
    });
    result
}

/// Check the submitted policy and sample grid independently of response
/// metadata. Callers must still check the scene revision and source identities.
pub fn checked_chain_analysis(
    chain: &stkcraft_scenario::chain::Chain,
    output: &Value,
    order: DurationOrder,
    grid: Option<StrandGrid>,
) -> Result<DurationRoute, EngineError> {
    let result = checked_chain_playback(chain, output, order, grid).map(ChainPlayback::into_route);
    function_result("engine::intervals::checked_chain_analysis", || {
        json!({"input":{"object_id":chain.object_id,"order":format!("{order:?}"),"time_scale":"TAI","step_ns":grid.map(|g|g.step_ns.to_string())},
        "output":{"segments":result.as_ref().ok().map(|r|r.steps.len())},"error":result.as_ref().err().map(error_class)})
    });
    result
}

/// Reconstruct and compare every projected interval, decision and digest.
/// As for checked_chain_analysis, the host must verify source identities and
/// the live revision separately. Indices follow the saved graph, never the UI.
pub fn checked_chain_playback(
    chain: &stkcraft_scenario::chain::Chain,
    output: &Value,
    order: DurationOrder,
    grid: Option<StrandGrid>,
) -> Result<ChainPlayback, EngineError> {
    let result = stkcraft_report::chain::checked_chain_playback(chain, output, order, grid).map_err(EngineError::from);
    function_result("engine::intervals::checked_chain_playback", || {
        json!({
            "input":{"object_id":chain.object_id,"order":format!("{order:?}"),"time_scale":"TAI","step_ns":grid.map(|g|g.step_ns.to_string()),"edges":grid.map(|g|g.include_edges)},
            "output":{"segments":result.as_ref().ok().map(|p|p.route().steps.len())},"error":result.as_ref().err().map(error_class)
        })
    });
    result
}
