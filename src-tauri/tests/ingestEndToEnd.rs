//! Ingest ujung ke ujung dengan sidecar dan LM Studio sungguhan, sekaligus benchmark
//! NFR-PERF-02 (siap dicari) dan NFR-PERF-03 (source guide).
//! Jalankan: `cargo test --test ingestEndToEnd -- --ignored --nocapture`.
//! `ARUNIKA_BENCH_PDF` boleh menunjuk PDF 50 halaman untuk benchmark.

#![allow(non_snake_case, non_upper_case_globals)]

use arunikaLib::aiGate::aiGate;
use arunikaLib::db::jobRepository::{self, claimNext};
use arunikaLib::db::runtimeSettings::{runtimeSettings, saveRuntimeSettings};
use arunikaLib::db::sourceRepository::{getSource, insertSource, kindForExtension, newSource};
use arunikaLib::fileStore::copySourceFile;
use arunikaLib::jobWorker::{jobOutcome, processJob};
use arunikaLib::modelCatalog::bundledPrefixesFor;
use arunikaLib::sidecarClient::sidecarClient;
use arunikaLib::sidecarSupervisor::{sidecarSupervisor, supervisorTiming};
use arunikaLib::storage::openDataDir;
use serde_json::json;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

const embeddingModel: &str = "text-embedding-nomic-embed-text-v1.5";

fn repoRoot() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn now() -> i64 {
    arunikaLib::clock::nowMillis()
}

#[tokio::test]
#[ignore = "butuh LM Studio yang menyala dengan gemma-4-e2b dan nomic-embed-text-v1.5"]
async fn ingestsEvalFixturesWithRealSidecarAndLmStudio() {
    let baseUrl = std::env::var("ARUNIKA_LMSTUDIO_URL").unwrap_or_else(|_| "http://127.0.0.1:505".into());
    let dir = tempfile::tempdir().unwrap();
    let opened = openDataDir(dir.path()).unwrap();
    opened
        .connection
        .execute("INSERT INTO notebooks (id, title, outputLanguage, createdAt, updatedAt) VALUES ('n1', 'Eval', 'en', 0, 0)", [])
        .unwrap();
    saveRuntimeSettings(
        &opened.connection,
        &runtimeSettings {
            baseUrl: Some(baseUrl.clone()),
            chatModel: Some("google/gemma-4-e2b".into()),
            embeddingModel: Some(embeddingModel.into()),
            contextWindow: 8192,
        },
        now(),
    )
    .unwrap();

    let mut files: Vec<PathBuf> = std::fs::read_dir(repoRoot().join("eval").join("fixtures"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    files.sort();
    if let Ok(bench) = std::env::var("ARUNIKA_BENCH_PDF") {
        files.push(PathBuf::from(bench));
    }
    for (index, file) in files.iter().enumerate() {
        let id = format!("s{index}");
        let stored = copySourceFile(dir.path(), "n1", &id, file).unwrap();
        let kind = kindForExtension(file.extension().unwrap().to_str().unwrap()).unwrap();
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        insertSource(
            &opened.connection,
            &newSource {
                id: &id,
                notebookId: "n1",
                kind,
                title: &name,
                originalFileName: Some(&name),
                storedFileName: &stored.storedFileName,
                byteSize: stored.byteSize as i64,
                contentHash: &stored.contentHash,                originNoteId: None,
            },
            now(),
        )
        .unwrap();
        jobRepository::enqueue(&opened.connection, &format!("j{index}"), "ingestSource", Some("n1"), Some(&id), 10, index as i64)
            .unwrap();
    }
    let data = Mutex::new(Some(opened));

    let sidecarDir = repoRoot().join("sidecar");
    let supervisor = sidecarSupervisor::new(
        Arc::new(move || {
            let dir = sidecarDir.clone();
            Box::pin(async move {
                let python = dir.join(".venv").join("Scripts").join("python.exe");
                let (client, _notifications) = sidecarClient::spawn(&python, &["-m", "arunikaSidecar"], Some(&dir), None).await?;
                Ok(client)
            })
        }),
        supervisorTiming::default(),
    );
    supervisor
        .configure(json!({
            "baseUrl": baseUrl,
            "chatModel": "google/gemma-4-e2b",
            "embeddingModel": embeddingModel,
            "contextWindow": 8192,
            "embeddingPrefixes": bundledPrefixesFor(embeddingModel),
        }))
        .await
        .unwrap();
    let gate = aiGate::new(4);

    while let Some(job) = {
        let mut guard = data.lock().unwrap();
        claimNext(&guard.as_mut().unwrap().connection, now()).unwrap()
    } {
        let sourceId = job.sourceId.clone().unwrap();
        let started = Instant::now();
        let searchableAt = Mutex::new(None);
        let notify = |_: &jobRepository::job| {
            let guard = data.lock().unwrap();
            let status = getSource(&guard.as_ref().unwrap().connection, &sourceId).unwrap().unwrap().status;
            let mut searchable = searchableAt.lock().unwrap();
            if searchable.is_none() && (status == "summarizing" || status == "ready") {
                *searchable = Some(started.elapsed());
            }
        };
        let outcome = processJob(&data, &gate, &supervisor, job, &now, &notify).await;
        let total = started.elapsed();
        let guard = data.lock().unwrap();
        let source = getSource(&guard.as_ref().unwrap().connection, &sourceId).unwrap().unwrap();
        println!(
            "{:<60} pages={:<4} chunks={:<4} searchable={:>6.1}s guide={:>6.1}s status={}",
            source.title.chars().take(60).collect::<String>(),
            source.pageCount.map(|pages| pages.to_string()).unwrap_or_else(|| "-".into()),
            source.chunkCount,
            searchableAt.lock().unwrap().map(|time| time.as_secs_f64()).unwrap_or(f64::NAN),
            total.as_secs_f64(),
            source.status
        );
        assert_eq!(outcome, jobOutcome::succeeded, "{:?}", source.errorMessage);
        assert_eq!(source.status, "ready");
    }

    let guard = data.lock().unwrap();
    let conn = &guard.as_ref().unwrap().connection;
    let hits: i64 = conn.query_row("SELECT count(*) FROM chunksFts WHERE chunksFts MATCH 'smote'", [], |row| row.get(0)).unwrap();
    let vectors: i64 = conn.query_row("SELECT count(*) FROM chunkVectors", [], |row| row.get(0)).unwrap();
    let chunks: i64 = conn.query_row("SELECT count(*) FROM chunks", [], |row| row.get(0)).unwrap();
    println!("fts hits for 'smote': {hits}, vectors: {vectors}, chunks: {chunks}");
    assert!(hits > 0);
    assert_eq!(vectors, chunks);
    drop(guard);
    supervisor.shutdown().await;
}
