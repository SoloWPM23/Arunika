//! Command Tauri untuk chat: bertanya, regenerate, stop, feedback, riwayat, dan konfigurasi.
use crate::chat::{self, answerRequest, cancelSlot, chatBackend, chatEvent};
use crate::clock::nowMillis;
use crate::db::chatRepository::{self as chatStore, chatConfig, chatMessage, maxQuestionLength};
use crate::db::runtimeSettings::{getRerankEnabled, getRuntimeSettings};
use crate::modelCatalog::bundledRelevanceThresholdFor;
use crate::sidecarClient::sidecarError;
use crate::sidecarSupervisor::sidecarSupervisor;
use crate::{appState, lockOrRecover, withConnection};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tauri::ipc::Channel;
use tokio::sync::mpsc;

/// Mengubah error menjadi teks.
fn toText(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// Backend chat yang memanggil sidecar lewat supervisor.
struct supervisorBackend<'a> {
    supervisor: &'a sidecarSupervisor,
}

impl chatBackend for supervisorBackend<'_> {
    /// Meminta embedding pertanyaan ke sidecar.
    async fn embedQuery(&self, text: &str) -> Result<Vec<f32>, sidecarError> {
        crate::commands::runtimeControlCommands::awaitRuntimeOperations().await;
        let result = self.supervisor.request("embed.query", json!({"text": text})).await?;
        serde_json::from_value(result["vector"].clone()).map_err(|error| sidecarError::protocol(error.to_string()))
    }

    /// Menjalankan chat.answer dan mencatat request agar bisa dibatalkan.
    async fn answer(&self, params: Value, tokens: mpsc::UnboundedSender<Value>, slot: &cancelSlot) -> Result<Value, sidecarError> {
        self.supervisor
            .requestStreaming("chat.answer", params, tokens, |client, id| {
                if slot.cancelled.load(Ordering::SeqCst) {
                    let client = client.clone();
                    tauri::async_runtime::spawn(async move {
                        let _ = client.cancel(id).await;
                    });
                }
                *lockOrRecover(&slot.request) = Some((client, id));
            })
            .await
    }

    /// Meminta saran pertanyaan ke sidecar.
    async fn suggest(&self, params: Value) -> Result<Value, sidecarError> {
        self.supervisor.request("chat.suggest", params).await
    }

    /// Meminta skor reranker untuk passage kandidat ke sidecar.
    async fn rerank(&self, question: &str, passages: &[&str]) -> Result<Vec<f64>, sidecarError> {
        let result = self.supervisor.request("rerank.score", json!({"question": question, "passages": passages})).await?;
        serde_json::from_value(result["scores"].clone()).map_err(|error| sidecarError::protocol(error.to_string()))
    }
}

/// Mendaftarkan jawaban aktif notebook, gagal jika masih ada yang berjalan.
fn beginAnswer(state: &appState, notebookId: &str) -> Result<Arc<cancelSlot>, String> {
    let mut active = lockOrRecover(&state.activeAnswers);
    if active.contains_key(notebookId) {
        return Err("an answer is still being written for this notebook".into());
    }
    let slot = Arc::new(cancelSlot::default());
    active.insert(notebookId.to_string(), slot.clone());
    Ok(slot)
}

/// Menjalankan satu jawaban dengan pengaturan runtime aktif lalu melepas pendaftarannya.
async fn runAnswer(
    state: &appState,
    notebookId: String,
    question: String,
    existingUserMessageId: Option<String>,
    onEvent: Channel<chatEvent>,
) -> Result<chatMessage, String> {
    let (settings, rerank) =
        withConnection(state, |conn, _| Ok((getRuntimeSettings(conn).map_err(toText)?, getRerankEnabled(conn).map_err(toText)?)))?;
    let slot = beginAnswer(state, &notebookId)?;
    let request = answerRequest {
        notebookId: notebookId.clone(),
        question,
        existingUserMessageId,
        chatModel: settings.chatModel,
        contextWindow: settings.contextWindow,
        rerank,
        relevanceThreshold: settings.embeddingModel.as_deref().and_then(bundledRelevanceThresholdFor),
    };
    let backend = supervisorBackend { supervisor: &state.supervisor };
    let result = chat::answerQuestion(
        &state.data,
        &state.gate,
        &backend,
        request,
        &slot,
        &mut || uuid::Uuid::now_v7().to_string(),
        &nowMillis,
        &|event| {
            let _ = onEvent.send(event);
        },
    )
    .await;
    lockOrRecover(&state.activeAnswers).remove(&notebookId);
    result
}

