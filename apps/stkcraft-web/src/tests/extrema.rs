//! Compare pinned P2bw and P2bx archives before checking the fresh download bytes.
use super::*;
use crate::timeline::Kind;
use stkcraft_compute_api::timeline::durations::{IntervalEnd, IntervalLimit};

#[test]
#[ignore = "requires pinned P2bx Europe engine and MCP reply"]
fn gap_extrema_reject_unrequested_and_rehashed_edges() {
    let bytes = std::fs::read(std::path::PathBuf::from(std::env::var_os("STKCRAFT_P2BX_DIR").unwrap()).join("europe.json")).unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(&bytes)), "6c2c9bcbeed93296f3b33069770fd88887625405aaa43c7acad5a07a54762373");
    let (mut data, bytes) = replay::solve(&bytes);
    let (mut view, mut req) = duration::setup("europe", &data);
    req.params["includeIntervalExtrema"] = json!(true);
    assert!(view.publish(&req, data.clone(), None, false).is_err());
    req.params["includeGapExtrema"] = json!(true);
    let schema = json!({"properties":{"includeTransitions":{"type":"boolean"},"includeIntervalExtrema":{"type":"boolean"},"includeGapExtrema":{"type":"boolean"}}});
    assert_eq!(view.compute_params(&schema, None).unwrap(), req.params);
    view.publish(&req, data.clone(), None, false).unwrap();
    let m = view.model.as_mut().unwrap();
    assert!(m.gap_summary(usize::MAX).is_none());
    m.selected = m.tracks.len() + m.derived.iter().position(|d| d.kind == Kind::Any).unwrap();
    assert!(m.project_duration(None, IntervalLimit::new(IntervalEnd::First, 1), None));
    assert_eq!(m.gap_summary(m.selected).unwrap().count, 6);
    let html = view.detail();
    assert!(html.contains("最长间隙 #1–2 · 5143532409668") && html.contains("最短间隙 #5–6 · 5032191467286"));
    let mut missing = data.clone();
    missing["intervalReport"].as_object_mut().unwrap().remove("gapExtrema");
    assert!(view.publish(&req, missing, None, false).is_err());
    data["intervalReport"]["gapExtrema"]["any"]["longest"]["after"] = json!(3);
    assert!(view.publish(&req, data.clone(), None, false).is_err());
    assert!(view.bytes == bytes && view.download_name().is_some());
    view.bytes = serde_json::to_vec(&data).unwrap();
    view.digest = format!("{:x}", Sha256::digest(&view.bytes));
    assert!(view.download_name().is_none());
}

