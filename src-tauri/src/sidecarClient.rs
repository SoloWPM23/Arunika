//! Klien JSON-RPC untuk sidecar Python lewat stdio dengan framing Content-Length.
use crate::logging::logFile;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command};
use tokio::sync::{mpsc, oneshot, Mutex};

/// Error komunikasi dengan sidecar.
#[derive(Debug, thiserror::Error)]
pub enum sidecarError {
    #[error("sidecar io error: {0}")]
    io(#[from] std::io::Error),
    #[error("sidecar protocol error: {0}")]
    protocol(String),
    #[error("sidecar returned error {code} ({kind}): {message}")]
    rpc { code: i64, kind: String, message: String },
    #[error("sidecar exited")]
    exited,
    #[error("sidecar is not available: {0}")]
    unavailable(String),
}

/// Notifikasi sidecar yang tidak terikat ke request tertentu.
#[derive(Debug)]
pub struct sidecarNotification {
    pub method: String,
    pub params: Value,
}

/// Request yang menunggu jawaban, per id.
type pendingMap = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, sidecarError>>>>>;
/// Penerima notifikasi per id request.
type subscriberMap = Arc<Mutex<HashMap<u64, mpsc::UnboundedSender<Value>>>>;

/// Mengubah payload menjadi pesan berframing Content-Length.
pub fn encodeMessage(payload: &Value) -> Vec<u8> {
    let body = serde_json::to_vec(payload).expect("serde_json::Value always serializes");
    let mut message = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    message.extend_from_slice(&body);
    message
}

/// Membaca satu pesan, atau None jika stream berakhir di batas pesan.
pub async fn readMessage<R: AsyncBufRead + Unpin>(
    reader: &mut R,
) -> Result<Option<Value>, sidecarError> {
    let mut contentLength: Option<usize> = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).await? == 0 {
            return Ok(None);
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, value)) = trimmed.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                let parsed = value
                    .trim()
                    .parse()
                    .map_err(|_| sidecarError::protocol(format!("bad Content-Length: {value}")))?;
                contentLength = Some(parsed);
            }
        }
    }
    let length =
        contentLength.ok_or_else(|| sidecarError::protocol("missing Content-Length".into()))?;
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body).await?;
    serde_json::from_slice(&body)
        .map(Some)
        .map_err(|error| sidecarError::protocol(error.to_string()))
}

/// Proses sidecar beserta request yang menunggu dan penerima notifikasinya.
pub struct sidecarClient {
    stdin: Mutex<ChildStdin>,
    child: Mutex<Child>,
    pending: pendingMap,
    subscribers: subscriberMap,
    nextId: AtomicU64,
    exited: Arc<AtomicBool>,
}

impl sidecarClient {
    /// Menjalankan proses sidecar tanpa jendela konsol dan memulai pembaca stdout dan stderr.
    pub async fn spawn(
        program: &Path,
        args: &[&str],
        workingDir: Option<&Path>,
        stderrLog: Option<Arc<logFile>>,
    ) -> Result<(Arc<Self>, mpsc::UnboundedReceiver<sidecarNotification>), sidecarError> {
        let mut command = Command::new(program);
        command
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        if let Some(dir) = workingDir {
            command.current_dir(dir);
        }
        #[cfg(windows)]
        {
            command.creation_flags(createNoWindow | createSuspended);
        }
        let mut child = command.spawn()?;
        #[cfg(windows)]
        if let Err(error) = processJob::adoptSuspended(&child) {
            let _ = child.kill().await;
            return Err(error);
        }
        let stdin = child.stdin.take().ok_or_else(|| sidecarError::protocol("no stdin".into()))?;
        let stdout = child.stdout.take().ok_or_else(|| sidecarError::protocol("no stdout".into()))?;
        let stderr = child.stderr.take().ok_or_else(|| sidecarError::protocol("no stderr".into()))?;

        let pending: pendingMap = Arc::new(Mutex::new(HashMap::new()));
        let subscribers: subscriberMap = Arc::new(Mutex::new(HashMap::new()));
        let (notificationSender, notificationReceiver) = mpsc::unbounded_channel();
        let exited = Arc::new(AtomicBool::new(false));
        tokio::spawn(readLoop(
            BufReader::new(stdout),
            pending.clone(),
            subscribers.clone(),
            notificationSender,
            exited.clone(),
        ));
        tokio::spawn(stderrLoop(stderr, stderrLog));

        let client = Arc::new(Self {
            stdin: Mutex::new(stdin),
            child: Mutex::new(child),
            pending,
            subscribers,
            nextId: AtomicU64::new(1),
            exited,
        });
        Ok((client, notificationReceiver))
    }

    /// Mengirim request dan menunggu jawabannya.
    pub async fn request(&self, method: &str, params: Value) -> Result<Value, sidecarError> {
        let id = self.nextId.fetch_add(1, Ordering::Relaxed);
        self.requestWithId(id, method, params).await
    }

