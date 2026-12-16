//! Tes integrasi klien sidecar terhadap proses sidecar sungguhan.
#![allow(non_snake_case)]

use arunikaLib::sidecarClient::{sidecarClient, sidecarError};
use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// Folder sidecar di repo.
fn sidecarDir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("sidecar")
}

/// Menjalankan harness sidecar untuk tes.
async fn spawnHarness() -> Arc<sidecarClient> {
    let dir = sidecarDir();
    let python = dir.join(".venv").join("Scripts").join("python.exe");
    let (client, _notifications) =
        sidecarClient::spawn(&python, &["tests/sidecarTestHarness.py"], Some(&dir), None)
            .await
            .expect("spawn sidecar");
    client
}

/// initialize dijawab lewat stdio.
#[tokio::test]
async fn initializeRoundTrip() {
    let client = spawnHarness().await;
    let result = client
        .request("initialize", json!({"protocolVersion": 1}))
        .await
        .expect("initialize");
    assert_eq!(result["protocolVersion"], 1);
    assert_eq!(result["sidecarVersion"], "1.0.0");
    client.shutdown().await.expect("shutdown");
}

/// Unicode dan payload besar utuh.
#[tokio::test]
async fn unicodeAndLargePayloadSurvive() {
    let client = spawnHarness().await;
    let text = "Kuantisasi é∑ ".repeat(150_000);
    let result = client
        .request("test.echo", json!({"text": text}))
        .await
        .expect("echo");
    assert_eq!(result["text"].as_str().unwrap(), text);
    client.shutdown().await.unwrap();
}

/// Print liar tidak merusak protokol.
#[tokio::test]
async fn strayPrintDoesNotBreakProtocol() {
    let client = spawnHarness().await;
    let result = client.request("test.noisy", json!({})).await.expect("noisy");
    assert_eq!(result, json!("ok"));
    client.shutdown().await.unwrap();
}

/// Method tidak dikenal mengembalikan error RPC.
#[tokio::test]
async fn unknownMethodReturnsRpcError() {
    let client = spawnHarness().await;
    let outcome = client.request("does.notExist", json!({})).await;
    assert!(matches!(outcome, Err(sidecarError::rpc { code: -32601, .. })));
    client.shutdown().await.unwrap();
}

/// Request yang menunggu gagal saat sidecar mati.
#[tokio::test]
async fn pendingRequestFailsWhenSidecarDies() {
    let client = spawnHarness().await;
    let waiting = {
        let client = client.clone();
        tokio::spawn(async move { client.request("test.sleep", json!({"seconds": 30})).await })
    };
    tokio::time::sleep(Duration::from_millis(500)).await;
    client.kill().await.unwrap();
    let outcome = tokio::time::timeout(Duration::from_secs(5), waiting)
        .await
        .expect("request must not hang after the sidecar dies")
        .unwrap();
    assert!(outcome.is_err());
}

/// stderr sidecar masuk ke file log.
#[tokio::test]
async fn stderrGoesToLogFile() {
    use arunikaLib::logging::{defaultMaxBytes, logFile};

    let logDir = tempfile::tempdir().unwrap();
    let logPath = logDir.path().join("sidecar.log");
    let log = Arc::new(logFile::open(&logPath, defaultMaxBytes).unwrap());
    let dir = sidecarDir();
    let python = dir.join(".venv").join("Scripts").join("python.exe");
    let (client, _notifications) =
        sidecarClient::spawn(&python, &["tests/sidecarTestHarness.py"], Some(&dir), Some(log))
            .await
            .expect("spawn sidecar");
    client.request("test.noisy", json!({})).await.expect("noisy");
    client.shutdown().await.unwrap();

    let mut found = false;
    for _ in 0..40 {
        if std::fs::read_to_string(&logPath).unwrap_or_default().contains("stray output from a library") {
            found = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(found, "sidecar stderr was not written to the log file");
}

/// config.update diterima lewat stdio.
#[tokio::test]
async fn configUpdateIsAcceptedOverStdio() {
    let client = spawnHarness().await;
    let result = client
        .request(
            "config.update",
            json!({
                "baseUrl": "http://127.0.0.1:505",
                "chatModel": "google/gemma-4-e2b",
                "embeddingModel": "text-embedding-nomic-embed-text-v1.5",
                "contextWindow": 8192,
                "embeddingPrefixes": {"document": "search_document: ", "query": "search_query: "}
            }),
        )
        .await
        .expect("config.update");
    assert_eq!(result, json!("ok"));
    let missing = client.request("config.update", json!({"baseUrl": "http://127.0.0.1:505"})).await;
    assert!(matches!(missing, Err(sidecarError::rpc { code: -32602, .. })));
    client.shutdown().await.unwrap();
}

/// Request streaming hanya menerima tokennya sendiri.
#[tokio::test]
async fn streamingRequestReceivesItsOwnTokens() {
    let client = spawnHarness().await;
    let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
    let result = client.requestStreaming("test.stream", json!({"count": 3}), sender, |_| {}).await.unwrap();
    assert_eq!(result, json!("done"));
    let mut deltas = Vec::new();
    while let Ok(token) = receiver.try_recv() {
        deltas.push(token["delta"].as_str().unwrap().to_string());
    }
    assert_eq!(deltas, ["0", "1", "2"]);
    client.shutdown().await.unwrap();
}

/// Request streaming bisa dibatalkan.
#[tokio::test]
async fn streamingRequestCanBeCancelled() {
    let client = spawnHarness().await;
    let (sender, _receiver) = tokio::sync::mpsc::unbounded_channel();
    let (idSender, idReceiver) = tokio::sync::oneshot::channel();
    let streaming = {
        let client = client.clone();
        tokio::spawn(async move {
            client
                .requestStreaming("test.stream", json!({"count": 1, "holdSeconds": 30}), sender, move |id| {
                    let _ = idSender.send(id);
                })
                .await
        })
    };
    let id = idReceiver.await.unwrap();
    client.cancel(id).await.unwrap();
    let error = tokio::time::timeout(std::time::Duration::from_secs(5), streaming).await.unwrap().unwrap().unwrap_err();
    assert!(matches!(error, sidecarError::rpc { ref kind, .. } if kind == "cancelled"), "{error:?}");
    client.shutdown().await.unwrap();
}
