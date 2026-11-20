//! Notebook untuk Home (NBK-01 sampai NBK-03).

use super::dbError;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

pub const maxTitleLength: usize = 200;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct notebookSummary {
    pub id: String,
    pub title: String,
    pub isPinned: bool,
    pub sourceCount: i64,
    pub createdAt: i64,
    pub updatedAt: i64,
    pub lastOpenedAt: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum notebookSort {
    recent,
    title,
    pinned,
}

const summaryColumns: &str = "n.id, n.title, n.isPinned, \
     (SELECT count(*) FROM sources s WHERE s.notebookId = n.id), \
     n.createdAt, n.updatedAt, n.lastOpenedAt";

fn readSummary(row: &Row<'_>) -> rusqlite::Result<notebookSummary> {
    Ok(notebookSummary {
        id: row.get(0)?,
        title: row.get(1)?,
        isPinned: row.get::<_, i64>(2)? == 1,
        sourceCount: row.get(3)?,
        createdAt: row.get(4)?,
        updatedAt: row.get(5)?,
        lastOpenedAt: row.get(6)?,
    })
}

pub fn validTitle(title: &str) -> Result<String, dbError> {
    let trimmed = title.trim();
    let length = trimmed.chars().count();
    if length == 0 || length > maxTitleLength {
        return Err(dbError::invalid(format!(
            "notebook title must be 1 to {maxTitleLength} characters"
        )));
    }
    Ok(trimmed.to_string())
}

fn escapeLike(text: &str) -> String {
    text.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

pub fn createNotebook(
    conn: &Connection,
    id: &str,
    title: &str,
    now: i64,
) -> Result<notebookSummary, dbError> {
    let title = validTitle(title)?;
    conn.execute(
        "INSERT INTO notebooks (id, title, createdAt, updatedAt) VALUES (?1, ?2, ?3, ?3)",
        params![id, title, now],
    )?;
    getNotebook(conn, id)?.ok_or_else(|| dbError::invalid("notebook was not created".into()))
}

pub fn getNotebook(conn: &Connection, id: &str) -> Result<Option<notebookSummary>, dbError> {
    Ok(conn
        .query_row(
            &format!("SELECT {summaryColumns} FROM notebooks n WHERE n.id = ?1"),
            params![id],
            readSummary,
        )
        .optional()?)
}

/// Recent: notebook tersemat lebih dulu, lalu waktu dibuka terakhir (Schema.md bagian 5).
/// Title: urut judul tanpa membedakan huruf besar dan kecil.
/// Pinned: hanya notebook tersemat, urut waktu dibuka terakhir.
pub fn listNotebooks(
    conn: &Connection,
    search: &str,
    sort: notebookSort,
) -> Result<Vec<notebookSummary>, dbError> {
    let (filter, order) = match sort {
        notebookSort::recent => ("", "n.isPinned DESC, coalesce(n.lastOpenedAt, n.createdAt) DESC"),
        notebookSort::title => ("", "n.title COLLATE NOCASE ASC, n.createdAt DESC"),
        notebookSort::pinned => {
            ("AND n.isPinned = 1", "coalesce(n.lastOpenedAt, n.createdAt) DESC")
        }
    };
    let sql = format!(
        "SELECT {summaryColumns} FROM notebooks n \
         WHERE n.title LIKE ?1 ESCAPE '\\' {filter} ORDER BY {order}"
    );
    let pattern = format!("%{}%", escapeLike(search.trim()));
    let mut statement = conn.prepare(&sql)?;
    let rows = statement.query_map(params![pattern], readSummary)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn renameNotebook(conn: &Connection, id: &str, title: &str, now: i64) -> Result<bool, dbError> {
    let title = validTitle(title)?;
    let changed = conn.execute(
        "UPDATE notebooks SET title = ?2, updatedAt = ?3 WHERE id = ?1",
        params![id, title, now],
    )?;
    Ok(changed > 0)
}

/// Menyematkan tidak mengubah updatedAt, karena isi notebook tidak berubah.
pub fn setNotebookPinned(conn: &Connection, id: &str, pinned: bool) -> Result<bool, dbError> {
    let changed = conn.execute(
        "UPDATE notebooks SET isPinned = ?2 WHERE id = ?1",
        params![id, pinned as i64],
    )?;
    Ok(changed > 0)
}

pub fn markNotebookOpened(conn: &Connection, id: &str, now: i64) -> Result<bool, dbError> {
    let changed =
        conn.execute("UPDATE notebooks SET lastOpenedAt = ?2 WHERE id = ?1", params![id, now])?;
    Ok(changed > 0)
}

pub fn totalSourceCount(conn: &Connection) -> Result<i64, dbError> {
    Ok(conn.query_row("SELECT count(*) FROM sources", [], |row| row.get(0))?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{connection::openDatabase, migrations::migrate};

    fn migrated(dir: &tempfile::TempDir) -> Connection {
        let mut conn = openDatabase(&dir.path().join("arunika.db")).unwrap();
        migrate(&mut conn, &dir.path().join("backups"), 0).unwrap();
        conn
    }

    fn ids(list: &[notebookSummary]) -> Vec<&str> {
        list.iter().map(|n| n.id.as_str()).collect()
    }

    #[test]
    fn createTrimsTitleAndRejectsInvalidTitles() {
        let dir = tempfile::tempdir().unwrap();
        let conn = migrated(&dir);
        let created = createNotebook(&conn, "n1", "  Thesis notes  ", 10).unwrap();
        assert_eq!(created.title, "Thesis notes");
        assert_eq!((created.createdAt, created.updatedAt, created.lastOpenedAt), (10, 10, None));
        assert_eq!(created.sourceCount, 0);
        assert!(!created.isPinned);
        assert!(matches!(createNotebook(&conn, "n2", "   ", 10), Err(dbError::invalid(_))));
        let tooLong = "a".repeat(maxTitleLength + 1);
        assert!(matches!(createNotebook(&conn, "n3", &tooLong, 10), Err(dbError::invalid(_))));
        assert!(createNotebook(&conn, "n4", &"é".repeat(maxTitleLength), 10).is_ok());
    }

    #[test]
    fn sortsAndFilters() {
        let dir = tempfile::tempdir().unwrap();
        let conn = migrated(&dir);
        createNotebook(&conn, "a", "beta", 1).unwrap();
        createNotebook(&conn, "b", "Alpha", 2).unwrap();
        createNotebook(&conn, "c", "gamma", 3).unwrap();
        markNotebookOpened(&conn, "a", 50).unwrap();
        setNotebookPinned(&conn, "c", true).unwrap();

        assert_eq!(ids(&listNotebooks(&conn, "", notebookSort::recent).unwrap()), ["c", "a", "b"]);
        assert_eq!(ids(&listNotebooks(&conn, "", notebookSort::title).unwrap()), ["b", "a", "c"]);
        assert_eq!(ids(&listNotebooks(&conn, "", notebookSort::pinned).unwrap()), ["c"]);
        assert_eq!(ids(&listNotebooks(&conn, " ALP ", notebookSort::recent).unwrap()), ["b"]);
    }

    #[test]
    fn searchTreatsWildcardsLiterally() {
        let dir = tempfile::tempdir().unwrap();
        let conn = migrated(&dir);
        createNotebook(&conn, "a", "100% done", 1).unwrap();
        createNotebook(&conn, "b", "1000 items", 2).unwrap();
        createNotebook(&conn, "c", "snake_case", 3).unwrap();
        createNotebook(&conn, "d", "snakeXcase", 4).unwrap();
        assert_eq!(ids(&listNotebooks(&conn, "100%", notebookSort::title).unwrap()), ["a"]);
        assert_eq!(ids(&listNotebooks(&conn, "e_c", notebookSort::title).unwrap()), ["c"]);
        assert_eq!(ids(&listNotebooks(&conn, "\\", notebookSort::title).unwrap()), Vec::<&str>::new());
    }

    #[test]
    fn renamePinAndOpenUpdateTheRightColumns() {
        let dir = tempfile::tempdir().unwrap();
        let conn = migrated(&dir);
        createNotebook(&conn, "a", "Draft", 1).unwrap();
        assert!(renameNotebook(&conn, "a", "Final", 5).unwrap());
        assert!(setNotebookPinned(&conn, "a", true).unwrap());
        assert!(markNotebookOpened(&conn, "a", 9).unwrap());
        let notebook = getNotebook(&conn, "a").unwrap().unwrap();
        assert_eq!(notebook.title, "Final");
        assert!(notebook.isPinned);
        assert_eq!((notebook.updatedAt, notebook.lastOpenedAt), (5, Some(9)));
        assert!(!renameNotebook(&conn, "missing", "x", 5).unwrap());
        assert!(!setNotebookPinned(&conn, "missing", true).unwrap());
        assert!(matches!(renameNotebook(&conn, "a", "", 5), Err(dbError::invalid(_))));
    }

    #[test]
    fn countsSources() {
        let dir = tempfile::tempdir().unwrap();
        let conn = migrated(&dir);
        createNotebook(&conn, "a", "One", 1).unwrap();
        conn.execute_batch(
            "INSERT INTO sources (id, notebookId, kind, title, storedFileName, byteSize,
                                  contentHash, createdAt, updatedAt)
             VALUES ('s1', 'a', 'txt', 'S', 's1.txt', 1, 'h', 0, 0),
                    ('s2', 'a', 'txt', 'T', 's2.txt', 1, 'h2', 0, 0);",
        )
        .unwrap();
        assert_eq!(getNotebook(&conn, "a").unwrap().unwrap().sourceCount, 2);
        assert_eq!(totalSourceCount(&conn).unwrap(), 2);
    }
}
