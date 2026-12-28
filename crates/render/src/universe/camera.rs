//! Camera-relative f64 geometry. No celestial positions are stored in screen coordinates.
use super::{UniverseError, WorldSnapshot};
use stkcraft_math::{Mat3, Vec3, WGS84_A_KM};
use stkcraft_trace::{function_result, json};

#[derive(Clone, Copy, Debug)]
pub enum CameraButton {
    Primary,
    Middle,
    Secondary,
}

#[derive(Clone, Copy, Debug)]
pub enum WheelUnit {
    Point,
    Line,
    Page,
}

/// Host-neutral input. Down is positive for dragging, up is positive for
/// the wheel. All lengths are logical points, independent of raster scale.
#[derive(Clone, Copy, Debug)]
pub enum CameraInput {
    Drag {
        button: CameraButton,
        dx_pt: f64,
        dy_pt: f64,
        width_pt: u32,
        height_pt: u32,
    },
    Wheel {
        unit: WheelUnit,
        up: f64,
    },
    Closer,
    Further,
    /// Return to the default Earth view. A host can then refocus another body.
    Home,
    /// Centre a supplied position in the camera's display axes, keeping the orbit pivot.
    Aim {
        relative_km: Vec3,
    },
}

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
        let camera = Self {
            reference: Mat3::IDENTITY,
            target: "earth".into(),
            distance_km: 4. * WGS84_A_KM,
            yaw: 5.08,
            pitch: 0.35,
            offset: Vec3::ZERO,
            minimum_distance: 1.02 * WGS84_A_KM,
        };
        function_result("render::Camera3d::default", || {
            json!({
                "input":{"target":"earth","radius_km":WGS84_A_KM},
                "output":{"distance_km":camera.distance_km,"min_km":camera.minimum_distance,"yaw_rad":camera.yaw,"pitch_rad":camera.pitch}
            })
        });
        camera
    }
}
impl Camera3d {
    /// One interaction policy for all hosts. Invalid deltas never publish a
    /// partial pose. Ok(false) means no repaint or cancellation of queued focus.
    pub fn navigate(&mut self, input: CameraInput) -> Result<bool, UniverseError> {
        let before = (self.yaw, self.pitch, self.distance_km, self.offset);
        let result = (|| {
            let invalid = || UniverseError::Invalid("invalid camera input or pose".into());
            if !matches!(input, CameraInput::Home)
                && (!self.distance_km.is_finite()
                    || self.distance_km <= 0.
                    || !self.yaw.is_finite()
                    || !self.pitch.is_finite()
                    || !finite(self.offset)
                    || !(0.0..=1e23).contains(&self.minimum_distance))
            {
                return Err(invalid());
            }
            match input {
                CameraInput::Drag { button, dx_pt, dy_pt, width_pt, height_pt } => {
                    if !(1..=65536).contains(&width_pt)
                        || !(1..=65536).contains(&height_pt)
                        || dx_pt.abs() > 65536.
                        || dy_pt.abs() > 65536.
                        || !dx_pt.is_finite()
                        || !dy_pt.is_finite()
                    {
                        return Err(invalid());
                    }
                    if dx_pt == 0. && dy_pt == 0. {
                        return Ok(false);
                    }
                    match button {
                        CameraButton::Primary => self.orbit(dx_pt, dy_pt),
                        CameraButton::Secondary => self.dolly(dy_pt / 80.),
                        CameraButton::Middle => self.pan(dx_pt, dy_pt, width_pt, height_pt),
                    }
                }
                CameraInput::Wheel { unit, up } => {
                    if !up.is_finite() {
                        return Err(invalid());
                    }
                    if up == 0. {
                        return Ok(false);
                    }
                    let steps = match unit {
                        WheelUnit::Point => up / 100.,
                        WheelUnit::Line => up / 3.,
                        WheelUnit::Page => up,
                    };
                    self.dolly(steps.clamp(-8., 8.));
                }
                CameraInput::Closer => self.dolly(1.),
                CameraInput::Further => self.dolly(-1.),
                CameraInput::Aim { relative_km: p } => {
                    let direction = stkcraft_modules::latitudinal_km([p.x, p.y, p.z]).ok_or_else(invalid)?;
                    let distance = direction.radius_km * 1.3;
                    if !distance.is_finite() || distance <= 0. || distance > 1e23 {
                        return Err(invalid());
                    }
                    self.yaw = direction.longitude_rad;
                    self.pitch = direction.latitude_rad;
                    self.offset = Vec3::ZERO;
                    self.distance_km = self.distance_km.max(distance);
                }
                CameraInput::Home => {
                    *self = Self::default();
                    return Ok(true);
                }
            }
            // After an off-centre pan a legal distance from the pivot alone
            // no longer guarantees a viewpoint outside the focus body.
            let eye = self.offset - self.reference.mul_vec(basis(self.yaw, self.pitch).2) * self.distance_km;
            if !finite(eye) || eye.norm() < self.minimum_distance * (1. - 1e-12) {
                (self.yaw, self.pitch, self.distance_km, self.offset) = before;
                return Err(invalid());
            }
            Ok(before != (self.yaw, self.pitch, self.distance_km, self.offset))
        })();
        function_result("render::Camera3d::navigate", || {
            json!({
                "input":{"action":format!("{input:?}"),"axes":"display","aim_provider":"stkcraft-geocalc","before_rad_km":[before.0,before.1,before.2],"min_km":self.minimum_distance},
                "output":{"changed":result.as_ref().ok(),"yaw_rad":self.yaw,"pitch_rad":self.pitch,"distance_km":self.distance_km,
                    "offset_km":[self.offset.x,self.offset.y,self.offset.z]},"error":result.is_err()
            })
        });
        result
    }

