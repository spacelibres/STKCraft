//! Deterministic, offline search over the knowledge pack.
//!
//! Exact id first, then id prefix, then id substring, then title substring. Results are ordered by
//! rank, kind and id only, so the same pack and query always give the same order.

use serde::{Deserialize, Serialize};

use crate::model::KnowledgePack;

/// Hard cap on one search response (docs/knowledge-and-skills.md).
pub const MAX_SEARCH_LIMIT: usize = 50;
/// Limit used when the caller passes 0.
pub const DEFAULT_SEARCH_LIMIT: usize = 20;

/// What a hit refers to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchKind {
    Command,
    Object,
    Skill,
    Formula,
    Doc,
}

/// One search hit: enough for a UI row or an AI citation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub kind: SearchKind,
    pub id: String,
    pub title: String,
}

/// Bounded search response.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResults {
    pub knowledge_version: u32,
    pub query: String,
    pub total: usize,
    pub truncated: bool,
    pub hits: Vec<SearchHit>,
}

impl KnowledgePack {
    /// Search commands, objects, skills, formulas and docs. Case-insensitive; empty query = no hits.
    pub fn search(&self, query: &str, limit: usize) -> SearchResults {
        stkcraft_trace::function(
            "knowledge::search",
            || serde_json::json!({"query_redacted":true,"limit":limit,"knowledge_version":self.version}),
            || {
                let query = query.trim().to_string();
                let needle = query.to_lowercase();
                if needle.is_empty() {
                    return SearchResults { knowledge_version: self.version, query, total: 0, truncated: false, hits: Vec::new() };
                }
                let limit = if limit == 0 { DEFAULT_SEARCH_LIMIT } else { limit.min(MAX_SEARCH_LIMIT) };
                let mut matches: Vec<(u8, SearchKind, String, String)> = Vec::new();
                for command in &self.commands {
                    if let Some(rank) = rank(&command.id, &command.label, &needle) {
                        matches.push((rank, SearchKind::Command, command.id.clone(), command.label.clone()));
                    }
                }
                for object in &self.objects {
                    if let Some(rank) = rank(&object.object_type, &object.display_name, &needle) {
                        matches.push((rank, SearchKind::Object, object.object_type.clone(), object.display_name.clone()));
                    }
                }
                for skill in &self.skills {
                    if let Some(rank) = rank(&skill.id, &skill.display_name, &needle) {
                        matches.push((rank, SearchKind::Skill, skill.id.clone(), skill.display_name.clone()));
                    }
                }
                for formula in &self.formulas {
                    if let Some(rank) = rank(&formula.id, &formula.name, &needle) {
                        matches.push((rank, SearchKind::Formula, formula.id.clone(), formula.name.clone()));
                    }
                }
                for doc in &self.docs {
                    if let Some(rank) = rank(&doc.path, &doc.title, &needle) {
                        matches.push((rank, SearchKind::Doc, doc.path.clone(), doc.title.clone()));
                    }
                }
                matches.sort_by(|left, right| left.0.cmp(&right.0).then(left.1.cmp(&right.1)).then(left.2.cmp(&right.2)));
                let total = matches.len();
                let truncated = total > limit;
                let hits = matches.into_iter().take(limit).map(|(_, kind, id, title)| SearchHit { kind, id, title }).collect();
                SearchResults { knowledge_version: self.version, query, total, truncated, hits }
            },
            |value| serde_json::json!({"total":value.total,"truncated":value.truncated,"returned":value.hits.len(),"content_redacted":true}),
        )
    }
}

/// Rank an entry: 0 exact id, 1 id prefix, 2 id substring, 3 title substring.
fn rank(id: &str, title: &str, needle: &str) -> Option<u8> {
    stkcraft_trace::function(
        "knowledge::rank",
        || serde_json::json!({"inputs_redacted":true}),
        || {
            let id_lower = id.to_lowercase();
            if id_lower == needle {
                return Some(0);
            }
            if id_lower.starts_with(needle) {
                return Some(1);
            }
            if id_lower.contains(needle) {
                return Some(2);
            }
            if title.to_lowercase().contains(needle) {
                return Some(3);
            }
            None
        },
        |value| serde_json::json!({"rank":value}),
    )
}
