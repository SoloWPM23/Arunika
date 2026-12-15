//! Command Tauri untuk pengaturan UI dan pemilih folder data.
use crate::clock::nowMillis;
use crate::db::runtimeSettings;
use crate::db::uiSettings::{self, getUiSettings as readUiSettings};
use crate::{appState, lockOrRecover, withConnection};

/// Mengambil pengaturan UI, atau bawaan jika folder data belum dikonfigurasi.
#[tauri::command]
pub async fn getUiSettings(state: tauri::State<'_, appState>) -> Result<uiSettings::uiSettings, String> {
    if lockOrRecover(&state.data).is_none() {
        return Ok(uiSettings::uiSettings::default());
    }
    withConnection(&state, |conn, _| readUiSettings(conn).map_err(|e| e.to_string()))
}

/// Menyimpan pengaturan UI.
#[tauri::command]
pub async fn saveUiSettings(
    state: tauri::State<'_, appState>,
    settings: uiSettings::uiSettings,
) -> Result<uiSettings::uiSettings, String> {
    withConnection(&state, |conn, _| {
        uiSettings::saveUiSettings(conn, &settings, nowMillis()).map_err(|e| e.to_string())?;
        Ok(settings.clone())
    })
}

/// Membaca switch reranker.
#[tauri::command]
pub async fn getRerankEnabled(state: tauri::State<'_, appState>) -> Result<bool, String> {
    withConnection(&state, |conn, _| runtimeSettings::getRerankEnabled(conn).map_err(|e| e.to_string()))
}

/// Menyimpan switch reranker dan mengembalikan nilai tersimpan.
#[tauri::command]
pub async fn setRerankEnabled(state: tauri::State<'_, appState>, enabled: bool) -> Result<bool, String> {
    withConnection(&state, |conn, _| {
        runtimeSettings::setRerankEnabled(conn, enabled, nowMillis()).map_err(|e| e.to_string())?;
        Ok(enabled)
    })
}

/// Membuka dialog pemilih folder data sebagai modal jendela pemanggil.
#[tauri::command]
pub async fn pickDataDir(app: tauri::AppHandle, window: tauri::WebviewWindow) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;

    let (sender, receiver) = tokio::sync::oneshot::channel();
    app.dialog().file().set_parent(&window).pick_folder(move |folder| {
        let _ = sender.send(folder);
    });
    let folder = receiver.await.map_err(|error| error.to_string())?;
    Ok(folder.and_then(|path| path.into_path().ok()).map(|path| path.display().to_string()))
}

/// Mengambil panel notebook yang diciutkan.
#[tauri::command]
pub async fn getCollapsedPanels(state: tauri::State<'_, appState>) -> Result<Vec<String>, String> {
    withConnection(&state, |conn, _| uiSettings::getCollapsedPanels(conn).map_err(|e| e.to_string()))
}

/// Menyimpan panel notebook yang diciutkan.
#[tauri::command]
pub async fn saveCollapsedPanels(state: tauri::State<'_, appState>, panels: Vec<String>) -> Result<(), String> {
    withConnection(&state, |conn, _| uiSettings::saveCollapsedPanels(conn, &panels, nowMillis()).map_err(|e| e.to_string()))
}
