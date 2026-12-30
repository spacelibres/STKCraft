//! Provider data only. Never extract paths, run Lean or trust Rust output claims from a bundle.
use super::{LEAN_VERSION, MANIFEST, MATHLIB_REV, SCIENCE, ScopedProof};
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};

pub(super) const FILES: [&str; 8] = [
    "formal/lean-toolchain",
    MANIFEST,
    "formal/lakefile.lean",
    "formal/Stkcraft.lean",
    "formal/Stkcraft/Basic.lean",
    SCIENCE,
    "formal/Stkcraft/Kepler.lean",
    "formal/Stkcraft/KeplerInterval.lean",
];
pub(super) type Sources = BTreeMap<&'static str, String>;
const MAX_BYTES: usize = 512 * 1024;
const SCHEMA: &str = "stkcraft.mathlib4.scoped.v1";

pub(super) fn local(root: &Path) -> Result<Sources> {
    audited!("bundle::local", serde_json::json!({"files":FILES.len(),"revision":MATHLIB_REV}), {
        let mut files = Sources::new();
        let mut remaining = MAX_BYTES;
        for dir in ["formal", "formal/Stkcraft"] {
            ensure!(fs::symlink_metadata(root.join(dir))?.is_dir(), "expected a proof source directory");
        }
        for name in FILES {
            let path = root.join(name);
            let meta = fs::symlink_metadata(&path)?;
            ensure!(meta.is_file() && meta.len() > 0 && meta.len() <= remaining as u64, "invalid proof source file");
            let mut text = String::new();
            File::open(path).with_context(|| format!("cannot open {name}"))?.take(remaining as u64 + 1).read_to_string(&mut text)?;
            remaining = remaining.checked_sub(text.len()).context("proof source set too large")?;
            ensure!(meta.len() == text.len() as u64, "proof source length changed");
            let text = text.replace("\r\n", "\n");
            ensure!(!text.contains(['\r', '\0']), "invalid proof source encoding");
            files.insert(name, text);
        }
        Ok(files)
    })
}

// Arm cleanup immediately after exclusive creation, before even copying the
// first source. Outputs explicitly requested by the caller live elsewhere.
pub(super) struct Stage {
    pub(super) path: PathBuf,
    expected: PathBuf,
    #[cfg(any(unix, windows))]
    identity: file_id::FileId,
    owned: bool,
}

impl Stage {
    pub(super) fn clean(&mut self) -> Result<()> {
        let owned = self.owned;
        audited!("bundle::Stage::clean", serde_json::json!({"owned":owned}), {
            if owned {
                // Never follow a redirected directory into the provider or another build.
                self.owned = false;
                let meta = fs::symlink_metadata(&self.path)?;
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    ensure!(meta.file_attributes() & 0x400 == 0, "linked proof directory");
                }
                ensure!(meta.is_dir() && self.path.canonicalize()? == self.expected, "proof directory changed");
                #[cfg(any(unix, windows))]
                ensure!(file_id::get_file_id(&self.path)? == self.identity, "replaced proof directory");
                fs::remove_dir_all(&self.path).context("cannot clean temporary proof build")?;
            }
            Ok(())
        })
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        let owned = self.owned;
        let failed = owned && self.clean().is_err();
        stkcraft_trace::function_result(
            "xtask::proofs::bundle::Stage::drop",
            || serde_json::json!({"input":{"owned":owned},"output":{"cleaned":owned && !failed},"error":failed}),
        );
        if failed {
            let _ = writeln!(std::io::stderr(), "warning: could not safely clean a temporary proof build");
        }
    }
}

/// Stage only the eight validated source files in a fresh build directory. In
/// particular, a provider's compiled modules, cache and build hooks never enter
/// the import path, and a directory left over from a reused PID is never used.
pub(super) fn stage(target: &Path, files: &Sources) -> Result<Stage> {
    audited!("bundle::stage", serde_json::json!({"files":files.len(),"revision":MATHLIB_REV}), {
        ensure!(files.len() == FILES.len() && FILES.iter().all(|name| files.contains_key(name)), "missing proof source");
        fs::create_dir_all(target)?;
        let root = target.canonicalize()?;
        for slot in 0..32 {
            let name = format!("formal-check-{}-{slot}", std::process::id());
            let build = target.join(&name);
            match fs::create_dir(&build) {
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                other => other?,
            }
            #[cfg(any(unix, windows))]
            let identity = file_id::get_file_id(&build).inspect_err(|_| {
                // No file has been staged yet. Only remove an empty directory.
                let _ = fs::remove_dir(&build);
            })?;
            let guard = Stage {
                path: build.clone(),
                expected: root.join(name),
                #[cfg(any(unix, windows))]
                identity,
                owned: true,
            };
            fs::create_dir(build.join("Stkcraft"))?;
            fs::create_dir_all(build.join("formal/Stkcraft"))?;
            for name in FILES {
                let text = files.get(name).context("missing proof source")?;
                File::create_new(build.join(name))?.write_all(text.as_bytes())?;
            }
            ensure!(local(&build)? == *files, "staged proof inputs changed");
            return Ok(guard);
        }
        anyhow::bail!("no fresh proof build directory")
    })
}

