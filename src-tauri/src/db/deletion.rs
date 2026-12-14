//! Penghapusan permanen notebook dan sumber beserta vektornya.
use super::dbError;
use super::vectorTable::vectorTableDimension;
use rusqlite::{params, Connection, OptionalExtension};

/// File sumber yang perlu dihapus setelah barisnya terhapus.
#[derive(Debug)]
pub struct deletedSourceFile {
    pub notebookId: String,
    pub storedFileName: String,
}

/// Menghapus vektor dan baris notebook dalam satu transaksi.
pub fn deleteNotebook(conn: &mut Connection, notebookId: &str) -> Result<bool, dbError> {
    let transaction = conn.transaction()?;
    let removed = deleteNotebookIn(&transaction, notebookId)?;
    transaction.commit()?;
    Ok(removed)
}

/// Menghapus vektor dan baris notebook di dalam transaksi pemanggil.
pub fn deleteNotebookIn(conn: &Connection, notebookId: &str) -> Result<bool, dbError> {
    if vectorTableDimension(conn)?.is_some() {
        conn.execute("DELETE FROM chunkVectors WHERE notebookId = ?1", params![notebookId])?;
    }
    Ok(conn.execute("DELETE FROM notebooks WHERE id = ?1", params![notebookId])? > 0)
}

