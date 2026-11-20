//! Waktu dalam milidetik sejak Unix epoch (Schema.md bagian 1).

use std::time::{SystemTime, UNIX_EPOCH};

pub fn nowMillis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}
