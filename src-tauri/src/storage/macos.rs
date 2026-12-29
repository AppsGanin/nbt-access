use super::Target;
use crate::i18n::tr;
use crate::probe::Probe;
use crate::volume::{info, physical_target};
use plist::Dictionary;
use std::{
    path::{Path, PathBuf},
    process::Command,
};

fn text<'a>(dict: &'a Dictionary, key: &str) -> Option<&'a str> {
    dict.get(key)?.as_string()
}
fn flag(dict: &Dictionary, key: &str) -> Option<bool> {
    dict.get(key)?.as_boolean()
}
fn whole_id(device: &str) -> bool {
    device
        .strip_prefix("disk")
        .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) && s != "0")
}

pub(super) fn identify(path: &Path) -> Option<Target> {
    if path.parent() != Some(Path::new("/Volumes")) {
        return None;
    }
    let part = info(path)?;
    if text(&part, "MountPoint")? != path.to_str()? || flag(&part, "WritableVolume") != Some(true) {
        return None;
    }
    let is_apfs = text(&part, "FilesystemName") == Some("APFS");
    let (device, partition_id) = physical_target(&part)?;
    if !whole_id(&device) {
        return None;
    }
    let whole = info(Path::new(&device))?;
    if flag(&whole, "WholeDisk") != Some(true)
        || flag(&whole, "Internal") != Some(false)
        || flag(&whole, "RemovableMedia") != Some(true)
        || flag(&whole, "WritableMedia") != Some(true)
        || text(&whole, "BusProtocol")? != "USB"
        || text(&whole, "DeviceIdentifier")? != device
    {
        return None;
    }
    // Do not erase an entire disk when a sibling partition could contain other data.
    let listing = Command::new("/usr/sbin/diskutil")
        .args(["list", "-plist", &device])
        .probe()
        .ok()?;
    if !listing.status.success() {
        return None;
    }
    let list: Dictionary = plist::from_bytes(&listing.stdout).ok()?;
    let disks = list.get("AllDisksAndPartitions")?.as_array()?;
    let disk = disks.first()?.as_dictionary()?;
    if text(disk, "DeviceIdentifier")? != device {
        return None;
    }
    let partitions = disk.get("Partitions")?.as_array()?;
    if partitions.len() != 1 {
        crate::probe::report(crate::contracts::VolumeIssue::Partitions);
    }
    if partitions.len() != 1
        || text(partitions[0].as_dictionary()?, "DeviceIdentifier")? != partition_id
    {
        return None;
    }
    if is_apfs {
        // APFS has a synthesized container; erase only when it exposes one volume.
        let container = text(&part, "ParentWholeDisk")?;
        let listing = Command::new("/usr/sbin/diskutil")
            .args(["list", "-plist", container])
            .probe()
            .ok()?;
        if !listing.status.success() {
            return None;
        }
        let list: Dictionary = plist::from_bytes(&listing.stdout).ok()?;
        let disks = list.get("AllDisksAndPartitions")?.as_array()?;
        let container_disk = disks.first()?.as_dictionary()?;
        let volumes = container_disk.get("APFSVolumes")?.as_array()?;
        if volumes.len() != 1 {
            crate::probe::report(crate::contracts::VolumeIssue::Partitions);
        }
        if volumes.len() != 1
            || volumes[0]
                .as_dictionary()?
                .get("DeviceIdentifier")?
                .as_string()?
                != text(&part, "DeviceIdentifier")?
        {
            return None;
        }
    }
    let uuid = text(&part, "VolumeUUID").or_else(|| text(&part, "DiskUUID"))?;
    if uuid.is_empty() {
        return None;
    }
    let size = whole.get("TotalSize")?.as_unsigned_integer()?;
    Some(Target {
        device,
        identity: format!("{}:{}:{}", uuid, partition_id, text(&whole, "MediaName")?),
        size,
    })
}

