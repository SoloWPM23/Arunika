//! Worker antrian job latar dan pemanggilan sidecar untuk ingest dan Studio.
use crate::aiGate::aiGate;
use crate::chat::cancelSlot;
use crate::db::jobRepository::{self, failureOutcome, job};
use crate::db::runtimeSettings::getRuntimeSettings;
use crate::db::sourceRepository as sources;
use crate::db::studioRepository as outputs;
use crate::ingest::{dataSlot, extraction, guide, ingestBackend, ingestSettings, runStep, stepError, stepResult};
use crate::sidecarClient::sidecarError;
use crate::sidecarSupervisor::sidecarSupervisor;
use crate::lockOrRecover;
use crate::studio::{runStudioJob, studioBackend};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Notify;

/// Jeda dasar sebelum percobaan ulang otomatis.
pub const retryDelay: Duration = Duration::from_secs(5);
/// Jeda pemeriksaan antrian saat kosong.
pub const idlePoll: Duration = Duration::from_secs(5);

/// Hasil akhir pemrosesan satu job.
#[derive(Debug, PartialEq)]
pub enum jobOutcome {
    succeeded,
    retrying,
    failed,
    gone,
}

/// Menjalankan pekerjaan dengan koneksi database, atau None jika gagal.
fn lockData<T>(data: &dataSlot, work: impl FnOnce(&mut rusqlite::Connection) -> Result<T, crate::db::dbError>) -> Option<T> {
    let mut guard = data.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    work(&mut guard.as_mut()?.connection).ok()
}

/// Membaca pengaturan model untuk job; tanpa embedding model job tidak bisa berjalan.
pub fn readSettings(data: &dataSlot) -> Result<ingestSettings, stepError> {
    let settings = lockData(data, |conn| getRuntimeSettings(conn))
        .ok_or_else(|| stepError::new("internal", "data folder is not configured"))?;
    let embeddingModel = settings
        .embeddingModel
        .ok_or_else(|| stepError::new("runtimeUnavailable", "no embedding model is selected"))?;
    Ok(ingestSettings { embeddingModel, contextWindow: settings.contextWindow })
}

/// Menjalankan job langkah demi langkah dan mencatat sukses, percobaan ulang, atau gagal.
pub async fn processJob<B: ingestBackend + studioBackend>(
    data: &dataSlot,
    gate: &Arc<aiGate>,
    backend: &B,
    mut job: job,
    now: &(dyn Fn() -> i64 + Sync),
    notify: &(dyn Fn(&job) + Sync),
    stop: &(dyn Fn() -> bool + Sync),
) -> jobOutcome {
    let outcome = loop {
        let result = if job.kind == "generateStudio" {
            runStudioJob(data, gate, backend, &job, now).await
        } else {
            match readSettings(data) {
                Ok(settings) => runStep(data, gate, backend, &mut job, &settings, now()).await,
                Err(error) => Err(error),
            }
        };
        match result {
            Ok(stepResult::next) if stop() => break jobOutcome::gone,
            Ok(stepResult::next) => notify(&job),
            Ok(stepResult::done) => {
                lockData(data, |conn| jobRepository::succeed(conn, &job.id, now()));
                break jobOutcome::succeeded;
            }
            Ok(stepResult::sourceGone) => break jobOutcome::gone,
            Err(_) if crate::appShutdown::isShuttingDown() => break jobOutcome::gone,
            Err(error) => {
                if let Some(outputId) = &job.studioOutputId {
                    crate::logging::appEvent(&format!("studio job {outputId} failed: {}", error.kind));
                }
                let outcome = lockData(data, |conn| {
                    let outcome = jobRepository::fail(conn, &job.id, &error.kind, &error.message, now())?;
                    if outcome == failureOutcome::failed {
                        if let Some(sourceId) = &job.sourceId {
                            sources::setStatus(conn, sourceId, "failed", Some((&error.kind, &error.message)), now())?;
                        }
                    }
                    if let Some(outputId) = &job.studioOutputId {
                        match outcome {
                            failureOutcome::failed => outputs::setStatus(conn, outputId, "failed", Some((&error.kind, &error.message)))?,
                            failureOutcome::retrying => outputs::setStatus(conn, outputId, "queued", None)?,
                        };
                    }
                    Ok(outcome)
                });
                break match outcome {
                    Some(failureOutcome::retrying) => jobOutcome::retrying,
                    _ => jobOutcome::failed,
                };
            }
        }
    };
    notify(&job);
    outcome
}

