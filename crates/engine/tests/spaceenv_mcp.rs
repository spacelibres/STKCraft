//! Owner-run contract test. Only public orbit fixtures and selected numerical
//! inputs go to an explicitly selected, hash-pinned local stdio process.
//! No client, executable or SpaceEnv code is shipped with the application.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, sync_channel};
use std::time::Duration;
use stkcraft_astro::tle_epoch_tai;
use stkcraft_engine::{Engine, atmosphere::*};
use stkcraft_modules::atmosphere::{CAPABILITIES, Input, NRL_TOOL, US_TOOL, WORKFLOW};

struct Local {
    pin: [u8; 32],
    process: Child,
    replies: Receiver<Value>,
    id: u32,
}

impl Drop for Local {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

impl Local {
    fn open(registry: &[(&str, &str, &str, &str)]) -> Self {
        let path = std::path::PathBuf::from(std::env::var_os("STKCRAFT_SPACEENV_MCP").unwrap());
        assert!(path.is_absolute());
        let mut file = std::fs::File::open(&path).unwrap();
        let mut sha = Sha256::new();
        std::io::copy(&mut file, &mut sha).unwrap();
        let pin = sha.finalize();
        assert_eq!(format!("{pin:x}"), std::env::var("STKCRAFT_SPACEENV_SHA256").unwrap());
        let mut cmd = Command::new(path);
        for &(flag, id, name, expected) in registry {
            let var = if flag == "--cof" { "STKCRAFT_COF_DIR" } else { "STKCRAFT_AE8AP8_DIR" };
            let input = std::path::PathBuf::from(std::env::var_os(var).unwrap()).join(name);
            assert!(input.is_absolute());
            let mut bytes = std::fs::File::open(&input).unwrap();
            let mut sha = Sha256::new();
            std::io::copy(&mut bytes, &mut sha).unwrap();
            assert_eq!(format!("{:x}", sha.finalize()), expected);
            let mut registration = std::ffi::OsString::from(format!("{id}="));
            registration.push(input);
            cmd.arg(flag).arg(registration);
        }
        let process = cmd.env_clear().stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        let (tx, replies) = sync_channel(1);
        let mut local = Self { pin: pin.into(), process, replies, id: 0 };
        let mut lines = BufReader::new(local.process.stdout.take().unwrap());
        std::thread::spawn(move || {
            loop {
                let mut buf = Vec::new();
                if !matches!(lines.by_ref().take(262145).read_until(b'\n', &mut buf), Ok(1..=262144)) {
                    break;
                }
                let Ok(value) = serde_json::from_slice(&buf) else { break };
                if tx.send(value).is_err() {
                    break;
                }
            }
        });
        let init = local.rpc(
            "initialize",
            json!({"protocolVersion":"2025-06-18","capabilities":{},
            "clientInfo":{"name":"stkcraft-verifier","version":env!("CARGO_PKG_VERSION")}}),
        );
        assert!(init["capabilities"]["tools"].is_object());
        local.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
        local
    }
    fn send(&mut self, msg: Value) {
        let input = self.process.stdin.as_mut().unwrap();
        serde_json::to_writer(&mut *input, &msg).unwrap();
        writeln!(input).unwrap();
        input.flush().unwrap();
    }
    fn rpc(&mut self, method: &str, params: Value) -> Value {
        self.id += 1;
        self.send(json!({"jsonrpc":"2.0","id":self.id,"method":method,"params":params}));
        let mut data = self.replies.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(data["jsonrpc"], "2.0");
        assert_eq!(data["id"], self.id);
        assert!(data["result"].is_object(), "MCP call failed at {method}");
        data["result"].take()
    }
    fn tool(&mut self, tool: &str, args: &Value) -> Value {
        self.rpc("tools/call", json!({"name":tool,"arguments":args}))
    }
}

#[derive(Default)]
struct Session {
    live: Option<Local>,
    recorded: VecDeque<(Value, Value)>,
}

struct Host(Rc<RefCell<Session>>);
struct Grant(Rc<RefCell<Session>>, Value);

impl SpaceEnvPermit for Grant {
    fn call(self, request: &DensityRequest) -> Option<Value> {
        let mut session = self.0.borrow_mut();
        if request.tool() != NRL_TOOL || &self.1 != request.arguments() {
            return None;
        }
        if let Some(live) = session.live.as_mut() {
            let reply = live.tool(NRL_TOOL, &self.1);
            let echo = &reply["structuredContent"]["explicit_input"];
            for (key, value) in self.1.as_object().unwrap() {
                assert_eq!(echo.get(key), Some(value), "SpaceEnv echo at {key}");
            }
            session.recorded.push_back((self.1, reply.clone()));
            Some(reply)
        } else {
            let (args, result) = session.recorded.pop_front()?;
            (args == self.1).then_some(result)
        }
    }
}

fn activity() -> Activity {
    Activity { daily_f107_sfu: 150., mean81_f107_sfu: 150., ap: Ap::Daily(4.), local_apparent_solar_time_hours: 16. }
}

impl SpaceEnvHost for Host {
    type Permit = Grant;
    fn forcing(&mut self, model: Model, stage: Stage) -> Option<Forcing> {
        assert_eq!(model, Model::Nrlmsise00);
        Some(Forcing {
            stage,
            drivers: Drivers::Nrlmsise00(activity()),
            source_sha256: Sha256::digest(b"fixture daily and mean81 150 sfu, Ap 4, LAST 16 h").into(),
            predicted: false,
        })
    }
    fn authorize(&mut self, review: Review<'_>) -> Option<Grant> {
        if let Some(live) = &self.0.borrow().live {
            assert_eq!(live.pin, review.service.provider_sha256());
        }
        (review.request.tool() == NRL_TOOL && review.ordinal < 4).then(|| Grant(self.0.clone(), review.request.arguments().clone()))
    }
}

fn orbit_control() -> (Engine, String) {
    let mut engine = Engine::new();
    engine.execute("scenario.sample", &Value::Null).unwrap();
    let name = engine.scenario.as_ref().unwrap().satellites[0].name.clone();
    engine
        .execute("propagator.set", &json!({"name":name,"propagator":"hpop","drag":true,"gravityDegree":0,"stepSeconds":10.,"integrator":"rk4"}))
        .unwrap();
    let scene = engine.scenario.as_mut().unwrap();
    scene.epoch = tle_epoch_tai(scene.satellites[0].orbit_source.tle().unwrap()).unwrap();
    scene.start = scene.epoch;
    scene.stop = scene.epoch.checked_add(stkcraft_time::TimeSpan::from_seconds_f64(60.).unwrap()).unwrap();
    engine
        .execute(
            "eop.load",
            &json!({"path":std::env::var("STKCRAFT_IERS_A").unwrap(),
        "sha256":"f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961","allowPredicted":true}),
        )
        .unwrap();
    (engine, name)
}

#[test]
#[ignore = "requires owner-selected SpaceEnv executable, SHA256 and pinned IERS file"]
fn real_density_then_replay_without_service() {
    let mut live = Local::open(&[]);
    let workflow = live.tool(WORKFLOW, &json!({}));
    let capabilities = live.tool(CAPABILITIES, &json!({}));
    let tools = live.rpc("tools/list", json!({}));
    let nrl = SpaceEnv::discover(Model::Nrlmsise00, live.pin, &workflow, &capabilities).unwrap();
    let us = SpaceEnv::discover(Model::Us1976, live.pin, &workflow, &capabilities).unwrap();
    let control = Input::Nrlmsise00 {
        day_of_year: 172,
        utc_seconds: 29000.,
        latitude_rad: 60_f64.to_radians(),
        longitude_rad: (-70_f64).to_radians(),
        altitude_m: 400000.,
        activity: activity(),
    };
    for (request, tool, expected) in [
        (us.request(Input::Us1976 { geometric_altitude_m: 0. }).unwrap(), US_TOOL, 1.2249991558877122),
        (nrl.request(control).unwrap(), NRL_TOOL, 4.075421960521622e-12),
    ] {
        let schema = tools["tools"].as_array().unwrap().iter().find(|t| t["name"] == tool).unwrap();
        for key in request.arguments().as_object().unwrap().keys() {
            assert!(schema["inputSchema"]["properties"].get(key).is_some(), "missing {key}");
        }
        let response = live.tool(request.tool(), request.arguments());
        let density = request.density_kg_m3(&response).unwrap();
        assert!((density - expected).abs() < 1e-13 * expected);
        eprintln!("{tool} control density {density:e} kg/m^3");
    }

    let (engine, name) = orbit_control();
    let revision = engine.scene_revision().unwrap();
    let minutes = 10. / 60.;
    let target = engine.scenario.as_ref().unwrap().state_identity(&name, minutes).unwrap();
    let trial = Experiment {
        revision: &revision,
        target: &target,
        minutes,
        service: nrl,
        max_samples: 4,
        allow_predicted_drivers: false,
        replay_sha256: None,
    };
    let mut host = Host(Rc::new(RefCell::new(Session { live: Some(live), ..Default::default() })));
    let original = engine.hpop_with_spaceenv(trial, &mut host).unwrap();
    assert_eq!(original.samples, 4);
    host.0.borrow_mut().live = None;
    let replay = engine.hpop_with_spaceenv(Experiment { replay_sha256: Some(original.replay_sha256), ..trial }, &mut host).unwrap();
    assert_eq!(original, replay);
    assert!(host.0.borrow().recorded.is_empty());
    eprintln!("{} stages, predicted EOP {}, offline replay identical", original.samples, original.predicted_eop);
}

const REGISTERED: &[(&str, &str, &str, &str)] = &[
    ("--cof", "igrf14", "IGRF14.COF", "02fc7f4573ef453158eec55d2e5b7f4a25df98ca2475a20463f40b8f2bbfebcf"),
    ("--cof", "wmm25", "WMM2025.COF", "dfa8597825af4e0b87ff4198a5b4fb661b3c49f4cd090cd0164e0259b075582f"),
    ("--ae8max", "ae8max", "ae8max.asc", "73cf3ad873c8adea48c27eb7628621a03937d9f6c17b55805d32692e636815e8"),
    ("--ae8min", "ae8min", "ae8min.asc", "4cea68a560a98e3efab4ec3b02a78a026c077453f179606a9a598698cfa34734"),
    ("--ap8max", "ap8max", "ap8max.asc", "e21fced8e9c2e97d6bf4824173bed1af803b9f52ca261c49106b0c58e609a7de"),
    ("--ap8min", "ap8min", "ap8min.asc", "e381b3aaa88a120e6ee9e8cc0645d0205ca947924d2bf32e86a105044749ebf8"),
];

struct RegisteredGrant<'a> {
    live: &'a RefCell<Local>,
    approved: stkcraft_engine::environment::RegisteredRequest,
}
impl SpaceEnvPermit<stkcraft_engine::environment::RegisteredRequest> for RegisteredGrant<'_> {
    fn call(self, request: &stkcraft_engine::environment::RegisteredRequest) -> Option<Value> {
        assert_eq!(request, &self.approved);
        let mut live = self.live.borrow_mut();
        assert_eq!(live.pin, request.dataset().provider_sha256());
        Some(live.tool(request.tool(), request.arguments()))
    }
}

