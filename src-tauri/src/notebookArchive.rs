//! Export dan import notebook sebagai arsip .arunika berisi manifest, notebook.db, dan file sumber.
use crate::db::deletion::deleteNotebookIn;
use crate::db::migrations::migrations;
use crate::db::notebookRepository::maxTitleLength;
use crate::db::runtimeSettings::getRuntimeSettings;
use crate::db::settingsRepository::setSetting;
use crate::db::vectorTable::{ensureVectorTable, vectorTableDimension};
use crate::db::{dbError, jobRepository};
use crate::fileStore::{forgetPendingDeletes, isSafeFileName, isSafeId, notebookDir, removeOrQueue, sourcesDir, toHex};
use crate::ingest::dataSlot;
use crate::lockOrRecover;
use rusqlite::config::DbConfig;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// Versi struktur arsip yang ditulis dan dibaca.
pub const formatVersion: i64 = 1;
/// Batas ukuran manifest.json.
const maxManifestBytes: u64 = 4 << 20;
/// Ruang disk yang harus tetap tersisa setelah import.
const reserveBytes: u64 = 1 << 30;
/// Akhiran judul notebook untuk Import as copy.
const copySuffix: &str = " (imported)";
/// Foreign key notes ke chatMessages yang tidak ikut ke arsip.
const chatForeignKey: &str = " REFERENCES chatMessages (id) ON DELETE SET NULL";
/// Tabel notebook di arsip beserta filter barisnya, urut sesuai ketergantungan.
const archiveTables: [(&str, &str); 10] = [
    ("notebooks", "id = ?1"),
    ("sources", "notebookId = ?1"),
    ("sourceTexts", "sourceId IN (SELECT id FROM main.sources WHERE notebookId = ?1)"),
    ("chunks", "notebookId = ?1"),
    ("notes", "notebookId = ?1"),
    ("noteCitations", "noteId IN (SELECT id FROM main.notes WHERE notebookId = ?1)"),
    ("studioOutputs", "notebookId = ?1 AND status = 'ready'"),
    ("studioOutputSources", "studioOutputId IN (SELECT id FROM main.studioOutputs WHERE notebookId = ?1 AND status = 'ready')"),
    ("studioCitations", "studioOutputId IN (SELECT id FROM main.studioOutputs WHERE notebookId = ?1 AND status = 'ready')"),
    ("studioPresets", "notebookId = ?1"),
];

/// Kegagalan export atau import dengan jenis yang ditampilkan UI.
#[derive(Debug)]
pub struct archiveError {
    pub kind: &'static str,
    pub detail: String,
}

impl archiveError {
    /// Membuat error dengan jenis dan detail.
    fn new(kind: &'static str, detail: impl std::fmt::Display) -> Self {
        Self { kind, detail: detail.to_string() }
    }
}

impl From<io::Error> for archiveError {
    /// Error file menjadi jenis io.
    fn from(error: io::Error) -> Self {
        Self::new("io", error)
    }
}

impl From<dbError> for archiveError {
    /// Error database menjadi jenis internal.
    fn from(error: dbError) -> Self {
        Self::new("internal", error)
    }
}

impl From<rusqlite::Error> for archiveError {
    /// Error SQLite menjadi jenis internal.
    fn from(error: rusqlite::Error) -> Self {
        Self::new("internal", error)
    }
}

impl From<zip::result::ZipError> for archiveError {
    /// Error ZIP menjadi arsip tidak terbaca.
    fn from(error: zip::result::ZipError) -> Self {
        Self::new("unreadable", error)
    }
}

/// Satu file di arsip beserta checksum dan ukurannya.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct manifestFile {
    pub path: String,
    pub sha256: String,
    pub byteSize: u64,
}

/// Jumlah isi notebook di arsip.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct archiveCounts {
    pub sources: i64,
    pub chunks: i64,
    pub notes: i64,
    pub studioOutputs: i64,
}

/// Isi manifest.json.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct manifest {
    pub formatVersion: i64,
    pub schemaVersion: i64,
    pub appVersion: String,
    pub exportedAt: i64,
    pub notebookId: String,
    pub notebookTitle: String,
    pub embeddingModel: Option<String>,
    pub embeddingDimension: Option<usize>,
    pub includesIndex: bool,
    pub counts: archiveCounts,
    pub files: Vec<manifestFile>,
}

/// Perkiraan ukuran export tanpa dan dengan indeks pencarian.
#[derive(Serialize, Debug)]
pub struct exportEstimate {
    pub baseBytes: u64,
    pub indexBytes: u64,
}

/// Ringkasan arsip yang lolos validasi untuk dialog import.
#[derive(Serialize, Debug)]
pub struct archiveInfo {
    pub notebookId: String,
    pub notebookTitle: String,
    pub exists: bool,
    pub counts: archiveCounts,
}

/// Cara import saat notebook dengan ID yang sama mungkin sudah ada.
#[derive(Deserialize, Clone, Copy, PartialEq, Debug)]
pub enum importMode {
    new,
    replace,
    copy,
}

