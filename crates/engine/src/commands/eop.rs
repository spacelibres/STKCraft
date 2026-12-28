//! Explicit local file selection. Save the content identity and policy only.
use crate::*;
use stkcraft_frames::{CIO_MODEL, EQUINOX_MODEL, EarthRotation};
use stkcraft_frames::{Finals2000A, MAX_FINALS_BYTES};

pub(crate) fn eop_json(scene: &Scenario) -> Value {
    let value = if let Some((daily, table)) = scene.daily_eop() {
        let mut v = json!({"product":"finals2000A","bulletin":"A","model":"linear-tai-v1","sha256":daily.sha256,
            "allowPredicted":daily.allow_predicted,"loaded":table.is_some()});
        if let EarthRotation::Iers2010(series) = scene.earth_rotation() {
            v["rotationModel"] = json!(CIO_MODEL);
            v["series"] = json!(stkcraft_frames::CIO_TABLES);
            v["seriesLoaded"] = json!(series.is_some());
        }
        if let Some((first, last, n)) = table.and_then(Finals2000A::coverage) {
            v["coverage"] = json!({"firstUtc":oem_utc_text(first),"lastUtc":oem_utc_text(last),"rows":n});
        }
        v
    } else if let Some(eop) = &scene.eop {
        json!({"ut1MinusUtcS": eop.ut1_minus_utc_s, "xpArcsec": eop.xp_arcsec, "ypArcsec": eop.yp_arcsec})
    } else {
        Value::Null
    };
    stkcraft_trace::function_result("engine::eop_json", || {
        json!({
            "input":{"class":scene.eop_source()},"output":{"sha256":value.get("sha256"),"loaded":value.get("loaded"),"present":!value.is_null()}
        })
    });
    value
}

/// Include only checked digest, policy flags and exact TAI support in computed products.
pub(crate) fn daily_eop_comment(context: &Value) -> String {
    let daily = context.get("dailyEop");
    let comment = daily
        .and_then(|d| {
            let digest = d.get("sha256")?.as_str()?.get(..64).filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()))?;
            let rotation=if d.get("rotationModel").and_then(Value::as_str)==Some(CIO_MODEL) {format!(" rotationModel={CIO_MODEL}")} else {String::new()};
            if d.get("used") == Some(&Value::Bool(false)) {
                return Some(format!("# finals2000A Bulletin=A model=linear-tai-v1 sha256={digest}{rotation} used=false\n"));
            }
            if d.get("used") != Some(&Value::Bool(true)) {
                return None;
            }
            let lo = <Epoch as serde::Deserialize>::deserialize(d.get("supportStartTai")?).ok()?;
            let hi = <Epoch as serde::Deserialize>::deserialize(d.get("supportStopTai")?).ok()?;
            let flag = |key: &str| match d.get(key).and_then(Value::as_bool) {
                Some(true) => "true",
                Some(false) => "false",
                None => "unknown",
            };
            Some(format!(
                "# finals2000A Bulletin=A model=linear-tai-v1 sha256={digest}{rotation} polarPredicted={} ut1Predicted={} allowPredicted={} used=true supportStartTaiSeconds={lo} supportStopTaiSeconds={hi}\n",
                flag("polarPredicted"),
                flag("ut1Predicted"),
                flag("allowPredicted")
            ))
        })
        .unwrap_or_default();
    stkcraft_trace::function_result("engine::daily_eop_comment", || {
        json!({
            "input":{"daily":daily.is_some(),"used":daily.and_then(|d|d.get("used")).and_then(Value::as_bool),"time_scale":"TAI"},
            "output":{"bytes":comment.len()},"error":daily.is_some() && comment.is_empty()
        })
    });
    comment
}

