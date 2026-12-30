//! Instantaneous orbital coordinates and rates from samples of the same pair.
//! Never treat a projected inertial velocity as a rotating derivative.
use super::{Epoch, Frame, Mat3, TimeSpan, Vec3};
use stkcraft_mathlib::formulas::{frames::orbital_axes, num::sampled_rate};
use stkcraft_trace::{function_result, json};

#[derive(Debug, Clone, Copy)]
pub struct Projection {
    pub position_km: [f64; 3],
    pub inertial_velocity_diff_km_s: [f64; 3],
}

#[derive(Debug, Clone, Copy)]
pub struct Sample {
    frame: Frame,
    epoch: Epoch,
    pub ric: Projection,
    pub ntc: Projection,
    pub primary_speed_km_s: f64,
    pub time_difference_s: f64,
    range_km: f64,
    range_rate_km_s: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct Rates {
    pub previous_step_s: Option<f64>,
    pub next_step_s: Option<f64>,
    pub ric_km_s: [f64; 3],
    pub ntc_km_s: [f64; 3],
    pub ric_speed_km_s: f64,
    pub range_km_s: f64,
    pub range_rate_km_s2: f64,
}

impl Sample {
    /// Supply simultaneous Earth-relative inertial states and the matching
    /// target-minus-primary values from the common geometric state provider.
    pub fn project(
        frame: Frame,
        epoch: Epoch,
        primary: ([f64; 3], [f64; 3]),
        delta: ([f64; 3], [f64; 3]),
        range_km: f64,
        range_rate_km_s: f64,
    ) -> Option<Self> {
        let result = (|| {
            if !matches!(frame, Frame::Icrf | Frame::Gcrf | Frame::J2000) || !range_km.is_finite() || range_km <= 0. || !range_rate_km_s.is_finite() {
                return None;
            }
            let (ric, ntc, speed) = orbital_axes(primary.0, primary.1)?;
            let projection = |m| {
                let transform = |[x, y, z]: [f64; 3]| {
                    let v = Mat3 { m }.mul_vec(Vec3::new(x, y, z));
                    [v.x, v.y, v.z]
                };
                let p = transform(delta.0);
                let v = transform(delta.1);
                p.into_iter().chain(v).all(f64::is_finite).then_some(Projection { position_km: p, inertial_velocity_diff_km_s: v })
            };
            let ric = projection(ric)?;
            let time_difference_s = ric.position_km[1] / speed;
            if !time_difference_s.is_finite() {
                return None;
            }
            Some(Self { frame, epoch, ric, ntc: projection(ntc)?, primary_speed_km_s: speed, time_difference_s, range_km, range_rate_km_s })
        })();
        function_result("frames::orbital::Sample::project", || {
            json!({
                "input":{"frame":frame.as_str(),"epoch_tai":epoch,"source":"frames.rotation.orbital","primary_km_km_s":primary,"delta_km_km_s":delta,"range_km":range_km,"range_rate_km_s":range_rate_km_s},
                "output":result.map(|s|json!({"ric_km":s.ric.position_km,"ntc_km":s.ntc.position_km,"time_difference_s":s.time_difference_s})),
                "error":result.is_none().then_some("invalid_projection")
            })
        });
        result
    }

    /// Values at each epoch are already in that epoch's rotating axes.
    /// Subtract integer epochs before conversion, even at a distant epoch.
    pub fn rates(&self, previous: Option<&Self>, next: Option<&Self>) -> Option<Rates> {
        let result = (|| {
            if previous.into_iter().chain(next).any(|x| x.frame != self.frame) {
                return None;
            }
            let elapsed = |a: Epoch, b: Epoch| {
                let ns = b.tai_nanoseconds().checked_sub(a.tai_nanoseconds())?;
                (ns > 0).then(|| TimeSpan::from_nanoseconds(ns).seconds_f64())
            };
            let l = match previous {
                Some(s) => Some(elapsed(s.epoch, self.epoch)?),
                None => None,
            };
            let r = match next {
                Some(s) => Some(elapsed(self.epoch, s.epoch)?),
                None => None,
            };
            let slope = |f: &dyn Fn(&Self) -> f64| sampled_rate(l.zip(previous.map(f)), f(self), r.zip(next.map(f)));
            let components = |f: fn(&Self) -> [f64; 3]| Some([slope(&|s| f(s)[0])?, slope(&|s| f(s)[1])?, slope(&|s| f(s)[2])?]);
            let ric_km_s = components(|s| s.ric.position_km)?;
            let [x, y, z] = ric_km_s;
            let ric_speed_km_s = x.hypot(y).hypot(z);
            if !ric_speed_km_s.is_finite() {
                return None;
            }
            Some(Rates {
                previous_step_s: l,
                next_step_s: r,
                ric_km_s,
                ric_speed_km_s,
                ntc_km_s: components(|s| s.ntc.position_km)?,
                range_km_s: slope(&|s| s.range_km)?,
                range_rate_km_s2: slope(&|s| s.range_rate_km_s)?,
            })
        })();
        function_result("frames::orbital::Sample::rates", || {
            json!({
                "input":{"source":"num.difference.sampled","frame":self.frame.as_str(),"epoch_tai":self.epoch,"previous_tai":previous.map(|s|s.epoch),"next_tai":next.map(|s|s.epoch)},
                "output":result.map(|s|json!({"ric_km_s":s.ric_km_s,"ntc_km_s":s.ntc_km_s,"range_km_s":s.range_km_s,"range_rate_km_s2":s.range_rate_km_s2})),
                "error":result.is_none().then_some("invalid_orbital_stencil")
            })
        });
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn co_rotating_pair_has_inertial_difference_but_zero_coordinate_rate() {
        // Synthetic axis permutations and time spacings test algebra
        // only. No trajectory model is implied by these successive rows.
        let make = |ns: i128, x: [f64; 3], y: [f64; 3]| {
            Sample::project(
                Frame::Icrf,
                Epoch::from_tai_nanoseconds(1_000_000_000_000_000_000 + ns),
                (x.map(|a| 8. * a), y.map(|a| 2. * a)),
                (y.map(|a| 4. * a), x.map(|a| -a)),
                4.,
                0.,
            )
            .unwrap()
        };
        let a = make(0, [1., 0., 0.], [0., 1., 0.]);
        let b = make(1, [0., 1., 0.], [-1., 0., 0.]);
        let c = make(4, [-1., 0., 0.], [0., -1., 0.]);
        let d = b.rates(Some(&a), Some(&c)).unwrap();
        assert_eq!(d.previous_step_s, Some(1e-9));
        assert_eq!(d.next_step_s, Some(3e-9));
        assert_eq!(d.ric_km_s, [0.; 3]);
        assert_eq!(d.ntc_km_s, [0.; 3]);
        assert_eq!(d.ric_speed_km_s, 0.);
        assert_eq!(b.ric.inertial_velocity_diff_km_s, [-1., 0., 0.]);
        assert_eq!(b.time_difference_s, 2.);
        assert!(b.rates(None, None).is_none());
        assert!(b.rates(Some(&b), None).is_none());
        assert!(b.rates(None, Some(&a)).is_none());
        assert!(b.rates(Some(&Sample { frame: Frame::J2000, ..a }), None).is_none());
        for frame in [Frame::Ecef, Frame::Icrf] {
            assert!(Sample::project(frame, a.epoch, ([1., 0., 0.], [1., 0., 0.]), ([1.; 3], [0.; 3]), 1., 0.).is_none());
        }
    }
}
