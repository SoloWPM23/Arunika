//! Pengaturan runtime dan model di tabel settings.
use super::dbError;
use super::settingsRepository::{getSetting, setSetting};
use crate::runtimeUrl::normalizeRuntimeUrl;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Pilihan context window yang diizinkan.
pub const contextWindowOptions: [u32; 4] = [4096, 8192, 16384, 32768];
/// Context window bawaan.
pub const defaultContextWindow: u32 = 8192;

/// Pengaturan runtime: URL LM Studio, model chat, model embedding, dan context window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct runtimeSettings {
    pub baseUrl: Option<String>,
    pub chatModel: Option<String>,
    pub embeddingModel: Option<String>,
    pub contextWindow: u32,
}

impl runtimeSettings {
    /// Memeriksa apakah pengaturan cukup untuk mengonfigurasi sidecar.
    pub fn isComplete(&self) -> bool {
        self.baseUrl.is_some() && self.chatModel.is_some() && self.embeddingModel.is_some()
    }
}

/// Membaca setting teks yang tidak kosong.
fn readString(conn: &Connection, key: &str) -> Result<Option<String>, dbError> {
    Ok(match getSetting(conn, key)? {
        Some(Value::String(text)) if !text.is_empty() => Some(text),
        _ => None,
    })
}

/// Membaca pengaturan runtime; context window di luar pilihan diganti bawaan.
pub fn getRuntimeSettings(conn: &Connection) -> Result<runtimeSettings, dbError> {
    let contextWindow = match getSetting(conn, "model.contextWindow")? {
        Some(Value::Number(number)) => number
            .as_u64()
            .and_then(|value| u32::try_from(value).ok())
            .filter(|value| contextWindowOptions.contains(value))
            .unwrap_or(defaultContextWindow),
        _ => defaultContextWindow,
    };
    Ok(runtimeSettings {
        baseUrl: readString(conn, "runtime.lmStudio.baseUrl")?,
        chatModel: readString(conn, "model.chat")?,
        embeddingModel: readString(conn, "model.embedding")?,
        contextWindow,
    })
}

/// Memvalidasi lalu menyimpan pengaturan runtime dengan URL yang dinormalisasi.
pub fn saveRuntimeSettings(conn: &Connection, settings: &runtimeSettings, now: i64) -> Result<runtimeSettings, dbError> {
    let baseUrl = settings
        .baseUrl
        .as_deref()
        .map(normalizeRuntimeUrl)
        .transpose()
        .map_err(|error| dbError::invalid(error.to_string()))?;
    if !contextWindowOptions.contains(&settings.contextWindow) {
        return Err(dbError::invalid(format!("unsupported context window {}", settings.contextWindow)));
    }
    let saved = runtimeSettings { baseUrl, ..settings.clone() };
    setSetting(conn, "runtime.active", &json!("lmStudio"), now)?;
    for (key, value) in [
        ("runtime.lmStudio.baseUrl", &saved.baseUrl),
        ("model.chat", &saved.chatModel),
        ("model.embedding", &saved.embeddingModel),
    ] {
        if let Some(value) = value {
            setSetting(conn, key, &json!(value), now)?;
        }
    }
    setSetting(conn, "model.contextWindow", &json!(saved.contextWindow), now)?;
    Ok(saved)
}

/// Membaca waktu onboarding selesai.
pub fn onboardingCompletedAt(conn: &Connection) -> Result<Option<i64>, dbError> {
    Ok(getSetting(conn, "onboarding.completedAt")?.and_then(|value| value.as_i64()))
}

/// Menyimpan waktu onboarding selesai.
pub fn markOnboardingCompleted(conn: &Connection, now: i64) -> Result<(), dbError> {
    setSetting(conn, "onboarding.completedAt", &json!(now), now)
}

/// Membaca switch kendali otomatis LM Studio, aktif jika belum pernah diubah.
pub fn getAutoManageRuntime(conn: &Connection) -> Result<bool, dbError> {
    Ok(!matches!(getSetting(conn, "runtime.autoManage")?, Some(Value::Bool(false))))
}

/// Menyimpan switch kendali otomatis LM Studio.
pub fn setAutoManageRuntime(conn: &Connection, enabled: bool, now: i64) -> Result<(), dbError> {
    setSetting(conn, "runtime.autoManage", &json!(enabled), now)
}

