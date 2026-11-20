//! Kendali otomatis LM Studio (Milestone 6A): splash saat Arunika dibuka, switch di Settings > General,
//! pemuatan ulang saat model diganti, dan pelepasan model saat Arunika ditutup.

use crate::clock::nowMillis;
use crate::db::runtimeSettings::{self as settingsStore, runtimeSettings};
use crate::runtimeControl::{self, controlAvailability};
use crate::runtimeLifecycle::{self, lmStudioIo, managedModels, startupIssue, startupProgress};
use crate::{appState, lockOrRecover, withConnection};
use serde::Serialize;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

/// Splash tetap tampil minimal selama ini agar tidak sekadar berkedip (keputusan 6A nomor 8).
const minimumSplash: Duration = Duration::from_millis(800);
/// Lama pesan gagal ditampilkan di splash sebelum jendela utama dibuka.
const issueOnSplash: Duration = Duration::from_millis(2500);
/// Splash ditampilkan frontend setelah isinya siap. Jika belum terlihat setelah ini, splash dilewati,
/// karena menampilkannya dari Rust memperlihatkan jendela kosong.
const splashWaitLimit: Duration = Duration::from_secs(5);

/// Load dan unload LM Studio dijalankan berurutan. Dua pergantian yang tumpang tindih bisa sama-sama
/// melihat model belum termuat lalu memuatnya dua kali (instance `<key>:2`).
static runtimeOperations: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub(crate) struct controlState {
    pub(crate) progress: startupProgress,
    /// Server dinyalakan oleh Arunika, sehingga dimatikan lagi saat Arunika ditutup.
    pub(crate) startedServer: bool,
    /// Kegagalan terakhir yang belum ditutup pengguna, ditampilkan sebagai banner.
    pub(crate) issue: Option<startupIssue>,
}

impl Default for controlState {
    fn default() -> Self {
        Self { progress: startupProgress::checking(), startedServer: false, issue: None }
    }
}

#[derive(Serialize)]
pub struct runtimeControlInfo {
    pub availability: controlAvailability,
    pub enabled: bool,
    pub issue: Option<startupIssue>,
}

fn readSettings(state: &appState) -> Option<(runtimeSettings, bool)> {
    let data = lockOrRecover(&state.data);
    let conn = &data.as_ref()?.connection;
    Some((settingsStore::getRuntimeSettings(conn).ok()?, settingsStore::getAutoManageRuntime(conn).ok()?))
}

fn availabilityFor(settings: Option<&runtimeSettings>) -> controlAvailability {
    let baseUrl = settings.and_then(|settings| settings.baseUrl.clone());
    runtimeControl::availability(baseUrl.as_deref(), runtimeControl::lmsPath().as_deref())
}

/// Model yang dikelola: ada jika pengaturan lengkap, switch aktif, dan LM Studio ada di komputer ini.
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

fn currentTarget(state: &appState) -> Option<managedModels> {
    let (settings, enabled) = readSettings(state)?;
    managedTarget(&settings, enabled)
}

fn lmsIo() -> Option<lmStudioIo> {
    runtimeControl::lmsPath().map(|lms| lmStudioIo { lms })
}

fn controlInfo(state: &appState) -> runtimeControlInfo {
    let settings = readSettings(state);
    runtimeControlInfo {
        availability: availabilityFor(settings.as_ref().map(|(settings, _)| settings)),
        enabled: settings.is_none_or(|(_, enabled)| enabled),
        issue: lockOrRecover(&state.control).issue.clone(),
    }
}

fn report(app: &AppHandle, progress: startupProgress) {
    lockOrRecover(&app.state::<appState>().control).progress = progress.clone();
    let _ = app.emit("startupProgress", progress);
}

/// Waktu splash mulai terlihat, atau None jika splash tidak tampil dalam `splashWaitLimit`.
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

