//! Job Studio: mengumpulkan guide dan passage sumber terpilih, membuat output, lalu menyimpannya.
use crate::aiGate::aiGate;
use crate::chat::{cancelSlot, cleanCitations};
use crate::db::chatRepository::newCitation;
use crate::db::jobRepository::{self, job};
use crate::db::runtimeSettings::{getRerankEnabled, getRuntimeSettings};
use crate::db::studioRepository::{self as outputs, studioResult};
use crate::db::vectorTable::vectorTableDimension;
use crate::ingest::{dataSlot, stepError, stepResult};
use crate::lockOrRecover;
use crate::logging::appEvent;
use crate::promptBudget::estimateTokens;
use crate::retrieval::{rerankOrder, retrieveScoped, retrievalScope, retrievedPassage};
use serde_json::{json, Value};
use std::future::Future;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

/// Jumlah passage per topik pencarian.
pub const passagesPerQuery: usize = 3;
/// Jumlah kandidat per topik yang dinilai ulang reranker sebelum diambil passage teratas.
pub const studioRerankCandidates: usize = 8;
/// Bagian context window yang boleh dipakai prompt Studio.
pub const studioPromptShare: f64 = 0.6;
/// Perkiraan token instruksi template dan format pesan.
pub const studioOverheadTokens: usize = 600;

/// Operasi sidecar yang dibutuhkan job Studio.
pub trait studioBackend: Send + Sync {
    /// Membuat embedding topik pencarian.
    fn embedQuery(&self, text: &str) -> impl Future<Output = Result<Vec<f32>, stepError>> + Send;
    /// Menjalankan studio.generate yang bisa dibatalkan.
    fn generateStudio(&self, params: Value, slot: &cancelSlot) -> impl Future<Output = Result<Value, stepError>> + Send;
    /// Menilai ulang passage kandidat terhadap topik pencarian.
    fn rerank(&self, question: &str, passages: &[&str]) -> impl Future<Output = Result<Vec<f64>, stepError>> + Send;
}

/// Output yang sedang dibuat beserta penanda pembatalannya.
static activeGeneration: Mutex<Option<(String, Arc<cancelSlot>)>> = Mutex::new(None);

/// Membatalkan pembuatan output jika output itu sedang dibuat.
pub async fn cancelActive(outputId: &str) {
    let slot = lockOrRecover(&activeGeneration).as_ref().filter(|(id, _)| id == outputId).map(|(_, slot)| slot.clone());
    if let Some(slot) = slot {
        slot.cancel().await;
    }
}

/// Menjalankan pekerjaan dengan koneksi database yang terbuka.
fn withData<T>(data: &dataSlot, work: impl FnOnce(&mut rusqlite::Connection) -> Result<T, stepError>) -> Result<T, stepError> {
    let mut guard = data.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let opened = guard.as_mut().ok_or_else(|| stepError::new("internal", "data folder is not configured"))?;
    work(&mut opened.connection)
}

/// Membatalkan pembuatan output yang sedang berjalan, apa pun output-nya.
pub async fn cancelCurrent() {
    let slot = lockOrRecover(&activeGeneration).as_ref().map(|(_, slot)| slot.clone());
    if let Some(slot) = slot {
        slot.cancel().await;
    }
}

/// Menyusun topik pencarian: fokus, topik guide, lalu judul sumber tanpa guide.
pub fn searchQueries(focus: &str, sources: &outputs::studioSources) -> Vec<String> {
    let mut queries: Vec<String> = Vec::new();
    let mut add = |text: &str| {
        let text = text.trim();
        if !text.is_empty() && !queries.iter().any(|existing| existing.eq_ignore_ascii_case(text)) {
            queries.push(text.to_string());
        }
    };
    add(focus);
    for (_, _, _, topics) in &sources.guides {
        topics.iter().for_each(|topic| add(topic));
    }
    for (_, title) in &sources.withoutGuide {
        add(title);
    }
    queries
}

/// Menghitung jumlah guide lalu passage yang muat di prompt Studio.
pub fn fitStudioPrompt(contextWindow: u32, guides: &[&str], passages: &[&str]) -> (usize, usize) {
    let limit = (f64::from(contextWindow) * studioPromptShare) as usize;
    let mut used = studioOverheadTokens;
    let mut fit = (0, 0);
    for guide in guides {
        let cost = estimateTokens(guide) + 8;
        if used + cost > limit {
            break;
        }
        used += cost;
        fit.0 += 1;
    }
    for passage in passages {
        let cost = estimateTokens(passage) + 8;
        if used + cost > limit {
            break;
        }
        used += cost;
        fit.1 += 1;
    }
    fit
}

