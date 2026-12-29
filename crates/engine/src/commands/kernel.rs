//! SPICE kernel loading, listing, state, trajectory, orientation and GM binding commands.

use crate::*;

mod pointing;
pub(crate) use pointing::{PointingSource, cmd_kernel_pointing};

pub(crate) fn cmd_kernel_bind_gm(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    engine.require_scenario()?;
    let id = kernel_integer(params, &["body"])?;
    let convention = dynamical_convention(params, "dynamicalConvention")?;
    if convention == DynamicalConvention::GeocentricTtScaled && id != BodyId::Earth.naif_id() {
        return Err(invalid_params("geocentricTtScaled is supported only for Earth"));
    }
    let path = PathBuf::from(string_param(params, "path")?);
    let path = std::fs::canonicalize(&path).map_err(|error| invalid_params(format!("PCK path: {error}")))?;
    let path_text = path.to_str().ok_or_else(|| invalid_params("PCK path is not Unicode"))?.to_string();
    let (sha256, gm) = read_pck_gm(&path, id)?;
    let expected = string_param(params, "sha256")?;
    if expected.len() != 64 || !expected.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(invalid_params("sha256: expected a 64-digit hexadecimal string"));
    }
    if !sha256.eq_ignore_ascii_case(expected) {
        return Err(invalid_params("PCK SHA-256 does not match requested identity"));
    }
    let binding = GmBinding {
        naif_id: id,
        path: path_text,
        sha256,
        variable: format!("BODY{id}_GM"),
        gm_bits: format!("{:016x}", gm.to_bits()),
        source_kind: "user-supplied".into(),
        dynamical_convention: convention,
    };
    binding.validate()?;
    engine.require_scenario_mut()?.set_gm_binding(binding.clone())?;
    Ok(
        json!({"body":id,"variable":binding.variable,"path":binding.path,"sha256":binding.sha256,"gm":gm,"gmBits":binding.gm_bits,"unit":"km**3/s**2","sourceKind":"user-supplied","dynamicalConvention":convention,"integrity":"content-matched"}),
    )
}

pub(crate) fn kernel_integer(params: &Value, keys: &[&str]) -> Result<i32, EngineError> {
    let value = required_number(params, keys)?;
    if !value.is_finite() || value.fract() != 0.0 || value < f64::from(i32::MIN) || value > f64::from(i32::MAX) {
        return Err(invalid_params(format!("{}: expected an integer", keys.first().copied().unwrap_or("value"))));
    }
    Ok(value as i32)
}

pub(crate) fn optional_kernel_integer(params: &Value, key: &str) -> Result<Option<i32>, EngineError> {
    match params.get(key) {
        Some(value) => {
            let number = value.as_f64().ok_or_else(|| invalid_params(format!("{key}: expected an integer")))?;
            if !number.is_finite() || number.fract() != 0.0 || number < f64::from(i32::MIN) || number > f64::from(i32::MAX) {
                return Err(invalid_params(format!("{key}: expected an integer")));
            }
            Ok(Some(number as i32))
        }
        None => Ok(None),
    }
}

