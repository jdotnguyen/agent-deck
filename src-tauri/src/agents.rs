//! Agent command lines, session ids and model lists.
//!
//! [`launch`] turns a tab into the command line its terminal runs, using the
//! CLI facts in design.md. The session id discovery functions read the
//! agents' own files, never write them, and take the folders to look in, so the
//! tests run them on fixture folders.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::UNIX_EPOCH;

use serde::Serialize;
use serde_json::Value;

use crate::pty::Launch;
use crate::state::{Agent, AgentFlags, SessionStart, Tab};
use crate::usage::Usage;

/// Shell tabs run `cmd /d /c %AGENT_DECK_COMMAND%`, with the action's command
/// in this variable (design.md, "Terminals through portable-pty").
pub const COMMAND_ENV: &str = "AGENT_DECK_COMMAND";

/// The hook helper's file name, beside the app's own.
pub const HOOK_EXE: &str = "deck-hook.exe";

/// What [`launch`] needs besides the tab.
pub struct LaunchContext<'a> {
    pub flags: &'a AgentFlags,
    /// `deck-hook.exe`, which Codex runs for its turn-complete notice.
    pub hook: &'a Path,
    /// The generated Claude settings file (`--settings`).
    pub claude_settings: &'a Path,
}

/// A command line, and the session id the tab is to record for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Started {
    pub launch: Launch,
    /// Claude Code's id is known at once, a new one for a fresh session. The
    /// others' ids are known only when resuming; otherwise they are found
    /// later.
    pub session_id: Option<String>,
}

/// The command line that starts `tab`'s session.
///
/// Models, efforts and session ids must be plain names (letters, digits and
/// `.`, `_`, `-`, `:`, `/`, `[`, `]`), so nothing in them can be read as more
/// than one argument.
pub fn launch(tab: &Tab, session: &SessionStart, context: &LaunchContext) -> io::Result<Started> {
    for name in [tab.model.as_deref(), tab.effort.as_deref()]
        .into_iter()
        .flatten()
    {
        check_name(name)?;
    }
    let resume = match session {
        SessionStart::Resume(id) => {
            check_name(id)?;
            Some(id.as_str())
        }
        SessionStart::Fresh => None,
    };
    let mut args: Vec<String> = Vec::new();
    let mut env = Vec::new();
    let mut session_id = resume.map(str::to_owned);
    let model = tab.model.as_deref();
    let effort = tab.effort.as_deref();
    let program = match tab.agent {
        Agent::Claude => {
            match resume {
                Some(id) => args.extend(["--resume".into(), id.into()]),
                None => {
                    let id = uuid::Uuid::new_v4().to_string();
                    args.extend(["--session-id".into(), id.clone()]);
                    session_id = Some(id);
                }
            }
            args.extend(context.flags.claude.iter().cloned());
            if let Some(model) = model {
                args.extend(["--model".into(), model.into()]);
            }
            if let Some(effort) = effort {
                args.extend(["--effort".into(), effort.into()]);
            }
            args.extend([
                "--settings".into(),
                context.claude_settings.display().to_string(),
            ]);
            "claude"
        }
        Agent::Codex => {
            if let Some(id) = resume {
                args.extend(["resume".into(), id.into()]);
            }
            args.extend(context.flags.codex.iter().cloned());
            if let Some(model) = model {
                args.extend(["-m".into(), model.into()]);
            }
            if let Some(effort) = effort {
                args.extend(["-c".into(), format!("model_reasoning_effort={effort}")]);
            }
            let notify = [
                context.hook.display().to_string(),
                "codex".into(),
                tab.id.clone(),
            ];
            let notify: Vec<String> = notify.iter().map(|part| toml_string(part)).collect();
            args.extend(["-c".into(), format!("notify=[{}]", notify.join(","))]);
            "codex"
        }
        Agent::Antigravity => {
            if let Some(id) = resume {
                args.extend(["--conversation".into(), id.into()]);
            }
            args.extend(context.flags.antigravity.iter().cloned());
            // Antigravity's model names include the effort.
            if let Some(model) = model {
                args.extend(["--model".into(), model.into()]);
            }
            "agy"
        }
        Agent::Shell => {
            session_id = None;
            args.push("/d".into());
            if let Some(command) = &tab.command {
                args.extend(["/c".into(), format!("%{COMMAND_ENV}%")]);
                env.push((COMMAND_ENV.to_owned(), command.clone()));
            }
            "cmd"
        }
    };
    Ok(Started {
        launch: Launch {
            program: program.into(),
            args,
            folder: tab.folder.clone(),
            env,
        },
        session_id,
    })
}

/// Whether `folder` is in a three.js project: its `package.json`, or one above
/// it in the same repository, lists `three` as a dependency. Folders below it
/// are not searched.
pub fn uses_three(folder: &Path) -> bool {
    for dir in folder.ancestors() {
        if lists_three(&dir.join("package.json")) {
            return true;
        }
        // The repository's root: what is above it belongs to something else.
        if dir.join(".git").exists() {
            break;
        }
    }
    false
}

fn lists_three(file: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(file) else {
        return false;
    };
    // Some Windows editors start the file with a byte order mark.
    let Ok(package) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else {
        return false;
    };
    [
        "dependencies",
        "devDependencies",
        "peerDependencies",
        "optionalDependencies",
    ]
    .iter()
    .any(|table| package[*table].get("three").is_some())
}

/// `deck-hook.exe` beside the running app.
pub fn hook_exe() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.join(HOOK_EXE))
}

fn check_name(name: &str) -> io::Result<()> {
    let plain = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-:/[]".contains(c));
    if plain {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("not a plain name: {name:?}"),
        ))
    }
}

