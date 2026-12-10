//! Penyimpanan sumber, teks hasil ekstraksi, chunk, dan source guide.
use super::dbError;
use super::vectorTable::vectorTableDimension;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Batas jumlah sumber per notebook.
pub const maxSourcesPerNotebook: i64 = 300;
/// Panjang maksimum judul sumber.
pub const maxTitleLength: usize = 200;

/// Ekstensi file yang diterima.
pub const supportedExtensions: [&str; 8] = ["pdf", "docx", "txt", "md", "markdown", "epub", "html", "htm"];

/// Menentukan jenis sumber dari ekstensi file.
pub fn kindForExtension(extension: &str) -> Option<&'static str> {
    match extension.to_ascii_lowercase().as_str() {
        "pdf" => Some("pdf"),
        "docx" => Some("docx"),
        "txt" => Some("txt"),
        "md" | "markdown" => Some("markdown"),
        "epub" => Some("epub"),
        "html" | "htm" => Some("html"),
        _ => None,
    }
}

/// Ringkasan sumber untuk panel Sources, termasuk progres job aktif.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct sourceSummary {
    pub id: String,
    pub notebookId: String,
    pub kind: String,
    pub title: String,
    pub originalFileName: Option<String>,
    pub byteSize: i64,
    pub pageCount: Option<i64>,
    pub status: String,
    pub errorKind: Option<String>,
    pub errorMessage: Option<String>,
    pub isSelected: bool,
    pub chunkCount: i64,
    pub progress: Option<f64>,
    pub progressLabel: Option<String>,
    pub createdAt: i64,
    pub updatedAt: i64,
}

/// Detail sumber untuk viewer: ringkasan, guide, Markdown, dan peta halaman.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct sourceDetail {
    #[serde(flatten)]
    pub summary: sourceSummary,
    pub guideSummary: Option<String>,
    pub guideTopics: Vec<String>,
    pub markdown: Option<String>,
    pub pageMap: Option<Value>,
}

/// Data sumber baru yang akan disimpan.
pub struct newSource<'a> {
    pub id: &'a str,
    pub notebookId: &'a str,
    pub kind: &'a str,
    pub title: &'a str,
    pub originalFileName: Option<&'a str>,
    pub storedFileName: &'a str,
    pub byteSize: i64,
    pub contentHash: &'a str,
    pub originNoteId: Option<&'a str>,
}

/// Hasil penyimpanan sumber: tersimpan atau duplikat dengan judul yang sudah ada.
#[derive(Debug, PartialEq)]
pub enum insertOutcome {
    inserted,
    duplicate(String),
}

/// Chunk hasil ekstraksi dari sidecar.
#[derive(Debug, Clone, Deserialize)]
pub struct extractedChunk {
    pub text: String,
    pub charStart: i64,
    pub charEnd: i64,
    pub pageStart: Option<i64>,
    pub pageEnd: Option<i64>,
    pub headingPath: Option<String>,
    pub tokenCount: i64,
}

/// Chunk tersimpan untuk embedding.
#[derive(Debug, Clone, PartialEq)]
pub struct storedChunk {
    pub id: i64,
    pub ordinal: i64,
    pub text: String,
    pub tokenCount: i64,
}

/// Kolom ringkasan sumber beserta jumlah chunk dan progres job.
const summaryColumns: &str = "s.id, s.notebookId, s.kind, s.title, s.originalFileName, s.byteSize,
     s.pageCount, s.status, s.errorKind, s.errorMessage, s.isSelected,
     (SELECT count(*) FROM chunks c WHERE c.sourceId = s.id),
     j.progress, j.progressLabel, s.createdAt, s.updatedAt";

/// Join ke job aktif terakhir milik sumber.
const activeJobJoin: &str = "LEFT JOIN jobs j ON j.id = (
     SELECT id FROM jobs WHERE sourceId = s.id AND status IN ('queued', 'running')
     ORDER BY createdAt DESC LIMIT 1)";

/// Membaca satu baris ringkasan sumber.
fn summaryFromRow(row: &Row) -> rusqlite::Result<sourceSummary> {
    Ok(sourceSummary {
        id: row.get(0)?,
        notebookId: row.get(1)?,
        kind: row.get(2)?,
        title: row.get(3)?,
        originalFileName: row.get(4)?,
        byteSize: row.get(5)?,
        pageCount: row.get(6)?,
        status: row.get(7)?,
        errorKind: row.get(8)?,
        errorMessage: row.get(9)?,
        isSelected: row.get::<_, i64>(10)? == 1,
        chunkCount: row.get(11)?,
        progress: row.get(12)?,
        progressLabel: row.get(13)?,
        createdAt: row.get(14)?,
        updatedAt: row.get(15)?,
    })
}

