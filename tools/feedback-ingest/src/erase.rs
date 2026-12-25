use std::path::Path;

use crate::index::Index;
use crate::store::{list_tickets, load_ticket, write_replace};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Erased {
    pub devices: usize,
    pub pings: usize,
    pub tickets: usize,
}

impl Erased {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

pub fn valid_id(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub fn erase(dir: &Path, index: &mut Index, id: &str) -> std::io::Result<Erased> {
    let mut erased = Erased {
        devices: usize::from(index.remove(id)),
        ..Erased::default()
    };
    index.flush(dir, true);
    if index.is_dirty() {
        return Err(std::io::Error::other("device index was not written"));
    }
    if let Ok(entries) = std::fs::read_dir(dir.join("stats")) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("pings-") && name.ends_with(".jsonl") {
                erased.pings += erase_pings(&entry.path(), id)?;
            } else if name == "seen.json" {
                erase_legacy(&entry.path(), id)?;
            }
        }
    }
    for ticket in list_tickets(dir) {
        if load_ticket(dir, &ticket).is_some_and(|item| item.feedback_id == id) {
            std::fs::remove_file(dir.join(format!("{ticket}.json")))?;
            erased.tickets += 1;
        }
    }
    Ok(erased)
}

fn erase_pings(path: &Path, id: &str) -> std::io::Result<usize> {
    let text = std::fs::read_to_string(path)?;
    let mut kept = String::with_capacity(text.len());
    let mut erased = 0;
    for line in text.lines() {
        let theirs = serde_json::from_str::<serde_json::Value>(line)
            .is_ok_and(|v| v.get("id").and_then(|x| x.as_str()) == Some(id));
        if theirs {
            erased += 1;
        } else {
            kept.push_str(line);
            kept.push('\n');
        }
    }
    if erased > 0 {
        write_replace(path, kept.as_bytes())?;
    }
    Ok(erased)
}

fn erase_legacy(path: &Path, id: &str) -> std::io::Result<()> {
    let Ok(mut devices) =
        serde_json::from_slice::<serde_json::Map<String, serde_json::Value>>(&std::fs::read(path)?)
    else {
        return Ok(());
    };
    if devices.remove(id).is_some() {
        write_replace(path, &serde_json::to_vec(&devices)?)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{forward, pings_file, store_ping, Payload, PingPayload};

    const NOW: u64 = 1_787_140_800;

    fn ping(id: &str) -> PingPayload {
        PingPayload {
            telemetry_id: id.into(),
            version: "1.3.0".into(),
            os: "Windows 11".into(),
            arch: "x86_64".into(),
            locale: "zh-CN".into(),
            tz: "China Standard Time".into(),
            interval: 300,
        }
    }

    fn report(id: &str) -> Payload {
        Payload {
            feedback_id: id.into(),
            message: "m".into(),
            contact: None,
            diag: String::new(),
            kind: "bug".into(),
            version: "1.3.0".into(),
        }
    }

    #[test]
    fn one_id_disappears_everywhere_and_the_rest_stays() {
        let dir = std::env::temp_dir().join(format!("fb-erase-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut index = Index::load(&dir, NOW);
        for (id, at) in [("gone", NOW - 86_400), ("gone", NOW), ("kept", NOW)] {
            store_ping(&dir, &ping(id), "1.1.1.1", at).unwrap();
            index.record(&ping(id), "1.1.1.1", at);
        }
        assert!(forward(&dir, &report("gone"), "DO-1", "1.1.1.1"));
        assert!(forward(&dir, &report("kept"), "DO-2", "1.1.1.1"));
        let legacy = dir.join("stats").join("seen.json");
        std::fs::write(&legacy, r#"{"gone":{},"kept":{}}"#).unwrap();

        assert_eq!(
            erase(&dir, &mut index, "gone").unwrap(),
            Erased {
                devices: 1,
                pings: 2,
                tickets: 1
            }
        );
        let reloaded = Index::load(&dir, NOW);
        assert_eq!(reloaded.devices().keys().collect::<Vec<_>>(), ["kept"]);
        assert_eq!(list_tickets(&dir), ["DO-2"]);
        for path in [pings_file(&dir, NOW), legacy] {
            let text = std::fs::read_to_string(path).unwrap();
            assert!(!text.contains("gone") && text.contains("kept"), "{text}");
        }
        assert!(erase(&dir, &mut index, "gone").unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