pub(crate) fn cmd_eop_load(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        let scene = engine.require_scenario()?;
        let path = Path::new(string_param(params, "path")?);
        let expected = string_param(params, "sha256")?;
        if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(invalid_params("expected a SHA-256 digest in hexadecimal"));
        }
        let prior = scene.daily_eop().map(|(d, _)| d);
        let allow = optional_bool(params, "allowPredicted", prior.is_some_and(|d| d.allow_predicted))?;
        let saved = scene.earth_rotation().model();
        let model = if params.get("rotationModel").is_some() { string_param(params, "rotationModel")? } else { saved };
        if !optional_bool(params, "replace", false)?
            && prior.is_some_and(|d| d.allow_predicted != allow || !d.sha256.eq_ignore_ascii_case(expected) || model != saved)
        {
            return Err(invalid_params("changing the daily EOP digest, prediction policy or rotation model requires replace=true"));
        }
        let series = match model {
            EQUINOX_MODEL => None,
            CIO_MODEL => Some(engine.cio.clone().ok_or_else(|| invalid_params("host must bind the pinned IERS CIO tables before eop.load"))?),
            _ => return Err(invalid_params("unknown Earth rotation model")),
        };
        let failed = |_: std::io::Error| invalid_params("cannot read local finals2000A file");
        let meta = path.metadata().map_err(failed)?;
        if !meta.is_file() || meta.len() > MAX_FINALS_BYTES as u64 {
            return Err(invalid_params("expected a regular finals2000A file up to 8 MiB"));
        }
        let mut bytes = Vec::new();
        std::fs::File::open(path).map_err(failed)?.take(MAX_FINALS_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(failed)?;
        if bytes.len() as u64 != meta.len() || !format!("{:x}", Sha256::digest(&bytes)).eq_ignore_ascii_case(expected) {
            return Err(invalid_params("daily EOP SHA-256 mismatch or file changed"));
        }
        let table = Finals2000A::parse(&bytes).map_err(|err| invalid_params(err.to_string()))?;
        let scene = engine.require_scenario_mut()?;
        match series {
            Some(data) => scene.set_daily_cio(table, allow, data),
            None => scene.set_daily_eop(table, allow),
        }
        Ok(json!({"eop":eop_json(scene)}))
    })();
    stkcraft_trace::function_result("engine::cmd_eop_load", || {
        json!({
            "input":{"path_supplied":params.get("path").is_some(),"allow_predicted":params.get("allowPredicted").and_then(Value::as_bool),
                "replace":params.get("replace").and_then(Value::as_bool),"explicit_model":params.get("rotationModel").is_some()},
            "output":result.as_ref().ok().and_then(|v|v.get("eop")),"error":result.as_ref().err().map(error_class)
        })
    });
    result
}

impl Engine {
    /// Host availability only. Traced by bind_cio_tables and the EOP editor.
    pub const fn has_cio_tables(&self) -> bool {
        self.cio.is_some()
    }

    /// Install comparison data from a trusted host, including an in-memory
    /// WASM host. Only explicit scenario binding can change the mission model.
    pub fn bind_cio_tables(&mut self, tables: [&[u8]; 3]) -> Result<(), EngineError> {
        let result = stkcraft_frames::IersCio::parse(tables)
            .map_err(|_| invalid_params("expected the three pinned IERS 2010 CIO tables"))
            .map(|series| self.cio = Some(Arc::new(series)));
        stkcraft_trace::function_result("engine::Engine::bind_cio_tables", || {
            json!({
            "input":{"bytes":tables.map(<[u8]>::len),"expected":stkcraft_frames::CIO_TABLES},
            "output":{"loaded":self.cio.is_some()},"error":result.as_ref().err().map(error_class)})
        });
        result
    }

    /// Host-only startup option. Never accept a directory from a tool request.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn bind_cio_directory(&mut self, dir: &Path) -> Result<(), EngineError> {
        use stkcraft_frames::{CIO_TABLES, MAX_CIO_TABLE_BYTES};
        let result = (|| {
            let mut tables: [Vec<u8>; 3] = Default::default();
            for (buf, (name, _)) in tables.iter_mut().zip(CIO_TABLES) {
                let path = dir.join(name);
                let failed = |_: std::io::Error| invalid_params("cannot read an IERS CIO table");
                let meta = path.symlink_metadata().map_err(failed)?;
                if !meta.is_file() || meta.len() > MAX_CIO_TABLE_BYTES as u64 {
                    return Err(invalid_params("expected a regular IERS CIO table of at most 192 KiB"));
                }
                std::fs::File::open(path).map_err(failed)?.take(MAX_CIO_TABLE_BYTES as u64 + 1).read_to_end(buf).map_err(failed)?;
            }
            self.bind_cio_tables(tables.each_ref().map(Vec::as_slice))
        })();
        stkcraft_trace::function_result("engine::Engine::bind_cio_directory", || {
            json!({
            "input":{"expected":CIO_TABLES,"limit_bytes":MAX_CIO_TABLE_BYTES},"output":{"loaded":self.cio.is_some()},
            "error":result.as_ref().err().map(error_class)})
        });
        result
    }
}