pub(crate) fn cmd_kernel_load(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        if params.get("__preparedManualSpk").is_some() {
            let prepared = engine.prepared_manual_spk.take().ok_or_else(|| invalid_params("prepared SPK is unavailable"))?;
            if !Arc::ptr_eq(&engine.kernel_load_identity, &prepared.ticket.identity) {
                return Err(invalid_params("SPK preparation belongs to a different engine"));
            }
            if engine.kernel_generation() != prepared.ticket.generation {
                return Err(EngineError::StaleKernelLoad);
            }
            let path = prepared.ticket.path;
            let hash = prepared.ticket.sha256;
            let verified = prepared.verified;
            let loaded = LoadedKernel {
                origin: KernelLoadOrigin::Manual,
                path: verified.path,
                bytes: verified.bytes,
                content_sha256: verified.sha256.clone(),
                text_sha256: Some(verified.sha256),
                data: KernelData::Spk(verified.spk),
            };
            let kind = engine.commit_manual_kernel(loaded)?;
            return Ok(kernel_load_result(&path, kind, engine.kernels.len(), Some(&hash)));
        }
        let path = PathBuf::from(string_param(params, "path")?);
        stkcraft_scenario::validate_scenario_path(&path)?;
        let expected = match params.get("expectedKind") {
            None => KernelExpectation::Any,
            Some(Value::String(value)) if value == "spk" => KernelExpectation::Spk,
            Some(Value::String(value)) if value == "non-spk" => KernelExpectation::NonSpk,
            Some(Value::String(value)) if value == "binary-pck" => KernelExpectation::BinaryPck,
            Some(Value::String(value)) if value == "text-pck" => KernelExpectation::TextPck,
            Some(_) => return Err(invalid_params("expectedKind: expected spk, binary-pck, text-pck or non-spk")),
        };
        let sha256 = match params.get("sha256") {
            None => None,
            Some(Value::String(value)) if value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit()) => Some(value.as_str()),
            Some(_) => return Err(invalid_params("sha256: expected a 64-digit hexadecimal string")),
        };
        let kind = engine.insert_kernel(&path, expected, sha256)?;
        Ok(kernel_load_result(&path, kind, engine.kernels.len(), sha256))
    })();
    stkcraft_trace::function_result("engine::cmd_kernel_load", || {
        json!({
            "input":{"binary_pck":params.get("expectedKind").and_then(Value::as_str)==Some("binary-pck"),
                "text_pck":params.get("expectedKind").and_then(Value::as_str)==Some("text-pck"),"pinned":params.get("sha256").is_some()},
            "output":{"kind":result.as_ref().ok().and_then(|v|v.get("kind")),"count":engine.kernels.len()},"error":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn kernel_load_result(path: &Path, kind: &str, count: usize, sha256: Option<&str>) -> Value {
    let mut result = json!({"path": path.display().to_string(), "kind": kind, "count": count});
    if kind == "meta" {
        result["mode"] = json!("metadata-only");
        result["childrenLoaded"] = json!(false);
    }
    if sha256.is_some() {
        result["sha256"] = json!(sha256);
        result["integrity"] = json!("content-matched");
        result["sourceKind"] = json!("user-supplied");
    }
    result
}

pub(crate) fn kernel_segments(kernel: &LoadedKernel) -> Value {
    match &kernel.data {
        KernelData::Spk(spk) => Value::Array(
            spk.segments()
                .iter()
                .map(|segment| {
                    json!({
                        "target": segment.target,
                        "center": segment.center,
                        "frame": segment.frame,
                        "dataType": segment.data_type,
                        "startEt": segment.start_et,
                        "stopEt": segment.stop_et,
                    })
                })
                .collect(),
        ),
        KernelData::BinaryPck(pck) => Value::Array(
            pck.segments()
                .iter()
                .map(|segment| {
                    json!({
                        "body": segment.body,
                        "frame": segment.frame,
                        "dataType": segment.data_type,
                        "startEt": segment.start_et,
                        "stopEt": segment.stop_et,
                    })
                })
                .collect(),
        ),
        KernelData::Ck(ck) => Value::Array(
            ck.segments()
                .iter()
                .map(|segment| {
                    json!({
                        "instrument": segment.instrument,
                        "frame": segment.frame,
                        "dataType": segment.data_type,
                        "startEt": segment.start_et,
                        "stopEt": segment.stop_et,
                    })
                })
                .collect(),
        ),
        KernelData::TextPck { .. } | KernelData::Lsk(_) | KernelData::Fk(_) | KernelData::Meta(_) => Value::Array(Vec::new()),
    }
}

pub(crate) fn kernel_json(kernel: &LoadedKernel) -> Value {
    let mut entry = json!({
        "path": kernel.path.display().to_string(),
        "kind": kernel.kind(),
        "loadOrigin": match kernel.origin { KernelLoadOrigin::Manual => "user-supplied", KernelLoadOrigin::Managed => "managed-catalog" },
        "bytes": kernel.bytes,
        "segments": kernel_segments(kernel),
    });
    if let KernelData::Spk(spk) = &kernel.data {
        entry["frame1Axes"] = json!(spk.frame1_axes().as_str());
    }
    stkcraft_trace::function_result("engine::kernel_json", || {
        json!({
            "input":{"kind":kernel.kind(),"bytes":kernel.bytes},"output":{"frame1_axes":entry.get("frame1Axes"),"segments":entry.get("segments").and_then(Value::as_array).map(Vec::len)}
        })
    });
    if let Some(sha256) = &kernel.text_sha256 {
        entry["sha256"] = json!(sha256);
    }
    if let KernelData::Meta(meta) = &kernel.data {
        let base = kernel.path.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
        entry["kernelPaths"] = json!(meta.kernel_paths);
        entry["resolved"] = json!(meta.resolve(base).iter().map(|path| path.display().to_string()).collect::<Vec<_>>());
    }
    entry
}

pub(crate) fn cmd_kernel_list(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result = optional_bool(params, "summary", false).map(|summary| {
        let mut reply = if summary {
            // A request for provenance must not expand paths or segment lists.
            let rows: Vec<_> = engine
                .kernels
                .iter()
                .map(|k| {
                    json!({
                        "kind":k.kind(),"loadOrigin":k.origin_label(),"sha256":k.content_sha256,"bytes":k.bytes
                    })
                })
                .collect();
            json!({"count":rows.len(),"kernels":rows,"priorityOrder":"low-to-high",
                "loadedKernelSetSha256":hex_digest(&kernel_set_identity(&engine.kernels))})
        } else {
            let kernels = engine.kernels.iter().map(|k| kernel_json(k)).collect::<Vec<_>>();
            json!({"count":kernels.len(),"kernels":kernels})
        };
        if let Some(source) = &engine.pointing {
            reply["pointingSource"] = source.identity.clone();
        }
        reply
    });
    stkcraft_trace::function_result("engine::cmd_kernel_list", || {
        json!({
            "input":{"loaded":engine.kernels.len(),"summary":params.get("summary").and_then(Value::as_bool),
                "pointing_source":engine.pointing.as_ref().map(|p|p.identity.get("sha256"))},
            "output":{"listed":result.as_ref().ok().and_then(|v|v.get("count")),"kernel_set_sha256":result.as_ref().ok().and_then(|v|v.get("loadedKernelSetSha256"))},
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn cmd_kernel_constants(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        let body = kernel_integer(params, &["body"])?;
        let pin = checked_kernel_set(engine, params)?;
        let peers = match params.get("compareWith") {
            None => &[][..],
            Some(ids) => ids
                .as_array()
                .filter(|ids| (1..=31).contains(&ids.len()))
                .ok_or_else(|| invalid_params("compareWith requires 1 to 31 other NAIF body IDs"))?
                .as_slice(),
        };
        if !peers.is_empty() && pin.is_none() {
            return Err(invalid_params("comparison requires expectedKernelSetSha256 from kernel.list"));
        }
        let strict = match params.get("requireComplete") {
            Some(_) if peers.is_empty() => return Err(invalid_params("requireComplete needs compareWith")),
            Some(value) => value.as_bool().ok_or_else(|| invalid_params("requireComplete must be boolean"))?,
            None => false,
        };
        // Bound work before any lookup. A repeated ID would count one body twice.
        let mut ids = vec![body];
        for raw in peers {
            let id =
                raw.as_i64().and_then(|n| i32::try_from(n).ok()).ok_or_else(|| invalid_params("compareWith requires signed 32-bit integer IDs"))?;
            if ids.contains(&id) {
                return Err(invalid_params("comparison IDs must be distinct"));
            }
            ids.push(id);
        }
        let source = |item: KernelConstantSource| {
            let mut out = json!({"sha256":item.sha256});
            if pin.is_none() {
                out["path"] = json!(item.path);
            }
            out
        };
        let read = |id: i32| -> Result<Value, EngineError> {
            let constants = engine.body_constants(id)?;
            // Read the winning file by its verified content identity. Do not
            // reselect by body or inspect unrelated variables in a lower pool.
            let mut components = Vec::new();
            if !peers.is_empty() {
                let mut append = |source: &KernelConstantSource, field: &str, words: &[f64]| -> Result<(), EngineError> {
                    let pck = engine
                        .kernels
                        .iter()
                        .find_map(|k| match &k.data {
                            KernelData::TextPck { parsed } if k.text_sha256.as_ref() == Some(&source.sha256) => parsed.standalone_source(),
                            _ => None,
                        })
                        .ok_or(EngineError::StaleAnalysis)?;
                    let record = match field {
                        "GM" => pck.gm_record(id),
                        "RADII" => pck.radii_record(id),
                        _ => return Err(EngineError::StaleAnalysis),
                    }
                    .map_err(|_| EngineError::StaleAnalysis)?
                    .ok_or(EngineError::StaleAnalysis)?;
                    if record.values.len() != words.len() || record.tokens.len() != words.len() {
                        return Err(EngineError::StaleAnalysis);
                    }
                    for (component, ((value, token), word)) in record.values.iter().zip(record.tokens).zip(words).enumerate() {
                        if word.to_bits() != value.to_bits() {
                            return Err(EngineError::StaleAnalysis);
                        }
                        let axis = if field == "RADII" { ["x", "y", "z"].get(component).copied() } else { None };
                        components.push(json!({"field":record.field,"component":component,"axis":axis,"unit":record.unit,
                            "fileSha256":source.sha256,"binary64":format!("{:016x}",word.to_bits()),
                            "tokenSha256":format!("{:x}",Sha256::digest(token.as_bytes()))}));
                    }
                    Ok(())
                };
                if let Some(gm) = &constants.gm {
                    append(&gm.source, "GM", std::slice::from_ref(&gm.gm_km3_s2))?;
                }
                if let Some(axes) = &constants.radii {
                    append(&axes.source, "RADII", &axes.radii_km)?;
                }
            }
            let mut row = json!({"body":id,
                "radii":constants.radii.map(|v|json!({"value":v.radii_km,"unit":"km","source":source(v.source)})),
                "gm":constants.gm.map(|v|json!({"value":v.gm_km3_s2,"unit":"km**3/s**2","source":source(v.source)}))});
            if !peers.is_empty() {
                row["components"] = Value::Array(components);
            }
            Ok(row)
        };
        let mut reply = read(body)?;
        if !peers.is_empty() {
            let mut rows = Vec::with_capacity(ids.len());
            let mut complete = true;
            for id in ids {
                let mut row = if id == body { reply.clone() } else { read(id)? };
                let missing: Vec<_> = ["gm", "radii"].into_iter().filter(|key| row.get(*key).is_none_or(Value::is_null)).collect();
                if !missing.is_empty() {
                    if strict {
                        return Err(invalid_params(format!("BODY{id} is missing {}", missing.join(", "))));
                    }
                    complete = false;
                }
                row["missing"] = json!(missing);
                rows.push(row);
            }
            reply.as_object_mut().ok_or(EngineError::StaleAnalysis)?.remove("components");
            reply["comparison"] = json!({"rows":rows,"allFieldsPresent":complete,"leanChecked":false});
        }
        if let Some(pin) = pin {
            reply["loadedKernelSetSha256"] = Value::String(pin);
        }
        Ok(reply)
    })();
    stkcraft_trace::function_result("engine::cmd_kernel_constants", || {
        json!({
            "input":{"body":params.get("body").and_then(Value::as_i64),"compare_count":params.get("compareWith").and_then(Value::as_array).map(Vec::len),"require_complete":params.get("requireComplete").and_then(Value::as_bool),"check_set":params.get("expectedKernelSetSha256").is_some()},
            "output":result.as_ref().ok().map(|v|json!({"kernel_set_sha256":v.get("loadedKernelSetSha256"),
                 "complete":v.get("comparison").and_then(|c|c.get("allFieldsPresent")),"gm_km3_s2":v["gm"].get("value"),"radii_km":v["radii"].get("value")})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn spk_source_metadata(loaded: &[(&LoadedKernel, &Spk)], indices: &[usize]) -> Result<Vec<Value>, EngineError> {
    let result: Result<Vec<Value>, EngineError> = indices
        .iter()
        .map(|index| {
            let (kernel, spk) = loaded.get(*index).ok_or_else(|| invalid_params("invalid SPK source index"))?;
            let sha256 = crate::verified_spk_hash(spk)?;
            let origin = match kernel.origin {
                KernelLoadOrigin::Manual => "user-supplied",
                KernelLoadOrigin::Managed => "managed-catalog",
            };
            Ok(json!({"path":kernel.path,"sha256":sha256,"frame1Axes":spk.frame1_axes().as_str(),"loadOrigin":origin}))
        })
        .collect();
    stkcraft_trace::function_result("engine::spk_source_metadata", || {
        json!({
            "input":{"loaded":loaded.len(),"indices":indices.len()},"output":{"sources":result.as_ref().ok().map(Vec::len)},
            "error_class":result.as_ref().err().map(error_class)
        })
    });
    result
}

/// Verify the same ordered source set for position and orientation queries.
fn checked_kernel_set(engine: &Engine, params: &Value) -> Result<Option<String>, EngineError> {
    let result = (|| {
        let pinned = if let Some(expected) = params.get("expectedKernelSetSha256") {
            let digest = expected
                .as_str()
                .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                .ok_or_else(|| invalid_params("expectedKernelSetSha256 must be a SHA-256 digest"))?;
            let actual = hex_digest(&kernel_set_identity(&engine.kernels));
            if !actual.eq_ignore_ascii_case(digest) {
                return Err(EngineError::StaleAnalysis);
            }
            Some(actual)
        } else {
            None
        };
        Ok(pinned)
    })();
    stkcraft_trace::function_result("engine::checked_kernel_set", || {
        json!({
            "input":{"requested":params.get("expectedKernelSetSha256").is_some(),"kernels":engine.kernels.len()},
            "output":{"sha256":result.as_ref().ok().and_then(|v|v.as_ref())},"error":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn cmd_kernel_state(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        let target = kernel_integer(params, &["target"])?;
        let center = match params.get("center") {
            Some(_) => kernel_integer(params, &["center"])?,
            None => 0,
        };
        let et = required_number(params, &["et"])?;
        if !et.is_finite() {
            return Err(invalid_params("et: expected a finite number"));
        }
        let pinned = checked_kernel_set(engine, params)?;
        let loaded = engine.spk_entries();
        if loaded.is_empty() {
            return Err(invalid_params("no SPK kernel loaded"));
        }
        let spks: Vec<&Spk> = loaded.iter().map(|(_, spk)| *spk).collect();
        let (state, sources) = SpkSet::new(&spks).state_between_with_sources(target, center, et).map_err(|error| match error {
            SpiceError::NoSegment { .. } => {
                invalid_params(format!("no SPK state for target {target} and center {center} at et {et}; data may be outside coverage"))
            }
            other => other.into(),
        })?;
        let mut source_data = spk_source_metadata(&loaded, &sources)?;
        if pinned.is_some() {
            for source in &mut source_data {
                if let Some(fields) = source.as_object_mut() {
                    fields.remove("path");
                }
            }
        }
        let mut output = json!({
            "target": target, "center": center, "et": et, "frame": state.frame,
            "x": state.position_km.x, "y": state.position_km.y, "z": state.position_km.z,
            "vx": state.velocity_km_s.x, "vy": state.velocity_km_s.y, "vz": state.velocity_km_s.z,
            "unit": "km", "velocityUnit": "km/s", "velocityTimeScale":"TDB", "coordinateConvention":"unverified", "kernels": source_data,
        });
        if let Some(hash) = pinned {
            output["loadedKernelSetSha256"] = Value::String(hash);
        }
        Ok(output)
    })();
    stkcraft_trace::function_result("engine::cmd_kernel_state", || {
        json!({
            "input":{"target":params.get("target").and_then(Value::as_i64),"center":params.get("center").and_then(Value::as_i64),
                "check_set":params.get("expectedKernelSetSha256").is_some(),"et_tdb_s":params.get("et").and_then(Value::as_f64)},
            "output":result.as_ref().ok().map(|v|json!({"kernel_set_sha256":v.get("loadedKernelSetSha256"),"frame":v.get("frame"),"units":"km,km/s","sources":v.get("kernels").and_then(Value::as_array).map(Vec::len)})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

impl Engine {
    pub(crate) fn spk_entries(&self) -> Vec<(&LoadedKernel, &Spk)> {
        let entries: Vec<_> = self
            .kernels
            .iter()
            .filter_map(|kernel| match &kernel.data {
                KernelData::Spk(spk) => Some((kernel.as_ref(), spk)),
                _ => None,
            })
            .collect();
        stkcraft_trace::function_result("engine::spk_entries", || json!({"input":{"loaded":self.kernels.len()},"output":{"spks":entries.len()}}));
        entries
    }
}

pub(crate) fn cmd_kernel_bodies(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    // A hostile kernel can contain many segments; bound the response and file reads.
    const MAX_LISTED_SEGMENTS: usize = 10_000;
    let et = match params.get("et") {
        Some(value) => {
            let number = value.as_f64().ok_or_else(|| invalid_params("et: expected a finite number"))?;
            if !number.is_finite() {
                return Err(invalid_params("et: expected a finite number"));
            }
            Some(number)
        }
        None => None,
    };
    let mut has_spk = false;
    let mut bodies = Vec::new();
    for kernel in &engine.kernels {
        let KernelData::Spk(spk) = &kernel.data else {
            continue;
        };
        has_spk = true;
        for (segment_index, segment) in spk.segments().iter().enumerate() {
            let sample_et = match et {
                Some(value) => {
                    if value < segment.start_et || value > segment.stop_et {
                        continue;
                    }
                    value
                }
                None => (segment.start_et + segment.stop_et) * 0.5,
            };
            if bodies.len() >= MAX_LISTED_SEGMENTS {
                return Err(invalid_params("SPK segment listing limit exceeded"));
            }
            let state = spk.segment_state(segment_index, sample_et)?;
            let sha256 = crate::verified_spk_hash(spk)?;
            bodies.push(json!({
                "target": segment.target,
                "center": segment.center,
                "frame": segment.frame,
                "dataType": segment.data_type,
                "startEt": segment.start_et,
                "stopEt": segment.stop_et,
                "et": sample_et,
                "x": state.position_km.x,
                "y": state.position_km.y,
                "z": state.position_km.z,
                "vx": state.velocity_km_s.x,
                "vy": state.velocity_km_s.y,
                "vz": state.velocity_km_s.z,
                "unit": "km",
                "velocityUnit": "km/s",
                "velocityTimeScale": "TDB",
                "kernel": kernel.path.display().to_string(),
                "sha256": sha256,
                "sourceKind": match kernel.origin { KernelLoadOrigin::Manual => "user-supplied", KernelLoadOrigin::Managed => "managed-catalog" },
                "coordinateConvention": "unverified",
            }));
        }
    }
    if !has_spk {
        return Err(invalid_params("no SPK kernel loaded"));
    }
    if bodies.is_empty() {
        return match et {
            Some(value) => Err(invalid_params(format!("et {value} is outside every loaded SPK segment"))),
            None => Err(invalid_params("no SPK segments are available")),
        };
    }
    Ok(json!({"count": bodies.len(), "et": et, "bodies": bodies}))
}
pub(crate) const MAX_TRAJECTORY_SAMPLES: usize = 10_000;

pub(crate) fn trajectory_coverage(engine: &Engine, target: i32, center: i32) -> (bool, bool, f64, f64) {
    let mut has_spk = false;
    let mut has_match = false;
    let mut start = f64::INFINITY;
    let mut stop = f64::NEG_INFINITY;
    for kernel in &engine.kernels {
        let KernelData::Spk(spk) = &kernel.data else {
            continue;
        };
        has_spk = true;
        for segment in spk.segments() {
            if segment.target != target || segment.center != center {
                continue;
            }
            has_match = true;
            start = start.min(segment.start_et);
            stop = stop.max(segment.stop_et);
        }
    }
    (has_spk, has_match, start, stop)
}

/// Most coverage probes `kernel.trajectory` makes between its samples.
pub(crate) const MAX_GAP_PROBES: usize = 10_000;
const ALL_UNCOVERED: &str = "every sample from startEt to stopEt is outside the SPK state coverage";
const PROBE_LIMIT: &str = "trajectory coverage probe limit exceeded; use a smaller range or step";

/// `kernel.trajectory`: SPK states of `target` about `center` on the grid `startEt + i*stepSeconds`.
/// A time without an SPK route is an entry `{"et", "covered": false}` instead of an error, and a
/// hole in coverage between two covered samples (found by probing once between consecutive
/// segment boundaries, `spk_coverage_boundaries`) adds one such entry inside it, so no consumer
/// joins states across missing data. It fails only when every sample is uncovered. DEBUG contract
/// `engine::kernel_trajectory`: target and centre NAIF ids, the requested start, stop and step
/// (TDB seconds) in; entries, gaps, probes, frame and the outcome (`ok`, `all_uncovered`,
/// `probe_limit` or the error class) out. Kernel paths are never recorded.
pub(crate) fn cmd_kernel_trajectory(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let mut probes = 0usize;
    let result = kernel_trajectory_untraced(engine, params, &mut probes);
    stkcraft_trace::function_result("engine::kernel_trajectory", || {
        let number = |key: &str| params.get(key).and_then(Value::as_f64).filter(|value| value.is_finite());
        let input = json!({"target": params.get("target").and_then(Value::as_i64), "center": params.get("center").and_then(Value::as_i64).unwrap_or(0),
            "start_et": number("startEt"), "stop_et": number("stopEt"), "step_s": number("stepSeconds").or_else(|| number("step")), "time_scale": "TDB"});
        match &result {
            Ok(reply) => {
                json!({"input": input, "output": {"outcome": "ok", "entries": reply["count"], "gaps": reply["gaps"], "probes": probes, "frame": reply["frame"]}})
            }
            Err(error) => {
                let text = error.to_string();
                let outcome = if text.contains(ALL_UNCOVERED) {
                    "all_uncovered"
                } else if text.contains(PROBE_LIMIT) {
                    "probe_limit"
                } else {
                    error_class(error)
                };
                json!({"input": input, "output": {"outcome": outcome, "probes": probes}})
            }
        }
    });
    result
}

/// The ETs strictly between `after` and `before` where the SPK set has no `target`-`center` state:
/// one probe at the middle of each interval between consecutive coverage boundaries (coverage is
/// constant inside such an interval), one entry per uncovered run. Counts probes in `probes`.
fn coverage_holes(
    set: &SpkSet<'_>,
    target: i32,
    center: i32,
    boundaries: &[f64],
    after: f64,
    before: f64,
    probes: &mut usize,
) -> Result<Vec<f64>, EngineError> {
    let first = boundaries.partition_point(|boundary| *boundary <= after);
    let last = boundaries.partition_point(|boundary| *boundary < before);
    let inner = boundaries.get(first..last).unwrap_or(&[]);
    if inner.is_empty() {
        return Ok(Vec::new());
    }
    let mut points = Vec::with_capacity(inner.len() + 2);
    points.push(after);
    points.extend_from_slice(inner);
    points.push(before);
    let mut holes = Vec::new();
    let mut in_hole = false;
    for pair in points.windows(2) {
        let (low, high) = match pair {
            [low, high] => (*low, *high),
            _ => continue,
        };
        let middle = low + (high - low) * 0.5;
        if middle <= low || middle >= high {
            continue;
        }
        *probes += 1;
        if *probes > MAX_GAP_PROBES {
            return Err(invalid_params(PROBE_LIMIT));
        }
        match set.state_between(target, center, middle) {
            Ok(_) => in_hole = false,
            Err(SpiceError::NoSegment { .. } | SpiceError::OutOfRange) => {
                if !in_hole {
                    holes.push(middle);
                }
                in_hole = true;
            }
            Err(error) => return Err(error.into()),
        }
    }
    Ok(holes)
}

fn kernel_trajectory_untraced(engine: &mut Engine, params: &Value, probes: &mut usize) -> Result<Value, EngineError> {
    let target = kernel_integer(params, &["target"])?;
    let center = match params.get("center") {
        Some(_) => kernel_integer(params, &["center"])?,
        None => 0,
    };
    let (has_spk, has_match, coverage_start, coverage_stop) = trajectory_coverage(engine, target, center);
    if !has_spk {
        return Err(invalid_params("no SPK kernel loaded"));
    }
    if !has_match && (params.get("startEt").is_none() || params.get("stopEt").is_none()) {
        return Err(invalid_params("composed SPK trajectories require explicit startEt and stopEt"));
    }
    let start_et = match params.get("startEt") {
        Some(value) => value.as_f64().ok_or_else(|| invalid_params("startEt: expected a finite number"))?,
        None if engine.scenario.is_some() => {
            let current_et = engine.spice_et(engine.current_epoch()?)?;
            if current_et < coverage_start || current_et > coverage_stop {
                return Err(invalid_params("scenario epoch is outside SPK coverage; supply startEt explicitly"));
            }
            current_et
        }
        None => coverage_start,
    };
    let stop_et = match params.get("stopEt") {
        Some(value) => value.as_f64().ok_or_else(|| invalid_params("stopEt: expected a finite number"))?,
        None => coverage_stop,
    };
    let step_seconds = match params.get("stepSeconds").or_else(|| params.get("step")) {
        Some(value) => value.as_f64().ok_or_else(|| invalid_params("stepSeconds: expected a positive number"))?,
        None => 60.0,
    };
    if !start_et.is_finite() || !stop_et.is_finite() || !step_seconds.is_finite() {
        return Err(invalid_params("startEt/stopEt/stepSeconds: expected finite numbers"));
    }
    if stop_et < start_et {
        return Err(invalid_params("stopEt: expected a value at or after startEt"));
    }
    if step_seconds <= 0.0 {
        return Err(invalid_params("stepSeconds: expected a positive number"));
    }
    let raw_samples = ((stop_et - start_et) / step_seconds).floor() + 1.0;
    if !raw_samples.is_finite() || raw_samples < 1.0 {
        return Err(invalid_params("startEt/stopEt/stepSeconds: invalid sampling range"));
    }
    let sample_count = usize::try_from(raw_samples as u64).map_err(|_| invalid_params("trajectory sample count is too large"))?;
    if sample_count > MAX_TRAJECTORY_SAMPLES {
        return Err(invalid_params(format!("trajectory would need {sample_count} samples (limit {MAX_TRAJECTORY_SAMPLES})")));
    }
    let mut samples = Vec::with_capacity(sample_count);
    let loaded = engine.spk_entries();
    let spks: Vec<&Spk> = loaded.iter().map(|(_, spk)| *spk).collect();
    let set = SpkSet::new(&spks);
    let boundaries = crate::spk_coverage_boundaries(&spks)?;
    let mut frame = 0i32;
    let mut names: Vec<String> = Vec::new();
    let mut gaps = 0usize;
    let mut previous_covered: Option<f64> = None;
    for index in 0..sample_count {
        let et = start_et + index as f64 * step_seconds;
        let (state, sources) = match set.state_between_with_sources(target, center, et) {
            Ok(found) => found,
            Err(SpiceError::NoSegment { .. } | SpiceError::OutOfRange) => {
                samples.push(json!({"et": et, "covered": false}));
                gaps += 1;
                previous_covered = None;
                continue;
            }
            Err(error) => return Err(error.into()),
        };
        if let Some(previous) = previous_covered {
            for hole in coverage_holes(&set, target, center, &boundaries, previous, et, probes)? {
                samples.push(json!({"et": hole, "covered": false}));
                gaps += 1;
            }
        }
        previous_covered = Some(et);
        frame = state.frame;
        let sample_sources = spk_source_metadata(&loaded, &sources)?;
        for source in sources {
            if let Some((kernel, _)) = loaded.get(source) {
                let name = kernel.path.display().to_string();
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        samples.push(json!({
            "et": et,
            "covered": true,
            "x": state.position_km.x,
            "y": state.position_km.y,
            "z": state.position_km.z,
            "vx": state.velocity_km_s.x,
            "vy": state.velocity_km_s.y,
            "vz": state.velocity_km_s.z,
            "sources": sample_sources,
        }));
    }
    if gaps == samples.len() {
        return Err(invalid_params(ALL_UNCOVERED));
    }
    Ok(json!({
        "target": target,
        "center": center,
        "startEt": start_et,
        "stopEt": stop_et,
        "stepSeconds": step_seconds,
        "count": samples.len(),
        "gaps": gaps,
        "frame": frame,
        "kernels": names,
        "unit": "km",
        "velocityUnit": "km/s",
        "velocityTimeScale": "TDB",
        "coordinateConvention": "unverified",
        "provenance": "per-sample sources",
        "samples": samples,
    }))
}
pub(crate) fn cmd_kernel_orientation(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result: Result<Value, EngineError> = (|| {
        let et = required_number(params, &["et"])?;
        if !et.is_finite() {
            return Err(invalid_params("et: expected a finite number"));
        }
        let frame = kernel_integer(params, &["frame"])?;
        let pinned = checked_kernel_set(engine, params)?;
        let reply = |kernel: &LoadedKernel, mut result: Value| {
            result["kernelSha256"] = json!(kernel.content_sha256);
            result["timeScale"] = json!("TDB");
            if let Some(digest) = &pinned {
                result["loadedKernelSetSha256"] = json!(digest);
            } else {
                result["kernel"] = json!(kernel.path.display().to_string());
            }
            result
        };
        if let Some(instrument) = optional_kernel_integer(params, "instrument")? {
            let mut has_ck = false;
            let mut out_of_range = false;
            for kernel in &engine.kernels {
                if let KernelData::Ck(ck) = &kernel.data {
                    has_ck = true;
                    match ck.quaternion_at(instrument, frame, et) {
                        Ok(state) => {
                            return Ok(reply(
                                kernel,
                                json!({
                                    "kind": "ck",
                                    "legacyFixture":true,"certified":false,
                                    "instrument": instrument,
                                    "frame": frame,
                                    "et": et,
                                    "quaternion": state.quaternion,
                                    "angularVelocityRadS": state.angular_velocity_rad_s,
                                }),
                            ));
                        }
                        Err(SpiceError::OutOfRange) => out_of_range = true,
                        Err(SpiceError::NoSegment { .. }) => {}
                        Err(error) => return Err(error.into()),
                    }
                }
            }
            if !has_ck {
                return Err(invalid_params("no CK kernel loaded"));
            }
            if out_of_range {
                return Err(invalid_params("et is outside the CK segment coverage"));
            }
            return Err(invalid_params(format!("no CK segment for instrument {instrument} and frame {frame}")));
        }
        if let Some(body) = optional_kernel_integer(params, "body")? {
            let mut has_pck = false;
            let mut out_of_range = false;
            // Later files have priority. Only missing or uncovered class IDs can fall back.
            for kernel in engine.kernels.iter().rev() {
                if let KernelData::BinaryPck(pck) = &kernel.data {
                    has_pck = true;
                    match pck.orientation_at(body, frame, et) {
                        Ok(state) => {
                            return Ok(reply(
                                kernel,
                                json!({
                                    "kind": "pck",
                                    "body": body,
                                    "classId": body,
                                    "dataType":2,
                                    "mapping":"classToBase",
                                    "quaternionOrder":"wxyz",
                                    "eulerOrder":"313",
                                    "rateTimeScale":"TDB",
                                    "frame": frame,
                                    "et": et,
                                    "quaternion": state.quaternion,
                                    "eulerAnglesRad": state.euler_angles_rad,
                                    "eulerRatesRadS": state.euler_rates_rad_s,
                                }),
                            ));
                        }
                        Err(SpiceError::OutOfRange) => out_of_range = true,
                        Err(SpiceError::NoSegment { .. }) => {}
                        Err(error) => return Err(error.into()),
                    }
                }
            }
            if !has_pck {
                return Err(invalid_params("no binary PCK kernel loaded"));
            }
            if out_of_range {
                return Err(invalid_params("et is outside the PCK segment coverage"));
            }
            return Err(invalid_params(format!("no binary PCK segment for class {body} and frame {frame}")));
        }
        Err(invalid_params("expected body (PCK) or instrument (CK)"))
    })();
    stkcraft_trace::function_result("engine::cmd_kernel_orientation", || {
        json!({
            "input":{"class_id":params.get("body").and_then(Value::as_i64),"instrument":params.get("instrument").and_then(Value::as_i64),
                    "frame":params.get("frame").and_then(Value::as_i64),"et_tdb_s":params.get("et").and_then(Value::as_f64),
                    "check_set":params.get("expectedKernelSetSha256").is_some()},
            "output":result.as_ref().ok().map(|v|json!({"kind":v.get("kind"),"sha256":v.get("kernelSha256"),"quaternion":v.get("quaternion"),"angles":"rad","rates":"rad/TDB s","legacy_fixture":v.get("legacyFixture"),"angular_velocity_rad_s":v.get("angularVelocityRadS")})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}