// Canonical compact JSON, sorted object keys, source order for declarations, one LF.
// Only the host knows its formula implementation, dependency pins and exact output witnesses.
fn encode(files: &Sources, rows: &[ScopedProof]) -> Result<Vec<u8>> {
    audited!("bundle::encode", serde_json::json!({"schema":SCHEMA,"files":files.len(),"records":rows.len()}), {
        ensure!(files.len() == FILES.len() && !rows.is_empty(), "incomplete proof library");
        let mut sources = BTreeMap::new();
        for name in FILES {
            let text = files.get(name).context("missing proof source")?;
            ensure!(!text.is_empty() && !text.contains('\r'), "invalid proof source encoding");
            sources.insert(name, serde_json::json!({"sha256":format!("{:x}",Sha256::digest(text)), "text":text}));
        }
        let claims = rows
            .iter()
            .map(|r| {
                serde_json::json!({
                    "formulaId":r.formula_id,"theorem":r.theorem,"statement":r.statement,
                    "scope":r.scope,"remaining":r.remaining,"axioms":r.axioms
                })
            })
            .collect::<Vec<_>>();
        let mut body = serde_json::json!({"schema":SCHEMA,"leanVersion":LEAN_VERSION,
            "mathlibRev":MATHLIB_REV,"sources":sources,"claims":claims});
        body.sort_all_objects();
        let mut bytes = serde_json::to_vec(&body)?;
        bytes.push(b'\n');
        ensure!(bytes.len() <= MAX_BYTES, "proof bundle too large");
        Ok(bytes)
    })
}

pub(super) fn write(path: &Path, files: &Sources, rows: &[ScopedProof]) -> Result<String> {
    audited!("bundle::write", serde_json::json!({"schema":SCHEMA,"records":rows.len(),"revision":MATHLIB_REV}), {
        let bytes = encode(files, rows)?;
        let mut file = File::create_new(path).context("bundle output must be a new file")?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        Ok(format!("{:x}", Sha256::digest(&bytes)))
    })
}

pub(super) fn read(path: &Path, pin: &str, recorded: &[ScopedProof]) -> Result<Sources> {
    audited!("bundle::read", serde_json::json!({"schema":SCHEMA,"records":recorded.len(),"revision":MATHLIB_REV,"pinLength":pin.len()}), {
        ensure!(pin.len() == 64 && pin.bytes().all(|b| b.is_ascii_hexdigit()), "invalid proof bundle SHA-256");
        let meta = fs::symlink_metadata(path)?;
        ensure!(meta.is_file() && meta.len() <= MAX_BYTES as u64, "expected a bounded regular proof bundle");
        let mut bytes = Vec::new();
        File::open(path)?.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes)?;
        decode(&bytes, pin, recorded)
    })
}

/// Use the host's independently reviewed digest even when Cargo already pinned the commit.
pub(super) fn pinned(recorded: &[ScopedProof]) -> Result<Sources> {
    use stkcraft_modules::formal::{BUNDLE_SHA256, REVISION};
    audited!("bundle::pinned", serde_json::json!({"provider":REVISION,"sha256":BUNDLE_SHA256,"records":recorded.len()}), {
        ensure!(stkcraft_mathlib4::SCOPED_V1_SHA256 == BUNDLE_SHA256, "unexpected provider digest");
        decode(stkcraft_mathlib4::SCOPED_V1_JSON, BUNDLE_SHA256, recorded)
    })
}