    /// Mengirim request yang notifikasinya diteruskan ke penerima, dengan id dikabarkan lewat onStart.
    pub async fn requestStreaming(
        &self,
        method: &str,
        params: Value,
        notifications: mpsc::UnboundedSender<Value>,
        onStart: impl FnOnce(u64),
    ) -> Result<Value, sidecarError> {
        let id = self.nextId.fetch_add(1, Ordering::Relaxed);
        self.subscribers.lock().await.insert(id, notifications);
        onStart(id);
        let result = self.requestWithId(id, method, params).await;
        self.subscribers.lock().await.remove(&id);
        result
    }

    /// Meminta sidecar membatalkan request yang sedang berjalan.
    pub async fn cancel(&self, targetId: u64) -> Result<(), sidecarError> {
        self.request("cancel", json!({"targetId": targetId})).await.map(|_| ())
    }

    /// Mengirim request dengan id tertentu dan menunggu jawabannya.
    async fn requestWithId(&self, id: u64, method: &str, params: Value) -> Result<Value, sidecarError> {
        let (sender, receiver) = oneshot::channel();
        self.pending.lock().await.insert(id, sender);
        let message =
            encodeMessage(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        {
            let mut stdin = self.stdin.lock().await;
            if let Err(error) = writeAll(&mut stdin, &message).await {
                self.pending.lock().await.remove(&id);
                return Err(error);
            }
        }
        receiver.await.unwrap_or(Err(sidecarError::exited))
    }

    /// Memeriksa apakah proses sidecar sudah berhenti.
    pub fn hasExited(&self) -> bool {
        self.exited.load(Ordering::SeqCst)
    }

    /// Meminta sidecar keluar, lalu mematikannya jika tidak keluar dalam 3 detik.
    pub async fn shutdown(&self) -> Result<(), sidecarError> {
        let _ = tokio::time::timeout(Duration::from_secs(3), self.request("shutdown", json!({}))).await;
        let mut child = self.child.lock().await;
        if tokio::time::timeout(Duration::from_secs(3), child.wait()).await.is_err() {
            child.kill().await?;
        }
        Ok(())
    }

    /// Mematikan proses sidecar.
    pub async fn kill(&self) -> Result<(), sidecarError> {
        self.child.lock().await.kill().await?;
        Ok(())
    }
}

/// Flag CreateProcess agar sidecar tidak membuka jendela konsol.
#[cfg(windows)]
const createNoWindow: u32 = 0x0800_0000;
/// Flag CreateProcess agar sidecar dibuat suspended sampai masuk Job Object.
#[cfg(windows)]
const createSuspended: u32 = 0x0000_0004;

#[cfg(windows)]
mod processJob {
    use super::sidecarError;
    use crate::logging::appEvent;
    use std::ffi::c_void;
    use std::sync::OnceLock;
    use tokio::process::Child;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32};
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows::Win32::System::Threading::{OpenThread, ResumeThread, THREAD_SUSPEND_RESUME};

    /// Handle Job Object yang dibuka selama Arunika hidup.
    struct jobHandle(HANDLE);

    unsafe impl Send for jobHandle {}
    unsafe impl Sync for jobHandle {}

    /// Job Object bersama untuk semua proses sidecar.
    static sidecarJob: OnceLock<Option<jobHandle>> = OnceLock::new();

    /// Membuat Job Object yang mematikan semua prosesnya saat handle terakhir tertutup.
    fn createKillOnCloseJob() -> Option<jobHandle> {
        unsafe {
            let job = CreateJobObjectW(None, PCWSTR::null()).ok()?;
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let size = std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;
            if SetInformationJobObject(job, JobObjectExtendedLimitInformation, &info as *const _ as *const c_void, size).is_err() {
                let _ = CloseHandle(job);
                return None;
            }
            Some(jobHandle(job))
        }
    }

