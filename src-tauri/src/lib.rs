#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals)]

pub mod aiGate;
pub mod appConfig;
pub mod chat;
pub mod clock;
mod commands;
pub mod db;
pub mod fileStore;
pub mod gpuProbe;
pub mod ingest;
pub mod jobWorker;
pub mod logging;
pub mod modelCatalog;
pub mod promptBudget;
pub mod retrieval;
pub mod runtimeControl;
pub mod runtimeLifecycle;
pub mod runtimeProbe;
pub mod runtimeUrl;
pub mod sidecarClient;
pub mod sidecarSupervisor;
pub mod storage;

use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::{Emitter, Manager};
use tokio::sync::Notify;

pub(crate) struct appState {
    pub(crate) supervisor: Arc<sidecarSupervisor::sidecarSupervisor>,
    /// Lokasi logs/sidecar.log; berubah saat folder data dikonfigurasi.
    sidecarLogPath: Arc<Mutex<Option<PathBuf>>>,
    pub(crate) gate: Arc<aiGate::aiGate>,
    /// Membangunkan worker job saat ada job baru (Architecture.md bagian 6).
    pub(crate) jobWake: Arc<Notify>,
    configRoot: Option<PathBuf>,
    pub(crate) data: Mutex<Option<storage::openedDataDir>>,
    lastError: Mutex<Option<String>>,
    /// Dibaca sekali saat aplikasi start (Architecture.md bagian 9.1).
    pub(crate) vramBytes: Option<u64>,
    /// Kendali otomatis LM Studio (Milestone 6A).
    pub(crate) control: Mutex<commands::runtimeControlCommands::controlState>,
    /// Jawaban chat yang sedang ditulis, per notebook, untuk Stop (CHT-08).
    pub(crate) activeAnswers: Mutex<std::collections::HashMap<String, Arc<chat::cancelSlot>>>,
}

#[derive(Serialize)]
struct appStatus {
    configured: bool,
    dataDir: Option<String>,
    defaultDataDir: Option<String>,
    schemaVersion: Option<i64>,
    lastError: Option<String>,
    onboardingCompleted: bool,
}

pub(crate) fn lockOrRecover<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Menjalankan pekerjaan database. Gagal jika folder data belum dikonfigurasi.
pub(crate) fn withConnection<T>(
    state: &appState,
    work: impl FnOnce(&mut rusqlite::Connection, &Path) -> Result<T, String>,
) -> Result<T, String> {
    let mut data = lockOrRecover(&state.data);
    let opened = data.as_mut().ok_or("data folder is not configured")?;
    let dataDir = opened.dataDir.clone();
    work(&mut opened.connection, &dataDir)
}

fn currentStatus(state: &appState) -> appStatus {
    let data = lockOrRecover(&state.data);
    appStatus {
        configured: data.is_some(),
        dataDir: data.as_ref().map(|d| d.dataDir.display().to_string()),
        defaultDataDir: state
            .configRoot
            .as_deref()
            .map(|root| appConfig::defaultDataDir(root).display().to_string()),
        schemaVersion: data.as_ref().map(|d| d.schemaVersion),
        lastError: lockOrRecover(&state.lastError).clone(),
        onboardingCompleted: data
            .as_ref()
            .and_then(|d| db::runtimeSettings::onboardingCompletedAt(&d.connection).ok().flatten())
            .is_some(),
    }
}

// Mode dev: memakai venv sidecar di repo. Path build release ditangani di Milestone 8.
fn devSidecarDir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("sidecar")
}

fn sidecarLogPathFor(dataDir: &Path) -> PathBuf {
    dataDir.join("logs").join("sidecar.log")
}

/// Cara menjalankan sidecar. Dipakai supervisor setiap kali sidecar perlu dijalankan (ulang).
fn sidecarLauncher(logPath: Arc<Mutex<Option<PathBuf>>>) -> sidecarSupervisor::launcher {
    Arc::new(move || {
        let log = lockOrRecover(&logPath)
            .as_deref()
            .and_then(|path| logging::logFile::open(path, logging::defaultMaxBytes).ok())
            .map(Arc::new);
        Box::pin(async move {
            let dir = devSidecarDir();
            let python = dir.join(".venv").join("Scripts").join("python.exe");
            let (client, _notifications) =
                sidecarClient::sidecarClient::spawn(&python, &["-m", "arunikaSidecar"], Some(&dir), log).await?;
            Ok(client)
        })
    })
}