    pub fn focus(&mut self, id: &str, world: &WorldSnapshot) -> Result<(), UniverseError> {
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
    }
    pub fn set_reference(&mut self, frame: crate::DisplayFrame, world: &WorldSnapshot) -> Result<(), UniverseError> {
        let result = (|| {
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
                *axis = world
                    .orientation
                    .rotation
                    .transform_at(source, stkcraft_frames::Frame::Icrf, *axis, world.time, |_| {
                        Ok::<_, stkcraft_frames::FrameError>(world.eop.clone())
                    })
                    .map_err(|e| UniverseError::Invalid(e.to_string()))?;
            }
            self.reference = Mat3 { m: [[axes[0].x, axes[1].x, axes[2].x], [axes[0].y, axes[1].y, axes[2].y], [axes[0].z, axes[1].z, axes[2].z]] };
            Ok(())
        })();
        stkcraft_trace::function_result("render::Camera3d::set_reference", || {
            stkcraft_trace::json!({
                "input":{"frame":format!("{frame:?}"),"epoch_tai":world.orientation.epoch_tai,"rotation":world.orientation.rotation.model()},
                "output":result.as_ref().ok().map(|_|self.reference.m),"error":result.is_err()
            })
        });
        result
    }
    pub fn orbit(&mut self, dx: f64, dy: f64) {
        if dx.is_finite() && dy.is_finite() {
            self.yaw = (self.yaw - dx * 0.006).rem_euclid(std::f64::consts::TAU);
            self.pitch = (self.pitch + dy * 0.006).clamp(-1.55, 1.55);
        }
    }
    pub fn dolly(&mut self, amount: f64) {
        if amount.is_finite() {
            self.distance_km = (self.distance_km * (-amount.clamp(-100.0, 100.0) * 0.15).exp()).clamp(self.minimum_distance, 1e23);
        }
    }
    pub fn pan(&mut self, dx: f64, dy: f64, width: u32, height: u32) {
        let previous = self.offset;
        let (right, up, _) = basis(self.yaw, self.pitch);
        let right = self.reference.mul_vec(right);
        let up = self.reference.mul_vec(up);
        let km_per_pixel = 2.0 * self.distance_km * (std::f64::consts::PI / 8.0).tan() / f64::from(width.min(height).max(1));
        let next = previous + right * (-dx * km_per_pixel) + up * (dy * km_per_pixel);
        let valid = width > 0 && height > 0 && finite(next);
        if valid {
            self.offset = next;
        }
        function_result("render::Camera3d::pan", || {
            json!({
                "input":{"delta_pt":[dx,dy],"viewport_pt":[width,height],"distance_km":self.distance_km,"axes":"camera"},
                "output":{"offset_km":[self.offset.x,self.offset.y,self.offset.z]},"error":!valid
            })
        });
    }
    pub fn view(&self, world: &WorldSnapshot, width: u32, height: u32) -> Result<CameraView, UniverseError> {
        let result = world.focus(&self.target).and_then(|(position, _)| self.view_at(position, width, height));
        stkcraft_trace::function_result("render::Camera3d::view", || {
            stkcraft_trace::json!({
            "input":{"width_px":width,"height_px":height,"epoch_tai":world.orientation.epoch_tai,"frame":"ICRF"},
            "output":{"distance_km":result.as_ref().ok().map(|v|v.distance)},"error":result.is_err()})
        });
        result
    }

    pub(super) fn view_at(&self, position: Vec3, width: u32, height: u32) -> Result<CameraView, UniverseError> {
        let result = (|| {
            if width == 0 || height == 0 || width > 8192 || height > 8192 || u64::from(width) * u64::from(height) > 33_554_432 {
                return Err(UniverseError::Invalid("viewport exceeds bounded render size".into()));
            }
            if !finite(position)
                || !self.distance_km.is_finite()
                || self.distance_km <= 0.0
                || !self.yaw.is_finite()
                || !self.pitch.is_finite()
                || !finite(self.offset)
            {
                return Err(UniverseError::Invalid("non-finite camera".into()));
            }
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
                // The short axis always spans 45 degrees. Both GPU and CPU
                // project, pick and shade through this same vertical tangent.
                tan_half_fov: (std::f64::consts::PI / 8.0).tan() * (f64::from(height) / f64::from(width.min(height))),
            })
        })();
        stkcraft_trace::function_result("render::Camera3d::view_at", || {
            stkcraft_trace::json!({
            "input":{"target_km":[position.x,position.y,position.z],"width_px":width,"height_px":height,"yaw_rad":self.yaw,"pitch_rad":self.pitch},
            "output":{"distance_km":result.as_ref().ok().map(|v|v.distance),"vertical_tan_half_fov":result.as_ref().ok().map(|v|v.tan_half_fov)},"error":result.is_err()})
        });
        result
    }
}
fn basis(yaw: f64, pitch: f64) -> (Vec3, Vec3, Vec3) {
    let radial = Vec3::new(pitch.cos() * yaw.cos(), pitch.cos() * yaw.sin(), pitch.sin());
    let forward = radial * -1.0;
    let right = Vec3::new(-yaw.sin(), yaw.cos(), 0.0);
    (right, right.cross(forward), forward)
}
pub(crate) fn finite(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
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
    }
    pub fn project(&self, p: Vec3) -> Option<(f64, f64, f64)> {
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
    }
    pub fn ray(&self, x: f64, y: f64) -> Vec3 {
        let nx = (2.0 * x / f64::from(self.width) - 1.0) * self.tan_half_fov * f64::from(self.width) / f64::from(self.height);
        let ny = (1.0 - 2.0 * y / f64::from(self.height)) * self.tan_half_fov;
        (self.forward + self.right * nx + self.up * ny).normalized().unwrap_or(self.forward)
    }
}
