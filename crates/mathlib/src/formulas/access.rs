//! Access geometry: line-of-sight and interval event geometry.

use crate::registry::{Domain, FormulaSpec, Source, SourceKind};

use super::public_spec;
/// Model identity required by access evidence readers on all platforms.
pub use stkcraft_modules::horizontal::contract as horizontal_contract;

/// A segment is clear when it never enters the open ellipsoid. Exact
/// tangency and outward rays from the surface are clear. Supply the
/// effective equatorial radius in km. No implicit surface allowance.
pub fn line_of_sight(observer: [f64; 3], target: [f64; 3], a_km: f64, flattening: f64) -> Option<bool> {
    let result = (|| {
        if !a_km.is_finite() || a_km <= 0. || !(0.0..1.0).contains(&flattening) {
            return None;
        }
        // Scale z into equatorial kilometres, then minimize the squared
        // radius on the closed segment. Counting roots misses surface chords.
        let scale = |[x, y, z]: [f64; 3]| [x, y, z / (1. - flattening)];
        let mut p = scale(observer);
        let mut q = scale(target);
        if !p.iter().chain(&q).all(|v| v.is_finite()) {
            return None;
        }
        let norm = |[x, y, z]: [f64; 3]| x.hypot(y).hypot(z);
        // Anchor on the nearer end to avoid subtracting a very long
        // sightline from a remote endpoint to recover a surface position.
        if norm(q) < norm(p) {
            std::mem::swap(&mut p, &mut q);
        }
        let [x, y, z] = p;
        let [u, v, w] = q;
        let (dx, dy, dz) = (u - x, v - y, w - z);
        let dd = dx * dx + dy * dy + dz * dz;
        let projection = x * dx + y * dy + z * dz;
        if !dd.is_finite() || dd <= 0. || !projection.is_finite() {
            return None;
        }
        let t = (-projection / dd).clamp(0., 1.);
        let radius = norm([dx.mul_add(t, x), dy.mul_add(t, y), dz.mul_add(t, z)]);
        radius.is_finite().then_some(radius >= a_km)
    })();
    stkcraft_trace::function_result("mathlib::access::line_of_sight", || {
        stkcraft_trace::json!({"input":{"frame":"body_fixed","observer_km":observer,"target_km":target,"equatorial_radius_km":a_km,"flattening":flattening},
            "output":{"clear":result},"error":result.is_none().then_some("invalid_segment")})
    });
    result
}

/// Geometric local horizontal angles (radians) and slant range (km).
/// A vertical sightline has no azimuth. Suppress machine roundoff from
/// the local rotation, never substitute a compass direction at zenith.
pub fn local_aer(enu_km: [f64; 3]) -> Option<(Option<f64>, f64, f64)> {
    use stkcraft_modules::horizontal::{Vector, resolve};
    let result = resolve(Vector::DisplacementKm(enu_km)).and_then(|v| Some((v.azimuth_rad, v.elevation_rad?, v.magnitude)));
    stkcraft_trace::function_result("mathlib::access::local_aer", || {
        stkcraft_trace::json!({
            "input":{"frame":"geodetic_enu","vector_km":enu_km},
            "output":result.map(|(az,el,r)|stkcraft_trace::json!({"azimuth_rad":az,"elevation_rad":el,"range_km":r})),
            "error":result.is_none().then_some("invalid_sightline")
        })
    });
    result
}