pub(super) fn erase(target: &Target) -> Result<PathBuf, String> {
    let device = &target.device;
    if !whole_id(device) {
        return Err(tr("Неизвестный диск", "Unknown disk"));
    }
    let status = Command::new("/usr/sbin/diskutil")
        .args(["eraseDisk", "MS-DOS FAT32", "NBTUSB", "MBRFormat", device])
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(tr(
            "diskutil не завершил форматирование. Проверьте диск и права доступа.",
            "diskutil did not finish formatting. Check the disk and access rights.",
        ));
    }
    for _ in 0..40 {
        if let Some(mount) = verified(device) {
            return Ok(mount);
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    Err(tr(
        "Диск был стёрт, но подтвердить MBR и FAT32 не удалось.",
        "The disk was erased, but MBR and FAT32 could not be verified.",
    ))
}
fn verified(device: &str) -> Option<PathBuf> {
    let whole = info(Path::new(device))?;
    let part = info(Path::new(&format!("{device}s1")))?;
    let valid = text(&whole, "Content") == Some("FDisk_partition_scheme")
        && text(&part, "ParentWholeDisk") == Some(device)
        && text(&part, "VolumeName") == Some("NBTUSB")
        && ["FilesystemName", "FilesystemUserVisibleName"]
            .iter()
            .any(|key| {
                text(&part, key).is_some_and(|fs| fs.to_ascii_uppercase().contains("FAT32"))
            });
    if !valid {
        return None;
    }
    text(&part, "MountPoint")
        .filter(|mount| !mount.is_empty())
        .map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restricts_device_names() {
        for name in ["disk0", "disk", "disk1s1", "/dev/disk1", "-force"] {
            assert!(!whole_id(name))
        }
        assert!(whole_id("disk12"))
    }
}

#[cfg(test)]
#[test]
#[ignore = "Creates and detaches a private macOS disk image"]
fn format_private_image() {
    struct Image {
        dir: std::path::PathBuf,
        device: Option<String>,
    }
    impl Drop for Image {
        fn drop(&mut self) {
            if let Some(id) = &self.device {
                if !Command::new("/usr/bin/hdiutil")
                    .args(["detach", id])
                    .status()
                    .is_ok_and(|s| s.success())
                {
                    return;
                }
            }
            let _ = std::fs::remove_file(self.dir.join("test.dmg"));
            let _ = std::fs::remove_dir(&self.dir);
        }
    }
    let dir = std::env::temp_dir().join(format!("nbt-image-{}", std::process::id()));
    std::fs::DirBuilder::new().create(&dir).unwrap();
    let mut image = Image { dir, device: None };
    let file = image.dir.join("test.dmg");
    assert!(Command::new("/usr/bin/hdiutil")
        .args(["create", "-size", "512m", "-layout", "NONE", "-type", "UDIF"])
        .arg(&file)
        .status()
        .unwrap()
        .success());
    let attach = Command::new("/usr/bin/hdiutil")
        .args(["attach", "-nomount", "-plist"])
        .arg(file)
        .output()
        .unwrap();
    assert!(attach.status.success());
    let result: Dictionary = plist::from_bytes(&attach.stdout).unwrap();
    let entries = result["system-entities"].as_array().unwrap();
    let dev = entries[0].as_dictionary().unwrap()["dev-entry"]
        .as_string()
        .unwrap();
    image.device = Some(dev.into());
    assert_eq!(entries.len(), 1);
    let id = dev.strip_prefix("/dev/").unwrap();
    let disk = info(Path::new(id)).unwrap();
    assert_eq!(text(&disk, "BusProtocol"), Some("Disk Image"));
    assert_eq!(flag(&disk, "WholeDisk"), Some(true));
    assert_eq!(
        disk["TotalSize"].as_unsigned_integer(),
        Some(512 * 1024 * 1024)
    );
    let mount = erase(&Target {
        device: id.into(),
        identity: "temporary image".into(),
        size: 512 * 1024 * 1024,
    })
    .unwrap();
    assert!(mount.is_dir());
    crate::patch::write_to_root(&mount).unwrap();
    let written = std::fs::read(mount.join(crate::patch::FILENAME)).unwrap();
    assert_eq!(written.len(), crate::patch::SIZE);
    assert_eq!(crate::patch::hash(&written), crate::patch::SHA256);
}
