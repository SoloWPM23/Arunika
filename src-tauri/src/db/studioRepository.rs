//! Penyimpanan output Studio, sitasinya, sumbernya, dan preset Customize per notebook.
use super::chatRepository::{chatCitation, newCitation, supportedOutputLanguages};
use crate::chat::cleanCitations;
use super::dbError;
use super::jobRepository;
use super::sourceRepository::touchNotebook;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Tipe output Studio.
pub const studioTypes: [&str; 4] = ["report", "flashcards", "quiz", "mindMap"];
/// Template Report.
const reportTemplates: [&str; 3] = ["briefingDoc", "studyGuide", "custom"];
/// Tingkat jumlah item Flashcards dan Quiz.
const itemCounts: [&str; 3] = ["fewer", "standard", "more"];
/// Tingkat kesulitan Flashcards dan Quiz.
const difficulties: [&str; 3] = ["easy", "medium", "hard"];
/// Panjang maksimum fokus Customize.
pub const maxFocusLength: usize = 500;
/// Panjang maksimum deskripsi laporan kustom.
pub const maxCustomPromptLength: usize = 2000;
/// Panjang maksimum judul output.
pub const maxOutputTitleLength: usize = 200;
/// Panjang cuplikan isi untuk kartu output.
const excerptLength: usize = 300;

/// Pilihan Customize output Studio.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct studioOptions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    #[serde(default)]
    pub focus: String,
    #[serde(default)]
    pub customPrompt: String,
    pub language: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub difficulty: Option<String>,
}

/// Ringkasan output Studio untuk daftar dan kartu.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct studioSummary {
    pub id: String,
    pub notebookId: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub subtype: Option<String>,
    pub title: String,
    pub status: String,
    pub options: studioOptions,
    pub progress: Option<f64>,
    pub progressLabel: Option<String>,
    pub errorKind: Option<String>,
    pub errorMessage: Option<String>,
    pub modelId: Option<String>,
    pub excerpt: String,
    pub sourceCount: i64,
    pub createdAt: i64,
    pub completedAt: Option<i64>,
}

/// Detail output Studio beserta isi dan sitasinya.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct studioDetail {
    #[serde(flatten)]
    pub summary: studioSummary,
    pub contentMarkdown: Option<String>,
    pub contentJson: Option<Value>,
    pub citations: Vec<chatCitation>,
}

/// Hasil job yang disimpan saat output selesai.
pub struct studioResult<'a> {
    pub title: &'a str,
    pub contentMarkdown: Option<&'a str>,
    pub contentJson: Option<&'a Value>,
    pub citations: &'a [newCitation],
    pub sourceIds: &'a [String],
    pub modelId: Option<&'a str>,
}

/// Memeriksa apakah teks melebihi panjang maksimum.
fn tooLong(text: &str, max: usize) -> bool {
    text.chars().count() > max
}

/// Memvalidasi pilihan Customize dan mengembalikan template Report.
pub fn validateOptions(kind: &str, options: &studioOptions) -> Result<Option<String>, dbError> {
    if !studioTypes.contains(&kind) {
        return Err(dbError::invalid(format!("unsupported Studio type {kind}")));
    }
    if !supportedOutputLanguages.contains(&options.language.as_str()) {
        return Err(dbError::invalid(format!("unsupported output language {}", options.language)));
    }
    if tooLong(&options.focus, maxFocusLength) {
        return Err(dbError::invalid(format!("focus must be at most {maxFocusLength} characters")));
    }
    if kind == "flashcards" || kind == "quiz" {
        if !options.count.as_deref().is_none_or(|count| itemCounts.contains(&count)) {
            return Err(dbError::invalid("unsupported item count".into()));
        }
        if !options.difficulty.as_deref().is_none_or(|difficulty| difficulties.contains(&difficulty)) {
            return Err(dbError::invalid("unsupported difficulty".into()));
        }
    }
    if kind != "report" {
        return Ok(None);
    }
    let template = options.template.as_deref().unwrap_or("briefingDoc");
    if !reportTemplates.contains(&template) {
        return Err(dbError::invalid(format!("unsupported report template {template}")));
    }
    if template == "custom" && (options.customPrompt.trim().is_empty() || tooLong(&options.customPrompt, maxCustomPromptLength)) {
        return Err(dbError::invalid(format!("a custom report needs a description of 1 to {maxCustomPromptLength} characters")));
    }
    Ok(Some(template.to_string()))
}

