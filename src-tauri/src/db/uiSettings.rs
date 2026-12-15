//! Pengaturan bahasa, tema, dan panel yang diciutkan di tabel settings.
use super::dbError;
use super::settingsRepository::{getSetting, setSetting};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Bahasa UI yang didukung.
pub const supportedLanguages: [&str; 2] = ["en", "id"];
/// Tema UI yang didukung.
pub const supportedThemes: [&str; 3] = ["light", "dark", "system"];
/// Panel notebook yang bisa diciutkan.
pub const collapsiblePanels: [&str; 2] = ["sources", "studio"];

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

/// Membaca panel yang diciutkan, tanpa nilai yang tidak dikenal.
pub fn getCollapsedPanels(conn: &Connection) -> Result<Vec<String>, dbError> {
    Ok(match getSetting(conn, "ui.collapsedPanels")? {
        Some(Value::Array(items)) => collapsiblePanels
            .iter()
            .filter(|panel| items.iter().any(|item| item.as_str() == Some(**panel)))
            .map(|panel| panel.to_string())
            .collect(),
        _ => Vec::new(),
    })
}

/// Memvalidasi lalu menyimpan panel yang diciutkan.
pub fn saveCollapsedPanels(conn: &Connection, panels: &[String], now: i64) -> Result<(), dbError> {
    if let Some(unknown) = panels.iter().find(|panel| !collapsiblePanels.contains(&panel.as_str())) {
        return Err(dbError::invalid(format!("unknown panel {unknown}")));
    }
    setSetting(conn, "ui.collapsedPanels", &Value::from(panels.to_vec()), now)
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

    /// Panel yang diciutkan tersimpan, nilai yang tidak dikenal ditolak atau diabaikan.
    #[test]
    fn collapsedPanelsRoundTrip() {
        let dir = tempfile::tempdir().unwrap();
        let conn = migrated(&dir);
        assert!(getCollapsedPanels(&conn).unwrap().is_empty());
        saveCollapsedPanels(&conn, &["studio".into()], 1).unwrap();
        assert_eq!(getCollapsedPanels(&conn).unwrap(), vec!["studio"]);
        assert!(saveCollapsedPanels(&conn, &["chat".into()], 1).is_err());
        setSetting(&conn, "ui.collapsedPanels", &json!(["chat", "sources"]), 1).unwrap();
        assert_eq!(getCollapsedPanels(&conn).unwrap(), vec!["sources"]);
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
