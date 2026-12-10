//! Command Tauri untuk Notes, dengan event notesChanged setiap kali catatan berubah.
use super::sourceCommands::{addResult, addTextSource};
use crate::chat::cleanCitations;
use crate::clock::nowMillis;
use crate::db::noteRepository::{self as notes, note};
use crate::{appState, withConnection};
use serde_json::json;
use tauri::{AppHandle, Emitter};

/// Mengubah error menjadi teks.
fn toText(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// Mengirim event notesChanged untuk notebook.
fn emitNotesChanged(app: &AppHandle, notebookId: &str) {
    let _ = app.emit("notesChanged", json!({"notebookId": notebookId}));
}

/// Mengambil daftar catatan notebook.
#[tauri::command]
pub async fn listNotes(state: tauri::State<'_, appState>, notebookId: String) -> Result<Vec<note>, String> {
    withConnection(&state, |conn, _| notes::listNotes(conn, &notebookId).map_err(toText))
}

/// Membuat catatan manual.
#[tauri::command]
pub async fn createNote(
    app: AppHandle,
    state: tauri::State<'_, appState>,
    notebookId: String,
    title: String,
    content: String,
) -> Result<note, String> {
    let id = uuid::Uuid::now_v7().to_string();
    let created = withConnection(&state, |conn, _| notes::createNote(conn, &id, &notebookId, &title, &content, nowMillis()).map_err(toText))?;
    emitNotesChanged(&app, &notebookId);
    Ok(created)
}

/// Menyimpan perubahan catatan.
#[tauri::command]
pub async fn updateNote(
    app: AppHandle,
    state: tauri::State<'_, appState>,
    noteId: String,
    title: String,
    content: String,
) -> Result<note, String> {
    let updated = withConnection(&state, |conn, _| notes::updateNote(conn, &noteId, &title, &content, nowMillis()).map_err(toText))?;
    emitNotesChanged(&app, &updated.notebookId);
    Ok(updated)
}

/// Menghapus catatan.
#[tauri::command]
pub async fn deleteNote(app: AppHandle, state: tauri::State<'_, appState>, noteId: String) -> Result<(), String> {
    let notebookId = withConnection(&state, |conn, _| notes::deleteNote(conn, &noteId, nowMillis()).map_err(toText))?;
    if let Some(notebookId) = notebookId {
        emitNotesChanged(&app, &notebookId);
    }
    Ok(())
}

/// Menyimpan jawaban chat sebagai catatan.
#[tauri::command]
pub async fn saveResponseToNote(app: AppHandle, state: tauri::State<'_, appState>, messageId: String) -> Result<note, String> {
    let id = uuid::Uuid::now_v7().to_string();
    let saved = withConnection(&state, |conn, _| notes::saveResponse(conn, &id, &messageId, nowMillis()).map_err(toText))?;
    emitNotesChanged(&app, &saved.notebookId);
    Ok(saved)
}

/// Menjadikan catatan sumber baru, dengan nomor sitasi dibuang dari saved response.
#[tauri::command]
pub async fn convertNoteToSource(app: AppHandle, state: tauri::State<'_, appState>, noteId: String) -> Result<addResult, String> {
    let saved = withConnection(&state, |conn, _| notes::getNote(conn, &noteId).map_err(toText))?.ok_or("note not found")?;
    let text = match saved.kind.as_str() {
        "savedResponse" => cleanCitations(&saved.contentMarkdown, 0).0,
        _ => saved.contentMarkdown.clone(),
    };
    if text.trim().is_empty() {
        return Err("note is empty".into());
    }
    addTextSource(&app, &state, &saved.notebookId, "note", &saved.title, &text, Some(&saved.id))
}
