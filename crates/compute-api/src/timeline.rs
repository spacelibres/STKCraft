//! Shared wire identities. No event search or report generation runs here.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

#[cfg(feature = "access-evidence")]
pub mod durations;
#[cfg(feature = "access-evidence")]
pub mod evidence;
#[cfg(feature = "access-evidence")]
pub mod groups;
#[cfg(feature = "access-evidence")]
pub mod transitions;

/// Offline evidence for inclusive selection on an ordered list of widths.
/// These digests do not establish event completeness or Rust refinement.
pub const DURATION_THEOREM: &str = "Stkcraft.duration_selection";
pub const DURATION_PROOF_SHA256: &str = "7c295c1d5bcd93b7905165dd1d7d02b09e583aad885857c22de645e830e5f7ae";
pub const DURATION_RUST_SHA256: &str = "1c77f4210061a0cb428d8ba093d713f07ce333c416155195843a0a3242ec8a41";

/// These scoped results compose the duration and partition models.
pub const ORDINAL_PARTITION_THEOREM: &str = "Stkcraft.ordinal_partition";
pub const ORDINAL_THEOREM: &str = "Stkcraft.ordinal_selection";
pub const ORDINAL_PROOF_SHA256: &str = "c36ba1497354a3824a4da2ca9c552e1175e2d560491920340c7dc1e34d4998e5";
pub const ORDINAL_RUST_SHA256: &str = "371ecfde4c8aae49694a3690b7a63a1e49a2be2592caecb8f8f6952c3edbc7de";

/// Auxiliary grouping evidence. Pins bind reviewed sources, not a proof
/// of compiler correspondence or of the completeness of access events.
pub const GAP_GROUP_THEOREM: &str = "Stkcraft.gap_groups";
pub const GAP_GROUP_PROOF_SHA256: &str = "bbd73d0c3a6e8d3ef7b1eb8a1fe5d06ffa2c97fea7f71500d4deda465a25eae5";
pub const GAP_GROUP_RUST_SHA256: &str = "417205226de64dba395b6e65d7dac82495112778b9979a1388fed2b31b2ad11c";

/// Pointwise half-open source differences. The archived instance and
/// full Rust correspondence are separate verification obligations.
pub const PAIR_THEOREM: &str = "Stkcraft.pair_difference";
pub const PAIR_PROOF_SHA256: &str = "41d6c92b77eac54379c63be8f3de024d3f11b3c7ed15d07b0fe2a7ce2687f7a8";
pub const PAIR_RUST_SHA256: &str = "200eebd4fb08a979c295c9f7a10b60383e9e682808ea210c6675fccf0283a358";

/// Integer translation and intersection with the original analysis domain.
/// A proof of these relations gives no visibility at the scheduled times.
pub const OFFSET_THEOREM: &str = "Stkcraft.fixed_time_offset";
pub const OFFSET_PROOF_SHA256: &str = "136b74e4f9d38bc668c75b1b61de42452c58055e4c2da5cf73d719bda3894425";
pub const OFFSET_RUST_SHA256: &str = "136befe943f5125e8f34b8dd8b5ac95b06e62867d07436de2d84970779ace53a";

/// First maximum and minimum plus coverage and interior gaps of a
/// positive, ordered interval list. No event search or Rust refinement.
pub const EXTREMA_THEOREM: &str = "Stkcraft.interval_extrema";
pub const EXTREMA_PROOF_SHA256: &str = "2cfd6432f6e61689dd472be58e6be3155081d8f12b8530fcde377bec70586945";
pub const EXTREMA_RUST_SHA256: &str = "e5b4a9689cefc8a8e76e71c18e50d70db3c4770383063ac1461133ec4b7ea5d5";

/// Strictly positive gaps between adjacent complete rows. The model
/// imports the separate, pinned interval extrema definitions.
pub const GAP_EXTREMA_THEOREM: &str = "Stkcraft.gap_extrema";
pub const GAP_EXTREMA_PROOF_SHA256: &str = "c2320efded4a4f9f8640a092a41a00d0247c9364f6d54a7fed6af3b85e767f62";
pub const GAP_EXTREMA_RUST_SHA256: &str = "9ff37a6339d3db708316854d915acb3cfa6cfe6ca3f31741975e292b9cff512d";

