//! Worker antrian job (Architecture.md bagian 6): satu worker mengambil job berikutnya dan
//! menjalankan langkahnya sampai selesai, gagal, atau sumbernya dihapus.

use crate::aiGate::aiGate;
use crate::db::jobRepository::{self, failureOutcome, job};
use crate::db::runtimeSettings::getRuntimeSettings;
use crate::db::sourceRepository as sources;
use crate::ingest::{dataSlot, extraction, guide, ingestBackend, ingestSettings, runStep, stepError, stepResult};
use crate::sidecarClient::sidecarError;
use crate::sidecarSupervisor::sidecarSupervisor;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Notify;

/// Jeda sebelum percobaan ulang otomatis, dikalikan jumlah percobaan (JOB-05).
pub const retryDelay: Duration = Duration::from_secs(5);
pub const idlePoll: Duration = Duration::from_secs(5);

#[derive(Debug, PartialEq)]
pub enum jobOutcome {
    succeeded,
    retrying,
    failed,
    gone,
}

fn lockData<T>(data: &dataSlot, work: impl FnOnce(&mut rusqlite::Connection) -> Result<T, crate::db::dbError>) -> Option<T> {
    let mut guard = data.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    work(&mut guard.as_mut()?.connection).ok()
}

/// Pengaturan model untuk job. Tanpa embedding model, job tidak bisa berjalan.
pub fn readSettings(data: &dataSlot) -> Result<ingestSettings, stepError> {
    let settings = lockData(data, |conn| getRuntimeSettings(conn))
        .ok_or_else(|| stepError::new("internal", "data folder is not configured"))?;
    let embeddingModel = settings
        .embeddingModel
        .ok_or_else(|| stepError::new("runtimeUnavailable", "no embedding model is selected"))?;
    Ok(ingestSettings { embeddingModel, contextWindow: settings.contextWindow })
}

