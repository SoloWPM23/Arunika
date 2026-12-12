//! Langkah job ingest dan re-index: extract, embed, lalu source guide.
use crate::aiGate::aiGate;
use crate::db::dbError;
use crate::db::jobRepository::{self, job};
use crate::db::runtimeSettings::getRuntimeSettings;
use crate::db::settingsRepository::setSetting;
use crate::db::sourceRepository::{self as sources, extractedChunk};
use crate::db::vectorTable::{ensureVectorTable, insertVectors, vectorTableDimension};
use crate::fileStore::sourcesDir;
use crate::storage::openedDataDir;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Jumlah chunk per batch embedding.
pub const embedBatchSize: i64 = 32;
/// Anggaran token minimum per kelompok source guide.
pub const minGuideBudget: i64 = 1024;

/// Error satu langkah job beserta jenisnya.
#[derive(Debug, Clone, PartialEq)]
pub struct stepError {
    pub kind: String,   
    pub message: String,
}

impl stepError {
    /// Membuat error langkah.
    pub fn new(kind: &str, message: impl Into<String>) -> Self {
        Self { kind: kind.into(), message: message.into() }
    }
}

impl From<dbError> for stepError {
    /// Mengubah error database menjadi error langkah.
    fn from(error: dbError) -> Self {
        Self::new("internal", error.to_string())
    }
}

impl From<rusqlite::Error> for stepError {
    /// Mengubah error SQLite menjadi error langkah.
    fn from(error: rusqlite::Error) -> Self {
        Self::new("internal", error.to_string())
    }
}

/// Hasil ekstraksi dari sidecar.
#[derive(Debug, Clone, Deserialize)]
pub struct extraction {
    pub markdown: String,
    pub pageCount: Option<i64>,
    pub pageMap: Option<Value>,
    pub chunks: Vec<extractedChunk>,
}

/// Ringkasan dan topik source guide.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct guide {
    pub summary: String,
    pub topics: Vec<String>,
}

/// Operasi sidecar yang dibutuhkan ingest.
pub trait ingestBackend: Send + Sync {
    /// Mengekstrak dan memecah file sumber.
    fn extract(&self, path: &Path, kind: &str) -> impl Future<Output = Result<extraction, stepError>> + Send;
    /// Membuat embedding dokumen dan mengembalikan nama model yang membuatnya.
    fn embedDocuments(&self, texts: Vec<String>) -> impl Future<Output = Result<(Vec<Vec<f32>>, String), stepError>> + Send;
    /// Membuat guide untuk satu bagian atau seluruh sumber.
    fn guidePart(
        &self,
        texts: Vec<String>,
        outputLanguage: &str,
        isWholeSource: bool,
    ) -> impl Future<Output = Result<guide, stepError>> + Send;
    /// Menggabungkan guide bagian.
    fn guideCombine(&self, parts: Vec<guide>, outputLanguage: &str) -> impl Future<Output = Result<guide, stepError>> + Send;
}

/// Pengaturan model untuk job ingest.
pub struct ingestSettings {
    pub embeddingModel: String,
    pub contextWindow: u32,
}

/// Hasil satu langkah job.
#[derive(Debug, PartialEq)]
pub enum stepResult {
    next,
    done,
    sourceGone,
}

/// Slot folder data yang dibagi antar-thread.
pub type dataSlot = Mutex<Option<openedDataDir>>;

/// Menjalankan pekerjaan dengan koneksi dan folder data yang terbuka.
fn withData<T>(data: &dataSlot, work: impl FnOnce(&mut Connection, &Path) -> Result<T, stepError>) -> Result<T, stepError> {
    let mut guard = data.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let opened = guard.as_mut().ok_or_else(|| stepError::new("internal", "data folder is not configured"))?;
    let dataDir = opened.dataDir.clone();
    work(&mut opened.connection, &dataDir)
}

/// Membagi chunk menjadi kelompok yang muat di anggaran token.
pub fn guideGroups(tokenCounts: &[i64], budget: i64) -> Vec<std::ops::Range<usize>> {
    let mut groups = Vec::new();
    let mut start = 0;
    let mut used = 0;
    for (index, tokens) in tokenCounts.iter().enumerate() {
        if index > start && used + tokens > budget {
            groups.push(start..index);
            start = index;
            used = 0;
        }
        used += tokens;
    }
    if start < tokenCounts.len() {
        groups.push(start..tokenCounts.len());
    }
    groups
}

