use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::{atomic_write, cmp_latest, file_version_string, paths, sha256_file, Cmp};

struct ReadyCache {
    setup_len: u64,
    setup_mtime: Option<SystemTime>,
    manifest_mtime: Option<SystemTime>,
    ready: Option<PendingManifest>,
}

static READY: Mutex<Option<ReadyCache>> = Mutex::new(None);

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PendingManifest {
    pub version: String,
    pub sha256: String,
    pub bundle_path: String,
}

pub fn write_manifest(m: &PendingManifest) -> std::io::Result<()> {
    let bytes = serde_json::to_vec_pretty(m).map_err(|e| std::io::Error::other(e.to_string()))?;
    atomic_write(&paths::pending_manifest_path(), &bytes)
}

pub fn read_manifest() -> Option<PendingManifest> {
    let mut bytes = std::fs::read(paths::pending_manifest_path()).ok()?;
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        bytes = bytes[3..].to_vec();
    }
    serde_json::from_slice(&bytes).ok()
}

pub fn pending_installed(manifest: &PendingManifest) -> bool {
    let dll = paths::bundle_dll(Path::new(&manifest.bundle_path));
    file_version_string(&dll)
        .is_some_and(|installed| already_installed(&manifest.version, &installed))
}

fn already_installed(pending: &str, installed: &str) -> bool {
    cmp_latest(pending, installed) == Cmp::EqualOrOlder
}

pub fn clear_pending() -> std::io::Result<()> {
    // 安装包可能仍在运行 须先删它
    match std::fs::remove_file(paths::pending_setup_path()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => std::fs::remove_dir_all(paths::pending_dir()),
    }
}

pub fn pending_ready() -> Option<PendingManifest> {
    let setup = paths::pending_setup_path();
    let man = paths::pending_manifest_path();
    let setup_meta = std::fs::metadata(&setup).ok()?;
    let man_meta = std::fs::metadata(&man).ok()?;
    let stamp = (
        setup_meta.len(),
        setup_meta.modified().ok(),
        man_meta.modified().ok(),
    );
    if let Ok(guard) = READY.lock() {
        if let Some(cache) = guard.as_ref() {
            if cache.setup_len == stamp.0
                && cache.setup_mtime == stamp.1
                && cache.manifest_mtime == stamp.2
            {
                return cache.ready.clone();
            }
        }
    }
    let ready = verify_pending();
    if let Ok(mut guard) = READY.lock() {
        *guard = Some(ReadyCache {
            setup_len: stamp.0,
            setup_mtime: stamp.1,
            manifest_mtime: stamp.2,
            ready: ready.clone(),
        });
    }
    ready
}

fn verify_pending() -> Option<PendingManifest> {
    let manifest = read_manifest()?;
    let setup = paths::pending_setup_path();
    if !setup.is_file() {
        return None;
    }
    let Ok(actual) = sha256_file(&setup) else {
        return None;
    };
    if actual != manifest.sha256.to_ascii_lowercase() {
        return None;
    }
    if semver::Version::parse(&manifest.version).is_err() {
        return None;
    }
    let _ = PathBuf::from(&manifest.bundle_path);
    Some(manifest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_pending_version_or_a_later_one_counts_as_installed() {
        assert!(already_installed("1.2.1", "1.2.1"));
        assert!(already_installed("1.2.1", "1.3.0"));
        assert!(!already_installed("1.2.1", "1.2.0"));
        assert!(!already_installed("1.2.1", "unknown"));
    }

    #[test]
    fn an_unreadable_bundle_keeps_the_pending_installer() {
        let manifest = PendingManifest {
            version: "1.2.1".into(),
            sha256: "a".repeat(64),
            bundle_path: "missing/DeviceOut.vst3".into(),
        };
        assert!(!pending_installed(&manifest));
    }
}
