//! Retrieval hybrid untuk chat (CHT-02, CHT-03, CHT-04): KNN sqlite-vec dan FTS5 bm25, masing-masing
//! 40 kandidat, digabung dengan Reciprocal Rank Fusion. Hanya sumber yang dicentang dan `ready` dipakai.

use crate::db::dbError;
use crate::db::vectorTable::{vectorBlob, vectorTableDimension};
use rusqlite::{params, params_from_iter, Connection};

pub const candidatesPerList: usize = 40;
pub const passagesPerAnswer: usize = 8;
const rrfK: f64 = 60.0;
const maxQueryTerms: usize = 32;
/// Kemiripan cosine minimum passage terbaik (CHT-04). Diukur dari eval set pada 2026-11-20:
/// pertanyaan di sumber paling rendah 0,722, pertanyaan di luar topik 0,673 dan 0,683.
pub const relevanceThreshold: f64 = 0.70;

#[derive(Debug, Clone, PartialEq)]
pub struct retrievedPassage {
    pub chunkId: i64,
    pub sourceId: String,
    pub sourceTitle: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct retrievalResult {
    pub passages: Vec<retrievedPassage>,
    /// Kemiripan cosine passage terbaik dari pencarian vektor; None jika tidak ada vektor
    /// (misalnya selama re-index, SET-03).
    pub bestSimilarity: Option<f64>,
}

impl retrievalResult {
    /// Tanpa passage, atau passage terbaik terlalu jauh dari pertanyaan, jawaban tetap dipakai
    /// tanpa memanggil model (CHT-04).
    pub fn isRelevant(&self) -> bool {
        !self.passages.is_empty() && self.bestSimilarity.is_none_or(|similarity| similarity >= relevanceThreshold)
    }
}

/// Query FTS5 dari kata-kata pertanyaan. Setiap kata diapit tanda kutip dan digabung dengan OR,
/// sehingga karakter dan kata khusus FTS5 dari pengguna (`"`, `*`, `-`, NEAR, OR) tidak dieksekusi.
pub fn ftsQuery(question: &str) -> Option<String> {
    let mut terms: Vec<String> = Vec::new();
    for word in question.split(|c: char| !c.is_alphanumeric()) {
        let term = word.to_lowercase();
        if term.chars().count() >= 2 && !terms.contains(&term) {
            terms.push(term);
        }
        if terms.len() == maxQueryTerms {
            break;
        }
    }
    (!terms.is_empty()).then(|| terms.iter().map(|term| format!("\"{term}\"")).collect::<Vec<_>>().join(" OR "))
}

/// Peringkat gabungan: setiap daftar menyumbang 1 / (60 + peringkat).
pub fn reciprocalRankFusion(lists: &[Vec<i64>]) -> Vec<i64> {
    let mut scores: Vec<(i64, f64)> = Vec::new();
    for list in lists {
        for (rank, id) in list.iter().enumerate() {
            let score = 1.0 / (rrfK + rank as f64 + 1.0);
            match scores.iter_mut().find(|(existing, _)| existing == id) {
                Some(entry) => entry.1 += score,
                None => scores.push((*id, score)),
            }
        }
    }
    scores.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    scores.into_iter().map(|(id, _)| id).collect()
}

fn keywordSearch(conn: &Connection, notebookId: &str, question: &str) -> Result<Vec<i64>, dbError> {
    let Some(query) = ftsQuery(question) else { return Ok(Vec::new()) };
    let mut statement = conn.prepare(
        "SELECT c.id FROM chunksFts
         JOIN chunks c ON c.id = chunksFts.rowid
         JOIN sources s ON s.id = c.sourceId
         WHERE chunksFts MATCH ?1 AND c.notebookId = ?2 AND s.isSelected = 1 AND s.status = 'ready'
         ORDER BY bm25(chunksFts)
         LIMIT ?3",
    )?;
    let ids = statement
        .query_map(params![query, notebookId, candidatesPerList as i64], |row| row.get(0))?
        .collect::<Result<Vec<i64>, _>>()?;
    Ok(ids)
}

/// Kandidat KNN beserta kemiripannya, setelah disaring ke sumber yang dicentang dan `ready`.
fn vectorSearch(conn: &Connection, notebookId: &str, vector: &[f32]) -> Result<Vec<(i64, f64)>, dbError> {
    if vectorTableDimension(conn)? != Some(vector.len()) {
        return Ok(Vec::new());
    }
    let mut statement = conn.prepare(
        "SELECT v.chunkId, v.distance FROM chunkVectors v
         WHERE v.embedding MATCH ?1 AND k = ?2 AND v.notebookId = ?3",
    )?;
    let hits = statement
        .query_map(params![vectorBlob(vector), candidatesPerList as i64, notebookId], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, f64>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let usable = usableChunks(conn, &hits.iter().map(|(id, _)| *id).collect::<Vec<_>>())?;
    Ok(hits
        .into_iter()
        .filter(|(id, _)| usable.contains(id))
        .map(|(id, distance)| (id, 1.0 - distance))
        .collect())
}

fn usableChunks(conn: &Connection, ids: &[i64]) -> Result<Vec<i64>, dbError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let placeholders = vec!["?"; ids.len()].join(", ");
    let mut statement = conn.prepare(&format!(
        "SELECT c.id FROM chunks c JOIN sources s ON s.id = c.sourceId
         WHERE c.id IN ({placeholders}) AND s.isSelected = 1 AND s.status = 'ready'"
    ))?;
    let usable = statement.query_map(params_from_iter(ids.iter()), |row| row.get(0))?.collect::<Result<Vec<i64>, _>>()?;
    Ok(usable)
}

fn loadPassages(conn: &Connection, ids: &[i64]) -> Result<Vec<retrievedPassage>, dbError> {
    let mut statement = conn.prepare(
        "SELECT c.id, c.sourceId, s.title, c.text FROM chunks c JOIN sources s ON s.id = c.sourceId WHERE c.id = ?1",
    )?;
    let mut passages = Vec::new();
    for id in ids {
        passages.push(statement.query_row(params![id], |row| {
            Ok(retrievedPassage { chunkId: row.get(0)?, sourceId: row.get(1)?, sourceTitle: row.get(2)?, text: row.get(3)? })
        })?);
    }
    Ok(passages)
}

/// Pencarian hybrid untuk satu pertanyaan. `queryVector` None berarti hanya FTS5 yang dipakai.
pub fn retrieve(
    conn: &Connection,
    notebookId: &str,
    question: &str,
    queryVector: Option<&[f32]>,
) -> Result<retrievalResult, dbError> {
    let vectorHits = match queryVector {
        Some(vector) => vectorSearch(conn, notebookId, vector)?,
        None => Vec::new(),
    };
    let bestSimilarity = vectorHits.iter().map(|(_, similarity)| *similarity).reduce(f64::max);
    let vectorIds: Vec<i64> = vectorHits.iter().map(|(id, _)| *id).collect();
    let keywordIds = keywordSearch(conn, notebookId, question)?;
    let fused: Vec<i64> = reciprocalRankFusion(&[vectorIds, keywordIds]).into_iter().take(passagesPerAnswer).collect();
    Ok(retrievalResult { passages: loadPassages(conn, &fused)?, bestSimilarity })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{connection::openDatabase, migrations::migrate, vectorTable::{ensureVectorTable, insertVectors}};

    const seedSql: &str = "
        INSERT INTO notebooks (id, title, createdAt, updatedAt) VALUES ('n1', 'One', 0, 0), ('n2', 'Two', 0, 0);
        INSERT INTO sources (id, notebookId, kind, title, storedFileName, byteSize, contentHash, status,
                             isSelected, createdAt, updatedAt) VALUES
          ('s1', 'n1', 'pdf', 'Alpha', 's1.pdf', 1, 'h1', 'ready', 1, 0, 0),
          ('s2', 'n1', 'txt', 'Beta', 's2.txt', 1, 'h2', 'ready', 0, 0, 0),
          ('s3', 'n1', 'txt', 'Gamma', 's3.txt', 1, 'h3', 'embedding', 1, 0, 0),
          ('s4', 'n2', 'txt', 'Delta', 's4.txt', 1, 'h4', 'ready', 1, 0, 0);
        INSERT INTO chunks (id, sourceId, notebookId, ordinal, text, charStart, charEnd, tokenCount) VALUES
          (1, 's1', 'n1', 0, 'Quantized weights need four bits per parameter', 0, 10, 8),
          (2, 's1', 'n1', 1, 'The KV cache grows with context length', 10, 20, 8),
          (3, 's2', 'n1', 0, 'Quantized weights in an unselected source', 0, 10, 8),
          (4, 's3', 'n1', 0, 'Quantized weights in a source still embedding', 0, 10, 8),
          (5, 's4', 'n2', 0, 'Quantized weights in another notebook', 0, 10, 8);
    ";

    fn seeded(dir: &tempfile::TempDir) -> Connection {
        let mut conn = openDatabase(&dir.path().join("arunika.db")).unwrap();
        migrate(&mut conn, &dir.path().join("backups"), 0).unwrap();
        conn.execute_batch(seedSql).unwrap();
        conn
    }

    fn withVectors(conn: &Connection) {
        ensureVectorTable(conn, 2).unwrap();
        insertVectors(conn, "n1", "s1", &[(1, vec![1.0, 0.0]), (2, vec![0.0, 1.0])]).unwrap();
        insertVectors(conn, "n1", "s2", &[(3, vec![1.0, 0.0])]).unwrap();
        insertVectors(conn, "n1", "s3", &[(4, vec![1.0, 0.0])]).unwrap();
        insertVectors(conn, "n2", "s4", &[(5, vec![1.0, 0.0])]).unwrap();
    }

    #[test]
    fn ftsQueryQuotesEveryTerm() {
        assert_eq!(ftsQuery("What is \"Q4_K_M\"?").as_deref(), Some("\"what\" OR \"is\" OR \"q4\""));
        assert_eq!(ftsQuery("NEAR OR -minus *star").as_deref(), Some("\"near\" OR \"or\" OR \"minus\" OR \"star\""));
        assert_eq!(ftsQuery("?! a"), None);
    }

    #[test]
    fn specialCharactersNeverBreakTheSqlQuery() {
        let dir = tempfile::tempdir().unwrap();
        let conn = seeded(&dir);
        for question in ["\"quantized", "weights*", "-cache", "NEAR(weights cache)", "weights OR", "AND NOT", "a\"b'c", ")("] {
            assert!(retrieve(&conn, "n1", question, None).is_ok(), "{question}");
        }
    }

    #[test]
    fn keywordSearchUsesOnlySelectedReadySourcesOfTheNotebook() {
        let dir = tempfile::tempdir().unwrap();
        let conn = seeded(&dir);
        let result = retrieve(&conn, "n1", "quantized weights", None).unwrap();
        assert_eq!(result.passages.iter().map(|p| p.chunkId).collect::<Vec<_>>(), [1]);
        assert_eq!(result.passages[0].sourceTitle, "Alpha");
        assert_eq!(result.bestSimilarity, None);
        assert!(result.isRelevant());
    }

    #[test]
    fn vectorSearchFiltersSourcesAndReportsSimilarity() {
        let dir = tempfile::tempdir().unwrap();
        let conn = seeded(&dir);
        withVectors(&conn);
        let result = retrieve(&conn, "n1", "zzz", Some(&[1.0, 0.0])).unwrap();
        assert_eq!(result.passages.iter().map(|p| p.chunkId).collect::<Vec<_>>(), [1, 2]);
        assert!((result.bestSimilarity.unwrap() - 1.0).abs() < 1e-6);
        assert!(result.isRelevant());
        // Vektor dengan dimensi lain (embedding model berganti) diabaikan, FTS5 tetap jalan.
        let other = retrieve(&conn, "n1", "cache", Some(&[1.0, 0.0, 0.0])).unwrap();
        assert_eq!((other.passages.len(), other.bestSimilarity), (1, None));
    }

    #[test]
    fn lowSimilarityIsNotRelevant() {
        let result = retrievalResult {
            passages: vec![retrievedPassage { chunkId: 1, sourceId: "s1".into(), sourceTitle: "A".into(), text: "t".into() }],
            bestSimilarity: Some(0.65),
        };
        assert!(!result.isRelevant());
        assert!(!retrievalResult { passages: Vec::new(), bestSimilarity: None }.isRelevant());
    }

    #[test]
    fn fusionRewardsAgreementBetweenLists() {
        assert_eq!(reciprocalRankFusion(&[vec![10, 20, 30], vec![30, 40]]), [30, 10, 20, 40]);
        assert_eq!(reciprocalRankFusion(&[vec![], vec![]]), Vec::<i64>::new());
    }
}
