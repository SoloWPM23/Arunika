//! Siklus hidup model LM Studio: saat Arunika dibuka, saat model diganti, dan saat ditutup.
use crate::runtimeControl::{self, modelAction, modelsState, planEnsure, planRelease};
use serde::Serialize;
use std::path::PathBuf;

/// Model yang dijaga tetap termuat oleh Arunika.
#[derive(Debug, Clone, PartialEq)]
pub struct managedModels {
    pub baseUrl: String,
    pub chatModel: String,
    pub embeddingModel: String,
    pub contextWindow: u32,
}

/// Operasi LM Studio yang dibutuhkan siklus hidup model.
#[allow(async_fn_in_trait)]
pub trait controlIo {
    /// Memeriksa apakah server menjawab.
    async fn serverReachable(&self, baseUrl: &str) -> bool;
    /// Menyalakan server.
    async fn startServer(&self, baseUrl: &str) -> Result<(), String>;
    /// Mematikan server.
    async fn stopServer(&self) -> Result<(), String>;
    /// Mengambil instance termuat dan nama model.
    async fn listModels(&self, baseUrl: &str) -> Result<modelsState, String>;
    /// Menjalankan aksi load dan unload.
    async fn apply(&self, baseUrl: &str, actions: &[modelAction]) -> Result<(), String>;
}

/// Implementasi yang memakai REST API LM Studio dan CLI lms.
pub struct lmStudioIo {
    pub lms: PathBuf,
}

impl controlIo for lmStudioIo {
    /// Server dianggap menjawab jika daftar model bisa diambil.
    async fn serverReachable(&self, baseUrl: &str) -> bool {
        runtimeControl::listModels(baseUrl).await.is_ok()
    }
    /// Menyalakan server lewat lms.
    async fn startServer(&self, baseUrl: &str) -> Result<(), String> {
        runtimeControl::startServer(&self.lms, baseUrl).await
    }
    /// Mematikan server lewat lms.
    async fn stopServer(&self) -> Result<(), String> {
        runtimeControl::stopServer(&self.lms).await
    }
    /// Mengambil daftar model lewat REST API.
    async fn listModels(&self, baseUrl: &str) -> Result<modelsState, String> {
        runtimeControl::listModels(baseUrl).await
    }
    /// Menjalankan aksi lewat REST API.
    async fn apply(&self, baseUrl: &str, actions: &[modelAction]) -> Result<(), String> {
        runtimeControl::apply(baseUrl, actions).await
    }
}

/// Langkah startup yang ditampilkan splash.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub enum startupStep {
    checking,
    startingServer,
    loadingChat,
    loadingEmbedding,
    ready,
}

/// Jenis masalah startup.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub enum issueKind {
    serverStart,
    modelLoad,
}

/// Masalah saat startup beserta model dan detailnya.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct startupIssue {
    pub kind: issueKind,
    pub model: Option<String>,
    pub detail: String,
}

/// Progres startup untuk splash.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct startupProgress {
    pub step: startupStep,
    pub modelName: Option<String>,
    pub completed: u32,
    pub total: u32,
    pub finished: bool,
    pub issue: Option<startupIssue>,
}

impl startupProgress {
    /// Progres awal: sedang memeriksa.
    pub fn checking() -> Self {
        Self { step: startupStep::checking, modelName: None, completed: 0, total: 0, finished: false, issue: None }
    }
    /// Progres selesai tanpa kendali otomatis.
    pub fn readyWithoutControl() -> Self {
        Self { step: startupStep::ready, finished: true, ..Self::checking() }
    }
}

/// Hasil startup: server yang dinyalakan Arunika dan masalah pertama.
#[derive(Debug, Clone, PartialEq)]
pub struct startupOutcome {
    pub startedServer: bool,
    pub issue: Option<startupIssue>,
}

