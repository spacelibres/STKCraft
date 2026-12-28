//! Test-only MCP and proof adapters for the engine's pinned timeline replays.
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{fs, io::Write, path::PathBuf};
use stkcraft_engine::Engine;

#[path = "../../../tests/support/timeline_replay.rs"]
mod timeline_replay;
pub(super) use timeline_replay::Case;

pub(super) struct Replay {
    pub path: PathBuf,
    pub digest: &'static str,
}

impl Drop for Replay {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn check_mcp(engine: &mut Engine, args: &Value, expected: &Value, encoded: &[u8]) -> Result<()> {
    let request = [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"timeline.compute","arguments":args}}),
    ]
    .map(|v| v.to_string())
    .join("\n");
    let mut output = Vec::new();
    let replies = stkcraft_mcp::serve(engine, stkcraft_mcp::Access::ReadOnly, request.as_bytes(), &mut output)?;
    ensure!(replies == 2, "unexpected MCP reply count");
    let response: Value = serde_json::from_str(std::str::from_utf8(&output)?.lines().next_back().context("missing MCP result")?)?;
    ensure!(response["id"] == 2 && response["result"]["isError"] == false, "MCP rejected the solve");
    ensure!(response.pointer("/result/structuredContent") == Some(expected), "MCP timeline fields changed");
    ensure!(response.pointer("/result/content/0/text").and_then(Value::as_str).map(str::as_bytes) == Some(encoded), "MCP timeline bytes changed");
    Ok(())
}

pub(super) fn solve(case: Case) -> Result<Replay> {
    let timeline_replay::Recomputed { mut engine, args, current, encoded, digest } = timeline_replay::solve(case)?;
    check_mcp(&mut engine, &args, &current, &encoded)?;
    let path = crate::repo_root().join(format!("target/proof-replay-{}-{:?}-{digest}.json", std::process::id(), std::thread::current().id()));
    let mut output = fs::File::create_new(&path)?;
    let replay = Replay { path, digest };
    output.write_all(&encoded)?;
    Ok(replay)
}
