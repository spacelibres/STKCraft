//! Synthetic OEM messages written for these tests; no standard example is copied.

use super::*;
use crate::ccsds::parse_oem;
use std::sync::{Arc, Mutex};
use stkcraft_time::TimeSpan;
use stkcraft_trace::{Sink, Value};

const HEADER: &str = "CCSDS_OEM_VERS = 3.0\nCREATION_DATE = 2026-01-01T00:00:00\nORIGINATOR = SYNTHETIC\n";
const MICROS: i64 = 1_000_000;

fn stamp(micros: i64) -> String {
    let seconds = micros.div_euclid(MICROS);
    let fraction = micros.rem_euclid(MICROS);
    format!("2026-01-01T{:02}:{:02}:{:02}.{fraction:06}", seconds / 3600, (seconds / 60) % 60, seconds % 60)
}

fn at(micros: i64) -> Epoch {
    parse_ascii_time(&stamp(micros), TimeSystem::Utc).unwrap()
}

fn nudge(epoch: Epoch, nanoseconds: i128) -> Epoch {
    epoch.checked_add(TimeSpan::from_nanoseconds(nanoseconds)).unwrap()
}

fn meta(frame: &str, start: i64, stop: i64, interpolation: &str) -> String {
    format!(
        "OBJECT_NAME = SECRET-SAT\nOBJECT_ID = 2026-999Z\nCENTER_NAME = EARTH\nREF_FRAME = {frame}\nTIME_SYSTEM = UTC\nSTART_TIME = {}\nSTOP_TIME = {}\n{interpolation}",
        stamp(start),
        stamp(stop)
    )
}

fn lagrange_meta(degree: u32) -> String {
    format!("INTERPOLATION = LAGRANGE\nINTERPOLATION_DEGREE = {degree}\n")
}

fn hermite_meta(degree: u32) -> String {
    format!("INTERPOLATION = HERMITE\nINTERPOLATION_DEGREE = {degree}\n")
}

const LINEAR: &str = "INTERPOLATION = LINEAR\nINTERPOLATION_DEGREE = 1\n";

fn data_line(micros: i64, state: [f64; 6]) -> String {
    let [x, y, z, vx, vy, vz] = state;
    format!("{} {x} {y} {z} {vx} {vy} {vz}", stamp(micros))
}

fn sampled(times: &[i64], f: impl Fn(f64) -> [f64; 6]) -> Vec<String> {
    times.iter().map(|&micros| data_line(micros, f(micros as f64 / 1e6))).collect()
}

fn message(segments: &[(String, Vec<String>)]) -> String {
    let mut text = HEADER.to_string();
    for (meta, lines) in segments {
        text.push_str("META_START\n");
        text.push_str(meta);
        text.push_str("META_STOP\n");
        for line in lines {
            text.push_str(line);
            text.push('\n');
        }
    }
    text
}

fn ephemeris(text: &str) -> Result<OemEphemeris, OemError> {
    oem_ephemeris(&parse_oem(text).unwrap())
}

fn split(state: [f64; 6]) -> ([f64; 3], [f64; 3]) {
    let [x, y, z, vx, vy, vz] = state;
    ([x, y, z], [vx, vy, vz])
}

fn assert_close(actual: [f64; 3], expected: [f64; 3], tolerance: f64, what: &str) {
    for (a, e) in actual.iter().zip(expected) {
        assert!((a - e).abs() <= tolerance, "{what}: {actual:?} vs {expected:?} (tolerance {tolerance})");
    }
}

fn cubic(t: f64) -> [f64; 6] {
    let axis = |a: f64, b: f64, c: f64, d: f64| (a + t * (b + t * (c + t * d)), b + t * (2.0 * c + 3.0 * d * t));
    let (x, vx) = axis(7000.0, 1.5, 0.01, -2.0e-4);
    let (y, vy) = axis(-300.0, 7.5, -0.02, 1.0e-4);
    let (z, vz) = axis(15.0, 0.25, 0.003, 5.0e-5);
    [x, y, z, vx, vy, vz]
}

fn circular(t: f64) -> [f64; 6] {
    let r = 7000.0_f64;
    let n = (398600.4418_f64 / (r * r * r)).sqrt();
    let (s, c) = (n * t).sin_cos();
    [r * c, r * s, 0.0, -r * n * s, r * n * c, 0.0]
}

fn ramp(t: f64) -> [f64; 6] {
    [7000.0 + t, -2.0 * t, 5.0, 1.0, -2.0, 0.0]
}

const UNEVEN: [i64; 8] = [0, 7_000_000, 15_500_000, 30_000_000, 41_250_000, 60_000_000, 66_000_000, 80_000_000];

fn steps(from_s: i64, to_s: i64, step_s: i64) -> Vec<i64> {
    (from_s..=to_s).step_by(usize::try_from(step_s).unwrap()).map(|seconds| seconds * MICROS).collect()
}