/// A TOML string for a `-c key=value` override: a literal string where it can
/// be (Windows paths keep their backslashes), else a basic one.
fn toml_string(text: &str) -> String {
    if !text.contains('\'') && !text.chars().any(char::is_control) {
        return format!("'{text}'");
    }
    let mut quoted = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            c if c.is_control() => quoted.push_str(&format!("\\u{:04X}", c as u32)),
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

// ---------------------------------------------------------------- session ids

/// Where the agents keep their sessions.
#[derive(Clone, Debug)]
pub struct AgentHomes {
    /// `~/.claude/projects`
    pub claude_projects: PathBuf,
    /// `~/.codex/sessions`
    pub codex_sessions: PathBuf,
    /// `~/.gemini/antigravity-cli/cache/last_conversations.json`
    pub antigravity_last: PathBuf,
    /// `~/.gemini/antigravity-cli/history.jsonl`, a line per prompt.
    pub antigravity_history: PathBuf,
    /// `~/.gemini/antigravity-cli/conversations`, a `<id>.db` each.
    pub antigravity_conversations: PathBuf,
    /// `~/.gemini/antigravity-cli/brain`, a `<id>/.system_generated/logs/transcript.jsonl` each.
    pub antigravity_brain: PathBuf,
}

impl AgentHomes {
    pub fn in_home(home: &Path) -> AgentHomes {
        let antigravity = home.join(".gemini").join("antigravity-cli");
        AgentHomes {
            claude_projects: home.join(".claude").join("projects"),
            codex_sessions: home.join(".codex").join("sessions"),
            antigravity_last: antigravity.join("cache").join("last_conversations.json"),
            antigravity_history: antigravity.join("history.jsonl"),
            antigravity_conversations: antigravity.join("conversations"),
            antigravity_brain: antigravity.join("brain"),
        }
    }

    pub fn of_user() -> Option<AgentHomes> {
        std::env::var_os("USERPROFILE").map(|home| AgentHomes::in_home(Path::new(&home)))
    }
}

/// How two paths are compared: without case, with `\`, and without a trailing
/// separator or a `\\?\` prefix.
fn path_key(path: &str) -> String {
    let path = path.strip_prefix(r"\\?\").unwrap_or(path);
    path.replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

/// Claude Code's folder under `projects` for a working folder: every character
/// other than an ASCII letter or digit becomes `-`.
pub fn claude_project_dir(folder: &Path) -> String {
    let folder = folder.display().to_string();
    let folder = folder
        .strip_prefix(r"\\?\")
        .unwrap_or(&folder)
        .trim_end_matches(['\\', '/']);
    folder
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

/// Claude Code's transcript file for session `id` started in `folder`, if present.
pub fn claude_transcript_file(projects: &Path, folder: &Path, id: &str) -> Option<PathBuf> {
    if check_name(id).is_err() || id.contains('/') {
        return None;
    }
    let file = format!("{id}.jsonl");
    let direct = projects.join(claude_project_dir(folder)).join(&file);
    if direct.is_file() {
        return Some(direct);
    }
    std::fs::read_dir(projects)
        .ok()?
        .flatten()
        .map(|entry| entry.path().join(&file))
        .find(|path| path.is_file())
}

/// Whether Claude Code has a transcript for session `id` started in `folder`:
/// `projects/<folder>/<id>.jsonl`. As a fallback, because Claude Code shortens
/// very long folder names, any `projects/*/<id>.jsonl` (ids are UUIDs).
pub fn claude_has_conversation(projects: &Path, folder: &Path, id: &str) -> bool {
    claude_transcript_file(projects, folder, id).is_some()
}

/// Codex's rollout JSONL file for session `id`, if present. A file once found
/// is remembered for as long as it exists: Codex never renames one.
pub fn codex_transcript_file(sessions: &Path, id: &str) -> Option<PathBuf> {
    type Found = Mutex<HashMap<(PathBuf, String), PathBuf>>;
    static FOUND: OnceLock<Found> = OnceLock::new();
    if check_name(id).is_err() || id.contains('/') {
        return None;
    }
    let found = FOUND.get_or_init(Found::default);
    let key = (sessions.to_owned(), id.to_owned());
    let remembered = found.lock().ok().and_then(|found| found.get(&key).cloned());
    if let Some(file) = remembered.filter(|file| file.is_file()) {
        return Some(file);
    }
    let file = find_codex_transcript(sessions, id)?;
    if let Ok(mut found) = found.lock() {
        found.insert(key, file.clone());
    }
    Some(file)
}

fn find_codex_transcript(sessions: &Path, id: &str) -> Option<PathBuf> {
    // Codex names rollout files `rollout-<timestamp>-<id>.jsonl`, so the day
    // folders are searched by name, newest first, before any file is read.
    let ending = format!("-{id}.jsonl");
    let newest_first = |dir: &Path| {
        let mut dirs = numbered_dirs(dir);
        dirs.sort_by_key(|(number, _)| std::cmp::Reverse(*number));
        dirs.into_iter().map(|(_, dir)| dir)
    };
    for year in newest_first(sessions) {
        for month in newest_first(&year) {
            for day in newest_first(&month) {
                let Ok(files) = std::fs::read_dir(&day) else {
                    continue;
                };
                let named = files.flatten().map(|entry| entry.path()).find(|file| {
                    file.file_name()
                        .and_then(OsStr::to_str)
                        .is_some_and(|name| name.starts_with("rollout-") && name.ends_with(&ending))
                });
                if named.is_some() {
                    return named;
                }
            }
        }
    }
    // A file named some other way: by its first line, newest first.
    let mut files: Vec<(u64, PathBuf)> = rollout_files(sessions, 0)
        .into_iter()
        .map(|file| (modified(&file), file))
        .collect();
    files.sort_by_key(|(written, _)| std::cmp::Reverse(*written));
    files.into_iter().find_map(|(_, file)| {
        let session = read_codex_session(&file)?;
        (session.id == id).then_some(file)
    })
}

/// Antigravity's compact transcript JSONL file for conversation `id`, if present.
pub fn antigravity_transcript_file(brain: &Path, id: &str) -> Option<PathBuf> {
    if check_name(id).is_err() || id.contains('/') {
        return None;
    }
    let file = brain
        .join(id)
        .join(".system_generated")
        .join("logs")
        .join("transcript.jsonl");
    file.is_file().then_some(file)
}

/// A Codex session, from the first line of its `rollout-*.jsonl` file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodexSession {
    pub id: String,
    /// When the session started, in milliseconds since 1970 (UTC).
    pub started: u64,
    pub folder: String,
    pub file: PathBuf,
}

/// The Codex session a tab started: the session in `folder` that started
/// first at or after `tab_started` (milliseconds since 1970, UTC), leaving out
/// the ids in `claimed`, which other tabs have.
///
/// The first rather than the newest: Codex starts its session as it starts,
/// so of two tabs in one folder, the one started earlier has the earlier
/// session, whichever of them asks first. A session started later in the same
/// tab (`/new`) is reported by Codex's notice, not found here.
pub fn codex_session_for(
    sessions: &Path,
    folder: &Path,
    tab_started: u64,
    claimed: &[&str],
) -> Option<CodexSession> {
    let folder = path_key(&folder.display().to_string());
    codex_sessions_since(sessions, tab_started)
        .into_iter()
        .filter(|session| session.started >= tab_started)
        .filter(|session| path_key(&session.folder) == folder)
        .filter(|session| !claimed.contains(&session.id.as_str()))
        .min_by_key(|session| session.started)
}

/// The sessions in `sessions/YYYY/MM/DD/rollout-*.jsonl`, skipping day folders
/// from before the day before `since` (the folders are named by local date).
pub fn codex_sessions_since(sessions: &Path, since: u64) -> Vec<CodexSession> {
    let first_day = (since / DAY_MS).saturating_sub(1);
    rollout_files(sessions, first_day)
        .iter()
        .filter_map(|file| read_codex_session(file))
        .collect()
}

/// The rollout files in the day folders from `first_day` (days since 1970) on.
fn rollout_files(sessions: &Path, first_day: u64) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for (year, year_dir) in numbered_dirs(sessions) {
        for (month, month_dir) in numbered_dirs(&year_dir) {
            for (day, day_dir) in numbered_dirs(&month_dir) {
                if days_from_civil(year, month, day).is_none_or(|days| days < first_day) {
                    continue;
                }
                let Ok(files) = std::fs::read_dir(&day_dir) else {
                    continue;
                };
                for file in files.flatten().map(|entry| entry.path()) {
                    let name = file
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or("");
                    if name.starts_with("rollout-") && name.ends_with(".jsonl") {
                        found.push(file);
                    }
                }
            }
        }
    }
    found
}

/// The first line of a rollout file: `{"type": "session_meta", "payload": {"id",
/// "timestamp", "cwd", ...}}`.
fn read_codex_session(file: &Path) -> Option<CodexSession> {
    // The first line carries the base instructions, tens of KB.
    let mut reader = BufReader::new(File::open(file).ok()?.take(4 << 20));
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let first: serde_json::Value = serde_json::from_str(&line).ok()?;
    if first.get("type")?.as_str()? != "session_meta" {
        return None;
    }
    let payload = first.get("payload")?;
    // A helper that Codex started itself is no conversation of the user's.
    if payload.get("thread_source").and_then(Value::as_str) == Some("subagent") {
        return None;
    }
    let id = payload
        .get("id")
        .or_else(|| payload.get("session_id"))?
        .as_str()?;
    check_name(id).ok()?;
    Some(CodexSession {
        id: id.to_owned(),
        started: parse_utc_millis(payload.get("timestamp")?.as_str()?)?,
        folder: payload.get("cwd")?.as_str()?.to_owned(),
        file: file.to_owned(),
    })
}

/// The Antigravity conversation for `folder` in `last_conversations.json`
/// (folder â†’ conversation id), unless another tab has `claimed` it.
pub fn antigravity_conversation(last: &Path, folder: &Path, claimed: &[&str]) -> Option<String> {
    let map: serde_json::Map<String, serde_json::Value> =
        serde_json::from_slice(&std::fs::read(last).ok()?).ok()?;
    let folder = path_key(&folder.display().to_string());
    let id = map
        .iter()
        .find(|(key, _)| path_key(key) == folder)?
        .1
        .as_str()?;
    (check_name(id).is_ok() && !claimed.contains(&id)).then(|| id.to_owned())
}

// ---------------------------------------------------------------- last conversation

/// The conversation the picker offers to resume.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conversation {
    pub id: String,
    /// Seconds since 1970; 0 if unknown.
    pub last_used: u64,
}

/// The conversation `agent` last used in `folder`, as its own files tell it.
pub fn latest_conversation(
    homes: &AgentHomes,
    agent: Agent,
    folder: &Path,
) -> Option<Conversation> {
    match agent {
        Agent::Claude => latest_claude(&homes.claude_projects, folder),
        Agent::Codex => latest_codex(&homes.codex_sessions, folder),
        Agent::Antigravity => latest_antigravity(homes, folder),
        Agent::Shell => None,
    }
}

/// The newest transcript in Claude Code's folder for `folder`.
fn latest_claude(projects: &Path, folder: &Path) -> Option<Conversation> {
    std::fs::read_dir(projects.join(claude_project_dir(folder)))
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|file| file.extension().is_some_and(|kind| kind == "jsonl") && file.is_file())
        .filter_map(|file| {
            let id = file.file_stem()?.to_str()?;
            check_name(id).ok()?;
            Some(Conversation {
                id: id.to_owned(),
                last_used: modified(&file),
            })
        })
        .max_by_key(|conversation| conversation.last_used)
}

/// The Codex session in `folder` written to last. Files are read newest first,
/// only until one is of this folder.
fn latest_codex(sessions: &Path, folder: &Path) -> Option<Conversation> {
    let folder = path_key(&folder.display().to_string());
    let mut files: Vec<(u64, PathBuf)> = rollout_files(sessions, 0)
        .into_iter()
        .map(|file| (modified(&file), file))
        .collect();
    files.sort_by_key(|(written, _)| std::cmp::Reverse(*written));
    files.into_iter().find_map(|(last_used, file)| {
        let session = read_codex_session(&file)?;
        (path_key(&session.folder) == folder).then_some(Conversation {
            id: session.id,
            last_used,
        })
    })
}

/// Antigravity's conversation for `folder`, used when the folder's latest prompt
/// was given, or else when the conversation's file was written.
fn latest_antigravity(homes: &AgentHomes, folder: &Path) -> Option<Conversation> {
    let id = antigravity_conversation(&homes.antigravity_last, folder, &[])?;
    let key = path_key(&folder.display().to_string());
    let prompted = File::open(&homes.antigravity_history)
        .ok()
        .and_then(|history| {
            BufReader::new(history)
                .split(b'\n')
                .map_while(Result::ok)
                .filter_map(|line| serde_json::from_slice::<Value>(&line).ok())
                .filter(|line| {
                    line.get("workspace")
                        .and_then(Value::as_str)
                        .is_some_and(|workspace| path_key(workspace) == key)
                })
                .filter_map(|line| Some(line.get("timestamp")?.as_u64()? / 1000))
                .max()
        });
    let last_used = prompted.unwrap_or_else(|| {
        ["db", "db-wal"]
            .map(|kind| modified(&homes.antigravity_conversations.join(format!("{id}.{kind}"))))
            .into_iter()
            .max()
            .unwrap_or(0)
    });
    Some(Conversation { id, last_used })
}

/// When a file was last written, in seconds since 1970; 0 if unknown.
fn modified(file: &Path) -> u64 {
    std::fs::metadata(file)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_secs())
}

