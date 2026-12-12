//! Small, dependency-free vector/matrix/quaternion maths used by every crate.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub const DEG: f64 = std::f64::consts::PI / 180.0;
pub const RAD: f64 = 180.0 / std::f64::consts::PI;
pub const WGS84_A_KM: f64 = 6378.137;
pub const WGS84_F: f64 = 1.0 / 298.257_223_563;
pub const WGS84_MU_KM3_S2: f64 = 398_600.441_8;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }
    pub const ZERO: Self = Self::new(0.0, 0.0, 0.0);

    pub fn dot(self, other: Self) -> f64 {
        stkcraft_trace::function(
            "Vec3::dot",
            || serde_json::json!({"self":[self.x,self.y,self.z],"other":[other.x,other.y,other.z]}),
            || self.x * other.x + self.y * other.y + self.z * other.z,
            |value| serde_json::json!({"value":value}),
        )
    }
    pub fn cross(self, other: Self) -> Self {
        stkcraft_trace::function(
            "Vec3::cross",
            || serde_json::json!({"self":[self.x,self.y,self.z],"other":[other.x,other.y,other.z]}),
            || Self::new(self.y * other.z - self.z * other.y, self.z * other.x - self.x * other.z, self.x * other.y - self.y * other.x),
            |value| serde_json::json!({"vector":[value.x,value.y,value.z]}),
        )
    }
    pub fn norm(self) -> f64 {
        stkcraft_trace::function(
            "Vec3::norm",
            || serde_json::json!({"self":[self.x,self.y,self.z]}),
            || self.dot(self).max(0.0).sqrt(),
            |value| serde_json::json!({"value":value}),
        )
    }
    pub fn normalized(self) -> Option<Self> {
        stkcraft_trace::function(
            "Vec3::normalized",
            || serde_json::json!({"self":[self.x,self.y,self.z]}),
            || {
                let n = self.norm();
                if n > 0.0 { Some(Self::new(self.x / n, self.y / n, self.z / n)) } else { None }
            },
            |value| serde_json::json!({"vector":value.map(|v|[v.x,v.y,v.z])}),
        )
    }
    pub fn scale(self, k: f64) -> Self {
        stkcraft_trace::function(
            "Vec3::scale",
            || serde_json::json!({"self":[self.x,self.y,self.z],"factor":k}),
            || Self::new(self.x * k, self.y * k, self.z * k),
            |value| serde_json::json!({"vector":[value.x,value.y,value.z]}),
        )
    }
    pub fn lerp(self, other: Self, t: f64) -> Self {
        stkcraft_trace::function(
            "Vec3::lerp",
            || serde_json::json!({"self":[self.x,self.y,self.z],"other":[other.x,other.y,other.z],"fraction":t}),
            || self.scale(1.0 - t) + other.scale(t),
            |value| serde_json::json!({"vector":[value.x,value.y,value.z]}),
        )
    }
}

