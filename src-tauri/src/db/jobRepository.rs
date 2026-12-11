//! Antrian job latar: enqueue, claim, langkah, sukses, gagal, dan pemulihan saat start.
use super::dbError;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;

/// Prioritas job Studio.
pub const priorityStudio: i64 = 20;
/// Prioritas job ingest.
pub const priorityIngest: i64 = 10;
/// Prioritas job re-index.
pub const priorityReindex: i64 = 0;
/// Umur job selesai sebelum dihapus saat start.
pub const keepFinishedMs: i64 = 7 * 24 * 60 * 60 * 1000;

/// Job yang diambil worker.
#[derive(Debug, Clone, PartialEq)]
pub struct job {
    pub id: String,
    pub kind: String,
    pub notebookId: Option<String>,
    pub sourceId: Option<String>,
    pub studioOutputId: Option<String>,
    pub stepState: Value,
    pub attempts: i64,
    pub maxAttempts: i64,
}

/// Hasil pencatatan kegagalan job.
#[derive(Debug, PartialEq)]
pub enum failureOutcome {
    retrying,
    failed,
}

/// Menambahkan job ke antrian.
pub fn enqueue(
    conn: &Connection,
    id: &str,
    kind: &str,
    notebookId: Option<&str>,
    sourceId: Option<&str>,
    priority: i64,
    now: i64,
) -> Result<(), dbError> {
    conn.execute(
        "INSERT INTO jobs (id, kind, notebookId, sourceId, priority, createdAt) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![id, kind, notebookId, sourceId, priority, now],
    )?;
    Ok(())
}

/// Menambahkan job pembuatan output Studio.
pub fn enqueueStudio(conn: &Connection, id: &str, notebookId: &str, studioOutputId: &str, now: i64) -> Result<(), dbError> {
    conn.execute(
        "INSERT INTO jobs (id, kind, notebookId, studioOutputId, priority, createdAt)
         VALUES (?1, 'generateStudio', ?2, ?3, ?4, ?5)",
        params![id, notebookId, studioOutputId, priorityStudio, now],
    )?;
    Ok(())
}

/// Mengambil job queued berprioritas tertinggi lalu yang paling lama, dan menandainya running.
pub fn claimNext(conn: &Connection, now: i64) -> Result<Option<job>, dbError> {
    let claimed = conn
        .query_row(
            "UPDATE jobs SET status = 'running', startedAt = ?1, attempts = attempts + 1
             WHERE id = (SELECT id FROM jobs WHERE status = 'queued' ORDER BY priority DESC, createdAt, id LIMIT 1)
             RETURNING id, kind, notebookId, sourceId, stepState, attempts, maxAttempts, studioOutputId",
            params![now],
            |row| {
                let stepState: String = row.get(4)?;
                Ok(job {
                    id: row.get(0)?,
                    kind: row.get(1)?,
                    notebookId: row.get(2)?,
                    sourceId: row.get(3)?,
                    studioOutputId: row.get(7)?,
                    stepState: serde_json::from_str(&stepState).unwrap_or(Value::Object(Default::default())),
                    attempts: row.get(5)?,
                    maxAttempts: row.get(6)?,
                })
            },
        )
        .optional()?;
    Ok(claimed)
}

/// Menyimpan state langkah dan progres job.
pub fn saveStep(conn: &Connection, jobId: &str, stepState: &Value, progress: f64, label: &str) -> Result<(), dbError> {
    conn.execute(
        "UPDATE jobs SET stepState = ?2, progress = ?3, progressLabel = ?4 WHERE id = ?1",
        params![jobId, stepState.to_string(), progress.clamp(0.0, 1.0), label],
    )?;
    Ok(())
}

/// Menandai job berhasil.
pub fn succeed(conn: &Connection, jobId: &str, now: i64) -> Result<(), dbError> {
    conn.execute(
        "UPDATE jobs SET status = 'succeeded', progress = 1, finishedAt = ?2, errorKind = NULL, errorMessage = NULL
         WHERE id = ?1",
        params![jobId, now],
    )?;
    Ok(())
}

