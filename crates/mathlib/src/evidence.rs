//! Checked propositions. A record is a citation to an offline audit, never an authorization to
//! assert numerical accuracy, validity of input data or equivalence of executable code.
use crate::{ProofStatus, Registry, SpecError};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const MATHLIB_REV: &str = "a45ae63747140c1b2cbad9d46f518015c047047a";
pub const LEAN_VERSION: &str = "4.7.0";
pub const ALLOWED_AXIOMS: [&str; 3] = ["propext", "Classical.choice", "Quot.sound"];

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScopedProof {
    pub formula_id: String,
    pub theorem: String,
    pub statement: String,
    pub scope: String,
    pub remaining: String,
    pub lean_version: String,
    pub mathlib_rev: String,
    pub inputs_sha256: String,
    pub axioms: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub certified_output: Option<KeplerCertificate>,
    /// Further checked outputs for the same formula. Keep the legacy single-output field.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub additional_outputs: Vec<KeplerCertificate>,
}

/// Exact unwrapped binary64 triple. Hex keeps the low bits on JSON clients.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KeplerCertificate {
    pub theorem: String,
    pub statement: String,
    pub source: String,
    pub eccentricity_bits: String,
    pub mean_rad_bits: String,
    pub eccentric_rad_bits: String,
    pub absolute_error_rad: String,
    pub axioms: Vec<String>,
}

/// Vallado et al., AIAA 2006-6753 Rev 3 case 00005 at epoch, used as a
/// two-body equation. The printed degrees to radians conversion is out of scope.
pub const VANGUARD_BITS: [u64; 3] = [0x3fc7_cdc1_bf52_90c7, 0x3fd5_9679_cc84_81a5, 0x3fda_59d4_8575_d23e];

/// Minutes from case 00005 epoch, binary64 mean radians and signed eccentric
/// radians. Derived with the TwoBody convention. These are reproducibility pins,
/// not SGP4 positions or physical observations. See the TLE replay test.
pub const VANGUARD_HOLDOUTS: [(i32, u64, u64); 5] = [
    (-40, 0xbff8_d474_11cf_be74, 0xbffb_c3e2_f993_2739),
    (-15, 0xbfd7_c0a1_fae4_cca5, 0xbfdc_f493_9eef_a755),
    (15, 0x3ff0_bb65_64fb_73fc, 0x3ff3_86d6_0873_ed09),
    (40, 0x4001_cfd8_7c08_ffa3, 0x4002_dcba_45c2_cd4c),
    (59, 0x4008_fda3_4868_9af7, 0x4009_0356_2ad2_48f6),
];

fn valid_output(proof: &ScopedProof) -> bool {
    let kepler = proof.formula_id == "orbit.twobody.kepler";
    let valid = match &proof.certified_output {
        None => !kepler && proof.additional_outputs.is_empty(),
        Some(first) => {
            let matches = |c: &KeplerCertificate, name: &str, bits: [u64; 3]| {
                let [e, m, x] = bits.map(|v| format!("{v:016x}"));
                c.theorem == name
                    && !c.statement.is_empty()
                    && !c.source.is_empty()
                    && c.eccentricity_bits == e
                    && c.mean_rad_bits == m
                    && c.eccentric_rad_bits == x
                    && c.absolute_error_rad == "1e-15"
                    && c.axioms == ALLOWED_AXIOMS
            };
            let [ecc, ..] = VANGUARD_BITS;
            kepler
                && matches(first, "Stkcraft.kepler_00005", VANGUARD_BITS)
                && proof.additional_outputs.len() == VANGUARD_HOLDOUTS.len()
                && proof
                    .additional_outputs
                    .iter()
                    .zip(VANGUARD_HOLDOUTS)
                    .enumerate()
                    .all(|(slot, (c, (_, m, x)))| matches(c, &format!("Stkcraft.kepler_signed_{slot}"), [ecc, m, x]))
        }
    };
    stkcraft_trace::function_result(
        "mathlib::evidence::valid_output",
        || stkcraft_trace::json!({"input":{"kepler":kepler,"attached":proof.certified_output.is_some()},"output":{"valid":valid},"error":!valid}),
    );
    valid
}

