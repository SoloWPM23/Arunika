//! Command Tauri untuk notebook di Home: daftar, buat, ubah, buka, hapus, dan statistik.
use crate::clock::nowMillis;
use crate::db::deletion;
use crate::db::notebookRepository::{self as repository, notebookSort, notebookSummary};
use crate::{appState, fileStore, storage, withConnection};
use serde::Serialize;

/// Statistik library untuk Settings.
#[derive(Serialize)]
pub struct libraryStats {
    pub notebookCount: i64,
    pub sourceCount: i64,
    pub dataBytes: u64,
}

/// Mengubah error menjadi teks.
fn toText(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// Mengembalikan notebook, atau error jika tidak ditemukan.
fn existing(found: Option<notebookSummary>) -> Result<notebookSummary, String> {
    found.ok_or_else(|| "notebook not found".to_string())
}

/// Mengambil daftar notebook sesuai pencarian dan urutan.
#[tauri::command]
pub async fn listNotebooks(
    state: tauri::State<'_, appState>,
    search: String,
    sort: notebookSort,
) -> Result<Vec<notebookSummary>, String> {
    withConnection(&state, |conn, _| repository::listNotebooks(conn, &search, sort).map_err(toText))
}

/// Membuat notebook baru.
#[tauri::command]
pub async fn createNotebook(
    state: tauri::State<'_, appState>,
    title: String,
) -> Result<notebookSummary, String> {
    let id = uuid::Uuid::now_v7().to_string();
    withConnection(&state, |conn, _| {
        repository::createNotebook(conn, &id, &title, nowMillis()).map_err(toText)
    })
}

/// Mengganti judul notebook.
#[tauri::command]
pub async fn renameNotebook(
    state: tauri::State<'_, appState>,
    id: String,
    title: String,
) -> Result<notebookSummary, String> {
    withConnection(&state, |conn, _| {
        repository::renameNotebook(conn, &id, &title, nowMillis()).map_err(toText)?;
        existing(repository::getNotebook(conn, &id).map_err(toText)?)
    })
}

/// Menyematkan atau melepas sematan notebook.
#[tauri::command]
pub async fn setNotebookPinned(
    state: tauri::State<'_, appState>,
    id: String,
    pinned: bool,
) -> Result<notebookSummary, String> {
    withConnection(&state, |conn, _| {
        repository::setNotebookPinned(conn, &id, pinned).map_err(toText)?;
        existing(repository::getNotebook(conn, &id).map_err(toText)?)
    })
}

/// Mencatat waktu buka notebook.
#[tauri::command]
pub async fn openNotebook(
    state: tauri::State<'_, appState>,
    id: String,
) -> Result<notebookSummary, String> {
    withConnection(&state, |conn, _| {
        repository::markNotebookOpened(conn, &id, nowMillis()).map_err(toText)?;
        existing(repository::getNotebook(conn, &id).map_err(toText)?)
    })
}

/// Menghapus notebook dari database lalu folder file-nya.
#[tauri::command]
pub async fn deleteNotebook(state: tauri::State<'_, appState>, id: String) -> Result<(), String> {
    withConnection(&state, |conn, dataDir| {
        deletion::deleteNotebook(conn, &id).map_err(toText)?;
        fileStore::removeNotebookDir(dataDir, &id).map_err(toText)?;
        Ok(())
    })
}

/// Menghitung jumlah notebook, sumber, dan ukuran folder data.
#[tauri::command]
pub async fn getLibraryStats(state: tauri::State<'_, appState>) -> Result<libraryStats, String> {
    let (notebookCount, sourceCount, dataDir) = withConnection(&state, |conn, dataDir| {
        Ok((
            conn.query_row("SELECT count(*) FROM notebooks", [], |row| row.get(0)).map_err(toText)?,
            repository::totalSourceCount(conn).map_err(toText)?,
            dataDir.to_path_buf(),
        ))
    })?;
    Ok(libraryStats { notebookCount, sourceCount, dataBytes: storage::dataDirSize(&dataDir).map_err(toText)? })
}
