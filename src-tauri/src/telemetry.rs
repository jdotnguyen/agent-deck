//! Event-driven session telemetry: tail-reads the active agent's local JSONL
//! transcript to report live model, effort, and context-window fill.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use serde::Serialize;
use serde_json::Value;

use crate::agents::{
    AgentHomes, antigravity_transcript_file, claude_transcript_file, codex_transcript_file,
};
use crate::state::{Agent, Tab};

const TAIL_SMALL: u64 = 64 * 1024;
const TAIL_LARGE: u64 = 512 * 1024;

const CLAUDE_DEFAULT_WINDOW: u64 = 200_000;
const CLAUDE_1M_WINDOW: u64 = 1_000_000;
const GEMINI_DEFAULT_WINDOW: u64 = 1_000_000;
const POOL_200K_WINDOW: u64 = 200_000;

/// Live model, effort, and context-window usage for one tab.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TabTelemetry {
    pub tab: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub context_used: Option<u64>,
    pub context_window: Option<u64>,
}

/// Reads the last `max_bytes` of `file` as UTF-8 (lossy), skipping any partial
/// first line when seeking into the middle of the file.
fn read_tail(file: &Path, max_bytes: u64) -> io::Result<String> {
    let mut handle = File::open(file)?;
    let len = handle.metadata()?.len();
    let start = len.saturating_sub(max_bytes);
    handle.seek(SeekFrom::Start(start))?;
    let mut buf = Vec::with_capacity((len - start) as usize);
    handle.read_to_end(&mut buf)?;
    let text = String::from_utf8_lossy(&buf);
    if start > 0
        && let Some((_, rest)) = text.split_once('\n')
    {
        return Ok(rest.to_owned());
    }
    Ok(text.into_owned())
}

fn claude_window(live_model: Option<&str>, tab_model: Option<&str>) -> u64 {
    let is_1m = [live_model, tab_model]
        .into_iter()
        .flatten()
        .any(|model| model.to_ascii_lowercase().contains("[1m]"));
    if is_1m { CLAUDE_1M_WINDOW } else { CLAUDE_DEFAULT_WINDOW }
}

/// Parses the latest assistant usage record from a Claude Code JSONL tail.
pub fn parse_claude_tail(text: &str, tab_model: Option<&str>) -> Option<(Option<String>, u64, u64)> {
    for line in text.lines().rev() {
        let trimmed = line.trim();
        if !trimmed.contains("\"usage\"") {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(trimmed) else { continue };
        let Some(message) = value.get("message") else { continue };
        let Some(usage) = message.get("usage") else { continue };
        let input = usage.get("input_tokens").and_then(Value::as_u64).unwrap_or(0);
        let cache_create =
            usage.get("cache_creation_input_tokens").and_then(Value::as_u64).unwrap_or(0);
        let cache_read =
            usage.get("cache_read_input_tokens").and_then(Value::as_u64).unwrap_or(0);
        let output = usage.get("output_tokens").and_then(Value::as_u64).unwrap_or(0);
        let used = input + cache_create + cache_read + output;
        if used == 0 {
            continue;
        }
        let model = message
            .get("model")
            .and_then(Value::as_str)
            .filter(|m| !m.is_empty())
            .map(str::to_owned);
        let window = claude_window(model.as_deref(), tab_model);
        return Some((model, used, window));
    }
    None
}

/// Parses the latest token_count and turn_context records from a Codex rollout JSONL tail.
pub fn parse_codex_tail(text: &str) -> Option<(Option<String>, Option<String>, u64, u64)> {
    let mut model: Option<String> = None;
    let mut effort: Option<String> = None;
    let mut tokens: Option<(u64, u64)> = None;

    for line in text.lines().rev() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(trimmed) else { continue };
        let kind = value.get("type").and_then(Value::as_str).unwrap_or("");
        if tokens.is_none() && kind == "event_msg" {
            let Some(payload) = value.get("payload") else { continue };
            if payload.get("type").and_then(Value::as_str) != Some("token_count") {
                continue;
            }
            let Some(info) = payload.get("info") else { continue };
            let Some(last) = info.get("last_token_usage") else { continue };
            let input = last.get("input_tokens").and_then(Value::as_u64).unwrap_or(0);
            let output = last.get("output_tokens").and_then(Value::as_u64).unwrap_or(0);
            let total = last.get("total_tokens").and_then(Value::as_u64).unwrap_or(0);
            let used = if input + output > 0 { input + output } else { total };
            let window = info.get("model_context_window").and_then(Value::as_u64).unwrap_or(0);
            if used > 0 && window > 0 {
                tokens = Some((used, window));
            }
        } else if (model.is_none() || effort.is_none()) && kind == "turn_context" {
            let Some(payload) = value.get("payload") else { continue };
            if model.is_none() {
                model = payload
                    .get("model")
                    .and_then(Value::as_str)
                    .filter(|m| !m.is_empty())
                    .map(str::to_owned);
            }
            if effort.is_none() {
                effort = payload
                    .get("effort")
                    .and_then(Value::as_str)
                    .filter(|e| !e.is_empty())
                    .map(str::to_owned);
            }
        }
        if tokens.is_some() && model.is_some() && effort.is_some() {
            break;
        }
    }

    let (used, window) = tokens?;
    Some((model, effort, used, window))
}

