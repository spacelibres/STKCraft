//! Local builds publish a single verified file. A new, private Cargo directory
//! also bounds the lifetime of verification binaries and incremental metadata.
use super::{Command, Path, Result, fs};
#[cfg(test)]
use std::path::PathBuf;
use std::{
    env::consts::EXE_SUFFIX,
    io::{ErrorKind, Read},
};
use stkcraft_trace::function_result;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Job {
    Desktop,
    Web,
    Checks,
}

/// The child must finish before this scope returns. Never reuse a directory
/// found on disk, even after an interrupted build. It may still be in use.
pub(super) fn managed(root: &Path, job: Job, run: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let mut cleaned = false;
    let result = (|| {
        let mut out = root.canonicalize().map_err(|_| "cannot locate the workspace")?;
        let plain = |path: &Path, directory: bool| {
            fs::symlink_metadata(path).is_ok_and(|meta| {
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if meta.file_attributes() & 0x400 != 0 {
                        return false;
                    }
                }
                if directory { meta.is_dir() } else { meta.is_file() }
            })
        };
        // Per-unit Linux test paths need the checkout within eight parents
        // for shader and kernel catalogs. Keep scratch above local/latest.
        let components: &[&str] = if job == Job::Checks { &["dist"] } else { &["dist", "local", "latest"] };
        for component in components {
            out.push(component);
            if let Err(e) = fs::create_dir(&out) {
                if e.kind() != ErrorKind::AlreadyExists {
                    return Err("cannot create local build directory".into());
                }
            }
            if !plain(&out, true) {
                return Err("refusing linked or invalid local build directory".into());
            }
        }
        let (slot, product) = match job {
            Job::Desktop => (".building-desktop", Some(format!("stkcraft{EXE_SUFFIX}"))),
            Job::Web => (".building-web", Some("stkcraft_web.wasm".to_string())),
            Job::Checks => (".checking", None),
        };
        let dir = out.join(slot);
        fs::create_dir(&dir).map_err(|_| format!("{slot} unavailable, check for an active or interrupted build"))?;
        // Only remove the directory created above. Never cargo clean a shared
        // target, a user-specified output directory or an earlier product.
        let ours = || plain(&dir, true) && dir.canonicalize().is_ok_and(|p| p == dir);
        let action = run(&dir).and_then(|()| {
            if let Some(name) = product {
                let src = dir.join(&name);
                let dst = out.join(&name);
                let absent = fs::symlink_metadata(&dst).is_err_and(|e| e.kind() == ErrorKind::NotFound);
                if !ours() || !plain(&src, false) || (!absent && !plain(&dst, false)) {
                    return Err("invalid local build output".into());
                }
                fs::rename(src, dst).map_err(|_| "cannot replace local product, close the running build and retry")?;
            }
            Ok(())
        });
        if !ours() || fs::remove_dir_all(&dir).is_err() {
            return Err(format!("could not safely clean {slot} (build succeeded: {})", action.is_ok()));
        }
        cleaned = true;
        action
    })();
    function_result("xtask::local_build::managed", || {
        serde_json::json!({
            "input":{"checks":job==Job::Checks,"wasm":job==Job::Web},
            "output":{"cleaned":cleaned,"ok":result.is_ok()},"error":result.is_err()
        })
    });
    result
}