/// Menyalakan server lalu memastikan server menjawab.
async fn startServerChecked(io: &impl controlIo, baseUrl: &str) -> Result<(), String> {
    io.startServer(baseUrl).await?;
    if io.serverReachable(baseUrl).await { Ok(()) } else { Err(format!("the server did not answer at {baseUrl}")) }
}

/// Menyalakan server jika belum menjawab; true jika Arunika yang menyalakannya.
pub async fn ensureServer(io: &impl controlIo, baseUrl: &str) -> Result<bool, String> {
    if io.serverReachable(baseUrl).await {
        return Ok(false);
    }
    startServerChecked(io, baseUrl).await.map(|_| true)
}

/// Menyalakan server jika perlu, lalu memuat chat model dan embedding model.
pub async fn runStartup(io: &impl controlIo, target: &managedModels, report: impl Fn(startupProgress)) -> startupOutcome {
    let mut progress = startupProgress { total: 3, ..startupProgress::checking() };
    let mut outcome = startupOutcome { startedServer: false, issue: None };
    let finish = |mut progress: startupProgress, issue: Option<startupIssue>| {
        progress.step = startupStep::ready;
        progress.modelName = None;
        progress.finished = true;
        progress.issue = issue;
        progress
    };

    if !io.serverReachable(&target.baseUrl).await {
        progress.step = startupStep::startingServer;
        report(progress.clone());
        if let Err(detail) = startServerChecked(io, &target.baseUrl).await {
            outcome.issue = Some(startupIssue { kind: issueKind::serverStart, model: None, detail });
            report(finish(progress, outcome.issue.clone()));
            return outcome;
        }
        outcome.startedServer = true;
    }
    progress.completed = 1;

    let models = match io.listModels(&target.baseUrl).await {
        Ok(models) => models,
        Err(detail) => {
            outcome.issue = Some(startupIssue { kind: issueKind::serverStart, model: None, detail });
            report(finish(progress, outcome.issue.clone()));
            return outcome;
        }
    };
    let steps = [
        (startupStep::loadingChat, &target.chatModel, Some(target.contextWindow)),
        (startupStep::loadingEmbedding, &target.embeddingModel, None),
    ];
    for (step, modelKey, contextLength) in steps {
        let name = models.displayName(modelKey);
        progress.step = step;
        progress.modelName = Some(name.clone());
        report(progress.clone());
        let actions = planEnsure(&models.instances, modelKey, contextLength);
        if let Err(detail) = io.apply(&target.baseUrl, &actions).await {
            outcome.issue.get_or_insert(startupIssue { kind: issueKind::modelLoad, model: Some(name), detail });
        }
        progress.completed += 1;
    }
    report(finish(progress, outcome.issue.clone()));
    outcome
}

/// Melepas model lama yang diganti, lalu memastikan model baru termuat.
pub async fn applyModelChange(io: &impl controlIo, previous: Option<&managedModels>, next: &managedModels) -> Result<(), String> {
    let models = io.listModels(&next.baseUrl).await?;
    let mut actions = Vec::new();
    if let Some(previous) = previous {
        if previous.chatModel != next.chatModel {
            actions.extend(planRelease(&models.instances, &previous.chatModel));
        }
        if previous.embeddingModel != next.embeddingModel {
            actions.extend(planRelease(&models.instances, &previous.embeddingModel));
        }
    }
    actions.extend(planEnsure(&models.instances, &next.chatModel, Some(next.contextWindow)));
    actions.extend(planEnsure(&models.instances, &next.embeddingModel, None));
    io.apply(&next.baseUrl, &actions).await
}

