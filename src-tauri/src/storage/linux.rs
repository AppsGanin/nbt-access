use super::Target;
use crate::i18n::tr;
use crate::probe::Probe;
use std::{
    path::{Path, PathBuf},
    process::Command,
};

pub(super) fn identify(path: &Path) -> Option<Target> {
    if !["/media", "/run/media", "/mnt"]
        .iter()
        .any(|base| path.starts_with(*base))
    {
        return None;
    }
    let out = Command::new("/usr/bin/lsblk")
        .args(["-bJpo", "PATH,TYPE,TRAN,RM,RO,SIZE,SERIAL,UUID,MOUNTPOINTS"])
        .probe()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let data: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    parse(&data, path)
}
fn parse(data: &serde_json::Value, path: &Path) -> Option<Target> {
    data["blockdevices"].as_array()?.iter().find_map(|disk| {
        let parts = disk["children"].as_array()?;
        if parts.len() > 1
            && parts.iter().any(|part| {
                part["mountpoints"]
                    .as_array()
                    .is_some_and(|paths| paths.iter().any(|p| p.as_str() == path.to_str()))
            })
        {
            crate::probe::report(crate::contracts::VolumeIssue::Partitions);
        }
        if disk["type"] != "disk"
            || disk["tran"] != "usb"
            || disk["rm"] != true
            || disk["ro"] != false
            || parts.len() != 1
        {
            return None;
        }
        let part = &parts[0];
        let device = disk["path"].as_str()?;
        let letters = device.strip_prefix("/dev/sd")?;
        if letters.is_empty()
            || !letters.bytes().all(|b| b.is_ascii_lowercase())
            || part["type"] != "part"
            || part["ro"] != false
            || part["path"] != format!("{device}1")
            || part["children"].is_array()
            || part["mountpoints"] != serde_json::json!([path.to_str()?])
        {
            return None;
        }
        let serial = disk["serial"].as_str()?;
        let uuid = part["uuid"].as_str()?;
        if serial.trim().is_empty() || uuid.is_empty() {
            return None;
        }
        Some(Target {
            device: device.into(),
            identity: format!("{serial}:{uuid}"),
            size: disk["size"].as_u64()?,
        })
    })
}

// Revalidate after the polkit prompt. Arguments stay separate from shell source.
const FORMAT: &str = r#"
set -eu
PATH=/usr/sbin:/usr/bin:/sbin:/bin
export PATH
d=$1
p=${1}1
for tool in lsblk findmnt umount parted udevadm mkfs.vfat blkid; do command -v "$tool" >/dev/null; done
check() {
    [ "$(lsblk -dnro TRAN "$d")" = usb ]
    [ "$(lsblk -dnro RM "$d")" = 1 ]
    [ "$(lsblk -dnbo SIZE "$d" | tr -d ' ')" = "$3" ]
    [ "$(lsblk -dnro SERIAL "$d"):$(lsblk -dnro UUID "$p")" = "$2" ]
    [ "$(lsblk -nrpo PATH "$d")" = "$(printf '%s\n%s' "$d" "$p")" ]
}
check "$@"
case "$(findmnt -rn -S "$p" -o TARGET)" in /media/*|/run/media/*|/mnt/*) ;; *) exit 2;; esac
umount "$p"
check "$@"
[ -z "$(lsblk -nrpo MOUNTPOINTS "$d" | tr -d '[:space:]')" ]
parted -s "$d" mklabel msdos mkpart primary fat32 1MiB 100%
udevadm settle --timeout=12
[ "$(lsblk -dnro SERIAL "$d")" = "${2%:*}" ]
[ "$(lsblk -dnro PKNAME "$p")" = "${d##*/}" ]
mkfs.vfat -F 32 -n NBTUSB "$p"
[ "$(blkid -p -s PTTYPE -o value "$d")" = dos ]
[ "$(blkid -p -s VERSION -o value "$p")" = FAT32 ]
"#;
fn mount_for(data: &serde_json::Value, partition: &str) -> Option<PathBuf> {
    fn find(node: &serde_json::Value, partition: &str) -> Option<String> {
        if node["path"].as_str() == Some(partition) {
            if let Some(mount) = node["mountpoints"]
                .as_array()
                .and_then(|items| items.iter().find_map(|item| item.as_str()))
                .filter(|mount| !mount.is_empty())
            {
                return Some(mount.to_string());
            }
            if let Some(mount) = node["mountpoint"]
                .as_str()
                .filter(|mount| !mount.is_empty())
            {
                return Some(mount.to_string());
            }
        }
        node["children"]
            .as_array()
            .and_then(|children| children.iter().find_map(|child| find(child, partition)))
    }
    data["blockdevices"]
        .as_array()
        .and_then(|disks| disks.iter().find_map(|disk| find(disk, partition)))
        .map(PathBuf::from)
}

