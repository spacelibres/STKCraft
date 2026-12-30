//! Exact comparisons on finite IEEE 754 operands using the shared decoder.
//! See Oracle Numerical Computation Guide, Table 2-4 and the reviewed
//! Stkcraft.GeoCalc.ck_et_units statement in the CK window proof bundle.
use crate::binary64::decode;

/// Integer encoding of a finite binary64 value in units of 2^-1074.
/// The shift is at most 2045 bits, even for the largest finite exponent.
/// This common scale preserves ordering across signs and exponent ranges.
pub fn exact_units(value: f64) -> Option<num_bigint::BigInt> {
    let units = decode(value).and_then(|d| Some(num_bigint::BigInt::from(d.coefficient) << d.power.checked_sub(1)?));
    stkcraft_trace::function_result("mathlib::exact::exact_units", || {
        stkcraft_trace::json!({
            "input":{"encoding":"binary64","class":format!("{:?}",value.classify())},
            "output":{"unit_power":-1074,"bits":units.as_ref().map(num_bigint::BigInt::bits)},
            "error":units.is_none()
        })
    });
    units
}

/// Compare a distance to an inclusive radius without forming a rounded
/// floating-point difference. All three values must share one unit.
/// Invalid inputs (including negative radii) return None.
pub fn within_distance(a: f64, b: f64, radius: f64) -> Option<bool> {
    let result = (|| {
        if radius < 0. {
            return None;
        }
        let delta = exact_units(a)? - exact_units(b)?;
        Some(delta.magnitude() <= exact_units(radius)?.magnitude())
    })();
    stkcraft_trace::function_result("mathlib::exact::within_distance", || {
        stkcraft_trace::json!({
            "input":{"binary64_classes":[format!("{:?}",a.classify()),format!("{:?}",b.classify()),format!("{:?}",radius.classify())],
            "negative_radius":radius<0.,"unit":"same as operands"},
            "output":{"within":result},"error":result.is_none()
        })
    });
    result
}

#[cfg(test)]
mod tests {
    use super::{exact_units, within_distance};

    #[test]
    fn inclusive_limit_does_not_round_the_difference() {
        let tiny = f64::from_bits(1);
        for (a, b, radius, answer) in [
            (0., -0., 0., true),
            (1., 0., 1., true),
            (1., -tiny, 1., false),
            (tiny, -tiny, tiny, false),
            (f64::MAX, -f64::MAX, f64::MAX, false),
            (f64::MAX, 0., f64::MAX, true),
        ] {
            assert_eq!(within_distance(a, b, radius), Some(answer));
            assert_eq!(within_distance(b, a, radius), Some(answer));
        }
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(within_distance(bad, 1., 0.), None);
            assert_eq!(within_distance(1., bad, 0.), None);
            assert_eq!(within_distance(1., 0., bad), None);
        }
        assert_eq!(within_distance(1., 0., -tiny), None);
    }
    use num_bigint::BigInt;

    #[test]
    fn common_unit_covers_both_signs_and_all_exponent_classes() {
        for (x, units) in [(0., 0), (-0., 0), (f64::from_bits(1), 1), (-f64::from_bits(1), -1)] {
            assert_eq!(exact_units(x), Some(BigInt::from(units)));
        }
        let one = BigInt::from(1);
        assert_eq!(exact_units(1.), Some(&one << 1074u32));
        assert_eq!(exact_units(f64::MIN_POSITIVE), Some(&one << 52u32));
        assert_eq!(exact_units(f64::MAX), Some((&one << 2098u32) - (&one << 2045u32)));
        for x in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(exact_units(x), None);
        }
    }
}