/// Menghitung perkiraan ukuran file export dari ukuran sumber, teks, dan vektor.
pub fn estimateExport(conn: &Connection, notebookId: &str) -> Result<exportEstimate, archiveError> {
    let (files, texts): (i64, i64) = conn.query_row(
        "SELECT (SELECT coalesce(sum(byteSize), 0) FROM sources WHERE notebookId = ?1),
                (SELECT coalesce(sum(length(CAST(markdown AS BLOB))), 0) FROM sourceTexts
                   WHERE sourceId IN (SELECT id FROM sources WHERE notebookId = ?1))
              + (SELECT coalesce(sum(length(CAST(text AS BLOB))), 0) FROM chunks WHERE notebookId = ?1)",
        params![notebookId],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let indexBytes = match vectorTableDimension(conn)? {
        Some(dimension) => {
            let count: i64 =
                conn.query_row("SELECT count(*) FROM chunkVectors WHERE notebookId = ?1", params![notebookId], |row| row.get(0))?;
            count as u64 * dimension as u64 * 4
        }
        None => 0,
    };
    Ok(exportEstimate { baseBytes: (files + texts) as u64, indexBytes })
}

/// Menyalin baris notebook ke database arsip yang sudah di-attach sebagai archive.
fn copyIntoArchive(conn: &mut Connection, notebookId: &str, includeIndex: bool) -> Result<(archiveCounts, bool), archiveError> {
    let tx = conn.transaction()?;
    for (table, _) in archiveTables {
        let ddl: String =
            tx.query_row("SELECT sql FROM main.sqlite_master WHERE type = 'table' AND name = ?1", params![table], |row| row.get(0))?;
        let mut ddl = ddl.replacen(&format!("CREATE TABLE {table} "), &format!("CREATE TABLE archive.{table} "), 1);
        if table == "notes" {
            if !ddl.contains(chatForeignKey) {
                return Err(archiveError::new("internal", "notes table no longer matches the archive format"));
            }
            ddl = ddl.replace(chatForeignKey, "");
        }
        tx.execute_batch(&ddl)?;
    }
    for (table, filter) in archiveTables {
        tx.execute(&format!("INSERT INTO archive.{table} SELECT * FROM main.{table} WHERE {filter}"), params![notebookId])?;
    }
    tx.execute_batch(
        "UPDATE archive.notes SET originMessageId = NULL;
         CREATE TABLE archive.chunkEmbeddings (
           chunkId     INTEGER PRIMARY KEY REFERENCES chunks (id) ON DELETE CASCADE,
           embedding   BLOB NOT NULL
         );",
    )?;
    if includeIndex && vectorTableDimension(&tx)?.is_some() {
        tx.execute(
            "INSERT INTO archive.chunkEmbeddings (chunkId, embedding)
             SELECT chunkId, embedding FROM main.chunkVectors WHERE notebookId = ?1",
            params![notebookId],
        )?;
    }
    let count = |table: &str| tx.query_row(&format!("SELECT count(*) FROM archive.{table}"), [], |row| row.get::<_, i64>(0));
    let counts = archiveCounts {
        sources: count("sources")?,
        chunks: count("chunks")?,
        notes: count("notes")?,
        studioOutputs: count("studioOutputs")?,
    };
    let includesIndex = count("chunkEmbeddings")? > 0;
    tx.commit()?;
    Ok((counts, includesIndex))
}

/// Menulis satu file ke ZIP sambil menghitung SHA-256 dan melaporkan progres byte.
fn addFile(
    zip: &mut ZipWriter<File>,
    name: &str,
    path: &Path,
    progress: &mut dyn FnMut(u64),
) -> Result<manifestFile, archiveError> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated).large_file(size >= u32::MAX as u64);
    zip.start_file(name, options)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    let mut written = 0u64;
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        zip.write_all(&buffer[..read])?;
        written += read as u64;
        progress(read as u64);
    }
    Ok(manifestFile { path: name.to_string(), sha256: toHex(&hasher.finalize()), byteSize: written })
}

/// Menulis arsip notebook ke target lewat file .partial yang di-rename setelah selesai.
pub fn exportNotebook(
    data: &dataSlot,
    notebookId: &str,
    includeIndex: bool,
    target: &Path,
    now: i64,
    progress: &mut dyn FnMut(f64),
) -> Result<(), archiveError> {
    let runId = uuid::Uuid::now_v7().to_string();
    let workDir = dataDirOf(data)?.join("archiveWork").join(&runId);
    let partial = partialPath(target, &runId);
    fs::create_dir_all(&workDir)?;
    let result = writeArchive(data, notebookId, includeIndex, &partial, &workDir, now, progress).and_then(|_| Ok(fs::rename(&partial, target)?));
    let _ = fs::remove_dir_all(&workDir);
    if result.is_err() {
        let _ = fs::remove_file(&partial);
    }
    result
}

/// Path file sementara yang unik per export, agar dua export ke tujuan yang sama tidak saling menimpa.
fn partialPath(target: &Path, runId: &str) -> PathBuf {
    let mut name = target.as_os_str().to_owned();
    name.push(format!(".{runId}.partial"));
    PathBuf::from(name)
}

/// Menyusun notebook.db, file sumber, dan manifest menjadi arsip di file sementara.
fn writeArchive(
    data: &dataSlot,
    notebookId: &str,
    includeIndex: bool,
    partial: &Path,
    workDir: &Path,
    now: i64,
    progress: &mut dyn FnMut(f64),
) -> Result<(), archiveError> {
    let dbPath = workDir.join("notebook.db");
    let (dataDir, schemaVersion, title, embeddingModel, embeddingDimension, counts, includesIndex) = {
        let mut guard = lockOrRecover(data);
        let opened = guard.as_mut().ok_or_else(|| archiveError::new("internal", "data folder is not configured"))?;
        let conn = &mut opened.connection;
        let title: String = conn
            .query_row("SELECT title FROM notebooks WHERE id = ?1", params![notebookId], |row| row.get(0))
            .optional()?
            .ok_or_else(|| archiveError::new("notFound", "notebook not found"))?;
        conn.execute("ATTACH DATABASE ?1 AS archive", params![dbPath.to_string_lossy()])?;
        let copied = copyIntoArchive(conn, notebookId, includeIndex);
        conn.execute_batch("DETACH DATABASE archive")?;
        let (counts, includesIndex) = copied?;
        (
            opened.dataDir.clone(),
            opened.schemaVersion,
            title,
            getRuntimeSettings(conn)?.embeddingModel,
            vectorTableDimension(conn)?,
            counts,
            includesIndex,
        )
    };
    let storedFiles: Vec<String> = {
        let archive = Connection::open(&dbPath)?;
        let mut statement = archive.prepare("SELECT storedFileName FROM sources ORDER BY createdAt")?;
        let rows = statement.query_map([], |row| row.get(0))?;
        rows.collect::<Result<_, _>>()?
    };
    let folder = sourcesDir(&dataDir, notebookId)?;
    let mut total = fs::metadata(&dbPath)?.len();
    for name in &storedFiles {
        total += fs::metadata(folder.join(name))?.len();
    }
    let mut done = 0u64;
    let mut report = |bytes: u64| {
        done += bytes;
        progress(done as f64 / total.max(1) as f64);
    };
    let mut zip = ZipWriter::new(File::create(partial)?);
    let mut files = vec![addFile(&mut zip, "notebook.db", &dbPath, &mut report)?];
    for name in &storedFiles {
        files.push(addFile(&mut zip, &format!("sources/{name}"), &folder.join(name), &mut report)?);
    }
    let manifest = manifest {
        formatVersion,
        schemaVersion,
        appVersion: env!("CARGO_PKG_VERSION").to_string(),
        exportedAt: now,
        notebookId: notebookId.to_string(),
        notebookTitle: title,
        embeddingModel: embeddingModel.filter(|_| includesIndex),
        embeddingDimension: embeddingDimension.filter(|_| includesIndex),
        includesIndex,
        counts,
        files,
    };
    zip.start_file("manifest.json", SimpleFileOptions::default().compression_method(CompressionMethod::Deflated))?;
    zip.write_all(&serde_json::to_vec_pretty(&manifest).map_err(|e| archiveError::new("internal", e))?)?;
    zip.finish()?.sync_all()?;
    Ok(())
}

/// Path file di arsip yang boleh ada: notebook.db atau sources/<nama file aman>.
fn isAllowedPath(path: &str) -> bool {
    path == "notebook.db" || path.strip_prefix("sources/").is_some_and(isSafeFileName)
}