/// Match all three bit patterns and require the theorem to meet the requested
/// absolute angular tolerance. No wrapping, rounding or nearest-case lookup.
pub fn kepler_output(e: f64, mean_rad: f64, eccentric_rad: f64, max_error_rad: f64) -> Option<KeplerCertificate> {
    let bits = [e, mean_rad, eccentric_rad].map(f64::to_bits);
    let result = (|| {
        let [ecc, ..] = VANGUARD_BITS;
        if !max_error_rad.is_finite()
            || max_error_rad < 1e-15
            || !(bits == VANGUARD_BITS || VANGUARD_HOLDOUTS.iter().any(|&(_, m, x)| bits == [ecc, m, x]))
        {
            return None;
        }
        let proof = records().ok()?.into_iter().find(|p| p.formula_id == "orbit.twobody.kepler" && valid_output(p))?;
        let [eb, mb, xb] = bits.map(|v| format!("{v:016x}"));
        proof
            .certified_output
            .into_iter()
            .chain(proof.additional_outputs)
            .find(|c| c.eccentricity_bits == eb && c.mean_rad_bits == mb && c.eccentric_rad_bits == xb)
    })();
    stkcraft_trace::function_result("mathlib::evidence::kepler_output", || {
        stkcraft_trace::json!({"input":{"formula":"orbit.twobody.kepler","e":e,"mean_rad":mean_rad,"eccentric_rad":eccentric_rad,"binary64":bits.map(|b|format!("{b:016x}")),"max_error_rad":max_error_rad},
            "output":{"theorem":result.as_ref().map(|c|&c.theorem)},"error":result.is_none()})
    });
    result
}

