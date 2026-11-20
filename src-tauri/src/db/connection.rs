//! Koneksi SQLite dengan pragma wajib (Schema.md bagian 1) dan ekstensi sqlite-vec.

use super::dbError;
use rusqlite::Connection;
use std::path::Path;
use std::sync::Once;
use std::time::Duration;

static registerOnce: Once = Once::new();

fn registerVecExtension() {
    registerOnce.call_once(|| unsafe {
        // Didaftarkan sebagai auto extension agar aktif di setiap koneksi yang dibuka setelah ini.
        rusqlite::ffi::sqlite3_auto_extension(Some(std::mem::transmute(
            sqlite_vec::sqlite3_vec_init as *const (),
        )));
    });
}

pub fn openDatabase(path: &Path) -> Result<Connection, dbError> {
    registerVecExtension();
    let conn = Connection::open(path)?;
    // journal_mode mengembalikan mode yang berlaku, jadi dibaca lewat query_row.
    let journalMode: String = conn.query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))?;
    if !journalMode.eq_ignore_ascii_case("wal") {
        return Err(dbError::invalid(format!("journal_mode is {journalMode}, expected wal")));
    }
    conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA synchronous = NORMAL;")?;
    conn.busy_timeout(Duration::from_millis(5000))?;
    Ok(conn)
}