#[test]
#[ignore = "requires five pinned P2bw engine and MCP replies"]
fn extrema_full_lanes_and_atomic_downloads() {
    use std::path::PathBuf;
    for (tag, hash) in [
        ("clip", "9fb9064e37ef36f6ac2dd78d673af8396b8aebc33026d2f2ce243df7136ab78e"),
        ("plain", "1de51f1229bbaac12709ba9cb088fdc4fff785f55d0718512fa4be5438b8ca0b"),
        ("first", "31b5c7b900a5603d84f599c23ee7b03f828dae9b3e4c9e47550ba7ed7a834e30"),
        ("europe", "44c24069821a567e2df9434bdf90e08148b6357c0bf6a1a52437fd578a8103da"),
        ("cio", "7caa7df62c0e560aa37fa99148d614b06a014d17816e426cca298ce33ae9517b"),
    ] {
        let raw = std::fs::read(PathBuf::from(std::env::var_os("STKCRAFT_P2BW_DIR").unwrap()).join(format!("{tag}.json"))).unwrap();
        assert_eq!(format!("{:x}", Sha256::digest(&raw)), hash);
        let (data, raw) = replay::solve(&raw);
        let (mut v, mut req) = duration::setup(tag, &data);
        let schema = json!({"properties":{"includeTransitions":{"type":"boolean"},"includeIntervalExtrema":{"type":"boolean"}}});
        assert!(v.publish(&req, data.clone(), None, false).is_err());
        req.params["includeIntervalExtrema"] = json!(true);
        assert_eq!(v.compute_params(&schema, None).unwrap(), req.params);
        v.publish(&req, data.clone(), None, false).unwrap();
        assert!(v.bytes == raw);
        let name = v.download_name().unwrap();
        if tag == "europe" {
            let bytes = std::fs::read(PathBuf::from(std::env::var_os("STKCRAFT_P2BW_DIR").unwrap()).join("joined.json")).unwrap();
            let pin = "5675ea835d0cbad49df336b85dd1fa9f66997055fda4b54d8a051ad77ef43e28";
            assert_eq!(format!("{:x}", Sha256::digest(&bytes)), pin);
            let (mut combined, bytes) = replay::solve(&bytes);
            let pin = format!("{:x}", Sha256::digest(&bytes));
            let (mut both, mut r) = duration::setup(tag, &combined);
            r.params.as_object_mut().unwrap().extend(
                json!({
                    "includeIntervalExtrema":true,"leftSource":1,"rightSource":2,"minimumDurationNs":"1","lastIntervals":2,
                    "keepGapsAtLeastNs":"5143532409668","offsetSource":2,"timeOffsetNs":"-1",
                    "expectedSourceSetSha256":data["intervalReport"]["sourceSetSha256"]
                })
                .as_object()
                .unwrap()
                .clone(),
            );
            both.publish(&r, combined.clone(), None, false).unwrap();
            assert!(both.bytes == bytes);
            let model = both.model.as_ref().unwrap();
            for i in 0..model.tracks.len() + model.derived.len() {
                assert_eq!(model.interval_summary(i).unwrap().count, model.series(i).unwrap().1);
            }
            combined["intervalReport"]["intervalExtrema"]["any"]["longest"] = Value::Null;
            assert!(both.publish(&r, combined, None, false).is_err());
            assert_eq!(both.download_name(), Some(format!("timeline-{pin}.json")));
        }
        let m = v.model.as_mut().unwrap();
        assert!(m.interval_summary(usize::MAX).is_none());
        for i in 0..m.tracks.len() + m.derived.len() {
            let s = m.interval_summary(i).unwrap();
            assert_eq!(s.total_ns, m.series(i).unwrap().2);
            assert_eq!(s.count, m.windows(i).unwrap().len());
        }
        if tag == "europe" {
            m.selected = m.tracks.len() + m.derived.iter().position(|s| s.kind == Kind::Any).unwrap();
            assert!(m.project_duration(None, IntervalLimit::new(IntervalEnd::First, 1), None));
            assert_eq!(m.windows(m.selected).unwrap().len(), 1);
            let html = v.detail();
            for text in ["完整列表 · 7", "35310123596191", "30562013854981", "最长 #5", "最短 #7", "434981689453"] {
                assert!(html.contains(text), "{text}");
            }
        }
        let mut altered = data.clone();
        let index = &mut altered["intervalReport"]["intervalExtrema"];
        index["any"]["shortest"] = index["gaps"]["shortest"].take();
        index.as_object_mut().unwrap().remove("contextSha256");
        index.sort_all_objects();
        index["contextSha256"] = json!(format!("{:x}", Sha256::digest(serde_json::to_vec(index).unwrap())));
        assert!(v.publish(&req, altered.clone(), None, false).is_err());
        let mut missing = data;
        missing["intervalReport"].as_object_mut().unwrap().remove("intervalExtrema");
        assert!(v.publish(&req, missing, None, false).is_err());
        assert!(v.bytes == raw);
        assert_eq!(v.download_name().unwrap(), name);
        v.bytes = serde_json::to_vec(&altered).unwrap();
        v.digest = format!("{:x}", Sha256::digest(&v.bytes));
        assert!(v.download_name().is_none());
    }
}
