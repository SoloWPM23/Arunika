//! Progres Flashcards (tanda hafal per kartu) dan percobaan Quiz beserta jawabannya.
use super::dbError;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::Value;

/// Tanda hafal satu kartu.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct flashcardState {
    pub cardIndex: i64,
    pub status: String,
}

/// Jawaban satu soal dalam percobaan.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct quizAnswer {
    pub questionIndex: i64,
    pub selectedIndex: i64,
    pub isCorrect: bool,
}

/// Satu percobaan Quiz beserta jawaban dan skornya.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct quizAttempt {
    pub id: String,
    pub startedAt: i64,
    pub completedAt: Option<i64>,
    pub score: i64,
    pub answers: Vec<quizAnswer>,
}

/// Membaca daftar item output yang sudah jadi; gagal jika output tidak ada, belum jadi, atau tipenya lain.
fn readyItems(conn: &Connection, outputId: &str, kind: &str) -> Result<Vec<Value>, dbError> {
    let content: Option<String> = conn
        .query_row(
            "SELECT contentJson FROM studioOutputs WHERE id = ?1 AND type = ?2 AND status = 'ready'",
            params![outputId, kind],
            |row| row.get(0),
        )
        .optional()?
        .flatten();
    let list = if kind == "flashcards" { "cards" } else { "questions" };
    content
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|json| json.get(list).and_then(Value::as_array).cloned())
        .ok_or_else(|| dbError::invalid(format!("{kind} output {outputId} is not available")))
}

/// Memeriksa indeks item berada di dalam daftar.
fn checkIndex(index: i64, items: &[Value]) -> Result<usize, dbError> {
    usize::try_from(index).ok().filter(|index| *index < items.len()).ok_or_else(|| dbError::invalid(format!("item {index} does not exist")))
}

/// Mengambil tanda hafal semua kartu yang sudah dinilai.
pub fn flashcardStates(conn: &Connection, outputId: &str) -> Result<Vec<flashcardState>, dbError> {
    let mut statement = conn.prepare("SELECT cardIndex, status FROM flashcardStates WHERE studioOutputId = ?1 ORDER BY cardIndex")?;
    let states = statement
        .query_map(params![outputId], |row| Ok(flashcardState { cardIndex: row.get(0)?, status: row.get(1)? }))?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(states)
}

/// Menandai kartu known atau unknown, atau menghapus tandanya jika status kosong.
pub fn setFlashcardState(conn: &Connection, outputId: &str, cardIndex: i64, status: Option<&str>, now: i64) -> Result<(), dbError> {
    checkIndex(cardIndex, &readyItems(conn, outputId, "flashcards")?)?;
    match status {
        Some(status @ ("known" | "unknown")) => conn.execute(
            "INSERT INTO flashcardStates (studioOutputId, cardIndex, status, updatedAt) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (studioOutputId, cardIndex) DO UPDATE SET status = excluded.status, updatedAt = excluded.updatedAt",
            params![outputId, cardIndex, status, now],
        )?,
        Some(other) => return Err(dbError::invalid(format!("unsupported card status {other}"))),
        None => conn.execute("DELETE FROM flashcardStates WHERE studioOutputId = ?1 AND cardIndex = ?2", params![outputId, cardIndex])?,
    };
    Ok(())
}

/// Menghapus semua tanda hafal output.
pub fn resetFlashcards(conn: &Connection, outputId: &str) -> Result<(), dbError> {
    conn.execute("DELETE FROM flashcardStates WHERE studioOutputId = ?1", params![outputId])?;
    Ok(())
}