/// Melepas kedua model, lalu mematikan server jika Arunika yang menyalakannya.
pub async fn releaseOnExit(io: &impl controlIo, target: &managedModels, startedServer: bool) -> Vec<String> {
    let mut errors = Vec::new();
    match io.listModels(&target.baseUrl).await {
        Ok(models) => {
            let mut actions = planRelease(&models.instances, &target.chatModel);
            actions.extend(planRelease(&models.instances, &target.embeddingModel));
            if let Err(error) = io.apply(&target.baseUrl, &actions).await {
                errors.push(error);
            }
        }
        Err(error) => errors.push(error),
    }
    if startedServer {
        if let Err(error) = io.stopServer().await {
            errors.push(error);
        }
    }
    errors
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtimeControl::loadedInstance;
    use std::cell::RefCell;

    /// LM Studio tiruan yang mencatat setiap panggilan.
    #[derive(Default)]
    struct fakeIo {
        running: RefCell<bool>,
        startFails: bool,
        failLoadOf: Option<&'static str>,
        instances: RefCell<Vec<loadedInstance>>,
        calls: RefCell<Vec<String>>,
    }

    impl controlIo for fakeIo {
        /// Mengembalikan status server tiruan.
        async fn serverReachable(&self, _: &str) -> bool {
            *self.running.borrow()
        }
        /// Mencatat start dan menyalakan server tiruan, atau gagal jika disiapkan.
        async fn startServer(&self, _: &str) -> Result<(), String> {
            self.calls.borrow_mut().push("start".into());
            if self.startFails {
                return Err("lms failed".into());
            }
            *self.running.borrow_mut() = true;
            Ok(())
        }
        /// Mencatat stop.
        async fn stopServer(&self) -> Result<(), String> {
            self.calls.borrow_mut().push("stop".into());
            Ok(())
        }
        /// Mengembalikan instance tiruan.
        async fn listModels(&self, _: &str) -> Result<modelsState, String> {
            Ok(modelsState {
                instances: self.instances.borrow().clone(),
                displayNames: vec![("gemma".into(), "Gemma 4 E2B".into())],
            })
        }
        /// Mencatat aksi dan gagal jika model yang dimuat adalah failLoadOf.
        async fn apply(&self, _: &str, actions: &[modelAction]) -> Result<(), String> {
            for action in actions {
                match action {
                    modelAction::load { modelKey, contextLength } => {
                        self.calls.borrow_mut().push(format!("load {modelKey} {contextLength:?}"));
                        if self.failLoadOf == Some(modelKey.as_str()) {
                            return Err("Failed to load model.".into());
                        }
                    }
                    modelAction::unload { instanceId } => self.calls.borrow_mut().push(format!("unload {instanceId}")),
                }
            }
            Ok(())
        }
    }

    /// Model target untuk tes.
    fn target() -> managedModels {
        managedModels {
            baseUrl: "http://127.0.0.1:505".into(),
            chatModel: "gemma".into(),
            embeddingModel: "nomic".into(),
            contextWindow: 8192,
        }
    }

    /// Membuat instance termuat untuk tes.
    fn instance(key: &str, context: u64) -> loadedInstance {
        loadedInstance { modelKey: key.into(), instanceId: key.into(), contextLength: Some(context) }
    }

    /// Server yang mati dinyalakan dan ditandai milik Arunika; server yang menyala dibiarkan.
    #[tokio::test]
    async fn ensureServerStartsOnlyAStoppedServer() {
        let io = fakeIo::default();
        assert_eq!(ensureServer(&io, "http://127.0.0.1:505").await, Ok(true));
        assert_eq!(ensureServer(&io, "http://127.0.0.1:505").await, Ok(false));
        assert_eq!(*io.calls.borrow(), ["start"]);
        let failing = fakeIo { startFails: true, ..fakeIo::default() };
        assert_eq!(ensureServer(&failing, "http://127.0.0.1:505").await, Err("lms failed".into()));
    }

    /// Startup menyalakan server lalu memuat kedua model.
    #[tokio::test]
    async fn startupStartsTheServerThenLoadsBothModels() {
        let io = fakeIo::default();
        let reports = RefCell::new(Vec::new());
        let outcome = runStartup(&io, &target(), |progress| reports.borrow_mut().push(progress)).await;
        assert_eq!(outcome, startupOutcome { startedServer: true, issue: None });
        assert_eq!(*io.calls.borrow(), ["start", "load gemma Some(8192)", "load nomic None"]);
        let reports = reports.into_inner();
        let steps: Vec<_> = reports.iter().map(|progress| (progress.step, progress.completed)).collect();
        assert_eq!(
            steps,
            [
                (startupStep::startingServer, 0),
                (startupStep::loadingChat, 1),
                (startupStep::loadingEmbedding, 2),
                (startupStep::ready, 3)
            ]
        );
        assert_eq!(reports[1].modelName.as_deref(), Some("Gemma 4 E2B"));
        assert!(reports[3].finished);
    }

    /// Startup memakai server dan model yang sudah berjalan.
    #[tokio::test]
    async fn startupKeepsARunningServerAndLoadedModels() {
        let io = fakeIo { running: RefCell::new(true), ..Default::default() };
        *io.instances.borrow_mut() = vec![instance("gemma", 8192), instance("nomic", 2048)];
        let outcome = runStartup(&io, &target(), |_| {}).await;
        assert_eq!(outcome, startupOutcome { startedServer: false, issue: None });
        assert!(io.calls.borrow().is_empty());
    }

    /// Startup melaporkan kegagalan server dan model.
    #[tokio::test]
    async fn startupReportsServerAndModelFailures() {
        let io = fakeIo { startFails: true, ..Default::default() };
        let outcome = runStartup(&io, &target(), |_| {}).await;
        assert_eq!(outcome.issue.unwrap().kind, issueKind::serverStart);
        assert_eq!(*io.calls.borrow(), ["start"]);

        let io = fakeIo { running: RefCell::new(true), failLoadOf: Some("gemma"), ..Default::default() };
        let outcome = runStartup(&io, &target(), |_| {}).await;
        let issue = outcome.issue.unwrap();
        assert_eq!((issue.kind, issue.model.as_deref()), (issueKind::modelLoad, Some("Gemma 4 E2B")));
        assert_eq!(*io.calls.borrow(), ["load gemma Some(8192)", "load nomic None"]);
    }

    /// Pergantian model melepas model lama lebih dulu.
    #[tokio::test]
    async fn modelChangeReleasesOldModelsFirst() {
        let io = fakeIo { running: RefCell::new(true), ..Default::default() };
        *io.instances.borrow_mut() = vec![instance("gemma", 8192), instance("nomic", 2048)];
        let next = managedModels { chatModel: "qwen".into(), ..target() };
        applyModelChange(&io, Some(&target()), &next).await.unwrap();
        assert_eq!(*io.calls.borrow(), ["unload gemma", "load qwen Some(8192)"]);

        let io = fakeIo { running: RefCell::new(true), ..Default::default() };
        *io.instances.borrow_mut() = vec![instance("gemma", 8192), instance("nomic", 2048)];
        let bigger = managedModels { contextWindow: 16384, ..target() };
        applyModelChange(&io, Some(&target()), &bigger).await.unwrap();
        assert_eq!(*io.calls.borrow(), ["unload gemma", "load gemma Some(16384)"]);
    }

    /// Saat keluar model dilepas dan server hanya dimatikan jika Arunika yang menyalakannya.
    #[tokio::test]
    async fn exitUnloadsModelsAndStopsOnlyAServerArunikaStarted() {
        let io = fakeIo { running: RefCell::new(true), ..Default::default() };
        *io.instances.borrow_mut() = vec![instance("gemma", 8192), instance("nomic", 2048), instance("other", 4096)];
        assert!(releaseOnExit(&io, &target(), true).await.is_empty());
        assert_eq!(*io.calls.borrow(), ["unload gemma", "unload nomic", "stop"]);

        let io = fakeIo { running: RefCell::new(true), ..Default::default() };
        *io.instances.borrow_mut() = vec![instance("gemma", 8192)];
        releaseOnExit(&io, &target(), false).await;
        assert_eq!(*io.calls.borrow(), ["unload gemma"]);
    }
}
