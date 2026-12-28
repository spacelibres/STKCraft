use super::*;
use stkcraft_compute_api::timeline::durations::checked_durations;

#[test]
fn checker_and_proof_match_the_pins() {
    let root = crate::repo_root();
    check_binding(&root).unwrap();
    assert!(check_binding(&root.join("crates")).is_err());
}

#[test]
#[ignore = "requires P2az projects, XML OEM, IERS A and the original P2ay Europe archive"]
fn replay_partition_with_real_gaps_and_reject_shifted_or_truncated_inputs() {
    let replay = crate::proofs::archives::solve(crate::proofs::archives::Case::Europe).unwrap();
    let pin = replay.digest;
    let path = &replay.path;
    let args = [path.to_str().unwrap().to_owned(), pin.to_owned()];
    let out = timeline::requests(&args, timeline::Scope::Partition, None).unwrap();
    assert_eq!(out[0].output["rows"], 15);
    assert_eq!(out[0].output["coverageNs"], "4748109741210");
    assert_eq!(out[0].theorem, format!("Stkcraft.partition_{pin}"));
    assert!(!out[0].lean.contains("Europe"));
    assert!(out[0].lean.contains("∀ t : ℤ"));
    assert!(timeline::requests(&[args.clone(), args].concat(), timeline::Scope::Partition, None).is_err());
    let bytes = fs::read(path).unwrap();
    let mut a = checked_durations(&bytes, pin).unwrap();
    let row = a.series.iter_mut().find(|s| s.label == "any").unwrap().spans.first_mut().unwrap();
    row.start_ns -= 1;
    row.stop_ns -= 1;
    assert!(proposal(a).is_err());
    let mut a = checked_durations(&bytes, pin).unwrap();
    a.result_sha256.push_str("\n#exit");
    assert!(proposal(a).is_err());
    let mut a = checked_durations(&bytes, pin).unwrap();
    let runs = &mut a.series.iter_mut().find(|s| s.label == "gaps").unwrap().spans;
    runs.resize_with(MAX_RUNS + 1, || Span { start_ns: 0, stop_ns: 0, width_ns: 0 });
    assert!(proposal(a).err().unwrap().to_string().contains("128 merged rows"));
}