/// Anggaran token kelompok guide: setengah context window, dengan batas bawah.
fn guideBudget(contextWindow: u32) -> i64 {
    (i64::from(contextWindow) / 2).max(minGuideBudget)
}

/// Mengambil id sumber job.
fn sourceIdOf(job: &job) -> Result<String, stepError> {
    job.sourceId.clone().ok_or_else(|| stepError::new("internal", "job has no source"))
}

/// Menjalankan satu langkah job ingest atau re-index dan menyimpan posisinya.
pub async fn runStep<B: ingestBackend>(
    data: &dataSlot,
    gate: &Arc<aiGate>,
    backend: &B,
    job: &mut job,
    settings: &ingestSettings,
    now: i64,
) -> Result<stepResult, stepError> {
    let sourceId = sourceIdOf(job)?;
    let Some((notebookId, storedFileName, kind)) = withData(data, |conn, _| Ok(sources::storedFileOf(conn, &sourceId)?))?
    else {
        return Ok(stepResult::sourceGone);
    };
    let isReindex = job.kind == "reindexSource";
    let step = job.stepState.get("step").and_then(Value::as_str).unwrap_or(if isReindex { "embed" } else { "extract" });
    let next = match step {
        "extract" => {
            let path: PathBuf = withData(data, |conn, dataDir| {
                sources::setStatus(conn, &sourceId, "extracting", None, now)?;
                Ok(sourcesDir(dataDir, &notebookId).map_err(|e| stepError::new("internal", e.to_string()))?.join(&storedFileName))
            })?;
            let extracted = backend.extract(&path, &kind).await?;
            if extracted.chunks.is_empty() {
                return Err(stepError::new("unsupportedContent", "no text could be extracted from this source"));
            }
            let state = json!({"step": "embed", "nextOrdinal": 0});
            withData(data, |conn, _| {
                let tx = conn.transaction()?;
                sources::saveExtraction(
                    &tx,
                    &sourceId,
                    &extracted.markdown,
                    extracted.pageMap.as_ref(),
                    extracted.pageCount,
                    &extracted.chunks,
                    now,
                )?;
                jobRepository::saveStep(&tx, &job.id, &state, 0.1, "embedding")?;
                tx.commit()?;
                Ok(())
            })?;
            state
        }
        "embed" => {
            let nextOrdinal = job.stepState.get("nextOrdinal").and_then(Value::as_i64).unwrap_or(0);
            let (batch, total) = withData(data, |conn, _| {
                if isReindex && nextOrdinal == 0 {
                    sources::setEmbeddingModel(conn, &sourceId, None, now)?;
                }
                Ok((sources::chunksFrom(conn, &sourceId, nextOrdinal, embedBatchSize)?, sources::chunkCount(conn, &sourceId)?))
            })?;
            if batch.is_empty() {
                let state = json!({"step": "guide", "groupIndex": 0, "parts": []});
                withData(data, |conn, _| {
                    let tx = conn.transaction()?;
                    if isReindex {
                        sources::setEmbeddingModel(&tx, &sourceId, Some(&settings.embeddingModel), now)?;
                    } else {
                        sources::markEmbedded(&tx, &sourceId, &settings.embeddingModel, "summarizing", now)?;
                        jobRepository::saveStep(&tx, &job.id, &state, 0.6, "summarizing")?;
                    }
                    tx.commit()?;
                    Ok(())
                })?;
                if isReindex {
                    return Ok(stepResult::done);
                }
                state
            } else {
                let texts = batch.iter().map(|chunk| chunk.text.clone()).collect();
                let (vectors, model) = {
                    let _permit = gate.acquireJob().await;
                    backend.embedDocuments(texts).await?
                };
                let dimension = vectors.first().map(Vec::len).unwrap_or(0);
                if vectors.len() != batch.len() || vectors.iter().any(|vector| vector.len() != dimension) {
                    return Err(stepError::new("internal", "the embedding model returned an unexpected number of vectors"));
                }
                let lastOrdinal = batch.last().map(|chunk| chunk.ordinal).unwrap_or(nextOrdinal);
                let state = json!({"step": "embed", "nextOrdinal": lastOrdinal + 1});
                let done = (lastOrdinal + 1) as f64 / total.max(1) as f64;
                let progress = if isReindex { done } else { 0.1 + 0.5 * done };
                let gone = withData(data, |conn, _| {
                    let tx = conn.transaction()?;
                    if sources::storedFileOf(&tx, &sourceId)?.is_none() {
                        return Ok(true);
                    }
                    if getRuntimeSettings(&tx)?.embeddingModel.as_deref() != Some(model.as_str()) {
                        return Err(stepError::new("runtimeUnavailable", format!("the embedding model changed while {model} was embedding this batch")));
                    }
                    match vectorTableDimension(&tx)? {
                        None => {
                            ensureVectorTable(&tx, dimension)?;
                            setSetting(&tx, "model.embeddingDimension", &json!(dimension), now)?;
                        }
                        Some(existing) if existing != dimension => {
                            return Err(stepError::new(
                                "internal",
                                format!("embedding dimension changed from {existing} to {dimension}; re-index is required"),
                            ));
                        }
                        Some(_) => {}
                    }
                    let pairs: Vec<(i64, Vec<f32>)> = batch.iter().map(|chunk| chunk.id).zip(vectors).collect();
                    insertVectors(&tx, &notebookId, &sourceId, &pairs)?;
                    jobRepository::saveStep(&tx, &job.id, &state, progress, "embedding")?;
                    tx.commit()?;
                    Ok(false)
                })?;
                if gone {
                    return Ok(stepResult::sourceGone);
                }
                state
            }
        }
        "guide" => {
            let groupIndex = job.stepState.get("groupIndex").and_then(Value::as_u64).unwrap_or(0) as usize;
            let mut parts: Vec<guide> = serde_json::from_value(job.stepState.get("parts").cloned().unwrap_or(json!([])))
                .map_err(|e| stepError::new("internal", e.to_string()))?;
            let (chunks, language) = withData(data, |conn, _| {
                Ok((sources::chunksFrom(conn, &sourceId, 0, i64::MAX)?, sources::outputLanguageOf(conn, &notebookId)?))
            })?;
            let tokens: Vec<i64> = chunks.iter().map(|chunk| chunk.tokenCount).collect();
            let groups = guideGroups(&tokens, guideBudget(settings.contextWindow));
            let textsOf = |range: std::ops::Range<usize>| chunks[range].iter().map(|chunk| chunk.text.clone()).collect::<Vec<_>>();
            let _permit = gate.acquireJob().await;
            if groups.len() <= 1 || groupIndex >= groups.len() {
                let final_ = if groups.len() <= 1 {
                    backend.guidePart(textsOf(0..chunks.len()), &language, true).await?
                } else {
                    backend.guideCombine(parts, &language).await?
                };
                withData(data, |conn, _| Ok(sources::saveGuide(conn, &sourceId, &final_.summary, &final_.topics, now)?))?;
                return Ok(stepResult::done);
            }
            parts.push(backend.guidePart(textsOf(groups[groupIndex].clone()), &language, false).await?);
            let state = json!({"step": "guide", "groupIndex": groupIndex + 1, "parts": parts});
            let progress = 0.6 + 0.35 * (groupIndex + 1) as f64 / groups.len() as f64;
            withData(data, |conn, _| Ok(jobRepository::saveStep(conn, &job.id, &state, progress, "summarizing")?))?;
            state
        }
        other => return Err(stepError::new("internal", format!("unknown job step {other}"))),
    };
    job.stepState = next;
    Ok(stepResult::next)
}

