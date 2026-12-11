//! Command Tauri untuk sumber: tambah, daftar, ubah, hapus, proses ulang, pilih, dan status sidecar.
use crate::clock::nowMillis;
use crate::db::deletion;
use crate::db::jobRepository;
use crate::db::sourceRepository::{self as sources, insertOutcome, newSource, sourceDetail, sourceSummary};
use crate::sidecarSupervisor::sidecarHealth;
use crate::{appState, fileStore, lockOrRecover, storage, withConnection};
use serde::Serialize;
use serde_json::json;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter};

/// Hasil penambahan satu sumber.
#[derive(Debug, Serialize)]
pub struct addResult {
    pub fileName: String,
    pub status: String,
    pub sourceId: Option<String>,
    pub message: Option<String>,
}

/// Jumlah sumber, batasnya, dan sisa ruang disk.
#[derive(Serialize)]
pub struct sourceCapacity {
    pub count: i64,
    pub max: i64,
    pub freeDiskBytes: Option<u64>,
}

/// Mengubah error menjadi teks.
fn toText(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// Membuat hasil penambahan sumber.
fn result(fileName: &str, status: &str, sourceId: Option<String>, message: Option<String>) -> addResult {
    addResult { fileName: fileName.to_string(), status: status.to_string(), sourceId, message }
}

/// Mengirim event sourcesChanged untuk notebook.
pub fn emitSourcesChanged(app: &AppHandle, notebookId: &str) {
    let _ = app.emit("sourcesChanged", json!({"notebookId": notebookId}));
}

/// Mengambil folder data yang terbuka.
fn dataDirOf(state: &appState) -> Result<PathBuf, String> {
    lockOrRecover(&state.data).as_ref().map(|opened| opened.dataDir.clone()).ok_or_else(|| "data folder is not configured".into())
}

/// Menyimpan sumber dan job ingest-nya, lalu menghapus file salinan jika ternyata duplikat.
fn registerSource(state: &appState, source: &newSource, now: i64) -> Result<insertOutcome, String> {
    withConnection(state, |conn, dataDir| {
        let tx = conn.transaction().map_err(toText)?;
        let outcome = sources::insertSource(&tx, source, now).map_err(toText)?;
        if outcome == insertOutcome::inserted {
            let jobId = uuid::Uuid::now_v7().to_string();
            jobRepository::enqueue(&tx, &jobId, "ingestSource", Some(source.notebookId), Some(source.id), jobRepository::priorityIngest, now)
                .map_err(toText)?;
        }
        tx.commit().map_err(toText)?;
        if outcome != insertOutcome::inserted {
            let _ = fileStore::removeSourceFile(dataDir, source.notebookId, source.storedFileName);
        }
        Ok(outcome)
    })
}

/// Menyalin file ke folder data lalu mendaftarkannya sebagai sumber.
#[tauri::command]
pub async fn addSourceFiles(
    app: AppHandle,
    state: tauri::State<'_, appState>,
    notebookId: String,
    paths: Vec<String>,
) -> Result<Vec<addResult>, String> {
    let dataDir = dataDirOf(&state)?;
    let mut results = Vec::new();
    for raw in paths {
        let path = Path::new(&raw);
        let fileName = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| raw.clone());
        let Some(kind) = path.extension().and_then(|ext| ext.to_str()).and_then(sources::kindForExtension) else {
            results.push(result(&fileName, "unsupported", None, None));
            continue;
        };
        let count = withConnection(&state, |conn, _| sources::countSources(conn, &notebookId).map_err(toText))?;
        if count >= sources::maxSourcesPerNotebook {
            results.push(result(&fileName, "limit", None, None));
            continue;
        }
        let id = uuid::Uuid::now_v7().to_string();
        let stored = match fileStore::copySourceFile(&dataDir, &notebookId, &id, path) {
            Ok(stored) => stored,
            Err(error) => {
                results.push(result(&fileName, "failed", None, Some(error.to_string())));
                continue;
            }
        };
        let source = newSource {
            id: &id,
            notebookId: &notebookId,
            kind,
            title: &fileName,
            originalFileName: Some(&fileName),
            storedFileName: &stored.storedFileName,
            byteSize: stored.byteSize as i64,
            contentHash: &stored.contentHash,
            originNoteId: None,
        };
        match registerSource(&state, &source, nowMillis())? {
            insertOutcome::inserted => results.push(result(&fileName, "added", Some(id), None)),
            insertOutcome::duplicate(existing) => results.push(result(&fileName, "duplicate", None, Some(existing))),
        }
    }
    state.jobWake.notify_one();
    emitSourcesChanged(&app, &notebookId);
    Ok(results)
}

