//! Membuka folder data: struktur folder, database, migrasi, dan sisa penghapusan
//! (Architecture.md bagian 8).

use crate::appConfig::{appConfig, currentConfigVersion, saveConfig};
use crate::clock::nowMillis;
use crate::db::{connection::openDatabase, dbError, migrations::migrate};
use crate::fileStore::retryPendingDeletes;
use rusqlite::Connection;
use std::fs;
use std::path::{Path, PathBuf};

pub struct openedDataDir {
    pub dataDir: PathBuf,
    pub connection: Connection,
    pub schemaVersion: i64,
    pub pendingDeletesLeft: usize,
}

pub fn databasePath(dataDir: &Path) -> PathBuf {
    dataDir.join("arunika.db")
}

pub fn openDataDir(dataDir: &Path) -> Result<openedDataDir, dbError> {
    for sub in ["notebooks", "logs", "backups"] {
        fs::create_dir_all(dataDir.join(sub))?;
    }
    let mut connection = openDatabase(&databasePath(dataDir))?;
    let schemaVersion = migrate(&mut connection, &dataDir.join("backups"), nowMillis())?;
    // Jawaban yang masih `streaming` saat aplikasi dibuka berarti terputus (Schema.md 3.6).
    crate::db::chatRepository::failInterruptedAnswers(&connection)?;
    let pendingDeletesLeft = retryPendingDeletes(dataDir)?;
    Ok(openedDataDir { dataDir: dataDir.to_path_buf(), connection, schemaVersion, pendingDeletesLeft })
}

pub fn configureDataDir(configRoot: &Path, dataDir: &Path) -> Result<openedDataDir, dbError> {
    let opened = openDataDir(dataDir)?;
    saveConfig(
        configRoot,
        &appConfig { configVersion: currentConfigVersion, dataDir: dataDir.to_path_buf() },
    )?;
    Ok(opened)
}

/// Ruang disk tersisa untuk pengguna di drive folder data (SRC-16). None jika tidak terbaca.
#[cfg(windows)]
pub fn freeDiskBytes(path: &Path) -> Option<u64> {
    use windows::core::HSTRING;
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let mut available = 0u64;
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(path.as_os_str()), Some(&mut available), None, None) }.ok()?;
    Some(available)
}

#[cfg(not(windows))]
pub fn freeDiskBytes(_path: &Path) -> Option<u64> {
    None
}

/// Total ukuran file di folder data, untuk statistik di Home (NBK-06).
pub fn dataDirSize(dataDir: &Path) -> std::io::Result<u64> {
    let mut total = 0;
    let mut pending = vec![dataDir.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_dir() {
                pending.push(entry.path());
            } else if kind.is_file() {
                total += entry.metadata()?.len();
            }
        }
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::appConfig::loadConfig;

    #[test]
    fn openCreatesLayoutAndMigrates() {
        let root = tempfile::tempdir().unwrap();
        let dataDir = root.path().join("Arunika");
        let opened = openDataDir(&dataDir).unwrap();
        assert_eq!(opened.schemaVersion, 1);
        assert_eq!(opened.pendingDeletesLeft, 0);
        for sub in ["notebooks", "logs", "backups"] {
            assert!(dataDir.join(sub).is_dir(), "{sub}");
        }
        assert!(databasePath(&dataDir).is_file());
    }

    #[test]
    fn reopeningIsIdempotent() {
        let root = tempfile::tempdir().unwrap();
        let dataDir = root.path().join("Arunika");
        drop(openDataDir(&dataDir).unwrap());
        let reopened = openDataDir(&dataDir).unwrap();
        assert_eq!(reopened.schemaVersion, 1);
        assert_eq!(fs::read_dir(dataDir.join("backups")).unwrap().count(), 0);
    }

    #[test]
    fn configureWritesConfigOnlyAfterSuccess() {
        let root = tempfile::tempdir().unwrap();
        let dataDir = root.path().join("Data");
        let opened = configureDataDir(root.path(), &dataDir).unwrap();
        assert_eq!(opened.dataDir, dataDir);
        assert_eq!(loadConfig(root.path()).unwrap().unwrap().dataDir, dataDir);

        // Folder data yang tidak bisa dibuat (path berupa file) tidak boleh menimpa config lama.
        let blocker = root.path().join("blocked");
        fs::write(&blocker, b"file, not a folder").unwrap();
        assert!(configureDataDir(root.path(), &blocker).is_err());
        assert_eq!(loadConfig(root.path()).unwrap().unwrap().dataDir, dataDir);
    }

    #[test]
    fn dataDirSizeSumsNestedFiles() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("a").join("b")).unwrap();
        fs::write(root.path().join("one.bin"), [0u8; 10]).unwrap();
        fs::write(root.path().join("a").join("b").join("two.bin"), [0u8; 32]).unwrap();
        assert_eq!(dataDirSize(root.path()).unwrap(), 42);
    }

    #[test]
    fn readsFreeDiskSpaceForAnExistingFolder() {
        let root = tempfile::tempdir().unwrap();
        if cfg!(windows) {
            assert!(freeDiskBytes(root.path()).unwrap() > 0);
        }
    }
}
