use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

const ROTATE_BYTES: u64 = 1024 * 1024;

pub fn append_log(path: &Path, line: &str) -> std::io::Result<()> {
    append_at(path, line, ROTATE_BYTES)
}

fn append_at(path: &Path, line: &str, limit: u64) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if std::fs::metadata(path).is_ok_and(|m| m.len() >= limit) {
        let _ = std::fs::rename(path, path.with_extension("log.1"));
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(format!("{line}\n").as_bytes())
}

pub(crate) fn tail(path: &Path, max: u64) -> String {
    read_tail(path, max).unwrap_or_default()
}

fn read_tail(path: &Path, max: u64) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    let start = file.metadata()?.len().saturating_sub(max);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take(max).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("deviceout-log-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("update.log")
    }

    #[test]
    fn a_full_log_moves_aside_and_only_one_old_copy_is_kept() {
        let path = temp("rotate");
        for line in ["first", "second", "third"] {
            append_at(&path, line, 5).unwrap();
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "third\n");
        let old = path.with_extension("log.1");
        assert_eq!(std::fs::read_to_string(old).unwrap(), "second\n");
        let dir = path.parent().unwrap();
        assert_eq!(std::fs::read_dir(dir).unwrap().count(), 2);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_tail_is_the_end_of_the_file() {
        let path = temp("tail");
        assert_eq!(tail(&path, 8), "");
        append_log(&path, "0123456789").unwrap();
        assert_eq!(tail(&path, 4), "789\n");
        assert_eq!(tail(&path, 64), "0123456789\n");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
