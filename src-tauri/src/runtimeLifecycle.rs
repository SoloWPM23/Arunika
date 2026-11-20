//! Siklus hidup model di LM Studio (Milestone 6A): saat Arunika dibuka, saat model diganti,
//! dan saat Arunika ditutup. Akses ke LM Studio lewat `controlIo` agar urutannya bisa dites.

use crate::runtimeControl::{self, modelAction, modelsState, planEnsure, planRelease};
use serde::Serialize;
use std::path::PathBuf;

/// Model yang dijaga tetap termuat. Hanya ada jika onboarding selesai, pengaturan lengkap,
/// perilaku otomatis aktif, dan LM Studio ada di komputer ini.
#[derive(Debug, Clone, PartialEq)]
pub struct managedModels {
    pub baseUrl: String,
    pub chatModel: String,
    pub embeddingModel: String,
    pub contextWindow: u32,
}

#[allow(async_fn_in_trait)]
pub trait controlIo {
    async fn serverReachable(&self, baseUrl: &str) -> bool;
    async fn startServer(&self, baseUrl: &str) -> Result<(), String>;
    async fn stopServer(&self) -> Result<(), String>;
    async fn listModels(&self, baseUrl: &str) -> Result<modelsState, String>;
    async fn apply(&self, baseUrl: &str, actions: &[modelAction]) -> Result<(), String>;
}

/// Implementasi sungguhan: REST API LM Studio dan CLI `lms`.
pub struct lmStudioIo {
    pub lms: PathBuf,
}

impl controlIo for lmStudioIo {
    async fn serverReachable(&self, baseUrl: &str) -> bool {
        runtimeControl::listModels(baseUrl).await.is_ok()
    }
    async fn startServer(&self, baseUrl: &str) -> Result<(), String> {
        runtimeControl::startServer(&self.lms, baseUrl).await
    }
    async fn stopServer(&self) -> Result<(), String> {
        runtimeControl::stopServer(&self.lms).await
    }
    async fn listModels(&self, baseUrl: &str) -> Result<modelsState, String> {
        runtimeControl::listModels(baseUrl).await
    }
    async fn apply(&self, baseUrl: &str, actions: &[modelAction]) -> Result<(), String> {
        runtimeControl::apply(baseUrl, actions).await
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub enum startupStep {
    checking,
    startingServer,
    loadingChat,
    loadingEmbedding,
    ready,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub enum issueKind {
    serverStart,
    modelLoad,
}

/// Kegagalan saat Arunika dibuka, ditampilkan di splash lalu di jendela utama.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct startupIssue {
    pub kind: issueKind,
    /// Nama tampilan model untuk `modelLoad`.
    pub model: Option<String>,
    pub detail: String,
}

/// Progres yang ditampilkan splash. `completed` dari `total` langkah (server, chat model, embedding model).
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
    pub fn checking() -> Self {
        Self { step: startupStep::checking, modelName: None, completed: 0, total: 0, finished: false, issue: None }
    }
    pub fn readyWithoutControl() -> Self {
        Self { step: startupStep::ready, finished: true, ..Self::checking() }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct startupOutcome {
    /// Server dinyalakan oleh Arunika, sehingga dimatikan lagi saat Arunika ditutup.
    pub startedServer: bool,
    pub issue: Option<startupIssue>,
}

/// Menyalakan server jika belum menyala, lalu memuat chat model dan embedding model.
/// Kegagalan memuat satu model tidak menghentikan pemuatan model lainnya.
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
        let started = match io.startServer(&target.baseUrl).await {
            Ok(()) if io.serverReachable(&target.baseUrl).await => Ok(()),
            Ok(()) => Err(format!("the server did not answer at {}", target.baseUrl)),
            Err(error) => Err(error),
        };
        if let Err(detail) = started {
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

/// Model lama dilepas lebih dulu, lalu model yang dipilih dimuat (keputusan 6A nomor 1 dan 2).
/// Mengganti context window memuat ulang chat model dengan context baru.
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

/// Saat Arunika ditutup: kedua model dilepas, lalu server dimatikan jika Arunika yang menyalakannya.
/// Model tetap termuat saat server mati, jadi unload harus lebih dulu.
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
        async fn serverReachable(&self, _: &str) -> bool {
            *self.running.borrow()
        }
        async fn startServer(&self, _: &str) -> Result<(), String> {
            self.calls.borrow_mut().push("start".into());
            if self.startFails {
                return Err("lms failed".into());
            }
            *self.running.borrow_mut() = true;
            Ok(())
        }
        async fn stopServer(&self) -> Result<(), String> {
            self.calls.borrow_mut().push("stop".into());
            Ok(())
        }
        async fn listModels(&self, _: &str) -> Result<modelsState, String> {
            Ok(modelsState {
                instances: self.instances.borrow().clone(),
                displayNames: vec![("gemma".into(), "Gemma 4 E2B".into())],
            })
        }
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

    fn target() -> managedModels {
        managedModels {
            baseUrl: "http://127.0.0.1:505".into(),
            chatModel: "gemma".into(),
            embeddingModel: "nomic".into(),
            contextWindow: 8192,
        }
    }

    fn instance(key: &str, context: u64) -> loadedInstance {
        loadedInstance { modelKey: key.into(), instanceId: key.into(), contextLength: Some(context) }
    }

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

    #[tokio::test]
    async fn startupKeepsARunningServerAndLoadedModels() {
        let io = fakeIo { running: RefCell::new(true), ..Default::default() };
        *io.instances.borrow_mut() = vec![instance("gemma", 8192), instance("nomic", 2048)];
        let outcome = runStartup(&io, &target(), |_| {}).await;
        assert_eq!(outcome, startupOutcome { startedServer: false, issue: None });
        assert!(io.calls.borrow().is_empty());
    }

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
        // Embedding model tetap dimuat walaupun chat model gagal.
        assert_eq!(*io.calls.borrow(), ["load gemma Some(8192)", "load nomic None"]);
    }

    #[tokio::test]
    async fn modelChangeReleasesOldModelsFirst() {
        let io = fakeIo { running: RefCell::new(true), ..Default::default() };
        *io.instances.borrow_mut() = vec![instance("gemma", 8192), instance("nomic", 2048)];
        let next = managedModels { chatModel: "qwen".into(), ..target() };
        applyModelChange(&io, Some(&target()), &next).await.unwrap();
        assert_eq!(*io.calls.borrow(), ["unload gemma", "load qwen Some(8192)"]);

        // Context window berubah: chat model dimuat ulang dengan context baru.
        let io = fakeIo { running: RefCell::new(true), ..Default::default() };
        *io.instances.borrow_mut() = vec![instance("gemma", 8192), instance("nomic", 2048)];
        let bigger = managedModels { contextWindow: 16384, ..target() };
        applyModelChange(&io, Some(&target()), &bigger).await.unwrap();
        assert_eq!(*io.calls.borrow(), ["unload gemma", "load gemma Some(16384)"]);
    }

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
