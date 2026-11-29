//! Runs the built `deck-hook` the way Claude Code runs a hook (the command and
//! arguments from the generated settings, the event on stdin) and checks that
//! the event arrives on the status pipe.

#![cfg(windows)]

#[allow(dead_code)]
#[path = "../src/hooks.rs"]
mod hooks;

use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

const PATIENCE: Duration = Duration::from_secs(20);

/// Runs the settings' hook for `event` with `input` on stdin.
fn run_hook(settings: &Path, event: &str, pipe: &str, input: &str) -> Output {
    let settings: serde_json::Value =
        serde_json::from_slice(&std::fs::read(settings).expect("settings")).expect("json");
    let hook = &settings["hooks"][event][0]["hooks"][0];
    let args: Vec<&str> = hook["args"]
        .as_array()
        .expect("args")
        .iter()
        .map(|arg| arg.as_str().unwrap())
        .collect();
    let mut child = Command::new(hook["command"].as_str().expect("command"))
        .args(args)
        .env("AGENT_DECK_TAB", "tab-42")
        .env("AGENT_DECK_PIPE", pipe)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start deck-hook");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(input.as_bytes())
        .expect("write the event");
    child.wait_with_output().expect("deck-hook exits")
}

/// Claude Code adds a hook's output to its context, so there must be none.
fn assert_quiet_success(output: &Output) {
    assert!(output.status.success(), "{}", output.status);
    assert!(
        output.stdout.is_empty() && output.stderr.is_empty(),
        "{output:?}"
    );
}

#[test]
fn a_claude_hook_event_arrives_with_its_tab() {
    let dir = std::env::temp_dir().join(format!("agent-deck-hook-test-{}", uuid::Uuid::new_v4()));
    let settings = hooks::claude_settings_file(&dir, false);
    hooks::write_claude_settings(&dir, Path::new(env!("CARGO_BIN_EXE_deck-hook")))
        .expect("settings");
    let pipe = format!(
        r"\\.\pipe\agent-deck-test-{}",
        uuid::Uuid::new_v4().simple()
    );
    let (sender, received) = mpsc::channel();
    let server =
        hooks::PipeServer::start(&pipe, move |event| sender.send(event).unwrap()).expect("serve");

    // As Claude Code sends it.
    let input = r#"{
  "session_id": "0b7e3c52-5d1e-4b3f-9a39-3f2d7c1c9e10",
  "transcript_path": "C:\\Users\\x\\.claude\\projects\\p\\0b7e3c52.jsonl",
  "cwd": "C:\\Users\\x\\repo",
  "permission_mode": "default",
  "hook_event_name": "Notification",
  "message": "Claude needs your permission to use Bash",
  "notification_type": "permission_prompt"
}"#;
    assert_quiet_success(&run_hook(&settings, "Notification", &pipe, input));
    let event = received.recv_timeout(PATIENCE).expect("the event arrives");
    assert_eq!(
        event,
        hooks::HookEvent {
            tab: "tab-42".into(),
            agent: "claude".into(),
            event: "Notification".into(),
            session_id: Some("0b7e3c52-5d1e-4b3f-9a39-3f2d7c1c9e10".into()),
            detail: Some("permission_prompt".into()),
            agent_id: None,
        }
    );

    // A tool result far larger than the pipe's buffer.
    let large = serde_json::json!({
        "hook_event_name": "PostToolUse",
        "session_id": "s",
        "tool_name": "Read",
        "tool_response": { "text": "x".repeat(4 << 20) },
    });
    assert_quiet_success(&run_hook(
        &settings,
        "PostToolUse",
        &pipe,
        &large.to_string(),
    ));
    let event = received.recv_timeout(PATIENCE).expect("the event arrives");
    assert_eq!(
        (event.event.as_str(), event.detail.as_deref()),
        ("PostToolUse", Some("Read"))
    );

    // With the app gone the helper still succeeds, quietly and at once.
    drop(server);
    let started = std::time::Instant::now();
    assert_quiet_success(&run_hook(
        &settings,
        "Stop",
        &pipe,
        r#"{"hook_event_name":"Stop"}"#,
    ));
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "{:?}",
        started.elapsed()
    );

    std::fs::remove_dir_all(&dir).expect("clean up");
}