/// Mencatat kegagalan: diantrikan ulang selama percobaan tersisa, lalu gagal.
pub fn fail(conn: &Connection, jobId: &str, kind: &str, message: &str, now: i64) -> Result<failureOutcome, dbError> {
    let (attempts, maxAttempts): (i64, i64) =
        conn.query_row("SELECT attempts, maxAttempts FROM jobs WHERE id = ?1", params![jobId], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?;
    if attempts < maxAttempts {
        conn.execute(
            "UPDATE jobs SET status = 'queued', errorKind = ?2, errorMessage = ?3 WHERE id = ?1",
            params![jobId, kind, message],
        )?;
        return Ok(failureOutcome::retrying);
    }
    conn.execute(
        "UPDATE jobs SET status = 'failed', errorKind = ?2, errorMessage = ?3, finishedAt = ?4 WHERE id = ?1",
        params![jobId, kind, message, now],
    )?;
    Ok(failureOutcome::failed)
}

/// Memeriksa apakah sumber masih punya job queued atau running.
pub fn hasActiveJob(conn: &Connection, sourceId: &str) -> Result<bool, dbError> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM jobs WHERE sourceId = ?1 AND status IN ('queued', 'running'))",
        params![sourceId],
        |row| row.get(0),
    )?)
}

/// Mengantrikan ulang job gagal terakhir milik sumber dengan percobaan baru.
pub fn requeueFailedForSource(conn: &Connection, sourceId: &str) -> Result<Option<String>, dbError> {
    Ok(conn
        .query_row(
            "UPDATE jobs SET status = 'queued', attempts = 0, errorKind = NULL, errorMessage = NULL, finishedAt = NULL
             WHERE id = (SELECT id FROM jobs WHERE sourceId = ?1 AND status = 'failed' ORDER BY createdAt DESC LIMIT 1)
             RETURNING id",
            params![sourceId],
            |row| row.get(0),
        )
        .optional()?)
}

/// Mengambil status job.
pub fn status(conn: &Connection, jobId: &str) -> Result<Option<String>, dbError> {
    Ok(conn.query_row("SELECT status FROM jobs WHERE id = ?1", params![jobId], |row| row.get(0)).optional()?)
}

