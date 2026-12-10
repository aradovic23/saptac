use crate::paths::AppPaths;
use rusqlite::Connection;
use tauri::AppHandle;

pub fn connect(app: &AppHandle) -> Result<Connection, String> {
    let paths = AppPaths::new(app)?;
    let conn = Connection::open(&paths.db_path)
        .map_err(|err| format!("Could not open database {}: {err}", paths.db_path.display()))?;
    migrate(&conn)?;
    Ok(conn)
}

fn migrate(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS jobs (
          id INTEGER PRIMARY KEY AUTOINCREMENT,
          input_path TEXT NOT NULL,
          output_path TEXT,
          intermediate_srt_path TEXT,
          model TEXT NOT NULL,
          language_code TEXT NOT NULL,
          language_label TEXT NOT NULL,
          script TEXT NOT NULL,
          segment_count INTEGER,
          max_words_per_caption INTEGER NOT NULL,
          status TEXT NOT NULL,
          error_message TEXT,
          started_at TEXT,
          finished_at TEXT,
          created_at TEXT NOT NULL,
          updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS job_transcripts (
          job_id INTEGER PRIMARY KEY REFERENCES jobs(id),
          transcript TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS engine_state (
          id INTEGER PRIMARY KEY CHECK (id = 1),
          uv_path TEXT,
          whisper_path TEXT,
          installed_version TEXT,
          install_status TEXT NOT NULL,
          last_checked_at TEXT,
          error_message TEXT,
          updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS model_state (
          id INTEGER PRIMARY KEY AUTOINCREMENT,
          model_key TEXT NOT NULL UNIQUE,
          model_path TEXT NOT NULL,
          model_type TEXT NOT NULL,
          status TEXT NOT NULL,
          downloaded_at TEXT,
          error_message TEXT,
          updated_at TEXT NOT NULL
        );
        ",
    )
    .map_err(|err| format!("Could not migrate database: {err}"))?;

    conn.execute("ALTER TABLE jobs ADD COLUMN segment_count INTEGER", [])
        .ok();

    Ok(())
}