// Original NOAA cases in WMM2025_TEST_VALUES.txt. Read the caller's
// verified local file, never distribute or regenerate the expected values.
fn noaa_controls(live: &RefCell<Local>, dataset: &stkcraft_engine::environment::Dataset) {
    use stkcraft_engine::environment::{ModelOutput, Sample};
    let mut bytes = Vec::new();
    std::fs::File::open(std::env::var_os("STKCRAFT_WMM2025_TEST_VALUES").unwrap()).unwrap().take(2653).read_to_end(&mut bytes).unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(&bytes)), "ae289c94e2200e4deeae2dfdedf543a8a0e93096512b30d6a754199731f570d0");
    let mut count = 0;
    let mut max_error = [0.0_f64; 5];
    for row in std::str::from_utf8(&bytes).unwrap().lines().map(str::trim).filter(|r| !r.is_empty() && !r.starts_with('#')) {
        let numbers: Vec<f64> = row.split_ascii_whitespace().take(9).map(|v| v.parse().unwrap()).collect();
        let [year, height, lat, lon, x, y, z, h, f]: [f64; 9] = numbers.try_into().unwrap();
        let utc = match year {
            2025.0 => "2025-01-01T00:00:00Z",
            2027.5 => "2027-07-02T12:00:00Z",
            _ => panic!("unexpected test epoch"),
        };
        let east = if lon > 180. { lon - 360. } else { lon };
        let mut engine = Engine::new();
        engine.execute("scenario.new", &json!({"name":"WMM"})).unwrap();
        engine.execute("scenario.set", &json!({"epoch":utc,"startMinutes":0.,"stopMinutes":60.})).unwrap();
        engine.execute("object.create.facility", &json!({"name":"Point","lat":lat,"lon":east,"height":height,"body":"earth"})).unwrap();
        let target = engine.scenario.as_ref().unwrap().state_identity("Point", 0.).unwrap();
        let revision = engine.scene_revision().unwrap();
        let run = engine
            .sample_spaceenv(&revision, dataset, Sample::Magnetic { target: &target, minutes: 0. }, |review| {
                assert_eq!(review.revision, &revision);
                assert_eq!(review.request.dataset(), dataset);
                Some(RegisteredGrant { live, approved: review.request.clone() })
            })
            .unwrap();
        let ModelOutput::InternalField { ned_t, total_t, evaluated } = run.result else { panic!("field") };
        assert_eq!([evaluated.decimal_year, evaluated.height_km, evaluated.latitude_deg, evaluated.longitude_deg], [year, height, lat, east]);
        let [north, east, down] = ned_t;
        for ((max, actual), expected) in max_error.iter_mut().zip([north, east, down, north.hypot(east), total_t]).zip([x, y, z, h, f]) {
            let error = (actual * 1e9 - expected).abs();
            // Compare to the published precision, not a model accuracy goal.
            assert!(error <= 0.05, "row {count}, expected {expected} nT, deviation {error} nT");
            *max = max.max(error);
        }
        count += 1;
    }
    assert_eq!(count, 12);
    eprintln!("NOAA WMM2025 {count} rows. Maximum absolute deviations X Y Z H F in nT {max_error:?}");
}