/// Pilihan bawaan: Briefing doc, atau jumlah standar dan kesulitan sedang, dengan bahasa output notebook.
pub fn defaultOptions(kind: &str, language: &str) -> studioOptions {
    let practice = kind == "flashcards" || kind == "quiz";
    studioOptions {
        template: (kind == "report").then(|| "briefingDoc".to_string()),
        focus: String::new(),
        customPrompt: String::new(),
        language: language.to_string(),
        count: practice.then(|| "standard".to_string()),
        difficulty: practice.then(|| "medium".to_string()),
    }
}

/// Membaca preset Customize terakhir notebook untuk satu tipe.
pub fn getPreset(conn: &Connection, notebookId: &str, kind: &str) -> Result<Option<studioOptions>, dbError> {
    let stored: Option<String> = conn
        .query_row("SELECT options FROM studioPresets WHERE notebookId = ?1 AND type = ?2", params![notebookId, kind], |row| row.get(0))
        .optional()?;
    Ok(stored.and_then(|text| serde_json::from_str(&text).ok()))
}

/// Menyimpan pilihan Customize sebagai preset notebook.
pub fn savePreset(conn: &Connection, notebookId: &str, kind: &str, options: &studioOptions, now: i64) -> Result<(), dbError> {
    conn.execute(
        "INSERT INTO studioPresets (notebookId, type, options, updatedAt) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (notebookId, type) DO UPDATE SET options = excluded.options, updatedAt = excluded.updatedAt",
        params![notebookId, kind, serde_json::to_string(options).expect("options always serialize"), now],
    )?;
    Ok(())
}

/// Menghitung sumber terpilih yang ready atau summarizing.
pub fn usableSourceCount(conn: &Connection, notebookId: &str) -> Result<i64, dbError> {
    Ok(conn.query_row(
        "SELECT count(*) FROM sources WHERE notebookId = ?1 AND isSelected = 1 AND status IN ('ready', 'summarizing')",
        params![notebookId],
        |row| row.get(0),
    )?)
}

/// Membuat output queued beserta job-nya.
pub fn createOutput(
    conn: &Connection,
    id: &str,
    jobId: &str,
    notebookId: &str,
    kind: &str,
    options: &studioOptions,
    now: i64,
) -> Result<studioSummary, dbError> {
    let subtype = validateOptions(kind, options)?;
    conn.execute(
        "INSERT INTO studioOutputs (id, notebookId, type, subtype, title, options, outputLanguage, createdAt)
         VALUES (?1, ?2, ?3, ?4, '', ?5, ?6, ?7)",
        params![id, notebookId, kind, subtype, serde_json::to_string(options).expect("options always serialize"), options.language, now],
    )?;
    jobRepository::enqueueStudio(conn, jobId, notebookId, id, now)?;
    touchNotebook(conn, notebookId, now)?;
    getSummary(conn, id)?.ok_or_else(|| dbError::invalid("output was not saved".into()))
}

/// Kolom ringkasan output beserta progres job dan jumlah sumber.
const summaryColumns: &str = "o.id, o.notebookId, o.type, o.subtype, o.title, o.status, o.options, j.progress, j.progressLabel,
     o.errorKind, o.errorMessage, o.modelId, substr(coalesce(o.contentMarkdown, json_extract(o.contentJson, '$.cards[0].question'),
       json_extract(o.contentJson, '$.questions[0].prompt'), json_extract(o.contentJson, '$.root.label'), ''), 1, 400),
     (SELECT count(*) FROM studioOutputSources x WHERE x.studioOutputId = o.id), o.createdAt, o.completedAt";

/// Join ke job aktif terakhir milik output.
const activeJobJoin: &str = "LEFT JOIN jobs j ON j.id = (
     SELECT id FROM jobs WHERE studioOutputId = o.id AND status IN ('queued', 'running')
     ORDER BY createdAt DESC LIMIT 1)";

/// Membuat cuplikan teks laporan tanpa heading, tanda Markdown, dan sitasi.
fn excerptOf(markdown: &str) -> String {
    let plain: Vec<String> = markdown
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .map(|line| line.trim_start_matches(['-', '*', '>', ' ']).replace(['*', '`'], ""))
        .filter(|line| !line.trim().is_empty())
        .collect();
    cleanCitations(&plain.join(" "), 0).0.chars().take(excerptLength).collect()
}