pub const INTERVAL_ALGORITHM: &str = "interval-set-tai-v2";
pub const COINCIDENCE_ALGORITHM: &str = "distinct-counterparts-tai-v2";

/// Length-prefix the algorithm and the canonical JSON independently.
/// Eight directed source identities plus timing metadata fit within 8 KiB.
/// This is a consistency check, not an authentication mechanism.
pub fn report_digest(identity: &[u8], coincidence: bool) -> Option<String> {
    let algorithm = if coincidence { COINCIDENCE_ALGORITHM } else { INTERVAL_ALGORITHM };
    let digest = (1..=8192).contains(&identity.len()).then(|| {
        let mut hash = Sha256::new();
        for field in [algorithm.as_bytes(), identity] {
            hash.update((field.len() as u64).to_le_bytes());
            hash.update(field);
        }
        format!("{:x}", hash.finalize())
    });
    stkcraft_trace::function_result("compute_api::timeline::report_digest", || {
        json!({
            "input":{"algorithm":algorithm,"identity_bytes":identity.len()},
            "output":{"sha256":digest},"error":digest.is_none()
        })
    });
    digest
}

pub const BRACKET_MODEL: &str = "access-bracket-tai-v1";

/// Commit to all solve fields including the witnesses, except the digest
/// itself. The public interval adapter can receive arbitrary JSON. Bound
/// depth and total work before serializing borrowed fields into the hash.
pub fn access_digest(context: &Value) -> Option<String> {
    let result = (|| {
        let mut pending = vec![(context, 0u8)];
        // Up to 10,000 windows with 64 failed constraints on each edge.
        let mut remaining = 3_000_000usize;
        let mut bytes = 32 * 1024 * 1024usize;
        while let Some((value, depth)) = pending.pop() {
            if depth > 24 {
                return None;
            }
            remaining = remaining.checked_sub(1)?;
            match value {
                Value::Array(items) => {
                    if items.len() > 10_000 {
                        return None;
                    }
                    pending.extend(items.iter().map(|v| (v, depth + 1)));
                }
                Value::Object(map) => {
                    if map.len() > 128 {
                        return None;
                    }
                    for (key, item) in map {
                        bytes = bytes.checked_sub(key.len())?;
                        pending.push((item, depth + 1));
                    }
                }
                Value::String(s) => bytes = bytes.checked_sub(s.len())?,
                _ => {}
            }
        }
        let state = context.as_object()?.iter().filter(|(key, _)| key.as_str() != "access").collect::<std::collections::BTreeMap<_, _>>();
        let access = context
            .get("access")?
            .as_object()?
            .iter()
            .filter(|(key, _)| key.as_str() != "contextSha256")
            .collect::<std::collections::BTreeMap<_, _>>();
        let mut hash = Sha256::new();
        serde_json::to_writer(&mut hash, &(state, access)).ok()?;
        Some(format!("{:x}", hash.finalize()))
    })();
    stkcraft_trace::function_result("compute_api::timeline::access_digest", || {
        json!({"input":{"events":context.pointer("/access/events").and_then(Value::as_array).map(Vec::len),"model":BRACKET_MODEL},
        "output":{"context_sha256":result},"error":result.is_none().then_some("invalid_access_context")})
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_identifiers_separate_query_and_source_scopes() {
        let source = report_digest(b"[]", false);
        assert!(source.is_some());
        assert_ne!(source, report_digest(b"[]", true));
        assert!(report_digest(&[], false).is_none());
        assert!(report_digest(&[0; 8193], true).is_none());
        assert!(access_digest(&Value::Null).is_none());
        let mut v = json!({"access":{"events":[]}});
        let original = access_digest(&v);
        assert!(original.is_some());
        v["access"]["contextSha256"] = json!(original);
        assert_eq!(original, access_digest(&v));
        v["access"]["events"] = Value::Null;
        assert_ne!(original, access_digest(&v));
    }
}