/// Judul cadangan jika model tidak memberi judul.
fn fallbackTitle(kind: &str, subtype: Option<&str>) -> &'static str {
    match (kind, subtype) {
        ("report", Some("studyGuide")) => "Study guide",
        ("report", Some("briefingDoc")) => "Briefing doc",
        ("report", _) => "Report",
        ("flashcards", _) => "Flashcards",
        ("quiz", _) => "Quiz",
        _ => "Mind Map",
    }
}

/// Membersihkan isi Flashcards atau Quiz: membuang penanda sitasi di teks dan nomor sitasi di luar jangkauan.
pub fn practiceContent(raw: &Value, passageCount: usize) -> Result<(Value, Vec<i64>), stepError> {
    let invalid = |detail: &str| stepError::new("invalidStructuredOutput", format!("the model returned {detail}"));
    let mut content = raw.clone();
    let list = if content.get("cards").is_some() { "cards" } else { "questions" };
    let items = content.get_mut(list).and_then(Value::as_array_mut).filter(|items| !items.is_empty()).ok_or_else(|| invalid("no items"))?;
    let mut numbers: Vec<i64> = Vec::new();
    for item in items.iter_mut() {
        let item = item.as_object_mut().ok_or_else(|| invalid("an item that is not an object"))?;
        for key in ["question", "answer", "prompt", "explanation"] {
            if let Some(Value::String(text)) = item.get_mut(key) {
                *text = cleanCitations(text, 0).0;
                if text.is_empty() {
                    return Err(invalid("an item with empty text"));
                }
            }
        }
        if let Some(options) = item.get_mut("options") {
            let options = options.as_array_mut().filter(|options| options.len() == 4).ok_or_else(|| invalid("a question without 4 options"))?;
            for option in options.iter_mut() {
                if let Value::String(text) = option {
                    *text = cleanCitations(text, 0).0;
                    if text.is_empty() {
                        return Err(invalid("an empty option"));
                    }
                }
            }
            if !item.get("correctIndex").and_then(Value::as_u64).is_some_and(|index| index < 4) {
                return Err(invalid("a question without a valid answer"));
            }
        }
        let mut cited: Vec<i64> = item
            .get("citations")
            .and_then(Value::as_array)
            .map(|list| list.iter().filter_map(Value::as_i64).filter(|n| *n >= 1 && *n as usize <= passageCount).collect())
            .unwrap_or_default();
        cited.sort_unstable();
        cited.dedup();
        numbers.extend(&cited);
        item.insert("citations".into(), json!(cited));
    }
    numbers.sort_unstable();
    numbers.dedup();
    Ok((content, numbers))
}

/// Membersihkan pohon Mind Map: label tanpa penanda sitasi dan tidak kosong, kedalaman maksimal 3 level.
pub fn mindMapContent(raw: &Value) -> Result<Value, stepError> {
    /// Membersihkan satu node beserta anaknya; anak di bawah level ketiga dibuang.
    fn clean(node: &Value, level: usize) -> Result<Value, stepError> {
        let invalid = |detail: &str| stepError::new("invalidStructuredOutput", format!("the model returned {detail}"));
        let label = cleanCitations(node.get("label").and_then(Value::as_str).unwrap_or_default(), 0).0;
        if label.is_empty() {
            return Err(invalid("a mind map node without a label"));
        }
        let children = match node.get("children").and_then(Value::as_array) {
            Some(children) if level < 3 => children.iter().map(|child| clean(child, level + 1)).collect::<Result<Vec<_>, _>>()?,
            _ => Vec::new(),
        };
        if level == 1 && children.is_empty() {
            return Err(invalid("a mind map without topics"));
        }
        Ok(json!({"label": label, "children": children}))
    }
    Ok(json!({"root": clean(raw.get("root").unwrap_or(&Value::Null), 1)?}))
}