/// Named Rust regression and its acceptance criterion. These are local assertions, not global accuracy bounds.
pub fn test_contract(id: &str) -> Option<(&'static str, &'static str)> {
    let entry = match id {
        "num.integrate.rk4" => Some(("rk4_matches_exponential_growth", "One step vs exp(0.1), absolute difference < 1e-7")),
        "num.root.brent" => Some(("brent_finds_square_root_two", "Root vs sqrt(2), absolute difference < 1e-11")),
        "num.interp.lagrange" => {
            Some(("lagrange_reproduces_polynomials_up_to_its_degree_on_uneven_nodes", "Cubic value error < 1e-10 times max(1, absolute value)"))
        }
        "num.interp.hermite" => Some((
            "hermite_with_derivative_reproduces_a_quintic_and_its_derivative",
            "Quintic value error < 1e-11 times max(1, absolute value), derivative absolute error < 1e-11",
        )),
        "frames.geodetic.inverse" => {
            Some(("geodetic_inverse_branch", "Reject geocentre and ambiguous equatorial fold. Polar and equatorial test heights within 1e-9 km"))
        }
        "frames.precession.angles" | "frames.obliquity.iau2006" => Some((
            "p03_checks_exact_decimal_coefficients_at_integral_centuries",
            "P03 integer polynomial comparison at -2 to 2 integral Julian centuries within 2e-16 rad",
        )),
        "frames.equinoxes.principal" => Some((
            "p03_checks_exact_decimal_coefficients_at_integral_centuries",
            "Complementary-angle projection within 2e-21 rad for 0 and +/-1 arcsec at integral centuries -2 to 2",
        )),
        "frames.bias.j2000" => Some((
            "frame_bias_matches_the_published_rb_matrix_and_obliquity_its_published_value",
            "Absolute component difference below 1e-14 against the reference frame bias matrix",
        )),
        "frames.geodetic.motion" => Some(("geodetic_motion_boundary", "East subpoint speed within 1e-12 km/s and polar radius within 1e-9 km")),
        "frames.geodetic.spheroid" => {
            Some(("spheroid_forward_normal_and_limits", "Absolute component error below 1e-12 km for the analytic 4:3 spheroid cases"))
        }
        "frames.geodetic.wgs84" => {
            Some(("geodetic_round_trip_and_known_points", "Round trip within 1e-12 rad in latitude and longitude and 1e-6 km in height"))
        }
        "frames.rotation.orbital" => Some((
            "orbital_axes_resolve_signed_inclinations_and_flight_path",
            "Signed principal axes and 3-4-5 speed, with handedness and orthogonality residuals below 64 binary64 epsilons for the tested inclinations",
        )),
        "num.difference.sampled" => Some((
            "sampled_rates_recover_unequal_step_quadratics",
            "Exact central slope and both endpoint secants on the specified dyadic quadratic, reject invalid neighbors and overflow",
        )),
        "frames.rotation.enu" => Some(("enu_basis_known_directions", "Absolute direction component error <= 1e-15 for specified local axes")),
        "frames.rotation.quaternion" => Some((
            "rotation_quaternion_axes_and_rejection",
            "Exact identity and principal half-turns, unit norm and basis residuals within 64 binary64 epsilons",
        )),
        "frames.rotation.compose" => Some(("quaternion_composition_is_associative", "Each component difference <= 1e-12")),
        "frames.precession.iau2006" => {
            Some(("precession_with_published_bias_matches_erfa_pmat06", "With published bias, absolute matrix component difference < 5e-8"))
        }
        "frames.nutation.truncated" => Some((
            "nutation_matches_the_published_low_accuracy_example_and_its_amplitudes",
            "Meeus 22.a longitude difference < 0.5 arcsec, obliquity difference < 0.1 arcsec",
        )),
        "frames.teme.icrf" => Some(("teme_rotation_preserves_position_norm", "Position norm change <= 1e-9 km")),
        "frames.cio.iers2010" => Some((
            "cio_rotation_matches_earth_attitude_cookbook",
            "SOFA Earth Attitude 5.6, absolute matrix component and ERA (rad) differences below 1e-10",
        )),
        "num.interp.window" => {
            Some(("centred_window_resolves_rounded_ties", "Exact zero-based start index on either side of a rounded tie and on an exact tie"))
        }
        "num.interp.cubic" => {
            Some(("cubic_reproduces_monomials", "Exact reproduction of degree 0 through 3 monomials at five dyadic fractions on [1,3]"))
        }
        "time.scale.utc" => Some(("scalar_offsets_reject_nonfinite_results", "Exact inverse at supplied 37 s offset and rejection of overflow")),
        "time.scale.taiFromTt" => {
            Some(("scalar_offsets_reject_nonfinite_results", "Exact cancellation of the same binary64 TT offset and rejection of infinite input"))
        }
        "time.julian.mjd" => Some(("scalar_offsets_reject_nonfinite_results", "Exact zero at JD 2400000.5 and rejection of NaN")),
        "time.julian.calendar" => Some((
            "proleptic_calendar_rejects_impossible_dates_and_round_trips",
            "Exact Gregorian dates and quarter days against independent integer Julian day numbers at the tested dates",
        )),
        "time.scale.tai" => Some(("leap_table_is_data_driven", "Exact forward and inverse values for integral seconds with a supplied offset")),
        "time.scale.tt" => Some(("tt_is_fixed_offset_and_reversible", "Exact equality on selected offset pair, reject NaN")),
        "time.julian.date" => Some(("julian_date_known_epochs_and_round_trip", "J2000 JD and MJD absolute difference < 1e-9 days")),
        "time.leap.taiMinusUtc" => Some(("leap_table_is_data_driven", "Exact offset selection or refusal for absent or unsorted input")),
        "orbit.twobody.kepler" => Some((
            "elliptic_kepler_near_parabolic_limits",
            "Exact zero at periapsis, near-parabolic inverse within 16 binary64 epsilons relative to the small-angle analytic limit",
        )),
        "orbit.twobody.mean" => {
            Some(("signed_true_anomaly_and_quadrature", "Mean anomaly at signed quadrature for e=1/2 within 1e-14 rad and exact apses"))
        }
        "orbit.twobody.elements" => {
            Some(("periapsis_and_apoapsis_agree_with_vis_viva", "Radius and speed at apses within 8 binary64 epsilons relative to analytic values"))
        }
        "frames.rotation.perifocal" => {
            Some(("perifocal_axes_follow_node_inclination_and_periapsis", "Active principal-axis projections within 1e-14 per component"))
        }
        "orbit.j2.secular" => {
            Some(("j2_rates_have_published_signs", "Negative node rate and positive perigee rate for the tested inclination, all finite"))
        }
        "orbit.forces.j2j4" => {
            Some(("zonal_equator_retains_the_odd_gradient", "Equatorial J3 relative error <= 1e-14, symmetric mean relative error < 1e-13"))
        }
        "orbit.sgp4.initl" => Some(("sgp4_initl_matches_first_order_constants", "First-order a1 absolute difference < 1e-12 Earth radii")),
        "access.range.rate" => {
            Some(("range_rate_is_an_endpoint_symmetric_signed_projection", "Exact signed radial and zero transverse projection on the test vectors"))
        }
        "access.aer.localHorizontal" => {
            Some(("local_aer_cardinals_vertical_quadrants_and_invalid_input", "Cardinal azimuth absolute difference < 1e-12 degrees"))
        }
        "access.aer.localRates" => Some((
            "local_rates_use_tangent_directions_and_leave_vertical_angles_undefined",
            "Pure radial case angular rate magnitudes < 1e-12 rad/s, range rate difference < 1e-12 km/s",
        )),
        "access.interval.accumulate" => Some((
            "interval_sum_conserves_signed_partitions_and_rejects_overflow",
            "Exact tick counts across splits, nonpositive spans and unsigned overflow",
        )),
        "access.window.duration" => Some((
            "duration_encloses_all_ordered_tick_pairs",
            "Exact duration extrema over signed tick pairs, clips, overlaps and extreme timestamps",
        )),
        "access.event.bracket" => {
            Some(("bracket_radius_is_tight_on_signed_ticks", "Exact tick enumeration, odd widths, reversed intervals and signed extremes"))
        }
        "access.visibility.lineOfSight" => Some(("sphere_clear_and_blocked_cases", "Exact visibility decisions for sphere cases")),
        "sensor.fov.conic" => Some(("cone_boundary_and_invalid_vectors", "Exact boundary classification and refusal of invalid directions")),
        "sensor.fov.rectangular" => {
            Some(("rectangle_inclusive_corners_and_invalid_projections", "Exact inclusion and exclusion at the tested corners and projections"))
        }
        "sensor.pointing.nadir" => Some(("nadir_right_handed_projection_and_degeneracy", "Pairwise absolute axis dot products < 1e-14")),
        "stats.covariance.psd" => Some((
            "covariance_matches_principal_minors",
            "Exact agreement with all principal minors on bounded integer fixtures, no tolerance or regularization",
        )),
        "stats.mean.sample" => Some(("mean_of_hand_computed_sample", "Exact equality for the hand-computed samples")),
        _ => None,
    };
    stkcraft_trace::function_result("mathlib::evidence::test_contract", || {
        stkcraft_trace::json!({
            "input":{"id_bytes":id.len()},"output":{"test":entry.map(|v|v.0)},"error":entry.is_none()
        })
    });
    entry
}

