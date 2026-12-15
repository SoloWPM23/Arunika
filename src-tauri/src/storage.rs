//! Pembuka folder data: struktur folder, database, migrasi, sisa penghapusan, dan pindah folder data.
use crate::appConfig::{appConfig, currentConfigVersion, saveConfig};
use crate::clock::nowMillis;
use crate::db::{connection::openDatabase, dbError, migrations::migrate};
use crate::fileStore::retryPendingDeletes;
use rusqlite::Connection;
use std::fs::{self, File};
use std::io::{self, Read, Write};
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

/// Folder sementara yang tidak ikut disalin saat folder data dipindah.
const transientDirs: [&str; 2] = ["importStaging", "archiveWork"];
/// Ruang disk yang harus tetap tersisa di tujuan setelah folder data disalin.
const moveReserveBytes: u64 = 256 << 20;

/// Memeriksa tujuan pindah: folder lain yang kosong, tidak bertumpuk dengan folder data, dan ruangnya cukup.
pub fn checkMoveTarget(from: &Path, to: &Path) -> Result<(), &'static str> {
    let canonical = |path: &Path| {
        let existing = path.ancestors().find(|ancestor| ancestor.exists()).unwrap_or(path);
        let rest = path.strip_prefix(existing).unwrap_or(Path::new(""));
        fs::canonicalize(existing).map(|base| base.join(rest)).unwrap_or_else(|_| path.to_path_buf())
    };
    let (from, to) = (canonical(from), canonical(to));
    if !to.is_absolute() {
        return Err("notAFolder");
    }
    if from == to {
        return Err("sameFolder");
    }
    if to.starts_with(&from) || from.starts_with(&to) {
        return Err("insideDataFolder");
    }
    if to.exists() && (!to.is_dir() || fs::read_dir(&to).map(|mut entries| entries.next().is_some()).unwrap_or(true)) {
        return Err("notEmpty");
    }
    let needed = dataDirSize(&from).map_err(|_| "unreadable")?;
    let free = to.ancestors().find(|path| path.exists()).and_then(freeDiskBytes);
    match free {
        Some(free) if needed.saturating_add(moveReserveBytes) > free => Err("notEnoughSpace"),
        _ => Ok(()),
    }
}

/// Mendaftar file di folder data beserta path relatif dan ukurannya, tanpa folder sementara.
fn listDataFiles(dataDir: &Path) -> io::Result<Vec<(PathBuf, u64)>> {
    let mut files = Vec::new();
    let mut pending = vec![PathBuf::new()];
    while let Some(relative) = pending.pop() {
        for entry in fs::read_dir(dataDir.join(&relative))? {
            let entry = entry?;
            let path = relative.join(entry.file_name());
            let kind = entry.file_type()?;
            if kind.is_dir() && !(relative.as_os_str().is_empty() && transientDirs.iter().any(|name| entry.file_name() == *name)) {
                pending.push(path);
            } else if kind.is_file() {
                files.push((path, entry.metadata()?.len()));
            }
        }
    }
    Ok(files)
}

/// Menyalin folder data yang sudah ditutup ke tujuan, lalu memastikan ukuran setiap salinan sama.
pub fn copyDataDir(from: &Path, to: &Path, progress: &mut dyn FnMut(f64)) -> io::Result<()> {
    let files = listDataFiles(from)?;
    let total: u64 = files.iter().map(|(_, size)| size).sum();
    let mut done = 0u64;
    let mut buffer = vec![0u8; 1 << 20];
    for (relative, _) in &files {
        let target = to.join(relative);
        fs::create_dir_all(target.parent().unwrap_or(to))?;
        let mut input = File::open(from.join(relative))?;
        let mut output = File::create(&target)?;
        loop {
            let read = input.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            output.write_all(&buffer[..read])?;
            done += read as u64;
            progress(done as f64 / total.max(1) as f64);
        }
        output.sync_all()?;
    }
    for (relative, size) in &files {
        if fs::metadata(to.join(relative))?.len() != *size {
            return Err(io::Error::other(format!("{} was not copied completely", relative.display())));
        }
    }
    Ok(())
}

