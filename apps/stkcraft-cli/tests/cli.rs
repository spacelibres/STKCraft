#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Integration tests for the headless CLI.

use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;

static NEXT_PATH: AtomicU64 = AtomicU64::new(0);

fn temp_path(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("stkcraft-cli-{}-{}", std::process::id(), NEXT_PATH.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

fn cli(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_stkcraft-cli")).args(arguments).output().expect("run stkcraft-cli")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).to_string()
}

#[test]
fn info_prints_version_commands_and_mcp_status() {
    let output = cli(&["info"]);
    assert!(output.status.success(), "info failed: {}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("STKCraft"), "info mentions STKCraft: {text}");
    assert!(text.contains("scenario.sample"), "info lists commands: {text}");
}

#[test]
fn render_writes_a_png() {
    let path = temp_path("render.png");
    let output = cli(&["render", "--out", path.to_string_lossy().as_ref(), "--width", "320", "--height", "200"]);
    assert!(output.status.success(), "render failed: {}", stderr(&output));
    let bytes = std::fs::read(&path).expect("rendered file");
    assert!(bytes.len() > 100, "png has content");
    assert_eq!(&bytes[..8], &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
}

#[test]
fn run_script_executes_multiple_lines() {
    let script = "{\"method\":\"scenario.sample\"}\n{\"method\":\"satellite.state\",\"params\":{\"name\":\"ISS (ZARYA)\",\"minutes\":0}}\n";
    let output = cli(&["run", "--script", script]);
    assert!(output.status.success(), "run failed: {}", stderr(&output));
    let text = stdout(&output);
    let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
    assert_eq!(lines.len(), 2, "one line per command: {lines:?}");
    let first: Value = serde_json::from_str(lines[0]).expect("sample json");
    assert!(first.get("objects").is_some(), "sample result: {first}");
    let second: Value = serde_json::from_str(lines[1]).expect("state json");
    assert!(second.get("x").is_some(), "state result: {second}");
}

#[test]
fn run_script_ignores_blank_lines_and_comments() {
    let script = "\n# comment\n{\"method\":\"scenario.sample\"}\n";
    let output = cli(&["run", "--script", script]);
    assert!(output.status.success(), "blank lines and comments are skipped: {}", stderr(&output));
    let text = stdout(&output);
    let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
    assert_eq!(lines.len(), 1, "one command executed: {lines:?}");
}

#[test]
fn run_script_reports_malformed_json() {
    let output = cli(&["run", "--script", "{"]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("line 1"), "mentions the line number: {}", stderr(&output));
}

#[test]
fn run_script_reports_unknown_command() {
    let output = cli(&["run", "--script", "{\"method\":\"nope.nope\"}"]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("unknown command"), "clear error: {}", stderr(&output));
}

#[test]
fn empty_script_is_rejected() {
    let output = cli(&["run", "--script", "   \n\n"]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("no commands"), "clear error: {}", stderr(&output));
}

#[test]
fn mcp_is_not_available_in_m0() {
    let output = cli(&["mcp"]);
    assert!(!output.status.success(), "mcp must exit non-zero in M0");
    assert!(stderr(&output).contains("not available"), "clear error: {}", stderr(&output));
}
