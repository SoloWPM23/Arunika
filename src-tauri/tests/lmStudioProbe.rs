//! Tes integrasi terhadap LM Studio yang sedang berjalan. Jalankan dengan `cargo test -- --ignored`.

#![allow(non_snake_case)]

use arunikaLib::runtimeProbe::{candidateUrls, detect, lmStudioConfigPath, probe, probeStatus};

#[tokio::test]
#[ignore = "butuh server LM Studio yang menyala"]
async fn detectsRunningLmStudioFromItsConfig() {
    let candidates = candidateUrls(None, lmStudioConfigPath().as_deref());
    let result = detect(&candidates, |url| async move { probe(&url).await }).await;
    assert_eq!(result.status, probeStatus::connected, "{:?}", result.message);
    assert!(result.models.iter().any(|model| model.kind == "llm"));
    assert!(result.models.iter().any(|model| model.kind == "embedding"));
    println!("connected at {} with {} models", result.baseUrl, result.models.len());
}
