//! Kendali otomatis LM Studio: splash saat dibuka, switch di Settings, pergantian model, dan pelepasan saat keluar.
use crate::clock::nowMillis;
use crate::db::runtimeSettings::{self as settingsStore, runtimeSettings};
use crate::runtimeControl::{self, controlAvailability};
use crate::runtimeLifecycle::{self, lmStudioIo, managedModels, startupIssue, startupProgress};
use crate::logging::appEvent;
use crate::{appState, lockOrRecover, withConnection};
use serde::Serialize;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

/// Lama minimum splash terlihat.
const minimumSplash: Duration = Duration::from_millis(800);
/// Lama pesan gagal tampil di splash.
const issueOnSplash: Duration = Duration::from_millis(2500);
/// Batas tunggu splash tampil sebelum dilewati.
const splashWaitLimit: Duration = Duration::from_secs(5);

/// Kunci agar load dan unload LM Studio berjalan berurutan.
static runtimeOperations: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Menunggu load atau unload LM Studio yang sedang berjalan selesai agar embedding tidak memicu muat model kedua.
pub(crate) async fn awaitRuntimeOperations() {
    drop(runtimeOperations.lock().await);
}

/// Progres startup, server yang dinyalakan Arunika, dan masalah terakhir.
pub(crate) struct controlState {
    pub(crate) progress: startupProgress,
    pub(crate) startedServer: bool,
    pub(crate) issue: Option<startupIssue>,
}

impl Default for controlState {
    /// State awal: sedang memeriksa.
    fn default() -> Self {
        Self { progress: startupProgress::checking(), startedServer: false, issue: None }
    }
}

/// Status kendali otomatis untuk Settings.
#[derive(Serialize)]
pub struct runtimeControlInfo {
    pub availability: controlAvailability,
    pub enabled: bool,
    pub issue: Option<startupIssue>,
}

/// Membaca pengaturan runtime dan status switch dari database.
fn readSettings(state: &appState) -> Option<(runtimeSettings, bool)> {
    let data = lockOrRecover(&state.data);
    let conn = &data.as_ref()?.connection;
    Some((settingsStore::getRuntimeSettings(conn).ok()?, settingsStore::getAutoManageRuntime(conn).ok()?))
}

/// Menentukan ketersediaan kendali otomatis dari URL dan lms CLI.
fn availabilityFor(settings: Option<&runtimeSettings>) -> controlAvailability {
    let baseUrl = settings.and_then(|settings| settings.baseUrl.clone());
    runtimeControl::availability(baseUrl.as_deref(), runtimeControl::lmsPath().as_deref())
}

/// Model yang dikelola, jika switch aktif, pengaturan lengkap, dan kendali tersedia.
pub(crate) fn managedTarget(settings: &runtimeSettings, enabled: bool) -> Option<managedModels> {
    if !enabled || availabilityFor(Some(settings)) != controlAvailability::available {
        return None;
    }
    Some(managedModels {
        baseUrl: settings.baseUrl.clone()?,
        chatModel: settings.chatModel.clone()?,
        embeddingModel: settings.embeddingModel.clone()?,
        contextWindow: settings.contextWindow,
    })
}

/// Model yang dikelola menurut pengaturan tersimpan.
fn currentTarget(state: &appState) -> Option<managedModels> {
    let (settings, enabled) = readSettings(state)?;
    managedTarget(&settings, enabled)
}

/// Membuat IO LM Studio jika lms CLI ditemukan.
fn lmsIo() -> Option<lmStudioIo> {
    runtimeControl::lmsPath().map(|lms| lmStudioIo { lms })
}

/// Menyusun status kendali otomatis saat ini.
fn controlInfo(state: &appState) -> runtimeControlInfo {
    let settings = readSettings(state);
    runtimeControlInfo {
        availability: availabilityFor(settings.as_ref().map(|(settings, _)| settings)),
        enabled: settings.is_none_or(|(_, enabled)| enabled),
        issue: lockOrRecover(&state.control).issue.clone(),
    }
}