/// Membaca satu baris ringkasan output.
fn readSummary(row: &rusqlite::Row) -> rusqlite::Result<studioSummary> {
    let options: String = row.get(6)?;
    let content: String = row.get(12)?;
    Ok(studioSummary {
        id: row.get(0)?,
        notebookId: row.get(1)?,
        kind: row.get(2)?,
        subtype: row.get(3)?,
        title: row.get(4)?,
        status: row.get(5)?,
        options: serde_json::from_str(&options).unwrap_or_else(|_| defaultOptions("report", "en")),
        progress: row.get(7)?,
        progressLabel: row.get(8)?,
        errorKind: row.get(9)?,
        errorMessage: row.get(10)?,
        modelId: row.get(11)?,
        excerpt: excerptOf(&content),
        sourceCount: row.get(13)?,
        createdAt: row.get(14)?,
        completedAt: row.get(15)?,
    })
}

/// Mengambil output notebook, yang terbaru di atas.
pub fn listOutputs(conn: &Connection, notebookId: &str) -> Result<Vec<studioSummary>, dbError> {
    let mut statement = conn.prepare(&format!(
        "SELECT {summaryColumns} FROM studioOutputs o {activeJobJoin}
         WHERE o.notebookId = ?1 ORDER BY o.createdAt DESC, o.rowid DESC"
    ))?;
    let outputs = statement.query_map(params![notebookId], readSummary)?.collect::<Result<Vec<_>, _>>()?;
    Ok(outputs)
}

/// Mengambil ringkasan satu output.
pub fn getSummary(conn: &Connection, id: &str) -> Result<Option<studioSummary>, dbError> {
    Ok(conn
        .query_row(&format!("SELECT {summaryColumns} FROM studioOutputs o {activeJobJoin} WHERE o.id = ?1"), params![id], readSummary)
        .optional()?)
}

