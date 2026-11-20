//! Siklus hidup sidecar (Architecture.md 5.5, NFR-REL-01).
//!
//! - Sidecar dijalankan saat pertama dibutuhkan, lalu `initialize` dan `config.update` terakhir
//!   dikirim ulang setiap kali sidecar dijalankan, termasuk setelah restart.
//! - Sidecar yang crash dijalankan ulang dengan jeda 1, 2, lalu 4 detik. Setelah 3 kegagalan
//!   berturut-turut, supervisor berhenti mencoba sampai pengguna menekan restart manual.
//! - `ping` dikirim berkala. Jika tidak dijawab dalam batas waktu, sidecar dianggap macet,
//!   prosesnya dimatikan, dan dijalankan ulang pada request berikutnya.

use crate::sidecarClient::{sidecarClient, sidecarError};
use serde::Serialize;
use serde_json::{json, Value};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;

pub type launchFuture = Pin<Box<dyn Future<Output = Result<Arc<sidecarClient>, sidecarError>> + Send>>;
pub type launcher = Arc<dyn Fn() -> launchFuture + Send + Sync>;

pub const maxConsecutiveFailures: u32 = 3;
pub const pingInterval: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub enum sidecarHealth {
    idle,
    running,
    failed,
}

pub struct supervisorTiming {
    pub restartDelays: Vec<Duration>,
    pub pingTimeout: Duration,
}

impl Default for supervisorTiming {
    fn default() -> Self {
        Self {
            restartDelays: vec![Duration::from_secs(1), Duration::from_secs(2), Duration::from_secs(4)],
            pingTimeout: Duration::from_secs(10),
        }
    }
}

pub struct sidecarSupervisor {
    launch: launcher,
    timing: supervisorTiming,
    current: Mutex<Option<Arc<sidecarClient>>>,
    config: std::sync::Mutex<Option<Value>>,
    /// Kegagalan berturut-turut sejak request terakhir yang berhasil.
    failures: AtomicU32,
    stopped: AtomicBool,
}

impl sidecarSupervisor {
    pub fn new(launch: launcher, timing: supervisorTiming) -> Self {
        Self {
            launch,
            timing,
            current: Mutex::new(None),
            config: std::sync::Mutex::new(None),
            failures: AtomicU32::new(0),
            stopped: AtomicBool::new(false),
        }
    }

    pub async fn health(&self) -> sidecarHealth {
        if self.stopped.load(Ordering::SeqCst) {
            return sidecarHealth::failed;
        }
        match self.current.lock().await.as_ref() {
            Some(client) if !client.hasExited() => sidecarHealth::running,
            _ => sidecarHealth::idle,
        }
    }

    fn recordFailure(&self) {
        if self.failures.fetch_add(1, Ordering::SeqCst) + 1 >= maxConsecutiveFailures {
            self.stopped.store(true, Ordering::SeqCst);
        }
    }

    fn savedConfig(&self) -> Option<Value> {
        self.config.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    async fn launchAndConfigure(&self) -> Result<Arc<sidecarClient>, sidecarError> {
        let client = (self.launch)().await?;
        client.request("initialize", json!({"protocolVersion": 1})).await?;
        if let Some(config) = self.savedConfig() {
            client.request("config.update", config).await?;
        }
        Ok(client)
    }

    /// Klien yang hidup. Sidecar dijalankan (ulang) bila perlu, dengan jeda sesuai jumlah kegagalan.
    pub async fn client(&self) -> Result<Arc<sidecarClient>, sidecarError> {
        let mut slot = self.current.lock().await;
        if let Some(client) = slot.as_ref() {
            if !client.hasExited() {
                return Ok(client.clone());
            }
            *slot = None;
            self.recordFailure();
        }
        loop {
            if self.stopped.load(Ordering::SeqCst) {
                return Err(sidecarError::unavailable(
                    "the sidecar stopped after repeated failures; restart it from the app".into(),
                ));
            }
            let failures = self.failures.load(Ordering::SeqCst) as usize;
            if failures > 0 {
                let delays = &self.timing.restartDelays;
                tokio::time::sleep(delays[(failures - 1).min(delays.len() - 1)]).await;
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

    pub async fn request(&self, method: &str, params: Value) -> Result<Value, sidecarError> {
        let client = self.client().await?;
        let result = client.request(method, params).await;
        self.settle(&client, &result).await;
        result
    }

    /// Seperti `request`, tetapi notifikasi request ini diteruskan ke `notifications`. `onStart`
    /// menerima klien dan id request agar pemanggil bisa membatalkannya.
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

    async fn settle(&self, client: &Arc<sidecarClient>, result: &Result<Value, sidecarError>) {
        match result {
            // Sidecar menjawab (termasuk error RPC biasa), jadi kegagalan berturut-turut selesai.
            Ok(_) | Err(sidecarError::rpc { .. }) => self.failures.store(0, Ordering::SeqCst),
            // Sidecar mati di tengah request: dicatat sekarang agar status gagal langsung terlihat.
            Err(_) => self.forget(client).await,
        }
    }

    /// Melepas klien yang sudah mati dan mencatat satu kegagalan, kecuali sudah diganti.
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

    /// Satu pemeriksaan ping. Sidecar yang tidak menjawab tepat waktu dimatikan.
    pub async fn pingOnce(&self) {
        let client = match self.current.lock().await.as_ref() {
            Some(client) if !client.hasExited() => client.clone(),
            _ => return,
        };
        let answered = tokio::time::timeout(self.timing.pingTimeout, client.request("ping", json!({}))).await;
        if !matches!(answered, Ok(Ok(_))) {
            let _ = client.kill().await;
            self.forget(&client).await;
        }
    }

    /// Restart manual dari UI setelah supervisor berhenti (NFR-REL-01).
    pub async fn restart(&self) -> Result<(), sidecarError> {
        if let Some(client) = self.current.lock().await.take() {
            let _ = client.kill().await;
        }
        self.failures.store(0, Ordering::SeqCst);
        self.stopped.store(false, Ordering::SeqCst);
        self.client().await.map(|_| ())
    }

    pub async fn shutdown(&self) {
        if let Some(client) = self.current.lock().await.take() {
            let _ = client.shutdown().await;
        }
    }
}
