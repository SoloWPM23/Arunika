//! Migrasi skema database berbasis PRAGMA user_version dengan backup sebelum migrasi.
use super::dbError;
use rusqlite::{params, Connection};
use std::fs;
use std::path::{Path, PathBuf};

/// SQL migrasi berurutan.
pub const migrations: &[&str] = &[include_str!("migrations/0001initialSchema.sql")];

/// Jumlah backup yang disimpan.
const backupsKept: usize = 3;

/// Membaca versi skema database.
pub fn schemaVersion(conn: &Connection) -> Result<i64, dbError> {
    Ok(conn.query_row("PRAGMA user_version", [], |row| row.get(0))?)
}

/// Menjalankan semua migrasi aplikasi.
pub fn migrate(conn: &mut Connection, backupDir: &Path, now: i64) -> Result<i64, dbError> {
    migrateWith(conn, migrations, backupDir, now)
}

/// Menjalankan migrasi yang belum diterapkan, dengan backup jika database sudah berisi.
pub fn migrateWith(
    conn: &mut Connection,
    steps: &[&str],
    backupDir: &Path,
    now: i64,
) -> Result<i64, dbError> {
    let latest = steps.len() as i64;
    let current = schemaVersion(conn)?;
    if current > latest {
        return Err(dbError::migration(format!(
            "database schema {current} is newer than this app ({latest})"
        )));
    }
    if current == latest {
        return Ok(current);
    }
    if current > 0 {
        backupDatabase(conn, backupDir, current, now)?;
        pruneBackups(backupDir, backupsKept)?;
    }
    for (index, sql) in steps.iter().enumerate().skip(current as usize) {
        let transaction = conn.transaction()?;
        transaction.execute_batch(sql)?;
        transaction.execute_batch(&format!("PRAGMA user_version = {}", index + 1))?;
        transaction.commit()?;
    }
    Ok(latest)
}

/// Membuat backup database dengan VACUUM INTO.
pub fn backupDatabase(
    conn: &Connection,
    backupDir: &Path,
    version: i64,
    now: i64,
) -> Result<PathBuf, dbError> {
    fs::create_dir_all(backupDir)?;
    let target = backupDir.join(format!("arunika-{version}-{now}.db"));
    conn.execute("VACUUM INTO ?1", params![target.to_string_lossy().into_owned()])?;
    Ok(target)
}

/// Mengambil timestamp dari nama file backup.
fn backupTimestamp(path: &Path) -> Option<i64> {
    let name = path.file_name()?.to_str()?;
    let stem = name.strip_prefix("arunika-")?.strip_suffix(".db")?;
    stem.rsplit('-').next()?.parse().ok()
}