/// Menyalin folder data, membuka dan memeriksa database salinan, lalu menyimpan lokasi baru ke config.json.
pub fn switchDataDir(configRoot: &Path, from: &Path, to: &Path, progress: &mut dyn FnMut(f64)) -> Result<openedDataDir, dbError> {
    let result = (|| {
        copyDataDir(from, to, progress)?;
        let opened = openDataDir(to)?;
        let check: String = opened.connection.query_row("PRAGMA quick_check", [], |row| row.get(0))?;
        if check != "ok" {
            return Err(dbError::invalid(format!("the copied database failed its check: {check}")));
        }
        saveConfig(configRoot, &appConfig { configVersion: currentConfigVersion, dataDir: to.to_path_buf() })?;
        Ok(opened)
    })();
    if result.is_err()
        && let Ok(entries) = fs::read_dir(to)
    {
        for entry in entries.flatten() {
            let _ = if entry.path().is_dir() { fs::remove_dir_all(entry.path()) } else { fs::remove_file(entry.path()) };
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::appConfig::loadConfig;

    /// Pindah folder data menyalin semua file kecuali folder sementara, lalu config.json menunjuk ke tujuan.
    #[test]
    fn switchCopiesVerifiesAndSavesConfig() {
        let root = tempfile::tempdir().unwrap();
        let (from, to, config) = (root.path().join("old"), root.path().join("new"), root.path().join("config"));
        let opened = configureDataDir(&config, &from).unwrap();
        crate::db::notebookRepository::createNotebook(&opened.connection, "n1", "Thesis", 1).unwrap();
        drop(opened);
        fs::create_dir_all(from.join("notebooks").join("n1").join("sources")).unwrap();
        fs::write(from.join("notebooks").join("n1").join("sources").join("s1.txt"), "alpha").unwrap();
        fs::create_dir_all(from.join("importStaging").join("x")).unwrap();
        fs::write(from.join("importStaging").join("x").join("junk"), "junk").unwrap();
        assert_eq!(checkMoveTarget(&from, &from), Err("sameFolder"));
        assert_eq!(checkMoveTarget(&from, &from.join("inside")), Err("insideDataFolder"));
        assert_eq!(checkMoveTarget(&from, &to), Ok(()));
        let mut last = 0.0;
        let opened = switchDataDir(&config, &from, &to, &mut |progress| last = progress).unwrap();
        assert_eq!(last, 1.0);
        let title: String = opened.connection.query_row("SELECT title FROM notebooks", [], |row| row.get(0)).unwrap();
        assert_eq!(title, "Thesis");
        assert_eq!(fs::read_to_string(to.join("notebooks").join("n1").join("sources").join("s1.txt")).unwrap(), "alpha");
        assert!(!to.join("importStaging").exists());
        assert_eq!(loadConfig(&config).unwrap().unwrap().dataDir, to);
        assert!(databasePath(&from).is_file(), "the old folder is kept");
        drop(opened);
        assert_eq!(checkMoveTarget(&from, &to), Err("notEmpty"));
    }

    /// Jika database salinan rusak, isi tujuan dihapus dan config.json tetap menunjuk folder lama.
    #[test]
    fn failedSwitchCleansTheTarget() {
        let root = tempfile::tempdir().unwrap();
        let (from, to, config) = (root.path().join("old"), root.path().join("new"), root.path().join("config"));
        drop(configureDataDir(&config, &from).unwrap());
        fs::write(databasePath(&from), b"not a database").unwrap();
        assert!(switchDataDir(&config, &from, &to, &mut |_| {}).is_err());
        assert_eq!(fs::read_dir(&to).unwrap().count(), 0);
        assert_eq!(loadConfig(&config).unwrap().unwrap().dataDir, from);
    }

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
