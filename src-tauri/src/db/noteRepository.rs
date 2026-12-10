//! Penyimpanan catatan manual dan saved response beserta sitasinya.
use super::chatRepository::chatCitation;
use super::dbError;
use super::sourceRepository::touchNotebook;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

/// Panjang maksimum judul catatan.
pub const maxNoteTitleLength: usize = 200;
/// Panjang maksimum isi catatan.
pub const maxNoteLength: usize = 100_000;
/// Panjang maksimum judul saved response yang diambil dari pertanyaan.
const savedTitleLength: usize = 80;

/// Catatan beserta sitasinya.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct note {
    pub id: String,
    pub notebookId: String,
    pub kind: String,
    pub title: String,
    pub contentMarkdown: String,
    pub originMessageId: Option<String>,
    pub createdAt: i64,
    pub updatedAt: i64,
    pub citations: Vec<chatCitation>,
}

/// Memangkas judul catatan dan memvalidasi panjangnya.
fn validTitle(title: &str) -> Result<String, dbError> {
    let trimmed = title.trim();
    if trimmed.is_empty() || trimmed.chars().count() > maxNoteTitleLength {
        return Err(dbError::invalid(format!("note title must be 1 to {maxNoteTitleLength} characters")));
    }
    Ok(trimmed.to_string())
}

/// Memvalidasi panjang isi catatan.
fn validContent(content: &str) -> Result<(), dbError> {
    if content.chars().count() > maxNoteLength {
        return Err(dbError::invalid(format!("note must be at most {maxNoteLength} characters")));
    }
    Ok(())
}

