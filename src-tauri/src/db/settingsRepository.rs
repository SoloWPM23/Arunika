//! Pengaturan global berbentuk key-value JSON.
use super::dbError;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;

/// Membaca satu setting sebagai JSON.
pub fn getSetting(conn: &Connection, key: &str) -> Result<Option<Value>, dbError> {
    let raw: Option<String> = conn
        .query_row("SELECT value FROM settings WHERE key = ?1", params![key], |row| row.get(0))
        .optional()?;
    raw.map(|text| serde_json::from_str(&text).map_err(|error| dbError::invalid(error.to_string())))
        .transpose()
}

/// Menyimpan atau menimpa satu setting.
pub fn setSetting(conn: &Connection, key: &str, value: &Value, now: i64) -> Result<(), dbError> {
    conn.execute(
        "INSERT INTO settings (key, value, updatedAt) VALUES (?1, ?2, ?3)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value, updatedAt = excluded.updatedAt",
        params![key, value.to_string(), now],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{connection::openDatabase, migrations::migrate};
    use serde_json::json;

    /// Membuat database yang sudah dimigrasi.
    fn migratedConnection(dir: &tempfile::TempDir) -> Connection {
        let mut conn = openDatabase(&dir.path().join("arunika.db")).unwrap();
        migrate(&mut conn, &dir.path().join("backups"), 1000).unwrap();
        conn
    }

    /// Setting yang belum ada bernilai None.
    #[test]
    fn missingSettingIsNone() {
        let dir = tempfile::tempdir().unwrap();
        let conn = migratedConnection(&dir);
        assert_eq!(getSetting(&conn, "model.chat").unwrap(), None);
    }

    /// Setting tersimpan bisa dibaca dan ditimpa.
    #[test]
    fn setThenGetRoundTripsAndOverwrites() {
        let dir = tempfile::tempdir().unwrap();
        let conn = migratedConnection(&dir);
        setSetting(&conn, "model.embeddingDimension", &json!(768), 1000).unwrap();
        setSetting(&conn, "model.embeddingDimension", &json!(384), 2000).unwrap();
        assert_eq!(getSetting(&conn, "model.embeddingDimension").unwrap(), Some(json!(384)));
        let updatedAt: i64 = conn
            .query_row(
                "SELECT updatedAt FROM settings WHERE key = 'model.embeddingDimension'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(updatedAt, 2000);
    }
}