/// Menghapus vektor lama lalu mengantrikan re-index untuk semua sumber yang punya chunk.
pub fn scheduleReindex(tx: &Connection, newId: &mut dyn FnMut() -> String, now: i64) -> Result<usize, dbError> {
    tx.execute_batch(
        "DROP TABLE IF EXISTS chunkVectors;
         DELETE FROM settings WHERE key = 'model.embeddingDimension';
         UPDATE sources SET embeddingModel = NULL;
         DELETE FROM jobs WHERE kind = 'reindexSource' AND status IN ('queued', 'failed');",
    )?;
    let sourcesWithChunks: Vec<(String, String)> = {
        let mut statement = tx.prepare(
            "SELECT s.id, s.notebookId FROM sources s WHERE EXISTS (SELECT 1 FROM chunks c WHERE c.sourceId = s.id)
             ORDER BY s.createdAt",
        )?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect::<Result<_, _>>()?
    };
    for (sourceId, notebookId) in &sourcesWithChunks {
        jobRepository::enqueue(tx, &newId(), "reindexSource", Some(notebookId), Some(sourceId), jobRepository::priorityReindex, now)?;
    }
    Ok(sourcesWithChunks.len())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::db::sourceRepository::{getSourceDetail, insertSource, newSource};
    use crate::storage::openDataDir;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Backend tiruan dengan vektor 3 dimensi, guide tetap, dan kegagalan yang bisa diatur.
    #[derive(Default)]
    pub struct fakeBackend {
        pub embedCalls: AtomicUsize,
        pub guideCalls: Mutex<Vec<String>>,
        pub failEmbedAt: Option<usize>,
        pub chunkCount: usize,
        pub duringEmbed: Option<Box<dyn Fn() + Send + Sync>>,
    }

    impl ingestBackend for fakeBackend {
        /// Membaca file sebagai teks dan memecahnya menjadi chunk tiruan.
        async fn extract(&self, path: &Path, _kind: &str) -> Result<extraction, stepError> {
            let text = std::fs::read_to_string(path).map_err(|e| stepError::new("parseFailed", e.to_string()))?;
            let count = self.chunkCount.max(1);
            let chunks = (0..count)
                .map(|index| extractedChunk {
                    text: format!("{text} part {index}"),
                    charStart: 0,
                    charEnd: text.len() as i64,
                    pageStart: None,
                    pageEnd: None,
                    headingPath: None,
                    tokenCount: 300,
                })
                .collect();
            Ok(extraction { markdown: text, pageCount: None, pageMap: None, chunks })
        }

        /// Mengembalikan vektor tiruan dari model nomic atau kegagalan yang disiapkan.
        async fn embedDocuments(&self, texts: Vec<String>) -> Result<(Vec<Vec<f32>>, String), stepError> {
            let call = self.embedCalls.fetch_add(1, Ordering::SeqCst);
            if self.failEmbedAt == Some(call) {
                return Err(stepError::new("runtimeUnavailable", "LM Studio is not reachable"));
            }
            if let Some(hook) = &self.duringEmbed {
                hook();
            }
            Ok((texts.iter().map(|text| vec![text.len() as f32, 1.0, 0.5]).collect(), "nomic".into()))
        }

        /// Mengembalikan guide tiruan.
        async fn guidePart(&self, texts: Vec<String>, language: &str, whole: bool) -> Result<guide, stepError> {
            self.guideCalls.lock().unwrap().push(format!("part:{}:{language}:{whole}", texts.len()));
            Ok(guide { summary: format!("Summary of {} chunks.", texts.len()), topics: vec!["A".into(), "B".into(), "C".into()] })
        }

        /// Mengembalikan guide gabungan tiruan.
        async fn guideCombine(&self, parts: Vec<guide>, language: &str) -> Result<guide, stepError> {
            self.guideCalls.lock().unwrap().push(format!("combine:{}:{language}", parts.len()));
            Ok(guide { summary: "Combined.".into(), topics: vec!["X".into(), "Y".into(), "Z".into()] })
        }
    }

    impl crate::studio::studioBackend for fakeBackend {
        /// Mengembalikan error karena tidak dipakai tes ingest.
        async fn embedQuery(&self, _text: &str) -> Result<Vec<f32>, stepError> {
            Err(stepError::new("internal", "not used by ingest tests"))
        }

        /// Mengembalikan error karena tidak dipakai tes ingest.
        async fn generateStudio(&self, _params: Value, _slot: &crate::chat::cancelSlot) -> Result<Value, stepError> {
            Err(stepError::new("internal", "not used by ingest tests"))
        }

        /// Mengembalikan error karena tidak dipakai tes ingest.
        async fn rerank(&self, _question: &str, _passages: &[&str]) -> Result<Vec<f64>, stepError> {
            Err(stepError::new("internal", "not used by ingest tests"))
        }
    }

    /// Membuat folder data dengan embedding model nomic, satu notebook, dan satu sumber teks yang sudah diantrikan.
    pub fn setup(dir: &tempfile::TempDir) -> dataSlot {
        let opened = openDataDir(dir.path()).unwrap();
        let conn = &opened.connection;
        setSetting(conn, "model.embedding", &json!("nomic"), 0).unwrap();
        conn.execute("INSERT INTO notebooks (id, title, outputLanguage, createdAt, updatedAt) VALUES ('n1', 'One', 'id', 0, 0)", [])
            .unwrap();
        let stored = sourcesDir(dir.path(), "n1").unwrap();
        std::fs::create_dir_all(&stored).unwrap();
        std::fs::write(stored.join("s1.txt"), "Random forests average trees.").unwrap();
        insertSource(
            conn,
            &newSource {
                id: "s1",
                notebookId: "n1",
                kind: "txt",
                title: "notes.txt",
                originalFileName: Some("notes.txt"),
                storedFileName: "s1.txt",
                byteSize: 29,
                contentHash: "h1",                originNoteId: None,
            },
            1,
        )
        .unwrap();
        jobRepository::enqueue(conn, "j1", "ingestSource", Some("n1"), Some("s1"), jobRepository::priorityIngest, 1).unwrap();
        Mutex::new(Some(opened))
    }

    /// Mengambil job berikutnya.
    pub fn claim(data: &dataSlot) -> job {
        withData(data, |conn, _| Ok(jobRepository::claimNext(conn, 2)?)).unwrap().unwrap()
    }

    /// Pengaturan ingest dengan context window tertentu.
    pub fn settings(contextWindow: u32) -> ingestSettings {
        ingestSettings { embeddingModel: "nomic".into(), contextWindow }
    }

    /// Menjalankan langkah job sampai selesai dan mengembalikan jumlah langkahnya.
    async fn runToEnd(data: &dataSlot, backend: &fakeBackend, job: &mut job, contextWindow: u32) -> usize {
        let gate = aiGate::new(1);
        let mut steps = 0;
        loop {
            steps += 1;
            if runStep(data, &gate, backend, job, &settings(contextWindow), 10).await.unwrap() == stepResult::done {
                return steps;
            }
        }
    }

    /// Kelompok guide muat di anggaran.
    #[test]
    fn groupsFitTheBudget() {
        assert_eq!(guideGroups(&[300, 300, 300, 300], 700), vec![0..2, 2..4]);
        assert_eq!(guideGroups(&[900, 100], 700), vec![0..1, 1..2]);
        assert_eq!(guideGroups(&[100], 700), vec![0..1]);
        assert!(guideGroups(&[], 700).is_empty());
    }

    /// Sumber kecil berjalan dari extract sampai ready.
    #[tokio::test]
    async fn smallSourceGoesFromExtractToReady() {
        let dir = tempfile::tempdir().unwrap();
        let data = setup(&dir);
        let backend = fakeBackend { chunkCount: 2, ..Default::default() };
        let mut job = claim(&data);
        let steps = runToEnd(&data, &backend, &mut job, 8192).await;
        assert_eq!(steps, 4, "extract, embed batch, embed end, guide");
        let detail = withData(&data, |conn, _| Ok(getSourceDetail(conn, "s1")?)).unwrap().unwrap();
        assert_eq!(detail.summary.status, "ready");
        assert_eq!(detail.summary.chunkCount, 2);
        assert_eq!(detail.guideSummary.as_deref(), Some("Summary of 2 chunks."));
        assert_eq!(backend.guideCalls.lock().unwrap().as_slice(), ["part:2:id:true"]);
        let (vectors, dimension, model): (i64, Option<String>, Option<String>) = withData(&data, |conn, _| {
            Ok(conn.query_row(
                "SELECT (SELECT count(*) FROM chunkVectors), (SELECT value FROM settings WHERE key = 'model.embeddingDimension'),
                        (SELECT embeddingModel FROM sources WHERE id = 's1')",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )?)
        })
        .unwrap();
        assert_eq!((vectors, dimension.as_deref(), model.as_deref()), (2, Some("3"), Some("nomic")));
    }

    /// Sumber panjang memakai guide per bagian lalu gabungan, dengan batch embedding 32.
    #[tokio::test]
    async fn longSourceUsesMapThenCombineAndBatchesOf32() {
        let dir = tempfile::tempdir().unwrap();
        let data = setup(&dir);
        let backend = fakeBackend { chunkCount: 40, ..Default::default() };
        let mut job = claim(&data);
        runToEnd(&data, &backend, &mut job, 4096).await;
        assert_eq!(backend.embedCalls.load(Ordering::SeqCst), 2);
        let calls = backend.guideCalls.lock().unwrap().clone();
        assert_eq!(calls.len(), 8);
        assert_eq!(calls.last().unwrap(), "combine:7:id");
        let detail = withData(&data, |conn, _| Ok(getSourceDetail(conn, "s1")?)).unwrap().unwrap();
        assert_eq!((detail.summary.status.as_str(), detail.guideSummary.as_deref()), ("ready", Some("Combined.")));
    }

    /// Embedding yang gagal dilanjutkan dari batch yang tersimpan.
    #[tokio::test]
    async fn failedEmbedResumesFromTheSavedBatch() {
        let dir = tempfile::tempdir().unwrap();
        let data = setup(&dir);
        let backend = fakeBackend { chunkCount: 40, failEmbedAt: Some(1), ..Default::default() };
        let gate = aiGate::new(1);
        let mut job = claim(&data);
        assert_eq!(runStep(&data, &gate, &backend, &mut job, &settings(8192), 3).await, Ok(stepResult::next));
        assert_eq!(runStep(&data, &gate, &backend, &mut job, &settings(8192), 3).await, Ok(stepResult::next));
        let error = runStep(&data, &gate, &backend, &mut job, &settings(8192), 3).await.unwrap_err();
        assert_eq!(error.kind, "runtimeUnavailable");
        withData(&data, |conn, _| Ok(jobRepository::recoverOnStartup(conn, 4)?)).unwrap();
        let mut resumed = claim(&data);
        assert_eq!(resumed.stepState, json!({"step": "embed", "nextOrdinal": 32}));
        runToEnd(&data, &backend, &mut resumed, 8192).await;
        let vectors: i64 =
            withData(&data, |conn, _| Ok(conn.query_row("SELECT count(*) FROM chunkVectors", [], |r| r.get(0))?)).unwrap();
        assert_eq!(vectors, 40);
    }

    /// Re-index membuat embedding lagi tanpa parsing ulang.
    #[tokio::test]
    async fn reindexEmbedsAgainWithoutParsing() {
        let dir = tempfile::tempdir().unwrap();
        let data = setup(&dir);
        let backend = fakeBackend { chunkCount: 3, ..Default::default() };
        let mut ingestJob = claim(&data);
        runToEnd(&data, &backend, &mut ingestJob, 8192).await;
        withData(&data, |conn, _| {
            Ok(jobRepository::enqueue(conn, "r1", "reindexSource", Some("n1"), Some("s1"), jobRepository::priorityReindex, 5)?)
        })
        .unwrap();
        let mut reindex = claim(&data);
        let before = backend.embedCalls.load(Ordering::SeqCst);
        let steps = runToEnd(&data, &backend, &mut reindex, 8192).await;
        assert_eq!(steps, 2);
        assert_eq!(backend.embedCalls.load(Ordering::SeqCst), before + 1);
        let detail = withData(&data, |conn, _| Ok(getSourceDetail(conn, "s1")?)).unwrap().unwrap();
        assert_eq!(detail.summary.status, "ready");
    }

    /// Mengganti embedding model menjadwalkan re-index.
    #[tokio::test]
    async fn changingTheEmbeddingModelSchedulesReindex() {
        let dir = tempfile::tempdir().unwrap();
        let data = setup(&dir);
        let backend = fakeBackend { chunkCount: 2, ..Default::default() };
        let mut job = claim(&data);
        runToEnd(&data, &backend, &mut job, 8192).await;
        let mut counter = 0;
        let scheduled = withData(&data, |conn, _| {
            let tx = conn.transaction()?;
            let count = scheduleReindex(&tx, &mut || { counter += 1; format!("r{counter}") }, 20)?;
            let again = scheduleReindex(&tx, &mut || { counter += 1; format!("r{counter}") }, 21)?;
            tx.commit()?;
            Ok((count, again))
        })
        .unwrap();
        assert_eq!(scheduled, (1, 1));
        let (tables, model, queued): (i64, Option<String>, i64) = withData(&data, |conn, _| {
            Ok(conn.query_row(
                "SELECT (SELECT count(*) FROM sqlite_master WHERE name = 'chunkVectors'),
                        (SELECT embeddingModel FROM sources WHERE id = 's1'),
                        (SELECT count(*) FROM jobs WHERE kind = 'reindexSource' AND status = 'queued')",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )?)
        })
        .unwrap();
        assert_eq!((tables, model, queued), (0, None, 1));
        let mut reindex = claim(&data);
        runToEnd(&data, &backend, &mut reindex, 8192).await;
        let vectors: i64 =
            withData(&data, |conn, _| Ok(conn.query_row("SELECT count(*) FROM chunkVectors", [], |r| r.get(0))?)).unwrap();
        assert_eq!(vectors, 2);
    }

    /// Menjalankan SQL lewat koneksi kedua ke database folder data.
    fn executeElsewhere(dir: &Path, sql: &'static str) -> Box<dyn Fn() + Send + Sync> {
        let path = dir.join("arunika.db");
        Box::new(move || crate::db::connection::openDatabase(&path).unwrap().execute_batch(sql).unwrap())
    }

    /// Batch dari model yang berbeda dengan model tersimpan dibuang dan tidak membuat tabel vektor.
    #[tokio::test]
    async fn batchFinishedAfterAModelChangeIsDiscarded() {
        let dir = tempfile::tempdir().unwrap();
        let data = setup(&dir);
        let backend = fakeBackend {
            chunkCount: 2,
            duringEmbed: Some(executeElsewhere(dir.path(), "UPDATE settings SET value = '\"other\"' WHERE key = 'model.embedding'")),
            ..Default::default()
        };
        let gate = aiGate::new(1);
        let mut job = claim(&data);
        runStep(&data, &gate, &backend, &mut job, &settings(8192), 3).await.unwrap();
        let error = runStep(&data, &gate, &backend, &mut job, &settings(8192), 3).await.unwrap_err();
        assert_eq!(error.kind, "runtimeUnavailable");
        assert_eq!(job.stepState, json!({"step": "embed", "nextOrdinal": 0}));
        assert_eq!(withData(&data, |conn, _| Ok(vectorTableDimension(conn)?)).unwrap(), None);
    }

    /// Sumber yang dihapus selama embedding tidak meninggalkan vektor.
    #[tokio::test]
    async fn sourceDeletedDuringEmbeddingLeavesNoVectors() {
        let dir = tempfile::tempdir().unwrap();
        let data = setup(&dir);
        let backend = fakeBackend {
            chunkCount: 2,
            duringEmbed: Some(executeElsewhere(dir.path(), "DELETE FROM sources WHERE id = 's1'")),
            ..Default::default()
        };
        let gate = aiGate::new(1);
        let mut job = claim(&data);
        runStep(&data, &gate, &backend, &mut job, &settings(8192), 3).await.unwrap();
        assert_eq!(runStep(&data, &gate, &backend, &mut job, &settings(8192), 3).await, Ok(stepResult::sourceGone));
        assert_eq!(withData(&data, |conn, _| Ok(vectorTableDimension(conn)?)).unwrap(), None);
    }

    /// Sumber yang dihapus menghentikan job.
    #[tokio::test]
    async fn deletedSourceStopsTheJob() {
        let dir = tempfile::tempdir().unwrap();
        let data = setup(&dir);
        let mut job = claim(&data);
        withData(&data, |conn, _| Ok(conn.execute("DELETE FROM sources WHERE id = 's1'", [])?)).unwrap();
        let backend = fakeBackend::default();
        let result = runStep(&data, &aiGate::new(1), &backend, &mut job, &settings(8192), 3).await;
        assert_eq!(result, Ok(stepResult::sourceGone));
    }
}
