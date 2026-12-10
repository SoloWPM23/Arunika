//! Pengaturan bahasa dan tema UI di tabel settings.
use super::dbError;
use super::settingsRepository::{getSetting, setSetting};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Bahasa UI yang didukung.
pub const supportedLanguages: [&str; 2] = ["en", "id"];
/// Tema UI yang didukung.
pub const supportedThemes: [&str; 3] = ["light", "dark", "system"];

/// Pengaturan bahasa dan tema UI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct uiSettings {
    pub language: String,
    pub theme: String,
}

impl Default for uiSettings {
    /// Bawaan: bahasa Inggris dan tema sistem.
    fn default() -> Self {
        Self { language: "en".into(), theme: "system".into() }
    }
}

/// Membaca pilihan tersimpan, atau bawaan jika tidak ada atau tidak valid.
fn readChoice(conn: &Connection, key: &str, allowed: &[&str], fallback: &str) -> Result<String, dbError> {
    Ok(match getSetting(conn, key)? {
        Some(Value::String(value)) if allowed.contains(&value.as_str()) => value,
        _ => fallback.to_string(),
    })
}

/// Membaca pengaturan UI.
pub fn getUiSettings(conn: &Connection) -> Result<uiSettings, dbError> {
    let defaults = uiSettings::default();
    Ok(uiSettings {
        language: readChoice(conn, "ui.language", &supportedLanguages, &defaults.language)?,
        theme: readChoice(conn, "ui.theme", &supportedThemes, &defaults.theme)?,
    })
}

/// Memvalidasi lalu menyimpan pengaturan UI.
pub fn saveUiSettings(conn: &Connection, settings: &uiSettings, now: i64) -> Result<(), dbError> {
    if !supportedLanguages.contains(&settings.language.as_str()) {
        return Err(dbError::invalid(format!("unsupported language {}", settings.language)));
    }
    if !supportedThemes.contains(&settings.theme.as_str()) {
        return Err(dbError::invalid(format!("unsupported theme {}", settings.theme)));
    }
    setSetting(conn, "ui.language", &Value::String(settings.language.clone()), now)?;
    setSetting(conn, "ui.theme", &Value::String(settings.theme.clone()), now)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{connection::openDatabase, migrations::migrate};
    use serde_json::json;

    /// Membuat database yang sudah dimigrasi.
    fn migrated(dir: &tempfile::TempDir) -> Connection {
        let mut conn = openDatabase(&dir.path().join("arunika.db")).unwrap();
        migrate(&mut conn, &dir.path().join("backups"), 0).unwrap();
        conn
    }

    /// Bawaan dipakai jika belum ada atau tidak valid.
    #[test]
    fn defaultsWhenUnsetOrInvalid() {
        let dir = tempfile::tempdir().unwrap();
        let conn = migrated(&dir);
        assert_eq!(getUiSettings(&conn).unwrap(), uiSettings::default());
        setSetting(&conn, "ui.language", &json!("fr"), 1).unwrap();
        setSetting(&conn, "ui.theme", &json!(42), 1).unwrap();
        assert_eq!(getUiSettings(&conn).unwrap(), uiSettings::default());
    }

    /// Nilai valid tersimpan dan nilai tidak didukung ditolak.
    #[test]
    fn savesValidAndRejectsUnsupported() {
        let dir = tempfile::tempdir().unwrap();
        let conn = migrated(&dir);
        let chosen = uiSettings { language: "id".into(), theme: "dark".into() };
        saveUiSettings(&conn, &chosen, 1).unwrap();
        assert_eq!(getUiSettings(&conn).unwrap(), chosen);
        let bad = uiSettings { language: "fr".into(), theme: "dark".into() };
        assert!(matches!(saveUiSettings(&conn, &bad, 2), Err(dbError::invalid(_))));
        let bad = uiSettings { language: "en".into(), theme: "sepia".into() };
        assert!(matches!(saveUiSettings(&conn, &bad, 2), Err(dbError::invalid(_))));
        assert_eq!(getUiSettings(&conn).unwrap(), chosen);
    }
}
