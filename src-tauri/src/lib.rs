//! Inti aplikasi Tauri: state bersama, command dasar, task latar, dan penutupan aplikasi.
#![allow(non_snake_case, non_camel_case_types, non_upper_case_globals)]

pub mod aiGate;
pub mod appShutdown;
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
pub mod notebookArchive;
pub mod promptBudget;
pub mod retrieval;
pub mod runtimeControl;
pub mod runtimeLifecycle;
pub mod runtimeProbe;
pub mod runtimeUrl;
pub mod sidecarClient;
pub mod sidecarSupervisor;
pub mod storage;
pub mod studio;

use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Notify;

/// State bersama aplikasi yang dipakai semua command.
pub(crate) struct appState {
    pub(crate) supervisor: Arc<sidecarSupervisor::sidecarSupervisor>,
    sidecarLogPath: Arc<Mutex<Option<PathBuf>>>,
    pub(crate) gate: Arc<aiGate::aiGate>,
    pub(crate) jobWake: Arc<Notify>,
    configRoot: Option<PathBuf>,
    pub(crate) data: Mutex<Option<storage::openedDataDir>>,
    lastError: Mutex<Option<String>>,
    pub(crate) vramBytes: Option<u64>,
    pub(crate) control: Mutex<commands::runtimeControlCommands::controlState>,
    pub(crate) activeAnswers: Mutex<std::collections::HashMap<String, Arc<chat::cancelSlot>>>,
    openedArchive: Mutex<Option<String>>,
    dataReady: tokio::sync::watch::Sender<bool>,
}

/// Status folder data dan onboarding untuk UI.
#[derive(Serialize)]
struct appStatus {
    configured: bool,
    dataDir: Option<String>,
    defaultDataDir: Option<String>,
    schemaVersion: Option<i64>,
    lastError: Option<String>,
    onboardingCompleted: bool,
}

/// Mengunci mutex, termasuk setelah poisoned.
pub(crate) fn lockOrRecover<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Menjalankan pekerjaan database, gagal jika folder data belum dikonfigurasi.
pub(crate) fn withConnection<T>(
    state: &appState,
    work: impl FnOnce(&mut rusqlite::Connection, &Path) -> Result<T, String>,
) -> Result<T, String> {
    let mut data = lockOrRecover(&state.data);
    let opened = data.as_mut().ok_or("data folder is not configured")?;
    let dataDir = opened.dataDir.clone();
    work(&mut opened.connection, &dataDir)
}

/// Menyusun status aplikasi saat ini.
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

/// Program, argumen, dan folder kerja sidecar: venv di repo saat dev, hasil bundel di samping aplikasi saat release.
fn sidecarProgram() -> (PathBuf, &'static [&'static str], PathBuf) {
    if cfg!(debug_assertions) {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("sidecar");
        (dir.join(".venv").join("Scripts").join("python.exe"), &["-m", "arunikaSidecar"], dir)
    } else {
        let exe = std::env::current_exe().unwrap_or_default();
        let dir = exe.parent().map(|parent| parent.join("sidecar")).unwrap_or_default();
        (dir.join("arunikaSidecar.exe"), &[], dir)
    }
}

/// Path file .arunika pertama di argumen peluncuran, misalnya dari klik dua kali di Explorer.
fn archiveArgument(args: impl IntoIterator<Item = String>) -> Option<String> {
    args.into_iter().skip(1).find(|arg| arg.to_lowercase().ends_with(".arunika"))
}

/// Mengambil file .arunika yang membuka aplikasi, sekali saja.
#[tauri::command]
fn takeOpenedArchive(state: tauri::State<'_, appState>) -> Option<String> {
    lockOrRecover(&state.openedArchive).take()
}

/// Path log sidecar di dalam folder data.
fn sidecarLogPathFor(dataDir: &Path) -> PathBuf {
    dataDir.join("logs").join("sidecar.log")
}