/// Membaca switch reranker, aktif jika belum pernah diubah.
pub fn getRerankEnabled(conn: &Connection) -> Result<bool, dbError> {
    Ok(!matches!(getSetting(conn, "retrieval.rerank")?, Some(Value::Bool(false))))
}

/// Menyimpan switch reranker.
pub fn setRerankEnabled(conn: &Connection, enabled: bool, now: i64) -> Result<(), dbError> {
    setSetting(conn, "retrieval.rerank", &json!(enabled), now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{connection::openDatabase, migrations::migrate};

    /// Membuat database yang sudah dimigrasi.
    fn migratedConnection(dir: &tempfile::TempDir) -> Connection {
        let mut conn = openDatabase(&dir.path().join("arunika.db")).unwrap();
        migrate(&mut conn, &dir.path().join("backups"), 1000).unwrap();
        conn
    }

    /// Pengaturan runtime contoh.
    fn sample() -> runtimeSettings {
        runtimeSettings {
            baseUrl: Some("127.0.0.1:505/v1".into()),
            chatModel: Some("google/gemma-4-e2b".into()),
            embeddingModel: Some("text-embedding-nomic-embed-text-v1.5".into()),
            contextWindow: 16384,
        }
    }

    /// Nilai bawaan dipakai jika belum ada yang tersimpan.
    #[test]
    fn defaultsWhenNothingIsSaved() {
        let dir = tempfile::tempdir().unwrap();
        let conn = migratedConnection(&dir);
        let settings = getRuntimeSettings(&conn).unwrap();
        assert_eq!(settings.contextWindow, 8192);
        assert!(!settings.isComplete());
        assert_eq!(onboardingCompletedAt(&conn).unwrap(), None);
    }

    /// URL tersimpan dalam bentuk ternormalisasi dan bisa dibaca lagi.
    #[test]
    fn savesNormalizedUrlAndReadsItBack() {
        let dir = tempfile::tempdir().unwrap();
        let conn = migratedConnection(&dir);
        let saved = saveRuntimeSettings(&conn, &sample(), 10).unwrap();
        assert_eq!(saved.baseUrl.as_deref(), Some("http://127.0.0.1:505"));
        let read = getRuntimeSettings(&conn).unwrap();
        assert_eq!(read, saved);
        assert!(read.isComplete());
        assert_eq!(getSetting(&conn, "runtime.active").unwrap(), Some(json!("lmStudio")));
    }

    /// URL publik dan context window yang tidak dikenal ditolak.
    #[test]
    fn rejectsPublicUrlsAndUnknownContextWindows() {
        let dir = tempfile::tempdir().unwrap();
        let conn = migratedConnection(&dir);
        let public = runtimeSettings { baseUrl: Some("http://8.8.8.8:1234".into()), ..sample() };
        assert!(saveRuntimeSettings(&conn, &public, 10).is_err());
        let odd = runtimeSettings { contextWindow: 10_000, ..sample() };
        assert!(saveRuntimeSettings(&conn, &odd, 10).is_err());
        assert_eq!(getRuntimeSettings(&conn).unwrap().baseUrl, None);
    }

    /// Context window tersimpan di luar pilihan diabaikan.
    #[test]
    fn ignoresStoredContextWindowOutsideTheOptions() {
        let dir = tempfile::tempdir().unwrap();
        let conn = migratedConnection(&dir);
        setSetting(&conn, "model.contextWindow", &json!(12345), 1).unwrap();
        assert_eq!(getRuntimeSettings(&conn).unwrap().contextWindow, 8192);
    }

    /// Waktu onboarding selesai tercatat.
    #[test]
    fn recordsOnboardingCompletion() {
        let dir = tempfile::tempdir().unwrap();
        let conn = migratedConnection(&dir);
        markOnboardingCompleted(&conn, 1_763_424_000_000).unwrap();
        assert_eq!(onboardingCompletedAt(&conn).unwrap(), Some(1_763_424_000_000));
    }

    /// Kendali otomatis aktif sampai dimatikan.
    #[test]
    fn autoManageIsOnUntilTurnedOff() {
        let dir = tempfile::tempdir().unwrap();
        let conn = migratedConnection(&dir);
        assert!(getAutoManageRuntime(&conn).unwrap());
        setAutoManageRuntime(&conn, false, 1).unwrap();
        assert!(!getAutoManageRuntime(&conn).unwrap());
        setAutoManageRuntime(&conn, true, 2).unwrap();
        assert!(getAutoManageRuntime(&conn).unwrap());
    }
}