/// Mengambil sitasi output beserta posisi chunk-nya.
fn citationsOf(conn: &Connection, id: &str) -> Result<Vec<chatCitation>, dbError> {
    let mut statement = conn.prepare(
        "SELECT n.number, n.chunkId, c.sourceId, n.sourceTitle, n.excerpt, c.charStart, c.charEnd
         FROM studioCitations n LEFT JOIN chunks c ON c.id = n.chunkId
         WHERE n.studioOutputId = ?1 ORDER BY n.number",
    )?;
    let citations = statement
        .query_map(params![id], |row| {
            Ok(chatCitation {
                number: row.get(0)?,
                chunkId: row.get(1)?,
                sourceId: row.get(2)?,
                sourceTitle: row.get(3)?,
                excerpt: row.get(4)?,
                charStart: row.get(5)?,
                charEnd: row.get(6)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(citations)
}

/// Mengambil detail output beserta isi dan sitasinya.
pub fn getDetail(conn: &Connection, id: &str) -> Result<Option<studioDetail>, dbError> {
    let Some(summary) = getSummary(conn, id)? else { return Ok(None) };
    let (contentMarkdown, contentJson): (Option<String>, Option<String>) = conn.query_row(
        "SELECT contentMarkdown, contentJson FROM studioOutputs WHERE id = ?1",
        params![id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok(Some(studioDetail {
        contentMarkdown,
        contentJson: contentJson.and_then(|text| serde_json::from_str(&text).ok()),
        citations: citationsOf(conn, id)?,
        summary,
    }))
}

/// Mengubah status output yang belum dibatalkan atau selesai.
pub fn setStatus(conn: &Connection, id: &str, status: &str, error: Option<(&str, &str)>) -> Result<bool, dbError> {
    Ok(conn.execute(
        "UPDATE studioOutputs SET status = ?2, errorKind = ?3, errorMessage = ?4
         WHERE id = ?1 AND status NOT IN ('cancelled', 'ready')",
        params![id, status, error.map(|e| e.0), error.map(|e| e.1)],
    )? == 1)
}

/// Menyimpan hasil job beserta sitasi dan sumbernya, kecuali output sudah dibatalkan atau selesai.
pub fn saveResult(conn: &Connection, id: &str, result: &studioResult, now: i64) -> Result<bool, dbError> {
    let saved = conn.execute(
        "UPDATE studioOutputs SET status = 'ready', title = ?2, contentMarkdown = ?3, contentJson = ?4, modelId = ?5,
                completedAt = ?6, errorKind = NULL, errorMessage = NULL
         WHERE id = ?1 AND status NOT IN ('cancelled', 'ready')",
        params![
            id,
            result.title,
            result.contentMarkdown,
            result.contentJson.map(Value::to_string),
            result.modelId,
            now
        ],
    )? == 1;
    if !saved {
        return Ok(false);
    }
    let mut cite = conn.prepare(
        "INSERT INTO studioCitations (studioOutputId, number, chunkId, sourceTitle, excerpt) VALUES (?1, ?2, ?3, ?4, ?5)",
    )?;
    for citation in result.citations {
        cite.execute(params![id, citation.number, citation.chunkId, citation.sourceTitle, citation.excerpt])?;
    }
    let mut source = conn.prepare("INSERT OR IGNORE INTO studioOutputSources (studioOutputId, sourceId) VALUES (?1, ?2)")?;
    for sourceId in result.sourceIds {
        source.execute(params![id, sourceId])?;
    }
    let notebookId: String = conn.query_row("SELECT notebookId FROM studioOutputs WHERE id = ?1", params![id], |row| row.get(0))?;
    touchNotebook(conn, &notebookId, now)?;
    Ok(true)
}

/// Mengantrikan ulang output gagal dan job terakhirnya.
pub fn retryOutput(conn: &Connection, id: &str) -> Result<Option<String>, dbError> {
    let notebookId: Option<String> = conn
        .query_row(
            "UPDATE studioOutputs SET status = 'queued', errorKind = NULL, errorMessage = NULL
             WHERE id = ?1 AND status = 'failed' RETURNING notebookId",
            params![id],
            |row| row.get(0),
        )
        .optional()?;
    if notebookId.is_some() {
        conn.execute(
            "UPDATE jobs SET status = 'queued', attempts = 0, errorKind = NULL, errorMessage = NULL, finishedAt = NULL
             WHERE id = (SELECT id FROM jobs WHERE studioOutputId = ?1 ORDER BY createdAt DESC LIMIT 1)",
            params![id],
        )?;
    }
    Ok(notebookId)
}

/// Mengganti judul output yang sudah selesai.
pub fn renameOutput(conn: &Connection, id: &str, title: &str) -> Result<Option<String>, dbError> {
    let title = title.trim();
    if title.is_empty() || tooLong(title, maxOutputTitleLength) {
        return Err(dbError::invalid(format!("title must be 1 to {maxOutputTitleLength} characters")));
    }
    Ok(conn
        .query_row("UPDATE studioOutputs SET title = ?2 WHERE id = ?1 AND status = 'ready' RETURNING notebookId", params![id, title], |row| {
            row.get(0)
        })
        .optional()?)
}

/// Menghapus output beserta data turunannya.
pub fn deleteOutput(conn: &Connection, id: &str, now: i64) -> Result<Option<String>, dbError> {
    let notebookId: Option<String> =
        conn.query_row("DELETE FROM studioOutputs WHERE id = ?1 RETURNING notebookId", params![id], |row| row.get(0)).optional()?;
    if let Some(notebookId) = &notebookId {
        touchNotebook(conn, notebookId, now)?;
    }
    Ok(notebookId)
}

/// Mengambil data job output, atau None jika output dibatalkan atau selesai.
pub fn jobInput(conn: &Connection, id: &str) -> Result<Option<(String, String, Option<String>, studioOptions)>, dbError> {
    let row: Option<(String, String, Option<String>, String, String)> = conn
        .query_row(
            "SELECT notebookId, type, subtype, options, status FROM studioOutputs WHERE id = ?1",
            params![id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
        )
        .optional()?;
    Ok(row.and_then(|(notebookId, kind, subtype, options, status)| {
        if status == "cancelled" || status == "ready" {
            return None;
        }
        let options = serde_json::from_str(&options).ok()?;
        Some((notebookId, kind, subtype, options))
    }))
}

/// Sumber terpilih yang punya guide dan yang guide-nya belum selesai.
pub struct studioSources {
    pub guides: Vec<(String, String, String, Vec<String>)>,
    pub withoutGuide: Vec<(String, String)>,
}

/// Mengelompokkan sumber terpilih menurut ketersediaan source guide.
pub fn selectedSources(conn: &Connection, notebookId: &str) -> Result<studioSources, dbError> {
    let mut statement = conn.prepare(
        "SELECT id, title, status, guideSummary, guideTopics FROM sources
         WHERE notebookId = ?1 AND isSelected = 1 AND status IN ('ready', 'summarizing') ORDER BY createdAt",
    )?;
    let rows = statement
        .query_map(params![notebookId], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, Option<String>>(4)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut sources = studioSources { guides: Vec::new(), withoutGuide: Vec::new() };
    for (id, title, status, summary, topics) in rows {
        match (status.as_str(), summary) {
            ("ready", Some(summary)) => {
                let topics: Vec<String> = topics.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
                sources.guides.push((id, title, summary, topics));
            }
            _ => sources.withoutGuide.push((id, title)),
        }
    }
    Ok(sources)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{connection::openDatabase, migrations::migrate};

    /// Membuat database dengan notebook dan sumber contoh.
    fn seeded(dir: &tempfile::TempDir) -> Connection {
        let mut conn = openDatabase(&dir.path().join("arunika.db")).unwrap();
        migrate(&mut conn, &dir.path().join("backups"), 0).unwrap();
        conn.execute_batch(
            "INSERT INTO notebooks (id, title, createdAt, updatedAt) VALUES ('n1', 'One', 0, 0);
             INSERT INTO sources (id, notebookId, kind, title, storedFileName, byteSize, contentHash, status, isSelected,
                                  guideSummary, guideTopics, createdAt, updatedAt) VALUES
               ('s1', 'n1', 'pdf', 'Alpha', 's1.pdf', 1, 'h1', 'ready', 1, 'About quantization.', '[\"Q4_K_M\",\"KV cache\"]', 1, 0),
               ('s2', 'n1', 'txt', 'Beta', 's2.txt', 1, 'h2', 'summarizing', 1, NULL, NULL, 2, 0),
               ('s3', 'n1', 'txt', 'Gamma', 's3.txt', 1, 'h3', 'ready', 0, 'Unselected.', '[]', 3, 0),
               ('s4', 'n1', 'txt', 'Delta', 's4.txt', 1, 'h4', 'embedding', 1, NULL, NULL, 4, 0);
             INSERT INTO chunks (id, sourceId, notebookId, ordinal, text, charStart, charEnd, tokenCount)
               VALUES (7, 's1', 'n1', 0, 'Quantized weights', 120, 137, 3);",
        )
        .unwrap();
        conn
    }

    /// Pilihan Report dengan template tertentu.
    fn report(template: &str) -> studioOptions {
        studioOptions { template: Some(template.into()), focus: String::new(), customPrompt: String::new(), language: "en".into(), count: None, difficulty: None }
    }

    /// Pilihan divalidasi per tipe.
    #[test]
    fn optionsAreValidatedPerType() {
        assert_eq!(validateOptions("report", &report("studyGuide")).unwrap().as_deref(), Some("studyGuide"));
        assert!(validateOptions("report", &report("faq")).is_err(), "locked templates are rejected");
        assert!(validateOptions("report", &report("custom")).is_err(), "custom needs a description");
        let custom = studioOptions { customPrompt: "Compare runtimes".into(), ..report("custom") };
        assert!(validateOptions("report", &custom).is_ok());
        assert!(validateOptions("podcast", &report("briefingDoc")).is_err());
        assert!(validateOptions("report", &studioOptions { language: "fr".into(), ..report("briefingDoc") }).is_err());
        assert_eq!(validateOptions("quiz", &defaultOptions("quiz", "id")).unwrap(), None);
        let quiz = defaultOptions("quiz", "id");
        assert_eq!((quiz.count.as_deref(), quiz.difficulty.as_deref()), (Some("standard"), Some("medium")));
        assert!(validateOptions("flashcards", &studioOptions { count: Some("huge".into()), ..quiz.clone() }).is_err());
        assert!(validateOptions("quiz", &studioOptions { difficulty: Some("extreme".into()), ..quiz }).is_err());
    }

    /// Preset menyimpan Customize terakhir per tipe.
    #[test]
    fn presetsRememberTheLastCustomizePerType() {
        let dir = tempfile::tempdir().unwrap();
        let conn = seeded(&dir);
        assert_eq!(getPreset(&conn, "n1", "report").unwrap(), None);
        savePreset(&conn, "n1", "report", &report("studyGuide"), 5).unwrap();
        savePreset(&conn, "n1", "report", &studioOptions { focus: "memory".into(), ..report("briefingDoc") }, 6).unwrap();
        assert_eq!(getPreset(&conn, "n1", "report").unwrap().unwrap().focus, "memory");
    }

    /// Output berpindah dari queued ke ready dengan sitasi dan sumber.
    #[test]
    fn outputGoesFromQueuedToReadyWithCitationsAndSources() {
        let dir = tempfile::tempdir().unwrap();
        let conn = seeded(&dir);
        let created = createOutput(&conn, "o1", "j1", "n1", "report", &report("briefingDoc"), 10).unwrap();
        assert_eq!((created.status.as_str(), created.subtype.as_deref(), created.progress), ("queued", Some("briefingDoc"), Some(0.0)));
        let job = jobRepository::claimNext(&conn, 11).unwrap().unwrap();
        assert_eq!((job.kind.as_str(), job.studioOutputId.as_deref()), ("generateStudio", Some("o1")));
        assert!(setStatus(&conn, "o1", "running", None).unwrap());
        let citations = [newCitation { number: 1, chunkId: 7, sourceTitle: "Alpha".into(), excerpt: "Quantized weights".into() }];
        let result = studioResult {
            title: "Memory budgets",
            contentMarkdown: Some("## Summary\n\n**Q4_K_M** needs 8 GB [1]."),
            contentJson: None,
            citations: &citations,
            sourceIds: &["s1".to_string(), "s2".to_string()],
            modelId: Some("gemma"),
        };
        assert!(saveResult(&conn, "o1", &result, 20).unwrap());
        jobRepository::succeed(&conn, &job.id, 20).unwrap();
        let detail = getDetail(&conn, "o1").unwrap().unwrap();
        assert_eq!(detail.summary.status, "ready");
        assert_eq!(detail.summary.excerpt, "Q4_K_M needs 8 GB.");
        assert_eq!((detail.summary.sourceCount, detail.summary.progress), (2, None));
        assert_eq!(detail.citations[0].charStart, Some(120));
        assert!(!saveResult(&conn, "o1", &result, 21).unwrap(), "ready outputs are immutable");
        assert_eq!(renameOutput(&conn, "o1", "  Budgets ").unwrap().as_deref(), Some("n1"));
        assert_eq!(listOutputs(&conn, "n1").unwrap()[0].title, "Budgets");
    }

    /// Output yang dibatalkan dihapus dan output gagal bisa diulang.
    #[test]
    fn cancelledOutputsAreDeletedAndFailedOnesRetried() {
        let dir = tempfile::tempdir().unwrap();
        let conn = seeded(&dir);
        createOutput(&conn, "o1", "j1", "n1", "report", &report("briefingDoc"), 10).unwrap();
        assert_eq!(deleteOutput(&conn, "o1", 11).unwrap().as_deref(), Some("n1"));
        assert!(jobInput(&conn, "o1").unwrap().is_none());
        assert!(!setStatus(&conn, "o1", "running", None).unwrap());

        createOutput(&conn, "o2", "j2", "n1", "report", &report("briefingDoc"), 12).unwrap();
        jobRepository::claimNext(&conn, 13).unwrap();
        setStatus(&conn, "o2", "failed", Some(("runtimeUnavailable", "LM Studio is not reachable"))).unwrap();
        jobRepository::fail(&conn, "j2", "runtimeUnavailable", "x", 14).unwrap();
        assert_eq!(retryOutput(&conn, "o2").unwrap().as_deref(), Some("n1"));
        let again = getSummary(&conn, "o2").unwrap().unwrap();
        assert_eq!((again.status.as_str(), again.errorKind), ("queued", None));
        assert_eq!(jobRepository::claimNext(&conn, 15).unwrap().unwrap().id, "j2");

        assert_eq!(deleteOutput(&conn, "o2", 16).unwrap().as_deref(), Some("n1"));
        assert_eq!(jobRepository::status(&conn, "j2").unwrap(), None, "the job is deleted with its output");
    }

    /// Sumber terpilih dipisah menjadi yang punya guide dan yang masih summarizing.
    #[test]
    fn selectedSourcesSplitGuidesFromSourcesStillSummarizing() {
        let dir = tempfile::tempdir().unwrap();
        let conn = seeded(&dir);
        let sources = selectedSources(&conn, "n1").unwrap();
        assert_eq!(sources.guides.len(), 1);
        assert_eq!(sources.guides[0].3, ["Q4_K_M", "KV cache"]);
        assert_eq!(sources.withoutGuide, [("s2".to_string(), "Beta".to_string())]);
        assert_eq!(usableSourceCount(&conn, "n1").unwrap(), 2);
    }
}
