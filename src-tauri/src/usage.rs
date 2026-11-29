//! Usage limit fetches, their parsing, and the rules that read the limits.
//!
//! Each agent's limits come from its own CLI's usage command, which calls no
//! model. [`Usage`] runs the fetches in the background, keeps the last limits
//! in `usage.json` and reports every change. The parsers and the rules (what is
//! low, which agent has the most room) are the launcher's, as pure functions.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
use windows_sys::Win32::System::Time::{
    FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime,
    TIME_ZONE_INFORMATION, TzSpecificLocalTimeToSystemTime,
};

use crate::agents::{self, AGENTS, ModelChoice};
use crate::procs;
use crate::state::{self, Agent, Saver};

/// How long one fetch may take.
const TIMEOUT: Duration = Duration::from_secs(30);

/// Limits are fetched again this long after the last fetch, in seconds.
pub const REFRESH_EVERY: u64 = 10 * 60;

/// Opening the picker fetches again if the last fetch is at least this old.
pub const PICKER_REFRESH_AFTER: u64 = 2 * 60;

/// How often the timer looks for a fetch that is due or a limit that has reset.
const TICK: Duration = Duration::from_secs(15);

/// Window lengths, in minutes.
pub const FIVE_HOURS: u32 = 300;
pub const WEEK: u32 = 7 * 24 * 60;

/// `usage.json`: the last limits fetched for each agent.
pub type SavedUsage = BTreeMap<Agent, AgentUsage>;

/// One agent's limits as last fetched.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentUsage {
    /// When they were fetched, in seconds since 1970 (UTC).
    pub fetched: u64,
    pub limits: Vec<Limit>,
    /// Further lines the CLI reported, such as the plan.
    pub extra: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Limit {
    /// The model pool (Antigravity), or empty.
    pub group: String,
    /// Such as `5 hour`, `Week`, or a model's own weekly limit.
    pub label: String,
    /// Percent used.
    pub used: f64,
    /// When it resets, in seconds since 1970 (UTC); 0 if unknown.
    pub reset: u64,
    /// Length of the window; 300 is five hours, 10080 a week.
    pub minutes: u32,
    /// The CLI's own words about the reset when they could not be read.
    pub note: String,
}

/// What a fetch read.
#[derive(Clone, Debug, PartialEq)]
pub struct Fetched {
    pub limits: Vec<Limit>,
    pub extra: Vec<String>,
}

/// Why a fetch gave no limits, in a few words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    Failed(String),
    /// The CLI took its usage command for a prompt and called a model, so it
    /// must not be asked again.
    CalledModel(String),
}

impl Problem {
    fn reason(&self) -> &str {
        match self {
            Problem::Failed(reason) | Problem::CalledModel(reason) => reason,
        }
    }
}

fn failed(reason: impl Into<String>) -> Problem {
    Problem::Failed(reason.into())
}

fn fetched(limits: Vec<Limit>, extra: Vec<String>) -> Result<Fetched, Problem> {
    if limits.is_empty() {
        return Err(failed("no limits in the reply"));
    }
    Ok(Fetched { limits, extra })
}

// ---------------------------------------------------------------- local time

/// Local time as seconds since 1970, counting the wall clock as if it were UTC.
pub trait Zone {
    fn local_of(&self, utc: u64) -> u64;
    fn utc_of(&self, local: u64) -> u64;
}

/// The time zone Windows is set to, with its daylight saving.
pub struct SystemZone;

impl Zone for SystemZone {
    fn local_of(&self, utc: u64) -> u64 {
        shift(utc, SystemTimeToTzSpecificLocalTime)
    }

    fn utc_of(&self, local: u64) -> u64 {
        shift(local, TzSpecificLocalTimeToSystemTime)
    }
}

type ZoneShift = unsafe extern "system" fn(
    *const TIME_ZONE_INFORMATION,
    *const SYSTEMTIME,
    *mut SYSTEMTIME,
) -> i32;

/// Runs one of Windows' two zone conversions on seconds since 1970. A time
/// Windows cannot convert stays as it is.
fn shift(seconds: u64, convert: ZoneShift) -> u64 {
    /// 1601 to 1970 in the 100 ns ticks Windows counts.
    const EPOCH: u64 = 116_444_736_000_000_000;
    let ticks = seconds.saturating_mul(10_000_000).saturating_add(EPOCH);
    let from = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut to = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    // SAFETY: every pointer is a live local, or null for the current time zone.
    let ok = unsafe {
        let mut given: SYSTEMTIME = std::mem::zeroed();
        let mut shifted: SYSTEMTIME = std::mem::zeroed();
        FileTimeToSystemTime(&from, &mut given) != 0
            && convert(std::ptr::null(), &given, &mut shifted) != 0
            && SystemTimeToFileTime(&shifted, &mut to) != 0
    };
    if !ok {
        return seconds;
    }
    let ticks = (u64::from(to.dwHighDateTime) << 32) | u64::from(to.dwLowDateTime);
    ticks.saturating_sub(EPOCH) / 10_000_000
}

// ---------------------------------------------------------------- Claude Code

/// The reply to `claude -p "/usage" --output-format json`.
pub fn parse_claude(reply: &str, now: u64, zone: &impl Zone) -> Result<Fetched, Problem> {
    let reply = parse_json(reply)?;
    // A recognised `/usage` takes no turn of a model.
    if reply.get("num_turns").and_then(Value::as_u64) != Some(0) {
        return Err(unrecognised(&reply));
    }
    let mut limits = Vec::new();
    let mut extra = Vec::new();
    for line in reply
        .get("result")
        .and_then(Value::as_str)
        .unwrap_or("")
        .lines()
    {
        if let Some(line) = claude_limit(line) {
            let (label, minutes) = match line.window {
                ClaudeWindow::Session => ("5 hour".to_owned(), FIVE_HOURS),
                ClaudeWindow::Week => match line.scope {
                    Some(scope) if !scope.is_empty() && scope != "all models" => {
                        (format!("Week · {scope}"), WEEK)
                    }
                    _ => ("Week".to_owned(), WEEK),
                },
            };
            let reset = line.resets.map_or(0, |text| reset_time(text, now, zone));
            let note = match line.resets {
                Some(text) if reset == 0 => format!("resets {}", text.trim()),
                _ => String::new(),
            };
            limits.push(Limit {
                group: String::new(),
                label,
                used: line.used,
                reset,
                minutes,
                note,
            });
        } else if let Some(requests) = claude_requests(line) {
            extra.push(requests);
        }
    }
    fetched(limits, extra)
}

fn parse_json(reply: &str) -> Result<Value, Problem> {
    serde_json::from_str(reply.trim()).map_err(|error| failed(format!("unexpected reply: {error}")))
}

fn unrecognised(reply: &Value) -> Problem {
    let reason = "/usage was not recognised".to_owned();
    if reply
        .get("num_turns")
        .and_then(Value::as_u64)
        .is_some_and(|turns| turns > 0)
    {
        Problem::CalledModel(reason)
    } else {
        Problem::Failed(reason)
    }
}

enum ClaudeWindow {
    Session,
    Week,
}

struct ClaudeLine<'a> {
    window: ClaudeWindow,
    scope: Option<&'a str>,
    used: f64,
    resets: Option<&'a str>,
}

/// `Current week (all models): 47% used · resets Dec 2, 9am (America/Toronto)`
fn claude_limit(line: &str) -> Option<ClaudeLine<'_>> {
    let rest = line.trim_end().strip_prefix("Current ")?;
    let (window, rest) = match rest.strip_prefix("session") {
        Some(rest) => (ClaudeWindow::Session, rest),
        None => (ClaudeWindow::Week, rest.strip_prefix("week")?),
    };
    let (scope, rest) = match rest.strip_prefix(" (") {
        Some(rest) => {
            let (scope, rest) = rest.split_once(')')?;
            (Some(scope), rest)
        }
        None => (None, rest),
    };
    let (used, rest) = rest.strip_prefix(':')?.trim_start().split_once("% used")?;
    let resets = rest
        .split_once("resets ")
        .map(|(_, when)| when)
        .filter(|when| !when.is_empty());
    Some(ClaudeLine {
        window,
        scope,
        used: used.parse().ok()?,
        resets,
    })
}

