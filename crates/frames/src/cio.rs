//! Host-supplied Earth rotation. Installing a series for comparison leaves
//! legacy missions unchanged. Selecting it requires an explicit project policy.
//! IERS Conventions (2010), ch. 5, §§5.2–5.5 and tables 5.2a, b, d.
use super::*;
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use stkcraft_trace::function_result;

pub const CIO_MODEL: &str = "iers2010-5.2abd-v1";
pub const EQUINOX_MODEL: &str = "p03-meeus4-gast-v1";

/// The missing-series state preserves saved intent until host rebinding.
/// Celestial-only transforms need neither a daily file nor this series.
#[derive(Clone, Debug, Default)]
pub enum EarthRotation {
    #[default]
    Equinox,
    Iers2010(Option<Arc<IersCio>>),
}

impl EarthRotation {
    /// Reported at the traced matrix and transform boundaries.
    pub const fn model(&self) -> &'static str {
        match self {
            Self::Equinox => EQUINOX_MODEL,
            Self::Iers2010(_) => CIO_MODEL,
        }
    }

    /// Map geocentric inertial axes into the selected terrestrial axes.
    pub fn matrix(&self, t: Epoch, eop: &Eop) -> Result<Mat3, FrameError> {
        let result = match self {
            Self::Equinox => icrf_to_itrf_matrix(t, eop),
            Self::Iers2010(Some(data)) => data.orientation(t, eop, None).map(|r| r.attitude.icrf_to_fixed),
            Self::Iers2010(None) => Err(FrameError::InvalidEop("missing IERS CIO tables")),
        };
        function_result("frames::EarthRotation::matrix", || {
            json!({
                "input":{"epoch_tai":epoch_json(t),"model":self.model(),"eop":eop_json(eop)},
                "output":{"icrf_to_fixed":result.as_ref().ok().map(|m|m.m)},"error":result.as_ref().err().map(error_class)
            })
        });
        result
    }
}

/// File order for IersCio::parse. No coefficient tables ship with the library.
pub const CIO_TABLES: [(&str, &str); 3] = [
    ("tab5.2a.txt", "19549252df9eb77c8237dbf5b749de82b7fd7713a8b60b35371538cd36b6aa1d"),
    ("tab5.2b.txt", "1f17a3a6ad0b468705b3323bfe72d0320ce996798ec7cba0cdde4405d88f14d9"),
    ("tab5.2d.txt", "fe94c83e1ef6f92b15b3f007779ae70c0984c06ee45d5511b4c821ee9a0ecded"),
];
pub const MAX_CIO_TABLE_BYTES: usize = 192 * 1024;

#[derive(Debug, Clone, Copy)]
pub struct EarthAttitude {
    /// Row-major matrix acting on ICRF column vectors.
    pub icrf_to_fixed: Mat3,
    /// Undefined at a common pole, like the rotation angle from the node.
    pub pole_ra_rad: Option<f64>,
    pub pole_dec_rad: f64,
    pub rotation_rad: Option<f64>,
}

impl EarthAttitude {
    /// The original P03 and GAST rotation for comparisons. For the
    /// project-selected model, query the scenario's EarthRotation.
    pub fn mission(epoch: Epoch, eop: &Eop) -> Result<Self, FrameError> {
        let result = icrf_to_itrf_matrix(epoch, eop).map(Self::from_matrix);
        function_result("frames::EarthAttitude::mission", || {
            json!({
                "input":{"epoch_tai":epoch_json(epoch),"eop":eop_json(eop)},
                "output":result.as_ref().ok().map(|a|a.icrf_to_fixed.m),"error":result.as_ref().err().map(error_class)
            })
        });
        result
    }