/// Membuat launcher yang menjalankan sidecar dengan log ke folder data.
fn sidecarLauncher(logPath: Arc<Mutex<Option<PathBuf>>>) -> sidecarSupervisor::launcher {
    Arc::new(move || {
        let log = lockOrRecover(&logPath)
            .as_deref()
            .and_then(|path| logging::logFile::open(path, logging::defaultMaxBytes).ok())
            .map(Arc::new);
        Box::pin(async move {
            let (program, args, dir) = sidecarProgram();
            let (client, _notifications) = sidecarClient::sidecarClient::spawn(&program, args, Some(&dir), log).await?;
            Ok(client)
        })
    })
}

/// Mengambil info versi sidecar lewat initialize.
#[tauri::command]
async fn getSidecarInfo(state: tauri::State<'_, appState>) -> Result<Value, String> {
    state
        .supervisor
        .request("initialize", json!({"protocolVersion": 1}))
        .await
        .map_err(|error| error.to_string())
}

/// Status aplikasi setelah folder data selesai dibuka saat startup, supaya UI tidak mengira onboarding belum selesai.
async fn readyStatus(state: &appState) -> appStatus {
    let _ = state.dataReady.subscribe().wait_for(|ready| *ready).await;
    currentStatus(state)
}

/// Mengambil status aplikasi.
#[tauri::command]
async fn getAppStatus(state: tauri::State<'_, appState>) -> Result<appStatus, String> {
    Ok(readyStatus(&state).await)
}

/// Mengonfigurasi folder data lalu membangunkan worker job.
#[tauri::command]
async fn configureDataDir(
    state: tauri::State<'_, appState>,
    dataDir: String,
) -> Result<appStatus, String> {
    let configRoot = state.configRoot.clone().ok_or("config folder is not available")?;
    let opened = storage::configureDataDir(&configRoot, Path::new(&dataDir))
        .map_err(|error| error.to_string())?;
    *lockOrRecover(&state.sidecarLogPath) = Some(sidecarLogPathFor(&opened.dataDir));
    logging::openAppLog(&opened.dataDir);
    logging::appEvent(&format!("data folder configured at {}", opened.dataDir.display()));
    *lockOrRecover(&state.data) = Some(opened);
    state.jobWake.notify_one();
    *lockOrRecover(&state.lastError) = None;
    Ok(currentStatus(&state))
}

