//! Penutupan aplikasi: langkah berurutan dengan batas waktu, progres untuk UI, dan watchdog.
use crate::logging::appEvent;
use serde::Serialize;
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Batas waktu total penutupan sebelum watchdog memaksa proses berhenti.
pub const shutdownDeadline: Duration = Duration::from_secs(60);

/// Penanda bahwa penutupan sudah dimulai.
static started: AtomicBool = AtomicBool::new(false);
/// Penanda bahwa semua langkah penutupan sudah selesai.
static finished: AtomicBool = AtomicBool::new(false);

/// Langkah penutupan yang ditampilkan di overlay.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub enum shutdownStep {
    stoppingWork,
    releasingModels,
    stoppingSidecar,
    closingData,
    done,
}

/// Batas waktu setiap langkah penutupan.
#[derive(Debug, Clone)]
pub struct stepTimeouts {
    pub stoppingWork: Duration,
    pub releasingModels: Duration,
    pub stoppingSidecar: Duration,
    pub closingData: Duration,
}

impl Default for stepTimeouts {
    /// Batas per langkah yang jumlahnya di bawah batas total.
    fn default() -> Self {
        Self {
            stoppingWork: Duration::from_secs(5),
            releasingModels: Duration::from_secs(35),
            stoppingSidecar: Duration::from_secs(10),
            closingData: Duration::from_secs(5),
        }
    }
}

impl stepTimeouts {
    /// Batas pendek saat Windows atau installer mengakhiri aplikasi dan hanya memberi beberapa detik.
    pub fn atExit() -> Self {
        Self {
            stoppingWork: Duration::from_secs(2),
            releasingModels: Duration::from_secs(8),
            stoppingSidecar: Duration::from_secs(3),
            closingData: Duration::from_secs(3),
        }
    }
}

/// Hasil satu langkah penutupan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum stepOutcome {
    completed,
    timedOut,
}

/// Operasi yang dijalankan selama penutupan.
pub trait shutdownOps: Send + Sync {
    /// Menghentikan jawaban chat dan pembuatan output Studio yang sedang berjalan.
    fn stopWork(&self) -> impl Future<Output = ()> + Send;
    /// Melepas model dan mematikan server LM Studio jika Arunika yang menyalakannya.
    fn releaseModels(&self) -> impl Future<Output = ()> + Send;
    /// Mematikan sidecar.
    fn stopSidecar(&self) -> impl Future<Output = ()> + Send;
    /// Menutup database.
    fn closeData(&self) -> impl Future<Output = ()> + Send;
    /// Mengirim langkah yang sedang berjalan ke UI.
    fn report(&self, step: shutdownStep);
}

/// Memeriksa apakah penutupan sudah dimulai.
pub fn isShuttingDown() -> bool {
    started.load(Ordering::SeqCst)
}

/// Memeriksa apakah semua langkah penutupan sudah selesai.
pub fn isFinished() -> bool {
    finished.load(Ordering::SeqCst)
}

/// Menandai penutupan dimulai; hanya panggilan pertama yang mengembalikan true.
pub fn markStarted() -> bool {
    !started.swap(true, Ordering::SeqCst)
}

/// Menandai semua langkah penutupan selesai.
pub fn markFinished() {
    finished.store(true, Ordering::SeqCst);
}

/// Menjalankan satu langkah dengan batas waktu dan mencatat durasinya.
async fn runStep(name: &str, limit: Duration, work: impl Future<Output = ()>) -> stepOutcome {
    let begin = Instant::now();
    let outcome = match tokio::time::timeout(limit, work).await {
        Ok(()) => stepOutcome::completed,
        Err(_) => stepOutcome::timedOut,
    };
    let elapsed = begin.elapsed().as_millis();
    match outcome {
        stepOutcome::completed => appEvent(&format!("shutdown {name} finished in {elapsed} ms")),
        stepOutcome::timedOut => appEvent(&format!("shutdown {name} timed out after {elapsed} ms")),
    }
    outcome
}

/// Menjalankan semua langkah penutupan secara berurutan; langkah yang habis waktu tidak menghentikan langkah berikutnya.
pub async fn runShutdown(ops: &impl shutdownOps, timeouts: &stepTimeouts) -> Vec<(shutdownStep, stepOutcome)> {
    let begin = Instant::now();
    let mut outcomes = Vec::new();
    ops.report(shutdownStep::stoppingWork);
    outcomes.push((shutdownStep::stoppingWork, runStep("stopWork", timeouts.stoppingWork, ops.stopWork()).await));
    ops.report(shutdownStep::releasingModels);
    outcomes.push((shutdownStep::releasingModels, runStep("releaseModels", timeouts.releasingModels, ops.releaseModels()).await));
    ops.report(shutdownStep::stoppingSidecar);
    outcomes.push((shutdownStep::stoppingSidecar, runStep("stopSidecar", timeouts.stoppingSidecar, ops.stopSidecar()).await));
    ops.report(shutdownStep::closingData);
    outcomes.push((shutdownStep::closingData, runStep("closeData", timeouts.closingData, ops.closeData()).await));
    ops.report(shutdownStep::done);
    appEvent(&format!("shutdown finished in {} ms", begin.elapsed().as_millis()));
    outcomes
}