/// Penanda bahwa worker tidak boleh mengambil atau melanjutkan job, misalnya selama folder data dipindah.
static paused: AtomicBool = AtomicBool::new(false);
/// Penanda bahwa worker sedang memproses satu job.
static busy: AtomicBool = AtomicBool::new(false);

/// Menjeda atau melanjutkan worker; job yang terputus berhenti setelah langkahnya selesai.
pub fn setPaused(value: bool) {
    paused.store(value, Ordering::SeqCst);
}

/// Apakah worker masih memproses job.
pub fn isBusy() -> bool {
    busy.load(Ordering::SeqCst)
}

/// Loop worker yang memulihkan job saat start lalu memproses antrian.
pub async fn runWorker<B: ingestBackend + studioBackend>(
    data: &dataSlot,
    gate: &Arc<aiGate>,
    backend: &B,
    wake: &Notify,
    now: &(dyn Fn() -> i64 + Sync),
    notify: &(dyn Fn(&job) + Sync),
) {
    let mut recovered = false;
    loop {
        if crate::appShutdown::isShuttingDown() {
            return;
        }
        if !recovered {
            recovered = lockData(data, |conn| jobRepository::recoverOnStartup(conn, now())).is_some();
        }
        let claimed = if paused.load(Ordering::SeqCst) { None } else { lockData(data, |conn| jobRepository::claimNext(conn, now())).flatten() };
        match claimed {
            Some(job) => {
                let attempts = job.attempts.max(1) as u32;
                busy.store(true, Ordering::SeqCst);
                let stop = || crate::appShutdown::isShuttingDown() || paused.load(Ordering::SeqCst);
                let outcome = processJob(data, gate, backend, job, now, notify, &stop).await;
                busy.store(false, Ordering::SeqCst);
                if outcome == jobOutcome::retrying {
                    tokio::time::sleep(retryDelay * attempts).await;
                }
            }
            None => {
                tokio::select! {
                    _ = wake.notified() => {}
                    _ = tokio::time::sleep(idlePoll) => {}
                }
            }
        }
    }
}

/// Mengubah error sidecar menjadi error langkah.
fn toStepError(error: sidecarError) -> stepError {
    match error {
        sidecarError::rpc { kind, message, .. } => stepError::new(&kind, message),
        other => stepError::new("internal", other.to_string()),
    }
}

/// Membaca balasan sidecar, atau satu field-nya, ke tipe tujuan.
fn decode<T: DeserializeOwned>(value: Value, field: Option<&str>) -> Result<T, stepError> {
    let value = match field {
        Some(name) => value.get(name).cloned().unwrap_or(Value::Null),
        None => value,
    };
    serde_json::from_value(value).map_err(|error| stepError::new("internal", format!("unexpected sidecar reply: {error}")))
}

impl ingestBackend for sidecarSupervisor {
    /// Meminta source.extract ke sidecar.
    async fn extract(&self, path: &Path, kind: &str) -> Result<extraction, stepError> {
        let params = json!({"path": path.display().to_string(), "kind": kind});
        decode(self.request("source.extract", params).await.map_err(toStepError)?, None)
    }

