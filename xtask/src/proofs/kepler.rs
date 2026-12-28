//! Offline witness generation. The integer arithmetic only proposes bounds.
//! The trusted step is kernel checking of each inequality in KeplerInterval.
use super::{Context, KeplerCertificate, Result, ensure, formulas};
use num_bigint::BigInt;
use std::fmt::Write as _;
use stkcraft_mathlib::evidence::{VANGUARD_BITS, VANGUARD_HOLDOUTS};

const MAX_STEPS: u32 = 32;
const MAX_DIGITS: u32 = 36;
const MAX_CASES: usize = 16;

#[derive(Clone, Debug)]
pub(super) struct Proposal {
    pub cert: KeplerCertificate,
    pub lean: String,
    pub steps: u32,
}

// |v| = numerator / 2^shift. Include subnormals without fabricating a hidden bit.
fn decode(v: f64) -> Result<(u64, u32)> {
    let bits = v.abs().to_bits();
    let result = (|| {
        ensure!(v.is_finite() && v.abs() <= std::f64::consts::PI, "expected a finite principal value");
        let d = stkcraft_mathlib::binary64::decode(v).context("nonfinite principal value")?;
        let shift =
            if d.coefficient == 0 { 0 } else { stkcraft_mathlib::binary64::POWER_BIAS.checked_sub(d.power).context("principal value scale")? };
        Ok((d.coefficient.unsigned_abs(), shift))
    })();
    stkcraft_trace::function_result("xtask::proofs::kepler::decode", || {
        serde_json::json!({
            "input":{"magnitude_bits":format!("{bits:016x}")},"output":{"numerator_and_binary_shift":result.as_ref().ok()},"error":result.is_err()
        })
    });
    result
}

struct Enclosure {
    d: BigInt,
    e: BigInt,
    m: BigInt,
    x: BigInt,
    limit: BigInt,
    nodes: Vec<(BigInt, BigInt)>,
}

// All numbers share denominator d = 2^precision * 3^steps. Consequently both
// the actual binary64 triple and x/3^steps have exact integer numerators.
// Extra bits cover growth of outward rounding. Passing depends only on the
// explicit integer residual inequality, never on a presumed growth estimate.
fn enclose(values: [f64; 3], digits: u32) -> Result<Enclosure> {
    let result = (|| {
        let [ecc, mean, root] = values;
        ensure!((0.0..1.0).contains(&ecc) && (1..=MAX_DIGITS).contains(&digits), "expected 0 <= e < 1 and 1 to 36 decimal places");
        ensure!(mean.is_sign_negative() == root.is_sign_negative(), "inconsistent unwrapped angle signs");
        let [ec, mc, xc] = values.map(decode);
        let parts = [ec?, mc?, xc?];
        let precision = parts.iter().fold(192, |k, (_, s)| k.max(s + 64));
        let [eb, mb, xb] = parts.map(|(v, s)| BigInt::from(v) << (precision - s));
        let one = BigInt::from(1u8);
        let binary = &one << precision;
        let limit = BigInt::from(10u8).pow(digits);
        for steps in 0..=MAX_STEPS {
            let power = BigInt::from(3u8).pow(steps);
            let d = &binary * &power;
            if xb > d {
                continue;
            }
            let d2 = &d * &d;
            let d3 = &d2 * &d;
            let denom = &d3 * 96u8;
            let center = &xb * &denom - xb.pow(3) * &d * 16u8;
            let spread = xb.pow(4) * 5u8;
            // Floor the lower endpoint, ceil the upper. For x/d in [0,1]
            // the initial lower numerator is nonnegative.
            let mut l = (&center - &spread) / &denom;
            let mut u = (&center + &spread + &denom - &one) / &denom;
            let mut nodes = vec![(l.clone(), u.clone())];
            for _ in 0..steps {
                // Only intermediate lower bounds must be nonnegative. The
                // last one can cross zero at the right edge of the branch.
                if l.sign() == num_bigint::Sign::Minus {
                    break;
                }
                let next_l = &l * 3u8 - (u.pow(3) * 4u8 + &d2 - &one) / &d2;
                let next_u = &u * 3u8 - l.pow(3) * 4u8 / &d2;
                l = next_l;
                u = next_u;
                nodes.push((l.clone(), u.clone()));
            }
            if nodes.len() != steps as usize + 1 {
                continue;
            }
            let x = &xb * &power;
            let m = &mb * &power;
            let e = &eb * &power;
            let radius = &d * (&d - &e);
            let offset = (&x - &m) * &d;
            if (&offset - &e * &u) * &limit >= -&radius && (&offset - &e * &l) * &limit <= radius {
                return Ok(Enclosure { d, e, m, x, limit, nodes });
            }
        }
        anyhow::bail!("unverified: residual enclosure cannot establish the requested tolerance in 32 steps")
    })();
    stkcraft_trace::function_result("xtask::proofs::kepler::enclose", || {
        serde_json::json!({
            "input":{"e":values[0],"mean_rad":values[1],"eccentric_rad":values[2],"digits":digits},
            "output":{"nodes":result.as_ref().ok().map(|v|v.nodes.len())},"error":result.is_err()
        })
    });
    result
}