/// Memindahkan folder data ke folder kosong: jeda job, salin, verifikasi, lalu beralih tanpa restart.
#[tauri::command]
async fn moveDataDir(app: AppHandle, state: tauri::State<'_, appState>, target: String) -> Result<appStatus, String> {
    let configRoot = state.configRoot.clone().ok_or("config folder is not available")?;
    let from = lockOrRecover(&state.data).as_ref().map(|opened| opened.dataDir.clone()).ok_or("data folder is not configured")?;
    let to = PathBuf::from(&target);
    storage::checkMoveTarget(&from, &to)?;
    let emit = |app: &AppHandle, step: &str, progress: f64| {
        let _ = app.emit("dataMoveProgress", json!({"step": step, "progress": progress}));
    };
    emit(&app, "pausing", 0.0);
    jobWorker::setPaused(true);
    let answers: Vec<Arc<chat::cancelSlot>> = lockOrRecover(&state.activeAnswers).values().cloned().collect();
    for slot in answers {
        slot.cancel().await;
    }
    studio::cancelCurrent().await;
    let waitUntil = std::time::Instant::now() + std::time::Duration::from_secs(300);
    while jobWorker::isBusy() && std::time::Instant::now() < waitUntil {
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
    if jobWorker::isBusy() {
        jobWorker::setPaused(false);
        return Err("busy".into());
    }
    let worker = app.clone();
    let moved = tauri::async_runtime::spawn_blocking(move || {
        let state = worker.state::<appState>();
        closeDataDir(&state);
        let switched = storage::switchDataDir(&configRoot, &from, &to, &mut |progress| emit(&worker, "copying", progress));
        let (opened, result) = match switched {
            Ok(opened) => (Some(opened), Ok(())),
            Err(error) => (storage::openDataDir(&from).ok(), Err(error.to_string())),
        };
        if let Some(opened) = &opened {
            let _ = db::jobRepository::recoverOnStartup(&opened.connection, clock::nowMillis());
            logging::openAppLog(&opened.dataDir);
            *lockOrRecover(&state.sidecarLogPath) = Some(sidecarLogPathFor(&opened.dataDir));
        }
        *lockOrRecover(&state.data) = opened;
        result
    })
    .await;
    if matches!(moved, Ok(Ok(())))
        && let Err(error) = state.supervisor.restart().await
    {
        logging::appEvent(&format!("sidecar restart after the data folder move failed: {error}"));
    }
    jobWorker::setPaused(false);
    state.jobWake.notify_one();
    let moved = moved.map_err(|error| error.to_string())?;
    match &moved {
        Ok(()) => logging::appEvent(&format!("data folder moved to {target}")),
        Err(error) => logging::appEvent(&format!("data folder move to {target} failed: {error}")),
    }
    moved.map_err(|_| "copyFailed".to_string())?;
    Ok(currentStatus(&state))
}

/// Membuka folder di File Explorer.
#[tauri::command]
async fn openFolder(path: String) -> Result<(), String> {
    if !Path::new(&path).is_dir() {
        return Err("folder not found".into());
    }
    std::process::Command::new("explorer").arg(&path).spawn().map(|_| ()).map_err(|error| error.to_string())
}

/// Memeriksa apakah folder berada di dalam OneDrive.
#[tauri::command]
async fn checkOneDrive(dataDir: String) -> Result<bool, String> {
    Ok(appConfig::isInsideOneDrive(Path::new(&dataDir), &appConfig::oneDriveRootsFromEnv()))
}

/// Menutup koneksi database agar WAL di-checkpoint.
fn closeDataDir(state: &appState) {
    drop(lockOrRecover(&state.data).take());
}

/// Langkah penutupan yang memakai state aplikasi.
struct appShutdownOps {
    app: AppHandle,
}

impl appShutdown::shutdownOps for appShutdownOps {
    /// Membatalkan semua jawaban chat dan pembuatan output Studio yang sedang berjalan.
    async fn stopWork(&self) {
        let state = self.app.state::<appState>();
        let slots: Vec<Arc<chat::cancelSlot>> = lockOrRecover(&state.activeAnswers).values().cloned().collect();
        for slot in slots {
            slot.cancel().await;
        }
        studio::cancelCurrent().await;
    }

    /// Melepas model yang dikelola Arunika.
    async fn releaseModels(&self) {
        commands::runtimeControlCommands::releaseManagedModels(&self.app.state::<appState>()).await;
    }

    /// Mematikan sidecar.
    async fn stopSidecar(&self) {
        self.app.state::<appState>().supervisor.shutdown().await;
    }

    /// Menutup database di thread terpisah agar kunci yang macet tidak menahan penutupan.
    async fn closeData(&self) {
        let app = self.app.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || closeDataDir(&app.state::<appState>())).await;
    }

    /// Mengirim langkah penutupan ke UI.
    fn report(&self, step: appShutdown::shutdownStep) {
        let _ = self.app.emit("shutdownProgress", step);
    }
}

/// Memulai penutupan sekali: watchdog, langkah penutupan di latar, lalu keluar.
fn beginShutdown(app: &AppHandle) {
    if !appShutdown::markStarted() {
        return;
    }
    logging::appEvent("shutdown started");
    let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
    appShutdown::startWatchdog(appShutdown::shutdownDeadline, done.clone(), || {
        logging::appEvent("shutdown deadline reached; forcing exit");
        std::process::exit(1);
    });
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let ops = appShutdownOps { app: app.clone() };
        appShutdown::runShutdown(&ops, &appShutdown::stepTimeouts::default()).await;
        done.store(true, std::sync::atomic::Ordering::SeqCst);
        appShutdown::markFinished();
        app.exit(0);
    });
}

/// Memfokuskan jendela utama saat Arunika dibuka lagi.
fn focusMainWindow(app: &AppHandle) {
    logging::appEvent("second launch redirected to the running window");
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.unminimize();
        let _ = main.show();
        let _ = main.set_focus();
    }
}

