//! Retrieval hybrid KNN sqlite-vec dan FTS5 bm25 yang digabung dengan reciprocal rank fusion.
use crate::db::dbError;
use crate::db::vectorTable::{vectorBlob, vectorTableDimension};
use rusqlite::{params, params_from_iter, Connection};

/// Jumlah kandidat dari setiap daftar pencarian.
pub const candidatesPerList: usize = 40;
/// Jumlah passage untuk satu jawaban chat.
pub const passagesPerAnswer: usize = 12;
/// Konstanta k reciprocal rank fusion.
const rrfK: f64 = 60.0;
/// Jumlah maksimum kata penting dalam query FTS5.
const maxQueryTerms: usize = 32;
/// Jumlah kandidat chat yang dinilai ulang reranker sebelum diambil passage teratas.
pub const rerankCandidates: usize = 20;

/// Kata umum bahasa Inggris dan Indonesia yang dibuang dari query FTS5.
const stopwords: &[&str] = &[
    "a", "about", "an", "and", "are", "as", "at", "be", "by", "can", "do", "does", "did", "for", "from",
    "how", "in", "is", "it", "its", "mean", "means", "of", "on", "or", "stand", "stands", "that", "the",
    "this", "to", "was", "were", "what", "when", "where", "which", "who", "why", "with", "explain",
    "describe", "tell", "me", "according", "there", "their", "they", "have", "has", "ada", "adalah",
    "agar", "akan", "apa", "apakah", "atau", "bagaimana", "berapa", "dalam", "dan", "dari", "dengan",
    "di", "ini", "itu", "jelaskan", "juga", "kapan", "ke", "kenapa", "kepanjangan", "maksud", "mana",
    "mengapa", "menurut", "oleh", "pada", "saja", "sebutkan", "secara", "seperti", "siapa", "untuk",
    "yang", "arti", "artinya", "bisa", "dapat", "tentang", "tersebut", "jika", "kalau", "saat", "sebagai",
];

/// Cakupan sumber: chat hanya ready, Studio juga summarizing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum retrievalScope {
    chat,
    studio,
}

impl retrievalScope {
    /// Filter SQL status sumber untuk cakupan.
    fn statusFilter(self) -> &'static str {
        match self {
            retrievalScope::chat => "s.status = 'ready'",
            retrievalScope::studio => "s.status IN ('ready', 'summarizing')",
        }
    }
}

/// Passage hasil retrieval.
#[derive(Debug, Clone, PartialEq)]
pub struct retrievedPassage {
    pub chunkId: i64,
    pub sourceId: String,
    pub sourceTitle: String,
    pub text: String,
}

/// Hasil retrieval beserta kemiripan terbaik dan status cakupan kata kunci.
#[derive(Debug, Clone, PartialEq)]
pub struct retrievalResult {
    pub passages: Vec<retrievedPassage>,
    pub bestSimilarity: Option<f64>,
    pub keywordCovered: bool,
}

impl retrievalResult {
    /// Relevan jika ada passage dan kata kunci tercakup atau kemiripan terbaik mencapai ambang model, bila ada.
    pub fn isRelevant(&self, threshold: Option<f64>) -> bool {
        !self.passages.is_empty()
            && (self.keywordCovered
                || threshold.is_none_or(|threshold| self.bestSimilarity.is_none_or(|similarity| similarity >= threshold)))
    }
}

/// Mengambil kata penting pertanyaan: huruf kecil, minimal 2 karakter, tanpa kata umum dan duplikat.
pub fn queryTerms(question: &str) -> Vec<String> {
    let mut terms: Vec<String> = Vec::new();
    for word in question.split(|c: char| !c.is_alphanumeric()) {
        let term = word.to_lowercase();
        if term.chars().count() >= 2 && !stopwords.contains(&term.as_str()) && !terms.contains(&term) {
            terms.push(term);
        }
        if terms.len() == maxQueryTerms {
            break;
        }
    }
    terms
}

/// Mengapit setiap kata dengan tanda kutip dan menggabungkannya dengan operator.
fn quoted(terms: &[String], operator: &str) -> String {
    terms.iter().map(|term| format!("\"{term}\"")).collect::<Vec<_>>().join(operator)
}

/// Menyusun query FTS5 OR dari kata penting pertanyaan.
pub fn ftsQuery(question: &str) -> Option<String> {
    let terms = queryTerms(question);
    (!terms.is_empty()).then(|| quoted(&terms, " OR "))
}

