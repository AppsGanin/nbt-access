use crate::{
    contracts::{Access, DeviceError, Target},
    storage,
};
use std::path::Path;

pub fn check(path: &str, expected: &Target, erase: bool) -> Result<Access, DeviceError> {
    let root = Path::new(path);
    tools(erase)?;
    let actual = storage::identify(root);
    storage::recheck(expected, actual).map_err(|_| DeviceError::MediaChanged)?;
    let meta = std::fs::metadata(root).map_err(|e| {
        if e.kind() == std::io::ErrorKind::PermissionDenied {
            DeviceError::PermissionDenied
        } else {
            DeviceError::Unavailable
        }
    })?;
    if !meta.is_dir() {
        return Err(DeviceError::Unavailable);
    }
    platform(expected, erase)
}
#[cfg(unix)]
fn executable(file: &str) -> Result<(), DeviceError> {
    let path = std::ffi::CString::new(file).map_err(|_| DeviceError::Unavailable)?;
    if unsafe { libc::access(path.as_ptr(), libc::X_OK) } == 0 {
        return Ok(());
    }
    Err(if Path::new(file).exists() {
        DeviceError::PermissionDenied
    } else {
        DeviceError::MissingTool
    })
}
#[cfg(target_os = "macos")]
fn tools(_: bool) -> Result<(), DeviceError> {
    executable("/usr/sbin/diskutil")
}
#[cfg(target_os = "macos")]
fn platform(target: &Target, erase: bool) -> Result<Access, DeviceError> {
    let node = std::ffi::CString::new(format!("/dev/{}", target.device))
        .map_err(|_| DeviceError::Unavailable)?;
    if erase && unsafe { libc::access(node.as_ptr(), libc::W_OK) } != 0 {
        return Ok(Access::AuthorizationRequired);
    }
    Ok(Access::Ready)
}
#[cfg(target_os = "linux")]
fn tools(erase: bool) -> Result<(), DeviceError> {
    executable("/usr/bin/lsblk")?;
    executable("/usr/bin/udisksctl")?;
    if erase {
        executable("/usr/bin/pkexec")?;
    }
    Ok(())
}
#[cfg(target_os = "linux")]
fn platform(_: &Target, _: bool) -> Result<Access, DeviceError> {
    Ok(if unsafe { libc::geteuid() } == 0 {
        Access::Ready
    } else {
        Access::AuthorizationRequired
    })
}
#[cfg(windows)]
fn platform(_: &Target, erase: bool) -> Result<Access, DeviceError> {
    #[link(name = "shell32")]
    extern "system" {
        fn IsUserAnAdmin() -> i32;
    }
    Ok(if erase && unsafe { IsUserAnAdmin() } == 0 {
        Access::AuthorizationRequired
    } else {
        Access::Ready
    })
}
#[cfg(windows)]
fn tools(_: bool) -> Result<(), DeviceError> {
    if Path::new(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe").is_file() {
        Ok(())
    } else {
        Err(DeviceError::MissingTool)
    }
}
#[cfg(all(test, unix))]
mod tests {
    use super::*;
    #[test]
    fn absent_utility_is_distinct_from_permission_denied() {
        assert!(matches!(
            executable("/dev/null/nonexistent-tool"),
            Err(DeviceError::MissingTool)
        ));
        assert!(matches!(
            executable("/dev/null"),
            Err(DeviceError::PermissionDenied)
        ));
    }
}