/// Menjalankan job Studio dari pengumpulan passage sampai hasil tersimpan.
pub async fn runStudioJob<B: studioBackend>(
    data: &dataSlot,
    gate: &Arc<aiGate>,
    backend: &B,
    job: &job,
    now: &(dyn Fn() -> i64 + Sync),
) -> Result<stepResult, stepError> {
    let outputId = job.studioOutputId.clone().ok_or_else(|| stepError::new("internal", "job has no Studio output"))?;
    let Some((notebookId, kind, subtype, options)) = withData(data, |conn| Ok(outputs::jobInput(conn, &outputId)?))? else {
        return Ok(stepResult::sourceGone);
    };
    let Some((sources, settings, hasVectors, rerank)) = withData(data, |conn| {
        if !outputs::setStatus(conn, &outputId, "running", None)? {
            return Ok(None);
        }
        jobRepository::saveStep(conn, &job.id, &json!({}), 0.1, "gathering")?;
        let rerank = getRerankEnabled(conn)?;
        Ok(Some((outputs::selectedSources(conn, &notebookId)?, getRuntimeSettings(conn)?, vectorTableDimension(conn)?.is_some(), rerank)))
    })?
    else {
        return Ok(stepResult::sourceGone);
    };
    if sources.guides.is_empty() && sources.withoutGuide.is_empty() {
        return Err(stepError::new("noUsableSources", "select at least one source that has finished processing"));
    }

    let mut passages: Vec<retrievedPassage> = Vec::new();
    for query in searchQueries(&options.focus, &sources) {
        let vector = if hasVectors {
            let _permit = gate.acquireJob().await;
            Some(backend.embedQuery(&query).await?)
        } else {
            None
        };
        let limit = if rerank { studioRerankCandidates } else { passagesPerQuery };
        let mut found = withData(data, |conn| Ok(retrieveScoped(conn, &notebookId, &query, vector.as_deref(), retrievalScope::studio, limit)?))?;
        if rerank && found.passages.len() > 1 {
            let texts: Vec<&str> = found.passages.iter().map(|p| p.text.as_str()).collect();
            let scores = match backend.rerank(&query, &texts).await {
                Ok(scores) => Some(scores),
                Err(error) => {
                    appEvent(&format!("rerank failed, keeping the hybrid order: {}", error.message));
                    None
                }
            };
            found.passages = rerankOrder(std::mem::take(&mut found.passages), scores, passagesPerQuery);
        }
        for passage in found.passages {
            if !passages.iter().any(|existing| existing.chunkId == passage.chunkId) {
                passages.push(passage);
            }
        }
    }
    let guideTexts: Vec<String> =
        sources.guides.iter().map(|(_, title, summary, topics)| format!("{title}\n{summary}\n{}", topics.join(", "))).collect();
    let (guideCount, passageCount) = fitStudioPrompt(
        settings.contextWindow,
        &guideTexts.iter().map(String::as_str).collect::<Vec<_>>(),
        &passages.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(),
    );
    passages.truncate(passageCount);
    if passages.is_empty() {
        return Err(stepError::new("noUsableSources", "the selected sources have no searchable passages yet"));
    }
    let params = json!({
        "type": kind,
        "subtype": subtype,
        "options": options,
        "guides": sources.guides.iter().take(guideCount).map(|(_, title, summary, topics)| json!({"sourceTitle": title, "summary": summary, "topics": topics})).collect::<Vec<_>>(),
        "passages": passages.iter().enumerate().map(|(index, p)| json!({"n": index + 1, "text": p.text, "sourceTitle": p.sourceTitle})).collect::<Vec<_>>(),
        "outputLanguage": options.language,
    });

    if !withData(data, |conn| {
        jobRepository::saveStep(conn, &job.id, &json!({}), 0.3, "writing")?;
        Ok(outputs::jobInput(conn, &outputId)?.is_some())
    })? {
        return Ok(stepResult::sourceGone);
    }
    let slot = Arc::new(cancelSlot::default());
    *lockOrRecover(&activeGeneration) = Some((outputId.clone(), slot.clone()));
    let generated = {
        let _permit = gate.acquireJob().await;
        backend.generateStudio(params, &slot).await
    };
    *lockOrRecover(&activeGeneration) = None;
    let generated = match generated {
        Err(_) if slot.cancelled.load(Ordering::SeqCst) => return Ok(stepResult::sourceGone),
        other => other?,
    };

    if let Some(attempts) = generated.get("attempts").and_then(Value::as_u64) {
        appEvent(&format!("studio {kind} {outputId} valid on attempt {attempts}"));
    }
    let (content, contentJson, numbers) = match generated.get("contentJson") {
        Some(raw) if kind == "mindMap" => (String::new(), Some(mindMapContent(raw)?), Vec::new()),
        Some(raw) => {
            let (json, numbers) = practiceContent(raw, passages.len())?;
            (String::new(), Some(json), numbers)
        }
        None => {
            let (content, numbers) = cleanCitations(generated["contentMarkdown"].as_str().unwrap_or_default(), passages.len());
            (content, None, numbers)
        }
    };
    let citations: Vec<newCitation> = numbers
        .iter()
        .map(|number| {
            let passage = &passages[*number as usize - 1];
            newCitation { number: *number, chunkId: passage.chunkId, sourceTitle: passage.sourceTitle.clone(), excerpt: passage.text.clone() }
        })
        .collect();
    let mut sourceIds: Vec<String> = sources.guides.iter().take(guideCount).map(|(id, ..)| id.clone()).collect();
    for passage in &passages {
        if !sourceIds.contains(&passage.sourceId) {
            sourceIds.push(passage.sourceId.clone());
        }
    }
    let title = generated["title"].as_str().map(str::trim).filter(|title| !title.is_empty()).unwrap_or(fallbackTitle(&kind, subtype.as_deref()));
    let result = studioResult {
        title,
        contentMarkdown: contentJson.is_none().then_some(content.as_str()),
        contentJson: contentJson.as_ref(),
        citations: &citations,
        sourceIds: &sourceIds,
        modelId: settings.chatModel.as_deref(),
    };
    withData(data, |conn| {
        let tx = conn.transaction()?;
        outputs::saveResult(&tx, &outputId, &result, now())?;
        tx.commit()?;
        Ok(())
    })?;
    Ok(stepResult::done)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::runtimeSettings::{runtimeSettings, saveRuntimeSettings};
    use crate::db::studioRepository::{createOutput, getDetail, studioOptions};
    use crate::storage::openDataDir;
    use std::sync::Mutex as StdMutex;

    /// Backend tiruan yang mencatat parameter studio.generate dan mengembalikan laporan tetap.
    #[derive(Default)]
    struct fakeStudio {
        params: StdMutex<Option<Value>>,
        cancelOnGenerate: bool,
        reranked: StdMutex<Vec<String>>,
        failRerank: bool,
    }

    impl studioBackend for fakeStudio {
        /// Mengembalikan vektor tiruan.
        async fn embedQuery(&self, _text: &str) -> Result<Vec<f32>, stepError> {
            Ok(vec![1.0, 0.0])
        }

        /// Mencatat parameter lalu mengembalikan laporan tetap, atau membatalkan diri jika cancelOnGenerate aktif.
        async fn generateStudio(&self, params: Value, slot: &cancelSlot) -> Result<Value, stepError> {
            *self.params.lock().unwrap() = Some(params);
            if self.cancelOnGenerate {
                slot.cancelled.store(true, Ordering::SeqCst);
                return Err(stepError::new("cancelled", "request cancelled"));
            }
            Ok(json!({"title": "Memory budgets", "contentMarkdown": "## Summary\nQ4 needs 8 GB [1]. Unknown [9]."}))
        }

        /// Mencatat topik lalu memberi skor tertinggi ke passage terakhir, atau gagal jika failRerank aktif.
        async fn rerank(&self, question: &str, passages: &[&str]) -> Result<Vec<f64>, stepError> {
            self.reranked.lock().unwrap().push(question.to_string());
            if self.failRerank {
                return Err(stepError::new("rerankerUnavailable", "the reranker model is not installed"));
            }
            Ok((0..passages.len()).map(|index| index as f64).collect())
        }
    }

    /// Membuat folder data dengan sumber ready dan summarizing beserta pengaturan runtime.
    fn setup(dir: &tempfile::TempDir) -> dataSlot {
        let opened = openDataDir(dir.path()).unwrap();
        opened
            .connection
            .execute_batch(
                "INSERT INTO notebooks (id, title, createdAt, updatedAt) VALUES ('n1', 'One', 0, 0);
                 INSERT INTO sources (id, notebookId, kind, title, storedFileName, byteSize, contentHash, status, isSelected,
                                      guideSummary, guideTopics, createdAt, updatedAt) VALUES
                   ('s1', 'n1', 'pdf', 'Alpha', 's1.pdf', 1, 'h1', 'ready', 1, 'About quantization.', '[\"quantization\"]', 1, 0),
                   ('s2', 'n1', 'txt', 'Beta notes', 's2.txt', 1, 'h2', 'summarizing', 1, NULL, NULL, 2, 0);
                 INSERT INTO chunks (id, sourceId, notebookId, ordinal, text, charStart, charEnd, tokenCount) VALUES
                   (1, 's1', 'n1', 0, 'Quantization keeps weights small', 0, 10, 5),
                   (2, 's2', 'n1', 0, 'Beta notes mention the KV cache', 0, 10, 5);",
            )
            .unwrap();
        saveRuntimeSettings(
            &opened.connection,
            &runtimeSettings { baseUrl: None, chatModel: Some("gemma".into()), embeddingModel: Some("nomic".into()), contextWindow: 8192 },
            1,
        )
        .unwrap();
        StdMutex::new(Some(opened))
    }

    /// Pilihan Report contoh.
    fn report() -> studioOptions {
        studioOptions { template: Some("briefingDoc".into()), focus: "KV cache".into(), customPrompt: String::new(), language: "id".into(), count: None, difficulty: None }
    }

    /// Membuat output Report, mengambil job-nya, lalu menjalankan job Studio.
    async fn run(data: &dataSlot, backend: &fakeStudio) -> Result<stepResult, stepError> {
        let job = withData(data, |conn| {
            createOutput(conn, "o1", "j1", "n1", "report", &report(), 5)?;
            Ok(jobRepository::claimNext(conn, 6)?.unwrap())
        })
        .unwrap();
        runStudioJob(data, &aiGate::new(1), backend, &job, &|| 10).await
    }

    /// Topik dimulai dari fokus, lalu topik guide, lalu sumber tanpa guide.
    #[test]
    fn queriesStartWithFocusThenTopicsThenSourcesWithoutGuide() {
        let sources = outputs::studioSources {
            guides: vec![("s1".into(), "Alpha".into(), "x".into(), vec!["Quantization".into(), "KV cache".into()])],
            withoutGuide: vec![("s2".into(), "Beta".into())],
        };
        assert_eq!(searchQueries(" kv cache ", &sources), ["kv cache", "Quantization", "Beta"]);
    }

    /// Prompt mendahulukan guide dan tetap di bawah 60% context window.
    #[test]
    fn promptKeepsGuidesFirstAndStaysWithinSixtyPercent() {
        let guide = "g".repeat(3000);
        let passage = "p".repeat(3000);
        let (guide, passage) = (guide.as_str(), passage.as_str());
        assert_eq!(fitStudioPrompt(8192, &[guide; 2], &[passage; 6]), (2, 2));
        assert_eq!(fitStudioPrompt(2048, &[guide; 2], &[passage; 6]), (0, 0));
    }

    /// Report memakai guide dan sumber yang masih summarizing.
    #[tokio::test]
    async fn reportUsesGuidesAndSourcesStillSummarizing() {
        let dir = tempfile::tempdir().unwrap();
        let data = setup(&dir);
        let backend = fakeStudio::default();
        assert_eq!(run(&data, &backend).await.unwrap(), stepResult::done);
        let params = backend.params.lock().unwrap().clone().unwrap();
        assert_eq!(params["guides"][0]["sourceTitle"], "Alpha");
        assert_eq!(params["outputLanguage"], "id");
        let texts: Vec<&str> = params["passages"].as_array().unwrap().iter().map(|p| p["text"].as_str().unwrap()).collect();
        assert!(texts.contains(&"Beta notes mention the KV cache"), "summarizing sources are found through retrieval (STD-04)");
        let detail = withData(&data, |conn| Ok(getDetail(conn, "o1")?.unwrap())).unwrap();
        assert_eq!((detail.summary.status.as_str(), detail.summary.title.as_str()), ("ready", "Memory budgets"));
        assert_eq!(detail.contentMarkdown.as_deref(), Some("## Summary\nQ4 needs 8 GB [1]. Unknown."));
        assert_eq!((detail.citations.len(), detail.summary.sourceCount, detail.summary.modelId.as_deref()), (1, 2, Some("gemma")));
    }

    /// Reranker membalik urutan passage topik, dan kegagalannya tetap menyelesaikan job dengan urutan hybrid.
    #[tokio::test]
    async fn rerankerOrdersTopicPassagesAndFailureKeepsTheHybridOrder() {
        let mut orders = Vec::new();
        for failRerank in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let data = setup(&dir);
            withData(&data, |conn| {
                conn.execute_batch(
                    "INSERT INTO chunks (id, sourceId, notebookId, ordinal, text, charStart, charEnd, tokenCount)
                     VALUES (3, 's1', 'n1', 1, 'The KV cache grows with context length', 10, 20, 6);",
                )?;
                Ok(())
            })
            .unwrap();
            let backend = fakeStudio { failRerank, ..Default::default() };
            assert_eq!(run(&data, &backend).await.unwrap(), stepResult::done);
            assert_eq!(backend.reranked.lock().unwrap()[0], "KV cache");
            let params = backend.params.lock().unwrap().clone().unwrap();
            orders.push([0, 1].map(|index| params["passages"][index]["text"].as_str().unwrap().to_string()));
        }
        assert_eq!(orders[0], [orders[1][1].clone(), orders[1][0].clone()]);
    }

    /// Isi Flashcards dan Quiz dibersihkan dari penanda sitasi, dan nomor di luar passage dibuang.
    #[test]
    fn practiceContentCleansTextAndCitations() {
        let raw = json!({"questions": [{"prompt": "What does [1] say?", "options": ["A [2]", "B", "C", "D"], "correctIndex": 1,
            "explanation": "Because [3].", "citations": [3, 9, 0, 3]}]});
        let (content, numbers) = practiceContent(&raw, 3).unwrap();
        let question = &content["questions"][0];
        assert_eq!((question["prompt"].as_str(), question["options"][0].as_str()), (Some("What does say?"), Some("A")));
        assert_eq!((question["citations"].clone(), numbers), (json!([3]), vec![3]));
        assert!(practiceContent(&json!({"questions": [{"options": ["A"], "correctIndex": 0}]}), 3).is_err());
        assert!(practiceContent(&json!({"cards": []}), 3).is_err());
        let onlyMarker = json!({"questions": [{"prompt": "P", "options": ["[2]", "B", "C", "D"], "correctIndex": 1, "explanation": "E", "citations": []}]});
        assert!(practiceContent(&onlyMarker, 3).is_err(), "an option made only of a citation marker is rejected");
    }

    /// Pohon Mind Map dibersihkan, dipotong di level ketiga, dan ditolak jika labelnya kosong.
    #[test]
    fn mindMapContentCleansLabelsAndLimitsDepth() {
        let raw = json!({"root": {"label": "Local AI [1]", "children": [
            {"label": "Memory", "children": [{"label": "Q4 [2]", "children": [{"label": "Too deep", "children": []}]}]}
        ]}});
        let root = &mindMapContent(&raw).unwrap()["root"];
        assert_eq!((root["label"].as_str(), root["children"][0]["children"][0]["label"].as_str()), (Some("Local AI"), Some("Q4")));
        assert_eq!(root["children"][0]["children"][0]["children"], json!([]));
        assert!(mindMapContent(&json!({"root": {"label": "Root", "children": [{"label": "[3]"}]}})).is_err());
        assert!(mindMapContent(&json!({"root": {"label": "Root", "children": []}})).is_err());
    }

    /// Pembuatan yang dibatalkan menghentikan job tanpa menyimpan.
    #[tokio::test]
    async fn cancelledGenerationStopsTheJobWithoutSaving() {
        let dir = tempfile::tempdir().unwrap();
        let data = setup(&dir);
        let backend = fakeStudio { cancelOnGenerate: true, ..Default::default() };
        assert_eq!(run(&data, &backend).await.unwrap(), stepResult::sourceGone);
        let status = withData(&data, |conn| Ok(getDetail(conn, "o1")?.unwrap().summary.status)).unwrap();
        assert_eq!(status, "running", "nothing is saved; the cancel command deletes the output");
    }

    /// Tanpa sumber terpilih, job gagal dengan pesan yang jelas.
    #[tokio::test]
    async fn noSelectedSourcesIsAReadableFailure() {
        let dir = tempfile::tempdir().unwrap();
        let data = setup(&dir);
        withData(&data, |conn| Ok(conn.execute("UPDATE sources SET isSelected = 0", [])?)).unwrap();
        let error = run(&data, &fakeStudio::default()).await.unwrap_err();
        assert_eq!(error.kind, "noUsableSources");
    }
}
