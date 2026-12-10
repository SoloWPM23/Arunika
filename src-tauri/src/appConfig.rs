//! Lokasi dan isi config.json yang menyimpan path folder data.
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Versi format config.json.
pub const currentConfigVersion: u32 = 1;

/// Isi config.json.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct appConfig {
    pub configVersion: u32,
    pub dataDir: PathBuf,
}

/// Mengembalikan folder config sistem, atau ARUNIKA_CONFIG_ROOT jika diisi.
pub fn systemConfigRoot() -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    if let Some(root) = std::env::var_os("ARUNIKA_CONFIG_ROOT") {
        return Some(PathBuf::from(root));
    }
    dirs::config_dir()
}

/// Path config.json di dalam folder config.
pub fn configPath(configRoot: &Path) -> PathBuf {
    configRoot.join("com.arunika.app").join("config.json")
}

/// Folder data default di dalam folder config.
pub fn defaultDataDir(configRoot: &Path) -> PathBuf {
    configRoot.join("Arunika")
}

/// Membaca config.json, atau None jika belum ada.
pub fn loadConfig(configRoot: &Path) -> io::Result<Option<appConfig>> {
    match fs::read_to_string(configPath(configRoot)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
        Ok(text) => serde_json::from_str(&text)
            .map(Some)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error)),
    }
}

/// Menulis config.json lewat file sementara lalu rename.
pub fn saveConfig(configRoot: &Path, config: &appConfig) -> io::Result<()> {
    let path = configPath(configRoot);
    fs::create_dir_all(path.parent().expect("config path has a parent"))?;
    let temporary = path.with_extension("json.tmp");
    let text = serde_json::to_string_pretty(config)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    fs::write(&temporary, text)?;
    fs::rename(&temporary, &path)
}

/// Mengambil folder OneDrive dari environment.
pub fn oneDriveRootsFromEnv() -> Vec<PathBuf> {
    ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"]
        .iter()
        .filter_map(|name| std::env::var_os(name))
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .collect()
}

/// Menyeragamkan path untuk perbandingan tanpa membedakan huruf besar.
fn normalized(path: &Path) -> PathBuf {
    PathBuf::from(path.to_string_lossy().replace('/', "\\").to_lowercase())
}

/// Memeriksa apakah path berada di dalam folder OneDrive.
pub fn isInsideOneDrive(path: &Path, oneDriveRoots: &[PathBuf]) -> bool {
    let candidate = normalized(path);
    oneDriveRoots.iter().any(|root| candidate.starts_with(normalized(root)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Path config dan folder data default.
    #[test]
    fn pathsFollowArchitecture() {
        let root = Path::new(r"C:\Users\me\AppData\Roaming");
        assert_eq!(configPath(root), root.join("com.arunika.app").join("config.json"));
        assert_eq!(defaultDataDir(root), root.join("Arunika"));
    }

    /// Config yang belum ada bernilai None dan config tersimpan bisa dibaca lagi.
    #[test]
    fn missingConfigIsNoneAndSavedConfigLoads() {
        let root = tempfile::tempdir().unwrap();
        assert!(loadConfig(root.path()).unwrap().is_none());
        let config = appConfig {
            configVersion: currentConfigVersion,
            dataDir: root.path().join("Arunika"),
        };
        saveConfig(root.path(), &config).unwrap();
        assert_eq!(loadConfig(root.path()).unwrap(), Some(config));
        let text = fs::read_to_string(configPath(root.path())).unwrap();
        assert!(text.contains("\"dataDir\""));
        assert!(text.contains("\"configVersion\""));
    }

    /// Config rusak menghasilkan error InvalidData.
    #[test]
    fn corruptConfigIsInvalidData() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(configPath(root.path()).parent().unwrap()).unwrap();
        fs::write(configPath(root.path()), "{not json").unwrap();
        assert_eq!(loadConfig(root.path()).unwrap_err().kind(), io::ErrorKind::InvalidData);
    }

    /// Deteksi OneDrive tidak membedakan huruf besar dan memeriksa per komponen path.
    #[test]
    fn oneDriveDetectionIsCaseInsensitiveAndComponentWise() {
        let roots = vec![PathBuf::from(r"C:\Users\me\OneDrive")];
        assert!(isInsideOneDrive(Path::new(r"C:\Users\me\OneDrive\Arunika"), &roots));
        assert!(isInsideOneDrive(Path::new(r"c:\users\ME\onedrive\Docs\Arunika"), &roots));
        assert!(isInsideOneDrive(Path::new(r"C:\Users\me\OneDrive"), &roots));
        assert!(!isInsideOneDrive(Path::new(r"C:\Users\me\OneDriveBackup\Arunika"), &roots));
        assert!(!isInsideOneDrive(Path::new(r"C:\Users\me\AppData\Roaming\Arunika"), &roots));
        assert!(!isInsideOneDrive(Path::new(r"C:\Users\me\OneDrive\Arunika"), &[]));
    }
}
