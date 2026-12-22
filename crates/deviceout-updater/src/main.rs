#![cfg_attr(windows, windows_subsystem = "windows")]

mod apply;
mod check;
mod http;
mod logutil;
mod mutex;
mod outbox_send;
mod ping;

use deviceout_update::Task;

const UPDATE_MUTEX: &str = "Local\\DeviceOut.Update";
const OUTBOX_MUTEX: &str = "Local\\DeviceOut.Outbox";
const PING_MUTEX: &str = "Local\\DeviceOut.Ping";

fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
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
            apply::settle_pending();
            if let Err(e) = apply::apply_pending() {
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
            apply::settle_pending();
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