/// The conversation the picker offers to resume for `agent` in `folder`. It
/// reads the disk, so it runs off the main thread.
#[tauri::command(async)]
pub fn last_conversation(agent: Agent, folder: PathBuf) -> Option<Conversation> {
    latest_conversation(&AgentHomes::of_user()?, agent, &folder)
}

// ---------------------------------------------------------------- programs

/// The agents, in the order the app lists them.
pub const AGENTS: [Agent; 3] = [Agent::Claude, Agent::Codex, Agent::Antigravity];

/// The name of an agent's CLI on the `PATH`; `None` for a shell tab.
pub fn program_name(agent: Agent) -> Option<&'static str> {
    match agent {
        Agent::Claude => Some("claude"),
        Agent::Codex => Some("codex"),
        Agent::Antigravity => Some("agy"),
        Agent::Shell => None,
    }
}

/// The file the `PATH` gives for a program such as `codex`, if it is installed.
pub fn find_program(name: &str) -> Option<PathBuf> {
    find_in(&std::env::var_os("PATH")?, name)
}

/// The first folder of `path` with a program of this name wins. Files without
/// an extension are passed over: npm puts a Unix script beside its `.cmd`.
fn find_in(path: &OsStr, name: &str) -> Option<PathBuf> {
    std::env::split_paths(path)
        .filter(|dir| !dir.as_os_str().is_empty())
        .flat_map(|dir| ["com", "exe", "bat", "cmd"].map(|kind| dir.join(format!("{name}.{kind}"))))
        .find(|file| file.is_file())
}

// ---------------------------------------------------------------- models

const CLAUDE_MODELS: [&str; 4] = ["fable", "opus", "sonnet", "haiku"];
const CLAUDE_EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
/// For a Codex model whose list of efforts is empty.
const CODEX_EFFORTS: [&str; 4] = ["low", "medium", "high", "xhigh"];

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelChoice {
    /// What the command line takes.
    pub id: String,
    /// What the picker shows.
    pub name: String,
    /// The efforts it takes; empty where there is no effort to pick.
    pub efforts: Vec<String>,
}

/// An agent's choices besides "the CLI's default".
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelList {
    /// What the CLI's own settings pick, if they say.
    pub default_model: Option<String>,
    /// What the CLI's own settings pick for effort, if they say.
    pub default_effort: Option<String>,
    /// The efforts offered while the model is left to the CLI.
    pub default_efforts: Vec<String>,
    pub models: Vec<ModelChoice>,
}

/// The models and efforts of `agent`, with `home` as the user's folder.
/// Antigravity's models come from `agy models`, so they are passed in.
pub fn model_list(home: &Path, agent: Agent, antigravity: &[ModelChoice]) -> ModelList {
    let default_model = default_model(home, agent);
    let default_effort = default_effort(home, agent, default_model.as_deref());
    let (default_efforts, models) = match agent {
        Agent::Claude => {
            let efforts: Vec<String> = CLAUDE_EFFORTS.map(String::from).into();
            let models = CLAUDE_MODELS.map(|id| ModelChoice {
                id: id.into(),
                name: id.into(),
                efforts: efforts.clone(),
            });
            (efforts, models.into())
        }
        Agent::Codex => {
            let models = codex_models(home);
            let default = default_model.as_deref().unwrap_or("");
            let efforts = models
                .iter()
                .find(|model| model.id.eq_ignore_ascii_case(default))
                .map(|model| model.efforts.clone())
                .unwrap_or_default();
            (efforts, models)
        }
        Agent::Antigravity => (Vec::new(), antigravity.to_vec()),
        Agent::Shell => (Vec::new(), Vec::new()),
    };
    ModelList {
        default_model,
        default_effort,
        default_efforts,
        models,
    }
}

/// The effort level the agent's own settings pick.
pub fn default_effort(home: &Path, agent: Agent, default_model: Option<&str>) -> Option<String> {
    let effort = match agent {
        Agent::Claude => {
            let settings = read_json(&home.join(".claude").join("settings.json"))?;
            settings
                .get("effortLevel")
                .and_then(Value::as_str)
                .or_else(|| {
                    let model = default_model?;
                    settings
                        .get("modelSettings")?
                        .get(model)?
                        .get("effortLevel")?
                        .as_str()
                })
                .map(str::to_owned)
        }
        Agent::Codex => codex_config_string(
            &std::fs::read_to_string(home.join(".codex").join("config.toml")).ok()?,
            "model_reasoning_effort",
        ),
        Agent::Antigravity | Agent::Shell => None,
    };
    effort.filter(|effort| !effort.is_empty())
}

/// The model the agent's own settings pick.
pub fn default_model(home: &Path, agent: Agent) -> Option<String> {
    let json_model = |file: PathBuf| {
        let settings = read_json(&file)?;
        Some(settings.get("model")?.as_str()?.to_owned())
    };
    let model = match agent {
        Agent::Claude => json_model(home.join(".claude").join("settings.json")),
        Agent::Codex => codex_config_model(
            &std::fs::read_to_string(home.join(".codex").join("config.toml")).ok()?,
        ),
        Agent::Antigravity => json_model(
            home.join(".gemini")
                .join("antigravity-cli")
                .join("settings.json"),
        ),
        Agent::Shell => None,
    };
    model.filter(|model| !model.is_empty())
}

/// The `model = "..."` line above the first table of Codex's `config.toml`.
fn codex_config_model(config: &str) -> Option<String> {
    codex_config_string(config, "model")
}

/// A top-level `key = "..."` line above the first table of Codex's `config.toml`.
fn codex_config_string(config: &str, key: &str) -> Option<String> {
    config
        .lines()
        .map(str::trim_start)
        .take_while(|line| !line.starts_with('['))
        .filter_map(|line| {
            let value = line.strip_prefix(key)?.trim_start().strip_prefix('=')?;
            let (parsed, _) = value.trim_start().strip_prefix('"')?.split_once('"')?;
            Some(parsed.to_owned())
        })
        .last()
}

/// The models Codex lists, from its `models_cache.json`.
fn codex_models(home: &Path) -> Vec<ModelChoice> {
    let Some(cache) = read_json(&home.join(".codex").join("models_cache.json")) else {
        return Vec::new();
    };
    let Some(models) = cache.get("models").and_then(Value::as_array) else {
        return Vec::new();
    };
    models
        .iter()
        .filter(|model| {
            model
                .get("visibility")
                .and_then(Value::as_str)
                .is_some_and(|v| v.eq_ignore_ascii_case("list"))
        })
        .filter_map(|model| {
            let slug = model
                .get("slug")?
                .as_str()
                .filter(|slug| is_listable(slug))?;
            // Each level is `{"effort": "low", ...}`, or just `"low"`. As in
            // the launcher, a model without the list offers no effort, and one
            // with an empty list offers the usual ones.
            let levels: Vec<&str> = match model
                .get("supported_reasoning_levels")
                .and_then(Value::as_array)
            {
                Some(levels) if levels.is_empty() => CODEX_EFFORTS.into(),
                levels => levels
                    .into_iter()
                    .flatten()
                    .filter_map(|level| level.get("effort").unwrap_or(level).as_str())
                    .collect(),
            };
            Some(ModelChoice {
                id: slug.into(),
                name: slug.into(),
                efforts: levels
                    .into_iter()
                    .filter(|level| is_listable(level))
                    .map(String::from)
                    .collect(),
            })
        })
        .collect()
}