/// Mengembalikan job running ke antrian dan menghapus job selesai yang lama.
pub fn recoverOnStartup(conn: &Connection, now: i64) -> Result<usize, dbError> {
    let requeued = conn.execute("UPDATE jobs SET status = 'queued' WHERE status = 'running'", [])?;
    conn.execute(
        "DELETE FROM jobs WHERE status IN ('succeeded', 'cancelled') AND finishedAt < ?1",
        params![now - keepFinishedMs],
    )?;
    Ok(requeued)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{connection::openDatabase, migrations::migrate};
    use serde_json::json;

    /// Membuat database yang sudah dimigrasi beserta notebook dan dua sumber.
    fn migratedConnection(dir: &tempfile::TempDir) -> Connection {
        let mut conn = openDatabase(&dir.path().join("arunika.db")).unwrap();
        migrate(&mut conn, &dir.path().join("backups"), 1000).unwrap();
        conn.execute_batch(
            "INSERT INTO notebooks (id, title, createdAt, updatedAt) VALUES ('n1', 'One', 0, 0);
             INSERT INTO sources (id, notebookId, kind, title, storedFileName, byteSize, contentHash, createdAt, updatedAt)
             VALUES ('s1', 'n1', 'pdf', 'A', 'a.pdf', 1, 'h1', 0, 0), ('s2', 'n1', 'pdf', 'B', 'b.pdf', 1, 'h2', 0, 0);",
        )
        .unwrap();
        conn
    }

    /// Job diambil dari prioritas tertinggi lalu yang paling lama.
    #[test]
    fn claimsHighestPriorityThenOldest() {
        let dir = tempfile::tempdir().unwrap();
        let conn = migratedConnection(&dir);
        enqueue(&conn, "reindex", "reindexSource", Some("n1"), Some("s1"), priorityReindex, 1).unwrap();
        enqueue(&conn, "late", "ingestSource", Some("n1"), Some("s2"), priorityIngest, 3).unwrap();
        enqueue(&conn, "early", "ingestSource", Some("n1"), Some("s1"), priorityIngest, 2).unwrap();
        let order: Vec<String> = std::iter::from_fn(|| claimNext(&conn, 10).unwrap().map(|job| job.id)).collect();
        assert_eq!(order, ["early", "late", "reindex"]);
    }

    /// Job dicoba ulang dua kali lalu gagal.
    #[test]
    fn retriesTwiceThenFails() {
        let dir = tempfile::tempdir().unwrap();
        let conn = migratedConnection(&dir);
        enqueue(&conn, "j1", "ingestSource", Some("n1"), Some("s1"), priorityIngest, 1).unwrap();
        for expected in [failureOutcome::retrying, failureOutcome::retrying, failureOutcome::failed] {
            let claimed = claimNext(&conn, 5).unwrap().unwrap();
            assert_eq!(fail(&conn, &claimed.id, "runtimeUnavailable", "down", 6).unwrap(), expected);
        }
        assert_eq!(status(&conn, "j1").unwrap().as_deref(), Some("failed"));
        assert!(claimNext(&conn, 7).unwrap().is_none());
        assert_eq!(requeueFailedForSource(&conn, "s1").unwrap().as_deref(), Some("j1"));
        assert_eq!(claimNext(&conn, 8).unwrap().unwrap().attempts, 1);
    }

    /// State langkah bertahan setelah restart.
    #[test]
    fn stepStateSurvivesRestart() {
        let dir = tempfile::tempdir().unwrap();
        let conn = migratedConnection(&dir);
        enqueue(&conn, "j1", "ingestSource", Some("n1"), Some("s1"), priorityIngest, 1).unwrap();
        let claimed = claimNext(&conn, 2).unwrap().unwrap();
        saveStep(&conn, &claimed.id, &json!({"step": "embed", "nextOrdinal": 64}), 0.4, "Embedding").unwrap();
        assert_eq!(recoverOnStartup(&conn, 3).unwrap(), 1);
        let resumed = claimNext(&conn, 4).unwrap().unwrap();
        assert_eq!(resumed.stepState, json!({"step": "embed", "nextOrdinal": 64}));
    }

    /// Start menghapus job selesai yang lama.
    #[test]
    fn startupPrunesOldFinishedJobs() {
        let dir = tempfile::tempdir().unwrap();
        let conn = migratedConnection(&dir);
        enqueue(&conn, "old", "ingestSource", Some("n1"), Some("s1"), priorityIngest, 1).unwrap();
        enqueue(&conn, "recent", "ingestSource", Some("n1"), Some("s2"), priorityIngest, 1).unwrap();
        succeed(&conn, "old", 1_000).unwrap();
        succeed(&conn, "recent", keepFinishedMs).unwrap();
        recoverOnStartup(&conn, keepFinishedMs + 5_000).unwrap();
        assert_eq!(status(&conn, "old").unwrap(), None);
        assert_eq!(status(&conn, "recent").unwrap().as_deref(), Some("succeeded"));
    }

    /// Hanya job queued atau running yang dihitung aktif.
    #[test]
    fn onlyQueuedOrRunningJobsAreActive() {
        let dir = tempfile::tempdir().unwrap();
        let conn = migratedConnection(&dir);
        enqueue(&conn, "j1", "ingestSource", Some("n1"), Some("s1"), priorityIngest, 1).unwrap();
        assert!(hasActiveJob(&conn, "s1").unwrap());
        claimNext(&conn, 2).unwrap();
        assert!(hasActiveJob(&conn, "s1").unwrap());
        succeed(&conn, "j1", 3).unwrap();
        assert!(!hasActiveJob(&conn, "s1").unwrap());
        assert!(!hasActiveJob(&conn, "s2").unwrap());
    }
}
