//! One physical scene, camera and depth pipeline for every celestial focus.

mod camera;
mod geometry;
mod gpu;
mod world;
pub use camera::{Camera3d, CameraView};
pub use geometry::{Anchor, DrawBatch, PreparedFrame, Vertex, prepare};
pub use gpu::GpuRenderer;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
use thiserror::Error;
pub use world::{AnchorKind, Path3d, WorldBody, WorldObject, WorldSnapshot};

pub use stkcraft_ephem::spice::et_from_tai;
pub use stkcraft_ephem::universe::StateQuality;
pub use stkcraft_ephem::universe::{NodeKind, node, nodes};

#[derive(Debug, Error)]
pub enum UniverseError {
    #[error("invalid scene: {0}")]
    Invalid(String),
    #[error("GPU: {0}")]
    Gpu(String),
    #[error(transparent)]
    Image(#[from] image::ImageError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

#[cfg(not(target_arch = "wasm32"))]
pub fn render_png(
    world: &WorldSnapshot,
    camera: &Camera3d,
    width: u32,
    height: u32,
    selected: Option<&str>,
    path: &Path,
) -> Result<(), UniverseError> {
    let frame = prepare(world, camera, width, height, selected)?;
    pollster::block_on(gpu::render_offscreen(&frame, width, height, path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SceneOptions;
    use stkcraft_math::Vec3;
    use stkcraft_scenario::Scenario;

    #[test]
    fn overview_presets_do_not_impose_physical_zoom_walls() {
        let world = WorldSnapshot::build(&Scenario::sample(), 0.0, &SceneOptions::new()).unwrap();
        let mut camera = Camera3d::default();
        camera.focus("solar-system", &world).unwrap();
        camera.dolly(100.0);
        assert!(camera.view(&world, 800, 600).unwrap().distance < 149_597_870.7);
    }

    #[test]
    fn camera_projection_and_ray_share_one_world() {
        let snapshot = WorldSnapshot::build(&Scenario::sample(), 0.0, &SceneOptions::new()).unwrap();
        let mut camera = Camera3d::default();
        camera.focus("earth", &snapshot).unwrap();
        let view = camera.view(&snapshot, 800, 600).unwrap();
        let position = view.target + view.right * 100.0;
        let point = view.project(position).unwrap();
        let ray = view.ray(point.0, point.1);
        assert!(ray.cross((position - view.eye).normalized().unwrap()).norm() < 1e-9);
        assert!(view.project(view.eye - view.forward * 100.0).is_none());
    }

    #[test]
    fn all_focus_presets_use_the_same_camera_and_physical_hierarchy() {
        let snapshot = WorldSnapshot::build(&Scenario::sample(), 0.0, &SceneOptions::new()).unwrap();
        let mut camera = Camera3d::default();
        for id in ["milky-way", "solar-system", "sun", "earth", "moon", "jupiter", "titan"] {
            camera.focus(id, &snapshot).unwrap();
            assert_eq!(camera.target, id);
            assert!(camera.distance_km.is_finite() && camera.distance_km > 0.0);
        }
        assert!(camera.focus("missing", &snapshot).is_err());
    }

    #[test]
    fn floating_origin_preserves_local_detail() {
        let origin = Vec3::new(4.5e9, -3.0e9, 1.0e9);
        let delta = Vec3::new(0.25, -0.5, 1.0);
        let local = (origin + delta) - origin;
        assert!((local - delta).norm() < 1e-9);
    }
}
