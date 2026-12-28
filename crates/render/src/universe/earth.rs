//! A local, Earth-fixed view for clients receiving body-fixed positions.
//! Reuse the native camera, ray/ellipsoid hit test and UV convention.
//! No orbit propagation, EOP rotation, lighting model or access inference.
use super::{Camera3d, CameraView, StateQuality, UniverseError, WorldBody, geometry::intersect};
use stkcraft_math::{Mat3, Vec3, WGS84_A_KM, WGS84_F};
use stkcraft_trace::{function_result, json};

pub struct EarthViewport {
    view: CameraView,
    earth: WorldBody,
}

impl EarthViewport {
    /// A square render target centred on Earth. Camera angles are relative
    /// to ECEF axes. Never carry an inertial rotation or pan into this view.
    pub fn new(camera: &Camera3d, size: u32) -> Result<Self, UniverseError> {
        let result = Self::with_size(camera, size, size);
        function_result("render::EarthViewport::new", || {
            json!({"input":{"frame":"ECEF","size_px":size,"distance_km":camera.distance_km,"yaw_rad":camera.yaw,"pitch_rad":camera.pitch},
            "output":{"ready":result.is_ok()},"error":result.is_err()})
        });
        result
    }

    /// Keep the square camera's framing on the shorter axis. Both rays
    /// and ECEF anchors use the very same rectangular projection.
    pub fn with_size(camera: &Camera3d, width: u32, height: u32) -> Result<Self, UniverseError> {
        let mut fixed = camera.clone();
        fixed.reference = Mat3::IDENTITY;
        fixed.offset = Vec3::ZERO;
        let result = Self::from_fixed(&fixed, width, height);
        function_result("render::EarthViewport::with_size", || {
            json!({"input":{"frame":"ECEF","width_px":width,"height_px":height,"distance_km":camera.distance_km},
                "output":{"ready":result.is_ok()},"error":result.is_err()})
        });
        result
    }

    /// Render an explicitly Earth-fixed pose, including its pan. Reject
    /// a foreign reference instead of interpreting an ICRF offset as ECEF.
    pub fn from_fixed(camera: &Camera3d, width: u32, height: u32) -> Result<Self, UniverseError> {
        let result = (|| {
            // Preserve the 4 MiB pixel allocation ceiling of the original square target.
            if !(16..=2048).contains(&width) || !(16..=2048).contains(&height) || width * height > 1024 * 1024 || camera.distance_km <= WGS84_A_KM {
                return Err(UniverseError::Invalid("invalid fixed Earth viewport".into()));
            }
            if camera.target != "earth" || camera.reference != Mat3::IDENTITY {
                return Err(UniverseError::Invalid("expected an Earth-fixed camera".into()));
            }
            let view = camera.view_at(Vec3::ZERO, width, height)?;
            if view.eye.norm() <= WGS84_A_KM {
                return Err(UniverseError::Invalid("camera inside the Earth".into()));
            }
            Ok(Self {
                view,
                earth: WorldBody {
                    id: "earth",
                    name: "Earth",
                    parent: None,
                    position: Vec3::ZERO,
                    radii: Vec3::new(WGS84_A_KM, WGS84_A_KM, WGS84_A_KM * (1. - WGS84_F)),
                    body_to_icrf: None,
                    quality: StateQuality::Analytic,
                    color: [0, 0, 0],
                },
            })
        })();
        function_result("render::EarthViewport::from_fixed", || {
            json!({
            "input":{"frame":"ECEF","width_px":width,"height_px":height,"distance_km":camera.distance_km,"offset_km":[camera.offset.x,camera.offset.y,camera.offset.z],"yaw_rad":camera.yaw,"pitch_rad":camera.pitch},
            "output":{"ready":result.is_ok()},"error":result.is_err()})
        });
        result
    }

    /// Normalized viewport coordinates. Cull hidden and off-screen anchors.
    pub fn anchor(&self, position_km: Vec3) -> Option<(f64, f64)> {
        let result = (|| {
            let (x, y, _) = self.view.project(position_km)?;
            let displacement = position_km - self.view.eye;
            let ray = displacement.normalized()?;
            if intersect(&self.earth, self.view.eye, ray).is_some_and(|d| d + 1e-6 < displacement.norm()) {
                return None;
            }
            let (w, h) = (f64::from(self.view.width), f64::from(self.view.height));
            ((0.0..=w).contains(&x) && (0.0..=h).contains(&y)).then_some((x / w, y / h))
        })();
        function_result("render::EarthViewport::anchor", || {
            json!({
            "input":{"frame":"ECEF","position_km":[position_km.x,position_km.y,position_km.z],"width_px":self.view.width,"height_px":self.view.height},
            "output":{"normalized_xy":result,"visible":result.is_some()},"error":!super::camera::finite(position_km)})
        });
        result
    }