/// Parses the latest PLANNER_RESPONSE record from an Antigravity transcript JSONL tail.
pub fn parse_antigravity_tail(text: &str) -> Option<(Option<String>, u64, u64)> {
    for line in text.lines().rev() {
        let trimmed = line.trim();
        if !trimmed.contains("\"PLANNER_RESPONSE\"") {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(trimmed) else { continue };
        if value.get("type").and_then(Value::as_str) != Some("PLANNER_RESPONSE") {
            continue;
        }
        let Some(input) = value.get("input_tokens").and_then(Value::as_u64) else { continue };
        let cache_read = value.get("cache_read_tokens").and_then(Value::as_u64).unwrap_or(0);
        let output = value.get("output_tokens").and_then(Value::as_u64).unwrap_or(0);
        let used = input + cache_read + output;
        if used == 0 {
            continue;
        }
        let model = value
            .get("model")
            .and_then(Value::as_str)
            .filter(|m| !m.is_empty())
            .map(str::to_owned);
        let window = match model.as_deref() {
            Some(m) if m.to_ascii_lowercase().contains("claude") || m.to_ascii_lowercase().contains("gpt") => {
                POOL_200K_WINDOW
            }
            _ => GEMINI_DEFAULT_WINDOW,
        };
        return Some((model, used, window));
    }
    None
}

/// Reads telemetry for `tab` from its local transcript, trying a 64 KB tail
/// first and falling back to 512 KB if a large tool output sits at the end.
pub fn read_for_tab(homes: &AgentHomes, tab: &Tab) -> Option<TabTelemetry> {
    let session_id = tab.session_id.as_deref()?;
    let file = match tab.agent {
        Agent::Claude => claude_transcript_file(&homes.claude_projects, &tab.folder, session_id)?,
        Agent::Codex => codex_transcript_file(&homes.codex_sessions, session_id)?,
        Agent::Antigravity => antigravity_transcript_file(&homes.antigravity_brain, session_id)?,
        Agent::Shell => return None,
    };

    for size in [TAIL_SMALL, TAIL_LARGE] {
        let Ok(tail) = read_tail(&file, size) else { return None };
        let parsed = match tab.agent {
            Agent::Claude => parse_claude_tail(&tail, tab.model.as_deref())
                .map(|(model, used, window)| (model, None, used, window)),
            Agent::Codex => parse_codex_tail(&tail),
            Agent::Antigravity => {
                parse_antigravity_tail(&tail).map(|(model, used, window)| (model, None, used, window))
            }
            Agent::Shell => None,
        };
        if let Some((model, effort, used, window)) = parsed {
            return Some(TabTelemetry {
                tab: tab.id.clone(),
                model,
                effort,
                context_used: Some(used),
                context_window: Some(window),
            });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::agents::claude_project_dir;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> TempDir {
            let path = std::env::temp_dir()
                .join(format!("agent-deck-telemetry-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            TempDir(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn tab(agent: Agent, folder: &str, session_id: &str) -> Tab {
        Tab {
            id: "t1".into(),
            group: "g1".into(),
            agent,
            folder: PathBuf::from(folder),
            title: "Agent".into(),
            model: None,
            effort: None,
            command: None,
            session_id: Some(session_id.into()),
            restore: true,
            sleeping: false,
            pinned: false,
            process: None,
        }
    }

    #[test]
    fn parses_claude_usage_and_1m_window() {
        let dir = TempDir::new("claude");
        let homes = AgentHomes::in_home(&dir.0);
        let folder = r"C:\repos\app";
        let file = homes
            .claude_projects
            .join(claude_project_dir(Path::new(folder)))
            .join("sess-1.jsonl");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(
            &file,
            "{\"type\":\"user\"}\n\
             {\"message\":{\"model\":\"claude-sonnet-5-5\",\"usage\":{\"input_tokens\":1000,\"cache_creation_input_tokens\":5000,\"cache_read_input_tokens\":124000,\"output_tokens\":2000}}}\n",
        )
        .unwrap();

        let t = read_for_tab(&homes, &tab(Agent::Claude, folder, "sess-1")).unwrap();
        assert_eq!(t.model.as_deref(), Some("claude-sonnet-5-5"));
        assert_eq!(t.context_used, Some(132_000));
        assert_eq!(t.context_window, Some(200_000));

        let mut tab_1m = tab(Agent::Claude, folder, "sess-1");
        tab_1m.model = Some("opus[1m]".into());
        let t_1m = read_for_tab(&homes, &tab_1m).unwrap();
        assert_eq!(t_1m.context_window, Some(1_000_000));
    }

    #[test]
    fn parses_codex_token_count_and_turn_context() {
        let dir = TempDir::new("codex");
        let homes = AgentHomes::in_home(&dir.0);
        let file = homes
            .codex_sessions
            .join("2026")
            .join("11")
            .join("27")
            .join("rollout-2026-11-27-abc-123.jsonl");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(
            &file,
            "{\"type\":\"turn_context\",\"payload\":{\"model\":\"gpt-6.2-astra\",\"effort\":\"xhigh\"}}\n\
             {\"type\":\"event_msg\",\"payload\":{\"type\":\"token_count\",\"info\":{\"last_token_usage\":{\"input_tokens\":110000,\"cached_input_tokens\":109000,\"output_tokens\":2000,\"total_tokens\":112000},\"model_context_window\":475000}}}\n",
        )
        .unwrap();

        let t = read_for_tab(&homes, &tab(Agent::Codex, r"C:\repos\app", "abc-123")).unwrap();
        assert_eq!(t.model.as_deref(), Some("gpt-6.2-astra"));
        assert_eq!(t.effort.as_deref(), Some("xhigh"));
        assert_eq!(t.context_used, Some(112_000));
        assert_eq!(t.context_window, Some(475_000));
    }

    #[test]
    fn parses_antigravity_planner_response_and_falls_back_past_64kb() {
        let dir = TempDir::new("agy");
        let homes = AgentHomes::in_home(&dir.0);
        let file = homes
            .antigravity_brain
            .join("conv-1")
            .join(".system_generated")
            .join("logs")
            .join("transcript.jsonl");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let padding = "x".repeat(70_000);
        let content = format!(
            "{{\"type\":\"PLANNER_RESPONSE\",\"model\":\"gemini-4-neon-medium\",\"input_tokens\":10000,\"cache_read_tokens\":140000,\"output_tokens\":1000}}\n\
             {{\"type\":\"GENERIC\",\"content\":\"{padding}\"}}\n"
        );
        std::fs::write(&file, content).unwrap();

        let t = read_for_tab(&homes, &tab(Agent::Antigravity, r"C:\repos\app", "conv-1")).unwrap();
        assert_eq!(t.model.as_deref(), Some("gemini-4-neon-medium"));
        assert_eq!(t.context_used, Some(151_000));
        assert_eq!(t.context_window, Some(1_000_000));
    }

    #[test]
    fn missing_transcript_returns_none() {
        let dir = TempDir::new("missing");
        let homes = AgentHomes::in_home(&dir.0);
        assert!(read_for_tab(&homes, &tab(Agent::Claude, r"C:\repos\app", "none")).is_none());
    }
}
