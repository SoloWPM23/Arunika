//! Pembuka folder data: struktur folder, database, migrasi, dan sisa penghapusan.
use crate::appConfig::{appConfig, currentConfigVersion, saveConfig};
use crate::clock::nowMillis;
use crate::db::{connection::openDatabase, dbError, migrations::migrate};
use crate::fileStore::retryPendingDeletes;
use rusqlite::Connection;
use std::fs;
use std::path::{Path, PathBuf};

/// Folder data yang terbuka beserta koneksi database-nya.
pub struct openedDataDir {
    pub dataDir: PathBuf,
    pub connection: Connection,
    pub schemaVersion: i64,
    pub pendingDeletesLeft: usize,
}

/// Path database di folder data.
pub fn databasePath(dataDir: &Path) -> PathBuf {
    dataDir.join("arunika.db")
}

/// Membuat struktur folder, membuka dan memigrasi database, lalu memulihkan state yang tertinggal.
pub fn openDataDir(dataDir: &Path) -> Result<openedDataDir, dbError> {
    for sub in ["notebooks", "logs", "backups"] {
        fs::create_dir_all(dataDir.join(sub))?;
    }
    for leftover in ["importStaging", "archiveWork"] {
        let _ = fs::remove_dir_all(dataDir.join(leftover));
    }
    let mut connection = openDatabase(&databasePath(dataDir))?;
    let schemaVersion = migrate(&mut connection, &dataDir.join("backups"), nowMillis())?;
    crate::db::chatRepository::failInterruptedAnswers(&connection)?;
    let pendingDeletesLeft = retryPendingDeletes(dataDir)?;
    Ok(openedDataDir { dataDir: dataDir.to_path_buf(), connection, schemaVersion, pendingDeletesLeft })
}

/// Membuka folder data lalu menyimpannya ke config.json.
pub fn configureDataDir(configRoot: &Path, dataDir: &Path) -> Result<openedDataDir, dbError> {
    let opened = openDataDir(dataDir)?;
    saveConfig(
        configRoot,
        &appConfig { configVersion: currentConfigVersion, dataDir: dataDir.to_path_buf() },
    )?;
    Ok(opened)
}

/// Mengembalikan ruang disk yang tersedia di drive folder.
#[cfg(windows)]
pub fn freeDiskBytes(path: &Path) -> Option<u64> {
    use windows::core::HSTRING;
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let mut available = 0u64;
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(path.as_os_str()), Some(&mut available), None, None) }.ok()?;
    Some(available)
}

/// Tanpa Windows, ruang disk tidak diketahui.
#[cfg(not(windows))]
pub fn freeDiskBytes(_path: &Path) -> Option<u64> {
    None
}

/// Menghitung total ukuran file di folder data.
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

    /// Pembukaan membuat struktur folder dan memigrasi database.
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

    /// Pembukaan ulang tidak mengubah apa pun.
    #[test]
    fn reopeningIsIdempotent() {
        let root = tempfile::tempdir().unwrap();
        let dataDir = root.path().join("Arunika");
        drop(openDataDir(&dataDir).unwrap());
        let reopened = openDataDir(&dataDir).unwrap();
        assert_eq!(reopened.schemaVersion, 1);
        assert_eq!(fs::read_dir(dataDir.join("backups")).unwrap().count(), 0);
    }

    /// config.json hanya ditulis setelah pembukaan berhasil.
    #[test]
    fn configureWritesConfigOnlyAfterSuccess() {
        let root = tempfile::tempdir().unwrap();
        let dataDir = root.path().join("Data");
        let opened = configureDataDir(root.path(), &dataDir).unwrap();
        assert_eq!(opened.dataDir, dataDir);
        assert_eq!(loadConfig(root.path()).unwrap().unwrap().dataDir, dataDir);

        let blocker = root.path().join("blocked");
        fs::write(&blocker, b"file, not a folder").unwrap();
        assert!(configureDataDir(root.path(), &blocker).is_err());
        assert_eq!(loadConfig(root.path()).unwrap().unwrap().dataDir, dataDir);
    }

    /// Ukuran folder menjumlahkan file di subfolder.
    #[test]
    fn dataDirSizeSumsNestedFiles() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("a").join("b")).unwrap();
        fs::write(root.path().join("one.bin"), [0u8; 10]).unwrap();
        fs::write(root.path().join("a").join("b").join("two.bin"), [0u8; 32]).unwrap();
        assert_eq!(dataDirSize(root.path()).unwrap(), 42);
    }

    /// Ruang disk terbaca untuk folder yang ada.
    #[test]
    fn readsFreeDiskSpaceForAnExistingFolder() {
        let root = tempfile::tempdir().unwrap();
        if cfg!(windows) {
            assert!(freeDiskBytes(root.path()).unwrap() > 0);
        }
    }
}
