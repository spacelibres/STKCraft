//! Check Cargo's resolved workspace declarations, including renamed, target, build and dev edges.
use super::{CRATE_LEVELS, Result};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

pub fn check(root: &Path) -> Result<()> {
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
}

fn registered_names(root: &Path) -> Result<BTreeMap<String, u32>> {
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
}

fn validate(metadata: &Value, names: &BTreeMap<String, u32>) -> Result<()> {
    let result = (|| {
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
                // A host importing a provider directly could silently select different
                // versions, leap policies or angle conventions. Inspect package names
                // even for renamed dev, build and platform-specific dependencies.
                let host_time = target == "stkcraft-time"
                    && dependency.get("path").and_then(Value::as_str).is_some_and(|path| {
                        packages.iter().any(|p| {
                            p.get("name").and_then(Value::as_str) == Some(target)
                                && members.iter().any(|id| Some(id) == p.get("id"))
                                && p.get("manifest_path").and_then(Value::as_str).is_some_and(|m| Path::new(m).parent() == Some(Path::new(path)))
                        })
                    });
                if !host_time && matches!(target, "stkcraft-time" | "stkcraft-geocalc") && name != "stkcraft-modules" {
                    return Err(format!("module boundary: {name} must reach {target} through stkcraft-modules"));
                }
                // The pinned data crate belongs to the offline verifier only. A
                // path override, alias or target-specific edge would bypass review.
                if target == "stkcraft-mathlib4" {
                    use stkcraft_modules::formal::{REPOSITORY, REVISION, VERSION};
                    if name != "xtask"
                        || dependency.get("source").and_then(Value::as_str) != Some(&format!("git+{REPOSITORY}?rev={REVISION}"))
                        || dependency.get("req").and_then(Value::as_str) != Some(&format!("={VERSION}"))
                        || ["kind", "rename", "path", "target"].iter().any(|key| dependency.get(key).is_some_and(|v| !v.is_null()))
                    {
                        return Err(format!("module boundary: {name} cannot import unapproved proof data"));
                    }
                }
                if matches!(target, "spaceenv" | "stkcraft-spaceenv" | "spacesafety" | "stkcraft-auth" | "stkcraft_auth") {
                    return Err(format!("module boundary: {target} has no approved direct runtime binding"));
                }
                if let Some(target_level) = names.get(target) {
                    if *target_level > level {
                        return Err(format!(
                            "layer violation: {name} (L{level}) -> {target} (L{target_level}), kind={}, target={}",
                            dependency.get("kind").unwrap_or(&Value::Null),
                            dependency.get("target").unwrap_or(&Value::Null)
                        ));
                    }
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
    stkcraft_trace::function_result("xtask::architecture::validate", || {
        serde_json::json!({
            "input":{"registered":names.len(),"packages":metadata.get("packages").and_then(Value::as_array).map(Vec::len)},
            "output":{"valid":result.is_ok()},"error":result.is_err()
        })
    });
    result
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;
    fn fixture(dep: Value) -> Value {
        json!({"workspace_members":["low","high"],"packages":[
            {"id":"low","name":"low","dependencies":[dep]},
            {"id":"high","name":"high","dependencies":[]}
        ]})
    }
    #[test]
    fn only_the_verifier_can_consume_the_reviewed_proof_revision() {
        let names = BTreeMap::from([("xtask".into(), 6), ("high".into(), 4)]);
        let dep = json!({"name":"stkcraft-mathlib4","kind":null,"target":null,"rename":null,
            "source":"git+https://github.com/spacelibres/STKCraft-MathLib4?rev=431791aaff4b02b54c952f4a94af7b75faf0172a","req":"=0.1.10"});
        let mut metadata = fixture(dep);
        metadata["packages"][0]["name"] = json!("xtask");
        assert!(validate(&metadata, &names).is_ok());
        for (key, bad) in [
            ("kind", "build"),
            ("rename", "other"),
            ("target", "cfg(unix)"),
            ("source", "git+https://github.com/spacelibres/STKCraft-MathLib4?branch=main"),
            ("req", "^0.1"),
            ("path", "unreviewed"),
        ] {
            let mut modified = metadata.clone();
            modified["packages"][0]["dependencies"][0][key] = json!(bad);
            assert!(validate(&modified, &names).is_err(), "{key}");
        }
        let mut other = metadata.clone();
        other["packages"][1]["dependencies"] = metadata["packages"][0]["dependencies"].clone();
        assert!(validate(&other, &names).is_err());
    }
    #[test]
    fn rejects_inversions_of_every_kind_and_target_even_when_renamed() {
        let names = BTreeMap::from([("low".into(), 0), ("high".into(), 4)]);
        for kind in [Value::Null, json!("dev"), json!("build")] {
            for target in [Value::Null, json!("cfg(target_arch = \"wasm32\")")] {
                let metadata = fixture(json!({"name":"high","rename":"innocent_alias","kind":kind,"target":target}));
                assert!(validate(&metadata, &names).unwrap_err().contains("layer violation"));
            }
        }
    }
    #[test]
    fn rejects_provider_bypasses_including_aliases_and_accepts_the_local_time_adapter() {
        let names = BTreeMap::from([("low".into(), 0), ("high".into(), 4)]);
        for name in ["stkcraft-time", "stkcraft-geocalc", "spaceenv", "spacesafety", "stkcraft-auth", "stkcraft-mathlib4"] {
            let metadata = fixture(json!({"name":name,"rename":"other","kind":"dev","target":"cfg(unix)","path":"elsewhere"}));
            assert!(validate(&metadata, &names).unwrap_err().contains("module boundary"));
        }
        let mut local = fixture(json!({"name":"stkcraft-time","path":"crates/time"}));
        local["packages"][1]["name"] = json!("stkcraft-time");
        local["packages"][1]["manifest_path"] = json!("crates/time/Cargo.toml");
        let registry = BTreeMap::from([("low".into(), 0), ("stkcraft-time".into(), 0)]);
        assert!(validate(&local, &registry).is_ok());
        local["packages"][0]["dependencies"][0]["path"] = json!("other");
        assert!(validate(&local, &registry).is_err());
    }

    #[test]
    fn rejects_gui_dependencies_and_unknown_or_missing_members() {
        let names = BTreeMap::from([("low".into(), 0), ("high".into(), 4)]);
        assert!(validate(&fixture(json!({"name":"egui","rename":"drawing"})), &names).is_err());
        assert!(validate(&fixture(json!({"name":"wgpu"})), &names).is_err());
        let mut missing = fixture(json!({"name":"serde"}));
        missing["packages"][1]["name"] = json!("unregistered");
        assert!(validate(&missing, &names).is_err());
        missing["packages"] = json!([]);
        assert!(validate(&missing, &names).is_err());
        assert!(validate(&fixture(json!({"name":"serde"})), &names).is_ok());
    }
}