/// Memangkas judul sumber dan memvalidasi panjangnya.
pub fn validTitle(title: &str) -> Result<String, dbError> {
    let trimmed = title.trim();
    if trimmed.is_empty() || trimmed.chars().count() > maxTitleLength {
        return Err(dbError::invalid(format!("source title must be 1 to {maxTitleLength} characters")));
    }
    Ok(trimmed.to_string())
}

/// Menghitung sumber notebook.
pub fn countSources(conn: &Connection, notebookId: &str) -> Result<i64, dbError> {
    Ok(conn.query_row("SELECT count(*) FROM sources WHERE notebookId = ?1", params![notebookId], |row| row.get(0))?)
}

/// Memperbarui waktu ubah notebook.
pub fn touchNotebook(conn: &Connection, notebookId: &str, now: i64) -> Result<(), dbError> {
    conn.execute("UPDATE notebooks SET updatedAt = ?2 WHERE id = ?1", params![notebookId, now])?;
    Ok(())
}

/// Menyimpan sumber, atau melaporkan duplikat jika isi yang sama sudah ada di notebook.
pub fn insertSource(conn: &Connection, source: &newSource, now: i64) -> Result<insertOutcome, dbError> {
    let existing: Option<String> = conn
        .query_row(
            "SELECT title FROM sources WHERE notebookId = ?1 AND contentHash = ?2",
            params![source.notebookId, source.contentHash],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(title) = existing {
        return Ok(insertOutcome::duplicate(title));
    }
    conn.execute(
        "INSERT INTO sources (id, notebookId, kind, title, originalFileName, storedFileName, byteSize,
                              contentHash, originNoteId, createdAt, updatedAt)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
        params![
            source.id,
            source.notebookId,
            source.kind,
            validTitle(source.title)?,
            source.originalFileName,
            source.storedFileName,
            source.byteSize,
            source.contentHash,
            source.originNoteId,
            now
        ],
    )?;
    touchNotebook(conn, source.notebookId, now)?;
    Ok(insertOutcome::inserted)
}

/// Mengambil ringkasan satu sumber.
pub fn getSource(conn: &Connection, sourceId: &str) -> Result<Option<sourceSummary>, dbError> {
    Ok(conn
        .query_row(
            &format!("SELECT {summaryColumns} FROM sources s {activeJobJoin} WHERE s.id = ?1"),
            params![sourceId],
            summaryFromRow,
        )
        .optional()?)
}