    fn from_matrix(matrix: Mat3) -> Self {
        let [[xx, xy, xz], _, [zx, zy, zz]] = matrix.m;
        let x = Vec3::new(xx, xy, xz);
        let z = Vec3::new(zx, zy, zz);
        // The terrestrial Z axis includes polar motion. The node is
        // celestial Z cross terrestrial Z, expressed in celestial axes.
        let rho = zx.hypot(zy);
        let node = (rho > 0.).then(|| Vec3::new(-zy / rho, zx / rho, 0.));
        let a = Self {
            icrf_to_fixed: matrix,
            pole_ra_rad: node.map(|_| zy.atan2(zx).rem_euclid(TAU)),
            pole_dec_rad: zz.atan2(rho),
            rotation_rad: node.map(|n| x.dot(z.cross(n)).atan2(x.dot(n)).rem_euclid(TAU)),
        };
        function_result("frames::EarthAttitude::from_matrix", || {
            json!({"input":{"icrf_to_fixed":matrix.m},
            "output":{"pole_ra_rad":a.pole_ra_rad,"pole_dec_rad":a.pole_dec_rad,"rotation_rad":a.rotation_rad}})
        });
        a
    }

    /// Principal relative rotation. The skew part retains small angles
    /// for which the trace alone rounds to three.
    pub fn separation_rad(&self, other: &Self) -> f64 {
        let d = self.icrf_to_fixed.mul_mat(other.icrf_to_fixed.transpose());
        let [[a, b, c], [u, v, w], [x, y, z]] = d.m;
        let angle = (y - w).hypot(c - x).hypot(u - b).atan2(a + v + z - 1.);
        function_result("frames::EarthAttitude::separation_rad", || {
            json!({
            "input":{"relative_fixed_rotation":d.m},"output":{"separation_rad":angle}})
        });
        angle
    }
}

#[derive(Debug)]
struct Term {
    sin: f64,
    cos: f64,
    factors: [i8; 14],
}
#[derive(Debug)]
struct Series {
    polynomial: [f64; 6],
    groups: [Vec<Term>; 5],
}

/// Immutable, digest-checked IERS Conventions 2010 series for X, Y and s+XY/2.
#[derive(Debug)]
pub struct IersCio {
    x: Series,
    y: Series,
    locator: Series,
    // X,Y,s depend on TT and this immutable series only. Cache exact epochs,
    // never UT1, polar motion, corrected poles or interpolated display values.
    recent: Mutex<VecDeque<(Epoch, [f64; 3])>>,
}

#[derive(Debug, Clone, Copy)]
pub struct CioOrientation {
    pub attitude: EarthAttitude,
    pub cip_x: f64,
    pub cip_y: f64,
    pub s_rad: f64,
    pub era_rad: f64,
    pub tio_rad: f64,
}

impl IersCio {
    /// Supply the three complete original byte streams in CIO_TABLES order.
    /// Verify the exact edition before interpreting any numerical terms.
    pub fn parse(tables: [&[u8]; 3]) -> Result<Self, FrameError> {
        let result = (|| {
            for (data, (_, pin)) in tables.into_iter().zip(CIO_TABLES) {
                if data.len() > MAX_CIO_TABLE_BYTES || format!("{:x}", Sha256::digest(data)) != pin {
                    return Err(FrameError::InvalidEop("IERS series size or SHA-256 mismatch"));
                }
            }
            let [a, b, d] = tables;
            Ok(Self {
                x: Series::read(a, [1306, 253, 36, 4, 1], [-16617., 2004191898., -429782.9, -198618.34, 7.578, 5.9285])?,
                y: Series::read(b, [962, 277, 30, 5, 1], [-6951., -25896., -22407274.7, 1900.59, 1112.526, 0.1358])?,
                locator: Series::read(d, [33, 3, 25, 4, 1], [94., 3808.65, -122.68, -72574.11, 27.98, 15.62])?,
                recent: Mutex::default(),
            })
        })();
        function_result("frames::IersCio::parse", || {
            json!({"input":{"bytes":tables.map(<[u8]>::len),"expected":CIO_TABLES},
            "output":{"verified":result.is_ok()},"error":result.as_ref().err().map(error_class)})
        });
        result
    }