/// Membuka arsip dan memvalidasi manifest serta daftar entri tanpa membaca isi file.
fn openArchive(path: &Path) -> Result<(ZipArchive<File>, manifest), archiveError> {
    let mut zip = ZipArchive::new(File::open(path)?)?;
    let manifest: manifest = {
        let entry = zip.by_name("manifest.json").map_err(|_| archiveError::new("unreadable", "manifest.json is missing"))?;
        if entry.size() > maxManifestBytes {
            return Err(archiveError::new("unreadable", "manifest.json is too large"));
        }
        serde_json::from_reader(entry.take(maxManifestBytes)).map_err(|e| archiveError::new("unreadable", e))?
    };
    if manifest.formatVersion != formatVersion {
        return Err(archiveError::new("unsupportedFormat", format!("format version {}", manifest.formatVersion)));
    }
    if manifest.schemaVersion > migrations.len() as i64 {
        return Err(archiveError::new("newerSchema", format!("schema version {}", manifest.schemaVersion)));
    }
    let listed: HashSet<&str> = manifest.files.iter().map(|file| file.path.as_str()).collect();
    if listed.len() != manifest.files.len() || !listed.contains("notebook.db") || !listed.iter().all(|path| isAllowedPath(path)) {
        return Err(archiveError::new("unsafeEntry", "manifest lists an invalid file"));
    }
    if zip.len() != listed.len() + 1 {
        return Err(archiveError::new("unsafeEntry", "archive entries do not match the manifest"));
    }
    for index in 0..zip.len() {
        let name = zip.name_for_index(index).and_then(Result::ok).map(|name| name.to_string()).unwrap_or_default();
        if name != "manifest.json" && !listed.contains(name.as_str()) {
            return Err(archiveError::new("unsafeEntry", format!("unexpected entry {name}")));
        }
    }
    Ok((zip, manifest))
}

/// Mengekstrak satu file arsip ke tujuan sambil memeriksa ukuran dan SHA-256-nya.
fn readVerified(
    zip: &mut ZipArchive<File>,
    file: &manifestFile,
    destination: &Path,
    progress: &mut dyn FnMut(u64),
) -> Result<(), archiveError> {
    let entry = zip.by_name(&file.path)?;
    let mut reader = entry.take(file.byteSize + 1);
    let mut output = File::create(destination)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    let mut size = 0u64;
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        output.write_all(&buffer[..read])?;
        size += read as u64;
        progress(read as u64);
    }
    if size != file.byteSize || toHex(&hasher.finalize()) != file.sha256 {
        return Err(archiveError::new("checksumMismatch", format!("{} does not match the manifest", file.path)));
    }
    Ok(())
}

/// Menolak import jika ruang disk tidak cukup setelah dikurangi cadangan 1 GB.
fn checkSpace(dataDir: &Path, manifest: &manifest) -> Result<(), archiveError> {
    let needed: u64 = manifest.files.iter().map(|file| file.byteSize).sum();
    match crate::storage::freeDiskBytes(dataDir) {
        Some(free) if needed.saturating_add(reserveBytes) > free => {
            Err(archiveError::new("notEnoughSpace", format!("needs {needed} bytes plus 1 GB, {free} available")))
        }
        _ => Ok(()),
    }
}

/// Memvalidasi manifest, daftar entri, dan ruang disk, lalu meringkas arsip untuk dialog import; checksum dicek saat import.
pub fn inspectArchive(data: &dataSlot, path: &Path) -> Result<archiveInfo, archiveError> {
    let (_, manifest) = openArchive(path)?;
    checkSpace(&dataDirOf(data)?, &manifest)?;
    let exists = {
        let guard = lockOrRecover(data);
        let opened = guard.as_ref().ok_or_else(|| archiveError::new("internal", "data folder is not configured"))?;
        opened.connection.query_row("SELECT 1 FROM notebooks WHERE id = ?1", params![manifest.notebookId], |_| Ok(())).optional()?.is_some()
    };
    Ok(archiveInfo { notebookId: manifest.notebookId, notebookTitle: manifest.notebookTitle, exists, counts: manifest.counts })
}

/// Folder data yang sedang dipakai.
fn dataDirOf(data: &dataSlot) -> Result<PathBuf, archiveError> {
    let guard = lockOrRecover(data);
    let opened = guard.as_ref().ok_or_else(|| archiveError::new("internal", "data folder is not configured"))?;
    Ok(opened.dataDir.clone())
}

/// Mengimpor arsip dan mengembalikan ID notebook hasil import.
pub fn importNotebook(
    data: &dataSlot,
    path: &Path,
    mode: importMode,
    now: i64,
    progress: &mut dyn FnMut(f64),
) -> Result<String, archiveError> {
    let (mut zip, manifest) = openArchive(path)?;
    let dataDir = dataDirOf(data)?;
    checkSpace(&dataDir, &manifest)?;
    let staging = dataDir.join("importStaging").join(uuid::Uuid::now_v7().to_string());
    fs::create_dir_all(staging.join("sources"))?;
    let result = (|| {
        let total: u64 = manifest.files.iter().map(|file| file.byteSize).sum();
        let mut done = 0u64;
        for file in &manifest.files {
            readVerified(&mut zip, file, &staging.join(&file.path), &mut |bytes| {
                done += bytes;
                progress(0.9 * done as f64 / total.max(1) as f64);
            })?;
        }
        let notebookId = commitImport(data, &staging, &manifest, mode, now)?;
        progress(1.0);
        Ok(notebookId)
    })();
    let _ = fs::remove_dir_all(&staging);
    result
}

/// Notebook, sumber, catatan, dan output di database arsip.
struct archiveContent {
    notebookTitle: String,
    sources: Vec<(String, String)>,
    otherIds: Vec<String>,
}

