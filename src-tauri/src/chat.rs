//! Alur chat: retrieval, anggaran prompt, jawaban yang di-stream, sitasi, dan saran pertanyaan.
use crate::aiGate::aiGate;
use crate::db::chatRepository::{self as chatStore, chatConfig, chatMessage, newCitation};
use crate::db::vectorTable::vectorTableDimension;
use crate::lockOrRecover;
use crate::promptBudget::fitPrompt;
use crate::logging::appEvent;
use crate::retrieval::{passagesPerAnswer, rerankCandidates, rerankOrder, retrieveScoped, retrievalScope, retrievedPassage};
use crate::sidecarClient::{sidecarClient, sidecarError};
use crate::storage::openedDataDir;
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::sync::mpsc;

/// Event yang dikirim ke UI selama satu jawaban.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind")]
pub enum chatEvent {
    started { userMessage: chatMessage, assistantMessage: chatMessage },
    token { channel: String, delta: String },
    answer { message: chatMessage },
    suggestions { messageId: String, questions: Vec<String> },
}

/// Penanda pembatalan satu jawaban beserta request sidecar yang sedang berjalan.
#[derive(Default)]
pub struct cancelSlot {
    pub cancelled: AtomicBool,
    pub request: Mutex<Option<(Arc<sidecarClient>, u64)>>,
}

impl cancelSlot {
    /// Menandai jawaban dibatalkan dan membatalkan request sidecar-nya.
    pub async fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        let request = lockOrRecover(&self.request).clone();
        if let Some((client, id)) = request {
            let _ = client.cancel(id).await;
        }
    }
}

/// Operasi sidecar yang dibutuhkan alur chat.
#[allow(async_fn_in_trait)]
pub trait chatBackend {
    /// Membuat embedding pertanyaan.
    async fn embedQuery(&self, text: &str) -> Result<Vec<f32>, sidecarError>;
    /// Menjalankan chat.answer dan meneruskan token.
    async fn answer(
        &self,
        params: Value,
        tokens: mpsc::UnboundedSender<Value>,
        slot: &cancelSlot,
    ) -> Result<Value, sidecarError>;
    /// Meminta saran pertanyaan lanjutan.
    async fn suggest(&self, params: Value) -> Result<Value, sidecarError>;
    /// Menilai ulang passage kandidat terhadap pertanyaan.
    async fn rerank(&self, question: &str, passages: &[&str]) -> Result<Vec<f64>, sidecarError>;
}

/// Membuang sitasi [n] di luar jumlah passage dan mengembalikan nomor yang tersisa.
pub fn cleanCitations(content: &str, passageCount: usize) -> (String, Vec<i64>) {
    let mut cleaned = String::with_capacity(content.len());
    let mut numbers: Vec<i64> = Vec::new();
    let mut rest = content;
    while let Some(open) = rest.find('[') {
        cleaned.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find(']') else {
            cleaned.push_str(&rest[open..]);
            rest = "";
            break;
        };
        let inner = &after[..close];
        let parsed: Option<Vec<i64>> = inner.split(',').map(|part| part.trim().parse().ok()).collect();
        match parsed {
            Some(values) if !inner.trim().is_empty() => {
                let valid: Vec<i64> = values.into_iter().filter(|n| *n >= 1 && *n as usize <= passageCount).collect();
                for number in &valid {
                    if !numbers.contains(number) {
                        numbers.push(*number);
                    }
                }
                if !valid.is_empty() {
                    let joined = valid.iter().map(i64::to_string).collect::<Vec<_>>().join(", ");
                    cleaned.push_str(&format!("[{joined}]"));
                }
            }
            _ => cleaned.push_str(&rest[open..open + close + 2]),
        }
        rest = &after[close + 1..];
    }
    cleaned.push_str(rest);
    let tidied = cleaned.replace(" .", ".").replace(" ,", ",").replace("  ", " ");
    (tidied.trim().to_string(), numbers)
}

