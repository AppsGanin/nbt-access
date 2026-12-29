use crate::probe::Probe;
use std::path::Path;
use std::process::Command;

#[derive(Default)]
pub struct Details {
    pub scheme: Option<String>,
    pub filesystem: Option<String>,
}

pub(crate) fn scheme(raw: &str) -> Option<String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "mbr" | "dos" | "fdisk_partition_scheme" => Some("MBR".into()),
        "gpt" | "guid_partition_scheme" => Some("GPT".into()),
        "apm" | "mac" | "apple_partition_scheme" => Some("APM".into()),
        _ => None,
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn physical_target(part: &plist::Dictionary) -> Option<(String, String)> {
    if part.get("FilesystemName").and_then(plist::Value::as_string) != Some("APFS") {
        return Some((
            part.get("ParentWholeDisk")?.as_string()?.to_string(),
            part.get("DeviceIdentifier")?.as_string()?.to_string(),
        ));
    }
    let stores = part.get("APFSPhysicalStores")?.as_array()?;
    if stores.len() != 1 {
        return None;
    }
    let store = stores[0]
        .as_dictionary()?
        .get("APFSPhysicalStore")?
        .as_string()?;
    let physical_part = info(Path::new(store))?;
    Some((
        physical_part
            .get("ParentWholeDisk")?
            .as_string()?
            .to_string(),
        store.to_string(),
    ))
}

#[cfg(target_os = "macos")]
fn is_disk_image_info(info: &plist::Dictionary) -> bool {
    info.get("BusProtocol").and_then(plist::Value::as_string) == Some("Disk Image")
}

/// Mounted disk images (for example the app's own DMG) are removable to
/// sysinfo, but they are read-only and must never appear in the USB picker.
#[cfg(target_os = "macos")]
pub fn is_disk_image(path: &Path) -> bool {
    info(path).is_some_and(|info| is_disk_image_info(&info))
}

#[cfg(not(target_os = "macos"))]
pub fn is_disk_image(_path: &Path) -> bool {
    false
}

#[cfg(target_os = "macos")]
pub fn details(path: &Path) -> Option<Details> {
    let partition = info(path)?;
    let filesystem = partition
        .get("FilesystemName")
        .and_then(plist::Value::as_string)
        .map(String::from);
    let (physical_disk, _) = physical_target(&partition)?;
    let scheme =
        info(Path::new(&physical_disk)).and_then(|disk| scheme(disk.get("Content")?.as_string()?));
    Some(Details { scheme, filesystem })
}

#[cfg(target_os = "linux")]
pub fn details(path: &Path) -> Option<Details> {
    let out = Command::new("lsblk")
        .args([
            "--json",
            "--list",
            "--output",
            "MOUNTPOINT,PTTYPE,FSVER,FSTYPE",
        ])
        .probe()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let list: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let mount = path.to_str()?;
    let entry = list["blockdevices"]
        .as_array()?
        .iter()
        .find(|item| item["mountpoint"].as_str() == Some(mount))?;
    let filesystem =
        (entry["fstype"] == "vfat" && entry["fsver"] == "FAT32").then(|| String::from("FAT32"));
    Some(Details {
        scheme: entry["pttype"].as_str().and_then(scheme),
        filesystem,
    })
}

#[cfg(target_os = "windows")]
pub fn details(path: &Path) -> Option<Details> {
    let letter = path.to_str()?.strip_suffix(":\\")?;
    if letter.len() != 1 || !letter.as_bytes()[0].is_ascii_alphabetic() {
        return None;
    }
    use std::os::windows::process::CommandExt;
    let out = Command::new("powershell.exe")
        .creation_flags(0x08000000)
        .args(["-NoProfile", "-NonInteractive", "-Command"])
        .arg(format!(
            "(Get-Partition -DriveLetter {letter} | Get-Disk).PartitionStyle.ToString()"
        ))
        .probe()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(Details {
        scheme: scheme(&String::from_utf8_lossy(&out.stdout)),
        filesystem: None,
    })
}

#[cfg(target_os = "macos")]
pub(crate) fn info(target: &Path) -> Option<plist::Dictionary> {
    let out = Command::new("/usr/sbin/diskutil")
        .args(["info", "-plist"])
        .arg(target)
        .probe()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    plist::from_bytes(&out.stdout).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "macos")]
    #[test]
    fn recognizes_mounted_disk_images() {
        let mut info = plist::Dictionary::new();
        info.insert("BusProtocol".into(), "Disk Image".into());
        assert!(is_disk_image_info(&info));
        info.insert("BusProtocol".into(), "USB".into());
        assert!(!is_disk_image_info(&info));
    }

    #[test]
    fn normalizes_partition_tables() {
        for raw in ["FDisk_partition_scheme", "dos", "MBR\r\n"] {
            assert_eq!(scheme(raw).as_deref(), Some("MBR"));
        }
        assert_eq!(scheme("GUID_partition_scheme").as_deref(), Some("GPT"));
        assert_eq!(scheme("mac").as_deref(), Some("APM"));
        assert_eq!(scheme("RAW"), None);
    }
}