/// Membaca ID dan nama file dari notebook.db arsip, lalu memastikan semuanya aman.
fn readArchiveContent(dbPath: &Path, manifest: &manifest) -> Result<archiveContent, archiveError> {
    let archive = Connection::open_with_flags(dbPath, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    archive.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
    archive.execute_batch("PRAGMA trusted_schema = OFF")?;
    let invalid = |detail: &str| archiveError::new("invalidContent", detail.to_string());
    let notebooks: Vec<(String, String)> = {
        let mut statement = archive.prepare("SELECT id, title FROM notebooks")?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect::<Result<_, _>>()?
    };
    let [(notebookId, notebookTitle)] = notebooks.as_slice() else { return Err(invalid("archive must hold exactly one notebook")) };
    if *notebookId != manifest.notebookId || !isSafeId(notebookId) {
        return Err(invalid("notebook id does not match the manifest"));
    }
    let listed: HashSet<&str> = manifest.files.iter().map(|file| file.path.as_str()).collect();
    let sources: Vec<(String, String)> = {
        let mut statement = archive.prepare("SELECT id, storedFileName FROM sources")?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect::<Result<_, _>>()?
    };
    for (id, storedFileName) in &sources {
        if !isSafeId(id) || !storedFileName.starts_with(&format!("{id}.")) || !listed.contains(format!("sources/{storedFileName}").as_str()) {
            return Err(invalid("a source file is missing or unsafe"));
        }
    }
    let otherIds: Vec<String> = {
        let mut statement = archive.prepare("SELECT id FROM notes UNION ALL SELECT id FROM studioOutputs")?;
        let rows = statement.query_map([], |row| row.get(0))?;
        rows.collect::<Result<_, _>>()?
    };
    Ok(archiveContent { notebookTitle: notebookTitle.clone(), sources, otherIds })
}

/// URI SQLite read-only untuk file database arsip.
fn readOnlyUri(path: &Path) -> Result<String, archiveError> {
    let url = url::Url::from_file_path(path).map_err(|_| archiveError::new("internal", "archive path is not absolute"))?;
    Ok(format!("{url}?mode=ro"))
}

/// Judul notebook untuk Import as copy, dipotong agar akhiran tetap muat.
fn copyTitle(title: &str) -> String {
    let kept: String = title.trim().chars().take(maxTitleLength - copySuffix.chars().count()).collect();
    format!("{}{copySuffix}", kept.trim_end())
}

/// Menyalin baris dari archive ke main dengan kolom yang dipetakan lewat idMap dan chunkMap.
fn copyTable(tx: &Connection, table: &str, overrides: &[(&str, String)], suffix: &str) -> Result<(), archiveError> {
    let columns: Vec<String> = {
        let mut statement = tx.prepare(&format!("SELECT name FROM pragma_table_info('{table}', 'main')"))?;
        let rows = statement.query_map([], |row| row.get(0))?;
        rows.collect::<Result<_, _>>()?
    };
    let select: Vec<String> = columns
        .iter()
        .map(|column| overrides.iter().find(|(name, _)| *name == column.as_str()).map(|(_, sql)| sql.clone()).unwrap_or(format!("a.{column}")))
        .collect();
    tx.execute(
        &format!("INSERT INTO main.{table} ({}) SELECT {} FROM archive.{table} a {suffix}", columns.join(", "), select.join(", ")),
        [],
    )?;
    Ok(())
}

/// Ekspresi SQL yang memetakan ID lama di kolom arsip ke ID baru.
fn mapped(column: &str) -> String {
    format!("(SELECT new FROM temp.idMap WHERE old = a.{column})")
}

/// Memindahkan file sumber yang sudah diverifikasi lalu menyalin semua baris dalam satu transaksi.
fn commitImport(data: &dataSlot, staging: &Path, manifest: &manifest, mode: importMode, now: i64) -> Result<String, archiveError> {
    let content = readArchiveContent(&staging.join("notebook.db"), manifest)?;
    let mut guard = lockOrRecover(data);
    let opened = guard.as_mut().ok_or_else(|| archiveError::new("internal", "data folder is not configured"))?;
    let dataDir = opened.dataDir.clone();
    let conn = &mut opened.connection;
    let exists = conn.query_row("SELECT 1 FROM notebooks WHERE id = ?1", params![manifest.notebookId], |_| Ok(())).optional()?.is_some();
    if exists && mode == importMode::new {
        return Err(archiveError::new("conflict", "a notebook with this id already exists"));
    }
    let busy = "SELECT 1 FROM jobs WHERE notebookId = ?1 AND status = 'running'";
    if exists && mode == importMode::replace && conn.query_row(busy, params![manifest.notebookId], |_| Ok(())).optional()?.is_some() {
        return Err(archiveError::new("notebookBusy", "the local notebook is still processing"));
    }
    let copy = mode == importMode::copy;
    let newId = |id: &str| if copy { uuid::Uuid::now_v7().to_string() } else { id.to_string() };
    let mut idMap: HashMap<String, String> = HashMap::new();
    let notebookId = newId(&manifest.notebookId);
    idMap.insert(manifest.notebookId.clone(), notebookId.clone());
    for (id, _) in &content.sources {
        idMap.insert(id.clone(), newId(id));
    }
    for id in &content.otherIds {
        idMap.insert(id.clone(), newId(id));
    }
    let title = if copy { copyTitle(&content.notebookTitle) } else { content.notebookTitle.clone() };
    let target = notebookDir(&dataDir, &notebookId)?;
    let replaced = target.with_file_name(format!("{notebookId}.replaced-{}", uuid::Uuid::now_v7()));
    if exists && !copy && target.exists() {
        fs::rename(&target, &replaced)?;
    }
    let moved = (|| -> Result<(), archiveError> {
        fs::create_dir_all(target.join("sources"))?;
        for (id, storedFileName) in &content.sources {
            let extension = &storedFileName[id.len()..];
            fs::rename(staging.join("sources").join(storedFileName), target.join("sources").join(format!("{}{extension}", idMap[id])))?;
        }
        Ok(())
    })();
    let committed = moved.and_then(|_| {
        let trusted: i64 = conn.query_row("PRAGMA trusted_schema", [], |row| row.get(0))?;
        conn.execute_batch("PRAGMA trusted_schema = OFF")?;
        conn.execute("ATTACH DATABASE ?1 AS archive", params![readOnlyUri(&staging.join("notebook.db"))?])?;
        let inserted = insertRows(conn, manifest, &idMap, &notebookId, &title, exists && !copy, now);
        conn.execute_batch(&format!(
            "DETACH DATABASE archive; DROP TABLE IF EXISTS temp.idMap; DROP TABLE IF EXISTS temp.chunkMap; PRAGMA trusted_schema = {trusted};"
        ))?;
        inserted
    });
    match committed {
        Ok(()) => {
            forgetPendingDeletes(&dataDir, &target)?;
            if replaced.exists() {
                removeOrQueue(&dataDir, &replaced)?;
            }
            Ok(notebookId)
        }
        Err(error) => {
            let _ = fs::remove_dir_all(&target);
            if replaced.exists() {
                let _ = fs::rename(&replaced, &target);
            }
            Err(error)
        }
    }
}

/// Menulis semua baris arsip, vektor, dan job lanjutan ke database dalam satu transaksi.
fn insertRows(
    conn: &mut Connection,
    manifest: &manifest,
    idMap: &HashMap<String, String>,
    notebookId: &str,
    title: &str,
    replace: bool,
    now: i64,
) -> Result<(), archiveError> {
    let tx = conn.transaction()?;
    if replace {
        deleteNotebookIn(&tx, &manifest.notebookId)?;
    }
    tx.execute_batch(
        "CREATE TEMP TABLE idMap (old TEXT PRIMARY KEY, new TEXT NOT NULL);
         CREATE TEMP TABLE chunkMap (old INTEGER PRIMARY KEY, new INTEGER NOT NULL);",
    )?;
    {
        let mut insert = tx.prepare("INSERT INTO temp.idMap (old, new) VALUES (?1, ?2)")?;
        for (old, new) in idMap {
            insert.execute(params![old, new])?;
        }
    }
    tx.execute(
        "INSERT INTO main.notebooks (id, title, isPinned, chatStyle, chatCustomPrompt, chatResponseLength, outputLanguage,
                                     createdAt, updatedAt, lastOpenedAt)
         SELECT ?1, ?2, isPinned, chatStyle, chatCustomPrompt, chatResponseLength, outputLanguage, createdAt, ?3, ?3
         FROM archive.notebooks",
        params![notebookId, title, now],
    )?;
    let sourceFile = format!("{} || substr(a.storedFileName, length(a.id) + 1)", mapped("id"));
    let chunk = || "(SELECT new FROM temp.chunkMap WHERE old = a.chunkId)".to_string();
    copyTable(&tx, "sources", &[("id", mapped("id")), ("notebookId", mapped("notebookId")), ("originNoteId", mapped("originNoteId")), ("storedFileName", sourceFile), ("embeddingModel", "NULL".into())], "")?;
    copyTable(&tx, "sourceTexts", &[("sourceId", mapped("sourceId"))], "")?;
    copyTable(&tx, "chunks", &[("id", "NULL".into()), ("sourceId", mapped("sourceId")), ("notebookId", mapped("notebookId"))], "ORDER BY a.id")?;
    tx.execute_batch(
        "INSERT INTO temp.chunkMap (old, new)
         SELECT a.id, c.id FROM archive.chunks a
         JOIN temp.idMap m ON m.old = a.sourceId
         JOIN main.chunks c ON c.sourceId = m.new AND c.ordinal = a.ordinal",
    )?;
    copyTable(&tx, "notes", &[("id", mapped("id")), ("notebookId", mapped("notebookId")), ("originMessageId", "NULL".into())], "")?;
    copyTable(&tx, "noteCitations", &[("noteId", mapped("noteId")), ("chunkId", chunk())], "")?;
    copyTable(&tx, "studioOutputs", &[("id", mapped("id")), ("notebookId", mapped("notebookId"))], "")?;
    copyTable(&tx, "studioOutputSources", &[("studioOutputId", mapped("studioOutputId")), ("sourceId", mapped("sourceId"))], "")?;
    copyTable(&tx, "studioCitations", &[("studioOutputId", mapped("studioOutputId")), ("chunkId", chunk())], "")?;
    copyTable(&tx, "studioPresets", &[("notebookId", mapped("notebookId"))], "")?;
    tx.execute(
        "UPDATE main.studioOutputs SET status = 'cancelled' WHERE notebookId = ?1 AND status IN ('queued', 'running')",
        params![notebookId],
    )?;
    importVectors(&tx, manifest, notebookId, now)?;
    scheduleImportJobs(&tx, notebookId, now)?;
    tx.commit()?;
    Ok(())
}