/// The output of `agy models`: a line per model, its id, a tab and its name.
/// Other lines, such as progress messages, are passed over.
pub fn parse_antigravity_models(output: &str) -> Vec<ModelChoice> {
    output
        .lines()
        .filter_map(|line| {
            let (id, name) = line.split_once('\t')?;
            let name = name.trim_end();
            (is_listable(id) && !name.is_empty()).then(|| ModelChoice {
                id: id.into(),
                name: name.into(),
                efforts: Vec::new(),
            })
        })
        .collect()
}

/// Whether a name read from a CLI's files is plain enough to offer.
fn is_listable(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._:-".contains(c))
}

fn read_json(file: &Path) -> Option<Value> {
    let bytes = std::fs::read(file).ok()?;
    // Some editors put a byte-order mark first.
    serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes)).ok()
}

/// What the picker offers for one agent.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentOptions {
    pub agent: Agent,
    pub installed: bool,
    pub models: ModelList,
}

/// Each agent, whether it is installed, and its models and efforts.
#[tauri::command]
pub fn agent_options(usage: tauri::State<'_, Usage>) -> Vec<AgentOptions> {
    let home = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_default();
    let antigravity = usage.antigravity_models();
    AGENTS
        .map(|agent| AgentOptions {
            agent,
            installed: program_name(agent).and_then(find_program).is_some(),
            models: model_list(&home, agent, &antigravity),
        })
        .into()
}

// ---------------------------------------------------------------- dates

const DAY_MS: u64 = 86_400_000;

/// Subfolders named by a number, such as `2026` or `07`.
fn numbered_dirs(dir: &Path) -> Vec<(u32, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|entry| Some((entry.file_name().to_str()?.parse().ok()?, entry.path())))
        .collect()
}

