use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context, Result};

use deviceout_i18n::{current, fill, t, Lang};
use deviceout_update::paths;

use crate::logutil;

/// 安装包的完成提示未关时 setup.exe 仍被占用
const ERROR_SHARING_VIOLATION: i32 = 32;

pub fn apply_pending() -> Result<()> {
    let Some(manifest) = deviceout_update::pending_ready() else {
        logutil::log("apply: no valid pending");
        return Ok(());
    };

    let bundle = PathBuf::from(&manifest.bundle_path);
    if !deviceout_update::valid_bundle_path(&bundle)
        || !deviceout_update::bundle_dll(&bundle).is_file()
    {
        let _ = deviceout_update::clear_pending();
        bail!(
            "pending manifest names no installed bundle: {}",
            manifest.bundle_path
        );
    }
    if !wait_until_unlocked(&bundle, &manifest.version) {
        logutil::log("apply: user cancelled while locked");
        return Ok(());
    }

    if let Err(e) = launch_setup(&bundle) {
        let mut state = deviceout_update::load_state();
        state.last_install_error = Some(format!("{e:#}"));
        let _ = deviceout_update::save_state(&state);
        alert(
            &fill(t().updater_failed, &[("error", &format!("{e:#}"))]),
            false,
        );
        return Err(e);
    }
    logutil::log(&format!(
        "apply: launched {} for {}",
        manifest.version,
        bundle.display()
    ));
    Ok(())
}

pub fn settle_pending() {
    let Some(manifest) = deviceout_update::read_manifest() else {
        return;
    };
    if !deviceout_update::pending_installed(&manifest) {
        return;
    }
    match deviceout_update::clear_pending() {
        Ok(()) => {}
        Err(e) if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION) => {
            logutil::log("settle: installer still open, left for the next start");
            return;
        }
        Err(e) => {
            logutil::log(&format!("settle: {e}"));
            return;
        }
    }
    let mut state = deviceout_update::load_state();
    state.last_install_error = None;
    let _ = deviceout_update::save_state(&state);
    logutil::log(&format!("settle: installed {}", manifest.version));
}

fn launch_setup(bundle: &Path) -> Result<()> {
    let log_path = paths::appdata_dir().join("inno-setup.log");
    Command::new(paths::pending_setup_path())
        .args(setup_args(bundle, &log_path, current()))
        .spawn()
        .context("start the installer")?;
    Ok(())
}

fn setup_args(bundle: &Path, log_path: &Path, lang: Lang) -> Vec<String> {
    vec![
        "/SILENT".into(),
        "/NORESTART".into(),
        "/NOCLOSEAPPLICATIONS".into(),
        "/UPDATE=1".into(),
        format!("/LANG={}", setup_language(lang)),
        format!("/DIR={}", bundle.display()),
        format!("/LOG={}", log_path.display()),
    ]
}

/// 与 deviceout.iss 的 [Languages] 名称一致
fn setup_language(lang: Lang) -> String {
    lang.tag().to_ascii_lowercase().replace('-', "_")
}

fn wait_until_unlocked(bundle: &Path, version: &str) -> bool {
    while deviceout_update::bundle_dll_locked(bundle) {
        if !alert(&fill(t().updater_close_host, &[("version", version)]), true) {
            return false;
        }
    }
    true
}

fn alert(text: &str, retry: bool) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;

        use windows_sys::Win32::UI::WindowsAndMessaging::{
            MessageBoxW, IDRETRY, MB_ICONINFORMATION, MB_OK, MB_RETRYCANCEL, MB_SETFOREGROUND,
            MB_TOPMOST,
        };

        let text_w: Vec<u16> = std::ffi::OsStr::new(text)
            .encode_wide()
            .chain(Some(0))
            .collect();
        let title: Vec<u16> = std::ffi::OsStr::new(t().updater_title)
            .encode_wide()
            .chain(Some(0))
            .collect();
        let flags = MB_SETFOREGROUND
            | MB_TOPMOST
            | MB_ICONINFORMATION
            | if retry { MB_RETRYCANCEL } else { MB_OK };
        let rc =
            unsafe { MessageBoxW(std::ptr::null_mut(), text_w.as_ptr(), title.as_ptr(), flags) };
        rc == IDRETRY || !retry
    }
    #[cfg(not(windows))]
    {
        let _ = (text, retry);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCRIPT: &str = include_str!("../../../packaging/deviceout.iss");

    #[test]
    fn the_installer_shows_progress_and_its_own_messages() {
        let args = setup_args(
            Path::new(r"C:\x\DeviceOut.vst3"),
            Path::new(r"C:\x\inno.log"),
            Lang::ZhHans,
        );
        assert_eq!(
            args,
            [
                "/SILENT",
                "/NORESTART",
                "/NOCLOSEAPPLICATIONS",
                "/UPDATE=1",
                "/LANG=zh_hans",
                r"/DIR=C:\x\DeviceOut.vst3",
                r"/LOG=C:\x\inno.log",
            ]
        );
    }

    #[test]
    fn every_language_exists_in_the_installer_script() {
        for lang in Lang::ALL {
            let name = setup_language(lang);
            assert!(SCRIPT.contains(&format!("Name: \"{name}\";")), "{name}");
            for key in ["Updated", "UpdaterBusy"] {
                assert!(SCRIPT.contains(&format!("\n{name}.{key}=")), "{name}.{key}");
            }
        }
    }
}