/// Only the committed evidence is read, even when a user opens a project with a custom catalog.
pub fn records() -> Result<Vec<ScopedProof>, SpecError> {
    let result = serde_json::from_str::<Vec<ScopedProof>>(include_str!("../proof-evidence.json")).map_err(|_| SpecError::InvalidEvidence);
    stkcraft_trace::function_result("mathlib::evidence::records", || {
        stkcraft_trace::json!({
            "input":{"mathlib":MATHLIB_REV},"output":{"count":result.as_ref().ok().map(Vec::len)},"error":result.is_err()
        })
    });
    result
}

pub(crate) fn validate(registry: &Registry, proofs: &[ScopedProof]) -> Result<(), SpecError> {
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    let ok = !proofs.is_empty()
        && proofs.len() == registry.len()
        && proofs.iter().all(|p| {
            ids.insert(&p.formula_id)
                && valid_output(p)
                && names.insert(&p.theorem)
                && p.theorem.starts_with("Stkcraft.")
                && !p.scope.trim().is_empty()
                && !p.statement.trim().is_empty()
                && !p.remaining.trim().is_empty()
                && p.mathlib_rev == MATHLIB_REV
                && p.lean_version == LEAN_VERSION
                && p.inputs_sha256.len() == 64
                && p.inputs_sha256.bytes().all(|b| b.is_ascii_hexdigit())
                && p.axioms.iter().all(|a| ALLOWED_AXIOMS.contains(&a.as_str()))
                && registry.get(&p.formula_id).is_some_and(|spec| {
                    spec.proof_status == ProofStatus::Unproved
                        && spec.lean.as_ref().is_some_and(|lean| {
                            lean.theorem == p.theorem
                                && lean.mathlib_rev == p.mathlib_rev
                                && lean.module == "Stkcraft.Scientific"
                                && lean.project == "stkcraft_formal"
                        })
                })
        });
    stkcraft_trace::function_result("mathlib::evidence::validate", || {
        stkcraft_trace::json!({
            "input":{"formulas":registry.len(),"proofs":proofs.len()},"output":{"valid":ok},"error":!ok
        })
    });
    if ok { Ok(()) } else { Err(SpecError::InvalidEvidence) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_certified_output_cannot_authorize_neighbours_or_a_stricter_bound() {
        let e = 0.185_966_7;
        let m = 19.3264_f64.to_radians();
        let x = crate::formulas::orbit::kepler_equation(e, m).unwrap();
        assert_eq!([e, m, x].map(f64::to_bits), VANGUARD_BITS);
        let cert = kepler_output(e, m, x, 1e-15).unwrap();
        assert_eq!(cert.theorem, "Stkcraft.kepler_00005");
        let [a, b, c] = VANGUARD_BITS.map(|v| f64::from_bits(v + 1));
        for [u, v, w] in [[a, m, x], [e, b, x], [e, m, c], [e, m, x + std::f64::consts::TAU], [1., m, x], [e, f64::NAN, x]] {
            assert!(kepler_output(u, v, w, 1e-15).is_none());
        }
        for tolerance in [f64::from_bits(1e-15_f64.to_bits() - 1), 0., -1., f64::NAN, f64::INFINITY] {
            assert!(kepler_output(e, m, x, tolerance).is_none());
        }
        let mut rows = records().unwrap();
        let p = rows.iter_mut().find(|r| r.formula_id == "orbit.twobody.kepler").unwrap();
        assert!(valid_output(p));
        let original = p.certified_output.clone();
        p.certified_output.as_mut().unwrap().absolute_error_rad = "1e-16".into();
        assert!(!valid_output(p));
        p.certified_output = original.clone();
        p.certified_output.as_mut().unwrap().mean_rad_bits.push('0');
        assert!(!valid_output(p));
        p.certified_output = original;
        p.certified_output.as_mut().unwrap().axioms.push("sorryAx".into());
        assert!(!valid_output(p));
        p.certified_output = None;
        assert!(!valid_output(p));
    }

    #[test]
    fn signed_holdouts_bind_bits_and_reject_swaps() {
        let [eb, ..] = VANGUARD_BITS;
        let e = f64::from_bits(eb);
        for (i, (_, mb, xb)) in VANGUARD_HOLDOUTS.into_iter().enumerate() {
            let m = f64::from_bits(mb);
            let x = f64::from_bits(xb);
            let c = kepler_output(e, m, x, 1e-15).unwrap();
            assert_eq!(c.theorem, format!("Stkcraft.kepler_signed_{i}"));
            assert!(kepler_output(e, -m, x, 1e-15).is_none());
            assert!(kepler_output(e, m, f64::from_bits(xb ^ 1), 1e-15).is_none());
            assert!(kepler_output(e, m, x, 1e-16).is_none());
        }
        let mut row = records().unwrap().into_iter().find(|p| p.certified_output.is_some()).unwrap();
        row.additional_outputs.swap(0, 1);
        assert!(!valid_output(&row));
        row.additional_outputs.clear();
        assert!(!valid_output(&row));
    }

    #[test]
    fn evidence_is_total_unique_and_does_not_license_algorithm_claims() {
        let reg = crate::formulas::registry().unwrap();
        let mut rows = records().unwrap();
        assert_eq!(rows.len(), crate::formulas::catalog_len());
        assert_eq!(validate(&reg, &rows), Ok(()));
        assert!(validate(&reg, &rows[1..]).is_err());
        let mut spec = reg.iter().next().unwrap().clone();
        assert!(spec.lean.is_some());
        spec.proof_status = ProofStatus::Proved;
        assert_eq!(crate::validate_spec(&spec), Err(SpecError::InvalidEvidence));
        rows[0] = rows[1].clone();
        assert!(validate(&reg, &rows).is_err());
        let mut rows = records().unwrap();
        rows[0].axioms.push("sorryAx".into());
        assert!(validate(&reg, &rows).is_err());
    }
}
