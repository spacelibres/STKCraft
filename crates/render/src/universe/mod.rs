//! One physical scene, camera and depth pipeline for every celestial focus.

mod camera;
mod earth;
pub use earth::EarthViewport;
mod geometry;
mod gpu;
mod world;
pub use camera::{Camera3d, CameraButton, CameraInput, CameraView, WheelUnit};
pub use geometry::{Anchor, DrawBatch, PreparedFrame, Vertex, prepare};
pub use gpu::GpuRenderer;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
use thiserror::Error;
pub use world::{AnchorKind, HostPositionResolver, Path3d, WorldBody, WorldObject, WorldSnapshot};

pub use stkcraft_ephem::universe::StateQuality;
pub use stkcraft_ephem::universe::{NodeKind, node, nodes};

#[cfg(test)]
fn scenario_snapshot(scenario: &stkcraft_scenario::Scenario, minutes: f64, options: &crate::SceneOptions) -> Result<WorldSnapshot, UniverseError> {
    WorldSnapshot::build_with_resolvers(scenario, minutes, options, &|name, frame, t| scenario.object_state(name, frame, t), &|body, t| {
        scenario.body_origin_icrf(body, t)
    })
}

#[derive(Debug, Error)]
pub enum UniverseError {
    #[error("resource loading: {0}")]
    ResourcePending(String),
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
    let result = render_png_with_policy(world, camera, width, height, selected, path, false);
    stkcraft_trace::function_result("render::universe::render_png", || {
        stkcraft_trace::json!({
            "input":{"width_px":width,"height_px":height,"epoch_tai":world.orientation.epoch_tai,"selected":selected.is_some()},
            "output":{"written":result.is_ok()},"error":result.is_err()
        })
    });
    result
}