/// Mengambil sitasi catatan beserta posisi chunk-nya.
fn citationsOf(conn: &Connection, noteId: &str) -> Result<Vec<chatCitation>, dbError> {
    let mut statement = conn.prepare(
        "SELECT n.number, n.chunkId, c.sourceId, n.sourceTitle, n.excerpt, c.charStart, c.charEnd
         FROM noteCitations n LEFT JOIN chunks c ON c.id = n.chunkId
         WHERE n.noteId = ?1 ORDER BY n.number",
    )?;
    let citations = statement
        .query_map(params![noteId], |row| {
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

/// Kolom catatan yang dibaca readNote.
const noteColumns: &str = "id, notebookId, kind, title, contentMarkdown, originMessageId, createdAt, updatedAt";

/// Membaca satu baris catatan beserta sitasinya.
fn readNote(conn: &Connection, row: &rusqlite::Row) -> Result<note, dbError> {
    let id: String = row.get(0)?;
    Ok(note {
        citations: citationsOf(conn, &id)?,
        id,
        notebookId: row.get(1)?,
        kind: row.get(2)?,
        title: row.get(3)?,
        contentMarkdown: row.get(4)?,
        originMessageId: row.get(5)?,
        createdAt: row.get(6)?,
        updatedAt: row.get(7)?,
    })
}

/// Mengambil catatan notebook, yang terakhir diubah di atas.
pub fn listNotes(conn: &Connection, notebookId: &str) -> Result<Vec<note>, dbError> {
    let mut statement = conn.prepare(&format!(
        "SELECT {noteColumns} FROM notes WHERE notebookId = ?1 ORDER BY updatedAt DESC, rowid DESC"
    ))?;
    let mut rows = statement.query(params![notebookId])?;
    let mut notes = Vec::new();
    while let Some(row) = rows.next()? {
        notes.push(readNote(conn, row)?);
    }
    Ok(notes)
}

/// Mengambil satu catatan.
pub fn getNote(conn: &Connection, id: &str) -> Result<Option<note>, dbError> {
    let mut statement = conn.prepare(&format!("SELECT {noteColumns} FROM notes WHERE id = ?1"))?;
    let mut rows = statement.query(params![id])?;
    rows.next()?.map(|row| readNote(conn, row)).transpose()
}

/// Membuat catatan manual.
pub fn createNote(conn: &Connection, id: &str, notebookId: &str, title: &str, content: &str, now: i64) -> Result<note, dbError> {
    let title = validTitle(title)?;
    validContent(content)?;
    conn.execute(
        "INSERT INTO notes (id, notebookId, kind, title, contentMarkdown, createdAt, updatedAt)
         VALUES (?1, ?2, 'manual', ?3, ?4, ?5, ?5)",
        params![id, notebookId, title, content, now],
    )?;
    touchNotebook(conn, notebookId, now)?;
    getNote(conn, id)?.ok_or_else(|| dbError::invalid("note was not saved".into()))
}

/// Mengubah catatan manual; saved response ditolak.
pub fn updateNote(conn: &Connection, id: &str, title: &str, content: &str, now: i64) -> Result<note, dbError> {
    let title = validTitle(title)?;
    validContent(content)?;
    let notebookId: String = conn
        .query_row("SELECT notebookId FROM notes WHERE id = ?1 AND kind = 'manual'", params![id], |row| row.get(0))
        .optional()?
        .ok_or_else(|| dbError::invalid("only written notes can be edited".into()))?;
    conn.execute(
        "UPDATE notes SET title = ?2, contentMarkdown = ?3, updatedAt = ?4 WHERE id = ?1",
        params![id, title, content, now],
    )?;
    touchNotebook(conn, &notebookId, now)?;
    getNote(conn, id)?.ok_or_else(|| dbError::invalid("note not found".into()))
}

/// Menghapus catatan dan mengembalikan id notebook-nya.
pub fn deleteNote(conn: &Connection, id: &str, now: i64) -> Result<Option<String>, dbError> {
    let notebookId: Option<String> =
        conn.query_row("SELECT notebookId FROM notes WHERE id = ?1", params![id], |row| row.get(0)).optional()?;
    if let Some(notebookId) = &notebookId {
        conn.execute("DELETE FROM notes WHERE id = ?1", params![id])?;
        touchNotebook(conn, notebookId, now)?;
    }
    Ok(notebookId)
}

/// Membuat judul dari pertanyaan, dipotong dengan "..." jika terlalu panjang.
fn savedTitle(question: &str) -> String {
    let flat = question.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= savedTitleLength {
        return flat;
    }
    let cut: String = flat.chars().take(savedTitleLength - 3).collect();
    format!("{}...", cut.trim_end())
}

/// Menyalin jawaban complete beserta sitasinya menjadi catatan, sekali per jawaban.
pub fn saveResponse(conn: &Connection, id: &str, messageId: &str, now: i64) -> Result<note, dbError> {
    let (notebookId, content, status, role): (String, String, String, String) = conn
        .query_row(
            "SELECT notebookId, content, status, role FROM chatMessages WHERE id = ?1",
            params![messageId],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()?
        .ok_or_else(|| dbError::invalid("message not found".into()))?;
    if role != "assistant" || status != "complete" {
        return Err(dbError::invalid("only complete answers can be saved".into()));
    }
    let saved: Option<String> = conn
        .query_row("SELECT id FROM notes WHERE originMessageId = ?1", params![messageId], |row| row.get(0))
        .optional()?;
    if saved.is_some() {
        return Err(dbError::invalid("this answer is already saved".into()));
    }
    let question: Option<String> = conn
        .query_row(
            "SELECT content FROM chatMessages WHERE notebookId = ?1 AND role = 'user'
               AND rowid < (SELECT rowid FROM chatMessages WHERE id = ?2)
             ORDER BY rowid DESC LIMIT 1",
            params![notebookId, messageId],
            |row| row.get(0),
        )
        .optional()?;
    let title = savedTitle(question.as_deref().unwrap_or(&content));
    conn.execute(
        "INSERT INTO notes (id, notebookId, kind, title, contentMarkdown, originMessageId, createdAt, updatedAt)
         VALUES (?1, ?2, 'savedResponse', ?3, ?4, ?5, ?6, ?6)",
        params![id, notebookId, title, content, messageId, now],
    )?;
    conn.execute(
        "INSERT INTO noteCitations (noteId, number, chunkId, sourceTitle, excerpt)
         SELECT ?1, number, chunkId, sourceTitle, excerpt FROM messageCitations WHERE messageId = ?2",
        params![id, messageId],
    )?;
    touchNotebook(conn, &notebookId, now)?;
    getNote(conn, id)?.ok_or_else(|| dbError::invalid("note was not saved".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::chatRepository::{deleteMessage, insertMessage, newCitation, saveCitations};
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

    /// Catatan manual bisa dibuat, diubah, dan dihapus.
    #[test]
    fn writtenNotesCanBeCreatedEditedAndDeleted() {
        let dir = tempfile::tempdir().unwrap();
        let conn = seeded(&dir);
        createNote(&conn, "a", "n1", "  Reading plan ", "- chapter 1", 10).unwrap();
        createNote(&conn, "b", "n1", "Questions", "", 20).unwrap();
        let edited = updateNote(&conn, "a", "Reading plan", "- chapter 1\n- chapter 2", 30).unwrap();
        assert_eq!((edited.title.as_str(), edited.updatedAt, edited.createdAt), ("Reading plan", 30, 10));
        let order: Vec<String> = listNotes(&conn, "n1").unwrap().into_iter().map(|n| n.id).collect();
        assert_eq!(order, ["a", "b"]);
        assert!(createNote(&conn, "c", "n1", "   ", "text", 40).is_err());
        assert!(updateNote(&conn, "a", "Plan", &"x".repeat(maxNoteLength + 1), 40).is_err());
        assert_eq!(deleteNote(&conn, "a", 50).unwrap().as_deref(), Some("n1"));
        assert_eq!(deleteNote(&conn, "a", 50).unwrap(), None);
        let updatedAt: i64 = conn.query_row("SELECT updatedAt FROM notebooks WHERE id = 'n1'", [], |r| r.get(0)).unwrap();
        assert_eq!(updatedAt, 50);
    }

    /// Saved response menyalin sitasi dan tetap ada setelah chat dihapus.
    #[test]
    fn savedResponseCopiesCitationsAndOutlivesTheChat() {
        let dir = tempfile::tempdir().unwrap();
        let conn = seeded(&dir);
        let question = "Which quantization should I use for a 14B model on a laptop with 16 GB of RAM and no GPU?";
        insertMessage(&conn, "u1", "n1", "user", question, "complete", None, 1).unwrap();
        insertMessage(&conn, "a1", "n1", "assistant", "Q4_K_M fits [1].", "complete", Some("gemma"), 2).unwrap();
        saveCitations(&conn, "a1", &[newCitation { number: 1, chunkId: 7, sourceTitle: "Alpha".into(), excerpt: "Quantized weights".into() }])
            .unwrap();
        let saved = saveResponse(&conn, "note1", "a1", 5).unwrap();
        assert_eq!(saved.kind, "savedResponse");
        assert_eq!(saved.title, "Which quantization should I use for a 14B model on a laptop with 16 GB of RAM...");
        assert_eq!(saved.title.chars().count(), 80);
        assert_eq!(saved.citations[0].sourceId.as_deref(), Some("s1"));
        assert!(saveResponse(&conn, "note2", "a1", 6).is_err(), "one note per answer");
        assert!(saveResponse(&conn, "note3", "u1", 6).is_err(), "questions cannot be saved");
        assert!(updateNote(&conn, "note1", "Edited", "text", 7).is_err(), "saved responses are read-only");
        deleteMessage(&conn, "a1").unwrap();
        let kept = getNote(&conn, "note1").unwrap().unwrap();
        assert_eq!((kept.originMessageId, kept.citations.len()), (None, 1));
    }
}