// Only decimal integers and an internal bounded index enter the Lean program.
// Input text and source labels never become Lean syntax.
pub(super) fn propose(slot: usize, e: f64, mean: f64, digits: u32) -> Result<Proposal> {
    let result = (|| {
        ensure!(
            slot < MAX_CASES + VANGUARD_HOLDOUTS.len() && mean.abs() <= std::f64::consts::PI,
            "expected a signed principal mean anomaly in radians"
        );
        let x = formulas::orbit::kepler_equation(e, mean.abs()).context("unresolved elliptic input")?.copysign(mean);
        let Enclosure { d, e: ec, m: mc, x: xc, limit, nodes } = enclose([e, mean, x], digits)?;
        let negative = mean.is_sign_negative();
        let sign = if negative { "-" } else { "" };
        let theorem = format!("Stkcraft.kepler_signed_{slot}");
        let rational = |n: &BigInt| format!("((({n}:ℤ):ℝ)/(({d}:ℤ):ℝ))");
        let statement =
            format!("∃ E : ℝ, Stkcraft.keplerMean {} E = {sign}{} ∧ |{sign}{} - E| ≤ 1/(({limit}:ℤ):ℝ)", rational(&ec), rational(&mc), rational(&xc));
        let mut lean = format!("\nopen Stkcraft.KeplerInterval in\nset_option maxHeartbeats 1800000 in\ntheorem {theorem} : {statement} := by\n");
        if negative {
            lean.push_str("  apply reflect\n");
        }
        let steps = u32::try_from(nodes.len().saturating_sub(1))?;
        let mut angle = xc / BigInt::from(3u8).pow(steps);
        for (i, (l, u)) in nodes.iter().enumerate() {
            writeln!(lean, "  have p{i} : Box {d} {angle} ({l}) ({u}) := by")?;
            if i == 0 {
                lean.push_str("    apply start <;> decide\n");
            } else {
                writeln!(lean, "    exact triple p{} (by decide) (by decide) (by decide) (by decide) (by decide)", i - 1)?;
            }
            angle *= 3u8;
        }
        writeln!(lean, "  exact finish (e := {ec}) (m := {mc}) (b := {limit}) p{steps} (by decide) (by decide) (by decide) (by decide) (by decide)")?;
        ensure!(lean.len() <= 65536, "certificate source limit");
        let [eccentricity_bits, mean_rad_bits, eccentric_rad_bits] = [e, mean, x].map(|v| format!("{:016x}", v.to_bits()));
        let cert = KeplerCertificate {
            theorem,
            statement,
            source: "Local binary64 principal input. Signed elliptic equation only.".into(),
            eccentricity_bits,
            mean_rad_bits,
            eccentric_rad_bits,
            absolute_error_rad: format!("1e-{digits}"),
            axioms: Vec::new(),
        };
        Ok(Proposal { cert, lean, steps })
    })();
    stkcraft_trace::function_result("xtask::proofs::kepler::propose", || {
        serde_json::json!({
            "input":{"slot":slot,"e":e,"mean_rad":mean,"digits":digits},
            "output":result.as_ref().ok().map(|p|serde_json::json!({"steps":p.steps,"eccentric_rad_bits":p.cert.eccentric_rad_bits,"checked":false})),
            "error":result.is_err()
        })
    });
    result
}

pub(super) fn held_out() -> Result<Vec<Proposal>> {
    audited!("kepler::held_out", serde_json::json!({"source":"AIAA 2006-6753 00005","epochs":VANGUARD_HOLDOUTS.len(),"digits":15}), {
        let [ecc, ..] = VANGUARD_BITS;
        let mut cases = Vec::with_capacity(VANGUARD_HOLDOUTS.len());
        for (i, (minute, m, x)) in VANGUARD_HOLDOUTS.into_iter().enumerate() {
            let mut p = propose(i, f64::from_bits(ecc), f64::from_bits(m), 15)?;
            ensure!(p.cert.eccentric_rad_bits == format!("{x:016x}"), "TwoBody signed candidate changed at minute {minute}");
            p.cert.source = format!(
                "Vallado et al., AIAA 2006-6753 Rev 3, 00005. TwoBody at {minute:+} min from epoch. Signed elliptic equation for binary64 inputs only. No TLE conversion, angular advance, SGP4 or state accuracy claim."
            );
            cases.push(p);
        }
        Ok(cases)
    })
}