    /// GCRS axes to ITRS. Optional observed dX,dY are milliarcseconds
    /// relative to this theory. None uses the nominal pole. No FCN,
    /// sub-daily tidal EOP or terrestrial realization offsets are inferred.
    pub fn orientation(&self, epoch: Epoch, eop: &Eop, cip_offset_mas: Option<[f64; 2]>) -> Result<CioOrientation, FrameError> {
        let result = (|| {
            let tt = centuries_tt(epoch);
            // Limit this comparison to one century on either side of J2000.
            if tt.abs() > 1. {
                return Err(FrameError::TimeOutOfRange);
            }
            let ns = utc_nanoseconds_for_rotation(epoch, eop)?.checked_sub(ORIGIN_TO_J2000_NOON_NS).ok_or(FrameError::TimeOutOfRange)?;
            let day = 86_400 * NANOS_PER_SECOND;
            let whole = i32::try_from(ns.div_euclid(day)).map_err(|_| FrameError::TimeOutOfRange)?;
            let fraction = (TimeSpan::from_nanoseconds(ns.rem_euclid(day)).seconds_f64() + eop.ut1_minus_utc_s) / 86400.;
            let ut1 = stkcraft_mathlib::formulas::frames::Ut1Days { whole: f64::from(whole) + fraction.floor(), fraction: fraction.rem_euclid(1.) };
            let [dx, dy] = cip_offset_mas.unwrap_or_default();
            if [dx, dy].iter().any(|v| !v.is_finite() || v.abs() > 1000.) {
                return Err(FrameError::InvalidEop("invalid celestial pole offsets"));
            }
            let cached = self.recent.lock().ok().and_then(|q| q.iter().rev().find(|(when, _)| *when == epoch).map(|(_, v)| *v));
            let [x0, y0, s] = cached.unwrap_or_else(|| {
                let args = fundamental_arguments(tt);
                let x = self.x.radians(tt, &args);
                let y = self.y.radians(tt, &args);
                let value = [x, y, self.locator.radians(tt, &args) - x * y / 2.];
                if let Ok(mut q) = self.recent.lock() {
                    if q.len() >= 16 {
                        q.pop_front();
                    }
                    q.push_back((epoch, value));
                }
                value
            });
            let x = x0 + dx * ARCSEC_TO_RAD / 1000.;
            let y = y0 + dy * ARCSEC_TO_RAD / 1000.;
            let (matrix, era, sp) = stkcraft_mathlib::formulas::frames::cio_rotation(tt, ut1, [x, y, s], [eop.xp_arcsec, eop.yp_arcsec])
                .ok_or(FrameError::InvalidEop("invalid CIO rotation"))?;
            let m = Mat3 { m: matrix };
            Ok(CioOrientation { attitude: EarthAttitude::from_matrix(m), cip_x: x, cip_y: y, s_rad: s, era_rad: era, tio_rad: sp })
        })();
        function_result("frames::IersCio::orientation", || {
            json!({"input":{"epoch_tai":epoch_json(epoch),"eop":eop_json(eop),
            "cip_offset_mas":cip_offset_mas,"model":CIO_MODEL},"output":result.as_ref().ok().map(|r|json!({
            "icrf_to_fixed":r.attitude.icrf_to_fixed.m,"cip_x":r.cip_x,"cip_y":r.cip_y,"s_rad":r.s_rad,"era_rad":r.era_rad,"tio_rad":r.tio_rad})),
            "error":result.as_ref().err().map(error_class)})
        });
        result
    }
}