/// Memakai vektor dari arsip jika embedding model dan dimensinya sama dengan yang aktif.
fn importVectors(tx: &Connection, manifest: &manifest, notebookId: &str, now: i64) -> Result<(), archiveError> {
    let active = getRuntimeSettings(tx)?.embeddingModel;
    let (Some(model), Some(dimension)) = (manifest.embeddingModel.as_ref(), manifest.embeddingDimension) else { return Ok(()) };
    if !manifest.includesIndex || active.as_ref() != Some(model) {
        return Ok(());
    }
    match vectorTableDimension(tx)? {
        None => {
            ensureVectorTable(tx, dimension)?;
            setSetting(tx, "model.embeddingDimension", &json!(dimension), now)?;
        }
        Some(existing) if existing != dimension => return Ok(()),
        Some(_) => {}
    }
    tx.execute(
        "INSERT INTO main.chunkVectors (chunkId, notebookId, sourceId, embedding)
         SELECT c.id, c.notebookId, c.sourceId, e.embedding FROM archive.chunkEmbeddings e
         JOIN temp.chunkMap m ON m.old = e.chunkId
         JOIN main.chunks c ON c.id = m.new
         WHERE length(e.embedding) = ?1",
        params![(dimension * 4) as i64],
    )?;
    tx.execute(
        "UPDATE main.sources SET embeddingModel = ?2
         WHERE notebookId = ?1 AND EXISTS (SELECT 1 FROM main.chunks c WHERE c.sourceId = sources.id)
           AND NOT EXISTS (SELECT 1 FROM main.chunks c WHERE c.sourceId = sources.id
                           AND c.id NOT IN (SELECT chunkId FROM main.chunkVectors WHERE notebookId = ?1))",
        params![notebookId, model],
    )?;
    Ok(())
}

