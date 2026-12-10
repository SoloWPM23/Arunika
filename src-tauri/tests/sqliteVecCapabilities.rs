//! Tes kemampuan SQLite yang dibutuhkan: pragma, FTS5, JSON, dan sqlite-vec.
#![allow(non_snake_case)]

use arunikaLib::db::connection::openDatabase;
use rusqlite::{params, Connection};

/// Mengubah vektor menjadi blob float32.
fn vectorBytes(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_le_bytes()).collect()
}

/// Membuka database sementara.
fn openTemp(dir: &tempfile::TempDir) -> Connection {
    openDatabase(&dir.path().join("test.db")).expect("open database")
}

/// Pragma wajib diterapkan.
#[test]
fn pragmasAreApplied() {
    let dir = tempfile::tempdir().unwrap();
    let conn = openTemp(&dir);
    let journal: String = conn.query_row("PRAGMA journal_mode", [], |r| r.get(0)).unwrap();
    let foreignKeys: i64 = conn.query_row("PRAGMA foreign_keys", [], |r| r.get(0)).unwrap();
    let synchronous: i64 = conn.query_row("PRAGMA synchronous", [], |r| r.get(0)).unwrap();
    assert_eq!(journal, "wal");
    assert_eq!(foreignKeys, 1);
    assert_eq!(synchronous, 1);
}

/// FTS5 dan JSON tersedia.
#[test]
fn fts5AndJsonAreAvailable() {
    let dir = tempfile::tempdir().unwrap();
    let conn = openTemp(&dir);
    conn.execute_batch(
        "CREATE VIRTUAL TABLE f USING fts5(text, tokenize = 'unicode61 remove_diacritics 2');
         INSERT INTO f (text) VALUES ('kuantisasi model lokal');",
    )
    .unwrap();
    let hits: i64 = conn
        .query_row("SELECT count(*) FROM f WHERE f MATCH 'kuantisasi'", [], |r| r.get(0))
        .unwrap();
    let valid: i64 = conn.query_row("SELECT json_valid('[1, 2]')", [], |r| r.get(0)).unwrap();
    assert_eq!(hits, 1);
    assert_eq!(valid, 1);
}

/// sqlite-vec mendukung partisi, filter metadata, dan cosine.
#[test]
fn vecSupportsPartitionMetadataFilterAndCosine() {
    let dir = tempfile::tempdir().unwrap();
    let conn = openTemp(&dir);
    let version: String = conn.query_row("SELECT vec_version()", [], |r| r.get(0)).unwrap();
    assert!(version.starts_with("v0.1."), "unexpected sqlite-vec version {version}");

    conn.execute_batch(
        "CREATE VIRTUAL TABLE v USING vec0(
           chunkId integer primary key,
           notebookId text partition key,
           sourceId text,
           embedding float[3] distance_metric=cosine
         );",
    )
    .unwrap();
    let rows = [
        (1_i64, "nbA", "s1", [1.0_f32, 0.0, 0.0]),
        (2, "nbA", "s2", [0.9, 0.1, 0.0]),
        (3, "nbA", "s3", [0.0, 1.0, 0.0]),
        (4, "nbB", "s1", [1.0, 0.0, 0.0]),
    ];
    for (id, notebookId, sourceId, vector) in rows {
        conn.execute(
            "INSERT INTO v (chunkId, notebookId, sourceId, embedding) VALUES (?1, ?2, ?3, ?4)",
            params![id, notebookId, sourceId, vectorBytes(&vector)],
        )
        .unwrap();
    }

    let query = vectorBytes(&[1.0, 0.0, 0.0]);
    let knn = |extraFilter: &str| -> Vec<i64> {
        let sql = format!(
            "SELECT chunkId FROM v WHERE embedding MATCH ?1 AND k = 10 \
             AND notebookId = 'nbA' {extraFilter} ORDER BY distance"
        );
        let mut statement = conn.prepare(&sql).unwrap();
        statement
            .query_map(params![query], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    assert_eq!(knn(""), vec![1, 2, 3]);
    assert_eq!(knn("AND sourceId IN ('s1', 's3')"), vec![1, 3]);

    let distance: f64 = conn
        .query_row(
            "SELECT vec_distance_cosine(?1, ?2)",
            params![vectorBytes(&[1.0, 0.0, 0.0]), vectorBytes(&[0.0, 1.0, 0.0])],
            |r| r.get(0),
        )
        .unwrap();
    assert!((distance - 1.0).abs() < 1e-6);

    conn.execute("DELETE FROM v WHERE sourceId = 's2'", []).unwrap();
    conn.execute("DELETE FROM v WHERE notebookId = 'nbB'", []).unwrap();
    let mut statement = conn.prepare("SELECT chunkId FROM v ORDER BY chunkId").unwrap();
    let remaining: Vec<i64> =
        statement.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
    assert_eq!(remaining, vec![1, 3]);
}
