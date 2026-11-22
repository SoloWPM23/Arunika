//! config.json di luar folder data, agar folder data bisa dipindah (Architecture.md bagian 8).

use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const currentConfigVersion: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct appConfig {
    pub configVersion: u32,
    pub dataDir: PathBuf,
}

pub fn systemConfigRoot() -> Option<PathBuf> {
    // Build debug bisa diarahkan ke folder config lain lewat ARUNIKA_CONFIG_ROOT, dipakai eval agar
    // notebook dan pengaturan pengguna tidak tersentuh. Build rilis tidak membaca variabel ini.
    #[cfg(debug_assertions)]
    if let Some(root) = std::env::var_os("ARUNIKA_CONFIG_ROOT") {
        return Some(PathBuf::from(root));
    }
    // Di Windows ini adalah %APPDATA% (Roaming).
    dirs::config_dir()
}

pub fn configPath(configRoot: &Path) -> PathBuf {
    configRoot.join("com.arunika.app").join("config.json")
}

pub fn defaultDataDir(configRoot: &Path) -> PathBuf {
    configRoot.join("Arunika")
}

pub fn loadConfig(configRoot: &Path) -> io::Result<Option<appConfig>> {
    match fs::read_to_string(configPath(configRoot)) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
        Ok(text) => serde_json::from_str(&text)
            .map(Some)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error)),
    }
}

pub fn saveConfig(configRoot: &Path, config: &appConfig) -> io::Result<()> {
    let path = configPath(configRoot);
    fs::create_dir_all(path.parent().expect("config path has a parent"))?;
    let temporary = path.with_extension("json.tmp");
    let text = serde_json::to_string_pretty(config)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    fs::write(&temporary, text)?;
    fs::rename(&temporary, &path)
}

pub fn oneDriveRootsFromEnv() -> Vec<PathBuf> {
    ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"]
        .iter()
        .filter_map(|name| std::env::var_os(name))
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .collect()
}

fn normalized(path: &Path) -> PathBuf {
    PathBuf::from(path.to_string_lossy().replace('/', "\\").to_lowercase())
}

/// Sinkronisasi OneDrive bisa merusak file SQLite, jadi onboarding memperingatkan (ONB-03).
pub fn isInsideOneDrive(path: &Path, oneDriveRoots: &[PathBuf]) -> bool {
    let candidate = normalized(path);
    oneDriveRoots.iter().any(|root| candidate.starts_with(normalized(root)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pathsFollowArchitecture() {
        let root = Path::new(r"C:\Users\me\AppData\Roaming");
        assert_eq!(configPath(root), root.join("com.arunika.app").join("config.json"));
        assert_eq!(defaultDataDir(root), root.join("Arunika"));
    }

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

    #[test]
    fn corruptConfigIsInvalidData() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(configPath(root.path()).parent().unwrap()).unwrap();
        fs::write(configPath(root.path()), "{not json").unwrap();
        assert_eq!(loadConfig(root.path()).unwrap_err().kind(), io::ErrorKind::InvalidData);
    }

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
