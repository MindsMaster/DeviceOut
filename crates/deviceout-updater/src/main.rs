#![cfg_attr(windows, windows_subsystem = "windows")]

mod apply;
mod check;
mod http;
mod job;
mod logutil;
mod mutex;
mod outbox_send;
mod ping;

use deviceout_update::{paths, Task};

const UPDATE_MUTEX: &str = "Local\\DeviceOut.Update";
const OUTBOX_MUTEX: &str = "Local\\DeviceOut.Outbox";
const PING_MUTEX: &str = "Local\\DeviceOut.Ping";

fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let from_temp = args.iter().any(|a| a == "--from-temp");
    let Some(task) = Task::parse(&args) else {
        logutil::log("refused: no task and no valid bundle path");
        return;
    };
    match task {
        Task::Ping { plugin_version } => {
            let Some(_guard) = mutex::try_acquire(PING_MUTEX) else {
                return;
            };
            ping::run(plugin_version.as_deref());
        }
        Task::SendOutbox => {
            let Some(_guard) = mutex::try_acquire(OUTBOX_MUTEX) else {
                return;
            };
            logutil::set_feedback();
            if let Err(e) = outbox_send::send_all() {
                logutil::log(&format!("outbox: {e:#}"));
            }
        }
        Task::ApplyPending => {
            let Some(_guard) = mutex::wait_acquire(UPDATE_MUTEX, 60_000) else {
                return;
            };
            cleanup_temp_copies();
            if let Err(e) = apply::apply_pending(from_temp) {
                logutil::log(&format!("apply: {e:#}"));
            }
        }
        Task::Check { bundle, now } => {
            let guard = if now {
                mutex::wait_acquire(UPDATE_MUTEX, 15_000)
            } else {
                mutex::try_acquire(UPDATE_MUTEX)
            };
            let Some(_guard) = guard else {
                return;
            };
            cleanup_temp_copies();
            let force = now || std::env::var_os("DEVICEOUT_FORCE_CHECK").is_some();
            if let Err(e) = check::run(&bundle, force) {
                logutil::log(&format!("check: {e:#}"));
                let mut state = deviceout_update::load_state();
                state.last_error = Some(format!("{e:#}"));
                let _ = deviceout_update::save_state(&state);
            }
        }
    }
}

fn cleanup_temp_copies() {
    let Ok(tmp) = std::env::temp_dir()
        .canonicalize()
        .or_else(|_| Ok::<_, ()>(std::env::temp_dir()))
    else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(&tmp) else {
        return;
    };
    let self_path = std::env::current_exe().ok();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with("deviceout-updater-") || !name.ends_with(".exe") {
            continue;
        }
        let path = entry.path();
        if self_path.as_ref().is_some_and(|s| s == &path) {
            continue;
        }
        let _ = std::fs::remove_file(&path);
    }
    let _ = paths::appdata_dir();
}
