//! Lossless field decoding shared by the covariance kernel and offline certificates.
//! Oracle Numerical Computation Guide, Table 2-4
//! <https://docs.oracle.com/cd/E19957-01/806-3568/ncg_math.html>.
//! The Lean model starts at the extracted fields. Bit extraction is tested in Rust.

/// Exponent bias plus the number of stored fraction bits.
pub const POWER_BIAS: u32 = 1023 + 52;

/// A finite value is exactly coefficient × 2^(power − POWER_BIAS) in real arithmetic.
/// The signed coefficient fits in 53 magnitude bits. Both zeros map to (0, 1).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Dyadic {
    pub coefficient: i64,
    pub power: u32,
}

/// Decode without floating-point operations. Reject both infinities and every NaN.
pub fn decode(value: f64) -> Option<Dyadic> {
    let bits = value.to_bits();
    let exponent = ((bits >> 52) & 0x7ff) as u32;
    let fraction = bits & ((1u64 << 52) - 1);
    let negative = bits >> 63 != 0;
    let result = (exponent != 0x7ff).then(|| {
        // Subnormals have the same power as the smallest normal, without its leading unit.
        let magnitude = (fraction | (u64::from(exponent != 0) << 52)) as i64;
        Dyadic { coefficient: if negative { -magnitude } else { magnitude }, power: exponent.max(1) }
    });
    // Field classes are sufficient for diagnosing the conversion. A sign, exponent
    // and zero fraction together could reconstruct an exact observation.
    stkcraft_trace::function_result("mathlib::binary64::decode", || {
        stkcraft_trace::json!({
            "input":{"encoding":"IEEE 754 binary64","class":format!("{:?}", value.classify())},
            "output":{"decoded":result.is_some(),"implicit_unit":result.map(|_| exponent != 0)},
            "error":result.is_none()
        })
    });
    result
}