/// Signed derivative of simultaneous geometric range (km per TAI second).
/// Relative position and coordinate velocity must share a Cartesian basis.
/// A rotating frame adds a transverse velocity, leaving this scalar unchanged.
pub fn range_rate(relative_km: [f64; 3], velocity_km_s: [f64; 3]) -> Option<f64> {
    // Lift subnormals by an exact power of two before projecting.
    // Scaling the position cancels in the unit vector. Undo velocity
    // scaling after summation so individual terms need not underflow.
    let lift = |v: [f64; 3]| if v.iter().all(|x| x.abs() < f64::MIN_POSITIVE) { 1. / f64::EPSILON } else { 1. };
    let p = lift(relative_km);
    let v = lift(velocity_km_s);
    let [x, y, z] = relative_km.map(|a| a * p);
    let [vx, vy, vz] = velocity_km_s.map(|a| a * v);
    let r = x.hypot(y).hypot(z);
    let result = if r.is_finite() && r > 0.0 {
        let rate = ((x / r) * vx + (y / r) * vy + (z / r) * vz) / v;
        rate.is_finite().then_some(rate)
    } else {
        None
    };
    stkcraft_trace::function_result("mathlib::access::range_rate", || {
        stkcraft_trace::json!({
            "input":{"time_scale":"TAI","frame":"common_cartesian","relative_km":relative_km,"velocity_km_s":velocity_km_s},
            "output":{"range_rate_km_s":result,"positive":"receding"},"error":result.is_none().then_some("invalid_relative_state")
        })
    });
    result
}

/// Derivatives of local AER for a stationary geodetic ENU basis.
/// Both angular rates are unavailable at the vertical. A positive range
/// derivative is recession. Inputs are simultaneous geometric vectors.
pub fn local_aer_rates(enu_km: [f64; 3], velocity_km_s: [f64; 3]) -> Option<(Option<f64>, Option<f64>, f64)> {
    let result = (|| {
        if !velocity_km_s.iter().all(|v| v.is_finite()) {
            return None;
        }
        let (az, _, _) = local_aer(enu_km)?;
        // Unit vectors avoid squaring either the range or the horizontal distance.
        let dr = range_rate(enu_km, velocity_km_s)?;
        if az.is_none() {
            return Some((None, None, dr));
        }
        // Both angular derivatives are invariant under common scaling.
        // At a resolved azimuth, lifting a subnormal horizontal vector
        // cannot overflow the vertical coordinate.
        let [east, north, _] = enu_km;
        let scale = if east.abs().max(north.abs()) < f64::MIN_POSITIVE { 1. / f64::EPSILON } else { 1. };
        let [e, n, u] = enu_km.map(|a| a * scale);
        // A fast purely radial velocity can still have zero angular
        // rates. Do not overflow it while normalizing a short baseline.
        let v_scale = if velocity_km_s.iter().all(|v| v.abs() <= f64::MAX / scale) { scale } else { 1. };
        let [ve, vn, vu] = velocity_km_s.map(|a| a * v_scale);
        let restore = scale / v_scale;
        let h = e.hypot(n);
        let r = h.hypot(u);
        let dh = (e / h) * ve + (n / h) * vn;
        let da = ((n / h) * ve - (e / h) * vn) / h * restore;
        let de = ((h / r) * vu - (u / r) * dh) / r * restore;
        (da.is_finite() && de.is_finite()).then_some((Some(da), Some(de), dr))
    })();
    stkcraft_trace::function_result("mathlib::access::local_aer_rates", || {
        stkcraft_trace::json!({
            "input":{"frame":"geodetic_enu","time_scale":"TAI","vector_km":enu_km,"velocity_km_s":velocity_km_s},
            "output":result.map(|(az,el,r)|stkcraft_trace::json!({"azimuth_rad_s":az,"elevation_rad_s":el,"range_km_s":r})),
            "error":result.is_none().then_some("invalid_relative_state")
        })
    });
    result
}

/// Width and tight conditional radius in TAI nanoseconds. The estimate is
/// the actual reported instant after clock quantization. This does not
/// establish that a crossing exists or that only one crossing occurred.
pub fn bracket_bounds_ns(lower: i128, estimate: i128, upper: i128) -> Option<(u128, u128)> {
    let result = (lower <= estimate && estimate <= upper).then(|| (upper.abs_diff(lower), estimate.abs_diff(lower).max(upper.abs_diff(estimate))));
    // Even the difference of two signed ticks can span the entire u128 range.
    stkcraft_trace::function_result("mathlib::access::bracket_bounds_ns", || {
        stkcraft_trace::json!({"input":{"time_scale":"TAI","lower_ns":lower.to_string(),"estimate_ns":estimate.to_string(),"upper_ns":upper.to_string()},
            "output":result.map(|(w,r)|stkcraft_trace::json!({"width_ns":w.to_string(),"radius_ns":r.to_string()})),
            "error":result.is_none().then_some("unordered_bracket")})
    });
    result
}