/// Mengambil riwayat chat notebook.
#[tauri::command]
pub async fn listChat(state: tauri::State<'_, appState>, notebookId: String) -> Result<Vec<chatMessage>, String> {
    withConnection(&state, |conn, _| chatStore::listMessages(conn, &notebookId).map_err(toText))
}

/// Memvalidasi pertanyaan lalu menjawabnya dengan event lewat channel.
#[tauri::command]
pub async fn askQuestion(
    state: tauri::State<'_, appState>,
    notebookId: String,
    question: String,
    onEvent: Channel<chatEvent>,
) -> Result<chatMessage, String> {
    let question = question.trim().to_string();
    if question.is_empty() || question.chars().count() > maxQuestionLength {
        return Err(format!("question must be 1 to {maxQuestionLength} characters"));
    }
    runAnswer(&state, notebookId, question, None, onEvent).await
}

/// Menghapus jawaban terakhir lalu menjawab ulang pertanyaan yang sama.
#[tauri::command]
pub async fn regenerateAnswer(
    state: tauri::State<'_, appState>,
    notebookId: String,
    onEvent: Channel<chatEvent>,
) -> Result<chatMessage, String> {
    let (userId, question) = withConnection(&state, |conn, _| {
        let (userId, question, assistantId) =
            chatStore::lastExchange(conn, &notebookId).map_err(toText)?.ok_or("there is no answer to regenerate")?;
        chatStore::deleteMessage(conn, &assistantId).map_err(toText)?;
        Ok((userId, question))
    })?;
    runAnswer(&state, notebookId, question, Some(userId), onEvent).await
}

/// Membatalkan jawaban yang sedang ditulis.
#[tauri::command]
pub async fn cancelAnswer(state: tauri::State<'_, appState>, notebookId: String) -> Result<(), String> {
    let slot = lockOrRecover(&state.activeAnswers).get(&notebookId).cloned();
    if let Some(slot) = slot {
        slot.cancel().await;
    }
    Ok(())
}

/// Menyimpan feedback untuk satu pesan.
#[tauri::command]
pub async fn setMessageFeedback(state: tauri::State<'_, appState>, messageId: String, feedback: i64) -> Result<(), String> {
    withConnection(&state, |conn, _| chatStore::setFeedback(conn, &messageId, feedback).map(|_| ()).map_err(toText))
}

/// Menghapus riwayat chat jika tidak ada jawaban yang berjalan.
#[tauri::command]
pub async fn clearChat(state: tauri::State<'_, appState>, notebookId: String) -> Result<(), String> {
    if lockOrRecover(&state.activeAnswers).contains_key(&notebookId) {
        return Err("stop the current answer before clearing the chat".into());
    }
    withConnection(&state, |conn, _| chatStore::clearHistory(conn, &notebookId, nowMillis()).map_err(toText))
}

/// Mengambil konfigurasi chat notebook.
#[tauri::command]
pub async fn getChatConfig(state: tauri::State<'_, appState>, notebookId: String) -> Result<chatConfig, String> {
    withConnection(&state, |conn, _| {
        chatStore::getChatConfig(conn, &notebookId).map_err(toText)?.ok_or_else(|| "notebook not found".into())
    })
}

/// Menyimpan konfigurasi chat notebook.
#[tauri::command]
pub async fn saveChatConfig(
    state: tauri::State<'_, appState>,
    notebookId: String,
    config: chatConfig,
) -> Result<chatConfig, String> {
    withConnection(&state, |conn, _| chatStore::saveChatConfig(conn, &notebookId, &config, nowMillis()).map_err(toText))
}