#[tauri::command]
async fn getSidecarInfo(state: tauri::State<'_, appState>) -> Result<Value, String> {
    state
        .supervisor
        .request("initialize", json!({"protocolVersion": 1}))
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn getAppStatus(state: tauri::State<'_, appState>) -> Result<appStatus, String> {
    Ok(currentStatus(&state))
}

#[tauri::command]
async fn configureDataDir(
    state: tauri::State<'_, appState>,
    dataDir: String,
) -> Result<appStatus, String> {
    let configRoot = state.configRoot.clone().ok_or("config folder is not available")?;
    let opened = storage::configureDataDir(&configRoot, Path::new(&dataDir))
        .map_err(|error| error.to_string())?;
    *lockOrRecover(&state.sidecarLogPath) = Some(sidecarLogPathFor(&opened.dataDir));
    *lockOrRecover(&state.data) = Some(opened);
    state.jobWake.notify_one();
    *lockOrRecover(&state.lastError) = None;
    Ok(currentStatus(&state))
}

#[tauri::command]
async fn checkOneDrive(dataDir: String) -> Result<bool, String> {
    Ok(appConfig::isInsideOneDrive(Path::new(&dataDir), &appConfig::oneDriveRootsFromEnv()))
}

/// Menutup koneksi database. Penutupan koneksi terakhir menjalankan checkpoint WAL
/// dan menghapus file -wal serta -shm.
fn closeDataDir(state: &appState) {
    drop(lockOrRecover(&state.data).take());
}

/// Membuka folder data yang sudah dikonfigurasi. Kegagalan disimpan untuk ditampilkan UI.
fn openConfiguredDataDir(configRoot: Option<&Path>) -> (Option<storage::openedDataDir>, Option<String>) {
    let Some(root) = configRoot else {
        return (None, Some("config folder is not available".into()));
    };
    match appConfig::loadConfig(root) {
        Ok(None) => (None, None),
        Ok(Some(config)) => match storage::openDataDir(&config.dataDir) {
            Ok(opened) => (Some(opened), None),
            Err(error) => (None, Some(error.to_string())),
        },
        Err(error) => (None, Some(error.to_string())),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let configRoot = appConfig::systemConfigRoot();
    let (data, lastError) = openConfiguredDataDir(configRoot.as_deref());
    let sidecarLogPath = Arc::new(Mutex::new(data.as_ref().map(|opened| sidecarLogPathFor(&opened.dataDir))));
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(appState {
            supervisor: Arc::new(sidecarSupervisor::sidecarSupervisor::new(
                sidecarLauncher(sidecarLogPath.clone()),
                sidecarSupervisor::supervisorTiming::default(),
            )),
            sidecarLogPath,
            gate: aiGate::aiGate::new(1),
            jobWake: Arc::new(Notify::new()),
            configRoot,
            data: Mutex::new(data),
            lastError: Mutex::new(lastError),
            vramBytes: gpuProbe::largestDedicatedVram(),
            control: Mutex::new(Default::default()),
            activeAnswers: Mutex::new(Default::default()),
        })
        .setup(|app| {
            // Splash tampil selama LM Studio dan model disiapkan, lalu jendela utama dibuka (Milestone 6A).
            tauri::async_runtime::spawn(commands::runtimeControlCommands::runStartupFlow(app.handle().clone()));
            // Jika onboarding sudah selesai, sidecar langsung dikonfigurasi (Architecture.md 5.5).
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let state = handle.state::<appState>();
                let settings = {
                    let data = lockOrRecover(&state.data);
                    data.as_ref().and_then(|d| {
                        db::runtimeSettings::onboardingCompletedAt(&d.connection).ok().flatten()?;
                        db::runtimeSettings::getRuntimeSettings(&d.connection).ok()
                    })
                };
                if let Some(settings) = settings {
                    if let Err(error) = commands::runtimeCommands::pushSidecarConfig(&state, &settings).await {
                        *lockOrRecover(&state.lastError) = Some(error);
                    }
                }
            });
            // Worker job: memproses antrian ingest dan re-index di latar.
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let state = handle.state::<appState>();
                let notify = |job: &db::jobRepository::job| {
                    if let Some(notebookId) = &job.notebookId {
                        let _ = handle.emit("sourcesChanged", json!({"notebookId": notebookId}));
                    }
                };
                jobWorker::runWorker(&state.data, &state.gate, &*state.supervisor, &state.jobWake, &clock::nowMillis, &notify)
                    .await;
            });
            // Ping berkala untuk mendeteksi sidecar yang macet (Architecture.md 5.5).
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let state = handle.state::<appState>();
                loop {
                    tokio::time::sleep(sidecarSupervisor::pingInterval).await;
                    state.supervisor.pingOnce().await;
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            getSidecarInfo,
            getAppStatus,
            configureDataDir,
            checkOneDrive,
            commands::notebookCommands::listNotebooks,
            commands::notebookCommands::createNotebook,
            commands::notebookCommands::renameNotebook,
            commands::notebookCommands::setNotebookPinned,
            commands::notebookCommands::openNotebook,
            commands::notebookCommands::deleteNotebook,
            commands::notebookCommands::getLibraryStats,
            commands::settingsCommands::getUiSettings,
            commands::settingsCommands::saveUiSettings,
            commands::settingsCommands::pickDataDir,
            commands::runtimeCommands::detectRuntime,
            commands::runtimeCommands::probeRuntimeUrl,
            commands::runtimeCommands::saveRuntimeSettings,
            commands::runtimeCommands::completeOnboarding,
            commands::sourceCommands::pickSourceFiles,
            commands::sourceCommands::addSourceFiles,
            commands::sourceCommands::addPastedText,
            commands::sourceCommands::listSources,
            commands::sourceCommands::getSourceDetail,
            commands::sourceCommands::getSourceCapacity,
            commands::sourceCommands::renameSource,
            commands::sourceCommands::deleteSource,
            commands::sourceCommands::retrySource,
            commands::sourceCommands::setSourcesSelected,
            commands::sourceCommands::getSidecarHealth,
            commands::sourceCommands::restartSidecar,
            commands::runtimeControlCommands::getStartupProgress,
            commands::runtimeControlCommands::getRuntimeControl,
            commands::runtimeControlCommands::setRuntimeAutoManage,
            commands::runtimeControlCommands::dismissRuntimeIssue,
            commands::chatCommands::listChat,
            commands::chatCommands::askQuestion,
            commands::chatCommands::regenerateAnswer,
            commands::chatCommands::cancelAnswer,
            commands::chatCommands::setMessageFeedback,
            commands::chatCommands::clearChat,
            commands::chatCommands::getChatConfig,
            commands::chatCommands::saveChatConfig,
            commands::noteCommands::listNotes,
            commands::noteCommands::createNote,
            commands::noteCommands::updateNote,
            commands::noteCommands::deleteNote,
            commands::noteCommands::saveResponseToNote,
            commands::noteCommands::convertNoteToSource
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        // Tauri mengakhiri proses tanpa menjalankan destructor state, jadi koneksi ditutup di sini.
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                let state = app.state::<appState>();
                // Model dilepas dan server dimatikan selagi pengaturan masih bisa dibaca dari database.
                commands::runtimeControlCommands::releaseOnExit(&state);
                // Sidecar diminta keluar dengan shutdown (dimatikan paksa setelah 3 detik).
                tauri::async_runtime::block_on(state.supervisor.shutdown());
                closeDataDir(&state);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closeDataDirCheckpointsAndRemovesWal() {
        let root = tempfile::tempdir().unwrap();
        let opened = storage::openDataDir(root.path()).unwrap();
        db::notebookRepository::createNotebook(&opened.connection, "n1", "Thesis", 1).unwrap();
        let wal = root.path().join("arunika.db-wal");
        assert!(wal.exists());
        let state = appState {
            supervisor: Arc::new(sidecarSupervisor::sidecarSupervisor::new(
                Arc::new(|| Box::pin(async { Err(sidecarClient::sidecarError::exited) })),
                sidecarSupervisor::supervisorTiming::default(),
            )),
            sidecarLogPath: Arc::new(Mutex::new(None)),
            gate: aiGate::aiGate::new(1),
            jobWake: Arc::new(Notify::new()),
            configRoot: None,
            data: Mutex::new(Some(opened)),
            lastError: Mutex::new(None),
            vramBytes: None,
            control: Mutex::new(Default::default()),
            activeAnswers: Mutex::new(Default::default()),
        };
        closeDataDir(&state);
        assert!(lockOrRecover(&state.data).is_none());
        assert!(!wal.exists());
    }
}
