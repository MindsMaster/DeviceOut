use std::sync::atomic::{AtomicBool, Ordering};

use deviceout_update::paths;

static FEEDBACK: AtomicBool = AtomicBool::new(false);

pub fn set_feedback() {
    FEEDBACK.store(true, Ordering::Relaxed);
}

pub fn log(msg: &str) {
    let path = if FEEDBACK.load(Ordering::Relaxed) {
        paths::feedback_log_path()
    } else {
        paths::update_log_path()
    };
    let line = format!("{} {msg}", deviceout_update::unix_now());
    let _ = deviceout_update::append_log(&path, &line);
}