/// Minimum, estimated and maximum duration in nanoseconds between
/// ordered, disjoint start and stop brackets on one TAI clock.
/// Each triple holds the lower, estimated and upper tick in that order.
pub fn window_duration_ns(start: [i128; 3], stop: [i128; 3]) -> Option<[u128; 3]> {
    let [a, s, b] = start;
    let [c, t, d] = stop;
    let result = (a <= s && s <= b && b < c && c <= t && t <= d).then(|| [c.abs_diff(b), t.abs_diff(s), d.abs_diff(a)]);
    stkcraft_trace::function_result("mathlib::access::window_duration_ns", || {
        stkcraft_trace::json!({"input":{"time_scale":"TAI","start_ns":start.map(|n|n.to_string()),"stop_ns":stop.map(|n|n.to_string())},
            "output":result.map(|[lo,m,hi]|stkcraft_trace::json!({"min_ns":lo.to_string(),"estimate_ns":m.to_string(),"max_ns":hi.to_string()})),
            "error":result.is_none().then_some("unordered_or_overlapping_brackets")})
    });
    result
}

/// Append a positive interval on a common TAI grid. Returns its length
/// and the new sum. The caller must establish disjointness for set measures.
pub fn accumulate_interval_ns(total: u128, start: i128, stop: i128) -> Option<(u128, u128)> {
    let width = stop.abs_diff(start);
    let result = if start < stop { total.checked_add(width).map(|sum| (width, sum)) } else { None };
    stkcraft_trace::function_result("mathlib::access::accumulate_interval_ns", || {
        stkcraft_trace::json!({"input":{"time_scale":"TAI","total_ns":total.to_string(),"start_ns":start.to_string(),"stop_ns":stop.to_string()},
            "output":result.map(|(w,t)|stkcraft_trace::json!({"width_ns":w.to_string(),"total_ns":t.to_string()})),
            "error":result.is_none().then_some(if start<stop {"duration_overflow"} else {"nonpositive_interval"})})
    });
    result
}