/// Mengantrikan re-index atau ingest lanjutan untuk sumber yang belum lengkap.
fn scheduleImportJobs(tx: &Connection, notebookId: &str, now: i64) -> Result<(), archiveError> {
    let sources: Vec<(String, String, bool, bool)> = {
        let mut statement = tx.prepare(
            "SELECT id, status, embeddingModel IS NOT NULL, EXISTS (SELECT 1 FROM chunks c WHERE c.sourceId = sources.id)
             FROM sources WHERE notebookId = ?1",
        )?;
        let rows = statement.query_map(params![notebookId], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))?;
        rows.collect::<Result<_, _>>()?
    };
    for (sourceId, status, embedded, hasChunks) in sources {
        let jobId = uuid::Uuid::now_v7().to_string();
        let (kind, step, nextStatus): (&str, Option<Value>, &str) = match (status.as_str(), embedded, hasChunks) {
            ("ready", true, _) => continue,
            ("ready", false, _) => ("reindexSource", None, "ready"),
            ("summarizing", true, _) => ("ingestSource", Some(json!({"step": "guide", "groupIndex": 0, "parts": []})), "summarizing"),
            (_, _, true) => ("ingestSource", Some(json!({"step": "embed", "nextOrdinal": 0})), "embedding"),
            _ => ("ingestSource", None, "pending"),
        };
        let priority = if kind == "reindexSource" { jobRepository::priorityReindex } else { jobRepository::priorityIngest };
        jobRepository::enqueue(tx, &jobId, kind, Some(notebookId), Some(&sourceId), priority, now)?;
        if let Some(step) = step {
            jobRepository::saveStep(tx, &jobId, &step, 0.1, nextStatus)?;
        }
        tx.execute(
            "UPDATE sources SET status = ?2, errorKind = NULL, errorMessage = NULL WHERE id = ?1",
            params![sourceId, nextStatus],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::vectorTable::insertVectors;
    use crate::storage::openDataDir;
    use std::sync::Mutex;

    /// Data contoh: notebook n1 dengan sumber siap, vektor, catatan, output Studio, dan chat, ditambah notebook n2.
    const seedSql: &str = "
        INSERT INTO settings (key, value, updatedAt) VALUES ('model.embedding', '\"bge\"', 0);
        INSERT INTO notebooks (id, title, outputLanguage, createdAt, updatedAt) VALUES
          ('n1', 'Research', 'id', 1, 1), ('n2', 'Other', 'en', 1, 1);
        INSERT INTO sources (id, notebookId, kind, title, storedFileName, byteSize, contentHash, status, embeddingModel, createdAt, updatedAt) VALUES
          ('s1', 'n1', 'txt', 'Alpha', 's1.txt', 5, 'h1', 'ready', 'bge', 1, 1),
          ('s2', 'n1', 'txt', 'Beta', 's2.txt', 4, 'h2', 'embedding', NULL, 1, 1),
          ('s9', 'n2', 'txt', 'Gamma', 's9.txt', 3, 'h9', 'ready', 'bge', 1, 1);
        INSERT INTO sourceTexts (sourceId, markdown, charCount) VALUES ('s1', 'alpha beta', 10);
        INSERT INTO chunks (id, sourceId, notebookId, ordinal, text, charStart, charEnd, tokenCount) VALUES
          (1, 's9', 'n2', 0, 'gamma', 0, 5, 1),
          (2, 's1', 'n1', 0, 'alpha', 0, 5, 1),
          (3, 's1', 'n1', 1, 'beta', 6, 10, 1),
          (4, 's2', 'n1', 0, 'delta', 0, 5, 1);
        INSERT INTO chatMessages (id, notebookId, role, content, createdAt) VALUES ('m1', 'n1', 'assistant', 'hi', 1);
        INSERT INTO notes (id, notebookId, kind, title, contentMarkdown, originMessageId, createdAt, updatedAt) VALUES
          ('t1', 'n1', 'savedResponse', 'Saved', 'beta [1]', 'm1', 1, 1);
        INSERT INTO noteCitations (noteId, number, chunkId, sourceTitle, excerpt) VALUES ('t1', 1, 3, 'Alpha', 'beta');
        INSERT INTO studioOutputs (id, notebookId, type, title, status, options, contentJson, outputLanguage, createdAt) VALUES
          ('o1', 'n1', 'quiz', 'Quiz', 'ready', '{}', '{}', 'id', 1),
          ('o2', 'n1', 'quiz', 'Broken', 'failed', '{}', NULL, 'id', 1);
        INSERT INTO studioOutputSources (studioOutputId, sourceId) VALUES ('o1', 's1');
        INSERT INTO studioCitations (studioOutputId, number, chunkId, sourceTitle, excerpt) VALUES ('o1', 1, 2, 'Alpha', 'alpha');
    ";

    /// Membuat folder data berisi data contoh, file sumber, dan vektor berdimensi 4.
    fn setup(dir: &tempfile::TempDir) -> dataSlot {
        let opened = openDataDir(dir.path()).unwrap();
        let conn = &opened.connection;
        conn.execute_batch(seedSql).unwrap();
        for (notebook, name, text) in [("n1", "s1.txt", "alpha"), ("n1", "s2.txt", "delt"), ("n2", "s9.txt", "gam")] {
            let folder = sourcesDir(dir.path(), notebook).unwrap();
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join(name), text).unwrap();
        }
        ensureVectorTable(conn, 4).unwrap();
        insertVectors(conn, "n1", "s1", &[(2, vec![1.0, 0.0, 0.0, 0.0]), (3, vec![0.0, 1.0, 0.0, 0.0])]).unwrap();
        insertVectors(conn, "n2", "s9", &[(1, vec![0.0, 0.0, 1.0, 0.0])]).unwrap();
        Mutex::new(Some(opened))
    }

    /// Menjalankan query angka di database aplikasi.
    fn number(data: &dataSlot, sql: &str) -> i64 {
        lockOrRecover(data).as_ref().unwrap().connection.query_row(sql, [], |row| row.get(0)).unwrap()
    }

    /// Menjalankan query teks di database aplikasi.
    fn text(data: &dataSlot, sql: &str) -> String {
        lockOrRecover(data).as_ref().unwrap().connection.query_row(sql, [], |row| row.get(0)).unwrap()
    }

    /// Mengekspor n1 ke file di folder uji.
    fn exported(data: &dataSlot, dir: &tempfile::TempDir, includeIndex: bool) -> PathBuf {
        let target = dir.path().join("out").join("Research.arunika");
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        exportNotebook(data, "n1", includeIndex, &target, 9, &mut |_| {}).unwrap();
        target
    }

    /// Membaca semua entri arsip.
    fn entries(path: &Path) -> Vec<(String, Vec<u8>)> {
        let mut zip = ZipArchive::new(File::open(path).unwrap()).unwrap();
        (0..zip.len())
            .map(|index| {
                let mut entry = zip.by_index(index).unwrap();
                let mut bytes = Vec::new();
                entry.read_to_end(&mut bytes).unwrap();
                (entry.name().unwrap().to_string(), bytes)
            })
            .collect()
    }

    /// Menulis ulang arsip dari daftar entri.
    fn rewrite(path: &Path, items: &[(String, Vec<u8>)]) {
        let mut zip = ZipWriter::new(File::create(path).unwrap());
        for (name, bytes) in items {
            zip.start_file(name.as_str(), SimpleFileOptions::default()).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
    }

    /// Mengubah manifest di daftar entri.
    fn editManifest(items: &mut [(String, Vec<u8>)], change: impl FnOnce(&mut Value)) {
        let item = items.iter_mut().find(|(name, _)| name == "manifest.json").unwrap();
        let mut value: Value = serde_json::from_slice(&item.1).unwrap();
        change(&mut value);
        item.1 = serde_json::to_vec(&value).unwrap();
    }

    /// Export menyertakan isi notebook tanpa chat, output gagal, dan notebook lain, lalu import mengembalikannya utuh.
    #[test]
    fn exportThenImportRestoresTheNotebook() {
        let dir = tempfile::tempdir().unwrap();
        let data = setup(&dir);
        let target = exported(&data, &dir, true);
        assert_eq!(fs::read_dir(target.parent().unwrap()).unwrap().count(), 1, "only the finished archive is left");
        let (_, manifest) = openArchive(&target).unwrap();
        assert!(manifest.includesIndex);
        assert_eq!((manifest.counts.sources, manifest.counts.chunks, manifest.counts.notes, manifest.counts.studioOutputs), (2, 3, 1, 1));
        assert_eq!(manifest.embeddingModel.as_deref(), Some("bge"));
        assert_eq!(manifest.embeddingDimension, Some(4));
        let archiveDb = dir.path().join("archive.db");
        fs::write(&archiveDb, &entries(&target).into_iter().find(|(name, _)| name == "notebook.db").unwrap().1).unwrap();
        let archive = Connection::open(&archiveDb).unwrap();
        let tables: i64 = archive
            .query_row("SELECT count(*) FROM sqlite_master WHERE name IN ('chatMessages', 'jobs', 'settings', 'chunkVectors', 'chunksFts')", [], |row| row.get(0))
            .unwrap();
        assert_eq!(tables, 0);
        assert_eq!(archive.query_row("SELECT originMessageId FROM notes", [], |row| row.get::<_, Option<String>>(0)).unwrap(), None);
        assert_eq!(archive.query_row("SELECT count(*) FROM chunkEmbeddings", [], |row| row.get::<_, i64>(0)).unwrap(), 2);
        drop(archive);

        {
            let mut guard = lockOrRecover(&data);
            crate::db::deletion::deleteNotebook(&mut guard.as_mut().unwrap().connection, "n1").unwrap();
        }
        fs::remove_dir_all(notebookDir(dir.path(), "n1").unwrap()).unwrap();
        let pending = dir.path().join(crate::fileStore::pendingDeletesFileName);
        fs::write(&pending, "notebooks/n1
notebooks/n1/sources/s1.txt
notebooks/n2/sources/old.txt
").unwrap();
        let info = inspectArchive(&data, &target).unwrap();
        assert!(!info.exists);
        assert_eq!(importNotebook(&data, &target, importMode::new, 20, &mut |_| {}).unwrap(), "n1");
        assert_eq!(text(&data, "SELECT title FROM notebooks WHERE id = 'n1'"), "Research");
        assert_eq!(number(&data, "SELECT count(*) FROM chatMessages WHERE notebookId = 'n1'"), 0);
        assert_eq!(text(&data, "SELECT c.text FROM noteCitations n JOIN chunks c ON c.id = n.chunkId"), "beta");
        assert_eq!(text(&data, "SELECT c.text FROM studioCitations s JOIN chunks c ON c.id = s.chunkId"), "alpha");
        assert_eq!(number(&data, "SELECT count(*) FROM chunkVectors WHERE notebookId = 'n1'"), 2);
        assert_eq!(number(&data, "SELECT count(*) FROM chunksFts WHERE chunksFts MATCH 'alpha'"), 1);
        assert_eq!(text(&data, "SELECT embeddingModel FROM sources WHERE id = 's1'"), "bge");
        assert_eq!(number(&data, "SELECT count(*) FROM jobs WHERE sourceId = 's1'"), 0);
        assert_eq!(text(&data, "SELECT json_extract(stepState, '$.step') FROM jobs WHERE sourceId = 's2' AND kind = 'ingestSource'"), "embed");
        assert_eq!(fs::read_to_string(sourcesDir(dir.path(), "n1").unwrap().join("s1.txt")).unwrap(), "alpha");
        assert!(!dir.path().join("importStaging").read_dir().unwrap().any(|_| true));
        assert_eq!(fs::read_to_string(&pending).unwrap(), "notebooks/n2/sources/old.txt
");
    }

    /// Import as copy membuat ID baru dan sitasi tetap menunjuk chunk salinan yang benar.
    #[test]
    fn importAsCopyCreatesNewIdsAndRemapsCitations() {
        let dir = tempfile::tempdir().unwrap();
        let data = setup(&dir);
        let target = exported(&data, &dir, true);
        assert!(inspectArchive(&data, &target).unwrap().exists);
        assert_eq!(importNotebook(&data, &target, importMode::new, 20, &mut |_| {}).unwrap_err().kind, "conflict");
        let copyId = importNotebook(&data, &target, importMode::copy, 20, &mut |_| {}).unwrap();
        assert_ne!(copyId, "n1");
        assert_eq!(text(&data, &format!("SELECT title FROM notebooks WHERE id = '{copyId}'")), "Research (imported)");
        assert_eq!(number(&data, &format!("SELECT count(*) FROM sources WHERE notebookId = '{copyId}' AND id IN ('s1', 's2')")), 0);
        assert_eq!(
            text(&data, &format!("SELECT c.notebookId || ':' || c.text FROM notes n JOIN noteCitations k ON k.noteId = n.id JOIN chunks c ON c.id = k.chunkId WHERE n.notebookId = '{copyId}'")),
            format!("{copyId}:beta")
        );
        assert_eq!(number(&data, &format!("SELECT count(*) FROM studioOutputSources o JOIN sources s ON s.id = o.sourceId WHERE s.notebookId = '{copyId}'")), 1);
        let stored = text(&data, &format!("SELECT storedFileName FROM sources WHERE notebookId = '{copyId}' AND title = 'Alpha'"));
        assert!(stored.ends_with(".txt") && !stored.starts_with("s1"));
        assert_eq!(fs::read_to_string(sourcesDir(dir.path(), &copyId).unwrap().join(stored)).unwrap(), "alpha");
        assert_eq!(number(&data, "SELECT count(*) FROM notes WHERE notebookId = 'n1'"), 1);
    }

    /// Replace menghapus chat lokal dan memakai ID dari file; ditolak selama notebook lokal masih diproses.
    #[test]
    fn replaceSwapsTheLocalNotebook() {
        let dir = tempfile::tempdir().unwrap();
        let data = setup(&dir);
        let target = exported(&data, &dir, true);
        {
            let guard = lockOrRecover(&data);
            let conn = &guard.as_ref().unwrap().connection;
            conn.execute_batch("UPDATE notebooks SET title = 'Local edit' WHERE id = 'n1';").unwrap();
            jobRepository::enqueue(conn, "busy", "ingestSource", Some("n1"), Some("s2"), 1, 1).unwrap();
            conn.execute("UPDATE jobs SET status = 'running' WHERE id = 'busy'", []).unwrap();
        }
        assert_eq!(importNotebook(&data, &target, importMode::replace, 20, &mut |_| {}).unwrap_err().kind, "notebookBusy");
        assert_eq!(text(&data, "SELECT title FROM notebooks WHERE id = 'n1'"), "Local edit");
        lockOrRecover(&data).as_ref().unwrap().connection.execute("DELETE FROM jobs", []).unwrap();
        assert_eq!(importNotebook(&data, &target, importMode::replace, 20, &mut |_| {}).unwrap(), "n1");
        assert_eq!(text(&data, "SELECT title FROM notebooks WHERE id = 'n1'"), "Research");
        assert_eq!(number(&data, "SELECT count(*) FROM chatMessages"), 0);
        assert_eq!(number(&data, "SELECT count(*) FROM notebooks"), 2);
        assert_eq!(number(&data, "SELECT count(*) FROM chunks WHERE notebookId = 'n1'"), 3);
        assert!(!fs::read_dir(dir.path().join("notebooks")).unwrap().any(|entry| entry.unwrap().file_name().to_string_lossy().contains(".replaced")));
        assert_eq!(fs::read_to_string(sourcesDir(dir.path(), "n1").unwrap().join("s2.txt")).unwrap(), "delt");
    }

    /// Tanpa indeks, atau dengan embedding model lain, vektor tidak dipakai dan sumber siap di-re-index.
    #[test]
    fn importWithoutUsableVectorsSchedulesReindex() {
        let dir = tempfile::tempdir().unwrap();
        let data = setup(&dir);
        let withoutIndex = exported(&data, &dir, false);
        assert!(!openArchive(&withoutIndex).unwrap().1.includesIndex);
        let copyId = importNotebook(&data, &withoutIndex, importMode::copy, 20, &mut |_| {}).unwrap();
        assert_eq!(number(&data, &format!("SELECT count(*) FROM chunkVectors WHERE notebookId = '{copyId}'")), 0);
        assert_eq!(number(&data, &format!("SELECT count(*) FROM jobs WHERE notebookId = '{copyId}' AND kind = 'reindexSource'")), 1);

        let withIndex = exported(&data, &dir, true);
        lockOrRecover(&data).as_ref().unwrap().connection.execute("UPDATE settings SET value = '\"other\"' WHERE key = 'model.embedding'", []).unwrap();
        let otherId = importNotebook(&data, &withIndex, importMode::copy, 20, &mut |_| {}).unwrap();
        assert_eq!(number(&data, &format!("SELECT count(*) FROM chunkVectors WHERE notebookId = '{otherId}'")), 0);
        assert_eq!(number(&data, &format!("SELECT count(*) FROM sources WHERE notebookId = '{otherId}' AND embeddingModel IS NOT NULL")), 0);
        assert_eq!(number(&data, &format!("SELECT count(*) FROM jobs WHERE notebookId = '{otherId}' AND kind = 'reindexSource'")), 1);
    }

    /// Arsip yang diubah, berisi entri berbahaya, atau dari skema lebih baru ditolak tanpa mengubah data.
    #[test]
    fn invalidArchivesAreRejected() {
        let dir = tempfile::tempdir().unwrap();
        let data = setup(&dir);
        let target = exported(&data, &dir, true);
        let original = entries(&target);
        let notebooksBefore = number(&data, "SELECT count(*) FROM notebooks");
        let bad = dir.path().join("bad.arunika");
        let check = |items: &[(String, Vec<u8>)], kind: &str| {
            rewrite(&bad, items);
            if kind != "checksumMismatch" {
                assert_eq!(inspectArchive(&data, &bad).unwrap_err().kind, kind);
            }
            assert_eq!(importNotebook(&data, &bad, importMode::copy, 20, &mut |_| {}).unwrap_err().kind, kind);
        };

        let mut tampered = original.clone();
        tampered.iter_mut().find(|(name, _)| name == "sources/s1.txt").unwrap().1 = b"ALPHA".to_vec();
        check(&tampered, "checksumMismatch");

        for evil in ["../evil.txt", "/abs.txt", "C:/abs.txt", "sources/../../evil.txt"] {
            let mut items = original.clone();
            items.push((evil.to_string(), b"x".to_vec()));
            editManifest(&mut items, |value| value["files"].as_array_mut().unwrap().push(json!({"path": evil, "sha256": "0", "byteSize": 1})));
            check(&items, "unsafeEntry");
        }
        let mut extra = original.clone();
        extra.push(("sources/extra.txt".to_string(), b"x".to_vec()));
        check(&extra, "unsafeEntry");

        let mut newer = original.clone();
        editManifest(&mut newer, |value| value["schemaVersion"] = json!(99));
        check(&newer, "newerSchema");

        let mut huge = original.clone();
        editManifest(&mut huge, |value| value["files"][0]["byteSize"] = json!(u64::MAX / 2));
        check(&huge, "notEnoughSpace");

        let mut format = original.clone();
        editManifest(&mut format, |value| value["formatVersion"] = json!(2));
        check(&format, "unsupportedFormat");

        fs::write(&bad, b"not a zip").unwrap();
        assert_eq!(inspectArchive(&data, &bad).unwrap_err().kind, "unreadable");
        assert_eq!(number(&data, "SELECT count(*) FROM notebooks"), notebooksBefore);
        assert!(!dir.path().join("importStaging").read_dir().unwrap().any(|_| true));
    }

    /// Database arsip di-attach read-only, dan trusted_schema kembali seperti semula setelah import.
    #[test]
    fn archiveDatabaseIsAttachedReadOnly() {
        let dir = tempfile::tempdir().unwrap();
        let data = setup(&dir);
        let target = exported(&data, &dir, true);
        importNotebook(&data, &target, importMode::copy, 20, &mut |_| {}).unwrap();
        assert_eq!(number(&data, "PRAGMA trusted_schema"), 1);
        let file = dir.path().join("plain.db");
        Connection::open(&file).unwrap().execute_batch("CREATE TABLE t (x INTEGER);").unwrap();
        let conn = Connection::open_in_memory().unwrap();
        conn.execute("ATTACH DATABASE ?1 AS archive", params![readOnlyUri(&file).unwrap()]).unwrap();
        let error = conn.execute("INSERT INTO archive.t VALUES (1)", []).unwrap_err().to_string();
        assert!(error.contains("readonly"), "{error}");
    }

    /// Dua export paralel ke tujuan yang sama tetap menghasilkan arsip utuh tanpa file sementara tersisa.
    #[test]
    fn parallelExportsToTheSameFileStayValid() {
        let dir = tempfile::tempdir().unwrap();
        let data = setup(&dir);
        let target = dir.path().join("out").join("Same.arunika");
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::thread::scope(|scope| {
            for _ in 0..2 {
                scope.spawn(|| exportNotebook(&data, "n1", true, &target, 9, &mut |_| {}).unwrap());
            }
        });
        assert_eq!(fs::read_dir(target.parent().unwrap()).unwrap().count(), 1);
        let (mut zip, manifest) = openArchive(&target).unwrap();
        let staging = dir.path().join("check");
        fs::create_dir_all(staging.join("sources")).unwrap();
        for file in &manifest.files {
            readVerified(&mut zip, file, &staging.join(&file.path), &mut |_| {}).unwrap();
        }
    }

    /// Judul salinan dipotong agar akhiran tetap muat dalam batas judul.
    #[test]
    fn copyTitleFitsTheLimit() {
        assert_eq!(copyTitle("Research"), "Research (imported)");
        assert_eq!(copyTitle(&"a".repeat(maxTitleLength)).chars().count(), maxTitleLength);
    }
}
