use crate::{
    contracts::DeviceError,
    storage::{self, Target},
};
use std::{
    path::Path,
    process::{Command, Output},
    time::{Duration, Instant},
};
fn command_error(e: std::io::Error) -> DeviceError {
    match e.kind() {
        std::io::ErrorKind::NotFound => DeviceError::MissingTool,
        std::io::ErrorKind::PermissionDenied => DeviceError::PermissionDenied,
        std::io::ErrorKind::TimedOut => DeviceError::Timeout,
        std::io::ErrorKind::ResourceBusy => DeviceError::DeviceBusy,
        _ => DeviceError::EjectFailed,
    }
}
fn check(output: std::io::Result<Output>) -> Result<(), DeviceError> {
    let out = output.map_err(command_error)?;
    if out.status.success() {
        return Ok(());
    }
    // Numeric codes from our PowerShell wrapper, plus stable UDisks DBus errors.
    #[cfg(windows)]
    match out.status.code() {
        Some(3) => return Err(DeviceError::MediaChanged),
        Some(5) => return Err(DeviceError::PermissionDenied),
        Some(32 | 33 | 170) => return Err(DeviceError::DeviceBusy),
        Some(1223) => return Err(DeviceError::Cancelled),
        _ => {}
    }
    let message = format!(
        "{} {}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    )
    .to_lowercase();
    Err(
        if message.contains("notauthorizeddismissed")
            || message.contains("cancelled")
            || message.contains("canceled")
        {
            DeviceError::Cancelled
        } else if message.contains("busy")
            || message.contains("in use")
            || message.contains("dissented")
        {
            DeviceError::DeviceBusy
        } else if message.contains("denied")
            || message.contains("not authorized")
            || message.contains("notauthorized")
            || message.contains("not permitted")
        {
            DeviceError::PermissionDenied
        } else {
            DeviceError::EjectFailed
        },
    )
}

pub fn volume(path: &str, expected: &Target) -> Result<String, DeviceError> {
    // Resolve again inside the operation lock. Never trust a stale drive letter.
    let actual = storage::identify(Path::new(path));
    storage::recheck(expected, actual).map_err(|_| DeviceError::MediaChanged)?;
    let device = expected.device();

    #[cfg(target_os = "macos")]
    let output = Command::new("/usr/sbin/diskutil")
        .env("LC_ALL", "C")
        .args(["eject", device])
        .output();
    #[cfg(target_os = "linux")]
    let output = {
        use crate::probe::Probe;
        let partition = format!("{device}1");
        let unmount = Command::new("/usr/bin/udisksctl")
            .env("LC_ALL", "C")
            .args(["unmount", "-b", &partition])
            .output();
        check(unmount)?;
        // Unmounting invalidates the mount path. Recheck the disk serial before power-off.
        let serial = Command::new("/usr/bin/lsblk")
            .args(["-dnro", "SERIAL", device])
            .probe()
            .map_err(command_error)?;
        if !serial.status.success()
            || !expected.matches_serial(String::from_utf8_lossy(&serial.stdout).trim())
        {
            return Err(DeviceError::MediaChanged);
        }
        Command::new("/usr/bin/udisksctl")
            .env("LC_ALL", "C")
            .args(["power-off", "-b", device])
            .output()
    };
    #[cfg(target_os = "windows")]
    let output = {
        use std::os::windows::process::CommandExt;
        if device.len() != 1 || !device.as_bytes()[0].is_ascii_alphabetic() {
            return Err(DeviceError::MediaChanged);
        }
        let script=format!("try {{ $ErrorActionPreference='Stop'; $shell = New-Object -ComObject Shell.Application; $item = $shell.Namespace(17).ParseName('{device}:'); if (-not $item) {{ exit 3 }}; $item.InvokeVerb('Eject') }} catch {{ $code=$_.Exception.HResult -band 65535; if($code -in 5,32,33,170,1223){{exit $code}};exit 1 }}");
        Command::new(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .creation_flags(0x08000000)
            .output()
    };
    check(output)?;
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        let mounted = sysinfo::Disks::new_with_refreshed_list();
        if !mounted
            .list()
            .iter()
            .any(|d| d.mount_point() == Path::new(path))
        {
            return Ok(crate::i18n::tr("Флешка извлечена.", "USB drive ejected."));
        }
        std::thread::sleep(std::time::Duration::from_millis(400));
    }
    Err(DeviceError::Timeout)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinct_system_errors() {
        assert!(matches!(
            command_error(std::io::ErrorKind::NotFound.into()),
            DeviceError::MissingTool
        ));
        assert!(matches!(
            command_error(std::io::ErrorKind::PermissionDenied.into()),
            DeviceError::PermissionDenied
        ));
        assert!(matches!(
            command_error(std::io::ErrorKind::ResourceBusy.into()),
            DeviceError::DeviceBusy
        ));
    }
    #[cfg(unix)]
    #[test]
    fn system_refusal() {
        use std::os::unix::process::ExitStatusExt;
        let failure = |reason: &str| {
            check(Ok(Output {
                status: std::process::ExitStatus::from_raw(256),
                stderr: reason.as_bytes().to_vec(),
                stdout: vec![],
            }))
        };
        assert!(matches!(
            failure("DeviceBusy"),
            Err(DeviceError::DeviceBusy)
        ));
        assert!(matches!(
            failure("NotAuthorizedDismissed: cancelled"),
            Err(DeviceError::Cancelled)
        ));
        assert!(matches!(
            failure("permission denied"),
            Err(DeviceError::PermissionDenied)
        ));
    }
}