/// Menyimpan dan mengirim progres startup.
fn report(app: &AppHandle, progress: startupProgress) {
    appEvent(&format!(
        "startup {:?}{}{}",
        progress.step,
        progress.modelName.as_deref().map(|name| format!(" {name}")).unwrap_or_default(),
        progress.issue.as_ref().map(|issue| format!(" failed: {}", issue.detail)).unwrap_or_default()
    ));
    lockOrRecover(&app.state::<appState>().control).progress = progress.clone();
    let _ = app.emit("startupProgress", progress);
}

/// Menunggu splash terlihat dan mengembalikan waktunya, atau None jika melewati batas.
async fn splashShownAt(app: &AppHandle) -> Option<Instant> {
    let begin = Instant::now();
    while begin.elapsed() < splashWaitLimit {
        let splash = app.get_webview_window("splash")?;
        if splash.is_visible().unwrap_or(false) {
            return Some(Instant::now());
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    None
}

/// Menyiapkan server dan model saat dibuka, lalu mengganti splash dengan jendela utama.
pub async fn runStartupFlow(app: AppHandle) {
    let shown = tauri::async_runtime::spawn({
        let app = app.clone();
        async move { splashShownAt(&app).await }
    });
    let state = app.state::<appState>();
    let target = currentTarget(&state);
    let outcome = match (target, lmsIo()) {
        (Some(target), Some(io)) => {
            let _serial = runtimeOperations.lock().await;
            let outcome = runtimeLifecycle::runStartup(&io, &target, |progress| report(&app, progress)).await;
            Some(outcome)
        }
        _ => {
            report(&app, startupProgress::readyWithoutControl());
            None
        }
    };
    if let Some(outcome) = &outcome {
        let mut control = lockOrRecover(&state.control);
        control.startedServer = outcome.startedServer;
        control.issue = outcome.issue.clone();
        drop(control);
        let _ = app.emit("runtimeModelsChanged", ());
    }
    let wait = match shown.await.ok().flatten() {
        Some(_) if outcome.as_ref().is_some_and(|outcome| outcome.issue.is_some()) => issueOnSplash,
        Some(shownAt) => minimumSplash.saturating_sub(shownAt.elapsed()),
        None => Duration::ZERO,
    };
    tokio::time::sleep(wait).await;
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.show();
        let _ = main.set_focus();
    }
    if let Some(splash) = app.get_webview_window("splash") {
        let _ = splash.close();
    }
}

/// Menyalakan server jika perlu, lalu melepas model lama dan memuat model baru di latar.
pub(crate) fn spawnModelChange(app: AppHandle, previous: Option<managedModels>, next: Option<managedModels>) {
    let (Some(next), Some(io)) = (next, lmsIo()) else { return };
    if previous.as_ref() == Some(&next) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let _serial = runtimeOperations.lock().await;
        let issue = match runtimeLifecycle::ensureServer(&io, &next.baseUrl).await {
            Err(detail) => Some(startupIssue { kind: runtimeLifecycle::issueKind::serverStart, model: None, detail }),
            Ok(started) => {
                if started {
                    lockOrRecover(&app.state::<appState>().control).startedServer = true;
                }
                runtimeLifecycle::applyModelChange(&io, previous.as_ref(), &next)
                    .await
                    .err()
                    .map(|detail| startupIssue { kind: runtimeLifecycle::issueKind::modelLoad, model: None, detail })
            }
        };
        if issue.is_some() {
            lockOrRecover(&app.state::<appState>().control).issue = issue;
        }
        let _ = app.emit("runtimeModelsChanged", ());
    });
}

/// Menyalakan server LM Studio dari onboarding jika kendali otomatis aktif; true jika server kini menjawab.
#[tauri::command]
pub async fn startRuntimeServer(state: tauri::State<'_, appState>) -> Result<bool, String> {
    let (saved, enabled) = withConnection(&state, |conn, _| {
        let saved = settingsStore::getRuntimeSettings(conn).map_err(|e| e.to_string())?.baseUrl;
        Ok((saved, settingsStore::getAutoManageRuntime(conn).map_err(|e| e.to_string())?))
    })?;
    let Some(io) = lmsIo().filter(|_| enabled) else { return Ok(false) };
    let candidates = crate::runtimeProbe::candidateUrls(saved.as_deref(), crate::runtimeProbe::lmStudioConfigPath().as_deref());
    let Some(baseUrl) = candidates.first() else { return Ok(false) };
    let _serial = runtimeOperations.lock().await;
    match runtimeLifecycle::ensureServer(&io, baseUrl).await {
        Ok(started) => {
            if started {
                lockOrRecover(&state.control).startedServer = true;
                appEvent(&format!("LM Studio server started from onboarding at {baseUrl}"));
            }
            Ok(true)
        }
        Err(detail) => {
            appEvent(&format!("starting the LM Studio server from onboarding failed: {detail}"));
            Ok(false)
        }
    }
}

