//! Native test adapter for older ISS evidence. Preserve each fixture and
//! its independent pin. Only a full current engine solve may reach publish().
use serde_json::{Value, json};
use std::sync::OnceLock;
use stkcraft_engine::{ProjectOems, ProjectSources};
use timeline_inputs::{location, project};

#[path = "../../../../tests/support/timeline_inputs.rs"]
mod timeline_inputs;
#[path = "../../../../tests/support/timeline_order.rs"]
mod timeline_order;

// Cache just the five verified parent solves in this test process. The
// child requests below still go through the full solver for every operand.
pub(super) fn base(tag: &str) -> (Value, Vec<u8>) {
    static PARENTS: [OnceLock<Value>; 5] = [const { OnceLock::new() }; 5];
    let (slot, (_, pin)) = BASES.iter().enumerate().find(|(_, (name, _))| *name == tag).unwrap();
    let result = PARENTS[slot].get_or_init(|| {
        let bytes =
            timeline_inputs::fixture("STKCRAFT_P2AY_DIR", &format!("{tag}.json"), stkcraft_compute_api::MAX_RESPONSE_BYTES as u64, pin).unwrap();
        // A parent is never a projection of itself.
        let archive: Value = serde_json::from_slice(&bytes).unwrap();
        let report = &archive["intervalReport"];
        assert!(report.get("difference").is_none() && report.get("fixedTimeOffset").is_none());
        assert_eq!(project_name(&archive), tag);
        recompute(&archive, tag)
    });
    (result.clone(), serde_json::to_vec(result).unwrap())
}

const BASES: [(&str, &str); 5] = [
    ("clip", "f23b60eb14991b86b7cf5c545961eb19d750acded4884b8b3f4004e41c5faa18"),
    ("plain", "86a0b6274d854296b9d92bf4ad3651e05024a9f3e3ab2bc369216ae970523af1"),
    ("first", "7a89c842dfb64ca1696d1da9f6ea6466277c0392e1fa9eb591421f1168b6e461"),
    ("europe", "715bbfd1b712caefa66d0504900d2eded2df0850e324bd60c8e382cf175f5813"),
    ("cio", "7f08a9c7ab4548cf5d98a91bdf4cd10e0336aabd548ae8ffe4ff277be42a5c08"),
];

fn project_name(archive: &Value) -> &'static str {
    let report = &archive["intervalReport"];
    match archive["view"]["name"].as_str() {
        Some("ISS · ILRS") => "cio",
        Some("Europe") if report["startMinutes"].as_f64() == Some(818.) => {
            if report.get("coincidence").is_none() {
                "plain"
            } else {
                "clip"
            }
        }
        Some("Europe") if report["stopMinutes"].as_f64() == Some(60.) => "first",
        _ => "europe",
    }
}

fn request(archive: &Value) -> Value {
    let report = &archive["intervalReport"];
    let mut args = json!({"name":archive["view"]["name"]});
    if report.get("coincidence").is_some() {
        args["anchorId"] = json!(1);
        args["minimumObjects"] = json!(2);
    }
    for (field, key) in [("transitions", "includeTransitions"), ("intervalExtrema", "includeIntervalExtrema"), ("gapExtrema", "includeGapExtrema")] {
        if report.get(field).is_some() {
            args[key] = json!(true);
        }
    }
    for (field, keys) in [
        ("durationSelection", ["minimumDurationNs", "maximumDurationNs"]),
        ("ordinalSelection", ["firstIntervals", "lastIntervals"]),
        ("gapGrouping", ["keepGapsAtLeastNs", "keepGapsAtMostNs"]),
    ] {
        for key in keys {
            if let Some(v) = report[field].get(key) {
                args[key] = v.clone();
            }
        }
    }
    args
}

// The order of two MATM filters can reverse when evidence changes. Resolve
// every historical operand by its original track, never by the old number.
pub(super) fn source(archive: &Value, current: &Value, number: usize) -> usize {
    assert_eq!(archive["view"], current["view"]);
    let old = timeline_order::source_order(archive).unwrap();
    let new = timeline_order::source_order(current).unwrap();
    let track = old[number - 1];
    new.iter().position(|&t| t == track).unwrap() + 1
}

pub(crate) fn solve(bytes: &[u8]) -> (Value, Vec<u8>) {
    assert!(bytes.len() <= stkcraft_compute_api::MAX_RESPONSE_BYTES);
    let archive: Value = serde_json::from_slice(bytes).unwrap();
    let tag = project_name(&archive);
    let result = recompute(&archive, tag);
    let encoded = serde_json::to_vec(&result).unwrap();
    (result, encoded)
}

fn recompute(archive: &Value, tag: &str) -> Value {
    let (page, req) = super::duration::setup(tag, archive);
    assert!(crate::timeline::Timeline::parse(archive, &archive["view"], &page.scene, &req.expected, (tag != "plain").then_some(2)).is_none());
    let oem = location("STKCRAFT_ISS_OEM_XML").unwrap();
    let daily = location("STKCRAFT_IERS_A").unwrap();
    let cio = (tag == "cio").then(|| location("STKCRAFT_CIO_DIR").unwrap());
    let mut engine = ProjectSources { oems: ProjectOems::Single(&oem), eop: Some(&daily), gm_pcks: &[], cio_directory: cio.as_deref() }
        .open(project(tag).unwrap())
        .unwrap();
    let mut args = request(archive);
    let r = &archive["intervalReport"];
    if r.get("difference").is_some() || r.get("fixedTimeOffset").is_some() {
        let (parent, _) = base(tag);
        let pin = &parent["intervalReport"]["sourceSetSha256"];
        assert_ne!(pin, &r["sourceSetSha256"]);
        args["expectedSourceSetSha256"] = pin.clone();
        for (field, key) in [("difference", "leftSource"), ("difference", "rightSource"), ("fixedTimeOffset", "offsetSource")] {
            if let Some(n) = r[field].get(key) {
                args[key] = json!(source(archive, &parent, usize::try_from(n.as_u64().unwrap()).unwrap()));
            }
        }
        if let Some(offset) = r["fixedTimeOffset"].get("timeOffsetNs") {
            args["timeOffsetNs"] = offset.clone();
        }
    }
    let current = engine.execute("timeline.compute", &args).unwrap();
    assert!(timeline_order::same_results(archive, &current), "the new {tag} solve differs from the historical record");
    current
}
