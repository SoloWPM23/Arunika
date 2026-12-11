//! File log dengan rotasi sederhana.
use crate::clock::nowMillis;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Ukuran maksimum file log sebelum dirotasi.
pub const defaultMaxBytes: u64 = 5 * 1024 * 1024;

/// File log yang dirotasi saat melewati batas ukuran.
pub struct logFile {
    path: PathBuf,
    maxBytes: u64,
    file: Mutex<Option<File>>,
}

/// Membuka file untuk ditambah di akhir.
fn openAppend(path: &Path) -> io::Result<File> {
    OpenOptions::new().create(true).append(true).open(path)
}

impl logFile {
    /// Membuka file log dan membuat foldernya jika perlu.
    pub fn open(path: &Path, maxBytes: u64) -> io::Result<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        Ok(Self { path: path.to_path_buf(), maxBytes, file: Mutex::new(Some(openAppend(path)?)) })
    }

    /// Menulis satu baris bertimestamp dan merotasi file jika terlalu besar.
    pub fn writeLine(&self, line: &str) -> io::Result<()> {
        let entry = format!("{} {}\n", nowMillis(), line);
        let mut guard = self.file.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let currentSize = match guard.as_ref() {
            Some(file) => file.metadata()?.len(),
            None => 0,
        };
        if currentSize > 0 && currentSize + entry.len() as u64 > self.maxBytes {
            *guard = None;
            let rotated = PathBuf::from(format!("{}.1", self.path.display()));
            let _ = fs::remove_file(&rotated);
            fs::rename(&self.path, &rotated)?;
        }
        if guard.is_none() {
            *guard = Some(openAppend(&self.path)?);
        }
        guard.as_mut().expect("log file is open").write_all(entry.as_bytes())
    }
}

/// Log siklus hidup aplikasi; kosong sampai folder data terbuka.
static appLog: Mutex<Option<Arc<logFile>>> = Mutex::new(None);

/// Path log siklus hidup di folder data.
pub fn appLogPath(dataDir: &Path) -> PathBuf {
    dataDir.join("logs").join("app.log")
}

/// Mengaktifkan log siklus hidup di folder data.
pub fn openAppLog(dataDir: &Path) {
    let opened = logFile::open(&appLogPath(dataDir), defaultMaxBytes).ok().map(Arc::new);
    *appLog.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = opened;
}

/// Menulis satu peristiwa siklus hidup ke app.log, juga ke stderr di build debug.
pub fn appEvent(message: &str) {
    if cfg!(debug_assertions) {
        eprintln!("[app] {message}");
    }
    let log = appLog.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
    if let Some(log) = log {
        let _ = log.writeLine(message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Baris diberi timestamp dan ditambahkan di akhir.
    #[test]
    fn writesTimestampedLinesAndAppends() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("logs").join("app.log");
        logFile::open(&path, defaultMaxBytes).unwrap().writeLine("first").unwrap();
        logFile::open(&path, defaultMaxBytes).unwrap().writeLine("second").unwrap();
        let text = fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        let (timestamp, message) = lines[0].split_once(' ').unwrap();
        assert!(timestamp.parse::<i64>().unwrap() > 0);
        assert_eq!(message, "first");
        assert!(lines[1].ends_with(" second"));
    }

    /// File dirotasi saat melewati batas.
    #[test]
    fn rotatesWhenLimitIsExceeded() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sidecar.log");
        let log = logFile::open(&path, 100).unwrap();
        for index in 0..3 {
            log.writeLine(&format!("line {index} {}", "x".repeat(50))).unwrap();
        }
        let rotated = dir.path().join("sidecar.log.1");
        assert!(rotated.exists());
        assert!(fs::metadata(&path).unwrap().len() <= 100);
        assert!(fs::read_to_string(&path).unwrap().contains("line 2"));
    }
}