pub(super) fn build(root: &Path, args: &[String]) -> Result<()> {
    let result = (|| {
        let job = match args {
            [] => Job::Desktop,
            [arg] if arg == "--wasm" => Job::Web,
            _ => return Err("usage: cargo xtask build [--wasm]".into()),
        };
        managed(root, job, |dir| {
            let mut cargo = Command::new("cargo");
            let target = dir.join("cargo");
            cargo
                .current_dir(root)
                .args(["build", "--release", "--locked"])
                .env("CARGO_TARGET_DIR", &target)
                .env("CARGO_BUILD_BUILD_DIR", &target)
                .env("CARGO_INCREMENTAL", "0");
            let (src, name) = if job == Job::Web {
                cargo.args(["--target", "wasm32-unknown-unknown", "-p", "stkcraft-web", "--lib"]);
                (target.join("wasm32-unknown-unknown/release"), "stkcraft_web.wasm".to_owned())
            } else {
                cargo.args(["-p", "stkcraft", "--bin", "stkcraft"]);
                (target.join("release"), format!("stkcraft{EXE_SUFFIX}"))
            };
            if !cargo.status().map_err(|_| "could not launch Cargo")?.success() {
                return Err("release build failed".into());
            }
            let file = src.join(&name);
            if job == Job::Web {
                let mut head = [0; 8];
                fs::File::open(&file).and_then(|mut f| f.read_exact(&mut head)).map_err(|_| "cannot read WASM module")?;
                if head != *b"\0asm\x01\0\0\0" {
                    return Err("unexpected WASM header".into());
                }
            } else {
                let check = Command::new(&file).arg("--version").output().map_err(|_| "cannot run desktop version check")?;
                if !check.status.success() || String::from_utf8_lossy(&check.stdout).trim() != concat!("stkcraft ", env!("CARGO_PKG_VERSION")) {
                    return Err("unexpected desktop version".into());
                }
            }
            fs::rename(file, dir.join(name)).map_err(|_| "cannot stage local product".into())
        })
    })();
    function_result("xtask::local_build::build", || {
        serde_json::json!({
            "input":{"argc":args.len(),"wasm":args==["--wasm"]},"output":{"ok":result.is_ok()},"error":result.is_err()
        })
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("stkcraft-build-{}-{name}", std::process::id()));
        fs::create_dir(&path).unwrap();
        path
    }

    #[test]
    fn only_the_last_verified_product_survives() {
        let root = root("products");
        let latest = root.join("dist/local/latest");
        let file = latest.join("stkcraft_web.wasm");
        for n in 1..=2 {
            managed(&root, Job::Web, |dir| {
                fs::write(dir.join("object.tmp"), b"object").unwrap();
                fs::write(dir.join("stkcraft_web.wasm"), [n]).unwrap();
                Ok(())
            })
            .unwrap();
            assert_eq!(fs::read(&file).unwrap(), [n]);
            assert_eq!(fs::read_dir(&latest).unwrap().count(), 1);
        }
        for fail in [false, true] {
            assert!(
                managed(&root, Job::Web, |dir| {
                    fs::write(dir.join("object.tmp"), b"unfinished").unwrap();
                    if fail { Err("build failed".into()) } else { Ok(()) }
                })
                .is_err()
            );
            assert_eq!(fs::read(&file).unwrap(), [2]);
            assert_eq!(fs::read_dir(&latest).unwrap().count(), 1);
        }
        managed(&root, Job::Checks, |dir| {
            fs::create_dir(dir.join("deps")).unwrap();
            fs::write(dir.join("deps/test"), b"scratch").unwrap();
            Ok(())
        })
        .unwrap();
        assert_eq!(fs::read_dir(&latest).unwrap().count(), 1);
        assert!(build(&root, &["--invalid".into()]).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn existing_workspace_or_foreign_destination_is_never_cleaned() {
        let root = root("busy");
        let latest = root.join("dist/local/latest");
        managed(&root, Job::Checks, |dir| {
            fs::write(dir.join("owned"), b"busy").unwrap();
            assert!(managed(&root, Job::Checks, |_| panic!("overlap")).is_err());
            assert_eq!(fs::read(dir.join("owned")).unwrap(), b"busy");
            Ok(())
        })
        .unwrap();
        let foreign = latest.join("stkcraft_web.wasm");
        fs::create_dir_all(&foreign).unwrap();
        fs::write(foreign.join("user"), b"untouched").unwrap();
        assert!(
            managed(&root, Job::Web, |dir| {
                fs::write(dir.join("stkcraft_web.wasm"), b"new").unwrap();
                Ok(())
            })
            .is_err()
        );
        assert_eq!(fs::read(foreign.join("user")).unwrap(), b"untouched");
        assert_eq!(fs::read_dir(latest).unwrap().count(), 1);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn failed_cargo_keeps_previous_web_module() {
        let root = root("failure");
        let latest = root.join("dist/local/latest");
        fs::create_dir_all(&latest).unwrap();
        fs::write(latest.join("stkcraft_web.wasm"), b"previous").unwrap();
        // An empty isolated workspace has no web package. Never contact a registry.
        fs::write(root.join("Cargo.toml"), "[workspace]\nresolver = '2'\n").unwrap();
        assert!(build(&root, &["--wasm".into()]).is_err());
        assert_eq!(fs::read(latest.join("stkcraft_web.wasm")).unwrap(), b"previous");
        assert_eq!(fs::read_dir(latest).unwrap().count(), 1);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn linux_test_executables_can_find_checkout_resources() {
        let root = root("resources");
        fs::write(root.join("Cargo.toml"), "[workspace]").unwrap();
        managed(&root, Job::Checks, |dir| {
            // Linux Cargo can place tests in per-unit output directories.
            // load_native_text bounds the checkout search at eight parents.
            for rel in ["debug/deps/example", "debug/build/stkcraft-automation/0000000000000000/out/example"] {
                assert!(dir.join(rel).ancestors().skip(1).take(8).any(|p| p.join("Cargo.toml").is_file()));
            }
            Ok(())
        })
        .unwrap();
        assert!(!root.join("dist/.checking").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn linked_parent_is_rejected_before_building() {
        let root = root("link");
        std::os::unix::fs::symlink(&root, root.join("dist")).unwrap();
        assert!(managed(&root, Job::Checks, |_| panic!("followed link")).is_err());
        assert!(!root.join("local").exists());
        fs::remove_dir_all(root).unwrap();
    }
}
