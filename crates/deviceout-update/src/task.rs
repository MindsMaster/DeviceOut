use std::ffi::OsString;
use std::path::PathBuf;

use crate::valid_bundle_path;

const CHECK_NOW: &str = "--check-now";
const APPLY_PENDING: &str = "--apply-pending";
const SEND_OUTBOX: &str = "--send-outbox";
const PING: &str = "--ping";
const PLUGIN_VERSION: &str = "--plugin-version";

/// 参数拼写须兼容已发布的插件和更新器 两者可能不同版本
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Task {
    Check { bundle: PathBuf, now: bool },
    ApplyPending,
    SendOutbox,
    Ping { plugin_version: Option<String> },
}

impl Task {
    pub fn args(&self) -> Vec<OsString> {
        match self {
            Self::Check { bundle, now } => {
                let mut args = vec![bundle.into()];
                if *now {
                    args.push(CHECK_NOW.into());
                }
                args
            }
            Self::ApplyPending => vec![APPLY_PENDING.into()],
            Self::SendOutbox => vec![SEND_OUTBOX.into()],
            Self::Ping { plugin_version } => {
                let mut args = vec![PING.into()];
                if let Some(version) = plugin_version {
                    args.push(PLUGIN_VERSION.into());
                    args.push(version.into());
                }
                args
            }
        }
    }

    pub fn parse(args: &[OsString]) -> Option<Self> {
        let has = |flag: &str| args.iter().any(|a| a == flag);
        if has(PING) {
            let plugin_version = args
                .windows(2)
                .find(|w| w[0] == PLUGIN_VERSION)
                .and_then(|w| w[1].to_str())
                .map(str::to_string);
            return Some(Self::Ping { plugin_version });
        }
        if has(SEND_OUTBOX) {
            return Some(Self::SendOutbox);
        }
        if has(APPLY_PENDING) {
            return Some(Self::ApplyPending);
        }
        let bundle = args
            .iter()
            .find(|a| !a.to_string_lossy().starts_with("--"))
            .map(PathBuf::from)
            .filter(|p| valid_bundle_path(p))?;
        Some(Self::Check {
            bundle,
            now: has(CHECK_NOW),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundle() -> PathBuf {
        std::env::temp_dir().join("DeviceOut.vst3")
    }

    #[test]
    fn every_task_survives_the_command_line() {
        for task in [
            Task::Check {
                bundle: bundle(),
                now: false,
            },
            Task::Check {
                bundle: bundle(),
                now: true,
            },
            Task::ApplyPending,
            Task::SendOutbox,
            Task::Ping {
                plugin_version: Some("1.2.0".into()),
            },
            Task::Ping {
                plugin_version: None,
            },
        ] {
            assert_eq!(Task::parse(&task.args()), Some(task));
        }
    }

    #[test]
    fn a_check_without_a_real_bundle_is_refused() {
        for args in [
            vec![],
            vec!["--check-now".into()],
            vec!["DeviceOut.vst3".into()],
            vec![std::env::temp_dir().into_os_string()],
        ] {
            assert_eq!(Task::parse(&args), None, "{args:?}");
        }
    }

    #[test]
    fn the_spellings_match_the_released_builds() {
        assert_eq!(Task::ApplyPending.args(), ["--apply-pending"]);
        assert_eq!(Task::SendOutbox.args(), ["--send-outbox"]);
        let ping = Task::Ping {
            plugin_version: Some("1.2.0".into()),
        };
        assert_eq!(ping.args(), ["--ping", "--plugin-version", "1.2.0"]);
        let check = Task::Check {
            bundle: bundle(),
            now: true,
        };
        assert_eq!(
            check.args(),
            [bundle().into_os_string(), "--check-now".into()]
        );
    }
}
