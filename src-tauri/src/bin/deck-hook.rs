//! The hook helper: the agent CLIs run it to report a status event to the app.
//!
//! - `deck-hook claude` is Claude Code's hook (the app's `claude-hooks.json`).
//!   Claude Code writes the event, a JSON object, to stdin. The tab is the one
//!   named in `AGENT_DECK_TAB`.
//! - `deck-hook codex <tab> <notice>` is Codex's `notify` program (design.md,
//!   "Session ids per agent"): Codex appends its notice, a JSON object such as
//!   `{"type": "agent-turn-complete", "thread-id": ...}`, as the last argument.
//!
//! The helper writes one JSON line, `{tab, agent, event, sessionId}` plus
//! `detail` and `agentId` where Claude Code has them, to the pipe named in
//! `AGENT_DECK_PIPE`, and exits. It always exits with 0 and prints nothing, so
//! that a missing app never disturbs the agent, and nothing is added to Claude
//! Code's context.

use std::io::{Read, Write};
use std::time::Duration;

use serde::Deserialize;

/// Attempts at opening the pipe while the app's server is busy.
const OPEN_ATTEMPTS: u32 = 40;
const OPEN_RETRY: Duration = Duration::from_millis(25);

/// Windows' error for a pipe with no instance free just now.
const ERROR_PIPE_BUSY: i32 = 231;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let tab = std::env::var("AGENT_DECK_TAB").ok();
    let Some(line) = event_line(&args, tab.as_deref(), std::io::stdin().lock()) else {
        return;
    };
    let Some(pipe) = std::env::var_os("AGENT_DECK_PIPE") else {
        return;
    };
    for _ in 0..OPEN_ATTEMPTS {
        // A pipe client opens for writing only; the server reads the line.
        match std::fs::OpenOptions::new().write(true).open(&pipe) {
            Ok(mut file) => {
                let _ = file.write_all(line.as_bytes());
                return;
            }
            Err(error) if error.raw_os_error() == Some(ERROR_PIPE_BUSY) => {
                std::thread::sleep(OPEN_RETRY);
            }
            Err(_) => return,
        }
    }
}

/// The line to send for these arguments, or `None` if they are not an event.
/// `tab` and `input` are used for Claude Code only.
fn event_line(args: &[String], tab: Option<&str>, input: impl Read) -> Option<String> {
    let line = match args {
        [agent] if agent == "claude" => claude_line(tab, input)?,
        [agent, tab, .., notice] if agent == "codex" => codex_line(tab, notice)?,
        _ => return None,
    };
    Some(format!("{line}\n"))
}

/// The fields the app uses of a hook's input.
#[derive(Deserialize)]
struct ClaudeHook {
    hook_event_name: String,
    session_id: Option<String>,
    notification_type: Option<String>,
    source: Option<String>,
    tool_name: Option<String>,
    agent_id: Option<String>,
}

fn claude_line(tab: Option<&str>, mut input: impl Read) -> Option<serde_json::Value> {
    // All of it is read, also without a tab, so Claude Code's write succeeds.
    // A tool's result can make it large; only the fields above are kept.
    let mut text = Vec::new();
    input.read_to_end(&mut text).ok()?;
    let tab = tab?;
    let hook: ClaudeHook = serde_json::from_slice(&text).ok()?;
    let mut line = serde_json::json!({
        "tab": tab,
        "agent": "claude",
        "event": hook.hook_event_name,
        "sessionId": hook.session_id,
    });
    let detail = match hook.hook_event_name.as_str() {
        "Notification" => hook.notification_type,
        "SessionStart" => hook.source,
        _ => hook.tool_name,
    };
    if let Some(detail) = detail {
        line["detail"] = detail.into();
    }
    if let Some(agent_id) = hook.agent_id {
        line["agentId"] = agent_id.into();
    }
    Some(line)
}

/// Codex's notice: its `type`, and its thread id, which is the session id
/// that `codex resume` takes.
fn codex_line(tab: &str, notice: &str) -> Option<serde_json::Value> {
    let notice: serde_json::Value = serde_json::from_str(notice).ok()?;
    let event = notice.get("type")?.as_str()?;
    let session_id = ["thread-id", "thread_id", "session-id", "session_id"]
        .iter()
        .find_map(|key| notice.get(key)?.as_str());
    Some(serde_json::json!({
        "tab": tab,
        "agent": "codex",
        "event": event,
        "sessionId": session_id,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| arg.to_string()).collect()
    }

    fn codex(list: &[&str]) -> Option<String> {
        event_line(&args(list), None, std::io::empty())
    }

    fn claude(input: &str) -> serde_json::Value {
        let line = event_line(&args(&["claude"]), Some("tab-7"), input.as_bytes()).expect("a line");
        assert!(line.ends_with('\n'));
        assert_eq!(line.matches('\n').count(), 1, "one line: {line:?}");
        serde_json::from_str(&line).expect("json")
    }

    #[test]
    fn a_codex_notice_becomes_one_line() {
        let notice =
            r#"{"type":"agent-turn-complete","thread-id":"01a2","turn-id":"7","cwd":"C:\\x"}"#;
        let line = codex(&["codex", "tab-7", notice]).expect("a line");
        assert!(line.ends_with('\n'));
        let event: serde_json::Value = serde_json::from_str(&line).expect("json");
        assert_eq!(
            event,
            serde_json::json!({
                "tab": "tab-7", "agent": "codex", "event": "agent-turn-complete", "sessionId": "01a2"
            })
        );
    }

    #[test]
    fn a_notice_without_an_id_still_reports_the_event() {
        let line = codex(&["codex", "t", r#"{"type":"agent-turn-complete"}"#]).unwrap();
        let event: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(event["sessionId"], serde_json::Value::Null);
    }

    #[test]
    fn each_claude_event_carries_its_own_detail() {
        let start = claude(
            r#"{"hook_event_name":"SessionStart","session_id":"s1","source":"clear","cwd":"C:\\x"}"#,
        );
        assert_eq!(
            start,
            serde_json::json!({
                "tab": "tab-7", "agent": "claude", "event": "SessionStart",
                "sessionId": "s1", "detail": "clear"
            })
        );
        let notification = claude(
            r#"{"hook_event_name":"Notification","session_id":"s1","notification_type":"idle_prompt",
                "message":"Claude is waiting\nfor your input"}"#,
        );
        assert_eq!(notification["detail"], "idle_prompt");
        let tool = claude(
            r#"{"hook_event_name":"PostToolUse","session_id":"s1","tool_name":"Bash",
                "agent_id":"a9","tool_response":{"stdout":"lots\nof\ntext"}}"#,
        );
        assert_eq!(tool["detail"], "Bash");
        assert_eq!(tool["agentId"], "a9");
        let stop = claude(r#"{"hook_event_name":"Stop","session_id":"s1"}"#);
        assert_eq!(stop.get("detail"), None);
        assert_eq!(stop.get("agentId"), None);
    }

    #[test]
    fn anything_else_is_ignored() {
        assert_eq!(codex(&[]), None);
        assert_eq!(codex(&["codex", "t"]), None);
        assert_eq!(codex(&["codex", "t", "not json"]), None);
        assert_eq!(codex(&["other", "t", "{}"]), None);
        let claude = args(&["claude"]);
        assert_eq!(event_line(&claude, Some("t"), "not json".as_bytes()), None);
        assert_eq!(event_line(&claude, Some("t"), "{}".as_bytes()), None);
        // No tab: not run in one of the app's tabs.
        let input = r#"{"hook_event_name":"Stop"}"#;
        assert_eq!(event_line(&claude, None, input.as_bytes()), None);
    }
}