    /// Meminta embed.documents ke sidecar beserta nama model yang membuat vektornya.
    async fn embedDocuments(&self, texts: Vec<String>) -> Result<(Vec<Vec<f32>>, String), stepError> {
        crate::commands::runtimeControlCommands::awaitRuntimeOperations().await;
        let reply = self.request("embed.documents", json!({"texts": texts})).await.map_err(toStepError)?;
        Ok((decode(reply.clone(), Some("vectors"))?, decode(reply, Some("model"))?))
    }

    /// Meminta source.guidePart ke sidecar.
    async fn guidePart(&self, texts: Vec<String>, outputLanguage: &str, isWholeSource: bool) -> Result<guide, stepError> {
        let params = json!({"texts": texts, "outputLanguage": outputLanguage, "isWholeSource": isWholeSource});
        decode(self.request("source.guidePart", params).await.map_err(toStepError)?, None)
    }

    /// Meminta source.guideCombine ke sidecar.
    async fn guideCombine(&self, parts: Vec<guide>, outputLanguage: &str) -> Result<guide, stepError> {
        let params = json!({"parts": parts, "outputLanguage": outputLanguage});
        decode(self.request("source.guideCombine", params).await.map_err(toStepError)?, None)
    }
}

impl studioBackend for sidecarSupervisor {
    /// Meminta embed.query ke sidecar.
    async fn embedQuery(&self, text: &str) -> Result<Vec<f32>, stepError> {
        crate::commands::runtimeControlCommands::awaitRuntimeOperations().await;
        decode(self.request("embed.query", json!({"text": text})).await.map_err(toStepError)?, Some("vector"))
    }

    /// Menjalankan studio.generate dan mencatat request agar bisa dibatalkan.
    async fn generateStudio(&self, params: Value, slot: &cancelSlot) -> Result<Value, stepError> {
        let (sender, _receiver) = tokio::sync::mpsc::unbounded_channel();
        self.requestStreaming("studio.generate", params, sender, |client, id| {
            if slot.cancelled.load(Ordering::SeqCst) {
                let client = client.clone();
                tokio::spawn(async move {
                    let _ = client.cancel(id).await;
                });
            }
            *lockOrRecover(&slot.request) = Some((client, id));
        })
        .await
        .map_err(toStepError)
    }