impl std::ops::Add for Vec3 {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        stkcraft_trace::function(
            "Vec3::add",
            || serde_json::json!({"self":[self.x,self.y,self.z],"rhs":[rhs.x,rhs.y,rhs.z]}),
            || Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z),
            |value| serde_json::json!({"vector":[value.x,value.y,value.z]}),
        )
    }
}
impl std::ops::Sub for Vec3 {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        stkcraft_trace::function(
            "Vec3::sub",
            || serde_json::json!({"self":[self.x,self.y,self.z],"rhs":[rhs.x,rhs.y,rhs.z]}),
            || Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z),
            |value| serde_json::json!({"vector":[value.x,value.y,value.z]}),
        )
    }
}
impl std::ops::Mul<f64> for Vec3 {
    type Output = Self;
    fn mul(self, rhs: f64) -> Self {
        stkcraft_trace::function(
            "Vec3::mul",
            || serde_json::json!({"self":[self.x,self.y,self.z],"factor":rhs}),
            || self.scale(rhs),
            |value| serde_json::json!({"vector":[value.x,value.y,value.z]}),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat3 {
    pub m: [[f64; 3]; 3],
}

impl Mat3 {
    pub const IDENTITY: Self = Self { m: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] };

    pub fn rot_x(a: f64) -> Self {
        stkcraft_trace::function(
            "Mat3::rot_x",
            || serde_json::json!({"angle_rad":a}),
            || {
                let (s, c) = a.sin_cos();
                Self { m: [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]] }
            },
            |value| serde_json::json!({"matrix":value.m}),
        )
    }
    pub fn rot_y(a: f64) -> Self {
        stkcraft_trace::function(
            "Mat3::rot_y",
            || serde_json::json!({"angle_rad":a}),
            || {
                let (s, c) = a.sin_cos();
                Self { m: [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]] }
            },
            |value| serde_json::json!({"matrix":value.m}),
        )
    }
    pub fn rot_z(a: f64) -> Self {
        stkcraft_trace::function(
            "Mat3::rot_z",
            || serde_json::json!({"angle_rad":a}),
            || {
                let (s, c) = a.sin_cos();
                Self { m: [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]] }
            },
            |value| serde_json::json!({"matrix":value.m}),
        )
    }
    pub fn mul_vec(self, v: Vec3) -> Vec3 {
        stkcraft_trace::function(
            "Mat3::mul_vec",
            || serde_json::json!({"matrix":self.m,"v":[v.x,v.y,v.z]}),
            || {
                Vec3::new(
                    self.m[0][0] * v.x + self.m[0][1] * v.y + self.m[0][2] * v.z,
                    self.m[1][0] * v.x + self.m[1][1] * v.y + self.m[1][2] * v.z,
                    self.m[2][0] * v.x + self.m[2][1] * v.y + self.m[2][2] * v.z,
                )
            },
            |value| serde_json::json!({"vector":[value.x,value.y,value.z]}),
        )
    }
    pub fn transpose(self) -> Self {
        stkcraft_trace::function(
            "Mat3::transpose",
            || serde_json::json!({"matrix":self.m}),
            || {
                let mut out = Self::IDENTITY;
                for (i, row) in out.m.iter_mut().enumerate() {
                    for (j, cell) in row.iter_mut().enumerate() {
                        *cell = self.m[j][i];
                    }
                }
                out
            },
            |value| serde_json::json!({"matrix":value.m}),
        )
    }
    pub fn mul_mat(self, rhs: Self) -> Self {
        stkcraft_trace::function(
            "Mat3::mul_mat",
            || serde_json::json!({"left":self.m,"right":rhs.m}),
            || {
                let mut out = Self::IDENTITY;
                for (i, row) in out.m.iter_mut().enumerate() {
                    for (j, cell) in row.iter_mut().enumerate() {
                        *cell = (0..3).map(|k| self.m[i][k] * rhs.m[k][j]).sum();
                    }
                }
                out
            },
            |value| serde_json::json!({"matrix":value.m}),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat {
    pub w: f64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Quat {
    pub const IDENTITY: Self = Self { w: 1.0, x: 0.0, y: 0.0, z: 0.0 };
    pub fn from_axis_angle(axis: Vec3, angle: f64) -> Option<Self> {
        stkcraft_trace::function(
            "Quat::from_axis_angle",
            || serde_json::json!({"axis":[axis.x,axis.y,axis.z],"angle_rad":angle}),
            || {
                let axis = axis.normalized()?;
                let (s, c) = (angle * 0.5).sin_cos();
                Some(Self { w: c, x: axis.x * s, y: axis.y * s, z: axis.z * s })
            },
            |value| serde_json::json!({"quaternion":value.map(|v|[v.w,v.x,v.y,v.z])}),
        )
    }
    pub fn norm(self) -> f64 {
        stkcraft_trace::function(
            "Quat::norm",
            || serde_json::json!({"self":[self.w,self.x,self.y,self.z]}),
            || (self.w * self.w + self.x * self.x + self.y * self.y + self.z * self.z).max(0.0).sqrt(),
            |value| serde_json::json!({"value":value}),
        )
    }
    pub fn normalized(self) -> Option<Self> {
        stkcraft_trace::function(
            "Quat::normalized",
            || serde_json::json!({"self":[self.w,self.x,self.y,self.z]}),
            || {
                let n = self.norm();
                if n > 0.0 { Some(Self { w: self.w / n, x: self.x / n, y: self.y / n, z: self.z / n }) } else { None }
            },
            |value| serde_json::json!({"quaternion":value.map(|v|[v.w,v.x,v.y,v.z])}),
        )
    }
    pub fn mul_quat(self, rhs: Self) -> Self {
        stkcraft_trace::function(
            "Quat::mul_quat",
            || serde_json::json!({"self":[self.w,self.x,self.y,self.z],"rhs":[rhs.w,rhs.x,rhs.y,rhs.z]}),
            || Self {
                w: self.w * rhs.w - self.x * rhs.x - self.y * rhs.y - self.z * rhs.z,
                x: self.w * rhs.x + self.x * rhs.w + self.y * rhs.z - self.z * rhs.y,
                y: self.w * rhs.y - self.x * rhs.z + self.y * rhs.w + self.z * rhs.x,
                z: self.w * rhs.z + self.x * rhs.y - self.y * rhs.x + self.z * rhs.w,
            },
            |value| serde_json::json!({"quaternion":[value.w,value.x,value.y,value.z]}),
        )
    }
    pub fn rotate(self, v: Vec3) -> Vec3 {
        stkcraft_trace::function(
            "Quat::rotate",
            || serde_json::json!({"self":[self.w,self.x,self.y,self.z],"v":[v.x,v.y,v.z]}),
            || {
                let u = Vec3::new(self.x, self.y, self.z);
                let t = u.cross(v).scale(2.0);
                v + t.scale(self.w) + u.cross(t)
            },
            |value| serde_json::json!({"vector":[value.x,value.y,value.z]}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vec3_cross_right_handed() {
        let __trace = stkcraft_trace::begin("crates::math::src::lib::vec3_cross_right_handed", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let x = Vec3::new(1.0, 0.0, 0.0);
            let y = Vec3::new(0.0, 1.0, 0.0);
            assert!((x.cross(y) - Vec3::new(0.0, 0.0, 1.0)).norm() < 1e-12);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn rotation_keeps_norm() {
        let __trace = stkcraft_trace::begin("crates::math::src::lib::rotation_keeps_norm", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let v = Vec3::new(1.0, 2.0, 3.0);
            let r = Mat3::rot_z(0.7).mul_vec(v);
            assert!((r.norm() - v.norm()).abs() < 1e-12);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }

    #[test]
    fn quat_rotates_axis() {
        let __trace = stkcraft_trace::begin("crates::math::src::lib::quat_rotates_axis", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let q = Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), std::f64::consts::FRAC_PI_2).unwrap();
            let r = q.rotate(Vec3::new(1.0, 0.0, 0.0));
            assert!((r - Vec3::new(0.0, 1.0, 0.0)).norm() < 1e-12);
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