/// Menambahkan teks yang ditempel sebagai sumber.
#[tauri::command]
pub async fn addPastedText(
    app: AppHandle,
    state: tauri::State<'_, appState>,
    notebookId: String,
    title: String,
    text: String,
) -> Result<addResult, String> {
    if text.trim().is_empty() {
        return Err("pasted text is empty".into());
    }
    addTextSource(&app, &state, &notebookId, "pastedText", &title, &text, None)
}

/// Menyimpan teks sebagai file Markdown lalu mendaftarkannya sebagai sumber.
pub fn addTextSource(
    app: &AppHandle,
    state: &appState,
    notebookId: &str,
    kind: &str,
    title: &str,
    text: &str,
    originNoteId: Option<&str>,
) -> Result<addResult, String> {
    let title = sources::validTitle(title).map_err(toText)?;
    let count = withConnection(state, |conn, _| sources::countSources(conn, notebookId).map_err(toText))?;
    if count >= sources::maxSourcesPerNotebook {
        return Ok(result(&title, "limit", None, None));
    }
    let id = uuid::Uuid::now_v7().to_string();
    let stored = fileStore::writeSourceText(&dataDirOf(state)?, notebookId, &id, text).map_err(toText)?;
    let source = newSource {
        id: &id,
        notebookId,
        kind,
        title: &title,
        originalFileName: None,
        storedFileName: &stored.storedFileName,
        byteSize: stored.byteSize as i64,
        contentHash: &stored.contentHash,
        originNoteId,
    };
    let outcome = match registerSource(state, &source, nowMillis())? {
        insertOutcome::inserted => result(&title, "added", Some(id), None),
        insertOutcome::duplicate(existing) => result(&title, "duplicate", None, Some(existing)),
    };
    state.jobWake.notify_one();
    emitSourcesChanged(app, notebookId);
    Ok(outcome)
}

/// Membuka dialog pemilih file sumber sebagai modal jendela pemanggil.
#[tauri::command]
pub async fn pickSourceFiles(app: AppHandle, window: tauri::WebviewWindow) -> Result<Vec<String>, String> {
    use tauri_plugin_dialog::DialogExt;

    let (sender, receiver) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_parent(&window)
        .add_filter("Documents", &sources::supportedExtensions)
        .pick_files(move |files| {
            let _ = sender.send(files);
        });
    let files = receiver.await.map_err(toText)?.unwrap_or_default();
    Ok(files.into_iter().filter_map(|file| file.into_path().ok()).map(|path| path.display().to_string()).collect())
}

/// Mengambil daftar sumber notebook.
#[tauri::command]
pub async fn listSources(state: tauri::State<'_, appState>, notebookId: String) -> Result<Vec<sourceSummary>, String> {
    withConnection(&state, |conn, _| sources::listSources(conn, &notebookId).map_err(toText))
}

/// Mengambil detail satu sumber.
#[tauri::command]
pub async fn getSourceDetail(state: tauri::State<'_, appState>, sourceId: String) -> Result<sourceDetail, String> {
    withConnection(&state, |conn, _| sources::getSourceDetail(conn, &sourceId).map_err(toText))?
        .ok_or_else(|| "source not found".into())
}

/// Mengambil kapasitas sumber notebook.
#[tauri::command]
pub async fn getSourceCapacity(state: tauri::State<'_, appState>, notebookId: String) -> Result<sourceCapacity, String> {
    withConnection(&state, |conn, dataDir| {
        Ok(sourceCapacity {
            count: sources::countSources(conn, &notebookId).map_err(toText)?,
            max: sources::maxSourcesPerNotebook,
            freeDiskBytes: storage::freeDiskBytes(dataDir),
        })
    })
}