    /// Meminta skor reranker ke sidecar.
    async fn rerank(&self, question: &str, passages: &[&str]) -> Result<Vec<f64>, stepError> {
        decode(self.request("rerank.score", json!({"question": question, "passages": passages})).await.map_err(toStepError)?, Some("scores"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::runtimeSettings::{saveRuntimeSettings, runtimeSettings};
    use crate::db::sourceRepository::getSource;
    use crate::ingest::tests::{claim, fakeBackend, setup};
    use std::sync::Mutex;

    /// Menyimpan pengaturan runtime contoh.
    fn configure(data: &dataSlot) {
        lockData(data, |conn| {
            saveRuntimeSettings(
                conn,
                &runtimeSettings {
                    baseUrl: Some("http://127.0.0.1:505".into()),
                    chatModel: Some("chat".into()),
                    embeddingModel: Some("nomic".into()),
                    contextWindow: 8192,
                },
                1,
            )
        })
        .unwrap();
    }

    /// Job yang berhasil ditandai succeeded dan setiap langkah dilaporkan.
    #[tokio::test]
    async fn successfulJobIsMarkedSucceededAndReportsEachStep() {
        let dir = tempfile::tempdir().unwrap();
        let data = setup(&dir);
        configure(&data);
        let backend = fakeBackend { chunkCount: 2, ..Default::default() };
        let events = Mutex::new(0);
        let outcome =
            processJob(&data, &aiGate::new(1), &backend, claim(&data), &|| 7, &|_| *events.lock().unwrap() += 1, &|| false).await;
        assert_eq!(outcome, jobOutcome::succeeded);
        assert_eq!(*events.lock().unwrap(), 4);
        assert_eq!(lockData(&data, |conn| jobRepository::status(conn, "j1")).flatten().as_deref(), Some("succeeded"));
    }

    /// Job yang dihentikan setelah satu langkah tetap running, lalu dilanjutkan dari langkah tersimpannya setelah dipulihkan.
    #[tokio::test]
    async fn stoppedJobResumesFromItsSavedStep() {
        let dir = tempfile::tempdir().unwrap();
        let data = setup(&dir);
        configure(&data);
        let backend = fakeBackend { chunkCount: 2, ..Default::default() };
        let gate = aiGate::new(1);
        let outcome = processJob(&data, &gate, &backend, claim(&data), &|| 7, &|_| {}, &|| true).await;
        assert_eq!(outcome, jobOutcome::gone);
        let saved = lockData(&data, |conn| {
            Ok(conn.query_row("SELECT status, json_extract(stepState, '$.step') FROM jobs WHERE id = 'j1'", [], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?)
        })
        .unwrap();
        assert_eq!(saved, ("running".to_string(), "embed".to_string()));
        let chunkIds = || lockData(&data, |conn| Ok(conn.query_row("SELECT group_concat(id) FROM chunks", [], |row| row.get::<_, String>(0))?)).unwrap();
        let before = chunkIds();
        lockData(&data, |conn| jobRepository::recoverOnStartup(conn, 8)).unwrap();
        let outcome = processJob(&data, &gate, &backend, claim(&data), &|| 9, &|_| {}, &|| false).await;
        assert_eq!(outcome, jobOutcome::succeeded);
        assert_eq!(chunkIds(), before, "the extract step is not repeated");
    }

    /// Kegagalan dicoba ulang lalu sumber ditandai gagal.
    #[tokio::test]
    async fn failuresRetryThenMarkTheSourceFailed() {
        let dir = tempfile::tempdir().unwrap();
        let data = setup(&dir);
        configure(&data);
        let gate = aiGate::new(1);
        let mut outcomes = Vec::new();
        for _ in 0..3 {
            let backend = fakeBackend { chunkCount: 2, failEmbedAt: Some(0), ..Default::default() };
            outcomes.push(processJob(&data, &gate, &backend, claim(&data), &|| 7, &|_| {}, &|| false).await);
        }
        assert_eq!(outcomes, [jobOutcome::retrying, jobOutcome::retrying, jobOutcome::failed]);
        let source = lockData(&data, |conn| getSource(conn, "s1")).flatten().unwrap();
        assert_eq!((source.status.as_str(), source.errorKind.as_deref()), ("failed", Some("runtimeUnavailable")));
    }

    /// Tanpa embedding model, job gagal dengan pesan yang jelas.
    #[tokio::test]
    async fn missingEmbeddingModelFailsClearly() {
        let dir = tempfile::tempdir().unwrap();
        let data = setup(&dir);
        lockData(&data, |conn| Ok(conn.execute("DELETE FROM settings WHERE key = 'model.embedding'", [])?)).unwrap();
        let error = readSettings(&data).err().unwrap();
        assert_eq!(error.kind, "runtimeUnavailable");
    }

    /// Worker memulihkan job running dan menghabiskan antrian.
    #[tokio::test]
    async fn workerRecoversRunningJobsAndDrainsTheQueue() {
        let dir = tempfile::tempdir().unwrap();
        let data = setup(&dir);
        configure(&data);
        claim(&data);
        let backend = fakeBackend { chunkCount: 2, ..Default::default() };
        let gate = aiGate::new(1);
        let wake = Notify::new();
        let worker = runWorker(&data, &gate, &backend, &wake, &|| 9, &|_| {});
        let finished = async {
            loop {
                if lockData(&data, |conn| jobRepository::status(conn, "j1")).flatten().as_deref() == Some("succeeded") {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        tokio::select! {
            _ = worker => unreachable!("the worker never returns"),
            _ = tokio::time::timeout(Duration::from_secs(5), finished) => {}
        }
        assert_eq!(lockData(&data, |conn| jobRepository::status(conn, "j1")).flatten().as_deref(), Some("succeeded"));
    }
}