/// Mengambil jenis error untuk disimpan di pesan chat.
pub fn errorKindOf(error: &sidecarError) -> &str {
    match error {
        sidecarError::rpc { kind, .. } => kind.as_str(),
        _ => "sidecarUnavailable",
    }
}

/// Data request satu jawaban.
pub struct answerRequest {
    pub notebookId: String,
    pub question: String,
    pub existingUserMessageId: Option<String>,
    pub chatModel: Option<String>,
    pub contextWindow: u32,
    pub rerank: bool,
    pub relevanceThreshold: Option<f64>,
}

/// Slot folder data yang dibagi antar-command.
type dataSlot = Mutex<Option<openedDataDir>>;

/// Menjalankan pekerjaan dengan koneksi database yang terbuka.
fn withDb<T>(data: &dataSlot, work: impl FnOnce(&rusqlite::Connection) -> Result<T, String>) -> Result<T, String> {
    let guard = lockOrRecover(data);
    let opened = guard.as_ref().ok_or("data folder is not configured")?;
    work(&opened.connection)
}

/// Mengubah error menjadi teks.
fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// Menjawab satu pertanyaan sampai tersimpan, lalu meminta saran pertanyaan.
pub async fn answerQuestion(
    data: &dataSlot,
    gate: &Arc<aiGate>,
    backend: &impl chatBackend,
    request: answerRequest,
    slot: &cancelSlot,
    newId: &mut (dyn FnMut() -> String + Send),
    now: &(dyn Fn() -> i64 + Sync),
    emit: &(dyn Fn(chatEvent) + Sync),
) -> Result<chatMessage, String> {
    let started = Instant::now();
    let assistantId = newId();
    let userId = match &request.existingUserMessageId {
        Some(id) => id.clone(),
        None => newId(),
    };
    let (userMessage, assistantMessage, config) = withDb(data, |conn| {
        if request.existingUserMessageId.is_none() {
            chatStore::insertMessage(conn, &userId, &request.notebookId, "user", &request.question, "complete", None, now())
                .map_err(text)?;
        }
        chatStore::insertMessage(conn, &assistantId, &request.notebookId, "assistant", "", "streaming", request.chatModel.as_deref(), now())
            .map_err(text)?;
        let config = chatStore::getChatConfig(conn, &request.notebookId).map_err(text)?.ok_or("notebook not found")?;
        Ok((
            chatStore::getMessage(conn, &userId).map_err(text)?.ok_or("message not saved")?,
            chatStore::getMessage(conn, &assistantId).map_err(text)?.ok_or("message not saved")?,
            config,
        ))
    })?;
    emit(chatEvent::started { userMessage, assistantMessage });

    let _permit = gate.acquireChat().await;
    let outcome = produceAnswer(data, backend, &request, &userId, &config, slot, emit).await;
    let elapsed = started.elapsed().as_millis() as i64;
    let finished = withDb(data, |conn| {
        match &outcome {
            answerOutcome::complete { content, citations } => {
                chatStore::finishMessage(conn, &assistantId, content, "complete", elapsed, None).map_err(text)?;
                chatStore::saveCitations(conn, &assistantId, citations).map_err(text)?;
            }
            answerOutcome::notFound => {
                chatStore::finishMessage(conn, &assistantId, "", "notFound", elapsed, None).map_err(text)?
            }
            answerOutcome::stopped { partial, status, errorKind } => {
                chatStore::finishMessage(conn, &assistantId, partial, status, elapsed, errorKind.as_deref()).map_err(text)?
            }
        }
        chatStore::getMessage(conn, &assistantId).map_err(text)?.ok_or_else(|| "message not saved".to_string())
    })?;
    emit(chatEvent::answer { message: finished.clone() });

    if let answerOutcome::complete { content, .. } = &outcome {
        let params = json!({"question": request.question, "answer": content, "outputLanguage": config.outputLanguage});
        if let Ok(result) = backend.suggest(params).await {
            let questions: Vec<String> = serde_json::from_value(result["questions"].clone()).unwrap_or_default();
            if !questions.is_empty()
                && withDb(data, |conn| chatStore::setSuggestedQuestions(conn, &assistantId, &questions).map_err(text)).is_ok()
            {
                emit(chatEvent::suggestions { messageId: assistantId.clone(), questions });
            }
        }
    }
    Ok(finished)
}