    /// Bounded CPU presentation for WebAssembly without a WebGPU device.
    /// The texture is the attributed repository asset, never a project path.
    /// View-dependent rim shading is illustrative, independent of solar time.
    pub fn rgba(&self) -> Result<Vec<u8>, UniverseError> {
        let result = (|| {
            let map = image::load_from_memory_with_format(include_bytes!("../../assets/textures/earth.jpg"), image::ImageFormat::Jpeg)?.to_rgb8();
            // Match the GPU sampler (repeat longitude, clamp latitude).
            // One border texel at each side lets the image library blend
            // across the date line without introducing a vertical seam.
            let w = map.width();
            let h = map.height();
            let last = w.checked_sub(1).ok_or_else(|| UniverseError::Invalid("empty Earth texture".into()))?;
            let mut wrapped = image::RgbImage::new(w.saturating_add(2), h);
            image::imageops::replace(&mut wrapped, &map, 1, 0);
            for (src, dst) in [(last, 0), (0, i64::from(w) + 1)] {
                let edge = image::imageops::crop_imm(&map, src, 0, 1, h);
                image::imageops::replace(&mut wrapped, &*edge, dst, 0);
            }
            let (w_px, h_px) = (self.view.width, self.view.height);
            let mut pixels = Vec::with_capacity((w_px * h_px * 4) as usize);
            for y in 0..h_px {
                for x in 0..w_px {
                    let ray = self.view.ray(f64::from(x) + 0.5, f64::from(y) + 0.5);
                    let Some(d) = intersect(&self.earth, self.view.eye, ray) else {
                        pixels.extend_from_slice(&[0; 4]);
                        continue;
                    };
                    let p = self.view.eye + ray * d;
                    let u = 0.5 + p.y.atan2(p.x) / std::f64::consts::TAU;
                    let lat = (p.z / (1. - WGS84_F)).atan2(p.x.hypot(p.y));
                    let v = 0.5 - lat / std::f64::consts::PI;
                    if !u.is_finite() || !v.is_finite() {
                        return Err(UniverseError::Invalid("invalid Earth texture coordinates".into()));
                    }
                    let x = f64::from(w) * u + 0.5;
                    let y = (f64::from(h) * v - 0.5).clamp(0., f64::from(h.saturating_sub(1)));
                    let rgb = image::imageops::interpolate_bilinear(&wrapped, x as f32, y as f32)
                        .ok_or_else(|| UniverseError::Invalid("Earth texture unavailable".into()))?;
                    let rim = (1. + p.dot(ray) / WGS84_A_KM).clamp(0., 1.).powi(3);
                    for (component, blue) in rgb.0.into_iter().zip([102., 177., 255.]) {
                        pixels.push((f64::from(component) * (1. - 0.5 * rim) + blue * rim).clamp(0., 255.) as u8);
                    }
                    pixels.push(255);
                }
            }
            Ok(pixels)
        })();
        function_result("render::EarthViewport::rgba", || {
            json!({
            "input":{"frame":"ECEF","texture":"earth.jpg","filter":"linear","width_px":self.view.width,"height_px":self.view.height,"eye_km":[self.view.eye.x,self.view.eye.y,self.view.eye.z]},
            "output":{"bytes":result.as_ref().ok().map(Vec::len)},"error":result.is_err()})
        });
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_navigation_handles_units_pan_limits_and_invalid_poses() {
        use super::super::{CameraButton, CameraInput, WheelUnit};
        use std::sync::{Arc, Mutex};
        #[derive(Default)]
        struct Audit(Mutex<Vec<stkcraft_trace::Value>>);
        impl stkcraft_trace::Sink for Audit {
            fn debug_enabled(&self) -> bool {
                true
            }
            fn record_debug(&self, _: &'static str, v: stkcraft_trace::Value) {
                self.0.lock().unwrap().push(v);
            }
        }
        let audit = Arc::new(Audit::default());
        let mut camera = Camera3d::default();
        let start = camera.distance_km;
        assert!(camera.navigate(CameraInput::Closer).unwrap());
        let near = camera.distance_km;
        assert!(near < start);
        for (unit, up) in [(WheelUnit::Point, 100.), (WheelUnit::Line, 3.), (WheelUnit::Page, 1.)] {
            camera.navigate(CameraInput::Home).unwrap();
            assert!(camera.navigate(CameraInput::Wheel { unit, up }).unwrap());
            assert_eq!(camera.distance_km, near);
            assert!(!camera.navigate(CameraInput::Wheel { unit, up: 0. }).unwrap());
            assert!(camera.navigate(CameraInput::Wheel { unit, up: -up }).unwrap());
            assert!((camera.distance_km - start).abs() < 1e-9);
        }
        // Keep both outcomes inside the per-function DEBUG record budget.
        let guard = stkcraft_trace::install(audit.clone());
        let drag = |button, dy_pt| CameraInput::Drag { button, dx_pt: 0., dy_pt, width_pt: 540, height_pt: 960 };
        camera.navigate(CameraInput::Home).unwrap();
        assert!(camera.navigate(drag(CameraButton::Secondary, 80.)).unwrap());
        assert_eq!(camera.distance_km, near);
        let fixed = EarthViewport::from_fixed(&camera, 540, 960).unwrap();
        let point = fixed.view.target;
        camera.navigate(drag(CameraButton::Middle, 32.)).unwrap();
        let panned = EarthViewport::from_fixed(&camera, 540, 960).unwrap();
        assert!((panned.view.project(point).unwrap().1 - 512.).abs() < 1e-9);
        let before = (camera.yaw, camera.pitch, camera.distance_km, camera.offset);
        for input in [
            drag(CameraButton::Primary, f64::INFINITY),
            drag(CameraButton::Secondary, 65537.),
            drag(CameraButton::Middle, f64::NAN),
            CameraInput::Aim { relative_km: Vec3::ZERO },
            CameraInput::Wheel { unit: WheelUnit::Point, up: f64::NAN },
        ] {
            assert!(camera.navigate(input).is_err());
            assert_eq!((camera.yaw, camera.pitch, camera.distance_km, camera.offset), before);
        }
        camera.pan(0., 1., 0, 0);
        assert_eq!(camera.offset, before.3);
        camera.navigate(CameraInput::Home).unwrap();
        camera.navigate(drag(CameraButton::Secondary, 65536.)).unwrap();
        assert_eq!(camera.distance_km, WGS84_A_KM * 1.02);
        assert!(EarthViewport::from_fixed(&camera, 540, 960).is_ok());
        camera.target = "private-object-name".into();
        assert!(EarthViewport::from_fixed(&camera, 540, 960).is_err());
        camera.distance_km = f64::NAN;
        assert!(camera.navigate(CameraInput::Further).is_err());
        assert!(camera.navigate(CameraInput::Home).unwrap());
        let view = EarthViewport::from_fixed(&camera, 540, 960).unwrap().view;
        camera.offset = view.forward * camera.distance_km;
        assert!(EarthViewport::from_fixed(&camera, 540, 960).is_err());
        assert!(camera.navigate(CameraInput::Closer).is_err());
        assert_eq!(camera.distance_km, start);
        drop(guard);
        let records = audit.0.lock().unwrap();
        for name in ["render::Camera3d::pan", "render::Camera3d::navigate", "render::EarthViewport::from_fixed"] {
            for rejected in [true, false] {
                assert!(
                    records.iter().any(|r| r["function"] == name && r["error"] == rejected && r["input"].is_object() && r["output"].is_object()),
                    "{name} {rejected}"
                );
            }
        }
        assert!(!json!(*records).to_string().contains("private-object-name"));
    }

    #[test]
    fn earth_and_native_projection_agree_in_portrait_and_landscape() {
        let mut camera = Camera3d::default();
        // The equator on the WGS84 semi-major axis is a geometry identity.
        camera.yaw = 0.;
        camera.pitch = 0.;
        for (w, h) in [(540, 960), (960, 540)] {
            let earth = EarthViewport::with_size(&camera, w, h).unwrap();
            let native = camera.view_at(Vec3::ZERO, w, h).unwrap();
            for (x, y) in [(0., 0.), (w as f64, 0.), (0., h as f64)] {
                assert!((native.ray(x, y) - earth.view.ray(x, y)).norm() < 1e-14, "{w}x{h} at {x},{y}");
            }
        }
    }

    #[test]
    fn cpu_equator_uses_linear_texels_across_the_antimeridian() {
        let map = image::load_from_memory(include_bytes!("../../assets/textures/earth.jpg")).unwrap().to_rgb8();
        let mut cam = Camera3d::default();
        cam.pitch = 0.;
        let w = map.width();
        let h = map.height();
        assert_eq!((w % 2, h % 2), (0, 0));
        for (yaw, left, right) in [(0., w / 2 - 1, w / 2), (std::f64::consts::PI, w - 1, 0)] {
            cam.yaw = yaw;
            let earth = EarthViewport::with_size(&cam, 129, 97).unwrap();
            let rgba = earth.rgba().unwrap();
            let center = 4 * (48 * 129 + 64);
            for channel in 0..3 {
                let mut sum = 0i32;
                for x in [left, right] {
                    for y in [h / 2 - 1, h / 2] {
                        sum += i32::from(map.get_pixel(x, y)[channel]);
                    }
                }
                // At the equator and the centre of an odd target, incidence is
                // normal. Each of the four adjacent texels contributes 1/4.
                assert!((4 * i32::from(rgba[center + channel]) - sum).abs() <= 2, "yaw {yaw}, channel {channel}");
            }
        }
    }

    #[test]
    fn rectangular_earth_keeps_the_short_axis_scale_and_renders_outside_the_old_square() {
        let mut cam = Camera3d::default();
        cam.yaw = 0.;
        cam.pitch = 0.;
        let surface = Vec3::new(WGS84_A_KM, 0., 0.);
        for (w, h) in [(160, 96), (96, 160)] {
            let frame = EarthViewport::with_size(&cam, w, h).unwrap();
            assert_eq!(frame.anchor(surface), Some((0.5, 0.5)));
            assert_eq!(frame.anchor(surface * -1.), None);
            let square = EarthViewport::new(&cam, 96).unwrap();
            let pixels = frame.rgba().unwrap();
            assert_eq!(pixels.len(), (w * h * 4) as usize);
            for y in 0..96 {
                let start = (y + (h - 96) / 2) * w + (w - 96) / 2;
                let row = &pixels[(start * 4) as usize..((start + 96) * 4) as usize];
                let middle = square.view.ray(48.5, f64::from(y) + 0.5);
                let center = frame.view.ray(f64::from(w) * 0.5 + 0.5, f64::from(y + (h - 96) / 2) + 0.5);
                assert!((middle - center).norm() < 1e-12);
                assert_eq!(row[48 * 4 + 3] != 0, intersect(&square.earth, square.view.eye, middle).is_some());
            }
        }
        cam.distance_km = 9000.;
        let wide = EarthViewport::with_size(&cam, 160, 96).unwrap();
        let pixels = wide.rgba().unwrap();
        for x in [0, 159] {
            let ray = wide.view.ray(f64::from(x) + 0.5, 48.5);
            let p = wide.view.eye + ray * intersect(&wide.earth, wide.view.eye, ray).unwrap();
            let (u, v) = wide.anchor(p).unwrap();
            assert!((160. * u - f64::from(x) - 0.5).abs() < 1e-9 && (96. * v - 48.5).abs() < 1e-9);
            assert_eq!(pixels[((48 * 160 + x) * 4 + 3) as usize], 255);
        }
        for (w, h) in [(0, 256), (96, 15), (2049, 32), (1024, 1025), (u32::MAX, u32::MAX)] {
            assert!(EarthViewport::with_size(&cam, w, h).is_err());
        }
    }

    #[test]
    fn earth_anchors_follow_the_camera_and_the_wgs84_limb() {
        let mut cam = Camera3d::default();
        cam.yaw = 0.;
        cam.pitch = 0.;
        let earth = EarthViewport::new(&cam, 96).unwrap();
        let surface = Vec3::new(WGS84_A_KM, 0., 0.);
        assert_eq!(earth.anchor(surface), Some((0.5, 0.5)));
        assert_eq!(earth.anchor(surface * -1.), None);
        assert_eq!(earth.anchor(Vec3::new(f64::NAN, 0., 0.)), None);
        let pixels = earth.rgba().unwrap();
        assert_eq!(pixels.len(), 96 * 96 * 4);
        assert_eq!(pixels[3], 0);
        assert_eq!(pixels[4 * (48 * 96 + 48) + 3], 255);
        cam.yaw = std::f64::consts::PI;
        let other = EarthViewport::new(&cam, 96).unwrap();
        assert!(other.anchor(surface * -1.).is_some());
        assert!(other.anchor(surface).is_none());
        assert_ne!(pixels, other.rgba().unwrap());
        assert!(EarthViewport::new(&cam, 1025).is_err());
        cam.pitch = f64::NAN;
        assert!(EarthViewport::new(&cam, 96).is_err());
    }
}