/// Mengambil ringkasan semua sumber notebook.
pub fn listSources(conn: &Connection, notebookId: &str) -> Result<Vec<sourceSummary>, dbError> {
    let mut statement = conn.prepare(&format!(
        "SELECT {summaryColumns} FROM sources s {activeJobJoin} WHERE s.notebookId = ?1 ORDER BY s.createdAt, s.id"
    ))?;
    let rows = statement.query_map(params![notebookId], summaryFromRow)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Mengambil detail sumber beserta guide dan teksnya.
pub fn getSourceDetail(conn: &Connection, sourceId: &str) -> Result<Option<sourceDetail>, dbError> {
    let Some(summary) = getSource(conn, sourceId)? else { return Ok(None) };
    let (guideSummary, topics): (Option<String>, Option<String>) = conn.query_row(
        "SELECT guideSummary, guideTopics FROM sources WHERE id = ?1",
        params![sourceId],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let text: Option<(String, Option<String>)> = conn
        .query_row("SELECT markdown, pageMap FROM sourceTexts WHERE sourceId = ?1", params![sourceId], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .optional()?;
    let (markdown, pageMap) = match text {
        Some((markdown, pageMap)) => (Some(markdown), pageMap.and_then(|json| serde_json::from_str(&json).ok())),
        None => (None, None),
    };
    Ok(Some(sourceDetail {
        summary,
        guideSummary,
        guideTopics: topics.and_then(|json| serde_json::from_str(&json).ok()).unwrap_or_default(),
        markdown,
        pageMap,
    }))
}

/// Mengganti judul sumber.
pub fn renameSource(conn: &Connection, sourceId: &str, title: &str, now: i64) -> Result<bool, dbError> {
    let changed = conn.execute(
        "UPDATE sources SET title = ?2, updatedAt = ?3 WHERE id = ?1",
        params![sourceId, validTitle(title)?, now],
    )?;
    Ok(changed > 0)
}

/// Memilih atau membatalkan pilihan sumber; tanpa id berarti semua sumber notebook.
pub fn setSourcesSelected(
    conn: &Connection,
    notebookId: &str,
    sourceIds: Option<&[String]>,
    selected: bool,
) -> Result<usize, dbError> {
    let value = i64::from(selected);
    match sourceIds {
        None => Ok(conn.execute("UPDATE sources SET isSelected = ?2 WHERE notebookId = ?1", params![notebookId, value])?),
        Some(ids) => {
            let mut changed = 0;
            for id in ids {
                changed += conn.execute(
                    "UPDATE sources SET isSelected = ?3 WHERE notebookId = ?1 AND id = ?2",
                    params![notebookId, id, value],
                )?;
            }
            Ok(changed)
        }
    }
}

/// Mengubah status sumber dan error-nya.
pub fn setStatus(
    conn: &Connection,
    sourceId: &str,
    status: &str,
    error: Option<(&str, &str)>,
    now: i64,
) -> Result<(), dbError> {
    conn.execute(
        "UPDATE sources SET status = ?2, errorKind = ?3, errorMessage = ?4, updatedAt = ?5 WHERE id = ?1",
        params![sourceId, status, error.map(|e| e.0), error.map(|e| e.1), now],
    )?;
    Ok(())
}

/// Mengganti teks, chunk, dan vektor lama dengan hasil ekstraksi baru.
pub fn saveExtraction(
    tx: &Connection,
    sourceId: &str,
    markdown: &str,
    pageMap: Option<&Value>,
    pageCount: Option<i64>,
    chunks: &[extractedChunk],
    now: i64,
) -> Result<(), dbError> {
    let notebookId: String =
        tx.query_row("SELECT notebookId FROM sources WHERE id = ?1", params![sourceId], |row| row.get(0))?;
    if vectorTableDimension(&tx)?.is_some() {
        tx.execute("DELETE FROM chunkVectors WHERE sourceId = ?1", params![sourceId])?;
    }
    tx.execute("DELETE FROM chunks WHERE sourceId = ?1", params![sourceId])?;
    tx.execute(
        "INSERT INTO sourceTexts (sourceId, markdown, charCount, pageMap) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (sourceId) DO UPDATE SET markdown = excluded.markdown,
           charCount = excluded.charCount, pageMap = excluded.pageMap",
        params![sourceId, markdown, markdown.chars().count() as i64, pageMap.map(Value::to_string)],
    )?;
    {
        let mut insert = tx.prepare(
            "INSERT INTO chunks (sourceId, notebookId, ordinal, text, charStart, charEnd, pageStart,
                                 pageEnd, headingPath, tokenCount)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        )?;
        for (ordinal, chunk) in chunks.iter().enumerate() {
            insert.execute(params![
                sourceId,
                notebookId,
                ordinal as i64,
                chunk.text,
                chunk.charStart,
                chunk.charEnd,
                chunk.pageStart,
                chunk.pageEnd,
                chunk.headingPath,
                chunk.tokenCount
            ])?;
        }
    }
    tx.execute(
        "UPDATE sources SET pageCount = ?2, status = 'embedding', errorKind = NULL, errorMessage = NULL,
           embeddingModel = NULL, updatedAt = ?3 WHERE id = ?1",
        params![sourceId, pageCount, now],
    )?;
    Ok(())
}

/// Mengambil chunk mulai dari ordinal tertentu untuk embedding per batch.
pub fn chunksFrom(conn: &Connection, sourceId: &str, fromOrdinal: i64, limit: i64) -> Result<Vec<storedChunk>, dbError> {
    let mut statement = conn.prepare(
        "SELECT id, ordinal, text, tokenCount FROM chunks WHERE sourceId = ?1 AND ordinal >= ?2
         ORDER BY ordinal LIMIT ?3",
    )?;
    let rows = statement.query_map(params![sourceId, fromOrdinal, limit], |row| {
        Ok(storedChunk { id: row.get(0)?, ordinal: row.get(1)?, text: row.get(2)?, tokenCount: row.get(3)? })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Menghitung chunk sumber.
pub fn chunkCount(conn: &Connection, sourceId: &str) -> Result<i64, dbError> {
    Ok(conn.query_row("SELECT count(*) FROM chunks WHERE sourceId = ?1", params![sourceId], |row| row.get(0))?)
}

/// Menyimpan model embedding vektor sumber, atau NULL selama re-index.
pub fn setEmbeddingModel(conn: &Connection, sourceId: &str, embeddingModel: Option<&str>, now: i64) -> Result<(), dbError> {
    conn.execute(
        "UPDATE sources SET embeddingModel = ?2, updatedAt = ?3 WHERE id = ?1",
        params![sourceId, embeddingModel, now],
    )?;
    Ok(())
}

/// Menandai embedding selesai dan mengubah status sumber.
pub fn markEmbedded(conn: &Connection, sourceId: &str, embeddingModel: &str, nextStatus: &str, now: i64) -> Result<(), dbError> {
    conn.execute(
        "UPDATE sources SET embeddingModel = ?2, status = ?3, updatedAt = ?4 WHERE id = ?1",
        params![sourceId, embeddingModel, nextStatus, now],
    )?;
    Ok(())
}

/// Menyimpan source guide dan menandai sumber siap.
pub fn saveGuide(conn: &Connection, sourceId: &str, summary: &str, topics: &[String], now: i64) -> Result<(), dbError> {
    conn.execute(
        "UPDATE sources SET guideSummary = ?2, guideTopics = ?3, status = 'ready', errorKind = NULL,
           errorMessage = NULL, updatedAt = ?4 WHERE id = ?1",
        params![sourceId, summary, serde_json::to_string(topics).unwrap_or_else(|_| "[]".into()), now],
    )?;
    Ok(())
}

/// Mengambil notebook, nama file tersimpan, dan jenis sumber.
pub fn storedFileOf(conn: &Connection, sourceId: &str) -> Result<Option<(String, String, String)>, dbError> {
    Ok(conn
        .query_row(
            "SELECT notebookId, storedFileName, kind FROM sources WHERE id = ?1",
            params![sourceId],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?)
}

/// Mengambil bahasa output notebook, atau en jika tidak ada.
pub fn outputLanguageOf(conn: &Connection, notebookId: &str) -> Result<String, dbError> {
    Ok(conn
        .query_row("SELECT outputLanguage FROM notebooks WHERE id = ?1", params![notebookId], |row| row.get(0))
        .optional()?
        .unwrap_or_else(|| "en".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{connection::openDatabase, migrations::migrate, vectorTable::ensureVectorTable};

    /// Membuat database dengan satu notebook.
    fn migratedConnection(dir: &tempfile::TempDir) -> Connection {
        let mut conn = openDatabase(&dir.path().join("arunika.db")).unwrap();
        migrate(&mut conn, &dir.path().join("backups"), 1000).unwrap();
        conn.execute("INSERT INTO notebooks (id, title, createdAt, updatedAt) VALUES ('n1', 'One', 0, 0)", [])
            .unwrap();
        conn
    }

    /// Membuat data sumber baru untuk tes.
    fn source<'a>(id: &'a str, hash: &'a str) -> newSource<'a> {
        newSource {
            id,
            notebookId: "n1",
            kind: "pdf",
            title: "Paper.pdf",
            originalFileName: Some("Paper.pdf"),
            storedFileName: "x.pdf",
            byteSize: 10,
            contentHash: hash,            originNoteId: None,
        }
    }

    /// Membuat chunk hasil ekstraksi untuk tes.
    fn chunk(text: &str, start: i64) -> extractedChunk {
        extractedChunk {
            text: text.into(),
            charStart: start,
            charEnd: start + text.len() as i64,
            pageStart: Some(1),
            pageEnd: Some(1),
            headingPath: Some("Intro".into()),
            tokenCount: 3,
        }
    }

    /// Ekstensi dipetakan ke jenis sumber.
    #[test]
    fn mapsExtensionsToKinds() {
        assert_eq!(kindForExtension("PDF"), Some("pdf"));
        assert_eq!(kindForExtension("md"), Some("markdown"));
        assert_eq!(kindForExtension("htm"), Some("html"));
        assert_eq!(kindForExtension("exe"), None);
        assert!(supportedExtensions.iter().all(|extension| kindForExtension(extension).is_some()));
    }

    /// Duplikat ditolak dan waktu ubah notebook diperbarui.
    #[test]
    fn insertRejectsDuplicatesAndTouchesNotebook() {
        let dir = tempfile::tempdir().unwrap();
        let conn = migratedConnection(&dir);
        assert_eq!(insertSource(&conn, &source("s1", "h1"), 50).unwrap(), insertOutcome::inserted);
        assert_eq!(
            insertSource(&conn, &source("s2", "h1"), 60).unwrap(),
            insertOutcome::duplicate("Paper.pdf".into())
        );
        assert_eq!(countSources(&conn, "n1").unwrap(), 1);
        let updated: i64 = conn.query_row("SELECT updatedAt FROM notebooks WHERE id = 'n1'", [], |r| r.get(0)).unwrap();
        assert_eq!(updated, 50);
        let listed = listSources(&conn, "n1").unwrap();
        assert_eq!((listed[0].status.as_str(), listed[0].isSelected, listed[0].chunkCount), ("pending", true, 0));
    }

    /// Ekstraksi mengganti hasil sebelumnya dan mengisi indeks FTS.
    #[test]
    fn extractionReplacesPreviousResultsAndFeedsFts() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = migratedConnection(&dir);
        insertSource(&conn, &source("s1", "h1"), 1).unwrap();
        ensureVectorTable(&conn, 2).unwrap();
        let first = vec![chunk("old text", 0)];
        saveExtraction(&conn, "s1", "old text", None, Some(1), &first, 2).unwrap();
        conn.execute(
            "INSERT INTO chunkVectors (chunkId, notebookId, sourceId, embedding) SELECT id, notebookId, sourceId, ?1 FROM chunks",
            params![vec![0u8; 8]],
        )
        .unwrap();
        let markdown = "alpha beta\n\ngamma";
        let second = vec![chunk("alpha beta", 0), chunk("gamma", 12)];
        let pageMap = serde_json::json!([{"page": 1, "charStart": 0}]);
        let tx = conn.transaction().unwrap();
        saveExtraction(&tx, "s1", markdown, Some(&pageMap), Some(3), &second, 3).unwrap();
        tx.commit().unwrap();
        assert_eq!(chunkCount(&conn, "s1").unwrap(), 2);
        let vectors: i64 = conn.query_row("SELECT count(*) FROM chunkVectors", [], |r| r.get(0)).unwrap();
        assert_eq!(vectors, 0);
        let hits: i64 =
            conn.query_row("SELECT count(*) FROM chunksFts WHERE chunksFts MATCH 'gamma'", [], |r| r.get(0)).unwrap();
        assert_eq!(hits, 1);
        let detail = getSourceDetail(&conn, "s1").unwrap().unwrap();
        assert_eq!((detail.summary.status.as_str(), detail.summary.pageCount), ("embedding", Some(3)));
        assert_eq!(detail.markdown.as_deref(), Some(markdown));
        assert_eq!(detail.pageMap, Some(pageMap));
        let batch = chunksFrom(&conn, "s1", 1, 32).unwrap();
        assert_eq!((batch.len(), batch[0].ordinal, batch[0].text.as_str()), (1, 1, "gamma"));
    }

    /// Transisi status dan penyimpanan guide.
    #[test]
    fn guideAndStatusTransitions() {
        let dir = tempfile::tempdir().unwrap();
        let conn = migratedConnection(&dir);
        insertSource(&conn, &source("s1", "h1"), 1).unwrap();
        markEmbedded(&conn, "s1", "nomic", "summarizing", 2).unwrap();
        saveGuide(&conn, "s1", "A summary.", &["Topic A".into(), "Topic B".into()], 3).unwrap();
        let detail = getSourceDetail(&conn, "s1").unwrap().unwrap();
        assert_eq!(detail.summary.status, "ready");
        assert_eq!(detail.guideTopics, ["Topic A", "Topic B"]);
        setStatus(&conn, "s1", "failed", Some(("runtimeUnavailable", "LM Studio is off")), 4).unwrap();
        let failed = getSource(&conn, "s1").unwrap().unwrap();
        assert_eq!(failed.errorKind.as_deref(), Some("runtimeUnavailable"));
    }

    /// Ganti judul dan pilihan sumber.
    #[test]
    fn renameAndSelection() {
        let dir = tempfile::tempdir().unwrap();
        let conn = migratedConnection(&dir);
        insertSource(&conn, &source("s1", "h1"), 1).unwrap();
        insertSource(&conn, &source("s2", "h2"), 1).unwrap();
        assert!(renameSource(&conn, "s1", "  Better title  ", 2).unwrap());
        assert!(renameSource(&conn, "s1", "  ", 2).is_err());
        assert_eq!(getSource(&conn, "s1").unwrap().unwrap().title, "Better title");
        setSourcesSelected(&conn, "n1", None, false).unwrap();
        setSourcesSelected(&conn, "n1", Some(&["s2".to_string()]), true).unwrap();
        let selected: Vec<bool> = listSources(&conn, "n1").unwrap().iter().map(|s| s.isSelected).collect();
        assert_eq!(selected, [false, true]);
    }
}