#[test]
#[ignore = "requires pinned SpaceEnv, IERS, COFs, NOAA controls and four radiation maps"]
fn registered_products() {
    use stkcraft_engine::environment::{Dataset, Evidence, ModelOutput, Product, Sample, Selection, SpectrumKind};
    let mut live = Local::open(REGISTERED);
    let workflow = live.tool(WORKFLOW, &json!({}));
    let capabilities = live.tool(CAPABILITIES, &json!({}));
    let tools = live.rpc("tools/list", json!({}));
    let mut engine = Engine::new();
    engine.execute("scenario.new", &json!({"name":"FieldControl"})).unwrap();
    engine.execute("scenario.set", &json!({"epoch":"2025-01-01T00:00:00Z","startMinutes":0.,"stopMinutes":1440.})).unwrap();
    engine.execute("object.create.facility", &json!({"name":"Control","lat":0.,"lon":120.,"height":100.,"body":"earth"})).unwrap();
    let rev = engine.scene_revision().unwrap();
    let target = engine.scenario.as_ref().unwrap().state_identity("Control", 0.).unwrap();
    let products = [Product::Igrf, Product::Wmm2025, Product::Ae8Max, Product::Ae8Min, Product::Ap8Max, Product::Ap8Min];
    assert_eq!(products.len(), REGISTERED.len());
    let live = RefCell::new(live);
    for ((_, id, _, sha256), product) in REGISTERED.iter().zip(products) {
        let pin = Selection { id, sha256, product };
        let dataset = Dataset::discover(live.borrow().pin, pin, &workflow, &capabilities).unwrap();
        let spec = tools["tools"].as_array().unwrap().iter().find(|t| t["name"] == product.tool()).unwrap();
        let approve = |review: stkcraft_engine::environment::Review<'_>| {
            assert_eq!(review.revision, &rev);
            assert_eq!(review.request.dataset(), &dataset);
            for key in review.request.arguments().as_object().unwrap().keys() {
                assert!(spec["inputSchema"]["properties"].get(key).is_some());
            }
            Some(RegisteredGrant { live: &live, approved: review.request.clone() })
        };
        if matches!(product, Product::Igrf | Product::Wmm2025) {
            let run = engine.sample_spaceenv(&rev, &dataset, Sample::Magnetic { target: &target, minutes: 0. }, approve).unwrap();
            let Evidence::Magnetic { epoch_tai, .. } = run.evidence else { panic!("missing epoch") };
            assert_eq!(epoch_tai, target.epoch_tai);
            assert_eq!(run.request.arguments()["decimal_year"], 2025.);
            let ModelOutput::InternalField { ned_t, total_t, .. } = run.result else { panic!("field") };
            eprintln!("{product:?} geodetic NED nT {:?}, F {}", ned_t.map(|v| v * 1e9), total_t * 1e9);
            if product == Product::Wmm2025 {
                noaa_controls(&live, &dataset);
            } else {
                let dataset = dataset.clone().with_field_echo(stkcraft_modules::environment::FieldEcho::AdjacentBinary64);
                let (orbit, name) = orbit_control();
                let orb_rev = orbit.scene_revision().unwrap();
                for seconds in [0., 5., 10., 30.] {
                    let minutes = seconds / 60.;
                    let target = orbit.scenario.as_ref().unwrap().state_identity(&name, minutes).unwrap();
                    let run = orbit
                        .sample_spaceenv(&orb_rev, &dataset, Sample::Magnetic { target: &target, minutes }, |r| {
                            Some(RegisteredGrant { live: &live, approved: r.request.clone() })
                        })
                        .unwrap();
                    let ModelOutput::InternalField { evaluated, .. } = run.result else { panic!("field") };
                    eprintln!(
                        "orbit {seconds}s UTC decimal year requested {} evaluated {}",
                        run.request.arguments()["decimal_year"],
                        evaluated.decimal_year
                    );
                    let Evidence::Magnetic { state_context, .. } = run.evidence else { panic!("orbit") };
                    assert_eq!(state_context["dailyEop"]["used"], true);
                    assert!(state_context["dailyEop"]["ut1Predicted"] == true || state_context["dailyEop"]["polarPredicted"] == true);
                }
            }
        } else {
            let sample = |kind| Sample::Spectrum {
                source_sha256: Sha256::digest(b"control L 1.2 historical B/B0 1").into(),
                native_l: 1.2,
                native_b_over_b0: 1.,
                energies_mev: &[1., 4.99984375],
                kind,
            };
            let run = engine.sample_spaceenv(&rev, &dataset, sample(SpectrumKind::Integral), approve).unwrap();
            let ModelOutput::Spectrum { kind: SpectrumKind::Integral, points } = run.result else { panic!("integral") };
            assert_eq!(points.len(), 2);
            if product == Product::Ae8Max {
                assert_eq!(points[0].flux, Some(11890368.452040503));
                assert_eq!(points[1].flux, None);
            }
            let run = engine.sample_spaceenv(&rev, &dataset, sample(SpectrumKind::Differential), approve).unwrap();
            let ModelOutput::Spectrum { kind: SpectrumKind::Differential, points } = run.result else { panic!("differential") };
            assert_eq!(points.len(), 2);
            if product == Product::Ae8Max {
                assert_eq!(points[0].flux, Some(40807880.99986501));
                assert_eq!(points[1].flux, None);
            }
            eprintln!("{product:?} integral and differential validated");
        }
    }
    assert_eq!(engine.scene_revision().unwrap(), rev);
}