/// Membuka folder data dan log siklus hidup di instance utama, setelah plugin single-instance menyaring peluncuran kedua.
fn openDataDirOnStartup(state: &appState) {
    let (data, lastError) = openConfiguredDataDir(state.configRoot.as_deref());
    if let Some(opened) = &data {
        logging::openAppLog(&opened.dataDir);
        *lockOrRecover(&state.sidecarLogPath) = Some(sidecarLogPathFor(&opened.dataDir));
    }
    logging::appEvent(&format!("Arunika {} started", env!("CARGO_PKG_VERSION")));
    if let Some(error) = &lastError {
        logging::appEvent(&format!("data folder could not be opened: {error}"));
    }
    *lockOrRecover(&state.data) = data;
    *lockOrRecover(&state.lastError) = lastError;
    state.dataReady.send_replace(true);
}

/// Membuka folder data dari config.json dan mengembalikan error-nya untuk UI.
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

/// Menjalankan aplikasi: state, task latar, command, dan langkah penutupan.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let sidecarLogPath = Arc::new(Mutex::new(None));
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            focusMainWindow(app);
            if let Some(path) = archiveArgument(args) {
                *lockOrRecover(&app.state::<appState>().openedArchive) = Some(path);
                let _ = app.emit("archiveOpened", ());
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .manage(appState {
            supervisor: Arc::new(sidecarSupervisor::sidecarSupervisor::new(
                sidecarLauncher(sidecarLogPath.clone()),
                sidecarSupervisor::supervisorTiming::default(),
            )),
            sidecarLogPath,
            gate: aiGate::aiGate::new(1),
            jobWake: Arc::new(Notify::new()),
            configRoot: appConfig::systemConfigRoot(),
            data: Mutex::new(None),
            lastError: Mutex::new(None),
            vramBytes: gpuProbe::largestDedicatedVram(),
            control: Mutex::new(Default::default()),
            activeAnswers: Mutex::new(Default::default()),
            openedArchive: Mutex::new(archiveArgument(std::env::args())),
            dataReady: tokio::sync::watch::channel(false).0,
        })
        .setup(|app| {
            openDataDirOnStartup(&app.state::<appState>());
            tauri::async_runtime::spawn(commands::runtimeControlCommands::runStartupFlow(app.handle().clone()));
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
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let state = handle.state::<appState>();
                let notify = |job: &db::jobRepository::job| {
                    if let Some(notebookId) = &job.notebookId {
                        let event = if job.kind == "generateStudio" { "studioChanged" } else { "sourcesChanged" };
                        let _ = handle.emit(event, json!({"notebookId": notebookId}));
                    }
                };
                jobWorker::runWorker(&state.data, &state.gate, &*state.supervisor, &state.jobWake, &clock::nowMillis, &notify)
                    .await;
            });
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
            moveDataDir,
            openFolder,
            commands::notebookCommands::listNotebooks,
            commands::notebookCommands::createNotebook,
            commands::notebookCommands::renameNotebook,
            commands::notebookCommands::setNotebookPinned,
            commands::notebookCommands::openNotebook,
            commands::notebookCommands::deleteNotebook,
            commands::notebookCommands::getLibraryStats,
            commands::settingsCommands::getUiSettings,
            commands::settingsCommands::saveUiSettings,
            commands::settingsCommands::getRerankEnabled,
            commands::settingsCommands::setRerankEnabled,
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
            commands::noteCommands::convertNoteToSource,
            commands::studioCommands::getStudioOptions,
            commands::studioCommands::getFlashcardStates,
            commands::studioCommands::setFlashcardState,
            commands::studioCommands::resetFlashcardStates,
            commands::studioCommands::getQuizAttempts,
            commands::studioCommands::startQuizAttempt,
            commands::studioCommands::answerQuizQuestion,
            commands::studioCommands::generateStudio,
            commands::studioCommands::listStudioOutputs,
            commands::studioCommands::getStudioOutput,
            commands::studioCommands::retryStudioOutput,
            commands::studioCommands::renameStudioOutput,
            commands::studioCommands::deleteStudioOutput,
            commands::studioCommands::getReportMarkdown,
            commands::studioCommands::exportReportMarkdown,
            commands::studioCommands::exportMindMapPng,
            commands::runtimeControlCommands::startRuntimeServer,
            commands::settingsCommands::getCollapsedPanels,
            commands::settingsCommands::saveCollapsedPanels,
            commands::archiveCommands::getExportEstimate,
            commands::archiveCommands::exportNotebook,
            commands::archiveCommands::pickArchive,
            commands::archiveCommands::inspectArchive,
            commands::archiveCommands::importNotebook,
            takeOpenedArchive
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| match event {
            tauri::RunEvent::WindowEvent { label, event: tauri::WindowEvent::CloseRequested { api, .. }, .. } => {
                logging::appEvent(&format!("window {label} close requested"));
                if label == "main" && !appShutdown::isFinished() {
                    api.prevent_close();
                    beginShutdown(app);
                }
            }
            tauri::RunEvent::WindowEvent { label, event: tauri::WindowEvent::Destroyed, .. } => {
                logging::appEvent(&format!("window {label} destroyed"));
            }
            tauri::RunEvent::ExitRequested { api, code, .. } => {
                logging::appEvent(&format!("exit requested with code {code:?}"));
                if !appShutdown::isFinished() {
                    api.prevent_exit();
                    beginShutdown(app);
                }
            }
            tauri::RunEvent::Exit => {
                logging::appEvent("event loop exited");
                if appShutdown::markStarted() {
                    logging::appEvent("shutdown started at exit");
                    let ops = appShutdownOps { app: app.clone() };
                    tauri::async_runtime::block_on(appShutdown::runShutdown(&ops, &appShutdown::stepTimeouts::atExit()));
                } else if !appShutdown::isFinished() {
                    closeDataDir(&app.state::<appState>());
                }
            }
            _ => {}
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// State aplikasi untuk tes tanpa sidecar.
    fn testState(data: Option<storage::openedDataDir>, ready: bool) -> appState {
        appState {
            supervisor: Arc::new(sidecarSupervisor::sidecarSupervisor::new(
                Arc::new(|| Box::pin(async { Err(sidecarClient::sidecarError::exited) })),
                sidecarSupervisor::supervisorTiming::default(),
            )),
            sidecarLogPath: Arc::new(Mutex::new(None)),
            gate: aiGate::aiGate::new(1),
            jobWake: Arc::new(Notify::new()),
            configRoot: None,
            data: Mutex::new(data),
            lastError: Mutex::new(None),
            vramBytes: None,
            control: Mutex::new(Default::default()),
            activeAnswers: Mutex::new(Default::default()),
            openedArchive: Mutex::new(None),
            dataReady: tokio::sync::watch::channel(ready).0,
        }
    }

    /// Status menunggu folder data startup selesai dibuka, lalu melaporkannya sudah terkonfigurasi.
    #[tokio::test]
    async fn statusWaitsForTheStartupDataFolder() {
        let root = tempfile::tempdir().unwrap();
        let state = Arc::new(testState(None, false));
        let waiting = tokio::spawn({
            let state = state.clone();
            async move { readyStatus(&state).await.configured }
        });
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert!(!waiting.is_finished());
        *lockOrRecover(&state.data) = Some(storage::openDataDir(root.path()).unwrap());
        state.dataReady.send_replace(true);
        assert!(waiting.await.unwrap());
    }

    /// Menutup folder data melakukan checkpoint dan menghapus file WAL.
    #[test]
    fn closeDataDirCheckpointsAndRemovesWal() {
        let root = tempfile::tempdir().unwrap();
        let opened = storage::openDataDir(root.path()).unwrap();
        db::notebookRepository::createNotebook(&opened.connection, "n1", "Thesis", 1).unwrap();
        let wal = root.path().join("arunika.db-wal");
        assert!(wal.exists());
        let state = testState(Some(opened), true);
        closeDataDir(&state);
        assert!(lockOrRecover(&state.data).is_none());
        assert!(!wal.exists());
    }

    /// Argumen .arunika pertama setelah nama program dikenali tanpa peduli huruf besar.
    #[test]
    fn archiveArgumentFindsTheArchivePath() {
        let args = |list: &[&str]| list.iter().map(|arg| arg.to_string()).collect::<Vec<_>>();
        assert_eq!(archiveArgument(args(&["a.arunika", "C:\\x\\Thesis.ARUNIKA"])), Some("C:\\x\\Thesis.ARUNIKA".into()));
        assert_eq!(archiveArgument(args(&["arunika.exe", "--flag", "notes.zip"])), None);
        assert_eq!(archiveArgument(args(&["arunika.exe"])), None);
    }
}
