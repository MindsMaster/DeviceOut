use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{atomic_write, now_ms, paths, spawn_updater, Task};

pub const OUTBOX_CAP: usize = 8;
pub const SENT_CAP: usize = 20;
pub const FAILED_CAP: usize = 20;
pub const MAX_ATTEMPTS: u32 = 12;
pub const MAX_BACKOFF_STEP: u32 = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FeedbackKind {
    #[default]
    Bug,
    Feature,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct OutboxItem {
    pub id: String,
    pub created_ms: u64,
    pub feedback_id: String,
    #[serde(default)]
    pub kind: FeedbackKind,
    pub message: String,
    #[serde(default)]
    pub contact: Option<String>,
    #[serde(default)]
    pub diag: Option<String>,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub attempts: u32,
    #[serde(default)]
    pub last_attempt_ms: Option<u64>,
    #[serde(default)]
    pub ticket: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

impl OutboxItem {
    pub fn is_due(&self, now_ms: u64) -> bool {
        self.last_attempt_ms
            .is_none_or(|last| now_ms.saturating_sub(last) >= backoff_ms(self.attempts))
    }
}

fn backoff_ms(attempts: u32) -> u64 {
    60_000 << attempts.min(MAX_BACKOFF_STEP)
}

pub fn send_due() {
    let now = now_ms();
    let due = list_json(&paths::outbox_dir())
        .iter()
        .filter_map(|path| load_item(path))
        .any(|item| item.is_due(now));
    if due {
        let _ = spawn_updater(&Task::SendOutbox);
    }
}

pub fn ensure_feedback_id() -> std::io::Result<String> {
    let path = paths::feedback_id_path();
    if let Ok(existing) = std::fs::read_to_string(&path) {
        let id = existing.trim();
        if !id.is_empty() {
            return Ok(id.to_string());
        }
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let id = random_id();
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
    {
        Ok(mut f) => {
            use std::io::Write;
            f.write_all(id.as_bytes())?;
            Ok(id)
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let existing = std::fs::read_to_string(&path)?;
            let id = existing.trim();
            if id.is_empty() {
                Err(std::io::Error::other("empty feedback.id"))
            } else {
                Ok(id.to_string())
            }
        }
        Err(e) => Err(e),
    }
}

pub fn new_outbox_item(
    kind: FeedbackKind,
    message: String,
    contact: Option<String>,
    diag: Option<String>,
    version: String,
) -> std::io::Result<OutboxItem> {
    let feedback_id = ensure_feedback_id()?;
    Ok(OutboxItem {
        id: format!("{}-{}", now_ms(), &random_id()[..8]),
        created_ms: now_ms(),
        feedback_id,
        kind,
        message,
        contact: contact.filter(|s| !s.trim().is_empty()),
        diag,
        version,
        attempts: 0,
        last_attempt_ms: None,
        ticket: None,
        error: None,
    })
}

pub fn save_item(dir: &Path, item: &OutboxItem) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(format!("{}.json", item.id));
    let bytes =
        serde_json::to_vec_pretty(item).map_err(|e| std::io::Error::other(e.to_string()))?;
    atomic_write(&path, &bytes)?;
    Ok(path)
}

pub fn load_item(path: &Path) -> Option<OutboxItem> {
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub fn list_json(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json"))
        .collect();
    files.sort();
    files
}

pub fn move_item(from: &Path, to_dir: &Path, item: &OutboxItem) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(to_dir)?;
    let dest = save_item(to_dir, item)?;
    if from != dest {
        let _ = std::fs::remove_file(from);
    }
    Ok(dest)
}

pub fn cleanup_capped_dir(dir: &Path, cap: usize) {
    let mut files = list_json(dir);
    if files.len() <= cap {
        return;
    }
    files.sort_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
    let extra = files.len() - cap;
    for path in files.into_iter().take(extra) {
        let _ = std::fs::remove_file(path);
    }
}

pub(crate) fn random_id() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};

    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(now_ms().to_le_bytes());
    for salt in 0u64..4 {
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u64(salt);
        h.update(hasher.finish().to_le_bytes());
    }
    let bytes = h.finalize();
    crate::to_hex(&bytes[..16])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tried(attempts: u32, last_attempt_ms: Option<u64>) -> OutboxItem {
        OutboxItem {
            id: "1".into(),
            created_ms: 0,
            feedback_id: "a".into(),
            kind: FeedbackKind::Bug,
            message: "m".into(),
            contact: None,
            diag: None,
            version: String::new(),
            attempts,
            last_attempt_ms,
            ticket: None,
            error: None,
        }
    }

    #[test]
    fn backoff_caps_at_64_minutes() {
        assert_eq!(backoff_ms(0), 60_000);
        assert_eq!(backoff_ms(3), 8 * 60_000);
        assert_eq!(backoff_ms(6), 64 * 60_000);
        assert_eq!(backoff_ms(40), 64 * 60_000);
    }

    #[test]
    fn feedback_is_due_at_first_and_again_after_the_backoff() {
        assert!(tried(0, None).is_due(0));
        let item = tried(1, Some(1_000));
        assert!(!item.is_due(1_000 + 119_999));
        assert!(item.is_due(1_000 + 120_000));
    }
}
