// A release build is a GUI program, so Windows opens no console beside it.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod agents;
mod hooks;
mod procs;
mod pty;
mod repos;
mod sessions;
mod state;
mod status;
mod telemetry;
mod usage;

use tauri::plugin::TauriPlugin;
use tauri::{AppHandle, Config, Emitter, Manager, RunEvent, Runtime, UserAttentionType, WindowEvent};

/// Set only by tests, and read only by debug builds: the app keeps its window
/// hidden, takes an identifier of its own so it never meets the user's running
/// copy, and reports its progress on stderr.
const TEST_HIDDEN_ENV: &str = "AGENT_DECK_TEST_HIDDEN";

fn main() {
    let hidden = cfg!(debug_assertions) && std::env::var_os(TEST_HIDDEN_ENV).is_some();
    let mut context = tauri::generate_context!();
    if hidden {
        hide_for_tests(context.config_mut());
    }

    tauri::Builder::default()
        // Must stay the first plugin. A second copy exits while this one is set
        // up, so it never reaches the job, the sweep or the state, and cannot
        // end the first copy's sessions.
        .plugin(tauri_plugin_single_instance::init(move |app, _args, _cwd| {
            second_launch(app, hidden);
        }))
        // Plugins are set up in this order, all before any window exists.
        .plugin(startup(hidden))
        // The picker's "browse" button.
        .plugin(tauri_plugin_dialog::init())
        .manage(pty::Terminals::new(hooks::pipe_path().to_owned()))
        .invoke_handler(tauri::generate_handler![
            sessions::app_load,
            sessions::state_save,
            sessions::settings_save,
            sessions::session_start,
            sessions::tab_telemetry,
            pty::terminal_write,
            pty::terminal_resize,
            pty::terminal_stop,
            status::tab_opened,
            usage::usage_state,
            usage::usage_picker_opened,
            usage::usage_advice,
            agents::agent_options,
            agents::last_conversation,
            repos::list_repos,
            repos::git_branches,
            repos::project_actions,
            repos::open_folder,
        ])
        .on_window_event(|window, event| {
            if let WindowEvent::Focused(focused) = event
                && let Some(statuses) = window.try_state::<status::Statuses>()
            {
                statuses.focus(*focused);
            }
        })
        .setup(move |_app| {
            if hidden {
                eprintln!("test: ready");
            }
            Ok(())
        })
        .build(context)
        .expect("agent-deck failed to start")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                close(app);
            }
        });
}

/// The app is closing (design.md, "How an exit is classified"): the tabs are
/// saved with every running session still to be restored, then the programs
/// are ended. A crash never gets here; the job ends the programs instead.
fn close<R: Runtime>(app: &AppHandle<R>) {
    if let Some(sessions) = app.try_state::<sessions::Sessions>() {
        sessions.close();
    }
    if let Some(terminals) = app.try_state::<pty::Terminals>() {
        terminals.stop_all();
    }
}

/// The job object, the boot sweep and the status events, as a plugin so that
/// they run after the single-instance check.
fn startup<R: Runtime>(hidden: bool) -> TauriPlugin<R> {
    tauri::plugin::Builder::new("startup")
        .setup(move |app, _api| {
            if hidden {
                eprintln!("test: startup");
            }
            // First the job, so everything started from here on dies with the
            // app. Without it the boot sweep is the only cleanup, so carry on.
            if let Err(error) = procs::contain_self() {
                eprintln!("could not create the job object: {error}");
            }
            // Then end what the previous run left running, before any tab starts.
            if let Some(state_file) = state::state_file() {
                for (record, outcome) in procs::boot_sweep(&state_file) {
                    eprintln!("boot sweep: {} ({}): {outcome:?}", record.image, record.pid);
                }
            }
            // Only then the saved tabs, which the page asks for (`app_load`).
            let sessions = sessions::Sessions::load(hidden);
            app.manage(sessions.clone());
            start_status_events(app, sessions);
            start_usage(app, hidden);
            Ok(())
        })
        .build()
}

/// Everything a tab's status comes from, ready before any tab starts: Claude
/// Code's hook settings, the status tracker and the pipe the hooks report to.
fn start_status_events<R: Runtime>(app: &AppHandle<R>, sessions: sessions::Sessions) {
    if let (Some(dir), Some(helper)) = (state::data_dir(), agents::hook_exe()) {
        let file = hooks::claude_settings_file(&dir);
        if let Err(error) = hooks::write_claude_settings(&file, &helper) {
            eprintln!("could not write {}: {error}", file.display());
        }
    }

    let handle = app.clone();
    let statuses = status::Statuses::new(move |update| {
        if update.flash
            && let Some(window) = handle.get_webview_window("main")
        {
            // Fails only if the window is going away.
            let _ = window.request_user_attention(Some(UserAttentionType::Informational));
        }
        // The tab's conversation, saved so that restore resumes it.
        match &update.session_id {
            Some(id) => sessions.reported(&update.tab, id),
            None if update.status == status::Status::Finished => sessions.discover(&update.tab),
            None => {}
        }
        let refresh_telemetry =
            matches!(update.status, status::Status::Finished | status::Status::Waiting)
                || update.session_id.is_some();
        let tab_for_telemetry = update.tab.clone();
        let _ = handle.emit("tab-status", update);
        if refresh_telemetry {
            let sessions = sessions.clone();
            let handle = handle.clone();
            std::thread::spawn(move || {
                if let Some(telemetry) = sessions.read_telemetry(&tab_for_telemetry) {
                    let _ = handle.emit("tab-telemetry", telemetry);
                }
            });
        }
    });
    statuses.start_ticking();
    app.manage(statuses.clone());

    // Without the pipe, Claude Code and Codex tabs get no events.
    match hooks::PipeServer::start(hooks::pipe_path(), move |event| statuses.hook(&event)) {
        Ok(server) => {
            app.manage(server);
        }
        Err(error) => eprintln!("could not listen for status events: {error}"),
    }
}

/// The agents' usage limits: what the last run saved at once, then fetched in
/// the background. A hidden test copy fetches nothing.
fn start_usage<R: Runtime>(app: &AppHandle<R>, hidden: bool) {
    let handle = app.clone();
    let clis = usage::Clis {
        folder: state::data_dir().unwrap_or_else(std::env::temp_dir).join("run"),
        home: std::env::var_os("USERPROFILE").unwrap_or_default().into(),
    };
    let limits = usage::Usage::new(state::usage_file(), clis, move |view| {
        let _ = handle.emit("usage-changed", view);
    });
    if !hidden && std::env::var_os("AGENT_DECK_NO_USAGE").is_none() {
        limits.start();
    }
    app.manage(limits);
}

/// The app was started again while this copy runs: bring its window forward.
fn second_launch<R: Runtime>(app: &AppHandle<R>, hidden: bool) {
    if hidden {
        eprintln!("test: second launch");
        return;
    }
    if let Some(window) = app.get_webview_window("main") {
        // Each can fail only if the window is going away.
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn hide_for_tests(config: &mut Config) {
    config.identifier.push_str(".test");
    for window in &mut config.app.windows {
        window.visible = false;
        window.focus = false;
    }
}
