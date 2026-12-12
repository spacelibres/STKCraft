//! Camera-relative f64 geometry. No celestial positions are stored in screen coordinates.
use super::{UniverseError, WorldSnapshot};
use stkcraft_math::{Mat3, Vec3};

#[derive(Clone, Debug)]
pub struct Camera3d {
    pub reference: Mat3,
    pub target: String,
    pub distance_km: f64,
    pub yaw: f64,
    pub pitch: f64,
    pub offset: Vec3,
    minimum_distance: f64,
}
impl Default for Camera3d {
    fn default() -> Self {
        let __trace = stkcraft_trace::begin("render::camera::default", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| Self {
            reference: Mat3::IDENTITY,
            target: "earth".into(),
            distance_km: 25_512.548,
            yaw: 5.08,
            pitch: 0.35,
            offset: Vec3::ZERO,
            minimum_distance: 6505.7,
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            stkcraft_trace::json!({"distance_km":value.distance_km,"yaw_rad":value.yaw,"pitch_rad":value.pitch,"reference":value.reference.m})
        });
        __result
    }
}
impl Camera3d {
    pub fn focus(&mut self, id: &str, world: &WorldSnapshot) -> Result<(), UniverseError> {
        let __trace = stkcraft_trace::begin(
            "render::camera::focus",
            || stkcraft_trace::json!({"target_redacted":true,"distance_km":self.distance_km,"world_bodies":world.bodies.len()} ),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let (_, radius) = world.focus(id)?;
            self.target = id.to_owned();
            if id == "milky-way" {
                self.yaw = 3.0 * std::f64::consts::FRAC_PI_2;
                self.pitch = 1.15;
            }
            // The default framing must include Saturn's rings as well as the globe.
            let extent = if id == "saturn" { radius.max(super::geometry::SATURN_RING_OUTER_KM) } else { radius };
            self.distance_km = extent * 4.0;
            self.minimum_distance = world.body(id).map(|body| body.radii.x * 1.02).unwrap_or(1e-8);
            self.offset = Vec3::ZERO;
            Ok(())
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(()) => {
                    stkcraft_trace::json!({"status":"ok","distance_km":self.distance_km,"yaw_rad":self.yaw,"pitch_rad":self.pitch,"reference":self.reference.m})
                }
                Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }
    pub fn set_reference(&mut self, frame: crate::DisplayFrame, world: &WorldSnapshot) -> Result<(), UniverseError> {
        let __trace = stkcraft_trace::begin(
            "render::camera::set_reference",
            || stkcraft_trace::json!({"frame":format!("{:?}",frame),"world_bodies":world.bodies.len()}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if frame == crate::DisplayFrame::BodyFixed {
                let body = world
                    .body(&self.target)
                    .or_else(|| world.objects.iter().find(|o| o.id == self.target).and_then(|o| world.body(&o.parent)))
                    .ok_or_else(|| UniverseError::Invalid(format!("{} has no body-fixed attitude", self.target)))?;
                self.reference = body.body_to_icrf.ok_or_else(|| UniverseError::Invalid(format!("{} attitude unavailable", body.name)))?;
                return Ok(());
            }
            let source = crate::engine_frame(frame);
            let mut axes = [Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 0.0, 1.0)];
            for axis in &mut axes {
                *axis = stkcraft_frames::transform(source, stkcraft_frames::Frame::Icrf, *axis, world.time, &world.eop)
                    .map_err(|e| UniverseError::Invalid(e.to_string()))?;
            }
            self.reference = Mat3 { m: [[axes[0].x, axes[1].x, axes[2].x], [axes[0].y, axes[1].y, axes[2].y], [axes[0].z, axes[1].z, axes[2].z]] };
            Ok(())
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(()) => {
                    stkcraft_trace::json!({"status":"ok","distance_km":self.distance_km,"yaw_rad":self.yaw,"pitch_rad":self.pitch,"reference":self.reference.m})
                }
                Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }
    pub fn orbit(&mut self, dx: f64, dy: f64) {
        let __trace = stkcraft_trace::begin(
            "render::camera::orbit",
            || stkcraft_trace::json!({"dx":stkcraft_trace::number(dx),"dy":stkcraft_trace::number(dy),"yaw_rad":self.yaw,"pitch_rad":self.pitch}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if dx.is_finite() && dy.is_finite() {
                self.yaw = (self.yaw - dx * 0.006).rem_euclid(std::f64::consts::TAU);
                self.pitch = (self.pitch + dy * 0.006).clamp(-1.55, 1.55);
            }
        })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            stkcraft_trace::json!({"yaw_rad":self.yaw,"pitch_rad":self.pitch})
        });
        __result
    }
    pub fn dolly(&mut self, amount: f64) {
        let __trace = stkcraft_trace::begin(
            "render::camera::dolly",
            || stkcraft_trace::json!({"amount":stkcraft_trace::number(amount),"distance_km":self.distance_km}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if amount.is_finite() {
                self.distance_km = (self.distance_km * (-amount.clamp(-100.0, 100.0) * 0.15).exp()).clamp(self.minimum_distance, 1e23);
            }
        })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            stkcraft_trace::json!({"distance_km":self.distance_km})
        });
        __result
    }
    pub fn pan(&mut self, dx: f64, dy: f64, _width: u32, height: u32) {
        let __trace = stkcraft_trace::begin(
            "render::camera::pan",
            || stkcraft_trace::json!({"dx":stkcraft_trace::number(dx),"dy":stkcraft_trace::number(dy),"height":height,"offset_km":[self.offset.x,self.offset.y,self.offset.z]}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if !dx.is_finite() || !dy.is_finite() {
                return;
            }
            let (right, up, _) = basis(self.yaw, self.pitch);
            let right = self.reference.mul_vec(right);
            let up = self.reference.mul_vec(up);
            let km_per_pixel = 2.0 * self.distance_km * (std::f64::consts::PI / 8.0).tan() / f64::from(height.max(1));
            self.offset = self.offset + right * (-dx * km_per_pixel) + up * (dy * km_per_pixel);
        })();
        stkcraft_trace::finish(__trace, || {
            let _value = &__result;
            stkcraft_trace::json!({"offset_km":[self.offset.x,self.offset.y,self.offset.z]})
        });
        __result
    }
    pub fn view(&self, world: &WorldSnapshot, width: u32, height: u32) -> Result<CameraView, UniverseError> {
        let __trace = stkcraft_trace::begin(
            "render::camera::view",
            || stkcraft_trace::json!({"width":width,"height":height,"distance_km":self.distance_km,"yaw_rad":self.yaw,"pitch_rad":self.pitch,"target_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if width == 0 || height == 0 || width > 8192 || height > 8192 || u64::from(width) * u64::from(height) > 33_554_432 {
                return Err(UniverseError::Invalid("viewport exceeds bounded render size".into()));
            }
            if !self.distance_km.is_finite() || self.distance_km <= 0.0 || !self.yaw.is_finite() || !self.pitch.is_finite() || !finite(self.offset) {
                return Err(UniverseError::Invalid("non-finite camera".into()));
            }
            let (position, _) = world.focus(&self.target)?;
            let distance = self.distance_km.max(self.minimum_distance);
            let (right, up, forward) = basis(self.yaw, self.pitch);
            let right = self.reference.mul_vec(right);
            let up = self.reference.mul_vec(up);
            let forward = self.reference.mul_vec(forward);
            let target = position + self.offset;
            Ok(CameraView {
                target,
                eye: target - forward * distance,
                right,
                up,
                forward,
                width,
                height,
                distance,
                near: (distance * 1e-6).max(1e-8),
                tan_half_fov: (std::f64::consts::PI / 8.0).tan(),
            })
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            match value {
                Ok(v) => {
                    stkcraft_trace::json!({"status":"ok","eye_km":[v.eye.x,v.eye.y,v.eye.z],"target_km":[v.target.x,v.target.y,v.target.z],"distance_km":v.distance,"near":v.near})
                }
                Err(e) => stkcraft_trace::json!({"status":"error","kind":format!("{:?}",std::mem::discriminant(e))}),
            }
        });
        __result
    }
}
fn basis(yaw: f64, pitch: f64) -> (Vec3, Vec3, Vec3) {
    let __trace = stkcraft_trace::begin("render::camera::basis", || stkcraft_trace::json!({"yaw_rad":yaw,"pitch_rad":pitch}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let radial = Vec3::new(pitch.cos() * yaw.cos(), pitch.cos() * yaw.sin(), pitch.sin());
        let forward = radial * -1.0;
        let right = Vec3::new(-yaw.sin(), yaw.cos(), 0.0);
        (right, right.cross(forward), forward)
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"right":[value.0.x,value.0.y,value.0.z],"up":[value.1.x,value.1.y,value.1.z],"forward":[value.2.x,value.2.y,value.2.z]})
    });
    __result
}
pub(crate) fn finite(v: Vec3) -> bool {
    let __trace = stkcraft_trace::begin("render::camera::finite", || stkcraft_trace::json!({"vector":[v.x,v.y,v.z]}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| v.x.is_finite() && v.y.is_finite() && v.z.is_finite())();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        stkcraft_trace::json!({"finite":value})
    });
    __result
}
#[derive(Clone, Debug)]
pub struct CameraView {
    pub target: Vec3,
    pub eye: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub forward: Vec3,
    pub width: u32,
    pub height: u32,
    pub distance: f64,
    pub near: f64,
    pub tan_half_fov: f64,
}
impl CameraView {
    pub fn clip(&self, p: Vec3) -> [f32; 4] {
        let __trace = stkcraft_trace::begin(
            "render::camera::clip",
            || stkcraft_trace::json!({"point_km":[p.x,p.y,p.z],"eye_km":[self.eye.x,self.eye.y,self.eye.z],"distance_km":self.distance}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            // Subtract the floating origin before any f32 conversion. Reverse infinite depth
            // avoids losing nearby surfaces when the same scene includes distant planets.
            let v = p - self.eye;
            let aspect = f64::from(self.width) / f64::from(self.height);
            [
                (v.dot(self.right) / (self.tan_half_fov * aspect) / self.distance) as f32,
                (v.dot(self.up) / self.tan_half_fov / self.distance) as f32,
                (self.near / self.distance) as f32,
                (v.dot(self.forward) / self.distance) as f32,
            ]
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            stkcraft_trace::json!({"clip":value})
        });
        __result
    }
    pub fn project(&self, p: Vec3) -> Option<(f64, f64, f64)> {
        let __trace = stkcraft_trace::begin(
            "render::camera::project",
            || stkcraft_trace::json!({"point_km":[p.x,p.y,p.z],"eye_km":[self.eye.x,self.eye.y,self.eye.z],"width":self.width,"height":self.height}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let v = p - self.eye;
            let z = v.dot(self.forward);
            if !finite(v) || z <= self.near {
                return None;
            }
            let x = v.dot(self.right) / (z * self.tan_half_fov) * f64::from(self.height) / f64::from(self.width);
            let y = v.dot(self.up) / (z * self.tan_half_fov);
            if x.abs() > 1.05 || y.abs() > 1.05 {
                return None;
            }
            Some(((x + 1.0) * 0.5 * f64::from(self.width), (1.0 - y) * 0.5 * f64::from(self.height), z))
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            stkcraft_trace::json!({"projected":value})
        });
        __result
    }
    pub fn ray(&self, x: f64, y: f64) -> Vec3 {
        let __trace = stkcraft_trace::begin(
            "render::camera::ray",
            || stkcraft_trace::json!({"x":stkcraft_trace::number(x),"y":stkcraft_trace::number(y),"width":self.width,"height":self.height}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let nx = (2.0 * x / f64::from(self.width) - 1.0) * self.tan_half_fov * f64::from(self.width) / f64::from(self.height);
            let ny = (1.0 - 2.0 * y / f64::from(self.height)) * self.tan_half_fov;
            (self.forward + self.right * nx + self.up * ny).normalized().unwrap_or(self.forward)
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            stkcraft_trace::json!({"direction":[value.x,value.y,value.z]})
        });
        __result
    }
}