/// Menghapus backup lama dan menyisakan yang terbaru.
pub fn pruneBackups(backupDir: &Path, keep: usize) -> Result<(), dbError> {
    let mut backups: Vec<(i64, PathBuf)> = fs::read_dir(backupDir)?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter_map(|path| backupTimestamp(&path).map(|timestamp| (timestamp, path)))
        .collect();
    backups.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in backups.into_iter().skip(keep) {
        fs::remove_file(path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::connection::openDatabase;

    /// Tabel yang harus ada setelah migrasi.
    const expectedTables: [&str; 17] = [
        "chatMessages", "chunks", "flashcardStates", "jobs", "messageCitations",
        "noteCitations", "notebooks", "notes", "quizAnswers", "quizAttempts", "settings",
        "sourceTexts", "sources", "studioCitations", "studioOutputSources", "studioOutputs",
        "studioPresets",
    ];

    /// Mengambil nama tabel database.
    fn tableNames(conn: &Connection) -> Vec<String> {
        let mut statement = conn
            .prepare(
                "SELECT name FROM sqlite_master WHERE type = 'table' \
                 AND name NOT LIKE 'chunksFts%' AND name NOT LIKE 'sqlite_%' ORDER BY name",
            )
            .unwrap();
        statement.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
    }

    /// Mengambil nama file backup.
    fn backupFiles(dir: &Path) -> Vec<String> {
        let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
        let mut names: Vec<String> = entries
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// Database baru dimigrasi ke versi terbaru tanpa backup.
    #[test]
    fn freshDatabaseMigratesToLatestWithoutBackup() {
        let dir = tempfile::tempdir().unwrap();
        let backups = dir.path().join("backups");
        let mut conn = openDatabase(&dir.path().join("arunika.db")).unwrap();
        assert_eq!(migrate(&mut conn, &backups, 1000).unwrap(), 1);
        assert_eq!(schemaVersion(&conn).unwrap(), 1);
        assert_eq!(tableNames(&conn), expectedTables);
        assert!(backupFiles(&backups).is_empty());
    }

    /// Migrasi ulang tidak mengubah apa pun.
    #[test]
    fn migratingAgainIsNoOp() {
        let dir = tempfile::tempdir().unwrap();
        let backups = dir.path().join("backups");
        let mut conn = openDatabase(&dir.path().join("arunika.db")).unwrap();
        migrate(&mut conn, &backups, 1000).unwrap();
        assert_eq!(migrate(&mut conn, &backups, 2000).unwrap(), 1);
        assert!(backupFiles(&backups).is_empty());
    }

    /// Migrasi tertunda membuat backup lebih dulu.
    #[test]
    fn pendingMigrationBacksUpFirst() {
        let dir = tempfile::tempdir().unwrap();
        let backups = dir.path().join("backups");
        let mut conn = openDatabase(&dir.path().join("arunika.db")).unwrap();
        migrateWith(&mut conn, &["CREATE TABLE first (x INTEGER);"], &backups, 1000).unwrap();
        let steps = ["CREATE TABLE first (x INTEGER);", "CREATE TABLE second (y INTEGER);"];
        assert_eq!(migrateWith(&mut conn, &steps, &backups, 2000).unwrap(), 2);
        assert_eq!(backupFiles(&backups), vec!["arunika-1-2000.db".to_string()]);
        let backup = Connection::open(backups.join("arunika-1-2000.db")).unwrap();
        assert_eq!(schemaVersion(&backup).unwrap(), 1);
        assert_eq!(tableNames(&backup), vec!["first".to_string()]);
    }

    /// Migrasi gagal di-rollback.
    #[test]
    fn failedMigrationRollsBack() {
        let dir = tempfile::tempdir().unwrap();
        let backups = dir.path().join("backups");
        let mut conn = openDatabase(&dir.path().join("arunika.db")).unwrap();
        let steps = ["CREATE TABLE first (x INTEGER);", "CREATE TABLE ok (y); CREATE TABLE broken ("];
        assert!(migrateWith(&mut conn, &steps, &backups, 1000).is_err());
        assert_eq!(schemaVersion(&conn).unwrap(), 1);
        assert_eq!(tableNames(&conn), vec!["first".to_string()]);
    }

    /// Database yang lebih baru dari aplikasi ditolak.
    #[test]
    fn newerDatabaseIsRejected() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = openDatabase(&dir.path().join("arunika.db")).unwrap();
        conn.execute_batch("PRAGMA user_version = 99").unwrap();
        let outcome = migrate(&mut conn, &dir.path().join("backups"), 1000);
        assert!(matches!(outcome, Err(dbError::migration(_))));
    }

    /// Pembersihan backup menyisakan yang terbaru.
    #[test]
    fn pruneKeepsNewestBackupsOnly() {
        let dir = tempfile::tempdir().unwrap();
        for timestamp in 1..=5 {
            fs::write(dir.path().join(format!("arunika-1-{timestamp}.db")), b"x").unwrap();
        }
        fs::write(dir.path().join("notes.txt"), b"keep").unwrap();
        pruneBackups(dir.path(), 3).unwrap();
        assert_eq!(
            backupFiles(dir.path()),
            vec!["arunika-1-3.db", "arunika-1-4.db", "arunika-1-5.db", "notes.txt"]
        );
    }
}