/// Access entries (public).
pub fn specs() -> Vec<FormulaSpec> {
    let entries = vec![
        public_spec(
            "access.aer.localHorizontal",
            "Geometric azimuth, elevation and slant range from local ENU",
            Domain::Access,
            "A=\\operatorname{atan2}(E,N)\\bmod 2\\pi,\\quad h=\\sqrt{E^2+N^2},\\quad e=\\operatorname{atan2}(U,h),\\quad r=\\sqrt{h^2+U^2}",
            Source::new(SourceKind::Derived, "ESA Navipedia, Transformations between ECEF and ENU coordinates, eqs. 6–10, quadrant-aware inversion")
                .with_url("https://gssc.esa.int/navipedia/index.php/Transformations_between_ECEF_and_ENU_coordinates"),
            &["A", "E", "N", "U", "h", "e", "r"],
            &[("east", "km"), ("north", "km"), ("up", "km")],
            &[("azimuth", "rad"), ("elevation", "rad"), ("range", "km")],
            "formulas::access",
            "local_aer",
            &["crate:stkcraft-report", "command:report.generate", "command:report.chart"],
            "access.aer.localHorizontal.boundary",
        )
        .with_assumptions([
            "Nonzero finite simultaneous relative position in geodetic ENU, finite norm. No refraction, light time or aberration.",
            "Azimuth clockwise from north, absent at horizontal/range <= 16 machine epsilons. Elevation in [-pi/2,pi/2].",
        ]),
        public_spec(
            "access.aer.localRates",
            "Geometric azimuth, elevation and range rates from a fixed ground site",
            Domain::Access,
            r"h=\sqrt{E^2+N^2},\ r=\sqrt{h^2+U^2},\ \dot A=(N\dot E-E\dot N)/h^2,\ \dot e=(h\dot U-U\dot h)/r^2,\ \dot r=(E\dot E+N\dot N+U\dot U)/r",
            Source::new(
                SourceKind::Derived,
                "Differentiation of ESA Navipedia, Transformations between ECEF and ENU coordinates, eqs. 6–11, fixed geodetic observer",
            )
            .with_url("https://gssc.esa.int/navipedia/index.php/Transformations_between_ECEF_and_ENU_coordinates"),
            &["A", "E", "N", "U", "h", "e", "r"],
            &[("relativeEnu", "km"), ("relativeVelocityEnu", "km/s")],
            &[("azimuthRate", "rad/s"), ("elevationRate", "rad/s"), ("rangeRate", "km/s")],
            "formulas::access",
            "local_aer_rates",
            &[
                "crate:stkcraft-report",
                "crate:stkcraft-access",
                "command:access.compute",
                "command:timeline.compute",
                "command:report.preview",
                "command:report.generate",
                "command:report.chart",
            ],
            "access.aer.localRates.boundary",
        )
        .with_assumptions([
            "Simultaneous finite ENU relative state per TAI second at a stationary Earth site. Nonzero range. Positive range rate means recession.",
            "Both angular rates absent for horizontal/range <= 16 machine epsilons. No refraction, light time or aberration.",
        ]),
        public_spec(
            "access.event.bracket",
            "Conditional event time radius in an ordered TAI bracket",
            Domain::Access,
            "W=U-L,\\quad R=\\max(M-L,U-M)",
            Source::new(SourceKind::Derived, "Ordered interval endpoint distances, derived in Stkcraft.Scientific.event_bracket_radius"),
            &["L", "M", "U", "W", "R"],
            &[("lower", "ns"), ("estimate", "ns"), ("upper", "ns")],
            &[("width", "ns"), ("radius", "ns")],
            "formulas::access",
            "bracket_bounds_ns",
            &["crate:stkcraft-access", "command:access.compute", "command:timeline.compute", "command:report.preview"],
            "access.event.bracket.boundary",
        )
        .with_assumptions([
            "Ordered integer nanoseconds on one TAI clock. Radius bounds distance only to instants in the bracket.",
            "No guarantee of existence, uniqueness or search completeness. Clipped domain bounds have no crossing radius.",
        ]),
        public_spec(
            "access.interval.accumulate",
            "Add a disjoint TAI interval to elapsed duration",
            Domain::Access,
            "W=B-A,\\quad T'=T+W",
            Source::new(SourceKind::Derived, "Additivity of integer differences, derived in Stkcraft.interval_accumulation"),
            &["A", "B", "T", "W"],
            &[("total", "ns"), ("start", "ns"), ("stop", "ns")],
            &[("width", "ns"), ("sum", "ns")],
            "formulas::access",
            "accumulate_interval_ns",
            &["crate:stkcraft-report", "command:timeline.compute", "command:report.preview"],
            "access.interval.accumulate.boundary",
        )
        .with_assumptions([
            "Signed integer offsets A < B on one TAI grid. T is a nonnegative accumulated duration. Reject unsigned overflow.",
            "Set totals require disjoint interiors. Classify each span once after grouping equal endpoints.",
        ]),
        public_spec(
            "access.window.duration",
            "Conditional duration bounds for an access window",
            Domain::Access,
            "D_{min}=C-B,\\quad D=T-S,\\quad D_{max}=F-A",
            Source::new(SourceKind::Derived, "Ordered interval difference, derived in Stkcraft.Scientific.window_duration_bounds"),
            &["A", "S", "B", "C", "T", "F", "D"],
            &[("start", "ns"), ("stop", "ns")],
            &[("minimum", "ns"), ("estimate", "ns"), ("maximum", "ns")],
            "formulas::access",
            "window_duration_ns",
            &["crate:stkcraft-access", "command:access.compute", "command:timeline.compute", "command:report.preview"],
            "access.window.duration.boundary",
        )
        .with_assumptions([
            "A <= S <= B < C <= T <= F on a single TAI clock. Each clip fixes its bracket to the analysis limit.",
            "Bounds apply to this pair of edges only if each event lies in its bracket. No inference about undetected events.",
        ]),
        public_spec(
            "access.range.rate",
            "Signed geometric range rate",
            Domain::Access,
            r"\dot{\rho}=\frac{\Delta\mathbf{r}}{\lVert\Delta\mathbf{r}\rVert}\cdot\Delta\mathbf{v}",
            Source::new(SourceKind::Derived, "Derivative of Euclidean distance. STK Help, Basic Constraints, Range Rate.")
                .with_url("https://help.agi.com/stk/Content/stk/constraints-01.htm"),
            &["r", "v", "rho"],
            &[("relativePosition", "km"), ("relativeVelocity", "km/s")],
            &[("rangeRate", "km/s")],
            "formulas::access",
            "range_rate",
            &["crate:stkcraft-access", "crate:stkcraft-report", "command:access.compute", "command:timeline.compute", "command:report.preview"],
            "access.range.rate.projection",
        )
        .with_assumptions([
            "Finite simultaneous relative state in a common orthonormal Cartesian frame. Nonzero separation. Velocity per TAI second.",
            "Positive for increasing separation. No light time, aberration, atmospheric or frequency model.",
        ]),
        public_spec(
            "access.visibility.lineOfSight",
            "Line-of-sight visibility against the central-body ellipsoid",
            Domain::Access,
            "min_{0 <= t <= 1} ||P + t (Q-P)|| >= a, with z scaled by 1/(1-f)",
            Source::new(
                SourceKind::Derived,
                "Independent derivation from WGS84 ellipsoid geometry (NIMA TR8350.2) and the line-ellipsoid intersection condition; validated against analytic sphere cases",
            ),
            &["r_obs", "r_tgt", "a", "f"],
            &[("observer", "km"), ("target", "km"), ("a", "km"), ("f", "1")],
            &[("visible", "bool")],
            "formulas::access",
            "line_of_sight",
            &["crate:stkcraft-access", "command:access.compute", "command:timeline.compute", "command:report.preview"],
            "access.visibility.lineOfSight.property",
        ),
    ];
    stkcraft_trace::function_result(
        "mathlib::access::specs",
        || stkcraft_trace::json!({"input":{"domain":"access"},"output":{"count":entries.len()}}),
    );
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interval_sum_conserves_signed_partitions_and_rejects_overflow() {
        for split in -19..=19 {
            let (w, t) = accumulate_interval_ns(0, -20, split).unwrap();
            assert_eq!(t, w);
            assert_eq!(accumulate_interval_ns(t, split, 20), Some(((20 - split) as u128, 40)));
        }
        assert_eq!(accumulate_interval_ns(0, i128::MIN, i128::MAX), Some((u128::MAX, u128::MAX)));
        assert_eq!(accumulate_interval_ns(1, i128::MIN, i128::MAX), None);
        assert_eq!(accumulate_interval_ns(0, 4, 4), None);
        assert_eq!(accumulate_interval_ns(0, 5, -4), None);
    }

    #[test]
    fn duration_encloses_all_ordered_tick_pairs() {
        for a in -4..=0 {
            for b in a..=0 {
                for c in 1..=4 {
                    for d in c..=4 {
                        let all: Vec<i128> = (a..=b).flat_map(|s| (c..=d).map(move |t| t - s)).collect();
                        for s in a..=b {
                            for t in c..=d {
                                let actual = window_duration_ns([a, s, b], [c, t, d]).unwrap();
                                assert_eq!(actual, [*all.iter().min().unwrap() as u128, (t - s) as u128, *all.iter().max().unwrap() as u128]);
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(window_duration_ns([i128::MIN; 3], [i128::MAX; 3]), Some([u128::MAX; 3]));
        for (left, right) in [([0, 1, 2], [2, 3, 4]), ([0, 1, 3], [2, 3, 4]), ([0, 2, 1], [2, 3, 4]), ([0, 0, 0], [2, 1, 3])] {
            assert_eq!(window_duration_ns(left, right), None);
        }
    }

    #[test]
    fn bracket_radius_is_tight_on_signed_ticks() {
        // Enumerate all possible ticks independently of the endpoint formula.
        for lo in -8_i128..=8 {
            for hi in lo..=8 {
                for m in lo..=hi {
                    let worst = (lo..=hi).map(|t| (t - m).unsigned_abs()).max();
                    let (width, radius) = bracket_bounds_ns(lo, m, hi).unwrap();
                    assert_eq!(width, (hi - lo).unsigned_abs());
                    assert_eq!(Some(radius), worst);
                }
            }
        }
        assert_eq!(bracket_bounds_ns(i128::MIN, 0, i128::MAX), Some((u128::MAX, 1u128 << 127)));
        assert_eq!(bracket_bounds_ns(-2, -1, 1), Some((3, 2)));
        assert_eq!(bracket_bounds_ns(-1, 0, 0), Some((1, 1)));
        for (l, m, u) in [(1, 0, 1), (1, 2, 1), (2, 1, 0)] {
            assert_eq!(bracket_bounds_ns(l, m, u), None);
        }
    }

    #[test]
    fn range_rate_is_an_endpoint_symmetric_signed_projection() {
        let [x, y, z] = [3., 4., 12.];
        for sign in [-1., 1.] {
            let p = [sign * x, sign * y, sign * z];
            assert_eq!(range_rate(p, p), Some(13.));
            assert_eq!(range_rate(p, p.map(|q| -q)), Some(-13.));
            assert_eq!(range_rate(p, [y, -x, 0.]), Some(0.));
        }
        assert!(range_rate([0.; 3], [1.; 3]).is_none());
        assert!(range_rate([f64::INFINITY; 3], [1.; 3]).is_none());
        assert!(range_rate([1.; 3], [f64::NAN; 3]).is_none());
    }

    const A: f64 = 6_378.137;
    const F: f64 = 1.0 / 298.257_223_563;

    #[test]
    fn local_rates_use_tangent_directions_and_leave_vertical_angles_undefined() {
        // Unit-circle derivatives at north and east and pure radial motion.
        assert_eq!(local_aer_rates([0., 1., 0.], [1., 0., 0.]), Some((Some(1.), Some(0.), 0.)));
        assert_eq!(local_aer_rates([1., 0., 0.], [0., 1., 1.]), Some((Some(-1.), Some(1.), 0.)));
        let (az, el, dr) = local_aer_rates([3., 4., 12.], [-3., -4., -12.]).unwrap();
        assert!(az.unwrap().abs() < 1e-12 && el.unwrap().abs() < 1e-12 && (dr + 13.).abs() < 1e-12);
        for z in [-1.0, 1.0] {
            assert_eq!(local_aer_rates([0., 0., z], [1., 0., 1.]), Some((None, None, z)));
        }
        assert_eq!(local_aer_rates([1e-16, 0., 1.], [0., 0., 1.]), Some((None, None, 1.)));
        assert!(local_aer_rates([1e-12, 0., 1.], [0., 1., 0.]).unwrap().0.is_some());
        assert!(local_aer_rates([0.; 3], [0.; 3]).is_none());
        assert!(local_aer_rates([f64::NAN; 3], [0.; 3]).is_none());
        assert!(local_aer_rates([1.; 3], [f64::INFINITY; 3]).is_none());
        assert!(local_aer_rates([0., f64::MIN_POSITIVE, 0.], [f64::MAX, 0., 0.]).is_none());
    }

    #[test]
    fn common_enu_direction_is_scale_invariant_through_subnormal_components() {
        use crate::formulas::frames::geodetic_motion;
        let tiny = f64::from_bits(1);
        // The equal-component direction is a cube diagonal. Computing a
        // rounded horizontal length first would give 45 degrees at tiny.
        let expected = (1.0 / 3_f64.sqrt()).asin();
        for k in [tiny, f64::MIN_POSITIVE, 1., f64::MAX / 2.] {
            let (az, el, r) = local_aer([k; 3]).unwrap();
            assert!((el - expected).abs() < 4. * f64::EPSILON, "{k:e} {el}");
            assert_eq!(az, Some(std::f64::consts::FRAC_PI_4));
            assert_eq!(r, 3_f64.sqrt() * k);
            let v = geodetic_motion(0., 0., [k; 3]).unwrap();
            assert_eq!((v.azimuth, v.elevation, v.speed), (az, Some(el), r));
        }
        let v = geodetic_motion(0., 0., [-0., 1., 0.]).unwrap();
        assert_eq!(v.azimuth.unwrap().to_bits(), 0);
        // Horizontal / total is about 32 eps. The two established
        // singularity policies are intentionally different.
        let p = [32. * f64::EPSILON, 0., 1.];
        assert!(local_aer(p).unwrap().0.is_some());
        assert!(geodetic_motion(0., 0., p).unwrap().azimuth.is_none());
    }

    #[test]
    fn common_enu_rates_keep_the_projection_and_tangent_at_small_scales() {
        let tiny = f64::from_bits(1);
        let d = 1.0 / 3_f64.sqrt();
        assert!((range_rate([tiny; 3], [0., 0., 1.]).unwrap() - d).abs() < 4. * f64::EPSILON);
        // Rotating eastward on a horizontal circle gives one radian/s.
        let (az, el, dr) = local_aer_rates([tiny, tiny, 0.], [tiny, -tiny, 0.]).unwrap();
        assert!((az.unwrap() - 1.).abs() < 4. * f64::EPSILON);
        assert_eq!((el, dr), (Some(0.), 0.));
        assert_eq!(local_aer_rates([tiny, 0., 0.], [f64::MAX, 0., 0.]), Some((Some(0.), Some(0.), f64::MAX)));
    }

    #[test]
    fn local_aer_cardinals_vertical_quadrants_and_invalid_input() {
        for (e, n, deg) in [(0., 1., 0.), (1., 0., 90.), (0., -1., 180.), (-1., 0., 270.), (-1., 1., 315.), (1., -1., 135.)] {
            let (a, h, r) = local_aer([e, n, 0.]).unwrap();
            assert!((a.unwrap().to_degrees() - deg).abs() < 1e-12);
            assert_eq!(h, 0.0);
            assert!((r * r - e * e - n * n).abs() < 1e-12);
        }
        for z in [-1., 1.] {
            let (a, h, r) = local_aer([0., 0., z]).unwrap();
            assert_eq!((a, h.to_degrees(), r), (None, 90. * z, 1.));
        }
        let (_, h, r) = local_aer([3., 4., -12.]).unwrap();
        assert!((h.sin() + 12. / 13.).abs() < 1e-12 && (r - 13.).abs() < 1e-12);
        assert!(local_aer([1e-16, 0., 1.]).unwrap().0.is_none());
        assert!(local_aer([1e-12, 0., 1.]).unwrap().0.is_some());
        for bad in [[0.; 3], [f64::MAX; 3], [0., f64::NAN, 2.], [0., 0., f64::INFINITY]] {
            assert!(local_aer(bad).is_none());
        }
    }

    #[test]
    fn sphere_clear_and_blocked_cases() {
        // A chord between antipodes lies inside even though both roots are endpoints.
        assert_eq!(line_of_sight([A, 0., 0.], [-A, 0., 0.], A, 0.), Some(false));
        for sign in [1., -1.] {
            let x = sign * A;
            assert_eq!(line_of_sight([x, A, 0.], [-x, A, 0.], A, 0.), Some(true));
            assert_eq!(line_of_sight([x, A - 1e-5, 0.], [-x, A - 1e-5, 0.], A, 0.), Some(false));
            assert_eq!(line_of_sight([x, 0., 0.], [2. * x, 0., 0.], A, F), Some(true));
            assert_eq!(line_of_sight([x, 0., A * (1. - F)], [-x, 0., A * (1. - F)], A, F), Some(true));
        }
        assert!(line_of_sight([A; 3], [A; 3], A, F).is_none());
        assert!(line_of_sight([f64::MAX; 3], [-f64::MAX; 3], A, F).is_none());
        assert_eq!(line_of_sight([2.0 * A, 0.0, 0.0], [0.0, 2.0 * A, 0.0], A, 0.0), Some(true));
        assert_eq!(line_of_sight([2.0 * A, 0.0, 0.0], [-2.0 * A, 0.0, 0.0], A, 0.0), Some(false));
        assert_eq!(line_of_sight([0.0, 0.0, 0.0], [2.0 * A, 0.0, 0.0], A, 0.0), Some(false));
        assert!(line_of_sight([f64::NAN, 0.0, 0.0], [1.0, 0.0, 0.0], A, F).is_none());
    }
}
