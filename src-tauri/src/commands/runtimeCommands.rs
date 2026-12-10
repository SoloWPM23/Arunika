//! Command Tauri untuk deteksi LM Studio, daftar model, dan pengaturan runtime.
use crate::clock::nowMillis;
use crate::db::runtimeSettings::{self as settingsStore, runtimeSettings};
use crate::modelCatalog::{bundledPrefixesFor, bundledTestedModelIds, classifyFit, modelFit};
use crate::runtimeProbe::{self, probeResult, probeStatus, runtimeModel};
use crate::runtimeUrl::normalizeRuntimeUrl;
use crate::commands::runtimeControlCommands::{managedTarget, spawnModelChange};
use crate::{appState, gpuProbe, ingest, lockOrRecover, withConnection};
use serde::Serialize;
use serde_json::{json, Value};

/// Model beserta kecocokan memori dan penanda model teruji.
#[derive(Debug, Serialize)]
pub struct modelOption {
    #[serde(flatten)]
    pub model: runtimeModel,
    pub fit: Option<modelFit>,
    pub tested: bool,
}

/// Hasil deteksi runtime beserta daftar model dan pengaturan tersimpan.
#[derive(Debug, Serialize)]
pub struct runtimeOverview {
    pub baseUrl: String,
    pub status: probeStatus,
    pub message: Option<String>,
    pub chatModels: Vec<modelOption>,
    pub embeddingModels: Vec<modelOption>,
    pub settings: runtimeSettings,
}

/// Mengubah error menjadi teks.
fn toText(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// Menggabungkan hasil probe dengan penanda kecocokan dan model teruji.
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

/// Menyusun parameter config.update sidecar, atau None jika pengaturan belum lengkap.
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

/// Membaca pengaturan runtime tersimpan, atau bawaan jika belum ada.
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

/// Menyusun overview dan menyesuaikan slot gerbang dengan parallel chat model.
fn overviewFor(state: &appState, result: probeResult) -> runtimeOverview {
    let settings = savedSettings(state);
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

/// Mendeteksi LM Studio dari URL tersimpan, config LM Studio, dan port bawaan.
#[tauri::command]
pub async fn detectRuntime(state: tauri::State<'_, appState>) -> Result<runtimeOverview, String> {
    let saved = savedSettings(&state).baseUrl;
    let candidates = runtimeProbe::candidateUrls(saved.as_deref(), runtimeProbe::lmStudioConfigPath().as_deref());
    let result = runtimeProbe::detect(&candidates, |url| async move { runtimeProbe::probe(&url).await }).await;
    Ok(overviewFor(&state, result))
}

/// Memeriksa URL runtime yang diketik pengguna.
#[tauri::command]
pub async fn probeRuntimeUrl(state: tauri::State<'_, appState>, url: String) -> Result<runtimeOverview, String> {
    let baseUrl = normalizeRuntimeUrl(&url).map_err(toText)?;
    Ok(overviewFor(&state, runtimeProbe::probe(&baseUrl).await))
}

/// Menyimpan pengaturan runtime, menjadwalkan re-index jika embedding model berganti, lalu mengonfigurasi sidecar.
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

/// Menandai onboarding selesai.
#[tauri::command]
pub async fn completeOnboarding(state: tauri::State<'_, appState>) -> Result<(), String> {
    withConnection(&state, |conn, _| settingsStore::markOnboardingCompleted(conn, nowMillis()).map_err(toText))
}

/// Mengirim pengaturan runtime ke sidecar lewat config.update.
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

    /// Respons daftar model LM Studio untuk tes.
    const fixture: &str = include_str!("../../tests/fixtures/lmStudioModels.json");

    /// Hasil probe tersambung dari fixture.
    fn connected() -> probeResult {
        probeResult {
            baseUrl: "http://127.0.0.1:505".into(),
            status: probeStatus::connected,
            message: None,
            models: parseModels(fixture).unwrap(),
        }
    }

    /// Pengaturan runtime contoh.
    fn settings() -> runtimeSettings {
        runtimeSettings {
            baseUrl: Some("http://127.0.0.1:505".into()),
            chatModel: Some("google/gemma-4-e2b".into()),
            embeddingModel: Some("text-embedding-nomic-embed-text-v1.5".into()),
            contextWindow: 8192,
        }
    }

    /// Model dipisah per jenis dan hanya chat model yang diberi penanda.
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

    /// Kecocokan memori disembunyikan jika VRAM tidak diketahui.
    #[test]
    fn hidesFitWhenVramIsUnknown() {
        let overview = buildOverview(connected(), settings(), None, 4_000_000_000, &[]);
        assert!(overview.chatModels.iter().all(|option| option.fit.is_none()));
    }

    /// Field model diserialisasi rata.
    #[test]
    fn serializesModelFieldsFlat() {
        let overview = buildOverview(connected(), settings(), None, 0, &[]);
        let value = serde_json::to_value(&overview).unwrap();
        assert_eq!(value["status"], "connected");
        assert_eq!(value["chatModels"][0]["key"], "qwen2.5-coder-1.5b-instruct");
        assert!(value["chatModels"][0]["fit"].is_null());
    }

    /// Konfigurasi sidecar membawa prefiks dan hanya dibuat jika pengaturan lengkap.
    #[test]
    fn sidecarConfigCarriesPrefixesOnlyWhenComplete() {
        let config = sidecarConfig(&settings()).unwrap();
        assert_eq!(config["embeddingPrefixes"]["query"], "search_query: ");
        assert_eq!(config["contextWindow"], 8192);
        assert!(sidecarConfig(&runtimeSettings { chatModel: None, ..settings() }).is_none());
    }
}
