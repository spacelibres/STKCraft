//! Check Cargo's resolved workspace declarations, including renamed, target, build and dev edges.
use super::{CRATE_LEVELS, Result};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

pub fn check(root: &Path) -> Result<()> {
    let __trace = stkcraft_trace::begin("xtask::src::architecture::check", || stkcraft_trace::json!({"root":"redacted"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let output = Command::new("cargo")
            .args(["metadata", "--offline", "--no-deps", "--format-version", "1"])
            .current_dir(root)
            .output()
            .map_err(|e| e.to_string())?;
        if !output.status.success() {
            return Err(format!("cargo metadata failed: {}", String::from_utf8_lossy(&output.stderr)));
        }
        if output.stdout.len() > 8 * 1024 * 1024 {
            return Err("workspace metadata exceeds 8 MiB".into());
        }
        let metadata: Value = serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
        let names = registered_names(root)?;
        validate(&metadata, &names)?;
        println!("layers: ok ({} registered workspace packages; all declared dependency kinds and targets)", names.len());
        Ok(())
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"status":if __result.is_ok(){"ok"}else{"error"}}));
    __result
}

fn registered_names(root: &Path) -> Result<BTreeMap<String, u32>> {
    let __trace = stkcraft_trace::begin("xtask::src::architecture::registered_names", || stkcraft_trace::json!({"root":"redacted"}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let mut names = BTreeMap::new();
        for (dir, level) in CRATE_LEVELS {
            let path = root.join(dir).join("Cargo.toml");
            let text = std::fs::read_to_string(&path).map_err(|e| format!("required layer manifest {}: {e}", path.display()))?;
            let document = text.parse::<toml_edit::DocumentMut>().map_err(|e| e.to_string())?;
            let name = document.get("package").and_then(|p| p.get("name")).and_then(toml_edit::Item::as_str).ok_or("package name missing")?;
            if names.insert(name.into(), *level).is_some() {
                return Err(format!("duplicate layer registration: {name}"));
            }
        }
        Ok(names)
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"status":if __result.is_ok(){"ok"}else{"error"}}));
    __result
}

fn validate(metadata: &Value, names: &BTreeMap<String, u32>) -> Result<()> {
    let __trace = stkcraft_trace::begin("xtask::src::architecture::validate", || stkcraft_trace::json!({}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (move || {
        let packages = metadata.get("packages").and_then(Value::as_array).ok_or("metadata packages missing")?;
        let members = metadata.get("workspace_members").and_then(Value::as_array).ok_or("workspace members missing")?;
        let mut checked = 0;
        for package in packages {
            if !members.iter().any(|id| Some(id) == package.get("id")) {
                continue;
            }
            let name = package.get("name").and_then(Value::as_str).ok_or("metadata package name missing")?;
            let level = *names.get(name).ok_or_else(|| format!("workspace package {name} has no layer registration"))?;
            checked += 1;
            let dependencies = package.get("dependencies").and_then(Value::as_array).ok_or("metadata dependencies missing")?;
            for dependency in dependencies {
                // Cargo metadata exposes the original package name even for renamed aliases.
                let target = dependency.get("name").and_then(Value::as_str).ok_or("metadata dependency name missing")?;
                if let Some(target_level) = names.get(target)
                    && *target_level > level
                {
                    return Err(format!(
                        "layer violation: {name} (L{level}) -> {target} (L{target_level}), kind={}, target={}",
                        dependency.get("kind").unwrap_or(&Value::Null),
                        dependency.get("target").unwrap_or(&Value::Null)
                    ));
                }
                if level < 5 && ["egui", "eframe", "winit", "rfd"].contains(&target) {
                    return Err(format!("layer violation: {name} below L5 depends on GUI package {target}"));
                }
                if level < 5 && target == "wgpu" && name != "stkcraft-render" {
                    return Err(format!("layer violation: {name} uses wgpu outside the render crate"));
                }
            }
        }
        if checked != names.len() || checked != members.len() {
            return Err("layer registry and actual workspace members differ".into());
        }
        Ok(())
    })();
    stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"status":if __result.is_ok(){"ok"}else{"error"}}));
    __result
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;
    fn fixture(dep: Value) -> Value {
        let __trace = stkcraft_trace::begin("xtask::src::architecture::fixture", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            json!({"workspace_members":["low","high"],"packages":[
                {"id":"low","name":"low","dependencies":[dep]},
                {"id":"high","name":"high","dependencies":[]}
            ]})
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn rejects_inversions_of_every_kind_and_target_even_when_renamed() {
        let __trace = stkcraft_trace::begin("xtask::src::architecture::rejects_inversions_of_every_kind_and_target_even_when_renamed", || {
            stkcraft_trace::json!({})
        });
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let names = BTreeMap::from([("low".into(), 0), ("high".into(), 4)]);
            for kind in [Value::Null, json!("dev"), json!("build")] {
                for target in [Value::Null, json!("cfg(target_arch = \"wasm32\")")] {
                    let metadata = fixture(json!({"name":"high","rename":"innocent_alias","kind":kind,"target":target}));
                    assert!(validate(&metadata, &names).unwrap_err().contains("layer violation"));
                }
            }
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
    #[test]
    fn rejects_gui_dependencies_and_unknown_or_missing_members() {
        let __trace =
            stkcraft_trace::begin("xtask::src::architecture::rejects_gui_dependencies_and_unknown_or_missing_members", || stkcraft_trace::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (move || {
            let names = BTreeMap::from([("low".into(), 0), ("high".into(), 4)]);
            assert!(validate(&fixture(json!({"name":"egui","rename":"drawing"})), &names).is_err());
            assert!(validate(&fixture(json!({"name":"wgpu"})), &names).is_err());
            let mut missing = fixture(json!({"name":"serde"}));
            missing["packages"][1]["name"] = json!("unregistered");
            assert!(validate(&missing, &names).is_err());
            missing["packages"] = json!([]);
            assert!(validate(&missing, &names).is_err());
            assert!(validate(&fixture(json!({"name":"serde"})), &names).is_ok());
        })();
        stkcraft_trace::finish(__trace, || stkcraft_trace::json!({"completed":true}));
        __result
    }
}