/// Dijalankan sekali saat Arunika dibuka: splash menampilkan progres, lalu jendela utama dibuka.
pub async fn runStartupFlow(app: AppHandle) {
    // Waktu splash terlihat dicatat terpisah, karena penyiapan bisa selesai sebelum splash tampil.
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
        // Jendela utama sudah dimuat sejak awal; event ini membuatnya membaca hasil startup.
        let _ = app.emit("runtimeModelsChanged", ());
    }
    // Jeda hanya berlaku jika splash benar-benar terlihat; jika tidak, kegagalan tetap tampil sebagai banner.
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

/// Setelah pengaturan model disimpan: model lama dilepas lalu model baru dimuat di latar.
/// Hasilnya dikabarkan lewat event `runtimeModelsChanged`.
pub(crate) fn spawnModelChange(app: AppHandle, previous: Option<managedModels>, next: Option<managedModels>) {
    let (Some(next), Some(io)) = (next, lmsIo()) else { return };
    if previous.as_ref() == Some(&next) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let _serial = runtimeOperations.lock().await;
        let result = runtimeLifecycle::applyModelChange(&io, previous.as_ref(), &next).await;
        // Error LM Studio tidak menyebut model mana yang gagal, jadi `model` dikosongkan.
        if let Err(detail) = result {
            lockOrRecover(&app.state::<appState>().control).issue =
                Some(startupIssue { kind: runtimeLifecycle::issueKind::modelLoad, model: None, detail });
        }
        let _ = app.emit("runtimeModelsChanged", ());
    });
}

/// Dipanggil saat Arunika ditutup, sebelum sidecar dimatikan dan database ditutup.
pub(crate) fn releaseOnExit(state: &appState) {
    let (Some(target), Some(io)) = (currentTarget(state), lmsIo()) else { return };
    let startedServer = lockOrRecover(&state.control).startedServer;
    // Batas waktu agar penutupan aplikasi tidak tertahan jika LM Studio tidak menjawab. Timer Tokio harus
    // dibuat di dalam runtime, jadi `timeout` dipanggil di dalam blok async yang dijalankan `block_on`.
    tauri::async_runtime::block_on(async {
        let release = async {
            let _serial = runtimeOperations.lock().await;
            runtimeLifecycle::releaseOnExit(&io, &target, startedServer).await
        };
        let _ = tokio::time::timeout(Duration::from_secs(10), release).await;
    });
}

#[tauri::command]
pub async fn getStartupProgress(state: tauri::State<'_, appState>) -> Result<startupProgress, String> {
    Ok(lockOrRecover(&state.control).progress.clone())
}

#[tauri::command]
pub async fn getRuntimeControl(state: tauri::State<'_, appState>) -> Result<runtimeControlInfo, String> {
    Ok(controlInfo(&state))
}

/// Switch di Settings > General. Saat dinyalakan, server dan model langsung disiapkan di latar.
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

#[tauri::command]
pub async fn dismissRuntimeIssue(state: tauri::State<'_, appState>) -> Result<(), String> {
    lockOrRecover(&state.control).issue = None;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> runtimeSettings {
        runtimeSettings {
            baseUrl: Some("http://127.0.0.1:505".into()),
            chatModel: Some("gemma".into()),
            embeddingModel: Some("nomic".into()),
            contextWindow: 8192,
        }
    }

    #[test]
    fn targetNeedsTheSwitchAndCompleteSettings() {
        // Tes ini bergantung pada ada atau tidaknya `lms` di komputer yang menjalankannya.
        let hasLms = runtimeControl::lmsPath().is_some();
        assert_eq!(managedTarget(&settings(), true).is_some(), hasLms);
        assert!(managedTarget(&settings(), false).is_none());
        assert!(managedTarget(&runtimeSettings { embeddingModel: None, ..settings() }, true).is_none());
        let remote = runtimeSettings { baseUrl: Some("http://192.168.1.5:1234".into()), ..settings() };
        assert!(managedTarget(&remote, true).is_none());
    }
}
