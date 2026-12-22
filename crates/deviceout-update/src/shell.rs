use std::ffi::OsString;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use windows::core::{Interface, Result, BSTR};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IDispatch, IServiceProvider,
    CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{
    IShellBrowser, IShellDispatch2, IShellFolderViewDual, IShellWindows, SID_STopLevelBrowser,
    ShellWindows, CSIDL_DESKTOP, SVGIO_BACKGROUND, SWC_DESKTOP, SWFO_NEEDDISPATCH,
};

const PATIENCE: Duration = Duration::from_secs(5);

/// 经资源管理器启动 不带管理员权限
pub(crate) fn open(program: &Path, args: &[OsString]) -> bool {
    let program = program.to_string_lossy().into_owned();
    let args = command_line(args);
    let (done, outcome) = mpsc::channel();
    let started = std::thread::Builder::new()
        .name("deviceout-shell".into())
        .spawn(move || {
            let ready = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            let _ = done.send(unsafe { ask_explorer(&program, &args) }.is_ok());
            if ready.is_ok() {
                unsafe { CoUninitialize() };
            }
        });
    started.is_ok() && outcome.recv_timeout(PATIENCE).unwrap_or(false)
}

unsafe fn ask_explorer(program: &str, args: &str) -> Result<()> {
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        let desktop = windows.FindWindowSW(
            &VARIANT::from(CSIDL_DESKTOP as i32),
            &VARIANT::default(),
            SWC_DESKTOP,
            &mut 0,
            SWFO_NEEDDISPATCH,
        )?;
        let browser: IShellBrowser = desktop
            .cast::<IServiceProvider>()?
            .QueryService(&SID_STopLevelBrowser)?;
        let view: IDispatch = browser
            .QueryActiveShellView()?
            .GetItemObject(SVGIO_BACKGROUND)?;
        let shell: IShellDispatch2 = view.cast::<IShellFolderViewDual>()?.Application()?.cast()?;
        let unset = VARIANT::default();
        shell.ShellExecute(
            &BSTR::from(program),
            &VARIANT::from(args),
            &unset,
            &unset,
            &unset,
        )
    }
}

fn command_line(args: &[OsString]) -> String {
    let quoted: Vec<_> = args
        .iter()
        .map(|arg| match arg.to_string_lossy() {
            arg if arg.contains(' ') => format!("\"{arg}\""),
            arg => arg.into_owned(),
        })
        .collect();
    quoted.join(" ")
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    #[test]
    fn every_argument_stays_in_one_piece() {
        let args = [
            "C:\\Program Files\\DeviceOut.vst3".into(),
            "--check-now".into(),
        ];
        assert_eq!(
            command_line(&args),
            "\"C:\\Program Files\\DeviceOut.vst3\" --check-now"
        );
    }

    #[test]
    fn a_program_opened_by_explorer_gets_its_arguments() {
        let mark = std::env::temp_dir().join(format!("deviceout shell {}", std::process::id()));
        let _ = std::fs::remove_dir(&mark);
        let cmd = Path::new("C:\\Windows\\System32\\cmd.exe");
        let args = ["/c".into(), "mkdir".into(), mark.clone().into_os_string()];
        if !open(cmd, &args) {
            eprintln!("no desktop to ask");
            return;
        }
        let deadline = Instant::now() + PATIENCE;
        while !mark.is_dir() {
            assert!(Instant::now() < deadline, "{}", mark.display());
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = std::fs::remove_dir(&mark);
    }
}