// Historical acceptance, separate from the synthetic model controls above.
// Test-only USNO approximation for an explicit, epoch-bound solar input.
// https://aa.usno.navy.mil/faq/sun_approx and /faq/eqtime. No production
// default and no claim of precision ephemeris or measured density.
struct Historical<'a> {
    engine: &'a Engine,
    archive: &'a GfzArchive,
    host: Host,
    mode: ApMode,
}

impl SpaceEnvHost for Historical<'_> {
    type Permit = Grant;
    fn forcing(&mut self, model: Model, stage: Stage) -> Option<Forcing> {
        use chrono::{TimeZone, Utc};
        assert_eq!(model, Model::Nrlmsise00);
        let tai = stage.epoch_tai;
        let eop = self.engine.scenario.as_ref()?.orientation_at(tai).ok()?;
        let midnight = Utc.with_ymd_and_hms(2000, 1, 1, 12, 0, 0).single()?;
        let dt = tai.to_utc().ok()?.signed_duration_since(midnight).num_microseconds()?;
        let days = (dt as f64 / 1e6 + eop.value.ut1_minus_utc_s) / 86400.;
        assert!((177.0..180.0).contains(&days));
        let g = (357.529 + 0.98560028 * days).to_radians();
        let lambda = (280.459 + 0.98564736 * days + 1.915 * g.sin() + 0.020 * (2. * g).sin()).to_radians();
        let obliquity = (23.439 - 0.00000036 * days).to_radians();
        let ra = (obliquity.cos() * lambda.sin()).atan2(lambda.cos());
        let gast = stkcraft_frames::gast(tai, &eop.value).ok()?;
        let sun = ApparentSun {
            epoch_tai: tai,
            greenwich_hour_angle_rad: (gast - ra).rem_euclid(std::f64::consts::TAU),
            source_sha256: Sha256::digest(
                b"USNO sun_approx UT1 + stkcraft GAST v1, finals2000A f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961",
            )
            .into(),
            predicted: false,
        };
        stage.gfz_forcing(self.archive, self.mode, sun).ok()
    }
    fn authorize(&mut self, review: Review<'_>) -> Option<Grant> {
        assert!(!review.forcing.predicted);
        self.host.authorize(review)
    }
}