#[test]
fn lagrange_and_hermite_reproduce_a_cubic_on_unequal_epochs() {
    for interpolation in [lagrange_meta(3), hermite_meta(3)] {
        let text = message(&[(meta("ICRF", 0, 80 * MICROS, &interpolation), sampled(&UNEVEN, cubic))]);
        let ephemeris = ephemeris(&text).unwrap();
        for request in [0, 3_250_000, 33_500_000, 63_000_000, 80_000_000] {
            let state = ephemeris.state_at(at(request)).unwrap();
            let (position, velocity) = split(cubic(request as f64 / 1e6));
            assert_close(state.position_km, position, 1e-8, &format!("{interpolation} position at {request}"));
            assert_close(state.velocity_kms, velocity, 1e-10, &format!("{interpolation} velocity at {request}"));
            assert_eq!(state.center, BodyId::Earth);
        }
    }
}

#[test]
fn degree_seven_follows_a_circular_orbit_sampled_every_minute() {
    let times = steps(0, 1200, 60);
    for (interpolation, points) in [(lagrange_meta(7), 8), (hermite_meta(7), 4)] {
        let text = message(&[(meta("ICRF", 0, 1200 * MICROS, &interpolation), sampled(&times, circular))]);
        let ephemeris = ephemeris(&text).unwrap();
        assert_eq!(ephemeris.segments[0].points, points);
        for request in [15 * MICROS, 630 * MICROS + 250_000, 1185 * MICROS] {
            let state = ephemeris.state_at(at(request)).unwrap();
            let (position, velocity) = split(circular(request as f64 / 1e6));
            assert_close(state.position_km, position, 1e-6, &format!("{interpolation} position"));
            assert_close(state.velocity_kms, velocity, 1e-9, &format!("{interpolation} velocity"));
            assert_eq!(state.window_size, points);
        }
    }
}

#[test]
fn exact_nodes_keep_all_converted_bits_including_hermite_derivatives() {
    for interpolation in [hermite_meta(7), lagrange_meta(7), LINEAR.to_owned()] {
        for frame in ["ICRF", "EME2000"] {
            let text = message(&[(meta(frame, 0, 80 * MICROS, &interpolation), sampled(&UNEVEN, circular))]);
            let checked = ephemeris(&text).unwrap();
            let segment = &checked.segments[0];
            for (epoch, converted) in segment.epochs.iter().zip(&segment.states_icrf) {
                let state = checked.state_at(*epoch).unwrap();
                let (position, velocity) = split(*converted);
                assert_eq!(state.position_km.map(f64::to_bits), position.map(f64::to_bits));
                assert_eq!(state.velocity_kms.map(f64::to_bits), velocity.map(f64::to_bits));
            }
        }
    }
}

#[test]
fn absent_interpolation_keeps_only_exact_tai_samples() {
    let text = message(&[(meta("EME2000", 0, 80 * MICROS, ""), sampled(&UNEVEN, cubic))]);
    for version in ["2.0", "3.0"] {
        let checked = ephemeris(&text.replacen("3.0", version, 1)).unwrap();
        let segment = &checked.segments[0];
        assert!(!segment.user_selected);
        assert_eq!((segment.method.as_str(), segment.degree, segment.points), ("SAMPLES_ONLY", 0, 1));
        for (index, epoch) in segment.epochs.iter().enumerate() {
            let state = checked.state_at(*epoch).unwrap();
            assert_eq!((state.window_start, state.window_size), (index, 1));
            assert_eq!((state.position_km, state.velocity_kms), split(segment.states_icrf[index]));
        }
        for off_node in [nudge(at(0), 1), at(5 * MICROS), nudge(at(80 * MICROS), -1)] {
            let error = checked.state_at(off_node).unwrap_err();
            assert_eq!((error.class(), error.segment, error.field), ("missing_interpolation", Some(0), Some("INTERPOLATION")));
        }
    }
}

#[test]
fn user_selection_only_applies_to_segments_without_either_keyword() {
    let text = message(&[
        (meta("ICRF", 0, 80 * MICROS, ""), sampled(&UNEVEN, cubic)),
        (meta("ICRF", 80 * MICROS, 90 * MICROS, LINEAR), sampled(&steps(80, 90, 10), ramp)),
    ]);
    let oem = parse_oem(&text).unwrap();
    for (method, degree, points) in [(OemInterpolation::Hermite, 3, 2), (OemInterpolation::Lagrange, 3, 4), (OemInterpolation::Linear, 1, 2)] {
        let checked = oem_ephemeris_with_policy(&oem, Some((method, degree))).unwrap();
        let first = &checked.segments[0];
        assert_eq!((first.method, first.degree, first.points, first.user_selected), (method, degree, points, true));
        let second = &checked.segments[1];
        assert_eq!((second.method, second.degree, second.points, second.user_selected), (OemInterpolation::Linear, 1, 2, false));
        assert_eq!(checked.state_at(at(80 * MICROS)).unwrap().position_km, split(ramp(80.0)).0);
        let state = checked.state_at(at(3_500_000)).unwrap();
        let (position, velocity) = if method == OemInterpolation::Linear {
            let a = cubic(0.0);
            let b = cubic(7.0);
            split(std::array::from_fn(|i| 0.5 * (a[i] + b[i])))
        } else {
            split(cubic(3.5))
        };
        assert_close(state.position_km, position, 1e-8, "selected position");
        assert_close(state.velocity_kms, velocity, 1e-10, "selected velocity");
    }
    assert_eq!(oem_ephemeris(&oem).unwrap().segments[0].method, OemInterpolation::SamplesOnly);
    assert_eq!(oem, parse_oem(&text).unwrap());
}

