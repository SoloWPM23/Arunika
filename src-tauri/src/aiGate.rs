//! Pengatur slot runtime model antara chat dan langkah job, dengan chat didahulukan.
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::Notify;

/// Jumlah slot terpakai, chat yang menunggu, dan status langkah job.
#[derive(Default)]
struct gateState {
    inUse: usize,
    chatWaiting: usize,
    jobRunning: bool,
}

/// Gerbang akses runtime model dengan jumlah slot yang bisa diubah.
pub struct aiGate {
    slots: AtomicUsize,
    state: Mutex<gateState>,
    changed: Notify,
}

/// Izin satu slot yang dilepas saat di-drop.
pub struct gatePermit {
    gate: Arc<aiGate>,
    isJob: bool,
}

impl Drop for gatePermit {
    /// Melepas slot dan membangunkan yang menunggu.
    fn drop(&mut self) {
        {
            let mut state = self.gate.lock();
            state.inUse -= 1;
            if self.isJob {
                state.jobRunning = false;
            }
        }
        self.gate.changed.notify_waiters();
    }
}

impl aiGate {
    /// Membuat gerbang dengan minimal satu slot.
    pub fn new(slots: usize) -> Arc<Self> {
        Arc::new(Self { slots: AtomicUsize::new(slots.max(1)), state: Mutex::new(gateState::default()), changed: Notify::new() })
    }

    /// Mengunci state gerbang, termasuk setelah poisoned.
    fn lock(&self) -> std::sync::MutexGuard<'_, gateState> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Mengembalikan jumlah slot saat ini.
    pub fn slots(&self) -> usize {
        self.slots.load(Ordering::SeqCst)
    }

    /// Mengubah jumlah slot dan membangunkan yang menunggu.
    pub fn setSlots(&self, slots: usize) {
        self.slots.store(slots.max(1), Ordering::SeqCst);
        self.changed.notify_waiters();
    }

    /// Menunggu slot: job hanya satu sekaligus dan mengalah jika ada chat yang menunggu.
    async fn acquire(self: &Arc<Self>, isJob: bool) -> gatePermit {
        if !isJob {
            self.lock().chatWaiting += 1;
        }
        loop {
            let notified = self.changed.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            {
                let mut state = self.lock();
                let free = state.inUse < self.slots();
                let allowed = if isJob { free && !state.jobRunning && state.chatWaiting == 0 } else { free };
                if allowed {
                    state.inUse += 1;
                    if isJob {
                        state.jobRunning = true;
                    } else {
                        state.chatWaiting -= 1;
                    }
                    return gatePermit { gate: self.clone(), isJob };
                }
            }
            notified.await;
        }
    }

    /// Mengambil slot untuk langkah job.
    pub async fn acquireJob(self: &Arc<Self>) -> gatePermit {
        self.acquire(true).await
    }

    /// Mengambil slot untuk chat.
    pub async fn acquireChat(self: &Arc<Self>) -> gatePermit {
        self.acquire(false).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use tokio::time::timeout;

    /// Batas waktu singkat untuk memastikan sesuatu masih menunggu.
    const short: Duration = Duration::from_millis(50);

    /// Hanya satu langkah job berjalan walau slot masih tersisa.
    #[tokio::test]
    async fn onlyOneJobStepAtATimeEvenWithSpareSlots() {
        let gate = aiGate::new(4);
        let first = gate.acquireJob().await;
        assert!(timeout(short, gate.acquireJob()).await.is_err());
        drop(first);
        assert!(timeout(short, gate.acquireJob()).await.is_ok());
    }

    /// Chat berjalan bersamaan dengan job jika ada dua slot.
    #[tokio::test]
    async fn chatRunsAlongsideAJobWhenThereAreTwoSlots() {
        let gate = aiGate::new(2);
        let _job = gate.acquireJob().await;
        assert!(timeout(short, gate.acquireChat()).await.is_ok());
    }

    /// Dengan satu slot, chat menunggu langkah job lalu didahulukan dari job berikutnya.
    #[tokio::test]
    async fn withOneSlotChatWaitsForTheStepThenGoesFirst() {
        let gate = aiGate::new(1);
        let job = gate.acquireJob().await;
        let chat = tokio::spawn({
            let gate = gate.clone();
            async move { gate.acquireChat().await }
        });
        tokio::time::sleep(short).await;
        assert!(!chat.is_finished(), "chat must wait for the running job step");
        let nextJob = tokio::spawn({
            let gate = gate.clone();
            async move { gate.acquireJob().await }
        });
        tokio::time::sleep(short).await;
        drop(job);
        let chatPermit = timeout(Duration::from_secs(1), chat).await.unwrap().unwrap();
        tokio::time::sleep(short).await;
        assert!(!nextJob.is_finished(), "the next job step waits until the chat is done");
        drop(chatPermit);
        assert!(timeout(Duration::from_secs(1), nextJob).await.is_ok());
    }

    /// Penambahan slot membangunkan yang sedang menunggu.
    #[tokio::test]
    async fn slotsCanGrowWhileWaiting() {
        let gate = aiGate::new(1);
        let _job = gate.acquireJob().await;
        let chat = tokio::spawn({
            let gate = gate.clone();
            async move { gate.acquireChat().await }
        });
        tokio::time::sleep(short).await;
        gate.setSlots(2);
        assert!(timeout(Duration::from_secs(1), chat).await.is_ok());
    }
}
