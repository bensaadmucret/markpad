mod db;
mod notebooks;
mod notes;
mod sync;

use db::Db;
use rusqlite::Connection;
use std::sync::Mutex;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            use tauri::Manager;
            let dir = app
                .path()
                .app_data_dir()
                .expect("no app data dir");
            std::fs::create_dir_all(&dir).ok();
            let conn = Connection::open(dir.join("inkdrop-clone.db")).expect("failed to open db");
            db::init_schema(&conn);
            app.manage(Db(Mutex::new(conn)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            notebooks::list_notebooks,
            notebooks::create_notebook,
            notebooks::rename_notebook,
            notebooks::delete_notebook,
            notes::list_notes,
            notes::create_note,
            notes::update_note,
            notes::move_note,
            notes::set_note_deleted,
            notes::purge_note,
            notes::set_note_status,
            notes::count_by_status,
            notes::search_notes,
            notes::count_all_notes,
            notes::count_inbox_notes,
            notes::list_tags,
            sync::get_sync_state,
            sync::auth,
            sync::logout,
            sync::sync_now,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
