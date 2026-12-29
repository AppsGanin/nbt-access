pub use crate::contracts::Target;
use crate::i18n::tr;
use crate::patch;
use std::path::Path;

#[cfg_attr(target_os = "macos", path = "macos.rs")]
#[cfg_attr(target_os = "windows", path = "windows.rs")]
#[cfg_attr(target_os = "linux", path = "linux.rs")]
mod platform;

impl Target {
    pub(crate) fn device(&self) -> &str {
        &self.device
    }
    #[cfg(target_os = "linux")]
    pub(crate) fn matches_serial(&self, serial: &str) -> bool {
        !serial.is_empty()
            && self
                .identity
                .rsplit_once(':')
                .is_some_and(|(original, _)| original == serial)
    }
    fn valid(&self) -> bool {
        if !(256 * 1024 * 1024..=32 * 1024 * 1024 * 1024).contains(&self.size) {
            crate::probe::report(crate::contracts::VolumeIssue::Size);
            return false;
        }
        !self.identity.trim().is_empty() && !self.device.is_empty()
    }
}

pub fn identify(path: &Path) -> Option<Target> {
    platform::identify(path).filter(Target::valid)
}

pub(crate) fn recheck(expected: &Target, actual: Option<Target>) -> Result<(), String> {
    if expected.valid() && actual.as_ref() == Some(expected) {
        Ok(())
    } else {
        Err(tr(
            "Носитель изменился или недоступен. Проверьте выбранный диск.",
            "The drive changed or is unavailable. Check the selected disk.",
        ))
    }
}

// Validate only the selected mount. Never inspect files on unrelated disks.
fn selected(path: &str) -> Option<(String, Option<Target>)> {
    let path = Path::new(path);
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let disk = disks
        .list()
        .iter()
        .find(|d| d.is_removable() && !d.is_read_only() && d.mount_point() == path)?;
    Some((disk.name().to_string_lossy().into_owned(), identify(path)))
}

pub fn format(path: &str, expected: Target) -> Result<Option<String>, String> {
    let (name, target) =
        selected(path).ok_or_else(|| tr("Съёмный том не найден", "Removable volume not found"))?;
    recheck(&expected, target)?;
    if name.chars().chain(path.chars()).any(char::is_control) {
        return Err(tr("Недопустимое имя тома", "Invalid volume name"));
    }
    patch::verify_embedded()?;
    recheck(&expected, selected(path).and_then(|(_, target)| target))?;
    recheck(&expected, identify(Path::new(path)))?;
    let mount = platform::erase(&expected).map_err(|error| {
        tr(
            &format!("{error} USB-патч не записан."),
            &format!("{error} The USB patch was not written."),
        )
    })?;
    patch::write_to_root(&mount).map_err(|error| {
        tr(
            &format!("Диск отформатирован, но записать USB-патч не удалось: {error}"),
            &format!("The disk was formatted, but the USB patch could not be written: {error}"),
        )
    })?;
    Ok(Some(tr(
        "USB подготовлен: MBR + FAT32, UPD12345.bin записан, SHA-256 совпадает.",
        "USB prepared: MBR + FAT32, UPD12345.bin written, SHA-256 matches.",
    )))
}

#[cfg(target_os = "windows")]
pub(crate) fn inventory(path: &Path) -> Option<(Target, String)> {
    platform::inspect(path).filter(|(t, _)| t.valid())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn target() -> Target {
        Target {
            device: "disk9".into(),
            identity: "first".into(),
            size: 8_000_000_000,
        }
    }
    #[test]
    fn refuses_reused_path_and_disconnection() {
        let mut other = target();
        other.identity = "second".into();
        assert!(recheck(&target(), Some(other)).is_err());
        assert!(recheck(&target(), None).is_err());
        assert!(recheck(&target(), Some(target())).is_ok());
    }
    #[test]
    fn rejects_unidentified_and_unsupported_sizes() {
        let mut disk = target();
        for size in [0, 64 * 1024 * 1024, 32 * 1024 * 1024 * 1024 + 1] {
            disk.size = size;
            assert!(!disk.valid())
        }
        disk.size = target().size;
        disk.identity.clear();
        assert!(!disk.valid());
    }
}

#[cfg(all(test, not(target_os = "linux")))]
#[path = "linux.rs"]
#[allow(dead_code)]
mod linux_checks;
