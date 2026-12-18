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
fn only_the_useable_span_is_evaluated_but_extra_lines_feed_the_window() {
    let useable = format!("{}USEABLE_START_TIME = {}\nUSEABLE_STOP_TIME = {}\n", lagrange_meta(3), stamp(20 * MICROS), stamp(80 * MICROS));
    let text = message(&[(meta("ICRF", 0, 100 * MICROS, &useable), sampled(&steps(0, 100, 10), ramp))]);
    let ephemeris = ephemeris(&text).unwrap();
    let first = ephemeris.state_at(at(20 * MICROS)).unwrap();
    assert_close(first.position_km, [7020.0, -40.0, 5.0], 1e-9, "useable start");
    assert!(first.window_start < 2, "the window must reach lines before USEABLE_START_TIME");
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
        (base.replace(&lagrange_meta(3), ""), "missing_interpolation"),
        (base.replace("INTERPOLATION_DEGREE = 3\n", ""), "missing_degree"),
        (base.replace("INTERPOLATION = LAGRANGE", "INTERPOLATION = CHEBYSHEV"), "unsupported_interpolation"),
        (base.replace("INTERPOLATION_DEGREE = 3", "INTERPOLATION_DEGREE = 0"), "bad_degree"),
        (base.replace(&lagrange_meta(3), "INTERPOLATION = LINEAR\nINTERPOLATION_DEGREE = 3\n"), "bad_degree"),
        (base.replace(&lagrange_meta(3), &hermite_meta(1)), "bad_degree"),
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