#[test]
#[ignore = "requires pinned GFZ snapshots, verified local SpaceEnv and IERS A"]
fn gfz_vanguard_observations_and_authorized_density_replay() {
    let read = |var: &str, expected: &str| {
        let mut bytes = Vec::new();
        std::fs::File::open(std::env::var_os(var).unwrap()).unwrap().take(65537).read_to_end(&mut bytes).unwrap();
        assert_eq!(format!("{:x}", Sha256::digest(&bytes)), expected);
        bytes
    };
    let flux = read("STKCRAFT_GFZ_FOBS", "12763678ff88d26aeb02f06bde6167ec5852cb4b6e7d2386ee2dde5fb6b5fb61");
    let daily = read("STKCRAFT_GFZ_DAILY", "d3d4211ef17177d6a94e354041874d8c7603d0f8a7ea6ae042ee66faa687bd29");
    let three = read("STKCRAFT_GFZ_THREE", "30c4344caad120b528baad662cc26d3201cdfeb195e2077c13af48c8872fed58");
    fn pin(bytes: &[u8]) -> PinnedJson<'_> {
        PinnedJson { bytes, sha256: Sha256::digest(bytes).into() }
    }
    let archive = GfzArchive::open(pin(&flux), pin(&daily), Some(pin(&three))).unwrap();
    let mut engine = Engine::new();
    engine.execute("scenario.new", &json!({"name":"Vallado"})).unwrap();
    engine.execute("scenario.set", &json!({"epoch":"2000-06-27T18:50:19.733568Z","startMinutes":0.,"durationMinutes":720})).unwrap();
    engine
        .execute(
            "object.create.satellite",
            &json!({"name":"Vanguard","body":"earth",
                "line1":"1 00005U 58002B   00179.78495062  .00000023  00000-0  28098-4 0  4753",
                "line2":"2 00005  34.2682 348.7242 1859667 331.7664  19.3264 10.82419157413667"
            }),
        )
        .unwrap();
    engine
        .execute("propagator.set", &json!({"name":"Vanguard","propagator":"hpop","drag":true,"gravityDegree":2,"stepSeconds":10.,"integrator":"rk4"}))
        .unwrap();
    engine
        .execute(
            "eop.load",
            &json!({"path":std::env::var("STKCRAFT_IERS_A").unwrap(),
        "sha256":"f7c0e9e5033b92ecd2488cf20cdf015c8aa2229f3153eceafd17d862b19fc961"}),
        )
        .unwrap();
    let revision = engine.scene_revision().unwrap();
    let minutes = 10. / 60.;
    let target = engine.scenario.as_ref().unwrap().state_identity("Vanguard", minutes).unwrap();
    let scene = engine.scenario.as_ref().unwrap();
    assert_eq!(scene.epoch, tle_epoch_tai(scene.satellites[0].orbit_source.tle().unwrap()).unwrap());
    assert!(scene.start <= target.epoch_tai && target.epoch_tai <= scene.stop);
    // Reference by calendar offsets from 16 May, independent of archive lookup.
    // Centred days 2..82. At 18 UTC on day 42 the current 3h bin is 342.
    let series = |bytes: &[u8], field: &str| {
        serde_json::from_slice::<Value>(bytes).unwrap()[field].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect::<Vec<_>>()
    };
    let f = series(&flux, "Fobs");
    let tenths = f[2..=82].iter().map(|x| (10. * x).round() as i64).sum::<i64>();
    let a = series(&three, "ap");
    let day = series(&daily, "Ap")[42];
    let bins = [day, a[342], a[341], a[340], a[339], a[331..=338].iter().sum::<f64>() / 8., a[323..=330].iter().sum::<f64>() / 8.];
    let mut runs = Vec::new();
    for mode in [ApMode::Daily, ApMode::History] {
        let mut live = Local::open(&[]);
        let workflow = live.tool(WORKFLOW, &json!({}));
        let caps = live.tool(CAPABILITIES, &json!({}));
        let service = SpaceEnv::discover(Model::Nrlmsise00, live.pin, &workflow, &caps).unwrap();
        let trial = Experiment {
            revision: &revision,
            target: &target,
            minutes,
            service,
            max_samples: 4,
            allow_predicted_drivers: false,
            replay_sha256: None,
        };
        let channel = Rc::new(RefCell::new(Session { live: Some(live), ..Default::default() }));
        let mut host = Historical { engine: &engine, archive: &archive, host: Host(channel.clone()), mode };
        let run = engine.hpop_with_spaceenv(trial, &mut host).unwrap();
        assert_eq!(run.samples, 4);
        assert!(!run.predicted_drivers && !run.predicted_eop);
        channel.borrow_mut().live = None;
        {
            let session = channel.borrow();
            assert_eq!(session.recorded.len(), 4);
            for (args, _) in &session.recorded {
                assert_eq!(args["daily_f107_sfu"], f[41]);
                assert!((args["mean81_f107_sfu"].as_f64().unwrap() - tenths as f64 / 810.).abs() < 1e-12);
                assert_eq!(
                    args["ap"]["value"],
                    match mode {
                        ApMode::Daily => json!(day),
                        ApMode::History => json!(bins),
                    }
                );
            }
            let (args, reply) = session.recorded.front().unwrap();
            eprintln!(
                "GFZ {mode:?} yesterday {} mean {tenths}/810 sfu, ap {:?}, solar {} h, GTD7D {} kg/m^3",
                f[41], bins, args["local_apparent_solar_time_hours"], reply["structuredContent"]["effective_density_kg_m3"]
            );
        }
        let replay = Experiment { replay_sha256: Some(run.replay_sha256), ..trial };
        assert_eq!(run, engine.hpop_with_spaceenv(replay, &mut host).unwrap());
        assert!(channel.borrow().recorded.is_empty());
        runs.push(run);
    }
    assert_ne!(runs[0].replay_sha256, runs[1].replay_sha256);
    assert_eq!(engine.scene_revision().as_ref(), Some(&revision));
}
