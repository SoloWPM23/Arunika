//! Supervisor sidecar: menjalankan, menjalankan ulang, ping, dan mematikan proses sidecar.
use crate::logging::appEvent;
use crate::sidecarClient::{sidecarClient, sidecarError};
use serde::Serialize;
use serde_json::{json, Value};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

/// Future yang menghasilkan klien sidecar baru.
pub type launchFuture = Pin<Box<dyn Future<Output = Result<Arc<sidecarClient>, sidecarError>> + Send>>;
/// Fungsi yang menjalankan sidecar baru.
pub type launcher = Arc<dyn Fn() -> launchFuture + Send + Sync>;

/// Jumlah kegagalan berturut-turut sebelum supervisor berhenti.
pub const maxConsecutiveFailures: u32 = 3;
/// Jeda antar-ping sidecar.
pub const pingInterval: Duration = Duration::from_secs(30);

/// Status sidecar untuk UI.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub enum sidecarHealth {
    idle,
    running,
    failed,
}

/// Jeda restart, batas waktu ping, batas waktu peluncuran, dan batas tunggu saat shutdown.
pub struct supervisorTiming {
    pub restartDelays: Vec<Duration>,
    pub pingTimeout: Duration,
    pub launchTimeout: Duration,
    pub shutdownWait: Duration,
}

impl Default for supervisorTiming {
    /// Jeda restart 1, 2, dan 4 detik, batas ping 10 detik, peluncuran 30 detik, dan tunggu shutdown 5 detik.
    fn default() -> Self {
        Self {
            restartDelays: vec![Duration::from_secs(1), Duration::from_secs(2), Duration::from_secs(4)],
            pingTimeout: Duration::from_secs(10),
            launchTimeout: Duration::from_secs(30),
            shutdownWait: Duration::from_secs(5),
        }
    }
}

/// Pengelola klien sidecar aktif beserta konfigurasi dan hitungan kegagalannya.
pub struct sidecarSupervisor {
    launch: launcher,
    timing: supervisorTiming,
    current: Mutex<Option<Arc<sidecarClient>>>,
    config: std::sync::Mutex<Option<Value>>,
    failures: AtomicU32,
    stopped: AtomicBool,
    closing: AtomicBool,
}

impl sidecarSupervisor {
    /// Membuat supervisor tanpa sidecar berjalan.
    pub fn new(launch: launcher, timing: supervisorTiming) -> Self {
        Self {
            launch,
            timing,
            current: Mutex::new(None),
            config: std::sync::Mutex::new(None),
            failures: AtomicU32::new(0),
            stopped: AtomicBool::new(false),
            closing: AtomicBool::new(false),
        }
    }

    /// Mengembalikan status sidecar.
    pub async fn health(&self) -> sidecarHealth {
        if self.stopped.load(Ordering::SeqCst) {
            return sidecarHealth::failed;
        }
        match self.current.lock().await.as_ref() {
            Some(client) if !client.hasExited() => sidecarHealth::running,
            _ => sidecarHealth::idle,
        }
    }

    /// Mencatat kegagalan dan berhenti setelah batas tercapai.
    fn recordFailure(&self) {
        if self.failures.fetch_add(1, Ordering::SeqCst) + 1 >= maxConsecutiveFailures {
            self.stopped.store(true, Ordering::SeqCst);
        }
    }