/// `Last 24h · 3657 requests · 57 sessions`, as the line the strip shows.
fn claude_requests(line: &str) -> Option<String> {
    let rest = line.strip_prefix("Last ")?;
    let window = ["24h", "7d"]
        .into_iter()
        .find(|window| rest.starts_with(window))?;
    // Something, then a number, then the word.
    fn count<'a>(text: &'a str, word: &str) -> Option<(&'a str, &'a str)> {
        let start = text
            .find(|c: char| c.is_ascii_digit())
            .filter(|start| *start > 0)?;
        let digits = &text[start..];
        let end = digits.find(|c: char| !c.is_ascii_digit())?;
        Some((&digits[..end], digits[end..].strip_prefix(word)?))
    }
    let (requests, rest) = count(&rest[window.len()..], " requests")?;
    let (sessions, _) = count(rest, " sessions")?;
    Some(format!(
        "Last {window}: {requests} requests in {sessions} sessions"
    ))
}

/// When Claude Code says a limit resets, such as `Nov 27, 2:50pm (Zone)` or
/// `9am`, in local time; 0 when the text has another shape. Without a date it
/// is the next time the clock shows that; a date more than two days back means
/// next year.
pub fn reset_time(text: &str, now: u64, zone: &impl Zone) -> u64 {
    local_reset(text, zone.local_of(now)).map_or(0, |local| zone.utc_of(local))
}

fn local_reset(text: &str, now: u64) -> Option<u64> {
    const DAY: u64 = 86_400;
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];

    // The date, if there is one: `Nov 27, ` or `Nov 27 at `.
    let dated = text.split_once(' ').and_then(|(month, rest)| {
        let month = MONTHS.iter().position(|name| *name == month)? as u32 + 1;
        let (day, rest) = number(rest, 1)?;
        let rest = rest
            .strip_prefix(", ")
            .or_else(|| rest.strip_prefix(" at "))?;
        Some((month, day, rest))
    });
    let (date, text) = match dated {
        Some((month, day, rest)) => (Some((month, day)), rest),
        None => (None, text),
    };

    let (hour, rest) = number(text, 1)?;
    let (minute, rest) = match rest.strip_prefix(':') {
        Some(rest) => number(rest, 2)?,
        None => (0, rest),
    };
    let half = rest.trim_start().get(..2)?.to_ascii_lowercase();
    let hour = match half.as_str() {
        "am" => hour % 12,
        "pm" => hour % 12 + 12,
        _ => return None,
    };
    if minute > 59 {
        return None;
    }
    let time = u64::from(hour * 3600 + minute * 60);

    let today = now / DAY;
    let Some((month, day)) = date else {
        let when = today * DAY + time;
        return Some(if when < now { when + DAY } else { when });
    };
    let year = (1970..)
        .take_while(|year| days(*year, 1, 1) <= Some(today))
        .last()?;
    // A day past the month's end, as in Feb 30, runs on into the next month.
    let in_year = |year: u32| Some(days(year, month, day)? * DAY + time);
    let when = in_year(year)?;
    if when + 2 * DAY < now {
        in_year(year + 1)
    } else {
        Some(when)
    }
}

fn days(year: u32, month: u32, day: u32) -> Option<u64> {
    agents::days_from_civil(year, month, day)
}

/// A number of one or two digits, at least `least` of them, and what follows.
fn number(text: &str, least: usize) -> Option<(u32, &str)> {
    let digits = text.bytes().take(2).take_while(u8::is_ascii_digit).count();
    if digits < least {
        return None;
    }
    Some((text[..digits].parse().ok()?, &text[digits..]))
}

// ---------------------------------------------------------------- Codex

/// The result of `account/rateLimits/read` from `codex app-server`.
pub fn parse_codex(result: &Value) -> Result<Fetched, Problem> {
    let rates = &result["rateLimits"];
    let limits = ["primary", "secondary"]
        .into_iter()
        .filter_map(|name| {
            let window = rates.get(name).filter(|window| window.is_object())?;
            let minutes = window["windowDurationMins"].as_u64().unwrap_or(0) as u32;
            let label = match minutes {
                FIVE_HOURS => "5 hour".to_owned(),
                WEEK => "Week".to_owned(),
                other => span(u64::from(other) * 60),
            };
            Some(Limit {
                group: String::new(),
                label,
                used: window["usedPercent"].as_f64().unwrap_or(0.0),
                reset: window["resetsAt"].as_u64().unwrap_or(0),
                minutes,
                note: String::new(),
            })
        })
        .collect();

    let mut extra = Vec::new();
    if let Some(plan) = rates["planType"].as_str().filter(|plan| !plan.is_empty()) {
        extra.push(format!("Plan: {plan}"));
    }
    let free = result["rateLimitResetCredits"]["availableCount"]
        .as_u64()
        .unwrap_or(0);
    if free > 0 {
        extra.push(format!("★ {free} free limit reset available"));
    }
    let credits = &rates["credits"];
    if credits["hasCredits"].as_bool() == Some(true) {
        let balance = &credits["balance"];
        let balance = balance
            .as_str()
            .map_or_else(|| balance.to_string(), str::to_owned);
        extra.push(format!("Credits: {balance}"));
    }
    fetched(limits, extra)
}

/// A length of time as `2d 3h`, `4h 05m` or `45m`.
fn span(seconds: u64) -> String {
    let (days, hours, minutes) = (seconds / 86_400, seconds / 3600 % 24, seconds / 60 % 60);
    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {minutes:02}m")
    } else {
        format!("{minutes}m")
    }
}

// ---------------------------------------------------------------- Antigravity

/// The reply to `agy -p "/usage" --output-format json`.
pub fn parse_antigravity(reply: &str) -> Result<Fetched, Problem> {
    let reply = parse_json(reply)?;
    if reply["command"]["name"].as_str() != Some("usage") {
        return Err(unrecognised(&reply));
    }
    let mut limits = Vec::new();
    for group in reply["command"]["data"]["groups"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let name = group["name"].as_str().unwrap_or("");
        let name = without_suffix(name, " models");
        let mut buckets: Vec<&Value> = group["buckets"].as_array().into_iter().flatten().collect();
        // The five-hour window first.
        buckets.sort_by_key(|bucket| bucket["window"].as_str() != Some("5h"));
        for bucket in buckets {
            let (label, minutes) = match bucket["window"].as_str() {
                Some("5h") => ("5 hour", FIVE_HOURS),
                _ => ("Week", WEEK),
            };
            // A bucket with nothing left may leave the zero out.
            let left = bucket["remaining_fraction"].as_f64().unwrap_or(0.0);
            limits.push(Limit {
                group: name.to_owned(),
                label: label.to_owned(),
                used: (1000.0 * (1.0 - left)).round_ties_even() / 10.0,
                reset: bucket["reset_time"]
                    .as_str()
                    .and_then(rfc3339_seconds)
                    .unwrap_or(0),
                minutes,
                note: String::new(),
            });
        }
    }
    fetched(limits, Vec::new())
}

/// `text` without the suffix, in whatever case it is written (`Gemini Models`).
fn without_suffix<'a>(text: &'a str, suffix: &str) -> &'a str {
    text.len()
        .checked_sub(suffix.len())
        .and_then(|end| text.split_at_checked(end))
        .filter(|(_, tail)| tail.eq_ignore_ascii_case(suffix))
        .map_or(text, |(name, _)| name)
}

/// Seconds since 1970 of a time ending in `Z` or in an offset such as `-05:00`.
fn rfc3339_seconds(text: &str) -> Option<u64> {
    if let Some(millis) = agents::parse_utc_millis(text) {
        return Some(millis / 1000);
    }
    let (time, offset) = text.split_at_checked(text.len().checked_sub(6)?)?;
    let sign: i64 = match offset.get(..1)? {
        "+" => 1,
        "-" => -1,
        _ => return None,
    };
    let (hours, minutes) = offset.get(1..)?.split_once(':')?;
    let offset = sign * (hours.parse::<i64>().ok()? * 3600 + minutes.parse::<i64>().ok()? * 60);
    let wall = agents::parse_utc_millis(&format!("{time}Z"))? / 1000;
    wall.checked_add_signed(-offset)
}

