//! Command Tauri untuk output Studio, dengan event studioChanged setiap kali output berubah.
use crate::clock::nowMillis;
use crate::db::sourceRepository::outputLanguageOf;
use crate::db::practiceRepository::{self as practice, flashcardState, quizAttempt};
use crate::db::studioRepository::{self as outputs, studioDetail, studioOptions, studioSummary};
use crate::{appState, studio, withConnection};
use serde_json::json;
use tauri::{AppHandle, Emitter};

/// Mengubah error menjadi teks.
fn toText(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// Mengirim event studioChanged untuk notebook.
fn emitStudioChanged(app: &AppHandle, notebookId: &str) {
    let _ = app.emit("studioChanged", json!({"notebookId": notebookId}));
}

/// Mengambil pilihan Customize terakhir untuk satu tipe, atau bawaan.
#[tauri::command]
pub async fn getStudioOptions(state: tauri::State<'_, appState>, notebookId: String, kind: String) -> Result<studioOptions, String> {
    withConnection(&state, |conn, _| {
        match outputs::getPreset(conn, &notebookId, &kind).map_err(toText)? {
            Some(options) => Ok(options),
            None => Ok(outputs::defaultOptions(&kind, &outputLanguageOf(conn, &notebookId).map_err(toText)?)),
        }
    })
}

/// Menyimpan pilihan sebagai default lalu membuat output sebagai job latar.
#[tauri::command]
pub async fn generateStudio(
    app: AppHandle,
    state: tauri::State<'_, appState>,
    notebookId: String,
    kind: String,
    options: studioOptions,
) -> Result<studioSummary, String> {
    let created = withConnection(&state, |conn, _| {
        outputs::validateOptions(&kind, &options).map_err(toText)?;
        if outputs::usableSourceCount(conn, &notebookId).map_err(toText)? == 0 {
            return Err("select at least one source that has finished processing".into());
        }
        let now = nowMillis();
        let tx = conn.transaction().map_err(toText)?;
        outputs::savePreset(&tx, &notebookId, &kind, &options, now).map_err(toText)?;
        let id = uuid::Uuid::now_v7().to_string();
        let jobId = uuid::Uuid::now_v7().to_string();
        let created = outputs::createOutput(&tx, &id, &jobId, &notebookId, &kind, &options, now).map_err(toText)?;
        tx.commit().map_err(toText)?;
        Ok(created)
    })?;
    state.jobWake.notify_one();
    emitStudioChanged(&app, &notebookId);
    Ok(created)
}

/// Mengambil tanda hafal kartu Flashcards.
#[tauri::command]
pub async fn getFlashcardStates(state: tauri::State<'_, appState>, outputId: String) -> Result<Vec<flashcardState>, String> {
    withConnection(&state, |conn, _| practice::flashcardStates(conn, &outputId).map_err(toText))
}

/// Menandai satu kartu known atau unknown, atau menghapus tandanya, lalu mengembalikan semua tanda.
#[tauri::command]
pub async fn setFlashcardState(
    state: tauri::State<'_, appState>,
    outputId: String,
    cardIndex: i64,
    status: Option<String>,
) -> Result<Vec<flashcardState>, String> {
    withConnection(&state, |conn, _| {
        practice::setFlashcardState(conn, &outputId, cardIndex, status.as_deref(), nowMillis()).map_err(toText)?;
        practice::flashcardStates(conn, &outputId).map_err(toText)
    })
}

/// Menghapus semua tanda hafal Flashcards.
#[tauri::command]
pub async fn resetFlashcardStates(state: tauri::State<'_, appState>, outputId: String) -> Result<(), String> {
    withConnection(&state, |conn, _| practice::resetFlashcards(conn, &outputId).map_err(toText))
}

/// Mengambil percobaan Quiz, yang terbaru di atas.
#[tauri::command]
pub async fn getQuizAttempts(state: tauri::State<'_, appState>, outputId: String) -> Result<Vec<quizAttempt>, String> {
    withConnection(&state, |conn, _| practice::quizAttempts(conn, &outputId).map_err(toText))
}

/// Memulai percobaan Quiz baru lalu mengembalikan semua percobaan.
#[tauri::command]
pub async fn startQuizAttempt(state: tauri::State<'_, appState>, outputId: String) -> Result<Vec<quizAttempt>, String> {
    withConnection(&state, |conn, _| {
        practice::startQuizAttempt(conn, &outputId, &uuid::Uuid::now_v7().to_string(), nowMillis()).map_err(toText)?;
        practice::quizAttempts(conn, &outputId).map_err(toText)
    })
}

/// Menyimpan jawaban satu soal lalu mengembalikan semua percobaan.
#[tauri::command]
pub async fn answerQuizQuestion(
    state: tauri::State<'_, appState>,
    outputId: String,
    attemptId: String,
    questionIndex: i64,
    selectedIndex: i64,
) -> Result<Vec<quizAttempt>, String> {
    withConnection(&state, |conn, _| {
        practice::answerQuiz(conn, &attemptId, questionIndex, selectedIndex, nowMillis()).map_err(toText)?;
        practice::quizAttempts(conn, &outputId).map_err(toText)
    })
}

/// Mengambil daftar output Studio notebook.
#[tauri::command]
pub async fn listStudioOutputs(state: tauri::State<'_, appState>, notebookId: String) -> Result<Vec<studioSummary>, String> {
    withConnection(&state, |conn, _| outputs::listOutputs(conn, &notebookId).map_err(toText))
}

/// Mengambil detail satu output.
#[tauri::command]
pub async fn getStudioOutput(state: tauri::State<'_, appState>, outputId: String) -> Result<studioDetail, String> {
    withConnection(&state, |conn, _| outputs::getDetail(conn, &outputId).map_err(toText)?.ok_or_else(|| "output not found".into()))
}

/// Mengulang output yang gagal.
#[tauri::command]
pub async fn retryStudioOutput(app: AppHandle, state: tauri::State<'_, appState>, outputId: String) -> Result<(), String> {
    let notebookId = withConnection(&state, |conn, _| outputs::retryOutput(conn, &outputId).map_err(toText))?;
    if let Some(notebookId) = notebookId {
        state.jobWake.notify_one();
        emitStudioChanged(&app, &notebookId);
    }
    Ok(())
}

/// Mengganti judul output.
#[tauri::command]
pub async fn renameStudioOutput(app: AppHandle, state: tauri::State<'_, appState>, outputId: String, title: String) -> Result<(), String> {
    let notebookId = withConnection(&state, |conn, _| outputs::renameOutput(conn, &outputId, &title).map_err(toText))?;
    if let Some(notebookId) = notebookId {
        emitStudioChanged(&app, &notebookId);
    }
    Ok(())
}

/// Menghentikan pembuatan output lalu menghapus output dan job-nya.
#[tauri::command]
pub async fn deleteStudioOutput(app: AppHandle, state: tauri::State<'_, appState>, outputId: String) -> Result<(), String> {
    studio::cancelActive(&outputId).await;
    let notebookId = withConnection(&state, |conn, _| outputs::deleteOutput(conn, &outputId, nowMillis()).map_err(toText))?;
    if let Some(notebookId) = notebookId {
        emitStudioChanged(&app, &notebookId);
    }
    Ok(())
}

/// Menyusun Markdown laporan beserta daftar sumber sitasinya.
pub fn reportMarkdown(detail: &studioDetail) -> String {
    let heading = if detail.summary.options.language == "id" { "Sumber" } else { "Sources" };
    let mut text = format!("# {}\n\n{}\n", detail.summary.title, detail.contentMarkdown.as_deref().unwrap_or_default().trim());
    if !detail.citations.is_empty() {
        text.push_str(&format!("\n## {heading}\n\n"));
        for citation in &detail.citations {
            text.push_str(&format!("[{}] {}\n", citation.number, citation.sourceTitle));
        }
    }
    text
}

/// Mengambil Markdown laporan untuk disalin.
#[tauri::command]
pub async fn getReportMarkdown(state: tauri::State<'_, appState>, outputId: String) -> Result<String, String> {
    let detail = withConnection(&state, |conn, _| outputs::getDetail(conn, &outputId).map_err(toText))?.ok_or("output not found")?;
    Ok(reportMarkdown(&detail))
}

/// Membuka dialog Simpan sebagai modal jendela pemanggil dan mengembalikan path pilihan pengguna.
pub(crate) async fn pickSavePath(
    app: &AppHandle,
    window: &tauri::WebviewWindow,
    title: &str,
    filter: (&str, &str),
) -> Result<Option<std::path::PathBuf>, String> {
    use tauri_plugin_dialog::DialogExt;

    let fileName: String = title.chars().map(|c| if r#"<>:"/\|?*"#.contains(c) { ' ' } else { c }).collect();
    let (sender, receiver) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_parent(window)
        .set_file_name(format!("{}.{}", fileName.trim(), filter.1))
        .add_filter(filter.0, &[filter.1])
        .save_file(move |path| {
            let _ = sender.send(path);
        });
    let Some(path) = receiver.await.map_err(toText)? else { return Ok(None) };
    Ok(Some(path.into_path().map_err(toText)?))
}

/// Menulis isi ke file pilihan dialog Simpan dan mengembalikan path-nya.
async fn saveWithDialog(
    app: &AppHandle,
    window: &tauri::WebviewWindow,
    title: &str,
    filter: (&str, &str),
    contents: &[u8],
) -> Result<Option<String>, String> {
    let Some(path) = pickSavePath(app, window, title, filter).await? else { return Ok(None) };
    std::fs::write(&path, contents).map_err(toText)?;
    Ok(Some(path.display().to_string()))
}

/// Menyimpan laporan ke file Markdown lewat dialog Simpan dan mengembalikan path-nya.
#[tauri::command]
pub async fn exportReportMarkdown(
    app: AppHandle,
    window: tauri::WebviewWindow,
    state: tauri::State<'_, appState>,
    outputId: String,
) -> Result<Option<String>, String> {
    let detail = withConnection(&state, |conn, _| outputs::getDetail(conn, &outputId).map_err(toText))?.ok_or("output not found")?;
    saveWithDialog(&app, &window, &detail.summary.title, ("Markdown", "md"), reportMarkdown(&detail).as_bytes()).await
}

/// Menyimpan gambar PNG Mind Map lewat dialog Simpan dan mengembalikan path-nya.
#[tauri::command]
pub async fn exportMindMapPng(
    app: AppHandle,
    window: tauri::WebviewWindow,
    state: tauri::State<'_, appState>,
    outputId: String,
    png: Vec<u8>,
) -> Result<Option<String>, String> {
    let summary = withConnection(&state, |conn, _| outputs::getSummary(conn, &outputId).map_err(toText))?.ok_or("output not found")?;
    if !png.starts_with(b"\x89PNG") {
        return Err("the image is not a PNG".into());
    }
    saveWithDialog(&app, &window, &summary.title, ("PNG", "png"), &png).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::chatRepository::chatCitation;

    /// Markdown ekspor mencantumkan sumber yang dikutip dalam bahasa laporan.
    #[test]
    fn exportedMarkdownListsTheCitedSourcesInTheReportLanguage() {
        let options = studioOptions { template: Some("briefingDoc".into()), focus: String::new(), customPrompt: String::new(), language: "id".into(), count: None, difficulty: None };
        let detail = studioDetail {
            summary: studioSummary {
                id: "o1".into(),
                notebookId: "n1".into(),
                kind: "report".into(),
                subtype: Some("briefingDoc".into()),
                title: "Memori".into(),
                status: "ready".into(),
                options,
                progress: None,
                progressLabel: None,
                errorKind: None,
                errorMessage: None,
                modelId: None,
                excerpt: String::new(),
                sourceCount: 1,
                createdAt: 0,
                completedAt: Some(1),
            },
            contentMarkdown: Some("## Ringkasan\nQ4 butuh 8 GB [1].".into()),
            contentJson: None,
            citations: vec![chatCitation {
                number: 1,
                chunkId: Some(7),
                sourceId: Some("s1".into()),
                sourceTitle: "Quantization.pdf".into(),
                excerpt: "x".into(),
                charStart: None,
                charEnd: None,
            }],
        };
        assert_eq!(reportMarkdown(&detail), "# Memori\n\n## Ringkasan\nQ4 butuh 8 GB [1].\n\n## Sumber\n\n[1] Quantization.pdf\n");
    }
}
