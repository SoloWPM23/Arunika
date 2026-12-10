//! Penyimpanan pesan chat, sitasi, riwayat, dan konfigurasi chat per notebook.
use super::dbError;
use super::sourceRepository::touchNotebook;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

/// Panjang maksimum pertanyaan.
pub const maxQuestionLength: usize = 4000;
/// Panjang maksimum prompt peran kustom.
pub const maxCustomPromptLength: usize = 2000;
/// Bahasa output yang didukung.
pub const supportedOutputLanguages: [&str; 2] = ["en", "id"];
const chatStyles: [&str; 3] = ["default", "learningGuide", "custom"];
const responseLengths: [&str; 3] = ["shorter", "default", "longer"];

/// Sitasi pesan beserta lokasi chunk-nya jika sumber masih ada.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct chatCitation {
    pub number: i64,
    pub chunkId: Option<i64>,
    pub sourceId: Option<String>,
    pub sourceTitle: String,
    pub excerpt: String,
    pub charStart: Option<i64>,
    pub charEnd: Option<i64>,
}

/// Pesan chat beserta sitasinya.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct chatMessage {
    pub id: String,
    pub role: String,
    pub content: String,
    pub status: String,
    pub modelId: Option<String>,
    pub durationMs: Option<i64>,
    pub feedback: i64,
    pub suggestedQuestions: Vec<String>,
    pub errorKind: Option<String>,
    pub createdAt: i64,
    pub citations: Vec<chatCitation>,
}

/// Sitasi baru yang disimpan untuk jawaban.
#[derive(Debug, Clone, PartialEq)]
pub struct newCitation {
    pub number: i64,
    pub chunkId: i64,
    pub sourceTitle: String,
    pub excerpt: String,
}

/// Konfigurasi chat notebook: gaya, peran kustom, panjang, dan bahasa output.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct chatConfig {
    pub style: String,
    pub customPrompt: Option<String>,
    pub responseLength: String,
    pub outputLanguage: String,
}

/// Menyimpan pesan baru dan memperbarui waktu ubah notebook.
pub fn insertMessage(
    conn: &Connection,
    id: &str,
    notebookId: &str,
    role: &str,
    content: &str,
    status: &str,
    modelId: Option<&str>,
    now: i64,
) -> Result<(), dbError> {
    conn.execute(
        "INSERT INTO chatMessages (id, notebookId, role, content, status, modelId, createdAt)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![id, notebookId, role, content, status, modelId, now],
    )?;
    touchNotebook(conn, notebookId, now)
}

/// Mengisi isi, status, durasi, dan jenis error jawaban.
pub fn finishMessage(
    conn: &Connection,
    id: &str,
    content: &str,
    status: &str,
    durationMs: i64,
    errorKind: Option<&str>,
) -> Result<(), dbError> {
    conn.execute(
        "UPDATE chatMessages SET content = ?2, status = ?3, durationMs = ?4, errorKind = ?5 WHERE id = ?1",
        params![id, content, status, durationMs, errorKind],
    )?;
    Ok(())
}

/// Menyimpan sitasi jawaban.
pub fn saveCitations(conn: &Connection, messageId: &str, citations: &[newCitation]) -> Result<(), dbError> {
    let mut insert = conn.prepare(
        "INSERT INTO messageCitations (messageId, number, chunkId, sourceTitle, excerpt) VALUES (?1, ?2, ?3, ?4, ?5)",
    )?;
    for citation in citations {
        insert.execute(params![messageId, citation.number, citation.chunkId, citation.sourceTitle, citation.excerpt])?;
    }
    Ok(())
}

/// Menyimpan saran pertanyaan lanjutan sebagai JSON.
pub fn setSuggestedQuestions(conn: &Connection, id: &str, questions: &[String]) -> Result<(), dbError> {
    conn.execute(
        "UPDATE chatMessages SET suggestedQuestions = ?2 WHERE id = ?1",
        params![id, serde_json::to_string(questions).expect("strings always serialize")],
    )?;
    Ok(())
}