/// Menghapus vektor dan baris sumber, lalu mengembalikan file yang perlu dihapus.
pub fn deleteSource(
    conn: &mut Connection,
    sourceId: &str,
) -> Result<Option<deletedSourceFile>, dbError> {
    let transaction = conn.transaction()?;
    let file = transaction
        .query_row(
            "SELECT notebookId, storedFileName FROM sources WHERE id = ?1",
            params![sourceId],
            |row| Ok(deletedSourceFile { notebookId: row.get(0)?, storedFileName: row.get(1)? }),
        )
        .optional()?;
    if file.is_none() {
        return Ok(None);
    }
    if vectorTableDimension(&transaction)?.is_some() {
        transaction.execute("DELETE FROM chunkVectors WHERE sourceId = ?1", params![sourceId])?;
    }
    transaction.execute("DELETE FROM sources WHERE id = ?1", params![sourceId])?;
    transaction.commit()?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{connection::openDatabase, migrations::migrate, vectorTable::ensureVectorTable};

    /// SQL data contoh untuk tes.
    const seedSql: &str = "
        INSERT INTO notebooks (id, title, createdAt, updatedAt) VALUES
          ('n1', 'One', 0, 0), ('n2', 'Two', 0, 0);
        INSERT INTO sources (id, notebookId, kind, title, storedFileName, byteSize, contentHash,
                             createdAt, updatedAt) VALUES
          ('s1', 'n1', 'pdf', 'Alpha', 's1.pdf', 1, 'h1', 0, 0),
          ('s2', 'n1', 'txt', 'Beta', 's2.txt', 1, 'h2', 0, 0),
          ('s3', 'n2', 'txt', 'Gamma', 's3.txt', 1, 'h3', 0, 0);
        INSERT INTO sourceTexts (sourceId, markdown, charCount) VALUES ('s1', 'alpha text', 10);
        INSERT INTO chunks (id, sourceId, notebookId, ordinal, text, charStart, charEnd, tokenCount)
          VALUES (1, 's1', 'n1', 0, 'alphaword', 0, 9, 1),
                 (2, 's2', 'n1', 0, 'betaword', 0, 8, 1),
                 (3, 's3', 'n2', 0, 'gammaword', 0, 9, 1);
        INSERT INTO chatMessages (id, notebookId, role, content, createdAt)
          VALUES ('m1', 'n1', 'assistant', 'answer [1]', 0);
        INSERT INTO messageCitations (messageId, number, chunkId, sourceTitle, excerpt)
          VALUES ('m1', 1, 1, 'Alpha', 'alphaword');
        INSERT INTO notes (id, notebookId, kind, title, contentMarkdown, createdAt, updatedAt)
          VALUES ('note1', 'n1', 'savedResponse', 'Saved', 'answer [1]', 0, 0);
        INSERT INTO noteCitations (noteId, number, chunkId, sourceTitle, excerpt)
          VALUES ('note1', 1, 1, 'Alpha', 'alphaword');
        INSERT INTO studioOutputs (id, notebookId, type, subtype, title, options,
                                   outputLanguage, createdAt)
          VALUES ('o1', 'n1', 'report', 'briefingDoc', 'Report', '{}', 'en', 0);
        INSERT INTO studioOutputSources (studioOutputId, sourceId) VALUES ('o1', 's1'), ('o1', 's2');
        INSERT INTO studioCitations (studioOutputId, number, chunkId, sourceTitle, excerpt)
          VALUES ('o1', 1, 1, 'Alpha', 'alphaword');
        INSERT INTO jobs (id, kind, notebookId, sourceId, createdAt)
          VALUES ('j1', 'ingestSource', 'n1', 's1', 0);
    ";

    /// Membuat database berisi data contoh, dengan atau tanpa tabel vektor.
    fn seeded(dir: &tempfile::TempDir, withVectors: bool) -> Connection {
        let mut conn = openDatabase(&dir.path().join("arunika.db")).unwrap();
        migrate(&mut conn, &dir.path().join("backups"), 0).unwrap();
        conn.execute_batch(seedSql).unwrap();
        if withVectors {
            ensureVectorTable(&conn, 2).unwrap();
            let vector: Vec<u8> = [1.0_f32, 0.0].iter().flat_map(|v| v.to_le_bytes()).collect();
            for (chunkId, notebookId, sourceId) in [(1, "n1", "s1"), (2, "n1", "s2"), (3, "n2", "s3")] {
                conn.execute(
                    "INSERT INTO chunkVectors (chunkId, notebookId, sourceId, embedding) \
                     VALUES (?1, ?2, ?3, ?4)",
                    params![chunkId, notebookId, sourceId, vector],
                )
                .unwrap();
            }
        }
        conn
    }

    /// Menjalankan query hitung.
    fn count(conn: &Connection, sql: &str) -> i64 {
        conn.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    /// Hapus sumber menyimpan sitasi dan menghapus data turunannya.
    #[test]
    fn deleteSourceKeepsCitationsAndRemovesDependents() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = seeded(&dir, true);
        let deleted = deleteSource(&mut conn, "s1").unwrap().expect("source exists");
        assert_eq!(deleted.notebookId, "n1");
        assert_eq!(deleted.storedFileName, "s1.pdf");

        assert_eq!(count(&conn, "SELECT count(*) FROM sources WHERE id = 's1'"), 0);
        assert_eq!(count(&conn, "SELECT count(*) FROM sourceTexts"), 0);
        assert_eq!(count(&conn, "SELECT count(*) FROM chunks WHERE sourceId = 's1'"), 0);
        assert_eq!(count(&conn, "SELECT count(*) FROM chunksFts WHERE chunksFts MATCH 'alphaword'"), 0);
        assert_eq!(count(&conn, "SELECT count(*) FROM chunkVectors WHERE chunkId = 1"), 0);
        assert_eq!(count(&conn, "SELECT count(*) FROM chunkVectors"), 2);
        assert_eq!(count(&conn, "SELECT count(*) FROM jobs"), 0);
        assert_eq!(count(&conn, "SELECT count(*) FROM studioOutputSources"), 1);
        for table in ["messageCitations", "noteCitations", "studioCitations"] {
            let (chunkId, excerpt): (Option<i64>, String) = conn
                .query_row(&format!("SELECT chunkId, excerpt FROM {table}"), [], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })
                .unwrap();
            assert_eq!(chunkId, None, "{table}");
            assert_eq!(excerpt, "alphaword", "{table}");
        }
    }

    /// Hapus notebook menghapus turunannya dan tidak menyentuh notebook lain.
    #[test]
    fn deleteNotebookCascadesAndKeepsOtherNotebooks() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = seeded(&dir, true);
        assert!(deleteNotebook(&mut conn, "n1").unwrap());
        for table in ["sources", "chunks", "chatMessages", "notes", "studioOutputs", "jobs"] {
            let sql = format!("SELECT count(*) FROM {table} WHERE notebookId = 'n1'");
            assert_eq!(count(&conn, &sql), 0, "{table}");
        }
        for table in ["messageCitations", "noteCitations", "studioCitations", "studioOutputSources"] {
            assert_eq!(count(&conn, &format!("SELECT count(*) FROM {table}")), 0, "{table}");
        }
        assert_eq!(count(&conn, "SELECT count(*) FROM chunkVectors WHERE notebookId = 'n1'"), 0);
        assert_eq!(count(&conn, "SELECT count(*) FROM chunkVectors WHERE notebookId = 'n2'"), 1);
        assert_eq!(count(&conn, "SELECT count(*) FROM chunks WHERE notebookId = 'n2'"), 1);
        assert_eq!(count(&conn, "SELECT count(*) FROM chunksFts WHERE chunksFts MATCH 'gammaword'"), 1);
    }

    /// Penghapusan berjalan sebelum tabel vektor ada.
    #[test]
    fn deletesWorkBeforeVectorTableExists() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = seeded(&dir, false);
        assert!(deleteSource(&mut conn, "s2").unwrap().is_some());
        assert!(deleteNotebook(&mut conn, "n2").unwrap());
    }

    /// Baris yang tidak ada dilaporkan tidak terhapus.
    #[test]
    fn missingRowsReportNothingDeleted() {
        let dir = tempfile::tempdir().unwrap();
        let mut conn = seeded(&dir, true);
        assert!(deleteSource(&mut conn, "nope").unwrap().is_none());
        assert!(!deleteNotebook(&mut conn, "nope").unwrap());
        assert_eq!(count(&conn, "SELECT count(*) FROM chunkVectors"), 3);
    }
}
