//! N7 owner-run comparisons. Only exact OEM nodes are evidence. No external
//! application, file named in a project, or scenario-selected code is run.
use anyhow::{Context, Result, bail, ensure};
use num_bigint::BigInt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
};
use stkcraft_engine::Engine;
use stkcraft_formats::{
    ccsds, ndm_xml,
    timecode::{TimeSystem, parse_ascii_time},
};
use stkcraft_mathlib::exact::exact_units;
use stkcraft_scenario::{BodyId, Frame, ObjectRef, OrbitSource, Propagator, Scenario};
use stkcraft_time::{Epoch, TimeSpan};
use stkcraft_trace::function_result;

#[cfg(test)]
mod tests;

const USAGE: &str = "no STK measurement inferred. Use parity plan PROJECT SPEC NEW_PLAN | parity measure PROJECT PLAN PLAN_SHA OEM OEM_SHA NEW_REPORT | parity verify PROJECT PLAN PLAN_SHA OEM OEM_SHA REPORT REPORT_SHA";
// Inclusive one-minute nodes over seven days. Bound the number of mission
// evaluations as well as the bytes parsed from the OEM and project.
const MAX_ROWS: usize = 10081;
const MAX_PLAN: u64 = 8192;
const MAX_REPORT: u64 = 16 * 1024 * 1024;
const THEOREM: &str = "Stkcraft.module_orbit_residual";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Spec {
    reference: String,
    object_id: u32,
    oem_object_id: String,
    propagator: String,
    frame: String,
    time_system: String,
    step_seconds: u32,
    position_limit_km: f64,
    velocity_limit_km_s: f64,
}

struct Case {
    engine: Engine,
    spec: Spec,
    frame: Frame,
    system: TimeSystem,
    name: String,
    grid: Vec<(Epoch, f64)>,
    plan: Vec<u8>,
}

fn sha(bytes: &[u8]) -> String {
    let digest = format!("{:x}", Sha256::digest(bytes));
    function_result("xtask::parity::sha", || json!({"input":{"bytes":bytes.len()},"output":{"sha256":digest}}));
    digest
}

// Check a regular file before opening it. Read into a bounded buffer once,
// then parse the very same bytes whose digest was checked.
fn input(path: &str, limit: u64, pin: Option<&str>) -> Result<Vec<u8>> {
    let result = (|| {
        let file = Path::new(path);
        let meta = file.symlink_metadata().context("input file unavailable")?;
        ensure!(meta.is_file() && (1..=limit).contains(&meta.len()), "expected a bounded regular file");
        let mut bytes = Vec::new();
        fs::File::open(file).context("cannot open input")?.take(limit.saturating_add(1)).read_to_end(&mut bytes).context("cannot read input")?;
        ensure!(bytes.len() as u64 == meta.len(), "input size changed");
        if let Some(pin) = pin {
            ensure!(sha(&bytes) == pin, "input SHA-256 mismatch");
        }
        Ok(bytes)
    })();
    function_result(
        "xtask::parity::input",
        || json!({"input":{"limit_bytes":limit,"pinned":pin.is_some()},"output":{"bytes":result.as_ref().ok().map(Vec::len)},"error":result.is_err()}),
    );
    result
}

fn publish(path: &str, bytes: &[u8]) -> Result<()> {
    let result = (|| {
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(path).context("destination must be a new file")?;
        file.write_all(bytes).and_then(|_| file.sync_all()).context("incomplete output, discard it")?;
        Ok::<_, anyhow::Error>(())
    })();
    function_result("xtask::parity::publish", || json!({"input":{"bytes":bytes.len()},"output":{"written":result.is_ok()},"error":result.is_err()}));
    result
}

