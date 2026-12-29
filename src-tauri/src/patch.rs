use crate::i18n::tr;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::Path,
};

pub const FILENAME: &str = "UPD12345.bin";
pub const SIZE: usize = 10_240;
pub const SHA256: &str = "7cb83e5524aa8921fa698e1cd21b4bac23c3110324196171866dfa1f6799d711";

// NBTSSH.BIN из HU_Tools. Файл встроен в бинарник: сеть для его загрузки не нужна.
const PAYLOAD: &[u8] = include_bytes!("../assets/UPD12345.bin");

pub fn hash(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

pub fn verify_embedded() -> Result<(), String> {
    if PAYLOAD.len() != SIZE || hash(PAYLOAD) != SHA256 {
        return Err(tr(
            "Встроенный USB-патч повреждён. Установите приложение заново.",
            "The bundled USB patch is corrupted. Reinstall the application.",
        ));
    }
    Ok(())
}

fn read_checked(path: &Path) -> Result<Vec<u8>, String> {
    let mut file = File::open(path).map_err(|e| {
        tr(
            &format!("Не удалось перечитать UPD12345.bin: {e}"),
            &format!("Could not read back UPD12345.bin: {e}"),
        )
    })?;
    let mut bytes = Vec::with_capacity(SIZE + 1);
    file.read_to_end(&mut bytes).map_err(|e| {
        tr(
            &format!("Не удалось перечитать UPD12345.bin: {e}"),
            &format!("Could not read back UPD12345.bin: {e}"),
        )
    })?;
    Ok(bytes)
}

pub fn is_ready(root: &Path) -> bool {
    let path = root.join(FILENAME);
    let Ok(metadata) = fs::metadata(&path) else {
        return false;
    };
    if !metadata.is_file() || metadata.len() != SIZE as u64 {
        return false;
    }
    fs::read(path)
        .map(|bytes| bytes.len() == SIZE && hash(&bytes) == SHA256)
        .unwrap_or(false)
}

/// Записать UPD12345.bin в корень смонтированного тома и проверить SHA-256.
pub fn write_to_root(root: &Path) -> Result<(), String> {
    verify_embedded()?;
    if !root.is_dir() {
        return Err(tr(
            "Новый USB-том не смонтирован. Проверьте флешку в системе.",
            "The new USB volume is not mounted. Check the drive in your system.",
        ));
    }

    let destination = root.join(FILENAME);
    let temporary = root.join(".UPD12345.tmp");

    // На всякий случай убираем только известный мусор macOS, а не пользовательские файлы.
    let _ = fs::remove_file(root.join(format!("._{FILENAME}")));
    let _ = fs::remove_file(root.join(".DS_Store"));

    let write = (|| -> io::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&temporary)?;
        file.write_all(PAYLOAD)?;
        file.sync_all()?;
        drop(file);
        if destination.exists() {
            fs::remove_file(&destination)?;
        }
        fs::rename(&temporary, &destination)?;
        #[cfg(unix)]
        if let Ok(directory) = File::open(root) {
            let _ = directory.sync_all();
        }
        Ok(())
    })();
    if let Err(error) = write {
        let _ = fs::remove_file(&temporary);
        return Err(tr(
            &format!("Не удалось записать {FILENAME}: {error}"),
            &format!("Could not write {FILENAME}: {error}"),
        ));
    }

    let written = read_checked(&destination)?;
    if written.len() != SIZE || hash(&written) != SHA256 {
        return Err(tr(
            "UPD12345.bin записан, но контрольная сумма не совпала.",
            "UPD12345.bin was written, but the checksum does not match.",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_dir() -> std::path::PathBuf {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("nbt-patch-test-{}-{n}", std::process::id()))
    }

    #[test]
    fn embedded_patch_matches_known_hash() {
        verify_embedded().unwrap();
        assert_eq!(PAYLOAD.len(), SIZE);
        assert_eq!(hash(PAYLOAD), SHA256);
        assert_eq!(&PAYLOAD[..8], b"SWIP_000");
    }

    #[test]
    fn writes_patch_and_cleans_known_junk() {
        let root = unique_dir();
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join(".DS_Store"), b"junk").unwrap();
        fs::write(root.join("._UPD12345.bin"), b"junk").unwrap();

        write_to_root(&root).unwrap();

        assert_eq!(fs::read(root.join(FILENAME)).unwrap(), PAYLOAD);
        assert!(!root.join(".DS_Store").exists());
        assert!(!root.join("._UPD12345.bin").exists());
        assert!(!root.join(".UPD12345.tmp").exists());
        assert!(is_ready(&root));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn rejects_missing_mount() {
        let root = unique_dir();
        assert!(write_to_root(&root).is_err());
    }
}
