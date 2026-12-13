//! Lapisan database; Rust adalah satu-satunya proses yang membuka arunika.db.
pub mod chatRepository;
pub mod connection;
pub mod deletion;
pub mod jobRepository;
pub mod migrations;
pub mod notebookRepository;
pub mod practiceRepository;
pub mod noteRepository;
pub mod runtimeSettings;
pub mod settingsRepository;
pub mod sourceRepository;
pub mod studioRepository;
pub mod uiSettings;
pub mod vectorTable;

/// Error lapisan database.
#[derive(Debug, thiserror::Error)]
pub enum dbError {
    #[error("sqlite error: {0}")]
    sqlite(#[from] rusqlite::Error),
    #[error("io error: {0}")]
    io(#[from] std::io::Error),
    #[error("migration error: {0}")]
    migration(String),
    #[error("invalid value: {0}")]
    invalid(String),
}