impl Case {
    fn new(project: &[u8], spec: Spec) -> Result<Self> {
        let id = spec.object_id;
        let result = (|| {
            if spec.reference != "public" {
                let v = spec
                    .reference
                    .strip_prefix("stk-")
                    .and_then(|s| semver::Version::parse(s).ok())
                    .context("use public or stk-MAJOR.MINOR.PATCH")?;
                ensure!(v.major != 0 && v.pre.is_empty() && v.build.is_empty(), "expected a released STK version");
            }
            ensure!(
                (1..=64).contains(&spec.oem_object_id.len()) && spec.oem_object_id.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b)),
                "invalid OEM object ID"
            );
            ensure!(
                [spec.position_limit_km, spec.velocity_limit_km_s].iter().all(|v| v.is_finite() && *v > 0.),
                "limits must be positive and finite"
            );
            let frame = match spec.frame.as_str() {
                "ICRF" => Frame::Icrf,
                "GCRF" => Frame::Gcrf,
                "EME2000" => Frame::J2000,
                "TEME" => Frame::Teme,
                _ => bail!("unsupported comparison axes"),
            };
            let system = match spec.time_system.as_str() {
                "UTC" => TimeSystem::Utc,
                "TAI" => TimeSystem::Tai,
                _ => bail!("expected UTC or TAI"),
            };
            let scene = Scenario::from_json_bytes(project).map_err(|_| anyhow::anyhow!("invalid project"))?;
            let engine = Engine::from_project_snapshot(scene, None, None).map_err(|_| anyhow::anyhow!("project cannot be detached"))?;
            let scene = engine.require_scenario().context("missing scenario")?;
            let Some(ObjectRef::Satellite(s)) = scene.object_by_id(id) else { bail!("expected a satellite ID") };
            let OrbitSource::Tle { propagator, .. } = &s.orbit_source else { bail!("comparison requires an independently propagated TLE") };
            ensure!(
                s.body == BodyId::Earth && *propagator != Propagator::Hpop && propagator.as_str() == spec.propagator,
                "expected matching SGP4, TwoBody, J2 or J4 around Earth"
            );
            let name = s.name.clone();
            let step = i128::from(spec.step_seconds) * 1_000_000_000;
            let span = scene.stop.duration_since(scene.start).context("invalid scenario span")?.as_nanoseconds();
            ensure!(step > 0 && span > 0 && span % step == 0, "the step must exactly partition the scenario");
            let n = usize::try_from(span / step)
                .ok()
                .and_then(|v| v.checked_add(1))
                .filter(|n| (2..=MAX_ROWS).contains(n))
                .context("expected 2 to 10081 nodes")?;
            let mut grid = Vec::with_capacity(n);
            for i in 0..n {
                let t = scene.start.checked_add(TimeSpan::from_nanoseconds(i as i128 * step)).context("epoch overflow")?;
                let minutes = t.duration_since(scene.epoch).context("offset overflow")?.seconds_f64() / 60.;
                // Mission APIs accept f64 minutes. A rounded tick is a different comparison.
                ensure!(scene.time_at(minutes).ok() == Some(t), "mission time loses nanoseconds at node {i}");
                grid.push((t, minutes));
            }
            let plan = serde_json::to_vec_pretty(&json!({
                "schema":"stkcraft.orbit-plan.v1","software":env!("CARGO_PKG_VERSION"),"projectSha256":sha(project),
                "nameSha256":sha(name.as_bytes()),"spec":spec,"samples":n,"center":"EARTH","strict":true,
                "startTaiNs":scene.start.tai_nanoseconds().to_string(),"stopTaiNs":scene.stop.tai_nanoseconds().to_string(),
                "epochTaiNs":scene.epoch.tai_nanoseconds().to_string(),"stepScale":"TAI","toleranceEncoding":"binary64",
                "taiOriginUtc":"2000-01-01T00:00:00Z","referenceAuthenticated":false
            }))?;
            Ok(Self { engine, spec, frame, system, name, grid, plan })
        })();
        function_result(
            "xtask::parity::Case::new",
            || json!({"input":{"object_id":id,"project_bytes":project.len()},"output":{"samples":result.as_ref().ok().map(|c|c.grid.len()),"time_scale":"TAI"},"error":result.is_err()}),
        );
        result
    }
}