/// Mengambil sitasi pesan beserta posisi chunk-nya.
fn citationsOf(conn: &Connection, messageId: &str) -> Result<Vec<chatCitation>, dbError> {
    let mut statement = conn.prepare(
        "SELECT m.number, m.chunkId, c.sourceId, m.sourceTitle, m.excerpt, c.charStart, c.charEnd
         FROM messageCitations m LEFT JOIN chunks c ON c.id = m.chunkId
         WHERE m.messageId = ?1 ORDER BY m.number",
    )?;
    let citations = statement
        .query_map(params![messageId], |row| {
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

/// Kolom pesan yang dibaca readMessage.
const messageColumns: &str =
    "id, role, content, status, modelId, durationMs, feedback, suggestedQuestions, errorKind, createdAt";

/// Membaca satu baris pesan beserta sitasinya.
fn readMessage(conn: &Connection, row: &rusqlite::Row) -> Result<chatMessage, dbError> {
    let id: String = row.get(0)?;
    let suggested: Option<String> = row.get(7)?;
    Ok(chatMessage {
        citations: citationsOf(conn, &id)?,
        id,
        role: row.get(1)?,
        content: row.get(2)?,
        status: row.get(3)?,
        modelId: row.get(4)?,
        durationMs: row.get(5)?,
        feedback: row.get(6)?,
        suggestedQuestions: suggested.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default(),
        errorKind: row.get(8)?,
        createdAt: row.get(9)?,
    })
}

/// Mengambil semua pesan notebook dari yang paling lama.
pub fn listMessages(conn: &Connection, notebookId: &str) -> Result<Vec<chatMessage>, dbError> {
    let mut statement = conn.prepare(&format!(
        "SELECT {messageColumns} FROM chatMessages WHERE notebookId = ?1 ORDER BY createdAt, rowid"
    ))?;
    let mut rows = statement.query(params![notebookId])?;
    let mut messages = Vec::new();
    while let Some(row) = rows.next()? {
        messages.push(readMessage(conn, row)?);
    }
    Ok(messages)
}

/// Mengambil satu pesan.
pub fn getMessage(conn: &Connection, id: &str) -> Result<Option<chatMessage>, dbError> {
    let mut statement = conn.prepare(&format!("SELECT {messageColumns} FROM chatMessages WHERE id = ?1"))?;
    let mut rows = statement.query(params![id])?;
    rows.next()?.map(|row| readMessage(conn, row)).transpose()
}

/// Mengambil pasangan pertanyaan dan jawaban complete sebelum pesan tertentu.
pub fn historyBefore(conn: &Connection, notebookId: &str, beforeId: &str) -> Result<Vec<(String, String)>, dbError> {
    let mut statement = conn.prepare(
        "SELECT role, content, status FROM chatMessages
         WHERE notebookId = ?1 AND rowid < (SELECT rowid FROM chatMessages WHERE id = ?2)
         ORDER BY createdAt, rowid",
    )?;
    let messages = statement
        .query_map(params![notebookId, beforeId], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    let mut history = Vec::new();
    for pair in messages.windows(2) {
        let [(firstRole, question, _), (secondRole, answer, status)] = pair else { continue };
        if firstRole == "user" && secondRole == "assistant" && status == "complete" {
            history.push(("user".to_string(), question.clone()));
            history.push(("assistant".to_string(), answer.clone()));
        }
    }
    Ok(history)
}

/// Mengambil pertanyaan terakhir beserta id jawabannya untuk regenerate.
pub fn lastExchange(conn: &Connection, notebookId: &str) -> Result<Option<(String, String, String)>, dbError> {
    Ok(conn
        .query_row(
            "SELECT u.id, u.content, a.id FROM chatMessages a
             JOIN chatMessages u ON u.notebookId = a.notebookId AND u.role = 'user'
               AND u.rowid = (SELECT max(rowid) FROM chatMessages WHERE notebookId = a.notebookId
                              AND role = 'user' AND rowid < a.rowid)
             WHERE a.notebookId = ?1 AND a.role = 'assistant'
               AND a.rowid = (SELECT max(rowid) FROM chatMessages WHERE notebookId = ?1)",
            params![notebookId],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?)
}

/// Menghapus satu pesan.
pub fn deleteMessage(conn: &Connection, id: &str) -> Result<(), dbError> {
    conn.execute("DELETE FROM chatMessages WHERE id = ?1", params![id])?;
    Ok(())
}

/// Menyimpan feedback -1, 0, atau 1 untuk jawaban.
pub fn setFeedback(conn: &Connection, id: &str, feedback: i64) -> Result<bool, dbError> {
    if !(-1..=1).contains(&feedback) {
        return Err(dbError::invalid(format!("feedback must be -1, 0, or 1, got {feedback}")));
    }
    Ok(conn.execute("UPDATE chatMessages SET feedback = ?2 WHERE id = ?1 AND role = 'assistant'", params![id, feedback])? == 1)
}

/// Menghapus seluruh pesan notebook.
pub fn clearHistory(conn: &Connection, notebookId: &str, now: i64) -> Result<(), dbError> {
    conn.execute("DELETE FROM chatMessages WHERE notebookId = ?1", params![notebookId])?;
    touchNotebook(conn, notebookId, now)
}

/// Menandai jawaban yang masih streaming sebagai gagal karena terputus.
pub fn failInterruptedAnswers(conn: &Connection) -> Result<usize, dbError> {
    Ok(conn.execute("UPDATE chatMessages SET status = 'failed', errorKind = 'interrupted' WHERE status = 'streaming'", [])?)
}

/// Membaca konfigurasi chat notebook.
pub fn getChatConfig(conn: &Connection, notebookId: &str) -> Result<Option<chatConfig>, dbError> {
    Ok(conn
        .query_row(
            "SELECT chatStyle, chatCustomPrompt, chatResponseLength, outputLanguage FROM notebooks WHERE id = ?1",
            params![notebookId],
            |row| Ok(chatConfig { style: row.get(0)?, customPrompt: row.get(1)?, responseLength: row.get(2)?, outputLanguage: row.get(3)? }),
        )
        .optional()?)
}

/// Memvalidasi lalu menyimpan konfigurasi chat; peran hanya disimpan untuk gaya custom.
pub fn saveChatConfig(conn: &Connection, notebookId: &str, config: &chatConfig, now: i64) -> Result<chatConfig, dbError> {
    if !chatStyles.contains(&config.style.as_str()) {
        return Err(dbError::invalid(format!("unsupported chat style {}", config.style)));
    }
    if !responseLengths.contains(&config.responseLength.as_str()) {
        return Err(dbError::invalid(format!("unsupported response length {}", config.responseLength)));
    }
    if !supportedOutputLanguages.contains(&config.outputLanguage.as_str()) {
        return Err(dbError::invalid(format!("unsupported output language {}", config.outputLanguage)));
    }
    let customPrompt = match config.style.as_str() {
        "custom" => {
            let text = config.customPrompt.as_deref().unwrap_or_default().trim();
            if text.is_empty() || text.chars().count() > maxCustomPromptLength {
                return Err(dbError::invalid(format!("custom role must be 1 to {maxCustomPromptLength} characters")));
            }
            Some(text.to_string())
        }
        _ => None,
    };
    let saved = chatConfig { customPrompt, ..config.clone() };
    conn.execute(
        "UPDATE notebooks SET chatStyle = ?2, chatCustomPrompt = ?3, chatResponseLength = ?4, outputLanguage = ?5,
                updatedAt = ?6 WHERE id = ?1",
        params![notebookId, saved.style, saved.customPrompt, saved.responseLength, saved.outputLanguage, now],
    )?;
    Ok(saved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{connection::openDatabase, migrations::migrate};

    /// Membuat database dengan notebook, sumber, dan chunk contoh.
    fn seeded(dir: &tempfile::TempDir) -> Connection {
        let mut conn = openDatabase(&dir.path().join("arunika.db")).unwrap();
        migrate(&mut conn, &dir.path().join("backups"), 0).unwrap();
        conn.execute_batch(
            "INSERT INTO notebooks (id, title, createdAt, updatedAt) VALUES ('n1', 'One', 0, 0);
             INSERT INTO sources (id, notebookId, kind, title, storedFileName, byteSize, contentHash, createdAt, updatedAt)
               VALUES ('s1', 'n1', 'pdf', 'Alpha', 's1.pdf', 1, 'h1', 0, 0);
             INSERT INTO chunks (id, sourceId, notebookId, ordinal, text, charStart, charEnd, tokenCount)
               VALUES (7, 's1', 'n1', 0, 'Quantized weights', 120, 137, 3);",
        )
        .unwrap();
        conn
    }

    /// Jawaban tersimpan dengan sitasi dan saran pertanyaan.
    #[test]
    fn storesAnAnswerWithCitationsAndSuggestions() {
        let dir = tempfile::tempdir().unwrap();
        let conn = seeded(&dir);
        insertMessage(&conn, "u1", "n1", "user", "How much?", "complete", None, 10).unwrap();
        insertMessage(&conn, "a1", "n1", "assistant", "", "streaming", Some("gemma"), 10).unwrap();
        finishMessage(&conn, "a1", "About 8 GB [1].", "complete", 6200, None).unwrap();
        saveCitations(&conn, "a1", &[newCitation { number: 1, chunkId: 7, sourceTitle: "Alpha".into(), excerpt: "Quantized weights".into() }]).unwrap();
        setSuggestedQuestions(&conn, "a1", &["Why?".into(), "How?".into(), "When?".into()]).unwrap();
        let messages = listMessages(&conn, "n1").unwrap();
        assert_eq!(messages.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["u1", "a1"]);
        let answer = &messages[1];
        assert_eq!((answer.status.as_str(), answer.durationMs, answer.modelId.as_deref()), ("complete", Some(6200), Some("gemma")));
        assert_eq!(answer.suggestedQuestions.len(), 3);
        let citation = &answer.citations[0];
        assert_eq!((citation.sourceId.as_deref(), citation.charStart, citation.charEnd), (Some("s1"), Some(120), Some(137)));
        let updatedAt: i64 = conn.query_row("SELECT updatedAt FROM notebooks WHERE id = 'n1'", [], |r| r.get(0)).unwrap();
        assert_eq!(updatedAt, 10);
    }

    /// Riwayat melewati jawaban yang tidak selesai dan regenerate menemukan pertukaran terakhir.
    #[test]
    fn historySkipsUnfinishedAnswersAndRegenerateFindsTheLastExchange() {
        let dir = tempfile::tempdir().unwrap();
        let conn = seeded(&dir);
        insertMessage(&conn, "u1", "n1", "user", "First?", "complete", None, 1).unwrap();
        insertMessage(&conn, "a1", "n1", "assistant", "One [1].", "complete", None, 1).unwrap();
        insertMessage(&conn, "u2", "n1", "user", "Second?", "complete", None, 2).unwrap();
        insertMessage(&conn, "a2", "n1", "assistant", "", "failed", None, 2).unwrap();
        insertMessage(&conn, "u3", "n1", "user", "Third?", "complete", None, 3).unwrap();
        insertMessage(&conn, "a3", "n1", "assistant", "", "streaming", None, 3).unwrap();
        let history = historyBefore(&conn, "n1", "u3").unwrap();
        assert_eq!(history.iter().map(|(_, c)| c.as_str()).collect::<Vec<_>>(), ["First?", "One [1]."]);
        assert_eq!(lastExchange(&conn, "n1").unwrap(), Some(("u3".into(), "Third?".into(), "a3".into())));
        assert_eq!(failInterruptedAnswers(&conn).unwrap(), 1);
        assert_eq!(getMessage(&conn, "a3").unwrap().unwrap().status, "failed");
    }

    /// Sumber yang dihapus tetap menyisakan teks sitasi.
    #[test]
    fn deletedSourceKeepsTheCitationText() {
        let dir = tempfile::tempdir().unwrap();
        let conn = seeded(&dir);
        insertMessage(&conn, "a1", "n1", "assistant", "A [1].", "complete", None, 1).unwrap();
        saveCitations(&conn, "a1", &[newCitation { number: 1, chunkId: 7, sourceTitle: "Alpha".into(), excerpt: "Quantized weights".into() }]).unwrap();
        conn.execute("DELETE FROM sources WHERE id = 's1'", []).unwrap();
        let citation = &getMessage(&conn, "a1").unwrap().unwrap().citations[0];
        assert_eq!((citation.chunkId, citation.sourceId.as_deref(), citation.excerpt.as_str()), (None, None, "Quantized weights"));
    }

    /// Feedback, hapus riwayat, dan konfigurasi divalidasi.
    #[test]
    fn feedbackClearAndConfigAreValidated() {
        let dir = tempfile::tempdir().unwrap();
        let conn = seeded(&dir);
        insertMessage(&conn, "a1", "n1", "assistant", "A.", "complete", None, 1).unwrap();
        assert!(setFeedback(&conn, "a1", -1).unwrap());
        assert!(setFeedback(&conn, "a1", 2).is_err());
        let config = chatConfig { style: "custom".into(), customPrompt: Some("  Act as a supervisor ".into()), responseLength: "longer".into(), outputLanguage: "id".into() };
        assert_eq!(saveChatConfig(&conn, "n1", &config, 5).unwrap().customPrompt.as_deref(), Some("Act as a supervisor"));
        assert_eq!(getChatConfig(&conn, "n1").unwrap().unwrap().outputLanguage, "id");
        let plain = chatConfig { style: "default".into(), ..config.clone() };
        assert_eq!(saveChatConfig(&conn, "n1", &plain, 6).unwrap().customPrompt, None);
        assert!(saveChatConfig(&conn, "n1", &chatConfig { outputLanguage: "fr".into(), ..config.clone() }, 7).is_err());
        assert!(saveChatConfig(&conn, "n1", &chatConfig { customPrompt: Some(" ".into()), ..config }, 7).is_err());
        clearHistory(&conn, "n1", 8).unwrap();
        assert!(listMessages(&conn, "n1").unwrap().is_empty());
    }
}
