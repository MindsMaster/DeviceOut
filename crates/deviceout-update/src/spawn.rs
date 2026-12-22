use std::process::{Command, Stdio};

use crate::{paths, Task};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocked {
    NotInstalled,
    HostElevated,
    Failed,
}

pub fn updater_blocked() -> Option<Blocked> {
    if !paths::updater_exe().is_file() {
        return Some(Blocked::NotInstalled);
    }
    // 用户可写路径不随提权宿主执行
    uac_elevated().then_some(Blocked::HostElevated)
}

pub fn spawn_updater(task: &Task) -> Result<(), Blocked> {
    if let Some(blocked) = updater_blocked() {
        return Err(blocked);
    }
    let mut cmd = Command::new(paths::updater_exe());
    cmd.args(task.args())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.spawn().map(drop).map_err(|_| Blocked::Failed)
}

#[cfg(windows)]
fn uac_elevated() -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        GetTokenInformation, TokenElevationType, TokenElevationTypeFull, TOKEN_ELEVATION_TYPE,
        TOKEN_QUERY,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    let mut token: HANDLE = std::ptr::null_mut();
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return false;
    }
    let mut kind: TOKEN_ELEVATION_TYPE = 0;
    let mut len = 0u32;
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenElevationType,
            (&mut kind as *mut TOKEN_ELEVATION_TYPE).cast(),
            size_of::<TOKEN_ELEVATION_TYPE>() as u32,
            &mut len,
        )
    };
    unsafe { CloseHandle(token) };
    ok != 0 && kind == TokenElevationTypeFull
}

#[cfg(not(windows))]
fn uac_elevated() -> bool {
    false
}
