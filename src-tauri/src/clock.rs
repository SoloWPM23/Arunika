//! Waktu sekarang dalam milidetik sejak Unix epoch.
use std::time::{SystemTime, UNIX_EPOCH};

/// Mengembalikan waktu sekarang dalam milidetik.
pub fn nowMillis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}