/// Hasil akhir pembuatan jawaban.
enum answerOutcome {
    complete { content: String, citations: Vec<newCitation> },
    notFound,
    stopped { partial: String, status: &'static str, errorKind: Option<String> },
}

/// Menjalankan retrieval, menyesuaikan prompt, dan men-stream jawaban model.
async fn produceAnswer(
    data: &dataSlot,
    backend: &impl chatBackend,
    request: &answerRequest,
    userId: &str,
    config: &chatConfig,
    slot: &cancelSlot,
    emit: &(dyn Fn(chatEvent) + Sync),
) -> answerOutcome {
    let stopped = |partial: String, error: Option<&sidecarError>| {
        let cancelled = slot.cancelled.load(Ordering::SeqCst) || error.is_some_and(|e| errorKindOf(e) == "cancelled");
        if cancelled {
            answerOutcome::stopped { partial, status: "cancelled", errorKind: None }
        } else {
            let kind = error.map_or("internal", errorKindOf).to_string();
            answerOutcome::stopped { partial, status: "failed", errorKind: Some(kind) }
        }
    };

    let hasVectors = withDb(data, |conn| vectorTableDimension(conn).map_err(text)).ok().flatten().is_some();
    let vector = if hasVectors {
        match backend.embedQuery(&request.question).await {
            Ok(vector) => Some(vector),
            Err(error) => return stopped(String::new(), Some(&error)),
        }
    } else {
        None
    };
    if slot.cancelled.load(Ordering::SeqCst) {
        return stopped(String::new(), None);
    }
    let limit = if request.rerank { rerankCandidates } else { passagesPerAnswer };
    let retrieved = withDb(data, |conn| {
        retrieveScoped(conn, &request.notebookId, &request.question, vector.as_deref(), retrievalScope::chat, limit).map_err(text)
    });
    let mut retrieval = match retrieved {
        Ok(result) => result,
        Err(_) => return stopped(String::new(), None),
    };
    if !retrieval.isRelevant(request.relevanceThreshold) {
        return answerOutcome::notFound;
    }
    if request.rerank && retrieval.passages.len() > 1 {
        let texts: Vec<&str> = retrieval.passages.iter().map(|p| p.text.as_str()).collect();
        let scores = match backend.rerank(&request.question, &texts).await {
            Ok(scores) => Some(scores),
            Err(error) => {
                appEvent(&format!("rerank failed, keeping the hybrid order: {error}"));
                None
            }
        };
        if slot.cancelled.load(Ordering::SeqCst) {
            return stopped(String::new(), None);
        }
        retrieval.passages = rerankOrder(std::mem::take(&mut retrieval.passages), scores, passagesPerAnswer);
    }
    let history = withDb(data, |conn| chatStore::historyBefore(conn, &request.notebookId, userId).map_err(text)).unwrap_or_default();
    let passageTexts: Vec<&str> = retrieval.passages.iter().map(|p| p.text.as_str()).collect();
    let historyTexts: Vec<&str> = history.iter().map(|(_, content)| content.as_str()).collect();
    let fit = fitPrompt(request.contextWindow, &request.question, &passageTexts, &historyTexts);
    let passages: Vec<&retrievedPassage> = retrieval.passages.iter().take(fit.passages).collect();
    if passages.is_empty() {
        return answerOutcome::notFound;
    }
    let history = &history[history.len() - fit.historyMessages..];
    let params = json!({
        "question": request.question,
        "history": history.iter().map(|(role, content)| json!({"role": role, "content": content})).collect::<Vec<_>>(),
        "passages": passages.iter().enumerate().map(|(index, p)| json!({"n": index + 1, "text": p.text, "sourceTitle": p.sourceTitle})).collect::<Vec<_>>(),
        "chatConfig": config,
    });

    let (sender, mut receiver) = mpsc::unbounded_channel::<Value>();
    let partial = Arc::new(Mutex::new(String::new()));
    let forward = async {
        while let Some(token) = receiver.recv().await {
            let channel = token["channel"].as_str().unwrap_or("content").to_string();
            let delta = token["delta"].as_str().unwrap_or_default().to_string();
            if channel == "content" {
                lockOrRecover(&partial).push_str(&delta);
            }
            emit(chatEvent::token { channel, delta });
        }
    };
    let (result, ()) = tokio::join!(
        async {
            let result = backend.answer(params, sender, slot).await;
            result
        },
        forward
    );
    let received = lockOrRecover(&partial).clone();
    match result {
        Ok(value) if value["notFound"].as_bool() == Some(true) => answerOutcome::notFound,
        Ok(value) => {
            let (content, numbers) = cleanCitations(value["content"].as_str().unwrap_or_default(), passages.len());
            let citations = numbers
                .iter()
                .map(|number| {
                    let passage = passages[*number as usize - 1];
                    newCitation { number: *number, chunkId: passage.chunkId, sourceTitle: passage.sourceTitle.clone(), excerpt: passage.text.clone() }
                })
                .collect();
            answerOutcome::complete { content, citations }
        }
        Err(error) => stopped(received, Some(&error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{connection::openDatabase, migrations::migrate};
    use std::cell::RefCell;

    /// Sitasi di luar jumlah passage dibuang.
    #[test]
    fn outOfRangeCitationsAreDropped() {
        assert_eq!(cleanCitations("A [1]. B [9]. C [2, 7].", 3), ("A [1]. B. C [2].".to_string(), vec![1, 2]));
        assert_eq!(cleanCitations("See [note] and [0] and [3][1]", 3), ("See [note] and and [3][1]".to_string(), vec![3, 1]));
        assert_eq!(cleanCitations("Unclosed [1", 3), ("Unclosed [1".to_string(), vec![]));
        assert_eq!(cleanCitations("Q4 fits [1]. Q5 needs more [1, 2].", 0), ("Q4 fits. Q5 needs more.".to_string(), vec![]));
    }

    /// Sidecar tiruan dengan token dan hasil chat.answer yang disiapkan.
    struct fakeBackend {
        tokens: Vec<(&'static str, &'static str)>,
        answer: Result<Value, sidecarError>,
        calls: RefCell<Vec<String>>,
        rerankWith: Option<Result<Vec<f64>, ()>>,
    }

    /// Membuat error RPC dengan jenis tertentu.
    fn rpcError(kind: &str) -> sidecarError {
        sidecarError::rpc { code: -32001, kind: kind.into(), message: kind.into() }
    }

    impl chatBackend for fakeBackend {
        /// Mengembalikan vektor tetap dan mencatat panggilan.
        async fn embedQuery(&self, _: &str) -> Result<Vec<f32>, sidecarError> {
            self.calls.borrow_mut().push("embed".into());
            Ok(vec![1.0, 0.0])
        }
        /// Mengirim token yang disiapkan lalu mengembalikan hasil yang disiapkan.
        async fn answer(&self, params: Value, tokens: mpsc::UnboundedSender<Value>, _: &cancelSlot) -> Result<Value, sidecarError> {
            self.calls.borrow_mut().push(format!("answer passages={}", params["passages"].as_array().unwrap().len()));
            for (channel, delta) in &self.tokens {
                let _ = tokens.send(json!({"channel": channel, "delta": delta}));
            }
            match &self.answer {
                Ok(value) => Ok(value.clone()),
                Err(sidecarError::rpc { kind, .. }) => Err(rpcError(kind)),
                Err(_) => Err(sidecarError::exited),
            }
        }
        /// Mengembalikan tiga pertanyaan tetap.
        async fn suggest(&self, _: Value) -> Result<Value, sidecarError> {
            self.calls.borrow_mut().push("suggest".into());
            Ok(json!({"questions": ["Why?", "How?", "When?"]}))
        }
        /// Mengembalikan skor yang disiapkan atau error sidecar.
        async fn rerank(&self, _: &str, passages: &[&str]) -> Result<Vec<f64>, sidecarError> {
            self.calls.borrow_mut().push(format!("rerank passages={}", passages.len()));
            self.rerankWith.clone().unwrap().map_err(|()| rpcError("rerankerUnavailable"))
        }
    }

    /// Membuat database berisi satu notebook, satu sumber, dan dua chunk.
    fn seeded(dir: &tempfile::TempDir, withVectors: bool) -> dataSlot {
        let mut conn = openDatabase(&dir.path().join("arunika.db")).unwrap();
        migrate(&mut conn, &dir.path().join("backups"), 0).unwrap();
        conn.execute_batch(
            "INSERT INTO notebooks (id, title, createdAt, updatedAt) VALUES ('n1', 'One', 0, 0);
             INSERT INTO sources (id, notebookId, kind, title, storedFileName, byteSize, contentHash, status, createdAt, updatedAt)
               VALUES ('s1', 'n1', 'pdf', 'Alpha', 's1.pdf', 1, 'h1', 'ready', 0, 0);
             INSERT INTO chunks (id, sourceId, notebookId, ordinal, text, charStart, charEnd, tokenCount) VALUES
               (1, 's1', 'n1', 0, 'Quantized weights need four bits', 0, 10, 6),
               (2, 's1', 'n1', 1, 'The cache grows with context', 10, 20, 6);",
        )
        .unwrap();
        if withVectors {
            crate::db::vectorTable::ensureVectorTable(&conn, 2).unwrap();
            crate::db::vectorTable::insertVectors(&conn, "n1", "s1", &[(1, vec![1.0, 0.0]), (2, vec![0.0, 1.0])]).unwrap();
        }
        Mutex::new(Some(openedDataDir { dataDir: dir.path().to_path_buf(), connection: conn, schemaVersion: 1, pendingDeletesLeft: 0 }))
    }

    /// Menjalankan answerQuestion dan mengumpulkan event-nya.
    fn run(data: &dataSlot, backend: &fakeBackend, question: &str, prefix: &str) -> (chatMessage, Vec<chatEvent>) {
        let events = Mutex::new(Vec::new());
        let mut counter = 0;
        let mut newId = || {
            counter += 1;
            format!("{prefix}{counter}")
        };
        let slot = cancelSlot::default();
        let request = answerRequest {
            notebookId: "n1".into(),
            question: question.into(),
            existingUserMessageId: None,
            chatModel: Some("gemma".into()),
            contextWindow: 8192,
            rerank: backend.rerankWith.is_some(),
            relevanceThreshold: Some(0.7),
        };
        let gate = aiGate::new(1);
        let message = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(answerQuestion(data, &gate, backend, request, &slot, &mut newId, &|| 5, &|event| events.lock().unwrap().push(event)))
            .unwrap();
        (message, events.into_inner().unwrap())
    }

    /// Jawaban lengkap menyimpan sitasi dan saran pertanyaan.
    #[test]
    fn completeAnswerStoresCitationsAndSuggestions() {
        let dir = tempfile::tempdir().unwrap();
        let data = seeded(&dir, true);
        let backend = fakeBackend {
            tokens: vec![("reasoning", "Think."), ("content", "Four bits [1].")],
            answer: Ok(json!({"content": "Four bits [1]. Extra [5].", "notFound": false})),
            calls: RefCell::default(),
            rerankWith: None,
        };
        let (message, events) = run(&data, &backend, "How many bits for quantized weights?", "a");
        assert_eq!((message.status.as_str(), message.content.as_str()), ("complete", "Four bits [1]. Extra."));
        assert_eq!(message.citations.iter().map(|c| c.number).collect::<Vec<_>>(), [1]);
        assert_eq!(message.citations[0].chunkId, Some(1));
        assert_eq!(*backend.calls.borrow(), ["embed", "answer passages=2", "suggest"]);
        assert!(matches!(&events[0], chatEvent::started { .. }));
        assert_eq!(events[1], chatEvent::token { channel: "reasoning".into(), delta: "Think.".into() });
        assert!(matches!(events.last(), Some(chatEvent::suggestions { questions, .. }) if questions.len() == 3));
    }

    /// Reranker mengubah urutan passage, dan kegagalannya tetap menjawab dengan urutan hybrid.
    #[test]
    fn rerankerReordersPassagesAndFailureKeepsTheHybridOrder() {
        let dir = tempfile::tempdir().unwrap();
        let data = seeded(&dir, true);
        let answer = json!({"content": "Cache [1].", "notFound": false});
        let reranked = fakeBackend { tokens: vec![], answer: Ok(answer.clone()), calls: RefCell::default(), rerankWith: Some(Ok(vec![0.0, 3.0])) };
        let (message, _) = run(&data, &reranked, "How many bits for quantized weights?", "a");
        assert_eq!(message.citations[0].chunkId, Some(2));
        assert_eq!(reranked.calls.borrow()[..3], ["embed", "rerank passages=2", "answer passages=2"]);

        let failing = fakeBackend { tokens: vec![], answer: Ok(answer), calls: RefCell::default(), rerankWith: Some(Err(())) };
        let (message, _) = run(&data, &failing, "How many bits for quantized weights?", "b");
        assert_eq!((message.status.as_str(), message.citations[0].chunkId), ("complete", Some(1)));
    }

    /// Pertanyaan yang tidak relevan dijawab tanpa memanggil model.
    #[test]
    fn irrelevantQuestionIsAnsweredWithoutTheModel() {
        let dir = tempfile::tempdir().unwrap();
        let data = seeded(&dir, false);
        let backend = fakeBackend { tokens: vec![], answer: Ok(json!({})), calls: RefCell::default(), rerankWith: None };
        let (message, _) = run(&data, &backend, "zzz qqq", "a");
        assert_eq!(message.status, "notFound");
        assert!(backend.calls.borrow().is_empty());
    }

    /// NOT_FOUND dari model disimpan sebagai notFound.
    #[test]
    fn modelNotFoundIsStoredAsNotFound() {
        let dir = tempfile::tempdir().unwrap();
        let data = seeded(&dir, true);
        let backend = fakeBackend { tokens: vec![], answer: Ok(json!({"content": "", "notFound": true})), calls: RefCell::default(), rerankWith: None };
        let (message, _) = run(&data, &backend, "quantized weights in MNIST?", "a");
        assert_eq!(message.status, "notFound");
        assert_eq!(*backend.calls.borrow(), ["embed", "answer passages=2"]);
    }

    /// Jawaban yang dibatalkan atau terputus menyimpan teks yang sudah diterima.
    #[test]
    fn cancelledAndBrokenStreamsKeepTheReceivedText() {
        let dir = tempfile::tempdir().unwrap();
        let data = seeded(&dir, true);
        let cancelled = fakeBackend { tokens: vec![("content", "Four")], answer: Err(rpcError("cancelled")), calls: RefCell::default(), rerankWith: None };
        let (message, _) = run(&data, &cancelled, "quantized weights?", "a");
        assert_eq!((message.status.as_str(), message.content.as_str(), message.errorKind), ("cancelled", "Four", None));

        let broken = fakeBackend { tokens: vec![("content", "Four bi")], answer: Err(rpcError("runtimeUnavailable")), calls: RefCell::default(), rerankWith: None };
        let (message, _) = run(&data, &broken, "quantized weights?", "b");
        assert_eq!((message.status.as_str(), message.content.as_str()), ("failed", "Four bi"));
        assert_eq!(message.errorKind.as_deref(), Some("runtimeUnavailable"));
        let history = withDb(&data, |conn| chatStore::historyBefore(conn, "n1", "b2").map_err(text)).unwrap();
        assert!(history.is_empty());
    }
}
