//! Command runtime dan model (ONB-04 sampai ONB-08, SET-01 sampai SET-05b).

use crate::clock::nowMillis;
use crate::db::runtimeSettings::{self as settingsStore, runtimeSettings};
use crate::modelCatalog::{bundledPrefixesFor, bundledTestedModelIds, classifyFit, modelFit};
use crate::runtimeProbe::{self, probeResult, probeStatus, runtimeModel};
use crate::runtimeUrl::normalizeRuntimeUrl;
use crate::commands::runtimeControlCommands::{managedTarget, spawnModelChange};
use crate::{appState, gpuProbe, ingest, lockOrRecover, withConnection};
use serde::Serialize;
use serde_json::{json, Value};

#[derive(Debug, Serialize)]
pub struct modelOption {
    #[serde(flatten)]
    pub model: runtimeModel,
    /// None jika VRAM tidak terbaca (SET-05b) atau untuk model embedding.
    pub fit: Option<modelFit>,
    pub tested: bool,
}

#[derive(Debug, Serialize)]
pub struct runtimeOverview {
    pub baseUrl: String,
    pub status: probeStatus,
    pub message: Option<String>,
    pub chatModels: Vec<modelOption>,
    pub embeddingModels: Vec<modelOption>,
    pub settings: runtimeSettings,
}