fn decode(bytes: &[u8], pin: &str, recorded: &[ScopedProof]) -> Result<Sources> {
    audited!("bundle::decode", serde_json::json!({"bytes":bytes.len(),"pinLength":pin.len(),"records":recorded.len(),"revision":MATHLIB_REV}), {
        ensure!(bytes.len() <= MAX_BYTES && format!("{:x}", Sha256::digest(bytes)).eq_ignore_ascii_case(pin), "proof bundle SHA-256 mismatch");
        let body: serde_json::Value = serde_json::from_slice(bytes).context("invalid proof bundle")?;
        let mut files = Sources::new();
        for name in FILES {
            let text =
                body.get("sources").and_then(|s| s.get(name)).and_then(|s| s.get("text")).and_then(|s| s.as_str()).context("missing proof source")?;
            files.insert(name, text.to_owned());
        }
        // Compare against the host's own audited statements before interpreting any Lean metadata.
        // Re-encoding also rejects duplicate keys, extra sources, unknown fields and forged file digests.
        ensure!(encode(&files, recorded)? == bytes, "noncanonical or incompatible proof bundle");
        Ok(files)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proofs::{check, expected};
    use serde_json::{Value, json};

    #[test]
    fn pinned_provider_needs_both_the_host_digest_and_reviewed_claims() {
        let mut rows = stkcraft_mathlib::evidence::records().unwrap();
        let files = pinned(&rows).unwrap();
        let mut bytes = encode(&files, &rows).unwrap();
        assert_eq!(bytes, stkcraft_mathlib4::SCOPED_V1_JSON);
        bytes.push(b' ');
        assert!(decode(&bytes, stkcraft_modules::formal::BUNDLE_SHA256, &rows).is_err());
        rows.pop();
        assert!(pinned(&rows).is_err());
    }

    #[test]
    fn failed_input_copy_leaves_no_proof_build() {
        let target = std::env::temp_dir().join(format!("stkcraft-proof-copy-{}", std::process::id()));
        fs::create_dir(&target).unwrap();
        let mut files = pinned(&stkcraft_mathlib::evidence::records().unwrap()).unwrap();
        files.insert(SCIENCE, String::new());
        assert!(stage(&target, &files).is_err());
        let remaining = fs::read_dir(&target).unwrap().count();
        fs::remove_dir_all(target).unwrap();
        assert_eq!(remaining, 0);
    }

    #[test]
    fn build_uses_only_the_captured_files_and_never_reopens_a_stale_import() {
        let root = crate::repo_root();
        let mut files = pinned(&stkcraft_mathlib::evidence::records().unwrap()).unwrap();
        let target = root.join("target");
        let first = stage(&target, &files).unwrap();
        let one = first.path.clone();
        fs::write(one.join("Stkcraft/Basic.olean"), "stale").unwrap();
        let mut second = stage(&target, &files).unwrap();
        let two = second.path.clone();
        assert_ne!(one, two);
        assert_eq!(local(&two).unwrap(), files);
        assert!(!two.join("Stkcraft/Basic.olean").exists());
        files.remove(SCIENCE);
        assert!(stage(&target, &files).is_err());
        second.clean().unwrap();
        assert!(!two.exists());
        assert_eq!(fs::read(one.join("Stkcraft/Basic.olean")).unwrap(), b"stale");
        drop(first);
        assert!(!one.exists());
    }

    #[test]
    #[cfg(any(unix, windows))]
    fn same_path_with_a_new_directory_is_not_ours() {
        let files = pinned(&stkcraft_mathlib::evidence::records().unwrap()).unwrap();
        let target = std::env::temp_dir().join(format!("stkcraft-proof-replaced-{}", std::process::id()));
        fs::create_dir(&target).unwrap();
        let mut guard = stage(&target, &files).unwrap();
        let path = guard.path.clone();
        fs::rename(&path, target.join("previous")).unwrap();
        fs::create_dir(&path).unwrap();
        fs::write(path.join("keep"), "unrelated").unwrap();
        assert!(guard.clean().is_err());
        drop(guard);
        assert_eq!(fs::read(path.join("keep")).unwrap(), b"unrelated");
        fs::remove_dir_all(target).unwrap();
    }

    #[test]
    fn proof_cleanup_refuses_a_replaced_directory() {
        let files = pinned(&stkcraft_mathlib::evidence::records().unwrap()).unwrap();
        let mut guard = stage(&crate::repo_root().join("target"), &files).unwrap();
        let path = guard.path.clone();
        fs::remove_dir_all(&path).unwrap();
        fs::write(&path, "unrelated").unwrap();
        assert!(guard.clean().is_err());
        drop(guard);
        assert_eq!(fs::read(&path).unwrap(), b"unrelated");
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn provider_sources_are_bounded_nonempty_regular_files() {
        let root = crate::repo_root();
        let original = pinned(&stkcraft_mathlib::evidence::records().unwrap()).unwrap();
        let staging = root.join(format!("target/provider-inputs-{}", std::process::id()));
        fs::create_dir(&staging).unwrap();
        fs::create_dir_all(staging.join("formal/Stkcraft")).unwrap();
        for (name, text) in &original {
            fs::write(staging.join(name), text.replace('\n', "\r\n")).unwrap();
        }
        assert_eq!(local(&staging).unwrap(), original);
        for invalid in [String::new(), "x\ry".into(), "a".repeat(MAX_BYTES + 1)] {
            fs::write(staging.join(SCIENCE), invalid).unwrap();
            assert!(local(&staging).is_err());
        }
        fs::remove_file(staging.join(SCIENCE)).unwrap();
        assert!(local(&staging).is_err());
        fs::create_dir(staging.join(SCIENCE)).unwrap();
        assert!(local(&staging).is_err());
        fs::remove_dir_all(staging).unwrap();
    }

    #[test]
    fn portable_scope_rebinds_to_host_but_excludes_host_artifacts() {
        let root = crate::repo_root();
        let rows = stkcraft_mathlib::evidence::records().unwrap();
        let files = pinned(&rows).unwrap();
        let path = root.join(format!("target/proof-roundtrip-{}.json", std::process::id()));
        let pin = write(&path, &files, &rows).unwrap();
        assert!(write(&path, &files, &rows).is_err());
        let data = fs::read(&path).unwrap();
        let parsed: Value = serde_json::from_slice(&data).unwrap();
        assert_eq!(parsed["claims"].as_array().unwrap().len(), rows.len());
        assert_eq!(parsed["sources"].as_object().unwrap().len(), FILES.len());
        assert_eq!(parsed["schema"], SCHEMA);
        assert_eq!(parsed["claims"][0]["formulaId"], rows[0].formula_id);
        assert_eq!(parsed["sources"][SCIENCE]["text"], files[SCIENCE]);
        let mut other = rows.clone();
        for r in &mut other {
            r.inputs_sha256.clear();
            r.certified_output = None;
            r.additional_outputs.clear();
        }
        assert_eq!(encode(&files, &other).unwrap(), data);
        assert_eq!(read(&path, &pin.to_uppercase(), &rows).unwrap(), files);
        check(false, Some((&path, &pin))).unwrap();
        assert!(check(false, Some((&path, &"0".repeat(64)))).is_err());
        assert!(read(&path, "", &rows).is_err());
        assert!(read(&root, &pin, &rows).is_err());
        // A sender could repin changed source, including its file digest. The product's
        // implementation-bound records must still reject it, even if the theorem text is unchanged.
        let mut different = files.clone();
        different.get_mut(SCIENCE).unwrap().push('\n');
        let replacement = encode(&different, &rows).unwrap();
        let replacement_pin = format!("{:x}", Sha256::digest(&replacement));
        fs::write(&path, replacement).unwrap();
        assert!(read(&path, &pin, &rows).is_err());
        assert_eq!(read(&path, &replacement_pin, &rows).unwrap(), different);
        assert!(check(false, Some((&path, &replacement_pin))).unwrap_err().contains("stale proof inputs"));
        fs::remove_file(path).unwrap();
        assert!(local(&root.join("Cargo.toml")).is_err());
        assert!(encode(&files, &[]).is_err());
        different.remove(SCIENCE);
        assert!(encode(&different, &rows).is_err());
        assert!(expected(&root, &different).is_err());
    }

    #[test]
    fn own_digest_does_not_authorize_a_substituted_claim_or_file() {
        let rows = stkcraft_mathlib::evidence::records().unwrap();
        let files = pinned(&rows).unwrap();
        let path = crate::repo_root().join(format!("target/proof-reject-{}.json", std::process::id()));
        let bytes = encode(&files, &rows).unwrap();
        let parsed: Value = serde_json::from_slice(&bytes).unwrap();
        File::create_new(&path).unwrap();
        let reject = |data: &[u8]| {
            fs::write(&path, data).unwrap();
            let pin = format!("{:x}", Sha256::digest(data));
            assert!(read(&path, &pin, &rows).is_err());
        };
        let reject_value = |mut v: Value| {
            v.sort_all_objects();
            let mut encoded = serde_json::to_vec(&v).unwrap();
            encoded.push(b'\n');
            reject(&encoded);
        };
        for key in ["schema", "mathlibRev", "leanVersion", "claims", "sources"] {
            let mut v = parsed.clone();
            v[key] = Value::Null;
            reject_value(v);
        }
        for key in ["formulaId", "theorem", "scope", "statement", "remaining", "axioms", "certifiedOutput"] {
            let mut v = parsed.clone();
            v["claims"][0][key] = json!("unapproved");
            reject_value(v);
        }
        let mut bad = parsed.clone();
        bad["sources"][SCIENCE]["sha256"] = json!("0".repeat(64));
        reject_value(bad);
        let mut extra = parsed;
        extra["sources"]["../unexpected"] = json!("never opened");
        reject_value(extra);
        let original = String::from_utf8(bytes).unwrap();
        reject(original.replacen("{", r#"{"schema":"other","#, 1).as_bytes());
        reject(b"{");
        reject(&vec![0; MAX_BYTES + 1]);
        fs::remove_file(&path).unwrap();
        assert!(read(&path, &"f".repeat(64), &rows).is_err());
    }
}
