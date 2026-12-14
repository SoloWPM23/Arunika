//! Command Tauri untuk export dan import notebook .arunika, dengan progres lewat event archiveProgress.
use crate::clock::nowMillis;
use crate::commands::studioCommands::pickSavePath;
use crate::db::notebookRepository::getNotebook;
use crate::notebookArchive::{self as archive, archiveError, archiveInfo, exportEstimate, importMode};
use crate::{appState, withConnection};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

/// Mencatat detail error ke log dan mengembalikan jenisnya untuk UI.
fn kindOf(error: archiveError) -> String {
    crate::logging::appEvent(&format!("archive {}: {}", error.kind, error.detail));
    error.kind.to_string()
}

/// Mengirim progres sampai naik satu persen agar event tidak membanjiri UI.
fn progressReporter(app: AppHandle, base: Value) -> impl FnMut(f64) {
    let mut last = -1i64;
    move |progress| {
        let percent = (progress * 100.0) as i64;
        if percent != last {
            last = percent;
            let mut payload = base.clone();
            payload["status"] = json!("running");
            payload["progress"] = json!(progress);
            let _ = app.emit("archiveProgress", payload);
        }
    }
}

/// Mengirim event akhir export atau import.
fn emitFinished(app: &AppHandle, mut payload: Value, result: Result<Value, archiveError>) {
    match result {
        Ok(extra) => {
            payload["status"] = json!("done");
            payload.as_object_mut().unwrap().extend(extra.as_object().cloned().unwrap_or_default());
        }
        Err(error) => {
            payload["status"] = json!("failed");
            payload["errorKind"] = json!(kindOf(error));
        }
    }
    let _ = app.emit("archiveProgress", payload);
}

/// Menghitung perkiraan ukuran file export untuk modal Share & export.
#[tauri::command]
pub async fn getExportEstimate(state: tauri::State<'_, appState>, notebookId: String) -> Result<exportEstimate, String> {
    withConnection(&state, |conn, _| archive::estimateExport(conn, &notebookId).map_err(kindOf))
}

/// Meminta lokasi simpan lalu menjalankan export di latar; mengembalikan ID tugas, atau None jika dibatalkan.
#[tauri::command]
pub async fn exportNotebook(
    app: AppHandle,
    window: tauri::WebviewWindow,
    state: tauri::State<'_, appState>,
    notebookId: String,
    includeIndex: bool,
) -> Result<Option<String>, String> {
    let title = withConnection(&state, |conn, _| getNotebook(conn, &notebookId).map_err(|e| e.to_string()))?
        .ok_or("notebook not found")?
        .title;
    let Some(target) = pickSavePath(&app, &window, &title, ("Arunika notebook", "arunika")).await? else { return Ok(None) };
    let taskId = uuid::Uuid::now_v7().to_string();
    let base = json!({"taskId": taskId, "operation": "export", "notebookId": notebookId, "path": target.display().to_string()});
    tauri::async_runtime::spawn_blocking(move || {
        let mut report = progressReporter(app.clone(), base.clone());
        let state = app.state::<appState>();
        let result = archive::exportNotebook(&state.data, &notebookId, includeIndex, &target, nowMillis(), &mut report);
        emitFinished(&app, base, result.map(|_| json!({})));
    });
    Ok(Some(taskId))
}

/// Membuka dialog pemilih file .arunika.
#[tauri::command]
pub async fn pickArchive(app: AppHandle, window: tauri::WebviewWindow) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;

    let (sender, receiver) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_parent(&window)
        .add_filter("Arunika notebook", &["arunika"])
        .pick_file(move |file| {
            let _ = sender.send(file);
        });
    let file = receiver.await.map_err(|e| e.to_string())?;
    Ok(file.and_then(|file| file.into_path().ok()).map(|path| path.display().to_string()))
}

/// Memvalidasi arsip dan mengembalikan ringkasannya, termasuk apakah notebook-nya sudah ada.
#[tauri::command]
pub async fn inspectArchive(app: AppHandle, path: String) -> Result<archiveInfo, String> {
    tauri::async_runtime::spawn_blocking(move || {
        archive::inspectArchive(&app.state::<appState>().data, std::path::Path::new(&path)).map_err(kindOf)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Menjalankan import di latar dan mengembalikan ID tugas; hasilnya dikirim lewat event archiveProgress.
#[tauri::command]
pub async fn importNotebook(app: AppHandle, path: String, mode: importMode) -> Result<String, String> {
    let taskId = uuid::Uuid::now_v7().to_string();
    let base = json!({"taskId": taskId, "operation": "import", "path": path});
    tauri::async_runtime::spawn_blocking(move || {
        let mut report = progressReporter(app.clone(), base.clone());
        let state = app.state::<appState>();
        let result = archive::importNotebook(&state.data, std::path::Path::new(&path), mode, nowMillis(), &mut report);
        if result.is_ok() {
            state.jobWake.notify_one();
        }
        emitFinished(&app, base, result.map(|notebookId| json!({"notebookId": notebookId})));
    });
    Ok(taskId)
}