fn toText(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// Menggabungkan hasil probe dengan penanda model. Penanda hanya untuk chat model (SET-05).
pub fn buildOverview(
    result: probeResult,
    settings: runtimeSettings,
    vramBytes: Option<u64>,
    freeRamBytes: u64,
    tested: &[String],
) -> runtimeOverview {
    let mut chatModels = Vec::new();
    let mut embeddingModels = Vec::new();
    for model in result.models {
        let isTested = tested.contains(&model.key);
        if model.kind == "llm" {
            let fit = classifyFit(&model, vramBytes, freeRamBytes);
            chatModels.push(modelOption { model, fit, tested: isTested });
        } else {
            embeddingModels.push(modelOption { model, fit: None, tested: isTested });
        }
    }
    runtimeOverview {
        baseUrl: result.baseUrl,
        status: result.status,
        message: result.message,
        chatModels,
        embeddingModels,
        settings,
    }
}

/// Parameter `config.update` untuk sidecar (Architecture.md 5.2).
pub fn sidecarConfig(settings: &runtimeSettings) -> Option<Value> {
    let (baseUrl, chatModel, embeddingModel) =
        (settings.baseUrl.as_ref()?, settings.chatModel.as_ref()?, settings.embeddingModel.as_ref()?);
    Some(json!({
        "baseUrl": baseUrl,
        "chatModel": chatModel,
        "embeddingModel": embeddingModel,
        "contextWindow": settings.contextWindow,
        "embeddingPrefixes": bundledPrefixesFor(embeddingModel),
    }))
}

fn savedSettings(state: &appState) -> runtimeSettings {
    let data = lockOrRecover(&state.data);
    data.as_ref()
        .and_then(|opened| settingsStore::getRuntimeSettings(&opened.connection).ok())
        .unwrap_or(runtimeSettings {
            baseUrl: None,
            chatModel: None,
            embeddingModel: None,
            contextWindow: settingsStore::defaultContextWindow,
        })
}

fn overviewFor(state: &appState, result: probeResult) -> runtimeOverview {
    let settings = savedSettings(state);
    // Slot aiGate mengikuti `parallel` instance chat model yang sedang dimuat (JOB-03).
    if result.status == probeStatus::connected {
        let parallel = result
            .models
            .iter()
            .find(|model| Some(&model.key) == settings.chatModel.as_ref())
            .and_then(|model| model.loadedParallel)
            .unwrap_or(1);
        state.gate.setSlots(parallel as usize);
    }
    buildOverview(result, settings, state.vramBytes, gpuProbe::freeRam(), &bundledTestedModelIds())
}

/// Mendeteksi LM Studio dengan urutan ONB-06a.
#[tauri::command]
pub async fn detectRuntime(state: tauri::State<'_, appState>) -> Result<runtimeOverview, String> {
    let saved = savedSettings(&state).baseUrl;
    let candidates = runtimeProbe::candidateUrls(saved.as_deref(), runtimeProbe::lmStudioConfigPath().as_deref());
    let result = runtimeProbe::detect(&candidates, |url| async move { runtimeProbe::probe(&url).await }).await;
    Ok(overviewFor(&state, result))
}

/// Memeriksa URL yang diketik pengguna (Test connection dan Retry).
#[tauri::command]
pub async fn probeRuntimeUrl(state: tauri::State<'_, appState>, url: String) -> Result<runtimeOverview, String> {
    let baseUrl = normalizeRuntimeUrl(&url).map_err(toText)?;
    Ok(overviewFor(&state, runtimeProbe::probe(&baseUrl).await))
}

/// Menyimpan pengaturan runtime, lalu mengirim `config.update` ke sidecar. Jika embedding model
/// berganti, re-index semua sumber dijadwalkan dalam transaksi yang sama (SET-03).
/// Jika kendali otomatis aktif, model lama dilepas dan model baru dimuat di latar (Milestone 6A).
#[tauri::command]
pub async fn saveRuntimeSettings(
    app: tauri::AppHandle,
    state: tauri::State<'_, appState>,
    settings: runtimeSettings,
    completeOnboarding: bool,
) -> Result<runtimeSettings, String> {
    let (saved, previousTarget, nextTarget) = withConnection(&state, |conn, _| {
        let now = nowMillis();
        let enabled = settingsStore::getAutoManageRuntime(conn).map_err(toText)?;
        let tx = conn.transaction().map_err(toText)?;
        let previousSettings = settingsStore::getRuntimeSettings(&tx).map_err(toText)?;
        let previous = previousSettings.embeddingModel.clone();
        let saved = settingsStore::saveRuntimeSettings(&tx, &settings, now).map_err(toText)?;
        if completeOnboarding {
            settingsStore::markOnboardingCompleted(&tx, now).map_err(toText)?;
        }
        if previous.is_some() && previous != saved.embeddingModel {
            ingest::scheduleReindex(&tx, &mut || uuid::Uuid::now_v7().to_string(), now).map_err(toText)?;
        }
        tx.commit().map_err(toText)?;
        Ok((saved.clone(), managedTarget(&previousSettings, enabled), managedTarget(&saved, enabled)))
    })?;
    spawnModelChange(app, previousTarget, nextTarget);
    pushSidecarConfig(&state, &saved).await?;
    state.jobWake.notify_one();
    Ok(saved)
}

/// Onboarding selesai setelah langkah 3 dikerjakan atau dilewati (ONB-09).
#[tauri::command]
pub async fn completeOnboarding(state: tauri::State<'_, appState>) -> Result<(), String> {
    withConnection(&state, |conn, _| settingsStore::markOnboardingCompleted(conn, nowMillis()).map_err(toText))
}

pub async fn pushSidecarConfig(state: &appState, settings: &runtimeSettings) -> Result<(), String> {
    let Some(params) = sidecarConfig(settings) else { return Ok(()) };
    state
        .supervisor
        .configure(params)
        .await
        .map_err(|error| format!("settings were saved, but the sidecar could not be configured: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtimeProbe::parseModels;

    const fixture: &str = include_str!("../../tests/fixtures/lmStudioModels.json");

    fn connected() -> probeResult {
        probeResult {
            baseUrl: "http://127.0.0.1:505".into(),
            status: probeStatus::connected,
            message: None,
            models: parseModels(fixture).unwrap(),
        }
    }

    fn settings() -> runtimeSettings {
        runtimeSettings {
            baseUrl: Some("http://127.0.0.1:505".into()),
            chatModel: Some("google/gemma-4-e2b".into()),
            embeddingModel: Some("text-embedding-nomic-embed-text-v1.5".into()),
            contextWindow: 8192,
        }
    }

    #[test]
    fn splitsModelsByTypeAndMarksChatModels() {
        let tested = vec!["google/gemma-4-e2b".to_string()];
        let overview = buildOverview(connected(), settings(), Some(5920 * 1024 * 1024), 4_000_000_000, &tested);
        assert_eq!(overview.chatModels.len(), 3);
        assert_eq!(overview.embeddingModels.len(), 1);
        let gemma = overview.chatModels.iter().find(|option| option.model.key == "google/gemma-4-e2b").unwrap();
        assert_eq!((gemma.fit, gemma.tested), (Some(modelFit::fits), true));
        let llama = overview.chatModels.iter().find(|option| option.model.key == "meta-llama-3.1-8b-instruct").unwrap();
        assert_eq!((llama.fit, llama.tested), (Some(modelFit::tight), false));
        assert_eq!(overview.embeddingModels[0].fit, None);
    }

    #[test]
    fn hidesFitWhenVramIsUnknown() {
        let overview = buildOverview(connected(), settings(), None, 4_000_000_000, &[]);
        assert!(overview.chatModels.iter().all(|option| option.fit.is_none()));
    }

    #[test]
    fn serializesModelFieldsFlat() {
        let overview = buildOverview(connected(), settings(), None, 0, &[]);
        let value = serde_json::to_value(&overview).unwrap();
        assert_eq!(value["status"], "connected");
        assert_eq!(value["chatModels"][0]["key"], "qwen2.5-coder-1.5b-instruct");
        assert!(value["chatModels"][0]["fit"].is_null());
    }

    #[test]
    fn sidecarConfigCarriesPrefixesOnlyWhenComplete() {
        let config = sidecarConfig(&settings()).unwrap();
        assert_eq!(config["embeddingPrefixes"]["query"], "search_query: ");
        assert_eq!(config["contextWindow"], 8192);
        assert!(sidecarConfig(&runtimeSettings { chatModel: None, ..settings() }).is_none());
    }
}