#[test]
fn selecting_a_method_cannot_hide_partial_invalid_or_complete_declarations() {
    let cases = [
        ("INTERPOLATION = HERMITE\n", "missing_degree"),
        ("INTERPOLATION_DEGREE = 3\n", "missing_interpolation"),
        ("INTERPOLATION = SAMPLES_ONLY\nINTERPOLATION_DEGREE = 0\n", "unsupported_interpolation"),
        ("INTERPOLATION = HERMITE\nINTERPOLATION_DEGREE = 4\n", "bad_degree"),
        ("INTERPOLATION = SECRET\nINTERPOLATION_DEGREE = 3\n", "unsupported_interpolation"),
        (LINEAR, "unused_interpolation"),
    ];
    for (metadata, class) in cases {
        let oem = parse_oem(&base().replace(&lagrange_meta(3), metadata)).unwrap();
        let error = oem_ephemeris_with_policy(&oem, Some((OemInterpolation::Hermite, 3))).unwrap_err();
        assert_eq!(error.class(), class, "{metadata}");
    }
    let absent = parse_oem(&base().replace(&lagrange_meta(3), "")).unwrap();
    for (method, degree, class) in [
        (OemInterpolation::SamplesOnly, 0, "unsupported_interpolation"),
        (OemInterpolation::Hermite, 2, "bad_degree"),
        (OemInterpolation::Linear, 2, "bad_degree"),
        (OemInterpolation::Lagrange, 0, "bad_degree"),
        (OemInterpolation::Hermite, u32::MAX, "too_many_points"),
        (OemInterpolation::Lagrange, 8, "too_few_states"),
    ] {
        assert_eq!(oem_ephemeris_with_policy(&absent, Some((method, degree))).unwrap_err().class(), class);
    }
}

#[test]
fn local_time_preserves_nanosecond_resolution_even_on_long_spans() {
    let mut oem = parse_oem(&message(&[(meta("ICRF", 0, 2 * MICROS, ""), sampled(&steps(0, 2, 1), ramp))])).unwrap();
    let segment = &mut oem.segments[0];
    segment.states[1].epoch = "2027-01-01T00:00:00".into();
    segment.states[2].epoch = "2027-01-01T00:00:00.000000001".into();
    segment.stop_time = segment.states[2].epoch.clone();
    let checked = oem_ephemeris(&oem).unwrap();
    let end = checked.segments[0].stop;
    assert_eq!(checked.state_at(nudge(end, -1)).unwrap().window_start, 1);
    assert_eq!(checked.state_at(end).unwrap().window_start, 2);
    assert_eq!(checked.state_at(nudge(end, -2)).unwrap_err().class(), "missing_interpolation");

    // Neither a long leading gap nor a rounded absolute offset can move the last two nodes.
    let segment = &mut oem.segments[0];
    segment.interpolation = Some("LINEAR".into());
    segment.interpolation_degree = Some(1);
    segment.states[2].epoch = "2027-01-01T00:00:00.000000002".into();
    segment.stop_time = segment.states[2].epoch.clone();
    let interpolated = oem_ephemeris(&oem).unwrap();
    let middle = interpolated.state_at(end).unwrap();
    assert_eq!((middle.window_start, middle.window_size), (1, 2));
    assert_eq!(middle.position_km, [7001.5, -3.0, 5.0]);
}

#[test]
fn distant_epochs_outside_the_interpolation_window_cannot_spoil_a_local_fit() {
    for (policy, count) in [(LINEAR.to_owned(), 2), (lagrange_meta(2), 3)] {
        let mut oem = parse_oem(&message(&[(meta("ICRF", 0, 3 * MICROS, &policy), sampled(&steps(0, 3, 1), ramp))])).unwrap();
        let segment = &mut oem.segments[0];
        segment.states[1].epoch = "2026-01-01T00:00:00.000000001".into();
        segment.states[2].epoch = "2029-01-01T00:00:00".into();
        segment.states[3].epoch = "2029-01-01T00:00:01".into();
        segment.stop_time = segment.states[3].epoch.clone();
        let checked = oem_ephemeris(&oem).unwrap();
        // The two early samples round to the same f64 offset relative to this request.
        let state = checked.state_at(nudge(checked.segments[0].epochs[2], -1)).unwrap();
        assert_eq!((state.window_start, state.window_size), (1, count));
        assert_close(state.position_km, split(ramp(2.0)).0, 3e-9, "approach from the left");
    }
}