/// Mengambil percobaan Quiz, yang terbaru di atas, beserta jawaban dan skornya.
pub fn quizAttempts(conn: &Connection, outputId: &str) -> Result<Vec<quizAttempt>, dbError> {
    let mut attempts = conn.prepare("SELECT id, startedAt, completedAt FROM quizAttempts WHERE studioOutputId = ?1 ORDER BY startedAt DESC, rowid DESC")?;
    let mut answers = conn.prepare("SELECT questionIndex, selectedIndex, isCorrect FROM quizAnswers WHERE attemptId = ?1 ORDER BY questionIndex")?;
    let rows = attempts
        .query_map(params![outputId], |row| Ok((row.get::<_, String>(0)?, row.get(1)?, row.get(2)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    let mut result = Vec::new();
    for (id, startedAt, completedAt) in rows {
        let given = answers
            .query_map(params![id], |row| Ok(quizAnswer { questionIndex: row.get(0)?, selectedIndex: row.get(1)?, isCorrect: row.get(2)? }))?
            .collect::<Result<Vec<_>, _>>()?;
        let score = given.iter().filter(|answer| answer.isCorrect).count() as i64;
        result.push(quizAttempt { id, startedAt, completedAt, score, answers: given });
    }
    Ok(result)
}

/// Membuat percobaan Quiz baru, kecuali percobaan terbaru belum selesai.
pub fn startQuizAttempt(conn: &Connection, outputId: &str, attemptId: &str, now: i64) -> Result<(), dbError> {
    readyItems(conn, outputId, "quiz")?;
    let latestOpen: Option<bool> = conn
        .query_row(
            "SELECT completedAt IS NULL FROM quizAttempts WHERE studioOutputId = ?1 ORDER BY startedAt DESC, rowid DESC LIMIT 1",
            params![outputId],
            |row| row.get(0),
        )
        .optional()?;
    if latestOpen == Some(true) {
        return Ok(());
    }
    conn.execute("INSERT INTO quizAttempts (id, studioOutputId, startedAt) VALUES (?1, ?2, ?3)", params![attemptId, outputId, now])?;
    Ok(())
}

/// Menyimpan jawaban pertama satu soal dan menandai percobaan selesai saat semua soal terjawab.
pub fn answerQuiz(conn: &Connection, attemptId: &str, questionIndex: i64, selectedIndex: i64, now: i64) -> Result<(), dbError> {
    let (outputId, completedAt): (String, Option<i64>) = conn
        .query_row("SELECT studioOutputId, completedAt FROM quizAttempts WHERE id = ?1", params![attemptId], |row| Ok((row.get(0)?, row.get(1)?)))
        .optional()?
        .ok_or_else(|| dbError::invalid(format!("quiz attempt {attemptId} does not exist")))?;
    if completedAt.is_some() {
        return Err(dbError::invalid("this quiz attempt is already finished".into()));
    }
    let questions = readyItems(conn, &outputId, "quiz")?;
    let question = &questions[checkIndex(questionIndex, &questions)?];
    if !(0..4).contains(&selectedIndex) {
        return Err(dbError::invalid(format!("option {selectedIndex} does not exist")));
    }
    let isCorrect = question.get("correctIndex").and_then(Value::as_i64) == Some(selectedIndex);
    conn.execute(
        "INSERT OR IGNORE INTO quizAnswers (attemptId, questionIndex, selectedIndex, isCorrect, answeredAt) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![attemptId, questionIndex, selectedIndex, isCorrect, now],
    )?;
    conn.execute(
        "UPDATE quizAttempts SET completedAt = ?2 WHERE id = ?1 AND (SELECT count(*) FROM quizAnswers WHERE attemptId = ?1) = ?3",
        params![attemptId, now, questions.len() as i64],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{connection::openDatabase, migrations::migrate};

    /// Membuat database dengan satu output Flashcards dan satu output Quiz dua soal.
    fn seeded(dir: &tempfile::TempDir) -> Connection {
        let mut conn = openDatabase(&dir.path().join("arunika.db")).unwrap();
        migrate(&mut conn, &dir.path().join("backups"), 0).unwrap();
        conn.execute_batch(
            r#"INSERT INTO notebooks (id, title, createdAt, updatedAt) VALUES ('n1', 'One', 0, 0);
               INSERT INTO studioOutputs (id, notebookId, type, title, status, options, contentJson, outputLanguage, createdAt) VALUES
                 ('f1', 'n1', 'flashcards', 'Cards', 'ready', '{}', '{"cards":[{"question":"Q","answer":"A","citations":[]},{"question":"Q2","answer":"A2","citations":[]}]}', 'en', 1),
                 ('q1', 'n1', 'quiz', 'Quiz', 'ready', '{}', '{"questions":[{"prompt":"P","options":["a","b","c","d"],"correctIndex":2,"explanation":"E","citations":[]},{"prompt":"P2","options":["a","b","c","d"],"correctIndex":0,"explanation":"E","citations":[]}]}', 'en', 1),
                 ('q2', 'n1', 'quiz', '', 'running', '{}', NULL, 'en', 1);"#,
        )
        .unwrap();
        conn
    }

    /// Tanda hafal disimpan, diganti, dihapus, dan direset; indeks di luar daftar ditolak.
    #[test]
    fn flashcardMarksAreSavedChangedAndReset() {
        let dir = tempfile::tempdir().unwrap();
        let conn = seeded(&dir);
        setFlashcardState(&conn, "f1", 0, Some("known"), 5).unwrap();
        setFlashcardState(&conn, "f1", 1, Some("unknown"), 5).unwrap();
        setFlashcardState(&conn, "f1", 1, Some("known"), 6).unwrap();
        assert_eq!(flashcardStates(&conn, "f1").unwrap().iter().map(|s| s.status.as_str()).collect::<Vec<_>>(), ["known", "known"]);
        setFlashcardState(&conn, "f1", 0, None, 7).unwrap();
        assert_eq!(flashcardStates(&conn, "f1").unwrap().len(), 1);
        assert!(setFlashcardState(&conn, "f1", 2, Some("known"), 8).is_err());
        assert!(setFlashcardState(&conn, "f1", 0, Some("maybe"), 8).is_err());
        assert!(setFlashcardState(&conn, "q1", 0, Some("known"), 8).is_err(), "quiz outputs have no cards");
        resetFlashcards(&conn, "f1").unwrap();
        assert!(flashcardStates(&conn, "f1").unwrap().is_empty());
    }

    /// Jawaban dinilai dari isi soal, percobaan selesai setelah soal terakhir, dan percobaan baru dimulai dari nol.
    #[test]
    fn quizAttemptsScoreAnswersAndFinish() {
        let dir = tempfile::tempdir().unwrap();
        let conn = seeded(&dir);
        assert!(startQuizAttempt(&conn, "q2", "x", 1).is_err(), "unfinished outputs cannot be taken");
        startQuizAttempt(&conn, "q1", "a1", 10).unwrap();
        startQuizAttempt(&conn, "q1", "extra", 10).unwrap();
        assert_eq!(quizAttempts(&conn, "q1").unwrap().len(), 1, "the latest unfinished attempt is reused");
        answerQuiz(&conn, "a1", 0, 2, 11).unwrap();
        answerQuiz(&conn, "a1", 0, 1, 12).unwrap();
        assert_eq!(quizAttempts(&conn, "q1").unwrap()[0].answers[0].selectedIndex, 2, "the first answer is kept");
        assert!(answerQuiz(&conn, "a1", 1, 4, 12).is_err());
        assert_eq!(quizAttempts(&conn, "q1").unwrap()[0].completedAt, None);
        answerQuiz(&conn, "a1", 1, 3, 13).unwrap();
        let first = &quizAttempts(&conn, "q1").unwrap()[0];
        assert_eq!((first.score, first.completedAt, first.answers.len()), (1, Some(13), 2));
        assert!(answerQuiz(&conn, "a1", 1, 0, 14).is_err(), "finished attempts are closed");
        conn.execute("INSERT INTO quizAttempts (id, studioOutputId, startedAt) VALUES ('stale', 'q1', 5)", []).unwrap();
        startQuizAttempt(&conn, "q1", "a2", 20).unwrap();
        let attempts = quizAttempts(&conn, "q1").unwrap();
        assert_eq!((attempts[0].id.as_str(), attempts[0].score, attempts.len()), ("a2", 0, 3), "an older unfinished attempt does not block a retake");
    }
}