impl Series {
    // The fixed counts apply after byte identity has been verified. Validate
    // every ordinal and column to catch drift in our reading of the format.
    fn read(bytes: &[u8], counts: [usize; 5], polynomial: [f64; 6]) -> Result<Self, FrameError> {
        let result = (|| {
            let invalid = || FrameError::InvalidEop("invalid IERS term");
            let text = std::str::from_utf8(bytes).map_err(|_| invalid())?;
            let mut rows = text.lines().map(str::trim).filter(|l| {
                l.as_bytes().first().is_some_and(u8::is_ascii_digit) && l.split_ascii_whitespace().next().is_some_and(|s| s.parse::<usize>().is_ok())
            });
            let mut groups: [Vec<Term>; 5] = Default::default();
            let mut ordinal = 0;
            for (group, count) in groups.iter_mut().zip(counts) {
                group.reserve(count);
                for _ in 0..count {
                    ordinal += 1;
                    let mut fields = rows.next().ok_or_else(invalid)?.split_ascii_whitespace();
                    if fields.next().and_then(|s| s.parse::<usize>().ok()) != Some(ordinal) {
                        return Err(invalid());
                    }
                    let mut coefficient = || fields.next().and_then(|s| s.parse::<f64>().ok()).filter(|v| v.is_finite()).ok_or_else(invalid);
                    let sin = coefficient()?;
                    let cos = coefficient()?;
                    let mut factors = [0; 14];
                    for f in &mut factors {
                        *f = fields.next().and_then(|s| s.parse().ok()).ok_or_else(invalid)?;
                    }
                    if fields.next().is_some() {
                        return Err(invalid());
                    }
                    group.push(Term { sin, cos, factors });
                }
            }
            if rows.next().is_some() {
                return Err(invalid());
            }
            Ok(Self { polynomial, groups })
        })();
        function_result("frames::cio::Series::read", || {
            json!({"input":{"bytes":bytes.len(),"counts":counts},
            "output":{"parsed":result.is_ok()},"error":result.as_ref().err().map(error_class)})
        });
        result
    }

    fn radians(&self, t: f64, args: &[f64; 14]) -> f64 {
        let p = self.polynomial.iter().rev().fold(0., |a, b| a * t + b);
        let v = self.groups.iter().rev().fold(0., |sum, group| {
            let periodic = group
                .iter()
                .rev()
                .map(|term| {
                    let angle = term.factors.iter().zip(args).fold(0., |v, (m, a)| v + f64::from(*m) * a);
                    let (s, c) = angle.sin_cos();
                    term.sin * s + term.cos * c
                })
                .sum::<f64>();
            sum * t + periodic
        });
        let rad = (p + v) * 1e-6 * ARCSEC_TO_RAD;
        function_result("frames::cio::Series::radians", || {
            json!({"input":{"centuries_tt":t,"terms":self.groups.each_ref().map(Vec::len)},
            "output":{"series_rad":rad}})
        });
        rad
    }
}

// IERS Conventions 2010 §5.7.2. Delaunay angles in arcsec, eight
// planetary longitudes and general precession in radians. TT argument.
fn fundamental_arguments(t: f64) -> [f64; 14] {
    let lunar = |[a, b, c, d, e]: [f64; 5]| ((((e * t + d) * t + c) * t + b) * t + a).rem_euclid(1296000.) * ARCSEC_TO_RAD;
    let planet = |a: f64, b: f64| (a + b * t).rem_euclid(TAU);
    let args = [
        lunar([485868.249036, 1717915923.2178, 31.8792, 0.051635, -0.00024470]),
        lunar([1287104.793048, 129596581.0481, -0.5532, 0.000136, -0.00001149]),
        lunar([335779.526232, 1739527262.8478, -12.7512, -0.001037, 0.00000417]),
        lunar([1072260.703692, 1602961601.2090, -6.3706, 0.006593, -0.00003169]),
        lunar([450160.398036, -6962890.5431, 7.4722, 0.007702, -0.00005939]),
        planet(4.402608842, 2608.7903141574),
        planet(3.176146697, 1021.3285546211),
        planet(1.753470314, 628.3075849991),
        planet(6.203480913, 334.0612426700),
        planet(0.599546497, 52.9690962641),
        planet(0.874016757, 21.3299104960),
        planet(5.481293872, 7.4781598567),
        planet(5.311886287, 3.8133035638),
        (0.024381750 + 0.00000538691 * t) * t,
    ];
    function_result("frames::cio::fundamental_arguments", || json!({"input":{"centuries_tt":t},"output":{"arguments_rad":args}}));
    args
}
