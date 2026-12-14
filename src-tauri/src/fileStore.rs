//! Penyimpanan file sumber di folder data beserta penghapusan yang ditunda.
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};

/// Nama file daftar path yang gagal dihapus.
pub const pendingDeletesFileName: &str = "pendingDeletes.txt";

/// File sumber tersimpan beserta hash dan ukurannya.
#[derive(Debug)]
pub struct storedFile {
    pub storedFileName: String,
    pub contentHash: String,
    pub byteSize: u64,
}

/// Hasil penghapusan: terhapus atau ditunda.
#[derive(Debug)]
pub enum removalOutcome {
    removed,
    queued,
}

/// Memeriksa apakah id aman dipakai sebagai nama folder.
pub fn isSafeId(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Memeriksa apakah nama file aman dipakai.
pub fn isSafeFileName(name: &str) -> bool {
    !name.is_empty()
        && !name.contains("..")
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
}

/// Membuat error InvalidInput.
fn invalidInput(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

/// Path folder notebook di dalam folder data.
pub fn notebookDir(dataDir: &Path, notebookId: &str) -> io::Result<PathBuf> {
    if !isSafeId(notebookId) {
        return Err(invalidInput(format!("unsafe notebook id: {notebookId}")));
    }
    Ok(dataDir.join("notebooks").join(notebookId))
}

/// Path folder sumber notebook.
pub fn sourcesDir(dataDir: &Path, notebookId: &str) -> io::Result<PathBuf> {
    Ok(notebookDir(dataDir, notebookId)?.join("sources"))
}

/// Mengubah byte menjadi teks heksadesimal.
pub fn toHex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Menyalin file sumber sambil menghitung SHA-256 lewat file sementara.
pub fn copySourceFile(
    dataDir: &Path,
    notebookId: &str,
    sourceId: &str,
    original: &Path,
) -> io::Result<storedFile> {
    if !isSafeId(sourceId) {
        return Err(invalidInput(format!("unsafe source id: {sourceId}")));
    }
    let extension = original
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .filter(|e| !e.is_empty() && e.len() <= 10 && e.chars().all(|c| c.is_ascii_alphanumeric()))
        .ok_or_else(|| invalidInput(format!("file has no usable extension: {}", original.display())))?;
    let dir = sourcesDir(dataDir, notebookId)?;
    fs::create_dir_all(&dir)?;
    let storedFileName = format!("{sourceId}.{extension}");
    let target = dir.join(&storedFileName);
    let partial = dir.join(format!("{storedFileName}.partial"));

    let copied = (|| -> io::Result<(String, u64)> {
        let mut input = File::open(original)?;
        let mut output = File::create(&partial)?;
        let mut hasher = Sha256::new();
        let mut buffer = vec![0u8; 64 * 1024];
        let mut total = 0u64;
        loop {
            let read = input.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
            output.write_all(&buffer[..read])?;
            total += read as u64;
        }
        output.sync_all()?;
        Ok((toHex(&hasher.finalize()), total))
    })();

    match copied {
        Ok((contentHash, byteSize)) => {
            fs::rename(&partial, &target)?;
            Ok(storedFile { storedFileName, contentHash, byteSize })
        }
        Err(error) => {
            let _ = fs::remove_file(&partial);
            Err(error)
        }
    }
}

/// Menyimpan teks sebagai file Markdown sumber.
pub fn writeSourceText(dataDir: &Path, notebookId: &str, sourceId: &str, text: &str) -> io::Result<storedFile> {
    if !isSafeId(sourceId) {
        return Err(invalidInput(format!("unsafe source id: {sourceId}")));
    }
    let dir = sourcesDir(dataDir, notebookId)?;
    fs::create_dir_all(&dir)?;
    let storedFileName = format!("{sourceId}.md");
    let partial = dir.join(format!("{storedFileName}.partial"));
    fs::write(&partial, text.as_bytes())?;
    fs::rename(&partial, dir.join(&storedFileName))?;
    Ok(storedFile { storedFileName, contentHash: toHex(&Sha256::digest(text.as_bytes())), byteSize: text.len() as u64 })
}

/// Menghapus file atau folder; path yang tidak ada dianggap terhapus.
fn removePath(path: &Path) -> io::Result<()> {
    match fs::metadata(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
        Ok(metadata) if metadata.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
    }
}

/// Mengubah path menjadi path relatif terhadap folder data.
fn relativeToDataDir(dataDir: &Path, path: &Path) -> String {
    path.strip_prefix(dataDir)
        .unwrap_or(path)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

/// Menghapus path, atau mencatatnya untuk dicoba lagi saat start jika gagal.
pub fn removeOrQueue(dataDir: &Path, path: &Path) -> io::Result<removalOutcome> {
    if removePath(path).is_ok() {
        return Ok(removalOutcome::removed);
    }
    let mut file =
        OpenOptions::new().create(true).append(true).open(dataDir.join(pendingDeletesFileName))?;
    writeln!(file, "{}", relativeToDataDir(dataDir, path))?;
    Ok(removalOutcome::queued)
}

/// Membuang catatan penghapusan tertunda untuk path dan isinya, karena path itu kini dipakai lagi.
pub fn forgetPendingDeletes(dataDir: &Path, path: &Path) -> io::Result<()> {
    let listPath = dataDir.join(pendingDeletesFileName);
    let content = match fs::read_to_string(&listPath) {
        Ok(content) => content,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    let prefix = relativeToDataDir(dataDir, path);
    let kept: String = content
        .lines()
        .filter(|line| line.trim() != prefix && !line.trim().starts_with(&format!("{prefix}/")))
        .map(|line| format!("{line}
"))
        .collect();
    if kept.len() == content.len() {
        return Ok(());
    }
    fs::write(&listPath, kept)
}

/// Menghapus file sumber.
pub fn removeSourceFile(
    dataDir: &Path,
    notebookId: &str,
    storedFileName: &str,
) -> io::Result<removalOutcome> {
    if !isSafeFileName(storedFileName) {
        return Err(invalidInput(format!("unsafe file name: {storedFileName}")));
    }
    removeOrQueue(dataDir, &sourcesDir(dataDir, notebookId)?.join(storedFileName))
}

/// Menghapus folder notebook.
pub fn removeNotebookDir(dataDir: &Path, notebookId: &str) -> io::Result<removalOutcome> {
    removeOrQueue(dataDir, &notebookDir(dataDir, notebookId)?)
}

/// Memeriksa apakah path relatif tidak keluar dari folder data.
fn isSafeRelativePath(line: &str) -> bool {
    let path = Path::new(line);
    !line.is_empty() && path.components().all(|c| matches!(c, Component::Normal(_)))
}

/// Mencoba lagi penghapusan yang tertunda dan mengembalikan jumlah yang tersisa.
pub fn retryPendingDeletes(dataDir: &Path) -> io::Result<usize> {
    let listPath = dataDir.join(pendingDeletesFileName);
    let content = match fs::read_to_string(&listPath) {
        Ok(content) => content,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error),
    };
    let remaining: Vec<&str> = content
        .lines()
        .map(str::trim)
        .filter(|line| isSafeRelativePath(line))
        .filter(|line| removePath(&dataDir.join(line)).is_err())
        .collect();
    if remaining.is_empty() {
        fs::remove_file(&listPath)?;
    } else {
        fs::write(&listPath, remaining.join("\n") + "\n")?;
    }
    Ok(remaining.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// SHA-256 dari teks "hello".
    const helloSha256: &str = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";

    /// Salinan diberi hash dan ekstensi huruf kecil.
    #[test]
    fn copyHashesAndStoresWithLowercaseExtension() {
        let data = tempfile::tempdir().unwrap();
        let original = data.path().join("Report.PDF");
        fs::write(&original, b"hello").unwrap();
        let stored = copySourceFile(data.path(), "n1", "s1", &original).unwrap();
        assert_eq!(stored.storedFileName, "s1.pdf");
        assert_eq!(stored.contentHash, helloSha256);
        assert_eq!(stored.byteSize, 5);
        let target = sourcesDir(data.path(), "n1").unwrap().join("s1.pdf");
        assert_eq!(fs::read(target).unwrap(), b"hello");
        let leftovers: Vec<_> = fs::read_dir(sourcesDir(data.path(), "n1").unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.ends_with(".partial"))
            .collect();
        assert!(leftovers.is_empty());
    }

    /// Id tidak aman dan file tanpa ekstensi ditolak.
    #[test]
    fn unsafeIdsAndMissingExtensionAreRejected() {
        let data = tempfile::tempdir().unwrap();
        let original = data.path().join("notes.txt");
        fs::write(&original, b"x").unwrap();
        for (notebookId, sourceId) in [("../escape", "s1"), ("n1", "a/b"), ("n1", ""), ("n 1", "s1")] {
            let error = copySourceFile(data.path(), notebookId, sourceId, &original).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidInput, "{notebookId} {sourceId}");
        }
        let noExtension = data.path().join("README");
        fs::write(&noExtension, b"x").unwrap();
        let error = copySourceFile(data.path(), "n1", "s1", &noExtension).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        assert_eq!(
            removeSourceFile(data.path(), "n1", "..\\escape.txt").unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
    }

    /// File dan folder terhapus.
    #[test]
    fn removesFilesAndDirectories() {
        let data = tempfile::tempdir().unwrap();
        let original = data.path().join("a.txt");
        fs::write(&original, b"x").unwrap();
        let stored = copySourceFile(data.path(), "n1", "s1", &original).unwrap();
        let outcome = removeSourceFile(data.path(), "n1", &stored.storedFileName).unwrap();
        assert!(matches!(outcome, removalOutcome::removed));
        assert!(!sourcesDir(data.path(), "n1").unwrap().join("s1.txt").exists());
        assert!(matches!(
            removeSourceFile(data.path(), "n1", "s1.txt").unwrap(),
            removalOutcome::removed
        ));
        assert!(matches!(removeNotebookDir(data.path(), "n1").unwrap(), removalOutcome::removed));
        assert!(!notebookDir(data.path(), "n1").unwrap().exists());
    }

    /// File yang terkunci ditunda lalu dihapus saat dicoba lagi.
    #[cfg(windows)]
    #[test]
    fn lockedFileIsQueuedThenRetried() {
        use std::os::windows::fs::OpenOptionsExt;

        let data = tempfile::tempdir().unwrap();
        let original = data.path().join("a.txt");
        fs::write(&original, b"x").unwrap();
        copySourceFile(data.path(), "n1", "s1", &original).unwrap();
        let target = sourcesDir(data.path(), "n1").unwrap().join("s1.txt");
        let lock = OpenOptions::new().read(true).share_mode(0).open(&target).unwrap();
        assert!(matches!(
            removeSourceFile(data.path(), "n1", "s1.txt").unwrap(),
            removalOutcome::queued
        ));
        let pending = fs::read_to_string(data.path().join(pendingDeletesFileName)).unwrap();
        assert_eq!(pending.trim(), "notebooks/n1/sources/s1.txt");
        assert_eq!(retryPendingDeletes(data.path()).unwrap(), 1);
        drop(lock);
        assert_eq!(retryPendingDeletes(data.path()).unwrap(), 0);
        assert!(!target.exists());
        assert!(!data.path().join(pendingDeletesFileName).exists());
    }

    /// Path di luar folder data diabaikan saat mencoba lagi.
    #[test]
    fn retryIgnoresPathsOutsideDataDir() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("data");
        fs::create_dir_all(&data).unwrap();
        let outside = root.path().join("outside.txt");
        fs::write(&outside, b"keep").unwrap();
        fs::write(data.join(pendingDeletesFileName), "../outside.txt\n").unwrap();
        assert_eq!(retryPendingDeletes(&data).unwrap(), 0);
        assert!(outside.exists());
    }

    /// Teks tempelan disimpan sebagai Markdown beserta hash-nya.
    #[test]
    fn pastedTextIsStoredAsMarkdownWithHash() {
        let dir = tempfile::tempdir().unwrap();
        let stored = writeSourceText(dir.path(), "n1", "s9", "# Note

hello").unwrap();
        assert_eq!(stored.storedFileName, "s9.md");
        assert_eq!(stored.byteSize, 13);
        let path = sourcesDir(dir.path(), "n1").unwrap().join("s9.md");
        assert_eq!(fs::read_to_string(path).unwrap(), "# Note

hello");
        let again = writeSourceText(dir.path(), "n1", "s10", "# Note

hello").unwrap();
        assert_eq!(again.contentHash, stored.contentHash);
        assert!(writeSourceText(dir.path(), "n1", "../x", "a").is_err());
    }
}