/// Melepas model dan mematikan server jika Arunika yang menyalakannya, setelah operasi LM Studio lain selesai.
pub(crate) async fn releaseManagedModels(state: &appState) {
    let (Some(target), Some(io)) = (currentTarget(state), lmsIo()) else {
        appEvent("models are not managed by Arunika; nothing to release");
        return;
    };
    let startedServer = lockOrRecover(&state.control).startedServer;
    let _serial = runtimeOperations.lock().await;
    let errors = runtimeLifecycle::releaseOnExit(&io, &target, startedServer).await;
    for error in errors {
        appEvent(&format!("releasing models failed: {error}"));
    }
}

/// Mengambil progres startup.
#[tauri::command]
pub async fn getStartupProgress(state: tauri::State<'_, appState>) -> Result<startupProgress, String> {
    Ok(lockOrRecover(&state.control).progress.clone())
}

/// Mengambil status kendali otomatis.
#[tauri::command]
pub async fn getRuntimeControl(state: tauri::State<'_, appState>) -> Result<runtimeControlInfo, String> {
    Ok(controlInfo(&state))
}

/// Menyimpan switch kendali otomatis dan menyiapkan runtime jika dinyalakan.
#[tauri::command]
pub async fn setRuntimeAutoManage(
    app: AppHandle,
    state: tauri::State<'_, appState>,
    enabled: bool,
) -> Result<runtimeControlInfo, String> {
    withConnection(&state, |conn, _| {
        settingsStore::setAutoManageRuntime(conn, enabled, nowMillis()).map_err(|error| error.to_string())
    })?;
    if let (Some(target), Some(io)) = (currentTarget(&state), lmsIo()) {
        tauri::async_runtime::spawn(async move {
            let outcome = {
                let _serial = runtimeOperations.lock().await;
                runtimeLifecycle::runStartup(&io, &target, |_| {}).await
            };
            let state = app.state::<appState>();
            let mut control = lockOrRecover(&state.control);
            control.startedServer |= outcome.startedServer;
            control.issue = outcome.issue;
            drop(control);
            let _ = app.emit("runtimeModelsChanged", ());
        });
    }
    Ok(controlInfo(&state))
}

/// Menghapus masalah runtime yang ditampilkan.
#[tauri::command]
pub async fn dismissRuntimeIssue(state: tauri::State<'_, appState>) -> Result<(), String> {
    lockOrRecover(&state.control).issue = None;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Embedding menunggu load atau unload yang sedang berjalan, lalu lanjut setelah kuncinya dilepas.
    #[tokio::test]
    async fn embeddingWaitsForARunningModelOperation() {
        let held = runtimeOperations.lock().await;
        let waiter = tokio::spawn(awaitRuntimeOperations());
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!waiter.is_finished());
        drop(held);
        tokio::time::timeout(Duration::from_secs(1), waiter).await.unwrap().unwrap();
    }

    /// Pengaturan runtime contoh.
    fn settings() -> runtimeSettings {
        runtimeSettings {
            baseUrl: Some("http://127.0.0.1:505".into()),
            chatModel: Some("gemma".into()),
            embeddingModel: Some("nomic".into()),
            contextWindow: 8192,
        }
    }

    /// Target model butuh switch aktif dan pengaturan lengkap.
    #[test]
    fn targetNeedsTheSwitchAndCompleteSettings() {
        let hasLms = runtimeControl::lmsPath().is_some();
        assert_eq!(managedTarget(&settings(), true).is_some(), hasLms);
        assert!(managedTarget(&settings(), false).is_none());
        assert!(managedTarget(&runtimeSettings { embeddingModel: None, ..settings() }, true).is_none());
        let remote = runtimeSettings { baseUrl: Some("http://192.168.1.5:1234".into()), ..settings() };
        assert!(managedTarget(&remote, true).is_none());
    }
}