impl Case {
    // This is a comparison of original samples, not an OEM propagation path.
    // In particular TEME is never re-labelled as ICRF or passed to the interpolator.
    fn nodes(&self, raw: &[u8]) -> Result<ccsds::Oem> {
        let result = (|| {
            let text = std::str::from_utf8(raw).context("OEM must be UTF-8")?;
            let doc = if text.trim_start().starts_with('<') { ndm_xml::parse_oem_xml(text) } else { ccsds::parse_oem(text) }
                .map_err(|_| anyhow::anyhow!("invalid CCSDS OEM"))?;
            let [s] = doc.segments.as_slice() else { bail!("expected exactly one OEM segment") };
            ensure!(
                doc.version == "2.0"
                    && doc.extra.is_empty()
                    && !doc.originator.trim().is_empty()
                    && parse_ascii_time(&doc.creation_date, TimeSystem::Utc).is_ok(),
                "invalid OEM 2.0 header"
            );
            ensure!(s.object_name == self.name && s.object_id.as_deref() == Some(&self.spec.oem_object_id), "wrong OEM object");
            ensure!(
                s.center_name.eq_ignore_ascii_case("EARTH") && s.ref_frame == self.spec.frame && s.time_system == self.spec.time_system,
                "wrong center, frame or time system"
            );
            ensure!(
                s.extra.is_empty() && s.accelerations.len() == s.states.len() && s.accelerations.iter().all(Option::is_none),
                "unsupported OEM metadata or acceleration"
            );
            ensure!(s.states.len() == self.grid.len(), "wrong number of OEM nodes");
            if self.frame == Frame::Teme {
                ensure!(
                    s.interpolation.is_none() && s.interpolation_degree.is_none(),
                    "TEME comparisons require samples without interpolation metadata"
                );
            } else {
                // Validate any interpolation declaration with the shared OEM policy.
                stkcraft_formats::oem::oem_ephemeris(&doc).context("unusable OEM")?;
            }
            let scene = self.engine.require_scenario().context("missing scenario")?;
            for (text, t) in [(&s.start_time, scene.start), (&s.stop_time, scene.stop)]
                .into_iter()
                .chain(s.useable_start_time.iter().map(|x| (x, scene.start)))
                .chain(s.useable_stop_time.iter().map(|x| (x, scene.stop)))
            {
                ensure!(parse_ascii_time(text, self.system).ok() == Some(t), "wrong OEM span");
            }
            for (i, (state, (t, _))) in s.states.iter().zip(&self.grid).enumerate() {
                ensure!(parse_ascii_time(&state.epoch, self.system).ok() == Some(*t), "wrong epoch at node {i}");
            }
            Ok(doc)
        })();
        function_result(
            "xtask::parity::Case::nodes",
            || json!({"input":{"bytes":raw.len(),"object_id":self.spec.object_id,"frame":self.frame.as_str(),"time_scale":self.system.as_str()},"output":{"samples":result.as_ref().ok().map(|_|self.grid.len())},"error":result.is_err()}),
        );
        result
    }

    fn measure(&self, raw: &[u8]) -> Result<(Vec<u8>, bool)> {
        let result = (|| {
            let doc = self.nodes(raw)?;
            let s = doc.segments.first().context("missing OEM segment")?;
            let mission = self.engine.mission_snapshot();
            let scene = self.engine.require_scenario().context("missing scenario")?;
            let mut pos = Maximum::default();
            let mut vel = Maximum::default();
            let mut rows = Vec::with_capacity(self.grid.len());
            let mut failures = 0;
            for (i, ((t, minutes), expected)) in self.grid.iter().zip(&s.states).enumerate() {
                let actual =
                    mission.mission_state(&self.name, self.frame, *minutes).with_context(|| format!("mission state unavailable at node {i}"))?;
                let requested = scene.state_identity(&self.name, *minutes).context("source identity unavailable")?;
                actual.identity.check(&requested).context("mission identity changed")?;
                ensure!(
                    actual.identity.epoch_tai == *t
                        && actual.identity.object_id == self.spec.object_id
                        && actual.frame == self.frame
                        && actual.parent_body == BodyId::Earth,
                    "state mismatch at node {i}"
                );
                let p = actual.position;
                let v = actual.velocity;
                let (dr, r, pr) = pos.observe(i, [p.x, p.y, p.z], expected.position, self.spec.position_limit_km, "km")?;
                let (dv, speed, pv) = vel.observe(i, [v.x, v.y, v.z], expected.velocity, self.spec.velocity_limit_km_s, "km/s")?;
                failures += usize::from(!pr || !pv);
                rows.push(json!({"node":i,"taiNs":t.tai_nanoseconds().to_string(),"deltaKm":dr,"deltaKmS":dv,
                    "normKm":r,"normKmS":speed,"positionPass":pr,"velocityPass":pv}));
            }
            let passed = failures == 0;
            let report = json!({
                "schema":"stkcraft.orbit-comparison.v1","software":env!("CARGO_PKG_VERSION"),
                "planSha256":sha(&self.plan),"referenceSha256":sha(raw),"referenceDeclared":self.spec.reference,
                "originatorSha256":sha(doc.originator.as_bytes()),"referenceAuthenticated":false,"productParity":"unverified",
                "frame":self.spec.frame,"center":"EARTH","propagator":self.spec.propagator,"objectId":self.spec.object_id,
                "timeScale":"TAI","taiOriginUtc":"2000-01-01T00:00:00Z","samples":rows.len(),"failedSamples":failures,"withinLimits":passed,
                "maxPositionErrorKm":pos.display,"maxVelocityErrorKmS":vel.display,
                "positionLimitKm":self.spec.position_limit_km,"velocityLimitKmS":self.spec.velocity_limit_km_s,
                "criterion":"squaredDistance < squaredLimit (exact binary64 operands)","criterionLemma":THEOREM,
                "worstPositionNode":pos.node,"worstVelocityNode":vel.node,"delta":"mission minus reference","rows":rows
            });
            let bytes = serde_json::to_vec(&report)?;
            ensure!(bytes.len() as u64 <= MAX_REPORT, "report exceeds byte limit");
            Ok::<_, anyhow::Error>((bytes, passed))
        })();
        function_result(
            "xtask::parity::Case::measure",
            || json!({"input":{"samples":self.grid.len(),"object_id":self.spec.object_id,"frame":self.frame.as_str(),"time_scale":"TAI"},"output":{"within_limits":result.as_ref().ok().map(|(_,ok)|ok)},"error":result.is_err()}),
        );
        result
    }
}