// ---------------------------------------------------------------- the fetches

/// A command with piped ends and no console window.
fn tool(program: &Path, folder: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(folder)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

/// A running command. Dropping it ends it and whatever it started.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(None)) {
            if let Some(process) = procs::identify(self.0.id()) {
                procs::end_tree(&process);
            }
            // Fails only if it has just ended.
            let _ = self.0.kill();
        }
        let _ = self.0.wait();
    }
}

/// Reads all of `pipe` on a thread of its own, so neither pipe can fill up
/// while the other is waited for.
fn collect(pipe: Option<impl Read + Send + 'static>) -> Receiver<Vec<u8>> {
    let (sender, all) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            // What came before a read error is still worth having.
            let _ = pipe.read_to_end(&mut bytes);
        }
        let _ = sender.send(bytes);
    });
    all
}

/// Runs a command to its end and returns what it printed. A command that takes
/// longer than `timeout` is ended.
fn run(mut command: Command, timeout: Duration) -> Result<String, Problem> {
    let deadline = Instant::now() + timeout;
    let left = || deadline.saturating_duration_since(Instant::now());
    let mut child = Running(command.spawn().map_err(|error| failed(error.to_string()))?);
    let output = collect(child.0.stdout.take());
    let errors = collect(child.0.stderr.take());
    let output = output
        .recv_timeout(left())
        .map_err(|_| failed("timed out"))?;
    let status = loop {
        match child.0.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if !left().is_zero() => std::thread::sleep(Duration::from_millis(20)),
            Ok(None) => return Err(failed("timed out")),
            Err(error) => return Err(failed(error.to_string())),
        }
    };
    if !status.success() {
        let said = errors.recv_timeout(left()).unwrap_or_default();
        let said = String::from_utf8_lossy(&said);
        return Err(match said.trim().lines().next() {
            Some(line) => failed(line.chars().take(200).collect::<String>()),
            None => failed(format!("exit code {}", status.code().unwrap_or(-1))),
        });
    }
    Ok(String::from_utf8_lossy(&output).into_owned())
}

/// Asks a `codex app-server` for the rate limits, over JSON-RPC on its stdin
/// and stdout, and ends it.
fn read_rate_limits(mut command: Command, timeout: Duration) -> Result<Value, Problem> {
    let deadline = Instant::now() + timeout;
    command.stdin(Stdio::piped()).stderr(Stdio::null());
    let mut child = Running(command.spawn().map_err(|error| failed(error.to_string()))?);
    let mut input = child
        .0
        .stdin
        .take()
        .ok_or_else(|| failed("no input pipe"))?;
    let output = child
        .0
        .stdout
        .take()
        .ok_or_else(|| failed("no output pipe"))?;
    let (sender, lines) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            if sender.send(line).is_err() {
                return;
            }
        }
    });
    let mut send = |message: Value| {
        writeln!(input, "{message}")
            .and_then(|()| input.flush())
            .map_err(|_| failed("app server closed"))
    };
    send(json!({"id": 1, "method": "initialize", "params": {
        "clientInfo": {"name": "agent-deck", "version": env!("CARGO_PKG_VERSION")}
    }}))?;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let line = lines.recv_timeout(left).map_err(|error| match error {
            mpsc::RecvTimeoutError::Timeout => failed("timed out"),
            mpsc::RecvTimeoutError::Disconnected => failed("app server closed"),
        })?;
        // Notifications, and anything that is not JSON, are passed over.
        let Ok(mut message) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        match message["id"].as_u64() {
            Some(1) => {
                send(json!({"method": "initialized"}))?;
                send(json!({"id": 2, "method": "account/rateLimits/read"}))?;
            }
            Some(2) => {
                if let Some(error) = message.get("error").filter(|error| !error.is_null()) {
                    return Err(failed(
                        error["message"].as_str().unwrap_or("app server error"),
                    ));
                }
                return Ok(message["result"].take());
            }
            _ => {}
        }
    }
}

/// Asks `agent`'s CLI at `program` for its limits, running it in `folder`.
pub fn fetch(agent: Agent, program: &Path, folder: &Path) -> Result<Fetched, Problem> {
    let tool = |args: &[&str]| tool(program, folder, args);
    match agent {
        Agent::Claude => {
            let command = tool(&[
                "-p",
                "/usage",
                "--output-format",
                "json",
                "--no-session-persistence",
                "--strict-mcp-config",
            ]);
            parse_claude(&run(command, TIMEOUT)?, unix_now(), &SystemZone)
        }
        Agent::Codex => parse_codex(&read_rate_limits(tool(&["app-server"]), TIMEOUT)?),
        Agent::Antigravity => {
            let command = tool(&[
                "-p",
                "/usage",
                "--output-format",
                "json",
                "--print-timeout",
                "25s",
            ]);
            parse_antigravity(&run(command, TIMEOUT)?)
        }
        Agent::Shell => Err(failed("a shell has no limits")),
    }
}

// ---------------------------------------------------------------- rules

/// A limit's use now: once its reset has passed, none until the next fetch.
pub fn live_used(limit: &Limit, now: u64) -> f64 {
    if limit.reset > 0 && limit.reset <= now {
        0.0
    } else {
        limit.used
    }
}

/// What the rules know about one agent.
#[derive(Clone, Copy)]
pub struct Standing<'a> {
    pub agent: Agent,
    pub installed: bool,
    /// The model the CLI's own settings pick, or empty.
    pub default_model: &'a str,
    pub usage: Option<&'a AgentUsage>,
}

/// Antigravity's pool for a model, by the pool's name.
fn pool<'a>(usage: &'a AgentUsage, name: &str) -> impl Iterator<Item = &'a Limit> {
    usage
        .limits
        .iter()
        .filter(move |limit| limit.group.eq_ignore_ascii_case(name))
}

const GEMINI_POOL: &str = "Gemini";
const OTHER_POOL: &str = "Claude and GPT";

/// Whether an Antigravity model draws on the "Claude and GPT" pool rather
/// than the Gemini one.
fn other_pool(model: &str) -> bool {
    let model = model.to_ascii_lowercase();
    model.contains("claude") || model.contains("gpt")
}

/// The five-hour and the weekly limit that stand for an agent. Antigravity has
/// two pools; the one its default model draws on counts.
pub fn headline_limits<'a>(standing: &Standing<'a>) -> Vec<&'a Limit> {
    let Some(usage) = standing.usage else {
        return Vec::new();
    };
    let limits: Vec<&Limit> = if standing.agent == Agent::Antigravity {
        let other = other_pool(standing.default_model);
        pool(usage, if other { OTHER_POOL } else { GEMINI_POOL }).collect()
    } else {
        usage.limits.iter().collect()
    };
    [FIVE_HOURS, WEEK]
        .into_iter()
        .filter_map(|minutes| {
            limits
                .iter()
                .find(|limit| limit.minutes == minutes)
                .copied()
        })
        .collect()
}

/// The limits at or over `threshold` percent that starting the agent with
/// `picked` (`None` for the CLI's default) would draw on.
pub fn low_limits<'a>(
    standing: &Standing<'a>,
    picked: Option<&str>,
    threshold: u8,
    now: u64,
) -> Vec<&'a Limit> {
    let Some(usage) = standing.usage else {
        return Vec::new();
    };
    let picked = picked.unwrap_or("");
    let mut limits = headline_limits(standing);
    if standing.agent == Agent::Antigravity && !picked.is_empty() {
        let other = other_pool(picked);
        limits = pool(usage, if other { OTHER_POOL } else { GEMINI_POOL }).collect();
    }
    if standing.agent == Agent::Claude {
        let model = if picked.is_empty() {
            standing.default_model
        } else {
            picked
        };
        let model = model.to_lowercase();
        if !model.is_empty() {
            // The model's own weekly limit, such as `Week · Fable`.
            limits.extend(usage.limits.iter().filter(|limit| {
                let label = limit.label.to_lowercase();
                label.starts_with("week") && label != "week" && label.contains(&model)
            }));
        }
    }
    limits.retain(|limit| live_used(limit, now) >= f64::from(threshold));
    limits
}