#[test]
fn centred_windows_match_mathlib_at_uneven_nodes_midpoints_and_both_ends() {
    let seconds = UNEVEN.map(|t| t as f64 / 1e6);
    for degree in 1..=7 {
        let text = message(&[(meta("ICRF", 0, 80 * MICROS, &lagrange_meta(degree)), sampled(&UNEVEN, cubic))]);
        let checked = ephemeris(&text).unwrap();
        for pair in UNEVEN.windows(2) {
            let midpoint = (pair[0] + pair[1]) / 2;
            for request in [midpoint - 1, midpoint, midpoint + 1] {
                let state = checked.state_at(at(request)).unwrap();
                let expected = stkcraft_mathlib::formulas::num::centred_window(&seconds, state.window_size, request as f64 / 1e6);
                assert_eq!(Some(state.window_start), expected, "degree {degree} at {request} µs");
            }
        }
    }
}

#[test]
fn samples_only_singletons_bound_gaps_and_own_shared_endpoints() {
    let text = message(&[
        (meta("ICRF", 0, MICROS, LINEAR), sampled(&[0, MICROS], ramp)),
        (meta("ICRF", MICROS, MICROS, ""), sampled(&[MICROS], cubic)),
        (meta("ICRF", 2 * MICROS, 2 * MICROS, ""), sampled(&[2 * MICROS], cubic)),
    ]);
    let checked = ephemeris(&text).unwrap();
    assert_eq!(checked.state_at(nudge(at(MICROS), -1)).unwrap().segment, 0);
    assert_eq!(checked.state_at(at(MICROS)).unwrap().segment, 1);
    assert_eq!(checked.state_at(nudge(at(MICROS), 1)).unwrap_err().class(), "coverage_gap");
    assert_eq!(checked.state_at(at(2 * MICROS)).unwrap().segment, 2);
    assert_eq!(checked.state_at(nudge(at(2 * MICROS), 1)).unwrap_err().class(), "outside_coverage");
}

#[test]
fn linear_gives_the_midpoint_of_position_and_velocity() {
    let lines = vec![data_line(0, [7000.0, 0.0, 10.0, 0.0, 7.5, 0.0]), data_line(60 * MICROS, [7010.0, 450.0, 20.0, 0.5, 7.4, 0.25])];
    let ephemeris = ephemeris(&message(&[(meta("ICRF", 0, 60 * MICROS, LINEAR), lines)])).unwrap();
    let state = ephemeris.state_at(at(30 * MICROS)).unwrap();
    assert_close(state.position_km, [7005.0, 225.0, 15.0], 1e-12, "linear position");
    assert_close(state.velocity_kms, [0.25, 7.45, 0.125], 1e-12, "linear velocity");
}

#[test]
fn eme2000_states_are_rotated_by_the_frame_bias() {
    let times = steps(0, 420, 60);
    let build = |frame: &str| ephemeris(&message(&[(meta(frame, 0, 420 * MICROS, &lagrange_meta(5)), sampled(&times, circular))])).unwrap();
    let icrf = build("ICRF");
    let gcrf = build("GCRF");
    let bias = stkcraft_frames::frame_bias_j2000_to_icrf();
    for frame in ["EME2000", "J2000"] {
        let rotated = build(frame);
        assert_eq!(rotated.segments[0].source_frame, OemFrame::Eme2000);
        let request = at(200 * MICROS);
        let plain = icrf.state_at(request).unwrap();
        let state = rotated.state_at(request).unwrap();
        let [x, y, z] = plain.position_km;
        let [vx, vy, vz] = plain.velocity_kms;
        let (position, velocity) = (bias.mul_vec(Vec3::new(x, y, z)), bias.mul_vec(Vec3::new(vx, vy, vz)));
        assert_close(state.position_km, [position.x, position.y, position.z], 1e-9, "biased position");
        assert_close(state.velocity_kms, [velocity.x, velocity.y, velocity.z], 1e-12, "biased velocity");
        let shift = state.position_km.iter().zip(plain.position_km).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
        assert!(shift > 1e-4, "the bias must move a 7000 km position by more than 0.1 m, moved {shift} km");
    }
    assert_eq!(gcrf.state_at(at(200 * MICROS)).unwrap(), icrf.state_at(at(200 * MICROS)).unwrap());
}