pub(super) fn requests(args: &[String]) -> Result<Vec<Proposal>> {
    audited!("kepler::requests", serde_json::json!({"argc":args.len()}), {
        ensure!(
            !args.is_empty() && args.len() <= 3 * MAX_CASES && args.len() % 3 == 0 && args.iter().all(|v| v.len() <= 64),
            "expected 1 to 16 triples of e, signed mean radians and decimal places"
        );
        let number = |v: &str| -> Result<f64> {
            let x = v.parse::<f64>().context("invalid binary64 input")?;
            let mantissa = v.split(['e', 'E']).next().unwrap_or_default();
            ensure!(
                x.is_finite() && (x != 0. || !mantissa.contains(['1', '2', '3', '4', '5', '6', '7', '8', '9'])),
                "nonfinite or underflowed binary64 input"
            );
            Ok(x)
        };
        args.chunks_exact(3)
            .enumerate()
            .map(|(i, triple)| {
                let [e, m, k] = triple else { anyhow::bail!("missing Kepler input") };
                propose(VANGUARD_HOLDOUTS.len() + i, number(e)?, number(m)?, k.parse().context("invalid decimal places")?)
                    .with_context(|| format!("unverified Kepler request {}", i + 1))
            })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn representative_proposals_do_not_claim_proof() {
        let rows = held_out().unwrap();
        assert_eq!(rows.len(), VANGUARD_HOLDOUTS.len());
        for (p, (_, m, x)) in rows.iter().zip(VANGUARD_HOLDOUTS) {
            assert_eq!(p.cert.mean_rad_bits, format!("{m:016x}"));
            assert_eq!(p.cert.eccentric_rad_bits, format!("{x:016x}"));
            assert!(p.cert.axioms.is_empty());
            assert_eq!(p.lean.contains("apply reflect"), f64::from_bits(m) < 0.);
        }
        let near = 1. - f64::EPSILON / 2.;
        for m in [-1e-30, 1e-30] {
            assert!(propose(0, near, m, 24).is_ok());
        }
        assert!(propose(0, near, 1e-12, 15).is_err());
        assert!(propose(0, 0.5, f64::from_bits(1), 36).is_ok());
        assert!(propose(0, 0., -0., 36).is_ok());
        let args = ["0.1859667", "0.3373093125574321", "15"].map(String::from);
        assert_eq!(requests(&args).unwrap().len(), 1);
        assert!(requests(&[]).is_err());
        assert!(requests(&args[0..2]).is_err());
        assert!(requests(&vec!["0".into(); (MAX_CASES + 1) * 3]).is_err());
        for bad in ["nan", "-1", "-1e-999", "1e-999", "0;#eval", "4"] {
            let mut input = args.clone();
            input[0] = bad.into();
            assert!(requests(&input).is_err());
        }
    }

    #[test]
    fn principal_cases_and_rejection() {
        let e = 0.185_966_7;
        let m = 19.3264_f64.to_radians();
        let epoch = propose(0, e, m, 15).unwrap();
        assert_eq!(epoch.cert.eccentric_rad_bits, "3fda59d48575d23e");
        assert!(epoch.steps > 0 && epoch.steps <= MAX_STEPS);
        assert!(propose(0, e, m, 36).is_err());
        assert!(propose(0, e, std::f64::consts::PI, 15).is_ok());
        assert!(propose(0, e, -m, 15).unwrap().lean.contains("apply reflect"));
        assert!(propose(0, e, 0., 36).is_ok());
        assert_eq!(decode(f64::from_bits(1)).unwrap(), (1, 1074));
        assert_eq!(decode(-0.0).unwrap(), (0, 0));
        assert_eq!(decode(-1.0).unwrap(), (1u64 << 52, 52));
        assert!(decode(std::f64::consts::PI.next_up()).is_err());
        assert!(decode(f64::INFINITY).is_err());
        for (ecc, angle, k) in [(1., m, 15), (e, f64::NAN, 15), (-1., m, 15), (e, 4., 15), (e, m, 0), (e, m, 37)] {
            assert!(propose(0, ecc, angle, k).is_err());
        }
        assert!(enclose([e, m, -m], 15).is_err());
        assert!(propose(MAX_CASES + VANGUARD_HOLDOUTS.len(), e, m, 15).is_err());
        assert!(enclose([e, m, m], 15).is_err());
    }
}
