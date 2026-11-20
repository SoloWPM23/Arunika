//! Pengatur akses ke runtime model (Architecture.md bagian 6, JOB-02, JOB-03).
//!
//! - Jumlah slot sama dengan `parallel` instance chat model (1 jika tidak diketahui).
//! - Langkah job selalu memakai satu slot, dan hanya satu langkah job yang boleh berjalan.
//! - Chat didahulukan: langkah job berikutnya menunggu selama ada chat yang antri. Jika slot
//!   cukup (>= 2), chat langsung berjalan bersamaan dengan langkah job.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::Notify;

#[derive(Default)]
struct gateState {
    inUse: usize,
    chatWaiting: usize,
    jobRunning: bool,
}

pub struct aiGate {
    slots: AtomicUsize,
    state: Mutex<gateState>,
    changed: Notify,
}

/// Slot yang sedang dipakai. Dilepas otomatis saat di-drop.
pub struct gatePermit {
    gate: Arc<aiGate>,
    isJob: bool,
}

impl Drop for gatePermit {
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
    pub fn new(slots: usize) -> Arc<Self> {
        Arc::new(Self { slots: AtomicUsize::new(slots.max(1)), state: Mutex::new(gateState::default()), changed: Notify::new() })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, gateState> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn slots(&self) -> usize {
        self.slots.load(Ordering::SeqCst)
    }

    /// Dipanggil saat chat model atau instance-nya berubah.
    pub fn setSlots(&self, slots: usize) {
        self.slots.store(slots.max(1), Ordering::SeqCst);
        self.changed.notify_waiters();
    }

    async fn acquire(self: &Arc<Self>, isJob: bool) -> gatePermit {
        if !isJob {
            self.lock().chatWaiting += 1;
        }
        loop {
            // `enable` sebelum memeriksa kondisi, agar notifikasi di antara keduanya tidak hilang.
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

    pub async fn acquireJob(self: &Arc<Self>) -> gatePermit {
        self.acquire(true).await
    }

    pub async fn acquireChat(self: &Arc<Self>) -> gatePermit {
        self.acquire(false).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use tokio::time::timeout;

    const short: Duration = Duration::from_millis(50);

    #[tokio::test]
    async fn onlyOneJobStepAtATimeEvenWithSpareSlots() {
        let gate = aiGate::new(4);
        let first = gate.acquireJob().await;
        assert!(timeout(short, gate.acquireJob()).await.is_err());
        drop(first);
        assert!(timeout(short, gate.acquireJob()).await.is_ok());
    }

    #[tokio::test]
    async fn chatRunsAlongsideAJobWhenThereAreTwoSlots() {
        let gate = aiGate::new(2);
        let _job = gate.acquireJob().await;
        assert!(timeout(short, gate.acquireChat()).await.is_ok());
    }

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