/// Menggabungkan peringkat beberapa daftar dengan skor 1 / (k + peringkat).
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

/// Mencari chunk dengan FTS5 bm25 di sumber terpilih notebook.
fn keywordSearch(conn: &Connection, notebookId: &str, question: &str, scope: retrievalScope) -> Result<Vec<i64>, dbError> {
    let Some(query) = ftsQuery(question) else { return Ok(Vec::new()) };
    let mut statement = conn.prepare(&format!(
        "SELECT c.id FROM chunksFts
         JOIN chunks c ON c.id = chunksFts.rowid
         JOIN sources s ON s.id = c.sourceId
         WHERE chunksFts MATCH ?1 AND c.notebookId = ?2 AND s.isSelected = 1 AND {}
         ORDER BY bm25(chunksFts)
         LIMIT ?3",
        scope.statusFilter()
    ))?;
    let ids = statement
        .query_map(params![query, notebookId, candidatesPerList as i64], |row| row.get(0))?
        .collect::<Result<Vec<i64>, _>>()?;
    Ok(ids)
}

/// Memeriksa apakah ada satu passage yang memuat semua kata penting pertanyaan.
fn keywordCoverage(conn: &Connection, notebookId: &str, question: &str, scope: retrievalScope) -> Result<bool, dbError> {
    let terms = queryTerms(question);
    if terms.is_empty() {
        return Ok(false);
    }
    let mut statement = conn.prepare(&format!(
        "SELECT count(*) FROM (SELECT c.id FROM chunksFts
         JOIN chunks c ON c.id = chunksFts.rowid
         JOIN sources s ON s.id = c.sourceId
         WHERE chunksFts MATCH ?1 AND c.notebookId = ?2 AND s.isSelected = 1 AND {}
         LIMIT 1)",
        scope.statusFilter()
    ))?;
    Ok(statement.query_row(params![quoted(&terms, " AND "), notebookId], |row| row.get::<_, i64>(0))? > 0)
}

