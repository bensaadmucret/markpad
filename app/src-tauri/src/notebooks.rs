use rusqlite::{params, Connection};
use tauri::State;
use uuid::Uuid;

use crate::db::{now_ms, Db, Notebook};

pub fn list_notebooks_impl(conn: &Connection) -> Vec<Notebook> {
    let mut stmt = conn
        .prepare(
            "SELECT nb.id, nb.name, nb.parent_id, nb.updated_at, nb.deleted,
                    (SELECT COUNT(*) FROM notes n WHERE n.notebook_id = nb.id AND n.deleted = 0)
             FROM notebooks nb WHERE nb.deleted = 0 ORDER BY nb.name",
        )
        .unwrap();
    stmt.query_map([], |r| {
        Ok(Notebook {
            id: r.get(0)?,
            name: r.get(1)?,
            parent_id: r.get(2)?,
            updated_at: r.get(3)?,
            deleted: r.get::<_, i64>(4)? != 0,
            note_count: r.get(5)?,
        })
    })
    .unwrap()
    .filter_map(|r| r.ok())
    .collect()
}

pub fn delete_notebook_impl(conn: &Connection, id: &str) {
    let ts = now_ms();
    conn.execute(
        "UPDATE notebooks SET deleted = 1, updated_at = ?1, dirty = 1 WHERE id = ?2",
        params![ts, id],
    )
    .unwrap();
    // notes of the deleted notebook go back to the inbox
    conn.execute(
        "UPDATE notes SET notebook_id = NULL, updated_at = ?1, dirty = 1 WHERE notebook_id = ?2",
        params![ts, id],
    )
    .unwrap();
    // child notebooks become top-level
    conn.execute(
        "UPDATE notebooks SET parent_id = NULL, updated_at = ?1, dirty = 1 WHERE parent_id = ?2 AND deleted = 0",
        params![ts, id],
    )
    .unwrap();
}

#[tauri::command]
pub fn list_notebooks(db: State<Db>) -> Vec<Notebook> {
    let conn = db.0.lock().unwrap();
    list_notebooks_impl(&conn)
}

#[tauri::command]
pub fn create_notebook(db: State<Db>, name: String, parent_id: Option<String>) -> Notebook {
    let conn = db.0.lock().unwrap();
    let id = Uuid::new_v4().to_string();
    let ts = now_ms();
    conn.execute(
        "INSERT INTO notebooks (id, name, parent_id, updated_at) VALUES (?1, ?2, ?3, ?4)",
        params![id, name, parent_id, ts],
    )
    .unwrap();
    Notebook {
        id,
        name,
        parent_id,
        updated_at: ts,
        deleted: false,
        note_count: 0,
    }
}

#[tauri::command]
pub fn rename_notebook(db: State<Db>, id: String, name: String) {
    let conn = db.0.lock().unwrap();
    conn.execute(
        "UPDATE notebooks SET name = ?1, updated_at = ?2, dirty = 1 WHERE id = ?3",
        params![name, now_ms(), id],
    )
    .unwrap();
}

#[tauri::command]
pub fn delete_notebook(db: State<Db>, id: String) {
    let conn = db.0.lock().unwrap();
    delete_notebook_impl(&conn, &id);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_schema;
    use crate::notes::create_note_impl;

    fn setup() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn);
        conn
    }

    fn insert_nb(conn: &Connection, id: &str, parent: Option<&str>) {
        conn.execute(
            "INSERT INTO notebooks (id, name, parent_id, updated_at) VALUES (?1, ?2, ?3, 0)",
            params![id, id, parent],
        )
        .unwrap();
    }

    #[test]
    fn delete_sends_notes_to_inbox() {
        let conn = setup();
        insert_nb(&conn, "nb1", None);
        let note = create_note_impl(&conn, Some("nb1".into()));
        delete_notebook_impl(&conn, "nb1");

        let nb_id: Option<String> = conn
            .query_row("SELECT notebook_id FROM notes WHERE id = ?1", params![note.id], |r| r.get(0))
            .unwrap();
        assert_eq!(nb_id, None, "la note doit retourner dans l'inbox");

        // and the note must be re-marked dirty for sync
        let dirty: i64 = conn
            .query_row("SELECT dirty FROM notes WHERE id = ?1", params![note.id], |r| r.get(0))
            .unwrap();
        assert_eq!(dirty, 1);
    }

    #[test]
    fn delete_promotes_children_to_toplevel() {
        let conn = setup();
        insert_nb(&conn, "parent", None);
        insert_nb(&conn, "enfant", Some("parent"));
        delete_notebook_impl(&conn, "parent");

        let parent_of_child: Option<String> = conn
            .query_row("SELECT parent_id FROM notebooks WHERE id = 'enfant'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(parent_of_child, None);
    }

    #[test]
    fn list_excludes_deleted_and_counts_notes() {
        let conn = setup();
        insert_nb(&conn, "nb1", None);
        create_note_impl(&conn, Some("nb1".into()));
        create_note_impl(&conn, Some("nb1".into()));
        let list = list_notebooks_impl(&conn);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].note_count, 2);

        delete_notebook_impl(&conn, "nb1");
        assert_eq!(list_notebooks_impl(&conn).len(), 0);
    }
}