/// The percent left on an installed agent's fullest headline limit.
fn room(standing: &Standing, now: u64) -> Option<f64> {
    if !standing.installed {
        return None;
    }
    headline_limits(standing)
        .into_iter()
        .map(|limit| 100.0 - live_used(limit, now))
        .reduce(f64::min)
}

/// The first of those with the most room, if any has room at all.
fn roomiest<'a>(standings: impl Iterator<Item = &'a Standing<'a>>, now: u64) -> Option<Agent> {
    let mut best = (None, 0.0);
    for standing in standings {
        if let Some(room) = room(standing, now)
            && room > best.1
        {
            best = (Some(standing.agent), room);
        }
    }
    best.0
}

/// The installed agent with the most room left on its limits.
pub fn best_agent(standings: &[Standing], now: u64) -> Option<Agent> {
    roomiest(standings.iter(), now)
}

/// The installed agent with the most room, other than `except`, that is not
/// itself low.
pub fn alternative(
    standings: &[Standing],
    except: Agent,
    threshold: u8,
    now: u64,
) -> Option<Agent> {
    let not_low = standings.iter().filter(|standing| {
        standing.agent != except
            && headline_limits(standing)
                .iter()
                .all(|limit| live_used(limit, now) < f64::from(threshold))
    });
    roomiest(not_low, now)
}

// ---------------------------------------------------------------- keeping them fresh

/// Where the limits come from: the installed CLIs, or a test's stand-in.
pub trait Source: Send + Sync + 'static {
    fn installed(&self, agent: Agent) -> bool;
    fn fetch(&self, agent: Agent) -> Result<Fetched, Problem>;
    fn default_model(&self, agent: Agent) -> Option<String>;
    /// `None` if they cannot be read.
    fn antigravity_models(&self) -> Option<Vec<ModelChoice>>;
}

/// The CLIs on the `PATH`.
pub struct Clis {
    /// Where they are run: a folder that is no repo, so that no project's
    /// settings or hooks apply.
    pub folder: PathBuf,
    /// The user's folder, with the CLIs' settings.
    pub home: PathBuf,
    programs: Programs,
}

impl Clis {
    pub fn new(folder: PathBuf, home: PathBuf) -> Clis {
        Clis {
            folder,
            home,
            programs: Programs::default(),
        }
    }

    fn program(&self, agent: Agent) -> Option<PathBuf> {
        self.programs.find(agent, || {
            agents::program_name(agent).and_then(agents::find_program)
        })
    }
}

/// Where each agent's program was found, so that the `PATH` is searched only
/// when the program has gone or a fetch with it failed.
#[derive(Default)]
struct Programs(Mutex<BTreeMap<Agent, PathBuf>>);

impl Programs {
    /// The program found before if it is still there, or what `search` finds.
    /// Not finding it is not remembered: the next call searches again.
    fn find(&self, agent: Agent, search: impl FnOnce() -> Option<PathBuf>) -> Option<PathBuf> {
        let mut found = self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(program) = found.get(&agent).filter(|program| program.is_file()) {
            return Some(program.clone());
        }
        let program = search();
        match &program {
            Some(program) => found.insert(agent, program.clone()),
            None => found.remove(&agent),
        };
        program
    }

    /// A fetch with it failed: perhaps it was moved or replaced.
    fn forget(&self, agent: Agent) {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&agent);
    }
}

impl Source for Clis {
    fn installed(&self, agent: Agent) -> bool {
        self.program(agent).is_some()
    }

    fn fetch(&self, agent: Agent) -> Result<Fetched, Problem> {
        let program = self.program(agent).ok_or_else(|| failed("not installed"))?;
        std::fs::create_dir_all(&self.folder).map_err(|error| failed(error.to_string()))?;
        let fetched = fetch(agent, &program, &self.folder);
        if fetched.is_err() {
            self.programs.forget(agent);
        }
        fetched
    }

    fn default_model(&self, agent: Agent) -> Option<String> {
        agents::default_model(&self.home, agent)
    }

    fn antigravity_models(&self) -> Option<Vec<ModelChoice>> {
        let program = self.program(Agent::Antigravity)?;
        std::fs::create_dir_all(&self.folder).ok()?;
        let output = run(tool(&program, &self.folder, &["models"]), TIMEOUT).ok()?;
        Some(agents::parse_antigravity_models(&output))
    }
}

/// One agent's limits as the page shows them.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentView {
    pub agent: Agent,
    pub installed: bool,
    /// A fetch is running.
    pub fetching: bool,
    /// Why the last fetch gave nothing.
    pub error: Option<String>,
    /// The last limits fetched, perhaps by an earlier run; those whose reset
    /// has passed show 0% used.
    pub usage: Option<AgentUsage>,
}

/// What the picker says about starting an agent.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Advice {
    /// The nearly used-up limits the choice would draw on.
    pub low: Vec<Limit>,
    /// An installed agent that is not low, when this one is.
    pub alternative: Option<Agent>,
    /// The installed agent with the most room.
    pub best: Option<Agent>,
}

#[derive(Default)]
struct Fetching {
    running: bool,
    /// When a fetch was last due: when it started, or when its program was
    /// looked for and not found.
    attempted: Option<u64>,
    error: Option<String>,
    /// The CLI called a model, so it is not asked again while the app runs.
    stopped: bool,
}

struct Inner {
    saved: SavedUsage,
    /// `None` if `usage.json` could not be read, so it is not written over.
    saver: Option<Saver>,
    fetching: BTreeMap<Agent, Fetching>,
    antigravity_models: Vec<ModelChoice>,
    /// When the timer last looked for passed resets.
    looked: u64,
}

struct Shared {
    inner: Mutex<Inner>,
    source: Box<dyn Source>,
    notify: Box<dyn Fn(Vec<AgentView>) + Send + Sync>,
}

/// Every agent's limits. Clones share them.
#[derive(Clone)]
pub struct Usage(Arc<Shared>);

impl Usage {
    /// Starts from what `file` holds. `notify` gets all the limits after every
    /// change. Nothing is fetched until [`Usage::start`] or a refresh.
    pub fn new(
        file: Option<PathBuf>,
        source: impl Source,
        notify: impl Fn(Vec<AgentView>) + Send + Sync + 'static,
    ) -> Usage {
        let (saved, saver) = match file {
            Some(file) => match state::load::<SavedUsage>(&file) {
                Ok(saved) => (saved, Some(Saver::new(file))),
                Err(error) => {
                    eprintln!("could not read {}: {error}", file.display());
                    (SavedUsage::new(), None)
                }
            },
            None => (SavedUsage::new(), None),
        };
        let inner = Inner {
            saved,
            saver,
            fetching: BTreeMap::new(),
            antigravity_models: Vec::new(),
            looked: unix_now(),
        };
        Usage(Arc::new(Shared {
            inner: Mutex::new(inner),
            source: Box::new(source),
            notify: Box::new(notify),
        }))
    }

    /// Fetches now, and then whenever a fetch is due.
    pub fn start(&self) {
        let usage = self.clone();
        std::thread::Builder::new()
            .name("usage timer".into())
            .spawn(move || {
                loop {
                    usage.tick(unix_now());
                    std::thread::sleep(TICK);
                }
            })
            .expect("start the usage timer");
    }

    fn tick(&self, now: u64) {
        self.refresh(REFRESH_EVERY, now);
        let mut inner = self.lock();
        let since = std::mem::replace(&mut inner.looked, now);
        let reset_passed = inner
            .saved
            .values()
            .flat_map(|usage| &usage.limits)
            .any(|limit| limit.reset > since && limit.reset <= now);
        if reset_passed {
            (self.0.notify)(self.views(&inner, now));
        }
    }

    /// The picker opened.
    pub fn picker_opened(&self) {
        self.refresh(PICKER_REFRESH_AFTER, unix_now());
    }