pub async fn processJob<B: ingestBackend>(
    data: &dataSlot,
    gate: &Arc<aiGate>,
    backend: &B,
    mut job: job,
    now: &(dyn Fn() -> i64 + Sync),
    notify: &(dyn Fn(&job) + Sync),
) -> jobOutcome {
    let outcome = loop {
        let result = match readSettings(data) {
            Ok(settings) => runStep(data, gate, backend, &mut job, &settings, now()).await,
            Err(error) => Err(error),
        };
        match result {
            Ok(stepResult::next) => notify(&job),
            Ok(stepResult::done) => {
                lockData(data, |conn| jobRepository::succeed(conn, &job.id, now()));
                break jobOutcome::succeeded;
            }
            Ok(stepResult::sourceGone) => break jobOutcome::gone,
            Err(error) => {
                let outcome = lockData(data, |conn| {
                    let outcome = jobRepository::fail(conn, &job.id, &error.kind, &error.message, now())?;
                    if outcome == failureOutcome::failed {
                        if let Some(sourceId) = &job.sourceId {
                            sources::setStatus(conn, sourceId, "failed", Some((&error.kind, &error.message)), now())?;
                        }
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

/// Loop worker. Berjalan selama aplikasi hidup; dibangunkan lewat `wake` saat job baru diantrikan.
pub async fn runWorker<B: ingestBackend>(
    data: &dataSlot,
    gate: &Arc<aiGate>,
    backend: &B,
    wake: &Notify,
    now: &(dyn Fn() -> i64 + Sync),
    notify: &(dyn Fn(&job) + Sync),
) {
    let mut recovered = false;
    loop {
        // Job yang running saat aplikasi ditutup dikembalikan ke antrian (JOB-04).
        if !recovered {
            recovered = lockData(data, |conn| jobRepository::recoverOnStartup(conn, now())).is_some();
        }
        match lockData(data, |conn| jobRepository::claimNext(conn, now())).flatten() {
            Some(job) => {
                let attempts = job.attempts.max(1) as u32;
                if processJob(data, gate, backend, job, now, notify).await == jobOutcome::retrying {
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

fn toStepError(error: sidecarError) -> stepError {
    match error {
        sidecarError::rpc { kind, message, .. } => stepError::new(&kind, message),
        other => stepError::new("internal", other.to_string()),
    }
}

fn decode<T: DeserializeOwned>(value: Value, field: Option<&str>) -> Result<T, stepError> {
    let value = match field {
        Some(name) => value.get(name).cloned().unwrap_or(Value::Null),
        None => value,
    };
    serde_json::from_value(value).map_err(|error| stepError::new("internal", format!("unexpected sidecar reply: {error}")))
}

impl ingestBackend for sidecarSupervisor {
    async fn extract(&self, path: &Path, kind: &str) -> Result<extraction, stepError> {
        let params = json!({"path": path.display().to_string(), "kind": kind});
        decode(self.request("source.extract", params).await.map_err(toStepError)?, None)
    }

    async fn embedDocuments(&self, texts: Vec<String>) -> Result<Vec<Vec<f32>>, stepError> {
        decode(self.request("embed.documents", json!({"texts": texts})).await.map_err(toStepError)?, Some("vectors"))
    }

    async fn guidePart(&self, texts: Vec<String>, outputLanguage: &str, isWholeSource: bool) -> Result<guide, stepError> {
        let params = json!({"texts": texts, "outputLanguage": outputLanguage, "isWholeSource": isWholeSource});
        decode(self.request("source.guidePart", params).await.map_err(toStepError)?, None)
    }

    async fn guideCombine(&self, parts: Vec<guide>, outputLanguage: &str) -> Result<guide, stepError> {
        let params = json!({"parts": parts, "outputLanguage": outputLanguage});
        decode(self.request("source.guideCombine", params).await.map_err(toStepError)?, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::runtimeSettings::{saveRuntimeSettings, runtimeSettings};
    use crate::db::sourceRepository::getSource;
    use crate::ingest::tests::{claim, fakeBackend, setup};
    use std::sync::Mutex;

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

    #[tokio::test]
    async fn successfulJobIsMarkedSucceededAndReportsEachStep() {
        let dir = tempfile::tempdir().unwrap();
        let data = setup(&dir);
        configure(&data);
        let backend = fakeBackend { chunkCount: 2, ..Default::default() };
        let events = Mutex::new(0);
        let outcome =
            processJob(&data, &aiGate::new(1), &backend, claim(&data), &|| 7, &|_| *events.lock().unwrap() += 1).await;
        assert_eq!(outcome, jobOutcome::succeeded);
        assert_eq!(*events.lock().unwrap(), 4);
        assert_eq!(lockData(&data, |conn| jobRepository::status(conn, "j1")).flatten().as_deref(), Some("succeeded"));
    }

    #[tokio::test]
    async fn failuresRetryThenMarkTheSourceFailed() {
        let dir = tempfile::tempdir().unwrap();
        let data = setup(&dir);
        configure(&data);
        let gate = aiGate::new(1);
        let mut outcomes = Vec::new();
        for _ in 0..3 {
            // Setiap percobaan memakai backend baru yang langsung gagal di embedding pertama.
            let backend = fakeBackend { chunkCount: 2, failEmbedAt: Some(0), ..Default::default() };
            outcomes.push(processJob(&data, &gate, &backend, claim(&data), &|| 7, &|_| {}).await);
        }
        assert_eq!(outcomes, [jobOutcome::retrying, jobOutcome::retrying, jobOutcome::failed]);
        let source = lockData(&data, |conn| getSource(conn, "s1")).flatten().unwrap();
        assert_eq!((source.status.as_str(), source.errorKind.as_deref()), ("failed", Some("runtimeUnavailable")));
    }

    #[tokio::test]
    async fn missingEmbeddingModelFailsClearly() {
        let dir = tempfile::tempdir().unwrap();
        let data = setup(&dir);
        let error = readSettings(&data).err().unwrap();
        assert_eq!(error.kind, "runtimeUnavailable");
    }

    #[tokio::test]
    async fn workerRecoversRunningJobsAndDrainsTheQueue() {
        let dir = tempfile::tempdir().unwrap();
        let data = setup(&dir);
        configure(&data);
        // Seolah aplikasi ditutup saat job sedang berjalan.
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