/// When create_new is true the last step uses exclusive creation, including for aliases.
#[cfg(not(target_arch = "wasm32"))]
pub fn render_png_with_policy(
    world: &WorldSnapshot,
    camera: &Camera3d,
    width: u32,
    height: u32,
    selected: Option<&str>,
    path: &Path,
    create_new: bool,
) -> Result<(), UniverseError> {
    let result = if world.unresolved_objects != 0 {
        Err(UniverseError::Invalid("mission object unavailable at scene epoch".into()))
    } else {
        prepare(world, camera, width, height, selected)
    }
    .and_then(|frame| pollster::block_on(gpu::render_offscreen(&frame, width, height, path, Some(&world.orientation), create_new)));
    stkcraft_trace::function_result("render::universe::render_png_with_policy", || {
        stkcraft_trace::json!({
            "input":{"width_px":width,"height_px":height,"epoch_tai":world.orientation.epoch_tai,"create_new":create_new,"selected":selected.is_some()},
            "output":{"written":result.is_ok()},"error":result.is_err()
        })
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kernel_trajectory_keeps_gaps_and_is_anchored_to_the_host() {
        use stkcraft_ephem::trajectory::{BodyTrajectories, BodyTrajectory, BodyTrajectorySample};
        use stkcraft_math::Vec3;
        let mut scenario = stkcraft_scenario::Scenario::sample();
        scenario.satellites.clear();
        scenario.facilities.clear();
        scenario.targets.clear();
        scenario.sensors.clear();
        let et =
            stkcraft_time::SpiceTimeModel::new(32.184, 0.001657, 0.01671, 6.239996, 1.99096871e-7).unwrap().et_from_epoch(scenario.epoch).unwrap();
        let host = Vec3::new(100_000_000.0, 200_000_000.0, 0.0);
        let relative = Vec3::new(10_000.0, 20_000.0, 0.0);
        let sample = |dt, position_km| BodyTrajectorySample { et: et + dt, position_km };
        let mut options = crate::SceneOptions::new().with_body_position("saturn", host).with_body_position("titan", host + relative);
        options.epoch_et = Some(et);
        options.body_trajectories.push(BodyTrajectories {
            host_id: "saturn".into(),
            epoch_et: et,
            trajectories: vec![BodyTrajectory {
                body_id: "titan".into(),
                host_id: "saturn".into(),
                epoch_et: et,
                start_et: et - 2.0,
                stop_et: et + 1.0,
                window_method: "test",
                samples: vec![
                    sample(-2.0, Some(relative)),
                    sample(-1.0, None),
                    sample(0.0, Some(relative)),
                    sample(1.0, Some(relative + Vec3::new(2.0, 0.0, 0.0))),
                ],
                sources: vec!["synthetic.bsp".into()],
            }],
            unavailable: vec![],
        });
        let world = scenario_snapshot(&scenario, 0.0, &options).unwrap();
        assert_eq!(world.paths.len(), 1);
        assert_eq!(world.paths[0].points, vec![host + relative, host + relative + Vec3::new(2.0, 0.0, 0.0)]);
        assert!(world.notes.iter().any(|note| note.contains("synthetic.bsp")));
    }

    #[derive(Default)]
    struct TraceCapture(std::sync::Mutex<Vec<stkcraft_trace::Value>>);

    impl stkcraft_trace::Sink for TraceCapture {
        fn debug_enabled(&self) -> bool {
            true
        }
        fn record_debug(&self, _event: &'static str, fields: stkcraft_trace::Value) {
            if let Ok(mut records) = self.0.lock() {
                records.push(fields);
            }
        }
    }

    #[test]
    fn aim_uses_geocalc_pole_convention_and_rejects_an_undefined_direction() {
        use stkcraft_math::Vec3;
        let sink = std::sync::Arc::new(TraceCapture::default());
        let _guard = stkcraft_trace::install(sink.clone());
        let mut camera = Camera3d::default();
        assert!(camera.navigate(CameraInput::Aim { relative_km: Vec3::new(-0., -0., -9000.) }).unwrap());
        assert_eq!((camera.yaw, camera.pitch), (0., -std::f64::consts::FRAC_PI_2));
        let pose = (camera.yaw, camera.pitch, camera.distance_km);
        assert!(camera.navigate(CameraInput::Aim { relative_km: Vec3::ZERO }).is_err());
        assert_eq!(pose, (camera.yaw, camera.pitch, camera.distance_km));
        let records = sink.0.lock().unwrap();
        for error in [true, false] {
            assert!(records.iter().any(|r| r["function"] == "modules::latitudinal_km" && r["error"] == error));
        }
    }

    /// A trajectory whose body has no kernel state at the epoch is not drawn and gets its own note;
    /// a body the engine could not sample although loaded SPK data describes it
    /// (`uncovered_at_epoch`) gets a per-body note, other unavailable classes only the count.
    #[test]
    fn trajectories_of_unplaced_bodies_are_noted_not_dropped() {
        use stkcraft_ephem::trajectory::{BodyTrajectories, BodyTrajectory, BodyTrajectorySample, TrajectoryUnavailable};
        use stkcraft_math::Vec3;
        let mut scenario = stkcraft_scenario::Scenario::sample();
        scenario.satellites.clear();
        scenario.facilities.clear();
        scenario.targets.clear();
        scenario.sensors.clear();
        let et =
            stkcraft_time::SpiceTimeModel::new(32.184, 0.001657, 0.01671, 6.239996, 1.99096871e-7).unwrap().et_from_epoch(scenario.epoch).unwrap();
        let host = Vec3::new(100_000_000.0, 200_000_000.0, 0.0);
        let relative = Vec3::new(10_000.0, 20_000.0, 0.0);
        let mut options = crate::SceneOptions::new().with_body_position("saturn", host).with_kernel_unavailable_body("titan");
        options.epoch_et = Some(et);
        let unavailable =
            |body: &str, reason_class: &'static str| TrajectoryUnavailable { body_id: body.into(), reason_class, reason: "test".into() };
        options.body_trajectories.push(BodyTrajectories {
            host_id: "saturn".into(),
            epoch_et: et,
            trajectories: vec![BodyTrajectory {
                body_id: "titan".into(),
                host_id: "saturn".into(),
                epoch_et: et,
                start_et: et - 1.0,
                stop_et: et + 1.0,
                window_method: "test",
                samples: vec![
                    BodyTrajectorySample { et: et - 1.0, position_km: Some(relative) },
                    BodyTrajectorySample { et, position_km: Some(relative) },
                    BodyTrajectorySample { et: et + 1.0, position_km: Some(relative) },
                ],
                sources: vec!["synthetic.bsp".into()],
            }],
            unavailable: vec![unavailable("mimas", "uncovered_at_epoch"), unavailable("rhea", "not_kernel_described")],
        });
        let sink = std::sync::Arc::new(TraceCapture::default());
        let guard = stkcraft_trace::install(sink.clone());
        let world = scenario_snapshot(&scenario, 0.0, &options).unwrap();
        drop(guard);
        assert!(world.body("titan").is_none(), "Titan is not placed");
        assert!(world.paths.iter().all(|path| path.object_id.as_deref() != Some("titan")), "nothing drawn for Titan");
        assert!(world.body_trajectories.is_empty());
        let has = |text: &str| world.notes.iter().any(|note| note.contains(text));
        assert!(has("titan: SPK trajectory not drawn (body has no kernel state at the epoch)"), "{:?}", world.notes);
        assert!(has("mimas: SPK trajectory unavailable (no kernel state at the epoch"), "{:?}", world.notes);
        assert!(!has("rhea: SPK trajectory unavailable"), "only uncovered_at_epoch gets its own note: {:?}", world.notes);
        assert!(has("2 body trajectories unavailable"), "{:?}", world.notes);
        let records = sink.0.lock().unwrap();
        let traced: Vec<_> = records.iter().filter(|record| record["function"] == "render::add_body_trajectories").collect();
        assert_eq!(traced.len(), 1, "{traced:?}");
        assert_eq!(traced[0]["input"]["uncovered_at_epoch"], 1);
        assert_eq!(traced[0]["output"]["missing_body_or_host"], 1);
        assert_eq!(traced[0]["output"]["drawn"], 0);
        assert_eq!(traced[0]["output"]["notes"], 3);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    #[ignore = "requires a native GPU adapter"]
    fn pbr_earth_and_saturn_offscreen_smoke() {
        let scenario = stkcraft_scenario::Scenario::sample();
        let world = scenario_snapshot(&scenario, 0.0, &crate::SceneOptions::new()).unwrap();
        for body in ["earth", "saturn"] {
            let mut camera = Camera3d::default();
            camera.focus(body, &world).unwrap();
            let path = std::env::temp_dir().join(format!("stkcraft-pbr-{body}-preview.png"));
            render_png(&world, &camera, 1000, 700, None, &path).unwrap();
            let image = image::open(&path).unwrap().to_rgba8();
            assert_eq!(image.dimensions(), (1000, 700));
            assert!(image.pixels().any(|pixel| pixel.0[0] > 30 && pixel.0[1] > 30));
        }
    }
    use crate::SceneOptions;
    #[test]
    fn body_fixed_camera_rejects_missing_attitude_and_structural_focus() {
        let options = SceneOptions::new().with_body_position("titan", stkcraft_math::Vec3::new(1.0e8, 2.0e8, 0.0));
        let world = scenario_snapshot(&stkcraft_scenario::Scenario::sample(), 0.0, &options).unwrap();
        let mut camera = Camera3d::default();
        camera.focus("titan", &world).unwrap();
        let original = camera.reference;
        let error = camera.set_reference(crate::DisplayFrame::BodyFixed, &world).unwrap_err();
        assert!(error.to_string().contains("attitude"));
        assert_eq!(camera.reference, original, "failure must not replace the prior reference");
        camera.focus("solar-system", &world).unwrap();
        assert!(camera.set_reference(crate::DisplayFrame::BodyFixed, &world).is_err());
        camera.focus("earth", &world).unwrap();
        camera.set_reference(crate::DisplayFrame::BodyFixed, &world).unwrap();
    }
    #[test]
    fn missing_host_attitude_rejects_fixed_sensor_but_not_tracking_sensor() {
        use stkcraft_ephem::BodyId;
        use stkcraft_math::Vec3;
        use stkcraft_scenario::{Boresight, ObjectState, SensorFov};
        let mut scenario = stkcraft_scenario::Scenario::sample();
        scenario.satellites.clear();
        scenario.sensors.clear();
        scenario.add_target("Reference", 0.0, 0.0, 0.0, None).unwrap();
        scenario.add_satellite_orbit("TitanSat", BodyId::Titan, None, Some(-1001), None).unwrap();
        let fixed = [240, 11, 71];
        let tracking = [11, 240, 71];
        scenario
            .add_sensor_with_fov(
                "Fixed",
                "TitanSat",
                SensorFov::Cone { half_angle_deg: 15.0 },
                Boresight::Fixed { az_deg: 0.0, el_deg: 45.0 },
                Some(fixed),
            )
            .unwrap();
        scenario
            .add_sensor_with_fov(
                "Tracking",
                "TitanSat",
                SensorFov::Cone { half_angle_deg: 15.0 },
                Boresight::Tracking { target: "Reference".into() },
                Some(tracking),
            )
            .unwrap();
        let titan_position = Vec3::new(1.0e8, 2.0e8, 0.0);
        let hosts = |body, minutes| {
            if body == BodyId::Titan { Ok(titan_position) } else { scenario.body_origin_icrf(body, minutes) }
        };
        let objects = |name: &str, frame, minutes| {
            if matches!(name, "TitanSat" | "Fixed" | "Tracking") {
                Ok(ObjectState {
                    identity: scenario.state_identity(name, minutes)?,
                    position: hosts(BodyId::Titan, minutes)? + Vec3::new(3000.0, 0.0, 0.0),
                    velocity: Vec3::ZERO,
                    frame,
                    parent_body: BodyId::Titan,
                })
            } else {
                scenario.object_state(name, frame, minutes)
            }
        };
        let options = SceneOptions::new().with_body_position("titan", titan_position);
        let world = WorldSnapshot::build_with_resolvers(&scenario, 0.0, &options, &objects, &hosts).unwrap();
        assert!(!world.paths.iter().any(|path| path.color == fixed));
        assert!(world.notes.iter().any(|note| note.contains("Fixed") && note.contains("attitude unavailable")));
        assert!(world.paths.iter().any(|path| path.color == tracking));
    }
    #[test]
    #[ignore = "requires STKCRAFT_CIO_DIR and pinned STKCRAFT_IERS_A"]
    fn camera_and_globe_use_selected_rotation_at_iss_epoch() {
        use stkcraft_frames::{CIO_TABLES, Finals2000A, IersCio};
        let dir = std::path::PathBuf::from(std::env::var_os("STKCRAFT_CIO_DIR").unwrap());
        let files = CIO_TABLES.map(|(f, _)| std::fs::read(dir.join(f)).unwrap());
        let series = std::sync::Arc::new(IersCio::parse(files.each_ref().map(Vec::as_slice)).unwrap());
        let table = Finals2000A::parse(&std::fs::read(std::env::var_os("STKCRAFT_IERS_A").unwrap()).unwrap()).unwrap();
        assert_eq!(table.sha256(), "f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961");
        let mut scene = stkcraft_scenario::Scenario::empty("Earth");
        scene.epoch = stkcraft_time::Epoch::from_iso_utc("2026-12-18T12:00:00Z").unwrap();
        scene.set_daily_cio(table, true, series.clone());
        let mut world = scenario_snapshot(&scene, 0., &SceneOptions::new()).unwrap();
        let expected = series.orientation(scene.epoch, &world.eop, None).unwrap().attitude.icrf_to_fixed.transpose();
        let mut camera = Camera3d::default();
        camera.set_reference(crate::DisplayFrame::Itrf, &world).unwrap();
        assert_eq!(camera.reference.m, expected.m);
        assert_eq!(world.body("earth").unwrap().body_to_icrf.unwrap().m, expected.m);
        assert_eq!(world.orientation.record()["dailyEop"]["rotationModel"], stkcraft_frames::CIO_MODEL);
        world.orientation.rotation = stkcraft_frames::EarthRotation::Iers2010(None);
        assert!(camera.set_reference(crate::DisplayFrame::Itrf, &world).is_err());
        assert_eq!(camera.reference.m, expected.m);
    }

    #[test]
    fn earth_fixed_camera_uses_the_scenario_eop() {
        let mut scenario = stkcraft_scenario::Scenario::sample();
        let baseline = scenario_snapshot(&scenario, 0.0, &SceneOptions::new()).unwrap();
        scenario.eop =
            Some(stkcraft_frames::Eop { ut1_minus_utc_s: 0.37, xp_arcsec: 0.25, yp_arcsec: -0.18, source: "test".into(), version: "1".into() });
        let world = scenario_snapshot(&scenario, 0.0, &SceneOptions::new()).unwrap();
        let mut camera = Camera3d::default();
        camera.set_reference(crate::DisplayFrame::Itrf, &world).unwrap();
        let fixed_x = stkcraft_math::Vec3::new(1.0, 0.0, 0.0);
        let expected =
            stkcraft_frames::transform(stkcraft_frames::Frame::Itrf, stkcraft_frames::Frame::Icrf, fixed_x, world.time, &world.eop).unwrap();
        assert!((camera.reference.mul_vec(fixed_x) - expected).norm() < 1e-12);
        assert!((world.body("earth").unwrap().body_to_icrf.unwrap().mul_vec(fixed_x) - expected).norm() < 1e-12);
        assert!((baseline.body("earth").unwrap().body_to_icrf.unwrap().mul_vec(fixed_x) - expected).norm() > 1e-8);
    }

    #[test]
    fn hpop_track_uses_the_same_resolved_mission_state() {
        let mut scenario = stkcraft_scenario::Scenario::sample();
        scenario.satellites.truncate(1);
        if let stkcraft_scenario::OrbitSource::Tle { propagator, hpop, .. } = &mut scenario.satellites[0].orbit_source {
            *propagator = stkcraft_scenario::Propagator::Hpop;
            *hpop = Some(stkcraft_scenario::HpopOptions::default());
        }
        let satellite = &scenario.satellites[0];
        let world = scenario_snapshot(&scenario, 0.0, &SceneOptions::new()).unwrap();
        let object = world.objects.iter().find(|object| object.id == satellite.name).unwrap();
        let expected = scenario.object_state(&satellite.name, stkcraft_frames::Frame::Icrf, 0.0).unwrap();
        assert!((object.position - expected.position).norm() < 1e-8);
        let path = world.paths.iter().find(|path| path.color == satellite.color).expect("HPOP track");
        assert!(path.points.len() > 1);
        assert!((path.points[0] - object.position).norm() < 1e-8);
    }
    use stkcraft_math::Vec3;
    use stkcraft_scenario::Scenario;

    #[test]
    fn snapshot_rejects_a_body_override_that_disagrees_with_the_host_state() {
        let scenario = Scenario::sample();
        let name = scenario.satellites[0].name.clone();
        let options = SceneOptions::new().with_body_position("earth", Vec3::new(1000.0, 0.0, 0.0));
        let world = scenario_snapshot(&scenario, 0.0, &options).unwrap();
        assert!(!world.objects.iter().any(|object| object.id == name));
        assert!(world.notes.iter().any(|note| note.contains("host position")));
    }

    #[test]
    fn resolved_world_uses_shared_object_and_host_states_for_every_track_sample() {
        let mut scenario = Scenario::sample();
        scenario.satellites.truncate(1);
        scenario.facilities.clear();
        scenario.targets.clear();
        scenario.sensors.clear();
        let name = scenario.satellites[0].name.clone();
        let object = |name: &str, frame, minutes: f64| {
            let mut state = scenario.object_state(name, frame, minutes)?;
            state.position = Vec3::new(7000.0 + minutes * 10.0, minutes, 0.0);
            Ok(state)
        };
        let host = |_: stkcraft_ephem::BodyId, minutes: f64| Ok(Vec3::new(minutes * 10.0, 0.0, 0.0));
        let options = SceneOptions::new().with_body_position("earth", Vec3::new(20.0, 0.0, 0.0));
        let world = WorldSnapshot::build_with_resolvers(&scenario, 2.0, &options, &object, &host).unwrap();
        assert_eq!(world.objects.iter().find(|o| o.id == name).unwrap().position, Vec3::new(7020.0, 2.0, 0.0));
        let track = world.paths.first().unwrap();
        assert!(track.points.len() > 2);
        assert!(track.points.iter().all(|point| (point.x - 7020.0).abs() < 1e-8));
        assert!(track.points.last().unwrap().y > track.points.first().unwrap().y);
    }

    #[test]
    fn element_track_uses_supplied_period_and_resolved_states() {
        use stkcraft_scenario::{BodyId, DynamicalConvention, ElementFrame, ObjectState, OrbitElements, OrbitSource};
        let mut scenario = Scenario::sample();
        scenario.satellites.truncate(1);
        scenario.facilities.clear();
        scenario.targets.clear();
        scenario.sensors.clear();
        let sat = &mut scenario.satellites[0];
        sat.body = BodyId::Mars;
        sat.orbit_source = OrbitSource::Elements(OrbitElements {
            epoch_tai: scenario.epoch,
            frame: ElementFrame::Icrf,
            dynamical_convention: DynamicalConvention::BarycentricTdbScaled,
            semi_major_axis_km: 1000.0,
            eccentricity: 0.0,
            inclination_deg: 0.0,
            raan_deg: 0.0,
            arg_perigee_deg: 0.0,
            true_anomaly_deg: 0.0,
        });
        let name = sat.name.clone();
        let host = |body, minutes| scenario.body_origin_icrf(body, minutes);
        let objects = |name: &str, frame, minutes: f64| {
            let angle = 0.002 * minutes * 60.0;
            Ok(ObjectState {
                identity: scenario.state_identity(name, minutes)?,
                position: host(BodyId::Mars, minutes)? + Vec3::new(1000.0 * angle.cos(), 1000.0 * angle.sin(), 0.0),
                velocity: Vec3::ZERO,
                frame,
                parent_body: BodyId::Mars,
            })
        };
        let mut options = SceneOptions::new();
        options.orbit_periods_minutes.insert(name.clone(), 1000.0 * std::f64::consts::PI / 60.0);
        let world = WorldSnapshot::build_with_resolvers(&scenario, 0.0, &options, &objects, &host).unwrap();
        let path = world.paths.iter().find(|path| path.object_id.as_deref() == Some(&name)).unwrap();
        assert_eq!(path.points.len(), 181);
        let center = world.body("mars").unwrap().position;
        assert!((path.points[45] - center - Vec3::new(0.0, 1000.0, 0.0)).norm() < 1e-5);
    }

    #[test]
    fn resolved_world_does_not_draw_wrong_frames_or_bridge_missing_track_states() {
        let mut scenario = Scenario::sample();
        scenario.satellites.truncate(1);
        scenario.facilities.clear();
        scenario.targets.clear();
        scenario.sensors.clear();
        let name = scenario.satellites[0].name.clone();
        let host = |_: stkcraft_ephem::BodyId, _: f64| Ok(Vec3::ZERO);
        let wrong_frame = |name: &str, _, minutes: f64| scenario.object_state(name, stkcraft_frames::Frame::Ecef, minutes);
        let world = WorldSnapshot::build_with_resolvers(&scenario, 0.0, &SceneOptions::new(), &wrong_frame, &host).unwrap();
        assert!(!world.objects.iter().any(|object| object.id == name));
        assert!(world.notes.iter().any(|note| note.contains("frame")));
        let wrong_host = |name: &str, frame, minutes: f64| {
            let mut state = scenario.object_state(name, frame, minutes)?;
            state.parent_body = stkcraft_ephem::BodyId::Mars;
            Ok(state)
        };
        let world = WorldSnapshot::build_with_resolvers(&scenario, 0.0, &SceneOptions::new(), &wrong_host, &host).unwrap();
        assert!(!world.objects.iter().any(|object| object.id == name));
        assert!(world.notes.iter().any(|note| note.contains("host")));
        let shifted_host = |_: stkcraft_ephem::BodyId, _: f64| Ok(Vec3::new(100.0, 0.0, 0.0));
        let valid = |name: &str, frame, minutes: f64| scenario.object_state(name, frame, minutes);
        let world = WorldSnapshot::build_with_resolvers(&scenario, 0.0, &SceneOptions::new(), &valid, &shifted_host).unwrap();
        assert!(!world.objects.iter().any(|object| object.id == name));
        assert!(world.notes.iter().any(|note| note.contains("host position")));
        let gap = |name: &str, frame, minutes: f64| {
            if minutes > 1.0 && minutes < 10.0 {
                return Err(stkcraft_scenario::ScenarioError::InvalidValue("missing sample".into()));
            }
            scenario.object_state(name, frame, minutes)
        };
        let world = WorldSnapshot::build_with_resolvers(&scenario, 0.0, &SceneOptions::new(), &gap, &host).unwrap();
        assert!(world.objects.iter().any(|object| object.id == name));
        assert!(world.paths.is_empty());
        assert!(world.notes.iter().any(|note| note.contains("track")));
    }

    #[test]
    fn overview_presets_do_not_impose_physical_zoom_walls() {
        let world = scenario_snapshot(&Scenario::sample(), 0.0, &SceneOptions::new()).unwrap();
        let mut camera = Camera3d::default();
        camera.focus("solar-system", &world).unwrap();
        camera.dolly(100.0);
        assert!(camera.view(&world, 800, 600).unwrap().distance < 149_597_870.7);
    }

    #[test]
    fn camera_projection_and_ray_share_one_world() {
        let snapshot = scenario_snapshot(&Scenario::sample(), 0.0, &SceneOptions::new()).unwrap();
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
        let snapshot = scenario_snapshot(&Scenario::sample(), 0.0, &SceneOptions::new()).unwrap();
        let mut camera = Camera3d::default();
        for id in ["milky-way", "solar-system", "sun", "earth", "moon", "jupiter"] {
            camera.focus(id, &snapshot).unwrap();
            assert_eq!(camera.target, id);
            assert!(camera.distance_km.is_finite() && camera.distance_km > 0.0);
        }
        assert!(camera.focus("titan", &snapshot).is_err());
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