    /// Melanjutkan semua thread milik proses yang dibuat suspended; mengembalikan jumlah thread yang dilanjutkan.
    fn resumeThreads(processId: u32) -> usize {
        let mut resumed = 0;
        unsafe {
            let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) else { return 0 };
            let mut entry = THREADENTRY32 { dwSize: std::mem::size_of::<THREADENTRY32>() as u32, ..Default::default() };
            let mut found = Thread32First(snapshot, &mut entry).is_ok();
            while found {
                if entry.th32OwnerProcessID == processId {
                    if let Ok(thread) = OpenThread(THREAD_SUSPEND_RESUME, false, entry.th32ThreadID) {
                        if ResumeThread(thread) != u32::MAX {
                            resumed += 1;
                        }
                        let _ = CloseHandle(thread);
                    }
                }
                found = Thread32Next(snapshot, &mut entry).is_ok();
            }
            let _ = CloseHandle(snapshot);
        }
        resumed
    }

    /// Memasukkan proses sidecar yang masih suspended ke Job Object lalu melanjutkannya, agar proses anaknya ikut di job.
    pub fn adoptSuspended(child: &Child) -> Result<(), sidecarError> {
        let (Some(handle), Some(processId)) = (child.raw_handle(), child.id()) else {
            return Err(sidecarError::protocol("the sidecar process has no handle".into()));
        };
        match sidecarJob.get_or_init(createKillOnCloseJob) {
            Some(job) => {
                if let Err(error) = unsafe { AssignProcessToJobObject(job.0, HANDLE(handle as *mut c_void)) } {
                    appEvent(&format!("sidecar could not join the process job: {error}"));
                }
            }
            None => appEvent("the sidecar process job could not be created"),
        }
        if resumeThreads(processId) == 0 {
            return Err(sidecarError::protocol("the sidecar process could not be resumed".into()));
        }
        Ok(())
    }
}

/// Menulis dan mem-flush data ke stdin sidecar.
async fn writeAll(stdin: &mut ChildStdin, data: &[u8]) -> Result<(), sidecarError> {
    stdin.write_all(data).await?;
    stdin.flush().await?;
    Ok(())
}

/// Membaca pesan stdout sampai berakhir, lalu menggagalkan semua request yang menunggu.
async fn readLoop(
    mut reader: BufReader<ChildStdout>,
    pending: pendingMap,
    subscribers: subscriberMap,
    notifications: mpsc::UnboundedSender<sidecarNotification>,
    exited: Arc<AtomicBool>,
) {
    while let Ok(Some(message)) = readMessage(&mut reader).await {
        routeMessage(message, &pending, &subscribers, &notifications).await;
    }
    exited.store(true, Ordering::SeqCst);
    for (_, sender) in pending.lock().await.drain() {
        let _ = sender.send(Err(sidecarError::exited));
    }
}

/// Meneruskan jawaban ke request yang menunggu dan notifikasi ke penerimanya.
async fn routeMessage(
    message: Value,
    pending: &pendingMap,
    subscribers: &subscriberMap,
    notifications: &mpsc::UnboundedSender<sidecarNotification>,
) {
    if let Some(id) = message.get("id").and_then(Value::as_u64) {
        if let Some(sender) = pending.lock().await.remove(&id) {
            let result = match message.get("error") {
                Some(error) => Err(sidecarError::rpc {
                    code: error["code"].as_i64().unwrap_or(-32603),
                    kind: error["data"]["kind"].as_str().unwrap_or("internal").to_string(),
                    message: error["message"].as_str().unwrap_or_default().to_string(),
                }),
                None => Ok(message.get("result").cloned().unwrap_or(Value::Null)),
            };
            let _ = sender.send(result);
        }
    } else if let Some(method) = message.get("method").and_then(Value::as_str) {
        let params = message.get("params").cloned().unwrap_or(Value::Null);
        if let Some(requestId) = params.get("requestId").and_then(Value::as_u64) {
            if let Some(subscriber) = subscribers.lock().await.get(&requestId) {
                let _ = subscriber.send(params);
                return;
            }
        }
        let _ = notifications.send(sidecarNotification {
            method: method.to_string(),
            params,
        });
    }
}

/// Meneruskan stderr sidecar ke file log, atau ke stderr aplikasi.
async fn stderrLoop(stderr: ChildStderr, stderrLog: Option<Arc<logFile>>) {
    let mut lines = BufReader::new(stderr).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        match &stderrLog {
            Some(log) => {
                if log.writeLine(&line).is_err() {
                    eprintln!("[sidecar] {line}");
                }
            }
            None => eprintln!("[sidecar] {line}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pesan Unicode utuh setelah ditulis lalu dibaca.
    #[tokio::test]
    async fn encodeThenReadRoundTripsUnicode() {
        let payload = json!({"text": "é∑ kuantisasi"});
        let bytes = encodeMessage(&payload);
        let mut reader = BufReader::new(&bytes[..]);
        let decoded = readMessage(&mut reader).await.unwrap().unwrap();
        assert_eq!(decoded, payload);
    }

    /// Pesan tanpa Content-Length adalah error protokol.
    #[tokio::test]
    async fn missingContentLengthIsProtocolError() {
        let mut reader = BufReader::new(&b"X-Other: 1\r\n\r\n{}"[..]);
        assert!(matches!(readMessage(&mut reader).await, Err(sidecarError::protocol(_))));
    }

    /// Stream kosong menghasilkan None.
    #[tokio::test]
    async fn emptyStreamReturnsNone() {
        let mut reader = BufReader::new(&b""[..]);
        assert!(matches!(readMessage(&mut reader).await, Ok(None)));
    }
}
