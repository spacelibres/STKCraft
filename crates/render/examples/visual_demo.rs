//! Render a visual demo for review: 3D Earth selection view and 2D access map.

use stkcraft_render::{
    AccessOverlay, Camera, CentralBody, DisplayFrame, SceneOptions, build_map_with_access, build_map_with_options, build_milky_way,
    build_scene_with_options, render_png,
};
use stkcraft_scenario::{Boresight, Scenario, SensorFov};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut scenario = Scenario::sample();
    scenario.add_facility("Goldstone", 35.43, -116.89, 1.0, None)?;
    scenario.add_facility("Madrid", 40.43, -4.25, 0.8, None)?;
    scenario.add_target("Target-A", 39.9, 116.4, 0.0, None)?;
    scenario.add_sensor("Goldstone-Sensor", "Goldstone", 8.0, 315.0, 20.0, None)?;
    scenario.add_sensor_with_fov(
        "Madrid-Track",
        "Madrid",
        SensorFov::Cone { half_angle_deg: 6.0 },
        Boresight::Tracking { target: "ISS (ZARYA)".to_string() },
        None,
    )?;
    let selected = scenario.satellites.first().map(|satellite| satellite.name.clone()).unwrap_or_default();
    let options = SceneOptions::new().selected(&selected);
    let view = build_scene_with_options(&scenario, 0.0, Camera::default(), DisplayFrame::Icrf, CentralBody::Earth, &options, 1280, 800);
    let earth_t6 = build_scene_with_options(&scenario, 360.0, Camera::default(), DisplayFrame::Icrf, CentralBody::Earth, &options, 1280, 800);
    let sun_view = build_scene_with_options(&scenario, 0.0, Camera::default(), DisplayFrame::Icrf, CentralBody::Sun, &options, 1280, 800);
    let milky_way = build_milky_way(&scenario, 0.0, 1280, 800);
    let moon_view = build_scene_with_options(&scenario, 0.0, Camera::default(), DisplayFrame::Icrf, CentralBody::Moon, &options, 1280, 800);
    let overlay = AccessOverlay {
        from: "Goldstone".to_string(),
        to: "ISS (ZARYA)".to_string(),
        windows: vec![(-20.0, 12.0), (45.0, 72.0), (100.0, 125.0)],
        color: [110, 220, 255],
    };
    let map = build_map_with_access(&scenario, 0.0, 1280, 620, Some(&overlay));
    let before_options = SceneOptions {
        selected: Some(selected.clone()),
        label_avoidance: false,
        scale_and_axes: true,
        frame_selected: false,
        ..SceneOptions::default()
    };
    let before_view = build_scene_with_options(&scenario, 0.0, Camera::default(), DisplayFrame::Icrf, CentralBody::Earth, &before_options, 1280, 800);
    let before_map = build_map_with_options(&scenario, 0.0, 1280, 620, &before_options);
    let directory = std::path::Path::new("target/visual");
    render_png(&before_view, 1280, 800, &directory.join("3d-selection-before.png"))?;
    render_png(&before_map, 1280, 620, &directory.join("2d-access-before.png"))?;
    render_png(&sun_view, 1280, 800, &directory.join("3d-sun.png"))?;
    render_png(&moon_view, 1280, 800, &directory.join("3d-moon.png"))?;
    render_png(&earth_t6, 1280, 800, &directory.join("3d-earth-t6h.png"))?;
    render_png(&milky_way, 1280, 800, &directory.join("3d-milkyway.png"))?;
    render_png(&view, 1280, 800, &directory.join("3d-selection.png"))?;
    render_png(&map, 1280, 620, &directory.join("2d-access.png"))?;
    println!("wrote {}", directory.join("3d-selection-before.png").display());
    println!("wrote {}", directory.join("2d-access-before.png").display());
    println!("wrote {}", directory.join("3d-sun.png").display());
    println!("wrote {}", directory.join("3d-moon.png").display());
    println!("wrote {}", directory.join("3d-milkyway.png").display());
    println!("wrote {}", directory.join("3d-earth-t6h.png").display());
    println!("wrote {}", directory.join("3d-selection.png").display());
    println!("wrote {}", directory.join("2d-access.png").display());
    Ok(())
}