    /// Mengambil konfigurasi runtime terakhir.
    fn savedConfig(&self) -> Option<Value> {
        self.config.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    /// Menjalankan sidecar, mengirim initialize, lalu mengirim ulang konfigurasi terakhir, dalam batas waktu peluncuran.
    async fn launchAndConfigure(&self) -> Result<Arc<sidecarClient>, sidecarError> {
        let begin = Instant::now();
        let launch = async {
            let client = (self.launch)().await?;
            client.request("initialize", json!({"protocolVersion": 1})).await?;
            if let Some(config) = self.savedConfig() {
                client.request("config.update", config).await?;
            }
            Ok(client)
        };
        let result = match tokio::time::timeout(self.timing.launchTimeout, launch).await {
            Ok(result) => result,
            Err(_) => Err(sidecarError::unavailable(format!(
                "the sidecar did not start within {} seconds",
                self.timing.launchTimeout.as_secs()
            ))),
        };
        match &result {
            Ok(_) => appEvent(&format!("sidecar started in {} ms", begin.elapsed().as_millis())),
            Err(error) => appEvent(&format!("sidecar failed to start after {} ms: {error}", begin.elapsed().as_millis())),
        }
        result
    }

    /// Error saat Arunika sedang menutup.
    fn closingError() -> sidecarError {
        sidecarError::unavailable("Arunika is closing".into())
    }

    /// Mengembalikan klien yang hidup, menjalankan ulang sidecar dengan jeda jika perlu.
    pub async fn client(&self) -> Result<Arc<sidecarClient>, sidecarError> {
        let mut slot = self.current.lock().await;
        if let Some(client) = slot.as_ref() {
            if !client.hasExited() {
                return Ok(client.clone());
            }
            *slot = None;
            appEvent("sidecar exited unexpectedly");
            self.recordFailure();
        }
        loop {
            if self.closing.load(Ordering::SeqCst) {
                return Err(Self::closingError());
            }
            if self.stopped.load(Ordering::SeqCst) {
                return Err(sidecarError::unavailable(
                    "the sidecar stopped after repeated failures; restart it from the app".into(),
                ));
            }
            let failures = self.failures.load(Ordering::SeqCst) as usize;
            if failures > 0 {
                let delays = &self.timing.restartDelays;
                tokio::time::sleep(delays[(failures - 1).min(delays.len() - 1)]).await;
                if self.closing.load(Ordering::SeqCst) {
                    return Err(Self::closingError());
                }
            }
            match self.launchAndConfigure().await {
                Ok(client) => {
                    *slot = Some(client.clone());
                    return Ok(client);
                }
                Err(_) => self.recordFailure(),
            }
        }
    }

    /// Mengirim request lewat klien yang hidup.
    pub async fn request(&self, method: &str, params: Value) -> Result<Value, sidecarError> {
        let client = self.client().await?;
        let result = client.request(method, params).await;
        self.settle(&client, &result).await;
        result
    }

    /// Mengirim request streaming lewat klien yang hidup.
    pub async fn requestStreaming(
        &self,
        method: &str,
        params: Value,
        notifications: tokio::sync::mpsc::UnboundedSender<Value>,
        onStart: impl FnOnce(Arc<sidecarClient>, u64),
    ) -> Result<Value, sidecarError> {
        let client = self.client().await?;
        let starter = client.clone();
        let result = client.requestStreaming(method, params, notifications, move |id| onStart(starter, id)).await;
        self.settle(&client, &result).await;
        result
    }

    /// Mengosongkan hitungan kegagalan jika sidecar menjawab, atau melepas klien jika mati.
    async fn settle(&self, client: &Arc<sidecarClient>, result: &Result<Value, sidecarError>) {
        match result {
            Ok(_) | Err(sidecarError::rpc { .. }) => self.failures.store(0, Ordering::SeqCst),
            Err(_) => self.forget(client).await,
        }
    }

    /// Melepas klien yang mati dan mencatat kegagalan, kecuali sudah diganti.
    async fn forget(&self, client: &Arc<sidecarClient>) {
        let mut slot = self.current.lock().await;
        if slot.as_ref().is_some_and(|current| Arc::ptr_eq(current, client)) {
            *slot = None;
            self.recordFailure();
        }
    }

    /// Menyimpan konfigurasi untuk restart berikutnya lalu mengirimkannya ke sidecar.
    pub async fn configure(&self, config: Value) -> Result<(), sidecarError> {
        *self.config.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(config.clone());
        self.request("config.update", config).await.map(|_| ())
    }

    /// Mem-ping sidecar dan mematikannya jika tidak menjawab tepat waktu.
    pub async fn pingOnce(&self) {
        let client = match self.current.lock().await.as_ref() {
            Some(client) if !client.hasExited() => client.clone(),
            _ => return,
        };
        let answered = tokio::time::timeout(self.timing.pingTimeout, client.request("ping", json!({}))).await;
        if !matches!(answered, Ok(Ok(_))) {
            appEvent("sidecar did not answer ping and was stopped");
            let _ = client.kill().await;
            self.forget(&client).await;
        }
    }

    /// Menjalankan ulang sidecar secara manual dan mengosongkan hitungan kegagalan.
    pub async fn restart(&self) -> Result<(), sidecarError> {
        if let Some(client) = self.current.lock().await.take() {
            let _ = client.kill().await;
        }
        self.failures.store(0, Ordering::SeqCst);
        self.stopped.store(false, Ordering::SeqCst);
        self.client().await.map(|_| ())
    }

    /// Mencegah peluncuran baru lalu mematikan sidecar, tanpa menunggu peluncuran yang macet melewati batas tunggu.
    pub async fn shutdown(&self) {
        self.closing.store(true, Ordering::SeqCst);
        let Ok(mut slot) = tokio::time::timeout(self.timing.shutdownWait, self.current.lock()).await else {
            appEvent("sidecar shutdown skipped: a launch is still holding the client");
            return;
        };
        if let Some(client) = slot.take() {
            drop(slot);
            let _ = client.shutdown().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Supervisor dengan peluncur yang tidak pernah selesai.
    fn hangingSupervisor() -> Arc<sidecarSupervisor> {
        let launch: launcher = Arc::new(|| Box::pin(std::future::pending()));
        let timing = supervisorTiming {
            restartDelays: vec![Duration::from_millis(10)],
            pingTimeout: Duration::from_millis(100),
            launchTimeout: Duration::from_millis(300),
            shutdownWait: Duration::from_millis(100),
        };
        Arc::new(sidecarSupervisor::new(launch, timing))
    }

    /// Shutdown selesai cepat walau peluncuran yang macet masih memegang klien.
    #[tokio::test]
    async fn shutdownDoesNotWaitForAHangingLaunch() {
        let supervisor = hangingSupervisor();
        let pending = tokio::spawn({
            let supervisor = supervisor.clone();
            async move { supervisor.client().await }
        });
        tokio::time::sleep(Duration::from_millis(50)).await;
        let begin = Instant::now();
        supervisor.shutdown().await;
        assert!(begin.elapsed() < Duration::from_secs(1));
        let result = tokio::time::timeout(Duration::from_secs(2), pending).await.unwrap().unwrap();
        assert!(matches!(result, Err(sidecarError::unavailable(_))));
    }

    /// Setelah shutdown, request baru tidak menjalankan sidecar lagi.
    #[tokio::test]
    async fn noLaunchAfterShutdown() {
        let supervisor = hangingSupervisor();
        supervisor.shutdown().await;
        let begin = Instant::now();
        let result = supervisor.request("ping", json!({})).await;
        assert!(begin.elapsed() < Duration::from_millis(200));
        assert!(matches!(result, Err(sidecarError::unavailable(message)) if message.contains("closing")));
    }
}