/// Menjalankan onExpire di thread terpisah jika penutupan belum selesai saat batas waktu habis.
pub fn startWatchdog(deadline: Duration, done: Arc<AtomicBool>, onExpire: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || {
        let begin = Instant::now();
        while begin.elapsed() < deadline {
            if done.load(Ordering::SeqCst) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        if !done.load(Ordering::SeqCst) {
            onExpire();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// Operasi tiruan yang mencatat urutan dan bisa membuat satu langkah macet.
    #[derive(Default)]
    struct fakeOps {
        hangAt: Option<&'static str>,
        calls: Mutex<Vec<String>>,
    }

    impl fakeOps {
        /// Mencatat langkah lalu menunggu tanpa batas jika langkah itu disiapkan macet.
        async fn step(&self, name: &'static str) {
            self.calls.lock().unwrap().push(name.to_string());
            if self.hangAt == Some(name) {
                std::future::pending::<()>().await;
            }
        }
    }

    impl shutdownOps for fakeOps {
        /// Mencatat stopWork.
        async fn stopWork(&self) {
            self.step("stopWork").await
        }
        /// Mencatat releaseModels.
        async fn releaseModels(&self) {
            self.step("releaseModels").await
        }
        /// Mencatat stopSidecar.
        async fn stopSidecar(&self) {
            self.step("stopSidecar").await
        }
        /// Mencatat closeData.
        async fn closeData(&self) {
            self.step("closeData").await
        }
        /// Mencatat langkah yang dilaporkan ke UI.
        fn report(&self, step: shutdownStep) {
            self.calls.lock().unwrap().push(format!("report {step:?}"));
        }
    }

    /// Batas waktu singkat untuk tes.
    fn short() -> stepTimeouts {
        let limit = Duration::from_millis(100);
        stepTimeouts { stoppingWork: limit, releasingModels: limit, stoppingSidecar: limit, closingData: limit }
    }

    /// Semua langkah berjalan berurutan dan setiap langkah dilaporkan ke UI.
    #[tokio::test]
    async fn stepsRunInOrderAndAreReported() {
        let ops = fakeOps::default();
        let outcomes = runShutdown(&ops, &short()).await;
        assert!(outcomes.iter().all(|(_, outcome)| *outcome == stepOutcome::completed));
        assert_eq!(
            *ops.calls.lock().unwrap(),
            [
                "report stoppingWork", "stopWork", "report releasingModels", "releaseModels", "report stoppingSidecar",
                "stopSidecar", "report closingData", "closeData", "report done",
            ]
        );
    }

    /// Langkah yang macet habis waktu dan langkah berikutnya tetap berjalan.
    #[tokio::test]
    async fn hangingStepTimesOutAndLaterStepsStillRun() {
        let ops = fakeOps { hangAt: Some("releaseModels"), ..Default::default() };
        let begin = Instant::now();
        let outcomes = runShutdown(&ops, &short()).await;
        assert!(begin.elapsed() < Duration::from_secs(2));
        assert_eq!(outcomes[1], (shutdownStep::releasingModels, stepOutcome::timedOut));
        assert_eq!(outcomes[3], (shutdownStep::closingData, stepOutcome::completed));
        assert!(ops.calls.lock().unwrap().contains(&"closeData".to_string()));
    }

    /// Watchdog berjalan jika penutupan belum selesai dan diam jika sudah selesai.
    #[test]
    fn watchdogFiresOnlyWhenShutdownDoesNotFinish() {
        let fired = Arc::new(AtomicBool::new(false));
        let flag = fired.clone();
        startWatchdog(Duration::from_millis(100), Arc::new(AtomicBool::new(false)), move || flag.store(true, Ordering::SeqCst));
        let quiet = Arc::new(AtomicBool::new(false));
        let quietFlag = quiet.clone();
        startWatchdog(Duration::from_millis(100), Arc::new(AtomicBool::new(true)), move || quietFlag.store(true, Ordering::SeqCst));
        std::thread::sleep(Duration::from_millis(400));
        assert!(fired.load(Ordering::SeqCst));
        assert!(!quiet.load(Ordering::SeqCst));
    }

    /// Batas penutupan saat aplikasi diakhiri Windows atau installer tetap di bawah 20 detik.
    #[test]
    fn atExitStaysWithinFewSeconds() {
        let limits = stepTimeouts::atExit();
        let total = limits.stoppingWork + limits.releasingModels + limits.stoppingSidecar + limits.closingData;
        assert!(total < Duration::from_secs(20));
    }
}