    /// Fetches, in the background, the limits of every installed agent whose
    /// last fetch started at least `age` seconds before `now`.
    fn refresh(&self, age: u64, now: u64) {
        let mut inner = self.lock();
        let mut started = false;
        for agent in AGENTS {
            let fetching = inner.fetching.entry(agent).or_default();
            let recent = fetching
                .attempted
                .is_some_and(|at| now.saturating_sub(at) < age);
            if fetching.running || fetching.stopped || recent {
                continue;
            }
            // Looking for the program is the costly part, so it is done only
            // when a fetch is due. A program not found is looked for again at
            // the next one.
            fetching.attempted = Some(now);
            if !self.0.source.installed(agent) {
                continue;
            }
            fetching.running = true;
            started = true;
            let usage = self.clone();
            std::thread::spawn(move || {
                let result = usage.0.source.fetch(agent);
                usage.finish(agent, result, unix_now());
            });
            if agent == Agent::Antigravity {
                let usage = self.clone();
                std::thread::spawn(move || {
                    if let Some(models) = usage.0.source.antigravity_models() {
                        usage.lock().antigravity_models = models;
                    }
                });
            }
        }
        if started {
            (self.0.notify)(self.views(&inner, now));
        }
    }

    fn finish(&self, agent: Agent, result: Result<Fetched, Problem>, now: u64) {
        let mut guard = self.lock();
        let inner = &mut *guard;
        let fetching = inner.fetching.entry(agent).or_default();
        fetching.running = false;
        match result {
            Ok(Fetched { limits, extra }) => {
                fetching.error = None;
                inner.saved.insert(
                    agent,
                    AgentUsage {
                        fetched: now,
                        limits,
                        extra,
                    },
                );
                if let Some(saver) = &inner.saver
                    && let Err(error) = saver.save(&inner.saved)
                {
                    eprintln!("could not save the usage limits: {error}");
                }
            }
            // The last limits stay, with their age.
            Err(problem) => {
                fetching.error = Some(problem.reason().to_owned());
                fetching.stopped = matches!(problem, Problem::CalledModel(_));
            }
        }
        (self.0.notify)(self.views(inner, now));
    }

    fn views(&self, inner: &Inner, now: u64) -> Vec<AgentView> {
        AGENTS
            .map(|agent| {
                let fetching = inner.fetching.get(&agent);
                let usage = inner.saved.get(&agent).map(|usage| {
                    let mut usage = usage.clone();
                    for limit in &mut usage.limits {
                        limit.used = live_used(limit, now);
                    }
                    usage
                });
                AgentView {
                    agent,
                    installed: self.0.source.installed(agent),
                    fetching: fetching.is_some_and(|fetching| fetching.running),
                    error: fetching.and_then(|fetching| fetching.error.clone()),
                    usage,
                }
            })
            .into()
    }

    /// Every agent's limits now.
    pub fn view(&self) -> Vec<AgentView> {
        self.views(&self.lock(), unix_now())
    }

    /// What `agy models` last listed.
    pub fn antigravity_models(&self) -> Vec<ModelChoice> {
        self.lock().antigravity_models.clone()
    }