fn earth_fixed(engine: &Engine, t: Epoch, eop: &stkcraft_frames::Eop, mode: &str) -> Result<Value, EngineError> {
    let result = (|| {
        if !matches!(mode, "mission" | "compare") {
            return Err(invalid_params("rotation must be mission or compare"));
        }
        let selected = engine.require_scenario()?.earth_rotation();
        let use_cio = matches!(selected, EarthRotation::Iers2010(_));
        let source = match selected {
            EarthRotation::Equinox => engine.cio.as_deref(),
            EarthRotation::Iers2010(series) => series.as_deref(),
        };
        let angles = |a: stkcraft_frames::EarthAttitude| {
            json!({
            "icrfToFixed":a.icrf_to_fixed.m,"poleRaRad":a.pole_ra_rad,"poleDecRad":a.pole_dec_rad,
            "rotationFromNodeRad":a.rotation_rad})
        };
        let mut out = json!({"comparisonAvailable":source.is_some()});
        let equinox = if !use_cio || mode == "compare" {
            let a = stkcraft_frames::EarthAttitude::mission(t, eop).map_err(ScenarioError::from)?;
            let mut value = angles(a);
            value["model"] = json!(EQUINOX_MODEL);
            out[if use_cio { "comparison" } else { "mission" }] = value;
            Some(a)
        } else {
            None
        };
        if use_cio || mode == "compare" {
            let tables = source.ok_or_else(|| invalid_params("host must bind the IERS CIO tables for comparison"))?;
            let r = tables.orientation(t, eop, None).map_err(ScenarioError::from)?;
            let mut reference = angles(r.attitude);
            reference["model"] = json!(CIO_MODEL);
            reference["cipOffsetApplied"] = json!(false);
            reference["series"] = json!(stkcraft_frames::CIO_TABLES);
            reference["cipX"] = json!(r.cip_x);
            reference["cipY"] = json!(r.cip_y);
            reference["cioLocatorRad"] = json!(r.s_rad);
            reference["tioLocatorRad"] = json!(r.tio_rad);
            reference["earthRotationAngleRad"] = json!(r.era_rad);
            out[if use_cio { "mission" } else { "comparison" }] = reference;
            if let Some(a) = equinox {
                out["separationRad"] = json!(a.separation_rad(&r.attitude));
            }
        }
        Ok(out)
    })();
    stkcraft_trace::function_result("engine::earth_fixed", || {
        json!({
        "input":{"epoch_tai":t.parts().ok(),"compare":mode=="compare","xp_arcsec":eop.xp_arcsec,"yp_arcsec":eop.yp_arcsec,
            "ut1_minus_utc_s":eop.ut1_minus_utc_s},"output":result.as_ref().ok(),"error":result.as_ref().err().map(error_class)})
    });
    result
}

pub(crate) fn cmd_eop_at(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        let scene = engine.require_scenario()?;
        let t = match params.get("epoch") {
            Some(_) if params.get("minutes").is_some() => return Err(invalid_params("supply either epoch or minutes")),
            Some(v) if v.is_string() => parse_scenario_epoch(v)?,
            Some(_) => return Err(invalid_params("expected epoch string")),
            None => scene.time_at(f64_param(params, "minutes", engine.minutes)?)?,
        };
        let orientation = scene.orientation_at(t)?;
        let mut record = orientation.record();
        if params.get("rotation").is_some() {
            record["earthFixed"] = earth_fixed(engine, t, &orientation.value, string_param(params, "rotation")?)?;
        }
        record["epochUtc"] = json!(t.to_utc()?.format("%Y-%m-%dT%H:%M:%S%.fZ").to_string());
        record["eop"] = eop_json(scene);
        Ok(record)
    })();
    stkcraft_trace::function_result("engine::cmd_eop_at", || {
        json!({
            "input":{"rotation_requested":params.get("rotation").is_some(),"explicit_epoch":params.get("epoch").is_some(),"minutes_tai":params.get("minutes").and_then(Value::as_f64)},
            "output":result.as_ref().ok(),"error":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn cmd_eop_set(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        let scene = engine.require_scenario()?;
        let current = scene.eop.clone().unwrap_or_default();
        let number =
            |keys: &[&str], default| if scene.daily_eop().is_some() { required_number(params, keys) } else { optional_number(params, keys, default) };
        let eop = Eop {
            ut1_minus_utc_s: number(&["ut1MinusUtcS", "ut1"], current.ut1_minus_utc_s)?,
            xp_arcsec: number(&["xpArcsec", "xp"], current.xp_arcsec)?,
            yp_arcsec: number(&["ypArcsec", "yp"], current.yp_arcsec)?,
            source: "user".into(),
            version: "1".into(),
        };
        let scene = engine.require_scenario_mut()?;
        scene.set_constant_eop(eop).map_err(|err| invalid_params(format!("eop: {err}")))?;
        Ok(json!({"eop":eop_json(scene)}))
    })();
    stkcraft_trace::function_result("engine::cmd_eop_set", || {
        json!({
            "input":{"fields":params.as_object().map(|m|m.len())},"output":result.as_ref().ok(),"error":result.as_ref().err().map(error_class)
        })
    });
    result
}
