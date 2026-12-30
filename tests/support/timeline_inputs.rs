//! Local, independently pinned project inputs for native replay tests.
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::Read,
    path::{Path, PathBuf},
};
use stkcraft_scenario::Scenario;

pub(super) fn location(key: &str) -> Result<PathBuf> {
    Ok(PathBuf::from(env::var_os(key).with_context(|| format!("missing {key}"))?))
}

pub(super) fn fixture(key: &str, file: &str, limit: u64, pin: &str) -> Result<Vec<u8>> {
    let path = location(key)?.join(file);
    read_pinned(&path, limit, pin)
}

fn read_pinned(path: &Path, limit: u64, pin: &str) -> Result<Vec<u8>> {
    let meta = path.symlink_metadata()?;
    ensure!(meta.is_file() && meta.len() <= limit, "invalid archive file");
    let mut bytes = Vec::new();
    fs::File::open(path)?.take(limit + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 == meta.len() && format!("{:x}", Sha256::digest(&bytes)) == pin, "archive changed");
    Ok(bytes)
}

pub(super) fn project(tag: &str) -> Result<Scenario> {
    let limit = stkcraft_scenario::MAX_SCENARIO_BYTES;
    let bytes = match tag {
        "clip" | "plain" => fixture("STKCRAFT_P2AZ_DIR", "clip.stkcraft", limit, "f8ace9112043394c25c5f4c27b64b0d9c358c477b2ff659bc6b3392eb8eb9193")?,
        "europe" => fixture("STKCRAFT_P2AZ_DIR", "europe.stkcraft", limit, "1469226a987d21d38af2af4f71523118fbfccfd6e2cb62461e36256054eebd9d")?,
        "first" => fixture("STKCRAFT_P2AZ_DIR", "first.stkcraft", limit, "423bf9efc99d57eed06351f157c3e8773af0b0dc71e95c83505172bcfc45d0a8")?,
        "cio" => read_pinned(&location("STKCRAFT_ISS_CIO_PROJECT")?, limit, "0da1733f7e0e68f509c9a25e2baf3c6ff2c59aa9f94654cbf3716f7b1c135b34")?,
        _ => anyhow::bail!("unexpected timeline project"),
    };
    let mut scene = Scenario::from_json_bytes(&bytes)?;
    scene.detach_source_paths()?;
    Ok(scene)
}