/// Days since 1970-01-01 of a date, or `None` before 1970 or if not a date.
pub(crate) fn days_from_civil(year: u32, month: u32, day: u32) -> Option<u64> {
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || year < 1970 {
        return None;
    }
    // Howard Hinnant's days_from_civil, with March as the first month.
    let (year, month) = if month <= 2 {
        (year - 1, month + 9)
    } else {
        (year, month - 3)
    };
    let era = year / 400;
    let year_of_era = year - era * 400;
    let day_of_year = (153 * month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    Some(u64::from(era) * 146_097 + u64::from(day_of_era) - 719_468)
}

/// Milliseconds since 1970 of a UTC time such as `2026-11-26T06:04:19.170Z`.
pub(crate) fn parse_utc_millis(text: &str) -> Option<u64> {
    let text = text
        .strip_suffix('Z')
        .or_else(|| text.strip_suffix("+00:00"))?;
    let (date, time) = text.split_once('T')?;
    let mut date = date.split('-').map(str::parse::<u32>);
    let (year, month, day) = (date.next()?.ok()?, date.next()?.ok()?, date.next()?.ok()?);
    let (clock, fraction) = time.split_once('.').unwrap_or((time, ""));
    let mut clock = clock.split(':').map(str::parse::<u64>);
    let (hour, minute, second) = (
        clock.next()?.ok()?,
        clock.next()?.ok()?,
        clock.next()?.ok()?,
    );
    if hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let millis: u64 = format!("{fraction:0<3}").get(..3)?.parse().ok()?;
    let days = days_from_civil(year, month, day)?;
    Some(((days * 24 + hour) * 60 + minute) * 60_000 + second * 1000 + millis)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The launcher's own results on the files in the fixture home.
    #[test]
    fn models_and_efforts_match_the_launcher() {
        let expected: Value =
            serde_json::from_str(include_str!("../tests/fixtures/launcher/expected.json"))
                .expect("fixture JSON");
        let expected = &expected["models"];
        let home = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/launcher/home");
        let antigravity = parse_antigravity_models(include_str!(
            "../tests/fixtures/usage/antigravity-models.txt"
        ));
        let list = |agent| model_list(&home, agent, &antigravity);
        let ids = |list: &ModelList| -> Value {
            list.models.iter().map(|model| model.id.clone()).collect()
        };

        let claude = list(Agent::Claude);
        assert_eq!(ids(&claude), expected["claude"]);
        for model in &claude.models {
            assert_eq!(
                Value::from(model.efforts.clone()),
                expected["claudeEfforts"]
            );
        }
        assert_eq!(
            Value::from(claude.default_efforts),
            expected["claudeEfforts"]
        );

        let codex = list(Agent::Codex);
        assert_eq!(ids(&codex), expected["codex"]);
        for (model, efforts) in expected["codexEfforts"].as_object().expect("efforts") {
            let got = match codex.models.iter().find(|listed| &listed.id == model) {
                Some(listed) => listed.efforts.clone(),
                None if model == "default" => codex.default_efforts.clone(),
                // The launcher offers no effort for a model it does not list.
                None => Vec::new(),
            };
            assert_eq!(&Value::from(got), efforts, "{model}");
        }

        let agy = list(Agent::Antigravity);
        let named: Value = agy
            .models
            .iter()
            .map(|model| serde_json::json!({"id": model.id, "name": model.name}))
            .collect();
        assert_eq!(named, expected["antigravity"]);
        assert!(agy.default_efforts.is_empty());
        assert!(agy.models.iter().all(|model| model.efforts.is_empty()));

        for (agent, key) in AGENTS.into_iter().zip(["claude", "codex", "antigravity"]) {
            assert_eq!(
                list(agent).default_model.as_deref(),
                expected["defaults"][key].as_str()
            );
        }
    }

    #[test]
    fn a_missing_home_offers_only_what_is_built_in() {
        let temp = TempDir::new("no-home");
        let claude = model_list(&temp.0, Agent::Claude, &[]);
        assert_eq!((claude.default_model, claude.models.len()), (None, 4));
        assert_eq!(model_list(&temp.0, Agent::Codex, &[]), ModelList::default());
    }

    #[test]
    fn programs_are_found_along_the_path() {
        let temp = TempDir::new("path");
        let (first, second) = (temp.0.join("first"), temp.0.join("second"));
        for (dir, files) in [
            (&first, ["tool", "other.cmd"]),
            (&second, ["tool.cmd", "other.exe"]),
        ] {
            std::fs::create_dir_all(dir).expect("folder");
            for file in files {
                std::fs::write(dir.join(file), "").expect("file");
            }
        }
        let path = std::env::join_paths([&first, &second]).expect("PATH");
        // The file without an extension is a Unix script.
        assert_eq!(find_in(&path, "tool"), Some(second.join("tool.cmd")));
        assert_eq!(find_in(&path, "other"), Some(first.join("other.cmd")));
        assert_eq!(find_in(&path, "absent"), None);
    }

    /// A temporary folder, removed when dropped.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> TempDir {
            let unique = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos();
            let dir = std::env::temp_dir()
                .join(format!("agent-deck-{name}-{}-{unique}", std::process::id()));
            std::fs::create_dir_all(&dir).expect("temp dir");
            TempDir(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn three_js_projects_are_known_by_their_package_json() {
        let temp = TempDir::new("three");
        let write = |path: &str, text: &str| {
            let file = temp.0.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).expect("folder");
            std::fs::write(file, text).expect("write");
        };
        let uses = |path: &str| uses_three(&temp.0.join(path));

        write(
            "game/package.json",
            r#"{"dependencies":{"three":"^0.180.0"}}"#,
        );
        write("game/src/scenes/main.js", "");
        write(
            "dev/package.json",
            "\u{feff}{\"devDependencies\":{\"three\":\"*\"}}",
        );
        // Names that only resemble it, and `three` outside the dependencies.
        write(
            "web/package.json",
            r#"{"name":"three","dependencies":{"three-stdlib":"1","svelte":"5"}}"#,
        );
        write("broken/package.json", "{");
        // A repository inside a three.js project is a project of its own.
        write("game/vendor/tool/.git/HEAD", "");

        assert!(uses("game"));
        assert!(uses("game/src/scenes"));
        assert!(uses("dev"));
        assert!(!uses("web"));
        assert!(!uses("broken"));
        assert!(!uses("game/vendor/tool"));
        assert!(!uses("missing"));
    }

    const FOLDER: &str = r"C:\Users\justi\Documents\Git\graphql-react\js-fps";

    fn tab(agent: Agent) -> Tab {
        Tab {
            id: "tab-7".into(),
            group: "g".into(),
            agent,
            folder: PathBuf::from(FOLDER),
            title: "t".into(),
            model: None,
            effort: None,
            command: None,
            session_id: None,
            restore: true,
            sleeping: false,
            pinned: false,
            process: None,
        }
    }

    fn started(tab: &Tab, session: SessionStart) -> Started {
        let flags = AgentFlags::default();
        let context = LaunchContext {
            flags: &flags,
            hook: Path::new(r"C:\Program Files\agent-deck\deck-hook.exe"),
            claude_settings: Path::new(
                r"C:\Users\justi\AppData\Roaming\agent-deck\run\claude-hooks.json",
            ),
        };
        launch(tab, &session, &context).expect("launch")
    }

    fn resume(id: &str) -> SessionStart {
        SessionStart::Resume(id.into())
    }

    fn words(line: &str) -> Vec<String> {
        line.split(' ').map(str::to_owned).collect()
    }

    const SETTINGS: &str = r"C:\Users\justi\AppData\Roaming\agent-deck\run\claude-hooks.json";
    const NOTIFY: &str = r"notify=['C:\Program Files\agent-deck\deck-hook.exe','codex','tab-7']";

    #[test]
    fn claude_fresh_gets_a_new_session_id_and_the_hooks_file() {
        let mut claude = tab(Agent::Claude);
        claude.model = Some("opus".into());
        claude.effort = Some("high".into());
        let first = started(&claude, SessionStart::Fresh);
        let id = first.session_id.clone().expect("an id at once");
        assert!(uuid::Uuid::parse_str(&id).is_ok(), "{id}");
        assert_eq!(first.launch.program, "claude");
        let mut expected = words("--session-id");
        expected.push(id);
        expected.extend(words(
            "--permission-mode auto --model opus --effort high --settings",
        ));
        expected.push(SETTINGS.into());
        assert_eq!(first.launch.args, expected);
        assert_eq!(first.launch.folder, PathBuf::from(FOLDER));
        assert!(first.launch.env.is_empty());
        // Each fresh start is a new conversation.
        assert_ne!(
            started(&claude, SessionStart::Fresh).session_id,
            first.session_id
        );
    }

    #[test]
    fn claude_resume_uses_the_saved_id() {
        let id = "0b7e3c52-5d1e-4b3f-9a39-3f2d7c1c9e10";
        let claude = started(&tab(Agent::Claude), resume(id));
        assert_eq!(claude.session_id.as_deref(), Some(id));
        let mut expected = vec!["--resume".to_owned(), id.into()];
        expected.extend(words("--permission-mode auto --settings"));
        expected.push(SETTINGS.into());
        assert_eq!(claude.launch.args, expected);
    }

    #[test]
    fn codex_fresh_and_resume() {
        let mut codex = tab(Agent::Codex);
        codex.model = Some("gpt-6-codex".into());
        codex.effort = Some("xhigh".into());
        let fresh = started(&codex, SessionStart::Fresh);
        assert_eq!(fresh.launch.program, "codex");
        assert_eq!(fresh.session_id, None);
        let mut expected =
            words("--approve-for-me -m gpt-6-codex -c model_reasoning_effort=xhigh -c");
        expected.push(NOTIFY.into());
        assert_eq!(fresh.launch.args, expected);

        let id = "01a21674-6f17-7941-a57b-7f3d58829afd";
        let resumed = started(&tab(Agent::Codex), resume(id));
        assert_eq!(resumed.session_id.as_deref(), Some(id));
        let mut expected = vec!["resume".to_owned(), id.into()];
        expected.extend(words("--approve-for-me -c"));
        expected.push(NOTIFY.into());
        assert_eq!(resumed.launch.args, expected);
    }

    #[test]
    fn antigravity_fresh_and_resume() {
        let mut agy = tab(Agent::Antigravity);
        agy.model = Some("gemini-3.5-pro-high".into());
        // Antigravity's models carry the effort, so an effort is not passed.
        agy.effort = Some("high".into());
        let fresh = started(&agy, SessionStart::Fresh);
        assert_eq!(fresh.launch.program, "agy");
        assert_eq!(fresh.session_id, None);
        assert_eq!(
            fresh.launch.args,
            words("--mode auto --dangerously-skip-permissions --model gemini-3.5-pro-high")
        );

        let id = "1faf0899-bf06-403b-9dd9-92da0d735b12";
        let resumed = started(&tab(Agent::Antigravity), resume(id));
        assert_eq!(resumed.session_id.as_deref(), Some(id));
        assert_eq!(
            resumed.launch.args,
            words(&format!(
                "--conversation {id} --mode auto --dangerously-skip-permissions"
            ))
        );
    }

    #[test]
    fn flags_come_from_settings() {
        let flags = AgentFlags {
            claude: vec![],
            codex: words("--full-auto"),
            antigravity: vec![],
        };
        let context = LaunchContext {
            flags: &flags,
            hook: Path::new(r"C:\h.exe"),
            claude_settings: Path::new(r"C:\s.json"),
        };
        let claude = launch(&tab(Agent::Claude), &SessionStart::Fresh, &context).unwrap();
        assert_eq!(claude.launch.args[2..], words(r"--settings C:\s.json"));
        let codex = launch(&tab(Agent::Codex), &SessionStart::Fresh, &context).unwrap();
        assert_eq!(
            codex.launch.args,
            words(r"--full-auto -c notify=['C:\h.exe','codex','tab-7']")
        );
        let agy = launch(&tab(Agent::Antigravity), &SessionStart::Fresh, &context).unwrap();
        assert!(agy.launch.args.is_empty());
    }

    #[test]
    fn shell_tabs_run_their_action_through_cmd() {
        let mut shell = tab(Agent::Shell);
        shell.command = Some("call npm run dev".into());
        let action = started(&shell, SessionStart::Fresh);
        assert_eq!(action.launch.program, "cmd");
        assert_eq!(action.launch.args, words("/d /c %AGENT_DECK_COMMAND%"));
        assert_eq!(
            action.launch.env,
            [(COMMAND_ENV.to_owned(), "call npm run dev".to_owned())]
        );
        assert_eq!(action.session_id, None);

        // No action: a plain shell.
        let plain = started(&tab(Agent::Shell), SessionStart::Fresh);
        assert_eq!(plain.launch.args, ["/d"]);
        assert!(plain.launch.env.is_empty());
    }

    /// The action reaches cmd whole, with `&&` and quotes, in a real console.
    #[test]
    fn a_shell_action_with_quotes_and_and_runs_as_written() {
        let dir = TempDir::new("shell-action");
        let mut shell = tab(Agent::Shell);
        shell.folder = dir.0.clone();
        shell.command =
            Some(r#"echo "two words" > "out file.txt" && echo done>>"out file.txt""#.into());
        let action = started(&shell, SessionStart::Fresh);
        let (sender, exit) = std::sync::mpsc::channel();
        let _terminal = crate::pty::Terminal::start(
            "t",
            "p",
            &action.launch,
            crate::pty::Size { cols: 80, rows: 25 },
            |_| {},
            move |exit| sender.send(exit).unwrap(),
        )
        .expect("start");
        let exit = exit
            .recv_timeout(std::time::Duration::from_secs(20))
            .expect("exits");
        assert_eq!(exit.code, 0);
        let written = std::fs::read_to_string(dir.0.join("out file.txt")).expect("written");
        // As in a batch file: echo keeps the spaces before `>` and `&&`.
        assert_eq!(written, "\"two words\"  \r\ndone\r\n");
    }

    #[test]
    fn names_that_could_be_more_than_one_argument_are_refused() {
        let flags = AgentFlags::default();
        let context = LaunchContext {
            flags: &flags,
            hook: Path::new("h"),
            claude_settings: Path::new("s"),
        };
        for bad in ["opus --dangerous", "a&b", "", "x\"y"] {
            let mut claude = tab(Agent::Claude);
            claude.model = Some(bad.into());
            assert!(
                launch(&claude, &SessionStart::Fresh, &context).is_err(),
                "{bad:?}"
            );
        }
        assert!(launch(&tab(Agent::Codex), &resume("id; rm"), &context).is_err());
        // Ordinary names pass.
        let mut codex = tab(Agent::Codex);
        codex.model = Some("gpt-6.1-codex-mini".into());
        assert!(launch(&codex, &SessionStart::Fresh, &context).is_ok());
    }

    #[test]
    fn the_helper_and_the_agents_homes_are_found() {
        let hook = hook_exe().expect("beside the test");
        assert!(hook.ends_with(HOOK_EXE));
        let homes = AgentHomes::of_user().expect("USERPROFILE");
        assert!(homes.claude_projects.ends_with(r".claude\projects"));
        assert!(homes.codex_sessions.ends_with(r".codex\sessions"));
        assert!(
            homes
                .antigravity_last
                .ends_with(r"cache\last_conversations.json")
        );
    }

    #[test]
    fn toml_strings_keep_windows_paths() {
        assert_eq!(toml_string(r"C:\a b\c.exe"), r"'C:\a b\c.exe'");
        assert_eq!(toml_string(r"C:\it's\c.exe"), r#""C:\\it's\\c.exe""#);
    }

    // ------------------------------------------------------------ discovery

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn claude_folder_names_match_claude_code() {
        assert_eq!(
            claude_project_dir(Path::new(FOLDER)),
            "C--Users-justi-Documents-Git-graphql-react-js-fps"
        );
        assert_eq!(claude_project_dir(Path::new(r"C:\a\b\")), "C--a-b");
    }

    #[test]
    fn claude_resume_needs_the_transcript() {
        let home = TempDir::new("claude-home");
        let homes = AgentHomes::in_home(&home.0);
        let id = "0b7e3c52-5d1e-4b3f-9a39-3f2d7c1c9e10";
        let folder = Path::new(FOLDER);
        // Started with this id but never prompted: no transcript.
        assert!(!claude_has_conversation(&homes.claude_projects, folder, id));
        write(
            &homes
                .claude_projects
                .join("C--Users-justi-Documents-Git-graphql-react-js-fps")
                .join(format!("{id}.jsonl")),
            "{\"type\":\"user\"}\n",
        );
        assert!(claude_has_conversation(&homes.claude_projects, folder, id));
        // Another id in the same folder is not this conversation.
        assert!(!claude_has_conversation(
            &homes.claude_projects,
            folder,
            "11111111-2222-3333-4444-555555555555"
        ));
        // A shortened folder name is found by the id alone.
        let other = "22222222-2222-3333-4444-555555555555";
        write(
            &homes
                .claude_projects
                .join("C--very-long-name-cut-1a2b3c")
                .join(format!("{other}.jsonl")),
            "{}\n",
        );
        assert!(claude_has_conversation(
            &homes.claude_projects,
            folder,
            other
        ));
        // An id that is not a plain name never reaches the disk.
        assert!(!claude_has_conversation(
            &homes.claude_projects,
            folder,
            r"..\..\x"
        ));
    }

    /// A rollout file as Codex writes it, under the local day folder.
    fn codex_session(sessions: &Path, day: &str, id: &str, started: &str, cwd: &str) {
        let first = serde_json::json!({
            "timestamp": "2026-11-26T06:05:04.408Z",
            "ordinal": 0,
            "type": "session_meta",
            "payload": {
                "session_id": id,
                "id": id,
                "timestamp": started,
                "cwd": cwd,
                "originator": "codex-tui",
                "base_instructions": { "text": "x".repeat(30_000) },
            },
        });
        let name = format!("rollout-{}-{id}.jsonl", day.replace('/', "-"));
        let text = format!("{first}\n{{\"type\":\"turn_context\"}}\n");
        write(&sessions.join(day).join(name), &text);
    }

    #[test]
    fn codex_transcripts_are_found_by_name_then_by_first_line_and_remembered() {
        let home = TempDir::new("codex-transcripts");
        let sessions = AgentHomes::in_home(&home.0).codex_sessions;
        let started = "2026-11-20T06:00:00.000Z";
        // Found by name in an older day folder, past newer folders and files.
        codex_session(&sessions, "2026/11/20", "old-id", started, FOLDER);
        codex_session(&sessions, "2026/11/27", "new-id", started, FOLDER);
        codex_session(&sessions, "2026/12/01", "newer-id", started, FOLDER);
        let old = sessions.join(r"2026\11\20\rollout-2026-11-20-old-id.jsonl");
        assert_eq!(
            codex_transcript_file(&sessions, "old-id"),
            Some(old.clone())
        );
        // No file of that session, by name or first line.
        assert_eq!(codex_transcript_file(&sessions, "missing-id"), None);

        // Once found it is remembered, until the file goes away.
        std::fs::remove_file(&old).expect("remove");
        assert_eq!(codex_transcript_file(&sessions, "old-id"), None);
        codex_session(&sessions, "2026/11/21", "old-id", started, FOLDER);
        let moved = sessions.join(r"2026\11\21\rollout-2026-11-21-old-id.jsonl");
        assert_eq!(codex_transcript_file(&sessions, "old-id"), Some(moved));

        // A file whose name lacks the id is found by its first line.
        let renamed = sessions.join(r"2026\11\27\rollout-2026-11-27-renamed.jsonl");
        std::fs::rename(
            sessions.join(r"2026\11\27\rollout-2026-11-27-new-id.jsonl"),
            &renamed,
        )
        .expect("rename");
        assert_eq!(codex_transcript_file(&sessions, "new-id"), Some(renamed));
    }

    fn millis(text: &str) -> u64 {
        parse_utc_millis(text).expect("a time")
    }

    #[test]
    fn two_codex_tabs_in_one_folder_each_find_their_own_session() {
        let home = TempDir::new("codex-home");
        let sessions = AgentHomes::in_home(&home.0).codex_sessions;
        let other_folder = r"C:\Users\justi\Documents\Git\graphql-react\cozy-game";
        // Before either tab, in the same folder.
        codex_session(
            &sessions,
            "2026/11/25",
            "old-session",
            "2026-11-26T01:00:00.000Z",
            FOLDER,
        );
        // Tab A started 06:00, tab B 06:05, both in js-fps.
        codex_session(
            &sessions,
            "2026/11/26",
            "a-session",
            "2026-11-26T06:00:01.250Z",
            FOLDER,
        );
        codex_session(
            &sessions,
            "2026/11/26",
            "b-session",
            "2026-11-26T06:05:00.900Z",
            &FOLDER.to_lowercase(),
        );
        // Another folder, after both.
        codex_session(
            &sessions,
            "2026/11/26",
            "elsewhere",
            "2026-11-26T06:06:00.000Z",
            other_folder,
        );
        // Not a session file.
        write(&sessions.join("2026/11/26/notes.jsonl"), "{}");
        write(
            &sessions.join("2026/11/26/rollout-broken.jsonl"),
            "{\"type\":",
        );
        let folder = Path::new(FOLDER);
        let (a_started, b_started) = (
            millis("2026-11-26T06:00:00.000Z"),
            millis("2026-11-26T06:05:00.000Z"),
        );

        let id = |session: Option<CodexSession>| session.map(|session| session.id);
        // A asks first, then B.
        assert_eq!(
            id(codex_session_for(&sessions, folder, a_started, &[])).as_deref(),
            Some("a-session")
        );
        assert_eq!(
            id(codex_session_for(
                &sessions,
                folder,
                b_started,
                &["a-session"]
            ))
            .as_deref(),
            Some("b-session")
        );
        // B asks first, then A.
        assert_eq!(
            id(codex_session_for(&sessions, folder, b_started, &[])).as_deref(),
            Some("b-session")
        );
        assert_eq!(
            id(codex_session_for(
                &sessions,
                folder,
                a_started,
                &["b-session"]
            ))
            .as_deref(),
            Some("a-session")
        );
        // A session another tab has is never handed out again.
        assert_eq!(
            codex_session_for(&sessions, folder, b_started, &["b-session"]),
            None
        );
        // A third tab started after both has no session yet.
        assert_eq!(
            codex_session_for(&sessions, folder, millis("2026-11-26T06:10:00.000Z"), &[]),
            None
        );
        // The folder written with a trailing slash still matches.
        let slashed = PathBuf::from(format!("{other_folder}\\"));
        assert_eq!(
            id(codex_session_for(&sessions, &slashed, a_started, &[])).as_deref(),
            Some("elsewhere")
        );

        let found = codex_session_for(&sessions, folder, a_started, &[]).unwrap();
        assert_eq!(found.started, millis("2026-11-26T06:00:01.250Z"));
        assert!(
            found
                .file
                .ends_with("2026/11/26/rollout-2026-11-26-a-session.jsonl")
        );
    }

    #[test]
    fn codex_day_folders_long_before_the_tab_are_skipped() {
        let home = TempDir::new("codex-days");
        let sessions = AgentHomes::in_home(&home.0).codex_sessions;
        codex_session(
            &sessions,
            "2026/10/01",
            "october",
            "2026-10-01T10:00:00.000Z",
            FOLDER,
        );
        codex_session(
            &sessions,
            "2026/11/25",
            "yesterday",
            "2026-11-25T23:30:00.000Z",
            FOLDER,
        );
        let ids: Vec<String> = codex_sessions_since(&sessions, millis("2026-11-26T06:00:00.000Z"))
            .into_iter()
            .map(|session| session.id)
            .collect();
        assert_eq!(ids, ["yesterday"]);
    }

    #[test]
    fn antigravity_conversation_by_folder() {
        let home = TempDir::new("agy-home");
        let last = AgentHomes::in_home(&home.0).antigravity_last;
        let folder = Path::new(FOLDER);
        assert_eq!(antigravity_conversation(&last, folder, &[]), None);
        write(
            &last,
            r#"{
  "C:\\Users\\justi\\Documents\\Git\\graphql-react": "bc33a4de-0d40-41d3-a338-3737631be2f7",
  "c:\\users\\justi\\documents\\git\\graphql-react\\js-fps\\": "1faf0899-bf06-403b-9dd9-92da0d735b12"
}"#,
        );
        let id = "1faf0899-bf06-403b-9dd9-92da0d735b12";
        assert_eq!(
            antigravity_conversation(&last, folder, &[]).as_deref(),
            Some(id)
        );
        // A second Antigravity tab in the folder gets nothing (design.md, Risks).
        assert_eq!(antigravity_conversation(&last, folder, &[id]), None);
        assert_eq!(
            antigravity_conversation(&last, Path::new(r"C:\elsewhere"), &[]),
            None
        );
    }

    // ------------------------------------------------------------ live Codex

    /// A one-connection named pipe server; the reply is everything the client
    /// wrote.
    fn pipe_server(name: &str) -> std::sync::mpsc::Receiver<String> {
        use std::os::windows::ffi::OsStrExt;
        use std::os::windows::io::FromRawHandle;
        use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
        use windows_sys::Win32::Storage::FileSystem::PIPE_ACCESS_INBOUND;
        use windows_sys::Win32::System::Pipes::{
            ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE, PIPE_WAIT,
        };
        let wide: Vec<u16> = std::ffi::OsStr::new(name)
            .encode_wide()
            .chain([0])
            .collect();
        // SAFETY: the name is live and nul-terminated; no security attributes.
        let handle = unsafe {
            CreateNamedPipeW(
                wide.as_ptr(),
                PIPE_ACCESS_INBOUND,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                1,
                0,
                64 * 1024,
                0,
                std::ptr::null(),
            )
        };
        assert_ne!(handle, INVALID_HANDLE_VALUE, "create the pipe");
        // SAFETY: a new handle that only this function owns.
        let pipe = unsafe { File::from_raw_handle(handle) };
        let (sender, received) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            use std::os::windows::io::AsRawHandle;
            // Fails with ERROR_PIPE_CONNECTED if the client came first, which is fine.
            // SAFETY: the handle is live; no overlapped I/O.
            unsafe { ConnectNamedPipe(pipe.as_raw_handle(), std::ptr::null_mut()) };
            let mut text = String::new();
            let _ = (&pipe).read_to_string(&mut text);
            let _ = sender.send(text);
        });
        received
    }

    /// `deck-hook.exe` beside this test, built by `cargo build`.
    fn built_hook() -> PathBuf {
        let exe = std::env::current_exe().expect("test exe");
        exe.ancestors()
            .map(|dir| dir.join(HOOK_EXE))
            .find(|hook| hook.is_file())
            .expect("deck-hook.exe; run `cargo build --bin deck-hook` first")
    }

    /// Task 4.5: one real Codex session, in a hidden test terminal, with
    /// `deck-hook` as its notify program. It uses a little Codex quota, so it
    /// runs only when asked for:
    ///
    /// `cargo build --bin deck-hook; cargo test --bin agent-deck real_codex -- --ignored --nocapture`
    ///
    /// It runs in `js-fps`, which Codex already trusts, so no trust prompt
    /// appears and nothing in Codex's config is changed.
    #[test]
    #[ignore = "starts a real Codex session"]
    fn real_codex_notice_carries_the_session_id() {
        let home = PathBuf::from(std::env::var_os("USERPROFILE").expect("USERPROFILE"));
        let folder = home.join(r"Documents\Git\graphql-react\js-fps");
        let pipe = format!(
            r"\\.\pipe\agent-deck-test-{}",
            uuid::Uuid::new_v4().simple()
        );
        let received = pipe_server(&pipe);

        let mut codex = tab(Agent::Codex);
        codex.id = format!("tab-{}", uuid::Uuid::new_v4().simple());
        codex.folder = folder.clone();
        codex.effort = Some("low".into());
        let flags = AgentFlags::default();
        let hook = built_hook();
        let context = LaunchContext {
            flags: &flags,
            hook: &hook,
            claude_settings: Path::new("unused"),
        };
        let mut start = launch(&codex, &SessionStart::Fresh, &context).expect("launch");
        start.launch.args.push(
            "Reply with only the word ok. Do not run commands, read files or change anything."
                .into(),
        );

        let output = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let collected = output.clone();
        let tab_started = u64::try_from(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis(),
        )
        .unwrap();
        let terminal = crate::pty::Terminal::start(
            &codex.id,
            &pipe,
            &start.launch,
            crate::pty::Size {
                cols: 120,
                rows: 40,
            },
            move |bytes| collected.lock().unwrap().extend_from_slice(&bytes),
            |_| {},
        )
        .expect("start codex");

        let line = received.recv_timeout(std::time::Duration::from_secs(240));
        terminal.stop();
        let screen = crate::pty::tests::visible_text(&output.lock().unwrap());
        let line = line.unwrap_or_else(|_| {
            let tail: String = screen
                .chars()
                .rev()
                .take(3000)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            panic!("no notice from Codex; its screen ended with:\n{tail}")
        });
        eprintln!("deck-hook sent: {}", line.trim());
        let event: serde_json::Value = serde_json::from_str(line.trim()).expect("one JSON line");
        assert_eq!(event["tab"], codex.id.as_str());
        assert_eq!(event["agent"], "codex");
        assert_eq!(event["event"], "agent-turn-complete");
        let session_id = event["sessionId"]
            .as_str()
            .expect("the notice carries the session id");

        // The id is the session's own: the same one its rollout file names.
        let sessions = AgentHomes::of_user().unwrap().codex_sessions;
        let found =
            codex_session_for(&sessions, &folder, tab_started, &[]).expect("its rollout file");
        eprintln!("rollout file: {}", found.file.display());
        assert_eq!(found.id, session_id);
    }

    // ------------------------------------------------------------ live Claude

    /// Every file that must not change: the user's settings and everything in
    /// the repo's `.claude` folder.
    fn claude_files(home: &Path, folder: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
        fn add(dir: &Path, files: &mut std::collections::BTreeMap<PathBuf, Vec<u8>>) {
            for path in std::fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
            {
                if path.is_dir() {
                    add(&path, files);
                } else {
                    files.insert(path.clone(), std::fs::read(&path).expect("read"));
                }
            }
        }
        let mut files = std::collections::BTreeMap::new();
        add(&folder.join(".claude"), &mut files);
        let user = home.join(".claude").join("settings.json");
        files.insert(
            user.clone(),
            std::fs::read(&user).expect("the user's settings"),
        );
        files
    }

    /// A real Claude Code session being watched through its hooks.
    struct LiveClaude {
        terminal: crate::pty::Terminal,
        output: std::sync::Arc<std::sync::Mutex<Vec<u8>>>,
        events: std::sync::mpsc::Receiver<crate::hooks::HookEvent>,
        tracker: crate::status::Tracker,
        status: Option<crate::status::Status>,
        started: std::time::Instant,
    }

    impl LiveClaude {
        /// Takes events until `event` arrives, and returns it.
        fn until(&mut self, event: &str) -> crate::hooks::HookEvent {
            let patience = std::time::Duration::from_secs(120);
            loop {
                let Ok(next) = self.events.recv_timeout(patience) else {
                    let screen = crate::pty::tests::visible_text(&self.output.lock().unwrap());
                    let skip = screen.chars().count().saturating_sub(3000);
                    let tail: String = screen.chars().skip(skip).collect();
                    panic!("no {event} from Claude Code; its screen ended with:\n{tail}");
                };
                if let Some(update) = self.tracker.hook(&next) {
                    self.status = Some(update.status);
                }
                eprintln!(
                    "{:6.2} s  {:<18} {:<18} {} -> {:?}",
                    self.started.elapsed().as_secs_f64(),
                    next.event,
                    next.detail.as_deref().unwrap_or(""),
                    next.session_id.as_deref().unwrap_or(""),
                    self.status
                );
                if next.event == event {
                    return next;
                }
            }
        }

        /// Types a line, as a user would: the text, then Enter.
        fn enter(&self, text: &str) {
            let pause = std::time::Duration::from_millis(1500);
            std::thread::sleep(pause);
            self.terminal.write(text.as_bytes()).expect("type");
            std::thread::sleep(pause);
            self.terminal.write(b"\r").expect("enter");
        }
    }

    /// Task 5.3: one real Claude Code session, in a hidden test terminal, with
    /// the hooks file. It uses a little Claude quota, so it runs only when
    /// asked for, from a shell without Claude Code's own environment variables:
    ///
    /// `cargo build --bin deck-hook; cargo test --bin agent-deck real_claude -- --ignored --nocapture`
    ///
    /// It runs in `js-fps`, which Claude Code already trusts. It asks for one
    /// file to be written in a temporary folder, to see the permission prompt.
    #[test]
    #[ignore = "starts a real Claude Code session"]
    fn real_claude_reports_through_the_hooks_and_leaves_settings_alone() {
        use crate::status::Status;

        let home = PathBuf::from(std::env::var_os("USERPROFILE").expect("USERPROFILE"));
        let folder = home.join(r"Documents\Git\graphql-react\js-fps");
        let before = claude_files(&home, &folder);

        let temp = TempDir::new("live-claude");
        let settings = crate::hooks::claude_settings_file(&temp.0, false);
        let hook = built_hook();
        crate::hooks::write_claude_settings(&temp.0, &hook).expect("hooks file");
        let pipe = format!(
            r"\\.\pipe\agent-deck-test-{}",
            uuid::Uuid::new_v4().simple()
        );
        let (sender, events) = std::sync::mpsc::channel();
        let _server = crate::hooks::PipeServer::start(&pipe, move |event| {
            let _ = sender.send(event);
        })
        .expect("serve");

        let mut claude = tab(Agent::Claude);
        claude.id = format!("tab-{}", uuid::Uuid::new_v4().simple());
        claude.folder = folder.clone();
        claude.model = Some("haiku".into());
        // Ask before writing, whatever the app's usual flags are.
        let flags = AgentFlags {
            claude: words("--permission-mode default"),
            ..AgentFlags::default()
        };
        let context = LaunchContext {
            flags: &flags,
            hook: &hook,
            claude_settings: &settings,
        };
        let mut start = launch(&claude, &SessionStart::Fresh, &context).expect("launch");
        start.launch.args.push(
            "Reply with only the word ok. Do not run commands, read files or change anything."
                .into(),
        );
        let id = start.session_id.clone().expect("an id at once");

        let mut tracker = crate::status::Tracker::default();
        let (_, first) = tracker.start(&claude.id, Agent::Claude);
        let output = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let collected = output.clone();
        let terminal = crate::pty::Terminal::start(
            &claude.id,
            &pipe,
            &start.launch,
            crate::pty::Size {
                cols: 120,
                rows: 40,
            },
            move |bytes| collected.lock().unwrap().extend_from_slice(&bytes),
            |_| {},
        )
        .expect("start claude");
        let mut live = LiveClaude {
            terminal,
            output,
            events,
            tracker,
            status: Some(first.status),
            started: std::time::Instant::now(),
        };

        // The session id event, with the id the app chose, from this tab.
        let began = live.until("SessionStart");
        assert_eq!(began.tab, claude.id);
        assert_eq!(began.agent, "claude");
        assert_eq!(began.session_id.as_deref(), Some(id.as_str()));
        live.until("Stop");
        assert_eq!(live.status, Some(Status::Finished));

        // `/clear` starts a new session, and the app hears its id.
        live.enter("/clear");
        let cleared = live.until("SessionStart");
        assert_eq!(cleared.detail.as_deref(), Some("clear"));
        let new_id = cleared.session_id.expect("an id");
        assert_ne!(new_id, id);

        // A permission prompt, answered with the offered "yes".
        let file = temp.0.join("asked.txt");
        live.enter(&format!(
            "Use the Write tool to create the file {} containing ok",
            file.display()
        ));
        live.until("UserPromptSubmit");
        assert_eq!(live.status, Some(Status::Running));
        let asked = live.until("PermissionRequest");
        assert_eq!(asked.session_id.as_deref(), Some(new_id.as_str()));
        assert_eq!(live.status, Some(Status::Waiting));
        assert!(!file.exists());
        std::thread::sleep(std::time::Duration::from_secs(1));
        live.terminal.write(b"\r").expect("answer");
        live.until("PostToolUse");
        assert_eq!(live.status, Some(Status::Running));
        live.until("Stop");
        assert_eq!(live.status, Some(Status::Finished));
        assert!(file.exists());

        live.terminal.stop();
        let after = claude_files(&home, &folder);
        let changed: Vec<&PathBuf> = before
            .keys()
            .chain(after.keys())
            .filter(|path| before.get(*path) != after.get(*path))
            .collect();
        assert!(changed.is_empty(), "changed: {changed:?}");
        eprintln!(
            "unchanged: {} files, among them the user's settings.json",
            after.len()
        );
    }

    /// Sets a file's last-written time, in seconds since 1970.
    fn written_at(file: &Path, seconds: u64) {
        let time = UNIX_EPOCH + std::time::Duration::from_secs(seconds);
        File::options()
            .write(true)
            .open(file)
            .unwrap()
            .set_modified(time)
            .unwrap();
    }

    fn resumable(id: &str, last_used: u64) -> Option<Conversation> {
        Some(Conversation {
            id: id.into(),
            last_used,
        })
    }

    #[test]
    fn the_last_claude_conversation_is_the_newest_transcript() {
        let home = TempDir::new("last-claude");
        let homes = AgentHomes::in_home(&home.0);
        let folder = Path::new(FOLDER);
        assert_eq!(latest_conversation(&homes, Agent::Claude, folder), None);

        let project = homes.claude_projects.join(claude_project_dir(folder));
        for (name, time) in [
            ("older.jsonl", 100),
            ("newer.jsonl", 200),
            ("notes.txt", 300),
        ] {
            write(&project.join(name), "{}");
            written_at(&project.join(name), time);
        }
        // A subagent's transcript, in the session's own folder.
        write(&project.join("older").join("agent.jsonl"), "{}");
        assert_eq!(
            latest_conversation(&homes, Agent::Claude, folder),
            resumable("newer", 200)
        );
        assert_eq!(latest_conversation(&homes, Agent::Shell, folder), None);
    }

    #[test]
    fn the_last_codex_conversation_is_the_folders_session_written_last() {
        let home = TempDir::new("last-codex");
        let homes = AgentHomes::in_home(&home.0);
        let folder = Path::new(FOLDER);
        let session = |day: &str, id: &str, cwd: &str, source: &str, time: u64| {
            let file = homes
                .codex_sessions
                .join(day)
                .join(format!("rollout-{id}.jsonl"));
            let first = serde_json::json!({"type": "session_meta", "payload": {
                "id": id, "timestamp": "2026-11-20T10:00:00.000Z", "cwd": cwd,
                "thread_source": source,
            }});
            write(&file, &format!("{first}\n"));
            written_at(&file, time);
        };
        // Started first, but written to after the second.
        session("2026/11/01", "resumed", FOLDER, "user", 500);
        session("2026/11/20", "later", &FOLDER.to_lowercase(), "user", 400);
        session("2026/11/20", "helper", FOLDER, "subagent", 600);
        session("2026/11/21", "elsewhere", r"C:\repos\other", "user", 700);

        assert_eq!(
            latest_conversation(&homes, Agent::Codex, folder),
            resumable("resumed", 500)
        );
        assert_eq!(
            latest_conversation(&homes, Agent::Codex, Path::new(r"C:\none")),
            None
        );
    }

    #[test]
    fn the_last_antigravity_conversation_and_when_it_was_used() {
        let home = TempDir::new("last-agy");
        let homes = AgentHomes::in_home(&home.0);
        let folder = Path::new(FOLDER);
        assert_eq!(
            latest_conversation(&homes, Agent::Antigravity, folder),
            None
        );

        let map = serde_json::json!({ FOLDER: "abc" });
        write(&homes.antigravity_last, &map.to_string());
        let conversation = homes.antigravity_conversations.join("abc.db");
        write(&conversation, "");
        written_at(&conversation, 150);
        assert_eq!(
            latest_conversation(&homes, Agent::Antigravity, folder),
            resumable("abc", 150)
        );

        let prompt = |workspace: &str, millis: u64| {
            serde_json::json!({"workspace": workspace, "timestamp": millis}).to_string()
        };
        let history = [
            prompt(FOLDER, 300_500),
            prompt(r"C:\other", 900_000),
            "not json".into(),
        ];
        write(&homes.antigravity_history, &history.join("\n"));
        assert_eq!(
            latest_conversation(&homes, Agent::Antigravity, folder),
            resumable("abc", 300)
        );
    }

    #[test]
    fn utc_times_parse() {
        assert_eq!(parse_utc_millis("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            parse_utc_millis("2026-11-26T06:04:19.170Z"),
            Some(1_795_673_059_170)
        );
        assert_eq!(
            parse_utc_millis("2026-11-26T06:04:19.1Z"),
            Some(1_795_673_059_100)
        );
        assert_eq!(
            parse_utc_millis("2024-02-29T12:00:00+00:00"),
            Some(1_709_208_000_000)
        );
        assert_eq!(parse_utc_millis("2026-11-26 06:04:19"), None);
        assert_eq!(parse_utc_millis("2026-13-01T00:00:00Z"), None);
    }
}