#[derive(Default)]
struct Maximum {
    node: usize,
    squared: BigInt,
    display: f64,
}

impl Maximum {
    /// Keep the earliest tie. The display norm and signed components may round,
    /// so neither the decision nor the worst sample uses those display values.
    fn observe(&mut self, i: usize, a: [f64; 3], b: [f64; 3], limit: f64, unit: &'static str) -> Result<([f64; 3], f64, bool)> {
        let result = (|| {
            ensure!(limit > 0., "nonpositive limit");
            let units = |x| exact_units(x).context("nonfinite operand");
            let radius = units(limit)?;
            let mut squared = BigInt::default();
            let mut norm = 0_f64;
            let mut delta = [0.; 3];
            for ((x, y), d) in a.into_iter().zip(b).zip(&mut delta) {
                let z = units(x)? - units(y)?;
                squared += &z * &z;
                *d = x - y;
                norm = norm.hypot(*d);
            }
            ensure!(norm.is_finite(), "unrepresentable residual");
            let pass = squared < &radius * &radius;
            if squared > self.squared {
                self.squared = squared;
                self.node = i;
                self.display = norm;
            }
            Ok((delta, norm, pass))
        })();
        function_result(
            "xtask::parity::Maximum::observe",
            || json!({"input":{"node":i,"unit":unit,"limit":limit},"output":{"worst":self.node,"passes":result.as_ref().ok().map(|v|v.2)},"error":result.is_err()}),
        );
        result
    }
}

pub(super) fn run(args: &[String]) -> Result<()> {
    let result = (|| {
        match args {
            [op, project, spec, out] if op == "plan" => {
                let spec = serde_json::from_slice(&input(spec, MAX_PLAN, None)?).context("invalid comparison specification")?;
                let case = Case::new(&input(project, stkcraft_scenario::MAX_SCENARIO_BYTES, None)?, spec)?;
                publish(out, &case.plan)?;
                println!("{}", json!({"planSha256":sha(&case.plan),"samples":case.grid.len(),"referenceAuthenticated":false}));
            }
            [op, project, plan, plan_pin, oem, oem_pin, report, rest @ ..]
                if (op == "measure" && rest.is_empty()) || (op == "verify" && rest.len() == 1) =>
            {
                let frozen = input(plan, MAX_PLAN, Some(plan_pin))?;
                let plan: Value = serde_json::from_slice(&frozen).context("invalid plan")?;
                let spec = serde_json::from_value(plan.get("spec").context("missing specification")?.clone()).context("bad specification")?;
                let case = Case::new(&input(project, stkcraft_scenario::MAX_SCENARIO_BYTES, None)?, spec)?;
                ensure!(case.plan == frozen, "project, plan or software changed");
                let raw = input(oem, ccsds::MAX_MESSAGE_BYTES as u64, Some(oem_pin))?;
                let (bytes, pass) = case.measure(&raw)?;
                if let Some(pin) = rest.first() {
                    ensure!(input(report, MAX_REPORT, Some(pin))? == bytes, "report does not reproduce");
                } else {
                    publish(report, &bytes)?;
                }
                println!(
                    "{}",
                    json!({"reportSha256":sha(&bytes),"replayed":op=="verify","withinLimits":pass,"samples":case.grid.len(),"productParity":"unverified"})
                );
                ensure!(pass, "at least one sample failed its strict limit");
            }
            _ => bail!(USAGE),
        }
        Ok(())
    })();
    function_result(
        "xtask::parity::run",
        || json!({"input":{"argc":args.len(),"plan":args.first().is_some_and(|v|v=="plan"),"verify":args.first().is_some_and(|v|v=="verify")},"output":{"ok":result.is_ok()},"error":result.is_err()}),
    );
    result
}