/// Mengganti judul sumber.
#[tauri::command]
pub async fn renameSource(
    app: AppHandle,
    state: tauri::State<'_, appState>,
    sourceId: String,
    title: String,
) -> Result<sourceSummary, String> {
    let renamed = withConnection(&state, |conn, _| {
        sources::renameSource(conn, &sourceId, &title, nowMillis()).map_err(toText)?;
        sources::getSource(conn, &sourceId).map_err(toText)?.ok_or_else(|| "source not found".to_string())
    })?;
    emitSourcesChanged(&app, &renamed.notebookId);
    Ok(renamed)
}

/// Menghapus sumber beserta data turunannya dan file aslinya.
#[tauri::command]
pub async fn deleteSource(app: AppHandle, state: tauri::State<'_, appState>, sourceId: String) -> Result<(), String> {
    let removed = withConnection(&state, |conn, dataDir| {
        let removed = deletion::deleteSource(conn, &sourceId).map_err(toText)?;
        if let Some(file) = &removed {
            sources::touchNotebook(conn, &file.notebookId, nowMillis()).map_err(toText)?;
            fileStore::removeSourceFile(dataDir, &file.notebookId, &file.storedFileName).map_err(toText)?;
        }
        Ok(removed)
    })?;
    if let Some(file) = removed {
        emitSourcesChanged(&app, &file.notebookId);
    }
    Ok(())
}

/// Memproses ulang sumber dengan melanjutkan job yang gagal atau membuat job baru.
#[tauri::command]
pub async fn retrySource(app: AppHandle, state: tauri::State<'_, appState>, sourceId: String) -> Result<(), String> {
    let notebookId = withConnection(&state, |conn, _| {
        let source = sources::getSource(conn, &sourceId).map_err(toText)?.ok_or_else(|| "source not found".to_string())?;
        if jobRepository::hasActiveJob(conn, &sourceId).map_err(toText)? {
            return Ok(source.notebookId);
        }
        let tx = conn.transaction().map_err(toText)?;
        if jobRepository::requeueFailedForSource(&tx, &sourceId).map_err(toText)?.is_none() {
            let jobId = uuid::Uuid::now_v7().to_string();
            jobRepository::enqueue(&tx, &jobId, "ingestSource", Some(&source.notebookId), Some(&sourceId), jobRepository::priorityIngest, nowMillis())
                .map_err(toText)?;
        }
        sources::setStatus(&tx, &sourceId, "pending", None, nowMillis()).map_err(toText)?;
        tx.commit().map_err(toText)?;
        Ok(source.notebookId)
    })?;
    state.jobWake.notify_one();
    emitSourcesChanged(&app, &notebookId);
    Ok(())
}

/// Memilih atau membatalkan pilihan sumber; tanpa id berarti semua sumber.
#[tauri::command]
pub async fn setSourcesSelected(
    app: AppHandle,
    state: tauri::State<'_, appState>,
    notebookId: String,
    sourceIds: Option<Vec<String>>,
    selected: bool,
) -> Result<(), String> {
    withConnection(&state, |conn, _| {
        sources::setSourcesSelected(conn, &notebookId, sourceIds.as_deref(), selected).map_err(toText)
    })?;
    emitSourcesChanged(&app, &notebookId);
    Ok(())
}

/// Mengambil status kesehatan sidecar.
#[tauri::command]
pub async fn getSidecarHealth(state: tauri::State<'_, appState>) -> Result<sidecarHealth, String> {
    Ok(state.supervisor.health().await)
}

/// Menyalakan ulang sidecar secara manual.
#[tauri::command]
pub async fn restartSidecar(state: tauri::State<'_, appState>) -> Result<sidecarHealth, String> {
    state.supervisor.restart().await.map_err(toText)?;
    state.jobWake.notify_one();
    Ok(state.supervisor.health().await)
}