/// Mencari chunk dengan KNN yang dibatasi ke sumber terpilih yang boleh dipakai.
fn vectorSearch(conn: &Connection, notebookId: &str, vector: &[f32], scope: retrievalScope) -> Result<Vec<(i64, f64)>, dbError> {
    if vectorTableDimension(conn)? != Some(vector.len()) {
        return Ok(Vec::new());
    }
    let sourceIds: Vec<String> = {
        let mut statement = conn.prepare(&format!(
            "SELECT s.id FROM sources s WHERE s.notebookId = ?1 AND s.isSelected = 1 AND {}",
            scope.statusFilter()
        ))?;
        statement.query_map(params![notebookId], |row| row.get(0))?.collect::<Result<_, _>>()?
    };
    if sourceIds.is_empty() {
        return Ok(Vec::new());
    }
    let placeholders = vec!["?"; sourceIds.len()].join(", ");
    let mut statement = conn.prepare(&format!(
        "SELECT v.chunkId, v.distance FROM chunkVectors v
         WHERE v.embedding MATCH ? AND k = ? AND v.notebookId = ? AND v.sourceId IN ({placeholders})"
    ))?;
    let blob = vectorBlob(vector);
    let k = candidatesPerList as i64;
    let mut values: Vec<&dyn rusqlite::ToSql> = vec![&blob, &k, &notebookId];
    values.extend(sourceIds.iter().map(|id| id as &dyn rusqlite::ToSql));
    let hits = statement
        .query_map(params_from_iter(values), |row| Ok((row.get::<_, i64>(0)?, 1.0 - row.get::<_, f64>(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(hits)
}

/// Membaca teks dan judul sumber untuk id chunk sesuai urutan.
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

/// Mengurutkan passage menurut skor reranker, atau mempertahankan urutan hybrid tanpa skor yang cocok.
pub fn rerankOrder(passages: Vec<retrievedPassage>, scores: Option<Vec<f64>>, keep: usize) -> Vec<retrievedPassage> {
    let mut ranked: Vec<(usize, retrievedPassage)> = passages.into_iter().enumerate().collect();
    if let Some(scores) = scores.filter(|scores| scores.len() == ranked.len()) {
        ranked.sort_by(|a, b| scores[b.0].total_cmp(&scores[a.0]));
    }
    ranked.into_iter().take(keep).map(|(_, passage)| passage).collect()
}

/// Retrieval hybrid dengan cakupan sumber dan jumlah passage tertentu.
pub fn retrieveScoped(
    conn: &Connection,
    notebookId: &str,
    question: &str,
    queryVector: Option<&[f32]>,
    scope: retrievalScope,
    limit: usize,
) -> Result<retrievalResult, dbError> {
    let vectorHits = match queryVector {
        Some(vector) => vectorSearch(conn, notebookId, vector, scope)?,
        None => Vec::new(),
    };
    let bestSimilarity = vectorHits.iter().map(|(_, similarity)| *similarity).reduce(f64::max);
    let vectorIds: Vec<i64> = vectorHits.iter().map(|(id, _)| *id).collect();
    let keywordIds = keywordSearch(conn, notebookId, question, scope)?;
    let keywordCovered = keywordCoverage(conn, notebookId, question, scope)?;
    let fused: Vec<i64> = reciprocalRankFusion(&[vectorIds, keywordIds]).into_iter().take(limit).collect();
    Ok(retrievalResult { passages: loadPassages(conn, &fused)?, bestSimilarity, keywordCovered })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{connection::openDatabase, migrations::migrate, vectorTable::{ensureVectorTable, insertVectors}};

    /// Retrieval chat dengan jumlah passage bawaan.
    fn retrieve(conn: &Connection, notebookId: &str, question: &str, queryVector: Option<&[f32]>) -> Result<retrievalResult, dbError> {
        retrieveScoped(conn, notebookId, question, queryVector, retrievalScope::chat, passagesPerAnswer)
    }

    /// Skor reranker mengurutkan ulang passage, dan tanpa skor yang cocok urutan hybrid dipertahankan.
    #[test]
    fn rerankOrderSortsByScoreOrKeepsTheHybridOrder() {
        let passages: Vec<retrievedPassage> = (1..=3)
            .map(|id| retrievedPassage { chunkId: id, sourceId: "s".into(), sourceTitle: "S".into(), text: String::new() })
            .collect();
        let ids = |list: Vec<retrievedPassage>| list.into_iter().map(|p| p.chunkId).collect::<Vec<_>>();
        assert_eq!(ids(rerankOrder(passages.clone(), Some(vec![0.1, 2.0, 1.0]), 2)), [2, 3]);
        assert_eq!(ids(rerankOrder(passages.clone(), None, 2)), [1, 2]);
        assert_eq!(ids(rerankOrder(passages, Some(vec![5.0]), 3)), [1, 2, 3]);
    }

    /// SQL data contoh untuk tes.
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

    /// Membuat database berisi data contoh.
    fn seeded(dir: &tempfile::TempDir) -> Connection {
        let mut conn = openDatabase(&dir.path().join("arunika.db")).unwrap();
        migrate(&mut conn, &dir.path().join("backups"), 0).unwrap();
        conn.execute_batch(seedSql).unwrap();
        conn
    }

    /// Menambahkan vektor contoh.
    fn withVectors(conn: &Connection) {
        ensureVectorTable(conn, 2).unwrap();
        insertVectors(conn, "n1", "s1", &[(1, vec![1.0, 0.0]), (2, vec![0.0, 1.0])]).unwrap();
        insertVectors(conn, "n1", "s2", &[(3, vec![1.0, 0.0])]).unwrap();
        insertVectors(conn, "n1", "s3", &[(4, vec![1.0, 0.0])]).unwrap();
        insertVectors(conn, "n2", "s4", &[(5, vec![1.0, 0.0])]).unwrap();
    }

    /// Query FTS5 mengutip setiap kata dan membuang kata umum.
    #[test]
    fn ftsQueryQuotesEveryTermAndSkipsCommonWords() {
        assert_eq!(ftsQuery("What is \"Q4_K_M\"?").as_deref(), Some("\"q4\""));
        assert_eq!(ftsQuery("NEAR OR -minus *star").as_deref(), Some("\"near\" OR \"minus\" OR \"star\""));
        assert_eq!(queryTerms("Apa kepanjangan FIGRF?"), ["figrf"]);
        assert_eq!(queryTerms("What does SMOTE stand for?"), ["smote"]);
        assert_eq!(ftsQuery("?! a"), None);
        assert_eq!(ftsQuery("What is it?"), None);
    }

    /// Pertanyaan pendek yang tercakup kata kunci lolos ambang.
    #[test]
    fn shortQuestionCoveredByKeywordsPassesTheThreshold() {
        let dir = tempfile::tempdir().unwrap();
        let conn = seeded(&dir);
        withVectors(&conn);
        let covered = retrieve(&conn, "n1", "What are quantized weights?", Some(&[-1.0, 0.2])).unwrap();
        assert!(covered.keywordCovered && covered.isRelevant(Some(0.7)));
        let unselected = retrieve(&conn, "n1", "What is an unselected source?", Some(&[-1.0, 0.2])).unwrap();
        assert!(!unselected.keywordCovered);
        let missing = retrieve(&conn, "n1", "What is LightGBM?", Some(&[-1.0, 0.2])).unwrap();
        assert!(!missing.isRelevant(Some(0.7)));
        assert!(missing.isRelevant(None), "an uncalibrated model leaves the decision to the chat model");
    }

    /// Karakter khusus tidak merusak query SQL.
    #[test]
    fn specialCharactersNeverBreakTheSqlQuery() {
        let dir = tempfile::tempdir().unwrap();
        let conn = seeded(&dir);
        for question in ["\"quantized", "weights*", "-cache", "NEAR(weights cache)", "weights OR", "AND NOT", "a\"b'c", ")("] {
            assert!(retrieve(&conn, "n1", question, None).is_ok(), "{question}");
        }
    }

    /// Pencarian kata kunci hanya memakai sumber terpilih yang ready di notebook itu.
    #[test]
    fn keywordSearchUsesOnlySelectedReadySourcesOfTheNotebook() {
        let dir = tempfile::tempdir().unwrap();
        let conn = seeded(&dir);
        let result = retrieve(&conn, "n1", "quantized weights", None).unwrap();
        assert_eq!(result.passages.iter().map(|p| p.chunkId).collect::<Vec<_>>(), [1]);
        assert_eq!(result.passages[0].sourceTitle, "Alpha");
        assert_eq!(result.bestSimilarity, None);
        assert!(result.isRelevant(Some(0.7)));
    }

    /// Pencarian vektor menyaring sumber dan melaporkan kemiripan.
    #[test]
    fn vectorSearchFiltersSourcesAndReportsSimilarity() {
        let dir = tempfile::tempdir().unwrap();
        let conn = seeded(&dir);
        withVectors(&conn);
        let result = retrieve(&conn, "n1", "zzz", Some(&[1.0, 0.0])).unwrap();
        assert_eq!(result.passages.iter().map(|p| p.chunkId).collect::<Vec<_>>(), [1, 2]);
        assert!((result.bestSimilarity.unwrap() - 1.0).abs() < 1e-6);
        assert!(result.isRelevant(Some(0.7)));
        let other = retrieve(&conn, "n1", "cache", Some(&[1.0, 0.0, 0.0])).unwrap();
        assert_eq!((other.passages.len(), other.bestSimilarity), (1, None));
    }

    /// Sumber terpilih tetap ditemukan walau chunk terdekat berasal dari sumber yang tidak dipilih.
    #[test]
    fn selectedSourceIsFoundBehindManyCloserUnselectedChunks() {
        let dir = tempfile::tempdir().unwrap();
        let conn = seeded(&dir);
        ensureVectorTable(&conn, 2).unwrap();
        let closer: Vec<(i64, Vec<f32>)> = (100..100 + candidatesPerList as i64 + 1).map(|id| (id, vec![1.0, 0.0])).collect();
        for (id, _) in &closer {
            conn.execute(
                "INSERT INTO chunks (id, sourceId, notebookId, ordinal, text, charStart, charEnd, tokenCount)
                 VALUES (?1, 's2', 'n1', ?1, 'unselected', 0, 1, 1)",
                params![id],
            )
            .unwrap();
        }
        insertVectors(&conn, "n1", "s2", &closer).unwrap();
        insertVectors(&conn, "n1", "s1", &[(1, vec![0.6, 0.8])]).unwrap();
        let result = retrieve(&conn, "n1", "zzz", Some(&[1.0, 0.0])).unwrap();
        assert_eq!(result.passages.iter().map(|p| p.chunkId).collect::<Vec<_>>(), [1]);
        assert!((result.bestSimilarity.unwrap() - 0.6).abs() < 1e-6);
    }

    /// Kemiripan rendah tidak relevan.
    #[test]
    fn lowSimilarityIsNotRelevant() {
        let result = retrievalResult {
            passages: vec![retrievedPassage { chunkId: 1, sourceId: "s1".into(), sourceTitle: "A".into(), text: "t".into() }],
            bestSimilarity: Some(0.65),
            keywordCovered: false,
        };
        assert!(!result.isRelevant(Some(0.7)));
        assert!(!retrievalResult { passages: Vec::new(), bestSimilarity: None, keywordCovered: true }.isRelevant(None));
    }

    /// Fusion mengunggulkan chunk yang muncul di kedua daftar.
    #[test]
    fn fusionRewardsAgreementBetweenLists() {
        assert_eq!(reciprocalRankFusion(&[vec![10, 20, 30], vec![30, 40]]), [30, 10, 20, 40]);
        assert_eq!(reciprocalRankFusion(&[vec![], vec![]]), Vec::<i64>::new());
    }

    /// Retrieval notebook 300 sumber dengan vektor bge-m3 (1024 dimensi) tetap di bawah 300 ms.
    #[test]
    #[ignore = "benchmark; butuh build release"]
    fn largeNotebookRetrievalStaysWithinBudget() {
        const sourceCount: usize = 300;
        const chunksPerSource: usize = 100;
        const dimension: usize = 1024;
        let dir = tempfile::tempdir().unwrap();
        let mut conn = openDatabase(&dir.path().join("arunika.db")).unwrap();
        migrate(&mut conn, &dir.path().join("backups"), 0).unwrap();
        ensureVectorTable(&conn, dimension).unwrap();
        let mut seed: u64 = 42;
        let mut next = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize
        };
        let words: Vec<String> = (0..3000).map(|index| format!("word{index}")).collect();
        let tx = conn.transaction().unwrap();
        tx.execute("INSERT INTO notebooks (id, title, createdAt, updatedAt) VALUES ('n1', 'Large', 0, 0)", []).unwrap();
        let mut chunkId: i64 = 0;
        for source in 0..sourceCount {
            let sourceId = format!("s{source}");
            tx.execute(
                "INSERT INTO sources (id, notebookId, kind, title, storedFileName, byteSize, contentHash, status, isSelected,
                                      createdAt, updatedAt) VALUES (?1, 'n1', 'pdf', ?1, ?1, 1, ?1, 'ready', 1, 0, 0)",
                params![sourceId],
            )
            .unwrap();
            let mut pairs = Vec::new();
            for ordinal in 0..chunksPerSource {
                chunkId += 1;
                let mut text: Vec<String> = (0..220).map(|_| words[next() % words.len()].clone()).collect();
                if next() % 10 == 0 {
                    text.push("SMOTE results".into());
                }
                text.push("the RF model".into());
                tx.execute(
                    "INSERT INTO chunks (id, sourceId, notebookId, ordinal, text, charStart, charEnd, tokenCount)
                     VALUES (?1, ?2, 'n1', ?3, ?4, 0, 1, 300)",
                    params![chunkId, sourceId, ordinal as i64, text.join(" ")],
                )
                .unwrap();
                let vector: Vec<f32> = (0..dimension).map(|_| (next() % 1000) as f32 / 1000.0 - 0.5).collect();
                pairs.push((chunkId, vector));
            }
            insertVectors(&tx, "n1", &sourceId, &pairs).unwrap();
        }
        tx.commit().unwrap();
        let query: Vec<f32> = (0..dimension).map(|_| (next() % 1000) as f32 / 1000.0 - 0.5).collect();
        let questions = [
            "What does SMOTE stand for?",
            "What does RF stand for?",
            "How do word12 and word345 relate to word2001 in the evaluation of word77?",
        ];
        for question in questions {
            retrieve(&conn, "n1", question, Some(&query)).unwrap();
            let started = std::time::Instant::now();
            for _ in 0..5 {
                retrieve(&conn, "n1", question, Some(&query)).unwrap();
            }
            let average = started.elapsed() / 5;
            println!("{question}: rata-rata {average:?} untuk {} chunk", sourceCount * chunksPerSource);
            assert!(average < std::time::Duration::from_millis(300), "NFR-PERF-06 dilanggar: {average:?}");
        }
    }
}