#[test]
fn the_later_segment_owns_a_shared_endpoint_and_segments_are_never_mixed() {
    let a = [7000.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let b = [8000.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let text = message(&[
        (meta("ICRF", 0, 60 * MICROS, LINEAR), vec![data_line(0, a), data_line(60 * MICROS, a)]),
        (meta("ICRF", 60 * MICROS, 120 * MICROS, LINEAR), vec![data_line(60 * MICROS, b), data_line(120 * MICROS, b)]),
    ]);
    let ephemeris = ephemeris(&text).unwrap();
    let x_of = |epoch: Epoch| {
        let state = ephemeris.state_at(epoch).unwrap();
        (state.segment, state.position_km[0])
    };
    let check = |epoch: Epoch, segment: usize, x: f64| {
        let (found, value) = x_of(epoch);
        assert_eq!(found, segment);
        assert!((value - x).abs() < 1e-9, "segment {segment}: {value} km, expected {x} km");
    };
    check(at(60 * MICROS), 1, 8000.0);
    check(nudge(at(60 * MICROS), -1), 0, 7000.0);
    check(nudge(at(60 * MICROS), 1), 1, 8000.0);
    check(at(120 * MICROS), 1, 8000.0);
    assert_eq!(ephemeris.state_at(nudge(at(120 * MICROS), 1)).unwrap_err().class(), "outside_coverage");
    assert_eq!(ephemeris.state_at(nudge(at(0), -1)).unwrap_err().class(), "outside_coverage");
}

#[test]
fn a_time_between_segments_is_a_coverage_gap_with_both_bounds() {
    let a = [7000.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let b = [8000.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let text = message(&[
        (meta("ICRF", 0, 60 * MICROS, LINEAR), vec![data_line(0, a), data_line(60 * MICROS, a)]),
        (meta("ICRF", 80 * MICROS, 120 * MICROS, LINEAR), vec![data_line(80 * MICROS, b), data_line(120 * MICROS, b)]),
    ]);
    let ephemeris = ephemeris(&text).unwrap();
    assert_eq!(ephemeris.state_at(at(60 * MICROS)).unwrap().segment, 0);
    assert_eq!(ephemeris.state_at(at(80 * MICROS)).unwrap().segment, 1);
    let gap = OemErrorKind::CoverageGap { previous_stop: at(60 * MICROS), next_start: at(80 * MICROS) };
    for inside in [nudge(at(60 * MICROS), 1), at(70 * MICROS), nudge(at(80 * MICROS), -1)] {
        let error = ephemeris.state_at(inside).unwrap_err();
        assert_eq!((error.class(), error.segment, &error.kind), ("coverage_gap", Some(1), &gap));
    }
    for outside in [nudge(at(0), -1), nudge(at(120 * MICROS), 1)] {
        let error = ephemeris.state_at(outside).unwrap_err();
        assert_eq!((error.class(), error.segment), ("outside_coverage", None));
    }
    let records = traces("formats::oem::OemEphemeris::state_at", || {
        assert!(ephemeris.state_at(at(70 * MICROS)).is_err());
    });
    assert_eq!(records[0]["error_class"], "coverage_gap");
    assert_eq!(records[0]["error_segment"], 1);
    assert!(!records[0].to_string().contains("SECRET"));
}

#[test]
fn discrete_coverage_must_contain_at_least_one_usable_node() {
    let bounds = format!("USEABLE_START_TIME = {}\nUSEABLE_STOP_TIME = {}\n", stamp(20 * MICROS), stamp(40 * MICROS));
    let text = message(&[(meta("ICRF", 0, 60 * MICROS, &bounds), sampled(&steps(0, 60, 60), ramp))]);
    assert_eq!(ephemeris(&text).unwrap_err().class(), "bad_useable");
}

#[test]
fn catastrophic_edge_amplification_refuses_even_a_constant_without_losing_nodes() {
    for policy in [lagrange_meta(63), hermite_meta(63)] {
        let text = message(&[(meta("ICRF", 0, 63 * MICROS, &policy), sampled(&steps(0, 63, 1), |_| [1.0, 2.0, 3.0, 0.0, 0.0, 0.0]))]);
        let checked = ephemeris(&text).unwrap();
        assert_eq!(checked.state_at(at(0)).unwrap().position_km, [1.0, 2.0, 3.0]);
        assert_eq!(checked.state_at(at(MICROS / 2)).unwrap_err().class(), "ill_conditioned");
    }
}

#[test]
fn only_the_useable_span_is_evaluated_but_extra_lines_feed_the_window() {
    let useable = format!("{}USEABLE_START_TIME = {}\nUSEABLE_STOP_TIME = {}\n", lagrange_meta(3), stamp(20 * MICROS), stamp(80 * MICROS));
    let text = message(&[(meta("ICRF", 0, 100 * MICROS, &useable), sampled(&steps(0, 100, 10), ramp))]);
    let ephemeris = ephemeris(&text).unwrap();
    let first = ephemeris.state_at(at(20 * MICROS)).unwrap();
    assert_close(first.position_km, [7020.0, -40.0, 5.0], 1e-9, "useable start");
    assert_eq!((first.window_start, first.window_size), (2, 1), "an exact sample needs no interpolation");
    let just_inside = ephemeris.state_at(nudge(at(20 * MICROS), 1)).unwrap();
    assert!(just_inside.window_start < 2, "the window must reach lines before USEABLE_START_TIME");
    assert!(ephemeris.state_at(at(80 * MICROS)).is_ok());
    assert_eq!(ephemeris.state_at(nudge(at(20 * MICROS), -1)).unwrap_err().class(), "outside_coverage");
    assert_eq!(ephemeris.state_at(nudge(at(80 * MICROS), 1)).unwrap_err().class(), "outside_coverage");

    let gap = message(&[(meta("ICRF", 0, 100 * MICROS, &lagrange_meta(3)), sampled(&steps(10, 100, 10), ramp))]);
    let gap = oem_ephemeris(&parse_oem(&gap).unwrap()).unwrap();
    assert_eq!(gap.segments[0].useable_start, at(10 * MICROS), "without USEABLE the span starts at the first line");
    assert_eq!(gap.state_at(at(5 * MICROS)).unwrap_err().class(), "outside_coverage");
    assert!(gap.state_at(at(10 * MICROS)).is_ok());
}

fn base_lines() -> Vec<String> {
    sampled(&steps(0, 70, 10), ramp)
}

fn base() -> String {
    message(&[(meta("ICRF", 0, 70 * MICROS, &lagrange_meta(3)), base_lines())])
}

fn class_of(text: &str) -> String {
    ephemeris(text).unwrap_err().class().to_string()
}

#[test]
fn uncomputable_messages_are_refused_by_class() {
    let base = base();
    assert!(ephemeris(&base).is_ok());
    assert!(ephemeris(&base.replace(&lagrange_meta(3), &lagrange_meta(7))).is_ok(), "eight lines carry degree 7");
    assert!(ephemeris(&base.replace(&lagrange_meta(3), &hermite_meta(15))).is_ok(), "eight lines carry Hermite degree 15");
    let cases: Vec<(String, &str)> = vec![
        (base.replace("TIME_SYSTEM = UTC", "TIME_SYSTEM = MET"), "unsupported_time_system"),
        (base.replace("TIME_SYSTEM = UTC", "TIME_SYSTEM = LOCAL"), "unknown_time_system"),
        (base.replace("REF_FRAME = ICRF", "REF_FRAME = TEME"), "unsupported_frame"),
        (base.replace("REF_FRAME = ICRF", "REF_FRAME = ITRF2014"), "unsupported_frame"),
        (base.replace("CENTER_NAME = EARTH", "CENTER_NAME = EARTH BARYCENTER"), "unknown_center"),
        (base.replace("INTERPOLATION = LAGRANGE\n", ""), "missing_interpolation"),
        (base.replace("INTERPOLATION_DEGREE = 3\n", ""), "missing_degree"),
        (base.replace("INTERPOLATION = LAGRANGE", "INTERPOLATION = CHEBYSHEV"), "unsupported_interpolation"),
        (base.replace("INTERPOLATION_DEGREE = 3", "INTERPOLATION_DEGREE = 0"), "bad_degree"),
        (base.replace(&lagrange_meta(3), "INTERPOLATION = LINEAR\nINTERPOLATION_DEGREE = 3\n"), "bad_degree"),
        (base.replace(&lagrange_meta(3), &hermite_meta(1)), "bad_degree"),
        (base.replace(&lagrange_meta(3), &hermite_meta(2)), "bad_degree"),
        (base.replace(&lagrange_meta(3), &hermite_meta(6)), "bad_degree"),
        (base.replace(&lagrange_meta(3), &lagrange_meta(64)), "too_many_points"),
        (base.replace(&lagrange_meta(3), &hermite_meta(64)), "too_many_points"),
        (base.replace(&lagrange_meta(3), &lagrange_meta(8)), "too_few_states"),
        (base.replace(&lagrange_meta(3), &hermite_meta(17)), "too_few_states"),
        (base.replace(&format!("STOP_TIME = {}", stamp(70 * MICROS)), &format!("STOP_TIME = {}", stamp(0))), "bad_span"),
        (base.replace(&format!("STOP_TIME = {}", stamp(70 * MICROS)), &format!("STOP_TIME = {}", stamp(60 * MICROS))), "state_outside_span"),
        (base.replace(&format!("{} ", stamp(0)), "2030-12-31T23:59:60 "), "leap_second_after_freeze"),
        (
            base.replace(
                &lagrange_meta(3),
                &format!("{}USEABLE_START_TIME = {}\nUSEABLE_STOP_TIME = {}\n", lagrange_meta(3), stamp(30 * MICROS), stamp(30 * MICROS)),
            ),
            "bad_useable",
        ),
        (
            base.replace(&format!("STOP_TIME = {}", stamp(70 * MICROS)), &format!("STOP_TIME = {}", stamp(80 * MICROS)))
                .replace(&lagrange_meta(3), &format!("{}USEABLE_STOP_TIME = {}\n", lagrange_meta(3), stamp(75 * MICROS))),
            "bad_useable",
        ),
    ];
    for (text, class) in &cases {
        assert_eq!(class_of(text), *class, "case expecting {class}");
    }

    let mut swapped = base_lines();
    swapped.swap(2, 3);
    let error = ephemeris(&message(&[(meta("ICRF", 0, 70 * MICROS, &lagrange_meta(3)), swapped)])).unwrap_err();
    assert_eq!((error.class(), error.segment, error.index, error.field), ("epoch_order", Some(0), Some(3), Some("EPOCH")));
    let mut repeated = base_lines();
    repeated[3] = repeated[2].clone();
    assert_eq!(class_of(&message(&[(meta("ICRF", 0, 70 * MICROS, &lagrange_meta(3)), repeated)])), "epoch_order");

    let leap = ephemeris(&base.replace(&format!("{} ", stamp(0)), "2030-12-31T23:59:60 ")).unwrap_err();
    assert_eq!((leap.index, leap.field), (Some(0), Some("EPOCH")));

    let first = (meta("ICRF", 0, 70 * MICROS, &lagrange_meta(3)), base_lines());
    let later = |meta_text: String| message(&[first.clone(), (meta_text, sampled(&steps(70, 140, 10), ramp))]);
    let second = meta("ICRF", 70 * MICROS, 140 * MICROS, &lagrange_meta(3));
    assert!(ephemeris(&later(second.clone())).is_ok());
    assert_eq!(class_of(&later(second.replace("TIME_SYSTEM = UTC", "TIME_SYSTEM = TT"))), "mixed_time_system");
    assert_eq!(class_of(&later(second.replace("OBJECT_NAME = SECRET-SAT", "OBJECT_NAME = OTHER"))), "mixed_object");
    let overlap = message(&[first.clone(), first.clone()]);
    let error = ephemeris(&overlap).unwrap_err();
    assert_eq!((error.class(), error.segment), ("useable_overlap", Some(1)));

    let empty = Oem { version: "3.0".into(), creation_date: "x".into(), originator: "x".into(), segments: Vec::new(), extra: Vec::new() };
    assert_eq!(oem_ephemeris(&empty).unwrap_err().class(), "no_segments");
}

#[test]
fn evaluator_rejects_unsupported_versions_and_unmodelled_fields() {
    let mut oem = parse_oem(&base()).unwrap();
    oem.version = "4.0".into();
    assert_eq!(oem_ephemeris(&oem).unwrap_err().class(), "unsupported_version");
    oem.version = "3.0".into();
    oem.extra.push(crate::ccsds::ExtraField { key: "MESSAGE_ID".into(), value: "SECRET".into() });
    oem.extra.push(crate::ccsds::ExtraField { key: "CLASSIFICATION".into(), value: "SECRET".into() });
    assert!(oem_ephemeris(&oem).is_ok());
    oem.version = "2.0".into();
    assert_eq!(oem_ephemeris(&oem).unwrap_err().class(), "unsupported_field");
    oem.version = "3.0".into();
    oem.extra[0].key = "CLASSIFICATION".into();
    assert_eq!(oem_ephemeris(&oem).unwrap_err().class(), "invalid_metadata");
    oem.extra[0].key = "OTHER".into();
    assert_eq!(oem_ephemeris(&oem).unwrap_err().class(), "unsupported_field");
    oem.extra.clear();
    oem.segments[0].extra.push(crate::ccsds::ExtraField { key: "REF_FRAME_EPOCH".into(), value: stamp(0) });
    assert_eq!(oem_ephemeris(&oem).unwrap_err().class(), "unsupported_field");
}

#[test]
fn evaluator_checks_required_identity_creation_date_and_limits() {
    let original = parse_oem(&base()).unwrap();
    let mut oem = original.clone();
    oem.segments[0].object_id = None;
    let error = oem_ephemeris(&oem).unwrap_err();
    assert_eq!((error.class(), error.field), ("invalid_metadata", Some("OBJECT_ID")));
    let mut oem = original.clone();
    oem.creation_date = "2026-02-29T00:00:00Z".into();
    assert_eq!(oem_ephemeris(&oem).unwrap_err().field, Some("CREATION_DATE"));
    let mut oem = original.clone();
    oem.segments[0].object_name = " ".into();
    assert_eq!(oem_ephemeris(&oem).unwrap_err().field, Some("OBJECT_NAME"));
    let mut oem = original.clone();
    oem.segments = vec![original.segments[0].clone(); crate::ccsds::MAX_OEM_SEGMENTS + 1];
    assert_eq!(oem_ephemeris(&oem).unwrap_err().class(), "input_limit");
}

#[test]
fn invalid_states_are_rejected_even_for_programmatic_input() {
    let oem = parse_oem(&base()).unwrap();
    for invalid in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN] {
        for component in 0..3 {
            let mut bad = oem.clone();
            match component {
                0 => bad.segments[0].states[3].position[2] = invalid,
                1 => bad.segments[0].states[3].velocity[0] = invalid,
                _ => bad.segments[0].accelerations[3] = Some([0.0, invalid, 0.0]),
            }
            let error = oem_ephemeris(&bad).unwrap_err();
            assert_eq!((error.class(), error.segment, error.index), ("non_finite_state", Some(0), Some(3)));
        }
    }
    let mut inconsistent = oem;
    inconsistent.segments[0].accelerations.pop();
    assert_eq!(oem_ephemeris(&inconsistent).unwrap_err().class(), "inconsistent_states");
}

#[derive(Default)]
struct Capture(Mutex<Vec<Value>>);

impl Sink for Capture {
    fn debug_enabled(&self) -> bool {
        true
    }
    fn record_debug(&self, _event: &'static str, fields: Value) {
        self.0.lock().unwrap().push(fields);
    }
}

fn traces(function: &str, run: impl FnOnce()) -> Vec<Value> {
    let sink = Arc::new(Capture::default());
    let guard = stkcraft_trace::install(sink.clone());
    run();
    drop(guard);
    sink.0.lock().unwrap().iter().filter(|record| record["function"] == function).cloned().collect()
}

#[test]
fn policy_diagnostics_distinguish_declared_selected_and_exact_only_without_source_text() {
    let oem = parse_oem(&base().replace(&lagrange_meta(3), "")).unwrap();
    let invalid = parse_oem(&base().replace("LAGRANGE", "SECRET-METHOD")).unwrap();
    for function in ["formats::oem::oem_ephemeris_with_policy", "formats::oem::check_segment", "formats::oem::interpolation"] {
        let records = traces(function, || {
            assert!(oem_ephemeris(&oem).is_ok());
            assert!(oem_ephemeris_with_policy(&oem, Some((OemInterpolation::Hermite, 3))).is_ok());
            assert!(oem_ephemeris(&parse_oem(&base()).unwrap()).is_ok());
            assert!(oem_ephemeris(&invalid).is_err());
        });
        assert_eq!(records.len(), 4, "{function}");
        assert_eq!(records[0]["output"]["user_selected"], false);
        assert_eq!(records[1]["output"]["user_selected"], true);
        assert_eq!(records[2]["output"]["user_selected"], false);
        assert_eq!(records[3]["error_class"], "unsupported_interpolation");
        if function != "formats::oem::oem_ephemeris_with_policy" {
            assert_eq!(records[0]["output"]["method"], "SAMPLES_ONLY");
            assert_eq!(records[1]["output"]["method"], "HERMITE");
            assert_eq!(records[2]["output"]["method"], "LAGRANGE");
        }
        for secret in ["SECRET", "2026-999Z", "2026-01-01T"] {
            assert!(!format!("{records:?}").contains(secret), "{function} leaked {secret}");
        }
    }
    let checked = oem_ephemeris(&oem).unwrap();
    let records = traces("formats::oem::OemEphemeris::state_at", || {
        assert!(checked.state_at(at(0)).is_ok());
        assert!(checked.state_at(nudge(at(0), 1)).is_err());
    });
    assert_eq!(records[0]["output"]["window_size"], 1);
    assert_eq!(records[0]["input"]["method"], "SAMPLES_ONLY");
    assert_eq!(records[1]["error_class"], "missing_interpolation");
}

#[test]
fn evaluation_traces_shape_and_coverage_but_never_names_or_text() {
    let base = base();
    let mut checked = None;
    let records = traces("formats::oem::oem_ephemeris", || {
        checked = Some(ephemeris(&base).unwrap());
    });
    assert_eq!(records.len(), 1);
    let record = &records[0];
    assert_eq!(record["input"]["states"], 8);
    assert_eq!(record["output"]["time_system"], "UTC");
    assert_eq!(record["output"]["frame"], "ICRF");
    let segment = &record["output"]["segments"][0];
    assert_eq!(segment["method"], "LAGRANGE");
    assert_eq!(segment["points"], 4);
    assert_eq!(segment["center"], "Earth");
    assert!(segment["useable_start_tai"].is_object());
    assert!(record["error_class"].is_null());
    for secret in ["SECRET", "2026-999Z", "2026-01-01T"] {
        assert!(!record.to_string().contains(secret), "{secret} must not be traced");
    }

    let failed = traces("formats::oem::oem_ephemeris", || {
        assert!(ephemeris(&base.replace("REF_FRAME = ICRF", "REF_FRAME = TEME")).is_err());
    });
    assert_eq!(failed[0]["error_class"], "unsupported_frame");
    assert_eq!(failed[0]["error_field"], "REF_FRAME");
    assert_eq!(failed[0]["error_segment"], 0);
    assert!(failed[0]["output"]["segments"].is_null());

    let checked = checked.unwrap();
    let states = traces("formats::oem::OemEphemeris::state_at", || {
        assert!(checked.state_at(at(35 * MICROS)).is_ok());
        assert!(checked.state_at(at(71 * MICROS)).is_err());
    });
    assert_eq!(states.len(), 2);
    assert_eq!(states[0]["output"]["segment"], 0);
    assert_eq!(states[0]["output"]["window_size"], 4);
    assert!(states[0]["output"]["position_norm_km"].as_f64().unwrap() > 7000.0);
    assert!(states[0]["input"]["epoch_tai"].is_object());
    assert!(states[0]["error_class"].is_null());
    assert_eq!(states[1]["error_class"], "outside_coverage");
    assert!(states[1]["output"]["segment"].is_null());
}