fn mounted_path(partition: &str) -> Option<PathBuf> {
    let out = Command::new("/usr/bin/lsblk")
        .args(["-J", "-o", "PATH,MOUNTPOINTS"])
        .probe()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let data: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    mount_for(&data, partition).filter(|path| path.is_dir())
}

pub(super) fn erase(target: &Target) -> Result<PathBuf, String> {
    let status = Command::new("/usr/bin/pkexec")
        .args([
            "/bin/sh",
            "-c",
            FORMAT,
            "nbt-usb",
            &target.device,
            &target.identity,
            &target.size.to_string(),
        ])
        .status()
        .map_err(|e| {
            tr(
                &format!("Не удалось запустить pkexec: {e}"),
                &format!("Could not start pkexec: {e}"),
            )
        })?;
    if !status.success() {
        return Err(tr(
            "Операция отменена или не удалось проверить диск. Проверьте разделы перед повтором.",
            "The operation was cancelled or the disk could not be verified. Check the partitions and try again.",
        ));
    }
    let partition = format!("{}1", target.device);
    let _ = Command::new("/usr/bin/udisksctl")
        .args(["mount", "-b", &partition])
        .status();
    for _ in 0..40 {
        if let Some(path) = mounted_path(&partition) {
            return Ok(path);
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    Err(tr(
        "Диск отформатирован, но Linux не смонтировал новый раздел.",
        "The disk was formatted, but Linux did not mount the new partition.",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filters_system_and_multiple_partitions() {
        let path = Path::new("/media/test");
        let mut sample = serde_json::json!({"blockdevices":[{"type":"disk","tran":"usb","rm":true,"ro":false,"path":"/dev/sdb","size":8000000000u64,"serial":"abc","children":[{"type":"part","path":"/dev/sdb1","ro":false,"mountpoints":["/media/test"],"uuid":"123"}]}]});
        assert!(parse(&sample, path).is_some());
        sample["blockdevices"][0]["children"][0]["mountpoints"] =
            serde_json::json!(["/media/test", "/"]);
        assert!(parse(&sample, path).is_none());
        sample["blockdevices"][0]["children"][0]["mountpoints"] =
            serde_json::json!(["/media/test"]);
        sample["blockdevices"][0]["children"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({}));
        assert!(parse(&sample, path).is_none());
    }
    #[cfg(unix)]
    #[test]
    fn shell_syntax() {
        assert!(Command::new("/bin/sh")
            .args(["-n", "-c", FORMAT])
            .status()
            .unwrap()
            .success());
    }
    #[test]
    fn finds_mountpoint_in_lsblk_tree() {
        let sample = serde_json::json!({"blockdevices":[{"path":"/dev/sdb","children":[{"path":"/dev/sdb1","mountpoints":["/media/user/NBTUSB"]}]}]});
        assert_eq!(
            mount_for(&sample, "/dev/sdb1").as_deref(),
            Some(Path::new("/media/user/NBTUSB"))
        );
        assert!(mount_for(&sample, "/dev/sdc1").is_none());
    }
}