    /// What to say about starting `agent` with `model` (`None` for the CLI's
    /// default), where a limit is low from `threshold` percent.
    pub fn advice(&self, agent: Agent, model: Option<&str>, threshold: u8, now: u64) -> Advice {
        let installed = AGENTS.map(|agent| self.0.source.installed(agent));
        let models = AGENTS.map(|agent| self.0.source.default_model(agent).unwrap_or_default());
        let inner = self.lock();
        let standings: Vec<Standing> = AGENTS
            .iter()
            .enumerate()
            .map(|(index, agent)| Standing {
                agent: *agent,
                installed: installed[index],
                default_model: &models[index],
                usage: inner.saved.get(agent),
            })
            .collect();
        let low: Vec<Limit> = standings
            .iter()
            .find(|standing| standing.agent == agent)
            .map(|standing| low_limits(standing, model, threshold, now))
            .unwrap_or_default()
            .into_iter()
            .cloned()
            .collect();
        Advice {
            alternative: if low.is_empty() {
                None
            } else {
                alternative(&standings, agent, threshold, now)
            },
            best: best_agent(&standings, now),
            low,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        // A panic elsewhere leaves the limits usable.
        self.0
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

// ---------------------------------------------------------------- app commands

/// Every agent's limits. Changes also arrive as `usage-changed` events.
#[tauri::command]
pub fn usage_state(usage: tauri::State<'_, Usage>) -> Vec<AgentView> {
    usage.view()
}

#[tauri::command]
pub fn usage_picker_opened(usage: tauri::State<'_, Usage>) {
    usage.picker_opened();
}

/// The low-quota warning and suggestions for the picker's current choice.
#[tauri::command]
pub fn usage_advice(usage: tauri::State<'_, Usage>, agent: Agent, model: Option<String>) -> Advice {
    let threshold = state::saved_settings().low_quota;
    usage.advice(agent, model.as_deref(), threshold, unix_now())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Replies recorded from each CLI on 2026-11-27 (claude 2.1, codex-cli
    // 0.172.0), with ids and local details taken out. The `-unrecognised` ones
    // are what the CLIs answered when the command reached them as a prompt.
    const CLAUDE: &str = include_str!("../tests/fixtures/usage/claude.json");
    const CLAUDE_UNRECOGNISED: &str =
        include_str!("../tests/fixtures/usage/claude-unrecognised.json");
    const CODEX: &str = include_str!("../tests/fixtures/usage/codex-app-server.jsonl");
    const ANTIGRAVITY: &str = include_str!("../tests/fixtures/usage/antigravity.json");
    const ANTIGRAVITY_UNRECOGNISED: &str =
        include_str!("../tests/fixtures/usage/antigravity-unrecognised.json");

    // The launcher's own results on the same inputs (generate.ps1).
    const CASES: &str = include_str!("../tests/fixtures/launcher/cases.json");
    const EXPECTED: &str = include_str!("../tests/fixtures/launcher/expected.json");

    fn json_of(text: &str) -> Value {
        serde_json::from_str(text).expect("fixture JSON")
    }

    /// A zone a fixed number of seconds from UTC.
    struct Offset(i64);

    impl Zone for Offset {
        fn local_of(&self, utc: u64) -> u64 {
            utc.saturating_add_signed(self.0)
        }

        fn utc_of(&self, local: u64) -> u64 {
            local.saturating_add_signed(-self.0)
        }
    }

    const UTC: Offset = Offset(0);
    /// Toronto in winter, where the Claude Code reply was recorded.
    const EASTERN: Offset = Offset(-5 * 3600);
    /// 2026-11-27 20:36 UTC, when the replies were recorded.
    const RECORDED: u64 = 1_795_811_760;

    fn seconds(utc: &str) -> u64 {
        agents::parse_utc_millis(utc).expect("a time") / 1000
    }

    fn assert_launcher_parsed(agent: &str, parsed: Result<Fetched, Problem>) {
        let parsed = parsed.expect(agent);
        let expected = &json_of(EXPECTED)["parsed"][agent];
        let limits: Vec<Limit> =
            serde_json::from_value(expected["limits"].clone()).expect("limits");
        let extra: Vec<String> = serde_json::from_value(expected["extra"].clone()).expect("extra");
        assert_eq!(parsed, Fetched { limits, extra }, "{agent}");
    }

    fn codex_result() -> Value {
        CODEX
            .lines()
            .map(json_of)
            .find(|message| message["id"] == 2)
            .expect("the reply")["result"]
            .clone()
    }

    #[test]
    fn claude_reply_parses_as_in_the_launcher() {
        assert_launcher_parsed("claude", parse_claude(CLAUDE, RECORDED, &EASTERN));
    }

    #[test]
    fn codex_reply_parses_as_in_the_launcher() {
        assert_launcher_parsed("codex", parse_codex(&codex_result()));
    }

    #[test]
    fn antigravity_reply_parses_as_in_the_launcher() {
        assert_launcher_parsed("antigravity", parse_antigravity(ANTIGRAVITY));
    }

    #[test]
    fn a_usage_command_taken_for_a_prompt_is_told_apart() {
        let called = Problem::CalledModel("/usage was not recognised".into());
        assert_eq!(
            parse_claude(CLAUDE_UNRECOGNISED, RECORDED, &UTC),
            Err(called.clone())
        );
        assert_eq!(parse_antigravity(ANTIGRAVITY_UNRECOGNISED), Err(called));
        // No sign of a model call: it may be asked again.
        let odd = Err(Problem::Failed("/usage was not recognised".into()));
        assert_eq!(
            parse_claude(r#"{"result":"Not logged in"}"#, RECORDED, &UTC),
            odd
        );
        assert_eq!(parse_antigravity(r#"{"status":"ERROR"}"#), odd);
    }

    #[test]
    fn replies_without_limits_give_a_short_reason() {
        let none = Err(Problem::Failed("no limits in the reply".into()));
        let empty = r#"{"num_turns":0,"result":"You are not subscribed"}"#;
        assert_eq!(parse_claude(empty, RECORDED, &UTC), none);
        assert_eq!(parse_codex(&json!({"rateLimits": {"primary": null}})), none);
        assert_eq!(parse_antigravity(r#"{"command":{"name":"usage"}}"#), none);
        let garbled = parse_claude("Update available!", RECORDED, &UTC).unwrap_err();
        assert!(
            garbled.reason().starts_with("unexpected reply: "),
            "{garbled:?}"
        );
    }

    #[test]
    fn a_reset_that_cannot_be_read_keeps_the_words() {
        let reply = r#"{"num_turns":0,"result":"Current session: 5.5% used · resets in 2 hours"}"#;
        let limit = &parse_claude(reply, RECORDED, &UTC).expect("parsed").limits[0];
        assert_eq!(
            (limit.used, limit.reset, limit.note.as_str()),
            (5.5, 0, "resets in 2 hours")
        );
    }

    #[test]
    fn other_codex_windows_and_credits() {
        let result = json!({"rateLimits": {
            "primary": {"usedPercent": 3, "windowDurationMins": 45},
            "secondary": {"usedPercent": 4, "windowDurationMins": 1565, "resetsAt": null},
            "credits": {"hasCredits": true, "balance": "12.50"}
        }});
        let parsed = parse_codex(&result).expect("parsed");
        let labels: Vec<&str> = parsed
            .limits
            .iter()
            .map(|limit| limit.label.as_str())
            .collect();
        assert_eq!(labels, ["45m", "1d 2h"]);
        assert_eq!(span(4 * 3600 + 5 * 60), "4h 05m");
        assert_eq!(parsed.extra, ["Credits: 12.50"]);
    }

    #[test]
    fn reset_times_match_the_launcher() {
        let cases = json_of(CASES);
        let expected = json_of(EXPECTED);
        let cases = cases["resets"].as_array().expect("cases");
        let expected = expected["resets"].as_array().expect("expected");
        assert_eq!(cases.len(), expected.len());
        for (case, expected) in cases.iter().zip(expected) {
            let (now, text) = (
                case["now"].as_str().unwrap(),
                case["text"].as_str().unwrap(),
            );
            let got = reset_time(text, seconds(&format!("{now}Z")), &UTC);
            assert_eq!(Some(got), expected.as_u64(), "{text:?} at {now}");
        }
    }

    #[test]
    fn reset_times_are_local() {
        let got = reset_time("Nov 27, 7:50pm (America/Toronto)", RECORDED, &EASTERN);
        assert_eq!(got, seconds("2026-11-28T00:50:00Z"));
    }

    #[test]
    fn the_system_zone_goes_there_and_back() {
        for time in [
            "2026-01-15T12:00:00Z",
            "2026-07-15T12:00:00Z",
            "2026-11-27T20:36:00Z",
        ] {
            let utc = seconds(time);
            let local = SystemZone.local_of(utc);
            assert_eq!(local.abs_diff(utc) % (15 * 60), 0, "{time}");
            assert!(local.abs_diff(utc) <= 14 * 3600, "{time}");
            assert_eq!(SystemZone.utc_of(local), utc, "{time}");
        }
    }

    #[test]
    fn times_with_offsets() {
        let utc = seconds("2026-12-03T14:29:53Z");
        for text in [
            "2026-12-03T14:29:53Z",
            "2026-12-03T14:29:53.750Z",
            "2026-12-03T09:29:53-05:00",
            "2026-12-03T19:59:53.1+05:30",
        ] {
            assert_eq!(rfc3339_seconds(text), Some(utc), "{text}");
        }
        for text in ["", "soon", "2026-12-03", "1970-01-01"] {
            assert_eq!(rfc3339_seconds(text), None, "{text:?}");
        }
    }

    fn limit(used: f64, reset: u64, minutes: u32) -> Limit {
        let label = if minutes == WEEK { "Week" } else { "5 hour" };
        Limit {
            group: String::new(),
            label: label.into(),
            used,
            reset,
            minutes,
            note: String::new(),
        }
    }

    #[test]
    fn a_passed_reset_counts_as_unused() {
        let at_three = seconds("2026-11-27T15:00:00Z");
        let five_hour = limit(80.0, at_three, FIVE_HOURS);
        assert_eq!(live_used(&five_hour, at_three - 1), 80.0);
        assert_eq!(live_used(&five_hour, at_three + 60), 0.0);
        // An unknown reset never passes.
        assert_eq!(live_used(&limit(80.0, 0, FIVE_HOURS), at_three), 80.0);
    }

    fn agent_named(name: &str) -> Agent {
        serde_json::from_value(json!(name)).expect("an agent")
    }

    #[test]
    fn rules_match_the_launcher() {
        const NOW: u64 = 1_000_000;
        let cases = json_of(CASES);
        let expected = json_of(EXPECTED);
        let cases = cases["rules"].as_array().expect("cases");
        let expected = expected["rules"].as_array().expect("expected");
        assert_eq!(cases.len(), expected.len());
        for (case, expected) in cases.iter().zip(expected) {
            let name = case["name"].as_str().unwrap();
            assert_eq!(case["name"], expected["name"], "regenerate expected.json");
            let threshold = case["threshold"].as_u64().unwrap() as u8;
            let usage = AGENTS.map(|agent| {
                let given = &case["agents"][key_of(agent)]["limits"];
                given.as_array().map(|limits| AgentUsage {
                    fetched: NOW,
                    limits: limits
                        .iter()
                        .map(|given| Limit {
                            group: given["group"].as_str().unwrap().into(),
                            label: given["label"].as_str().unwrap().into(),
                            used: given["used"].as_f64().unwrap(),
                            reset: given["resetIn"]
                                .as_i64()
                                .map_or(0, |after| NOW.saturating_add_signed(after)),
                            minutes: given["minutes"].as_u64().unwrap() as u32,
                            note: String::new(),
                        })
                        .collect(),
                    extra: Vec::new(),
                })
            });
            let standings: Vec<Standing> = AGENTS
                .iter()
                .zip(&usage)
                .map(|(agent, usage)| {
                    let given = &case["agents"][key_of(*agent)];
                    Standing {
                        agent: *agent,
                        installed: given["installed"].as_bool().unwrap(),
                        default_model: given["defaultModel"].as_str().unwrap(),
                        usage: usage.as_ref(),
                    }
                })
                .collect();

            let best = expected["best"].as_str().map(agent_named);
            assert_eq!(best_agent(&standings, NOW), best, "{name}: best");
            for standing in &standings {
                let key = key_of(standing.agent);
                let expected = &expected["agents"][key];
                let picked = case["agents"][key]["picked"]
                    .as_str()
                    .filter(|pick| !pick.is_empty());
                let keys = |limits: Vec<&Limit>| -> Value {
                    limits
                        .iter()
                        .map(|limit| format!("{}|{}", limit.group, limit.label))
                        .collect()
                };
                assert_eq!(
                    keys(headline_limits(standing)),
                    expected["headline"],
                    "{name}: {key} headline"
                );
                assert_eq!(
                    keys(low_limits(standing, picked, threshold, NOW)),
                    expected["low"],
                    "{name}: {key} low"
                );
                assert_eq!(
                    alternative(&standings, standing.agent, threshold, NOW),
                    expected["alternative"].as_str().map(agent_named),
                    "{name}: {key} alternative"
                );
            }
        }
    }

    #[test]
    fn antigravity_models_draw_on_one_pool_everywhere() {
        let limit = |group: &str, minutes: u32, used: f64| Limit {
            group: group.into(),
            label: format!("{group} {minutes}"),
            used,
            reset: 0,
            minutes,
            note: String::new(),
        };
        let usage = AgentUsage {
            fetched: 0,
            limits: vec![
                limit(GEMINI_POOL, FIVE_HOURS, 10.0),
                limit(GEMINI_POOL, WEEK, 10.0),
                limit(OTHER_POOL, FIVE_HOURS, 95.0),
                limit(OTHER_POOL, WEEK, 20.0),
            ],
            extra: Vec::new(),
        };
        let standing = |default_model| Standing {
            agent: Agent::Antigravity,
            installed: true,
            default_model,
            usage: Some(&usage),
        };
        let groups = |limits: Vec<&Limit>| -> Vec<String> {
            limits.iter().map(|limit| limit.group.clone()).collect()
        };
        let prefixed = "anthropic/claude-sonnet-5-5";
        assert_eq!(
            groups(headline_limits(&standing(prefixed))),
            [OTHER_POOL, OTHER_POOL]
        );
        assert_eq!(
            groups(low_limits(
                &standing("gemini-4-neon-medium"),
                Some(prefixed),
                90,
                1
            )),
            [OTHER_POOL]
        );
        assert_eq!(
            groups(headline_limits(&standing("claude-opus-5-5-high"))),
            [OTHER_POOL, OTHER_POOL]
        );
        // A Gemini pick checks only the Gemini pool, which has room.
        let gemini = low_limits(
            &standing("claude-opus-5-5-high"),
            Some("gemini-4-neon-medium"),
            5,
            1,
        );
        assert_eq!(groups(gemini), [GEMINI_POOL, GEMINI_POOL]);
    }

    fn key_of(agent: Agent) -> &'static str {
        match agent {
            Agent::Claude => "claude",
            Agent::Codex => "codex",
            Agent::Antigravity => "antigravity",
            Agent::Shell => "shell",
        }
    }

    // ------------------------------------------------------------ processes

    fn shell(program: &str, args: &[&str]) -> Command {
        tool(Path::new(program), &std::env::temp_dir(), args)
    }

    #[test]
    fn a_command_gives_its_output() {
        let output = run(shell("cmd", &["/d", "/c", "echo hi"]), TIMEOUT).expect("run");
        assert_eq!(output.trim(), "hi");
    }

    #[test]
    fn a_failed_command_gives_its_first_error_line() {
        let command = shell("cmd", &["/d", "/c", "echo no sign-in 1>&2 & exit 3"]);
        assert_eq!(
            run(command, TIMEOUT),
            Err(Problem::Failed("no sign-in".into()))
        );
        let silent = shell("cmd", &["/d", "/c", "exit 3"]);
        assert_eq!(
            run(silent, TIMEOUT),
            Err(Problem::Failed("exit code 3".into()))
        );
    }

    #[test]
    fn a_slow_command_is_ended_with_what_it_started() {
        // `ping` is a grandchild that holds the pipes open.
        let command = shell("cmd", &["/d", "/c", "ping -n 30 127.0.0.1"]);
        let started = Instant::now();
        assert_eq!(
            run(command, Duration::from_millis(500)),
            Err(Problem::Failed("timed out".into()))
        );
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "{:?}",
            started.elapsed()
        );
    }

    /// A stand-in for `codex app-server`.
    const APP_SERVER: &str = r#"
        while ($null -ne ($line = [Console]::In.ReadLine())) {
            if ($line -match '"id":1') { [Console]::Out.WriteLine('{"id":1,"result":{}}') }
            if ($line -match 'rateLimits/read') {
                [Console]::Out.WriteLine('{"method":"account/updated","params":{}}')
                [Console]::Out.WriteLine('{"id":2,"result":{"asked":true}}')
            }
        }"#;

    #[test]
    fn rate_limits_are_read_over_json_rpc() {
        let server = shell("powershell", &["-NoProfile", "-Command", APP_SERVER]);
        // It would wait for more requests for ever; it is ended after the reply.
        assert_eq!(
            read_rate_limits(server, TIMEOUT),
            Ok(json!({"asked": true}))
        );
    }

    #[test]
    fn an_app_server_that_closes_or_stalls_gives_a_reason() {
        let closing = shell("cmd", &["/d", "/c", "exit 0"]);
        let closed = read_rate_limits(closing, TIMEOUT).unwrap_err();
        assert_eq!(closed.reason(), "app server closed");
        let silent = shell("cmd", &["/d", "/c", "ping -n 30 127.0.0.1 >nul"]);
        let stalled = read_rate_limits(silent, Duration::from_millis(500)).unwrap_err();
        assert_eq!(stalled.reason(), "timed out");
    }

    // ------------------------------------------------------------ keeping fresh

    #[derive(Default)]
    struct Script {
        /// What the next fetches of each agent give.
        replies: BTreeMap<Agent, Result<Fetched, Problem>>,
        missing: Vec<Agent>,
        calls: Vec<Agent>,
        /// How often a program was looked for.
        looked: usize,
    }

    #[derive(Clone, Default)]
    struct Fake(Arc<Mutex<Script>>);

    impl Fake {
        fn reply(&self, agent: Agent, reply: Result<Fetched, Problem>) {
            self.0.lock().unwrap().replies.insert(agent, reply);
        }

        /// The agents fetched since the last call, in the app's order.
        fn calls(&self) -> Vec<Agent> {
            let mut calls = std::mem::take(&mut self.0.lock().unwrap().calls);
            calls.sort();
            calls
        }
    }

    impl Source for Fake {
        fn installed(&self, agent: Agent) -> bool {
            let mut script = self.0.lock().unwrap();
            script.looked += 1;
            !script.missing.contains(&agent)
        }

        fn fetch(&self, agent: Agent) -> Result<Fetched, Problem> {
            let mut script = self.0.lock().unwrap();
            script.calls.push(agent);
            script
                .replies
                .get(&agent)
                .cloned()
                .unwrap_or_else(|| Err(failed("offline")))
        }

        fn default_model(&self, _agent: Agent) -> Option<String> {
            None
        }

        fn antigravity_models(&self) -> Option<Vec<ModelChoice>> {
            None
        }
    }

    struct Manager {
        usage: Usage,
        views: Receiver<Vec<AgentView>>,
    }

    impl Manager {
        fn new(file: Option<PathBuf>, fake: &Fake) -> Manager {
            let (sender, views) = mpsc::channel();
            let sender = Mutex::new(sender);
            let usage = Usage::new(file, fake.clone(), move |view| {
                let _ = sender.lock().unwrap().send(view);
            });
            Manager { usage, views }
        }

        /// The view once no fetch is running.
        fn settled(&self) -> Vec<AgentView> {
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                let view = self.usage.view();
                if view.iter().all(|agent| !agent.fetching) {
                    return view;
                }
                assert!(Instant::now() < deadline, "still fetching: {view:?}");
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }

    fn weekly(used: f64, reset: u64) -> Result<Fetched, Problem> {
        Ok(Fetched {
            limits: vec![limit(used, reset, WEEK)],
            extra: Vec::new(),
        })
    }

    struct TempFile(PathBuf);

    impl TempFile {
        fn new(name: &str) -> TempFile {
            let unique = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock")
                .as_nanos();
            let dir = std::env::temp_dir()
                .join(format!("agent-deck-{name}-{}-{unique}", std::process::id()));
            TempFile(dir.join("usage.json"))
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            if let Some(dir) = self.0.parent() {
                let _ = std::fs::remove_dir_all(dir);
            }
        }
    }

    #[test]
    fn launch_fetches_each_installed_agent() {
        let fake = Fake::default();
        fake.0.lock().unwrap().missing.push(Agent::Antigravity);
        fake.reply(Agent::Claude, weekly(10.0, 0));
        let manager = Manager::new(None, &fake);
        manager.usage.tick(unix_now());
        let view = manager.settled();
        assert_eq!(fake.calls(), [Agent::Claude, Agent::Codex]);
        assert_eq!(view[0].usage.as_ref().unwrap().limits[0].used, 10.0);
        assert_eq!(view[0].error, None);
        assert_eq!(view[1].usage, None);
        assert_eq!(view[1].error.as_deref(), Some("offline"));
        assert!(!view[2].installed);
        // The changes were reported.
        assert_eq!(manager.views.try_iter().last(), Some(view));
    }

    #[test]
    fn a_found_program_is_reused_until_it_goes_or_fails() {
        let dir = TempFile::new("programs").0.parent().unwrap().to_owned();
        std::fs::create_dir_all(&dir).unwrap();
        let codex = dir.join("codex.cmd");
        std::fs::write(&codex, "").unwrap();
        let programs = Programs::default();
        let searches = std::cell::Cell::new(0);
        let search = |found: Option<&Path>| {
            searches.set(searches.get() + 1);
            found.map(Path::to_owned)
        };

        // Found once, then reused while the file is there.
        assert_eq!(
            programs.find(Agent::Codex, || search(Some(&codex))),
            Some(codex.clone())
        );
        assert_eq!(
            programs.find(Agent::Codex, || search(None)),
            Some(codex.clone())
        );
        assert_eq!(searches.get(), 1);

        // A failed fetch forgets it, so the next call searches.
        programs.forget(Agent::Codex);
        assert_eq!(
            programs.find(Agent::Codex, || search(Some(&codex))),
            Some(codex.clone())
        );
        assert_eq!(searches.get(), 2);

        // A program that has gone is searched for, and not finding it is not kept.
        std::fs::remove_file(&codex).unwrap();
        assert_eq!(programs.find(Agent::Codex, || search(None)), None);
        assert_eq!(searches.get(), 3);

        // Installed later: found at the next call.
        std::fs::write(&codex, "").unwrap();
        assert_eq!(
            programs.find(Agent::Codex, || search(Some(&codex))),
            Some(codex.clone())
        );
        assert_eq!(searches.get(), 4);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn programs_are_looked_for_only_when_a_fetch_is_due() {
        let fake = Fake::default();
        fake.0.lock().unwrap().missing.push(Agent::Antigravity);
        let manager = Manager::new(None, &fake);
        let start = unix_now();
        // Ticks that fetch nothing, and so report nothing: only `refresh` looks.
        let looked_at = |seconds: u64| {
            fake.0.lock().unwrap().looked = 0;
            manager.usage.tick(start + seconds);
            let looked = fake.0.lock().unwrap().looked;
            manager.settled();
            looked
        };
        assert!(looked_at(0) >= 3, "the first tick looks for every agent");
        for seconds in (15..REFRESH_EVERY).step_by(15) {
            // Not even for Antigravity, which was not found.
            assert_eq!(looked_at(seconds), 0, "{seconds} s after the first tick");
        }
        // Due again: found once more, including a newly installed Antigravity.
        fake.0.lock().unwrap().missing.clear();
        assert!(looked_at(REFRESH_EVERY) >= 3);
        assert_eq!(fake.calls().len(), 2 + 3);
    }

    #[test]
    fn fetches_repeat_after_ten_minutes_or_two_for_the_picker() {
        let fake = Fake::default();
        let manager = Manager::new(None, &fake);
        let start = unix_now();
        let after = |seconds: u64| {
            manager.usage.tick(start + seconds);
            manager.settled();
            fake.calls().len()
        };
        assert_eq!(after(0), 3);
        assert_eq!(after(REFRESH_EVERY - 1), 0);
        assert_eq!(after(REFRESH_EVERY), 3);

        let picker = |seconds: u64| {
            manager
                .usage
                .refresh(PICKER_REFRESH_AFTER, start + REFRESH_EVERY + seconds);
            manager.settled();
            fake.calls().len()
        };
        assert_eq!(picker(PICKER_REFRESH_AFTER - 1), 0);
        assert_eq!(picker(PICKER_REFRESH_AFTER), 3);
    }

    #[test]
    fn the_last_limits_survive_a_restart_and_failed_fetches() {
        let file = TempFile::new("usage-restart");
        let fake = Fake::default();
        fake.reply(Agent::Codex, weekly(40.0, 0));
        let first = Manager::new(Some(file.0.clone()), &fake);
        first.usage.tick(unix_now());
        let fetched = first.settled()[1].usage.clone().expect("fetched");
        // Dropping the manager writes what is waiting. A fetch thread may hold
        // it a moment longer.
        drop(first);
        let deadline = Instant::now() + Duration::from_secs(5);
        while !file.0.is_file() {
            assert!(Instant::now() < deadline, "never saved");
            std::thread::sleep(Duration::from_millis(10));
        }

        // Offline: every fetch fails.
        let offline = Fake::default();
        let second = Manager::new(Some(file.0.clone()), &offline);
        assert_eq!(second.usage.view()[1].usage.as_ref(), Some(&fetched));
        second.usage.tick(unix_now());
        let view = second.settled();
        assert_eq!(view[1].usage.as_ref(), Some(&fetched));
        assert_eq!(view[1].error.as_deref(), Some("offline"));
    }

    #[test]
    fn a_cli_that_called_a_model_is_not_asked_again() {
        let fake = Fake::default();
        fake.reply(
            Agent::Claude,
            Err(Problem::CalledModel("/usage was not recognised".into())),
        );
        let manager = Manager::new(None, &fake);
        let start = unix_now();
        manager.usage.tick(start);
        assert_eq!(
            manager.settled()[0].error.as_deref(),
            Some("/usage was not recognised")
        );
        fake.calls();
        manager.usage.tick(start + REFRESH_EVERY);
        let view = manager.settled();
        assert_eq!(fake.calls(), [Agent::Codex, Agent::Antigravity]);
        assert_eq!(view[0].error.as_deref(), Some("/usage was not recognised"));
    }

    #[test]
    fn a_reset_that_passes_is_reported_without_a_fetch() {
        let fake = Fake::default();
        let start = unix_now();
        fake.reply(Agent::Claude, weekly(80.0, start + 60));
        let manager = Manager::new(None, &fake);
        manager.usage.tick(start);
        manager.settled();
        manager.views.try_iter().count();
        fake.calls();

        manager.usage.tick(start + 59);
        assert_eq!(manager.views.try_iter().count(), 0);
        manager.usage.tick(start + 61);
        let view = manager.views.try_recv().expect("reported");
        assert_eq!(view[0].usage.as_ref().unwrap().limits[0].used, 0.0);
        assert_eq!(fake.calls(), []);
    }

    #[test]
    fn advice_warns_and_suggests() {
        let fake = Fake::default();
        let start = unix_now();
        fake.reply(Agent::Claude, weekly(94.0, start + 3600));
        fake.reply(Agent::Codex, weekly(20.0, start + 3600));
        let manager = Manager::new(None, &fake);
        manager.usage.tick(start);
        manager.settled();

        let advice = manager.usage.advice(Agent::Claude, None, 90, start);
        assert_eq!(advice.low, [limit(94.0, start + 3600, WEEK)]);
        assert_eq!(advice.alternative, Some(Agent::Codex));
        assert_eq!(advice.best, Some(Agent::Codex));
        let fine = manager.usage.advice(Agent::Codex, None, 90, start);
        assert_eq!((fine.low, fine.alternative), (Vec::new(), None));
    }

    /// Task 6.1: one real fetch from each installed CLI. No model is called, but
    /// it needs the CLIs signed in, so it runs only when asked for:
    ///
    /// `cargo test --bin agent-deck real_usage -- --ignored --nocapture`
    #[test]
    #[ignore = "asks the real CLIs for their limits"]
    fn real_usage_fetches() {
        let file = TempFile::new("usage-live");
        let clis = Clis::new(
            file.0.parent().unwrap().to_owned(),
            std::env::var_os("USERPROFILE").expect("USERPROFILE").into(),
        );
        let mut problems = Vec::new();
        for agent in AGENTS {
            if !clis.installed(agent) {
                println!("{agent:?}: not installed");
                continue;
            }
            let started = Instant::now();
            let result = clis.fetch(agent);
            println!("{agent:?} in {:?}: {result:#?}", started.elapsed());
            if result.is_err() {
                problems.push(agent);
            }
        }
        if clis.installed(Agent::Antigravity) {
            let models = clis.antigravity_models().expect("agy models");
            println!("{} Antigravity models", models.len());
            assert!(!models.is_empty());
        }
        assert!(problems.is_empty(), "failed: {problems:?}");
    }
}
