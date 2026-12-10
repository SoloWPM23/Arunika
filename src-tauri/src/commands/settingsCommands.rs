//! Command Tauri untuk pengaturan UI dan pemilih folder data.
use crate::clock::nowMillis;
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
