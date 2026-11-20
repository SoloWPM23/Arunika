//! Tabel vektor chunkVectors (sqlite-vec). Dimensinya mengikuti embedding model aktif.

use super::dbError;
use rusqlite::{Connection, OptionalExtension};

pub const maxDimension: usize = 4096;

pub fn vectorTableDimension(conn: &Connection) -> Result<Option<usize>, dbError> {
    let sql: Option<String> = conn
        .query_row("SELECT sql FROM sqlite_master WHERE name = 'chunkVectors'", [], |row| {
            row.get(0)
        })
        .optional()?;
    Ok(sql.and_then(|text| {
        let lower = text.to_lowercase();
        let start = lower.find("float[")? + "float[".len();
        let end = start + lower[start..].find(']')?;
        lower[start..end].trim().parse().ok()
    }))
}

/// Membuat chunkVectors dengan dimensi tertentu. Mengembalikan true jika tabel dibuat atau dibuat ulang.
pub fn ensureVectorTable(conn: &Connection, dimension: usize) -> Result<bool, dbError> {
    if dimension == 0 || dimension > maxDimension {
        return Err(dbError::invalid(format!("embedding dimension {dimension} out of range")));
    }
    if vectorTableDimension(conn)? == Some(dimension) {
        return Ok(false);
    }
    conn.execute_batch(&format!(
        "DROP TABLE IF EXISTS chunkVectors;
         CREATE VIRTUAL TABLE chunkVectors USING vec0(
           chunkId integer primary key,
           notebookId text partition key,
           sourceId text,
           embedding float[{dimension}] distance_metric=cosine
         );"
    ))?;
    Ok(true)
}

/// Vektor dalam format blob float32 little-endian yang dibaca sqlite-vec.
pub fn vectorBlob(vector: &[f32]) -> Vec<u8> {
    vector.iter().flat_map(|value| value.to_le_bytes()).collect()
}

/// Menyimpan vektor chunk satu sumber. Vektor lama untuk chunk yang sama diganti.
pub fn insertVectors(
    conn: &Connection,
    notebookId: &str,
    sourceId: &str,
    vectors: &[(i64, Vec<f32>)],
) -> Result<(), dbError> {
    let mut remove = conn.prepare("DELETE FROM chunkVectors WHERE chunkId = ?1")?;
    let mut insert =
        conn.prepare("INSERT INTO chunkVectors (chunkId, notebookId, sourceId, embedding) VALUES (?1, ?2, ?3, ?4)")?;
    for (chunkId, vector) in vectors {
        remove.execute(rusqlite::params![chunkId])?;
        insert.execute(rusqlite::params![chunkId, notebookId, sourceId, vectorBlob(vector)])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::connection::openDatabase;
    use rusqlite::params;

    fn vectorBytes(dimension: usize) -> Vec<u8> {
        (0..dimension).flat_map(|i| (i as f32).to_le_bytes()).collect()
    }

    #[test]
    fn missingTableHasNoDimension() {
        let dir = tempfile::tempdir().unwrap();
        let conn = openDatabase(&dir.path().join("arunika.db")).unwrap();
        assert_eq!(vectorTableDimension(&conn).unwrap(), None);
    }

    #[test]
    fn createsOnceAndRecreatesOnDimensionChange() {
        let dir = tempfile::tempdir().unwrap();
        let conn = openDatabase(&dir.path().join("arunika.db")).unwrap();
        assert!(ensureVectorTable(&conn, 768).unwrap());
        assert_eq!(vectorTableDimension(&conn).unwrap(), Some(768));
        assert!(!ensureVectorTable(&conn, 768).unwrap());

        conn.execute(
            "INSERT INTO chunkVectors (chunkId, notebookId, sourceId, embedding) \
             VALUES (1, 'nb', 's1', ?1)",
            params![vectorBytes(768)],
        )
        .unwrap();
        assert!(ensureVectorTable(&conn, 384).unwrap());
        assert_eq!(vectorTableDimension(&conn).unwrap(), Some(384));
        let count: i64 =
            conn.query_row("SELECT count(*) FROM chunkVectors", [], |r| r.get(0)).unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn rejectsInvalidDimensions() {
        let dir = tempfile::tempdir().unwrap();
        let conn = openDatabase(&dir.path().join("arunika.db")).unwrap();
        assert!(matches!(ensureVectorTable(&conn, 0), Err(dbError::invalid(_))));
        assert!(matches!(ensureVectorTable(&conn, maxDimension + 1), Err(dbError::invalid(_))));
        assert_eq!(vectorTableDimension(&conn).unwrap(), None);
    }

    #[test]
    fn insertedVectorsAreSearchableAndReplaceable() {
        let dir = tempfile::tempdir().unwrap();
        let conn = openDatabase(&dir.path().join("arunika.db")).unwrap();
        ensureVectorTable(&conn, 2).unwrap();
        insertVectors(&conn, "n1", "s1", &[(1, vec![1.0, 0.0]), (2, vec![0.0, 1.0])]).unwrap();
        insertVectors(&conn, "n1", "s1", &[(2, vec![0.9, 0.1])]).unwrap();
        let nearest: Vec<i64> = conn
            .prepare("SELECT chunkId FROM chunkVectors WHERE embedding MATCH ?1 AND k = 2 AND notebookId = 'n1' ORDER BY distance")
            .unwrap()
            .query_map(params![vectorBlob(&[1.0, 0.0])], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(nearest, [1, 2]);
        let count: i64 = conn.query_row("SELECT count(*) FROM chunkVectors", [], |r| r.get(0)).unwrap();
        assert_eq!(count, 2);
    }
}
