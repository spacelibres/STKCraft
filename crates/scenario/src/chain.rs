//! A saved, directed access network. Connections name physical IDs, never cached windows.
use super::{
    Scenario, ScenarioError,
    timeline::{self, MAX_TRACKS, TimelineTrack, TimelineView, TrackFilters},
    validate_object_name,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use stkcraft_trace::{function_result, json};

pub const MAX_CHAINS: usize = 256;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Chain {
    pub object_id: u32,
    pub name: String,
    pub color: [u8; 3],
    #[serde(deserialize_with = "timeline::named_fields")]
    pub definition: ChainDefinition,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ChainDefinition {
    #[schemars(range(min = 1))]
    pub start_id: u32,
    #[schemars(range(min = 1))]
    pub end_id: u32,
    /// Every directed connection must belong to a complete path. No loops or duplicate pairs.
    #[serde(deserialize_with = "timeline::bounded::<_,_,MAX_TRACKS>")]
    #[schemars(with = "Vec<Connection>", length(min = 1, max = 8))]
    pub connections: Vec<Connection>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Connection {
    #[schemars(range(min = 1))]
    pub from_id: u32,
    #[schemars(range(min = 1))]
    pub to_id: u32,
    /// Geometric chain access always requires los=true. Other filters apply only to this link.
    #[serde(deserialize_with = "timeline::named_fields")]
    #[schemars(with = "TrackFilters")]
    pub filters: TrackFilters,
}

impl ChainDefinition {
    /// Capture the same per-link constraints as the timeline, including hidden
    /// rows. A valid acyclic network has a unique source and sink.
    pub fn from_tracks(tracks: &[TimelineTrack]) -> Result<Self, ScenarioError> {
        let result = (|| {
            let invalid = || ScenarioError::InvalidValue("expected one chain start and end, with line of sight on every track".into());
            if !(1..=MAX_TRACKS).contains(&tracks.len()) {
                return Err(invalid());
            }
            let start_id = tracks.iter().map(|t| t.from_id).find(|&id| tracks.iter().all(|t| t.to_id != id)).ok_or_else(invalid)?;
            let end_id = tracks.iter().map(|t| t.to_id).find(|&id| tracks.iter().all(|t| t.from_id != id)).ok_or_else(invalid)?;
            let connections = tracks.iter().map(|t| Connection { from_id: t.from_id, to_id: t.to_id, filters: t.filters.clone() }).collect();
            let graph = Self { start_id, end_id, connections };
            graph.strands()?;
            Ok(graph)
        })();
        function_result(
            "scenario::chain::ChainDefinition::from_tracks",
            || json!({"input":{"tracks":tracks.len()},"output":{"endpoints":result.as_ref().ok().map(|g|[g.start_id,g.end_id])},"error":result.is_err()}),
        );
        result
    }

    /// Lists every complete strand in connection order. Entries are zero-based
    /// indices, not source numbers (the interval report sorts sources by identity).
    pub fn strands(&self) -> Result<Vec<Vec<usize>>, ScenarioError> {
        let result = (|| {
            let edges = &self.connections;
            let mut pairs = HashSet::new();
            if !(1..=MAX_TRACKS).contains(&edges.len())
                || self.start_id == 0
                || self.end_id == 0
                || self.start_id == self.end_id
                || edges.iter().any(|e| {
                    e.from_id == 0
                        || e.to_id == 0
                        || e.from_id == e.to_id
                        || e.from_id == self.end_id
                        || e.to_id == self.start_id
                        || !e.filters.los
                        || !e.filters.valid()
                        || !pairs.insert((e.from_id, e.to_id))
                })
            {
                return Err(ScenarioError::InvalidValue("expected distinct directed chain connections with line of sight".into()));
            }
            // At most eight distinct links. A simple prefix is uniquely determined
            // by its subset of links. Reject loops before extending the prefix.
            let mut pending = vec![(self.start_id, vec![self.start_id], Vec::new())];
            let mut paths = Vec::new();
            let mut used = HashSet::<usize>::new();
            while let Some((node, visited, prefix)) = pending.pop() {
                if node == self.end_id {
                    if paths.len() >= MAX_TRACKS {
                        return Err(ScenarioError::InvalidValue("too many chain strands".into()));
                    }
                    used.extend(prefix.iter().copied());
                    paths.push(prefix);
                    continue;
                }
                for (i, edge) in edges.iter().enumerate().rev().filter(|(_, e)| e.from_id == node) {
                    if visited.contains(&edge.to_id) {
                        return Err(ScenarioError::InvalidValue("cyclic chain".into()));
                    }
                    let mut nodes = visited.clone();
                    nodes.push(edge.to_id);
                    let mut path = prefix.clone();
                    path.push(i);
                    pending.push((edge.to_id, nodes, path));
                }
            }
            if used.len() != edges.len() {
                return Err(ScenarioError::InvalidValue("every connection must reach the chain end from its start".into()));
            }
            Ok(paths)
        })();
        function_result(
            "scenario::chain::ChainDefinition::strands",
            || json!({"input":{"start_id":self.start_id,"end_id":self.end_id,"connections":self.connections.len()},"output":{"strands":result.as_ref().ok().map(Vec::len)},"error":result.is_err()}),
        );
        result
    }
}

impl Chain {
    /// Construct the shared solver input without writing a saved timeline.
    pub fn timeline(&self) -> Result<TimelineView, ScenarioError> {
        let result = self.definition.strands().map(|_| TimelineView {
            name: self.name.clone(),
            left: 0.,
            zoom_power: 0,
            selected: 0,
            compact: false,
            tracks: self
                .definition
                .connections
                .iter()
                .enumerate()
                .map(|(swatch, c)| TimelineTrack { from_id: c.from_id, to_id: c.to_id, filters: c.filters.clone(), swatch, visible: true })
                .collect(),
        });
        function_result(
            "scenario::chain::Chain::timeline",
            || json!({"input":{"object_id":self.object_id},"output":{"tracks":result.as_ref().ok().map(|v|v.tracks.len())},"error":result.is_err()}),
        );
        result
    }
}

impl Scenario {
    pub fn chains(&self) -> &[Chain] {
        function_result(
            "scenario::Scenario::chains",
            || json!({"input":{"last_object_id":self.last_object_id},"output":{"count":self.chains.len()}}),
        );
        &self.chains
    }

    /// Validate the whole replacement before allocating a new ID or touching an existing graph.
    pub fn set_chain(&mut self, name: &str, definition: ChainDefinition, create: bool) -> Result<&Chain, ScenarioError> {
        let count = definition.connections.len();
        let result = (|| {
            validate_object_name(name)?;
            let mut candidate = Chain { object_id: 0, name: name.into(), color: self.next_color(), definition };
            candidate.timeline()?.validate(self)?;
            if create {
                self.ensure_new_name(name)?;
                self.ensure_capacity()?;
                if self.chains.len() >= MAX_CHAINS {
                    return Err(ScenarioError::InvalidValue("too many chains".into()));
                }
                candidate.object_id = self.allocate_object_id()?;
                self.chains.push(candidate);
            } else {
                let current = self.chains.iter_mut().find(|c| c.name == name).ok_or_else(|| ScenarioError::InvalidValue("unknown chain".into()))?;
                current.definition = candidate.definition;
            }
            Ok(())
        })()
        .and_then(|()| self.chains.iter().find(|c| c.name == name).ok_or_else(|| ScenarioError::Corrupt("missing chain".into())));
        function_result(
            "scenario::Scenario::set_chain",
            || json!({"input":{"create":create,"connections":count,"name_bytes":name.len()},"output":{"object_id":result.as_ref().ok().map(|c|c.object_id)},"error":result.is_err()}),
        );
        result
    }

    pub(super) fn restore_chains(&mut self, chains: Vec<Chain>) -> Result<(), ScenarioError> {
        let count = chains.len();
        let result = (|| {
            if count == 0 {
                return Ok(());
            }
            if count > MAX_CHAINS || self.total_objects().saturating_add(count) > super::MAX_OBJECTS {
                return Err(ScenarioError::InvalidValue("chains exceed project limits".into()));
            }
            let mut ids = HashSet::new();
            let mut names = HashSet::new();
            for obj in self.objects() {
                ids.insert(obj.id());
                names.insert(obj.name());
            }
            for chain in &chains {
                if chain.object_id == 0 || chain.object_id > self.last_object_id || !ids.insert(chain.object_id) || !names.insert(chain.name.as_str())
                {
                    return Err(ScenarioError::Corrupt("duplicate or invalid chain identity".into()));
                }
                chain.timeline()?.validate(self)?;
            }
            self.chains = chains;
            Ok(())
        })();
        function_result(
            "scenario::Scenario::restore_chains",
            || json!({"input":{"chains":count,"last_object_id":self.last_object_id},"output":{"restored":self.chains.len()},"error":result.is_err()}),
        );
        result
    }
}
