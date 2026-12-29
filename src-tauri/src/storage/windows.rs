use super::Target;
use crate::i18n::tr;
use crate::probe::Probe;
use base64::{engine::general_purpose::STANDARD, Engine};
use std::{
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

const CHECK: &str = r#"
$ErrorActionPreference='Stop'
$p=Get-Partition -DriveLetter $letter
$d=$p | Get-Disk
if($d.NumberOfPartitions -gt 1){exit 41}
if($d.Size -gt 32GB -or $d.Size -lt 256MB){exit 42}
if($d.BusType -ne 'USB' -or $d.IsBoot -or $d.IsSystem -or $d.IsReadOnly -or $d.IsOffline -or
   $p.IsBoot -or $p.IsSystem -or $p.IsReadOnly -or $d.NumberOfPartitions -ne 1 -or
   $d.Size -gt 32GB -or $d.Size -lt 256MB -or [string]::IsNullOrWhiteSpace($d.UniqueId)){exit 2}
$v=Get-Volume -DriveLetter $letter
if($v.DriveType -ne 'Removable'){exit 3}
$id="$($d.Number):$($d.UniqueId):$($d.Size):$($v.UniqueId)"
$hash=[BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash([Text.Encoding]::UTF8.GetBytes($id))).Replace('-','')
"#;
fn shell() -> Command {
    let mut c = Command::new(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe");
    c.creation_flags(0x08000000)
        .args(["-NoProfile", "-NonInteractive", "-Command"]);
    c
}
pub(super) fn identify(path: &Path) -> Option<Target> {
    inspect(path).map(|(target, _)| target)
}
pub(super) fn inspect(path: &Path) -> Option<(Target, String)> {
    let letter = path.to_str()?.strip_suffix(":\\")?;
    if letter.len() != 1 || !letter.as_bytes()[0].is_ascii_alphabetic() {
        return None;
    }
    let script = format!(
        "$letter='{letter}'\n{CHECK}\nWrite-Output \"$hash $($d.Size) $($d.PartitionStyle)\""
    );
    let out = shell().arg(script).probe().ok()?;
    if !out.status.success() {
        match out.status.code() {
            Some(41) => crate::probe::report(crate::contracts::VolumeIssue::Partitions),
            Some(42) => crate::probe::report(crate::contracts::VolumeIssue::Size),
            _ => {}
        }
        return None;
    }
    let result = String::from_utf8(out.stdout).ok()?;
    let (identity, size) = result.trim().split_once(' ')?;
    let (size, scheme) = size.split_once(' ')?;
    if identity.len() != 64 || !identity.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some((
        Target {
            device: letter.into(),
            identity: identity.into(),
            size: size.parse().ok()?,
        },
        scheme.to_string(),
    ))
}

const ERASE: &str = r#"
if ($hash -ne $expected){exit 4}
function Get-SelectedDisk {
  $current=Get-Disk -Number $d.Number
  if ($current.UniqueId -ne $d.UniqueId -or $current.Size -ne $d.Size -or $current.IsBoot -or $current.IsSystem -or $current.BusType -ne 'USB'){exit 6}
  return $current
}
Get-SelectedDisk | Clear-Disk -RemoveData -Confirm:$false
Get-SelectedDisk | Initialize-Disk -PartitionStyle MBR
$new=Get-SelectedDisk | New-Partition -UseMaximumSize -AssignDriveLetter
$volume=$new | Format-Volume -FileSystem FAT32 -NewFileSystemLabel NBTUSB -Force -Confirm:$false
if ($volume.FileSystem -ne 'FAT32' -or (Get-SelectedDisk).PartitionStyle -ne 'MBR'){exit 5}
"#;
fn ps_string(value: &str) -> String {
    value.replace('\'', "''")
}

pub(super) fn erase(target: &Target) -> Result<PathBuf, String> {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let status_path = std::env::temp_dir().join(format!(
        "nbt-access-mount-{}-{nonce}.txt",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&status_path);
    let code = format!(
        "$letter='{}'\n$expected='{}'\n$nbtStatusPath='{}'\n{CHECK}\n{ERASE}\n[IO.File]::WriteAllText($nbtStatusPath, [string]$volume.DriveLetter)",
        target.device,
        target.identity,
        ps_string(&status_path.to_string_lossy())
    );
    let encoded = STANDARD.encode(
        code.encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>(),
    );
    let command=format!("$ErrorActionPreference='Stop'; $p=Start-Process -FilePath (Join-Path $PSHOME 'powershell.exe') -ArgumentList '-NoProfile -NonInteractive -EncodedCommand {encoded}' -Verb RunAs -Wait -PassThru;exit $p.ExitCode");
    let status = shell().arg(command).status().map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(tr(
            "Операция отменена или не удалось проверить диск. Проверьте разделы перед повтором.",
            "The operation was cancelled or the disk could not be verified. Check the partitions and try again.",
        ));
    }
    let letter = std::fs::read_to_string(&status_path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| s.len() == 1 && s.as_bytes()[0].is_ascii_alphabetic());
    let _ = std::fs::remove_file(&status_path);
    let Some(letter) = letter else {
        return Err(tr(
            "Диск отформатирован, но Windows не сообщила букву нового тома. Проверьте флешку в Проводнике.",
            "The disk was formatted, but Windows did not report the new volume letter. Check the drive in Explorer.",
        ));
    };
    let mount = PathBuf::from(format!("{letter}:\\"));
    for _ in 0..40 {
        if mount.is_dir() {
            return Ok(mount);
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    Err(tr(
        "Диск отформатирован, но новый том NBTUSB не появился.",
        "The disk was formatted, but the new NBTUSB volume did not appear.",
    ))
}
