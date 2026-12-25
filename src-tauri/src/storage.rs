use std::fs;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};

/// A year. The engines also start together with Riplet.
pub const WARM_ALWAYS: u32 = 525_600;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub overlay_preview: bool,
    pub compact_overlay: bool,
    pub overlay_shortcut_only: bool,
    /// Edge or corner of the screen, see `dock.rs`.
    pub overlay_dock: String,
    pub shortcut_mode: String,
    pub paste_method: String,
    pub fast_mode: bool,
    pub autostart: bool,
    pub duck_audio: bool,
    /// A short sound when the microphone goes on or off, and for problems.
    pub sounds: bool,
    pub keep_audio: bool,
    pub history_days: u32,
    pub audio_days: u32,
    pub warm_minutes: u32,
    pub translation: String,
    pub voice_edit: bool,
    /// An extra key with the shortcut turns a dictation into a prompt for an AI.
    pub ai_prompt: bool,
    /// A text model only for these prompts. Without one, the text cleanup does them too.
    pub prompt_model_path: Option<String>,
    pub learn_corrections: bool,
    pub app_styles: std::collections::BTreeMap<String, String>,
    /// The language of the interface: `system` or one of `words::CODES`.
    pub app_language: String,
    /// Models on another computer instead of the local ones.
    pub speech_server: crate::remote::Connection,
    pub text_server: crate::remote::Connection,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            overlay_preview: true,
            compact_overlay: false,
            overlay_shortcut_only: false,
            overlay_dock: "bottom".into(),
            shortcut_mode: "hybrid".into(),
            paste_method: "direct".into(),
            // On a phone the cleanup takes far longer than speaking.
            fast_mode: crate::platform::PHONE,
            autostart: false,
            duck_audio: false,
            sounds: true,
            keep_audio: true,
            history_days: 0,
            audio_days: 0,
            // Loading a model takes a phone several seconds.
            warm_minutes: if crate::platform::PHONE { 2 } else { 0 },
            translation: "off".into(),
            voice_edit: false,
            ai_prompt: false,
            prompt_model_path: None,
            learn_corrections: false,
            app_styles: Default::default(),
            app_language: "system".into(),
            speech_server: Default::default(),
            text_server: Default::default(),
        }
    }
}

impl std::ops::Deref for Settings {
    type Target = Preferences;
    fn deref(&self) -> &Preferences {
        &self.preferences
    }
}
impl std::ops::DerefMut for Settings {
    fn deref_mut(&mut self) -> &mut Preferences {
        &mut self.preferences
    }
}

impl Preferences {
    pub fn bar_dock(&self) -> crate::dock::Dock {
        if self.overlay_shortcut_only {
            crate::dock::Dock::Bottom
        } else {
            crate::dock::Dock::parse(&self.overlay_dock).unwrap_or_default()
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if !matches!(self.shortcut_mode.as_str(), "hold" | "toggle" | "hybrid")
            || !matches!(self.paste_method.as_str(), "direct" | "clipboard" | "clipboard_keep")
            || !matches!(self.translation.as_str(), "off" | "en" | "de")
            || crate::dock::Dock::parse(&self.overlay_dock).is_none()
            || !crate::words::supported(&self.app_language)
            || !matches!(self.warm_minutes, 0 | 2 | 5 | 10 | WARM_ALWAYS)
            || [self.history_days, self.audio_days]
                .iter()
                .any(|d| !matches!(d, 0 | 1 | 7 | 30 | 90))
            || self.app_styles.iter().any(|(name, style)| {
                name.is_empty()
                    || name.len() > 512
                    || !matches!(style.as_str(), "chat" | "formal" | "default" | "verbatim")
            })
        {
            return Err("Choose valid dictation settings.".into());
        }
        self.speech_server.validate()?;
        self.text_server.validate()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(flatten)]
    pub preferences: Preferences,
    pub language: String,
    pub microphone: Option<String>,
    pub shortcut: String,
    pub speech_model_path: Option<String>,
    pub text_model_path: Option<String>,
    pub asr_binary: String,
    pub llama_binary: String,
    /// Keep the dictation pill visible while a fullscreen app is in front.
    #[serde(default)]
    pub overlay_over_fullscreen: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            preferences: Preferences::default(),
            language: "auto".into(),
            microphone: None,
            shortcut: "Ctrl+Win".into(),
            speech_model_path: None,
            text_model_path: None,
            asr_binary: "nemo-speech".into(),
            llama_binary: "llama-server".into(),
            overlay_over_fullscreen: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: i64,
    pub created_at: String,
    pub language: String,
    pub raw_transcript: String,
    pub final_text: String,
    pub status: String,
    pub has_audio: bool,
}

#[derive(Serialize)]
pub struct HomeHistory {
    pub entries: Vec<HistoryEntry>,
    // Let the frontend group by the user's local day, including daylight saving changes.
    pub counts: Vec<(String, usize)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DictionaryEntry {
    pub id: i64,
    pub phrase: String,
    pub replacement: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Note {
    pub id: i64,
    /// The first line with text.
    pub title: String,
    pub updated_at: String,
    pub pinned: bool,
}

pub struct Storage {
    models: std::path::PathBuf,
    connection: Mutex<Connection>,
}

fn history_from_row(row: &Row<'_>) -> rusqlite::Result<HistoryEntry> {
    Ok(HistoryEntry {
        id: row.get(0)?,
        created_at: row.get(1)?,
        language: row.get(2)?,
        raw_transcript: row.get(3)?,
        final_text: row.get(4)?,
        status: row.get(5)?,
        has_audio: row.get(6)?,
    })
}

const HISTORY_COLUMNS: &str =
    "id, created_at, language, raw_transcript, final_text, status, audio_file IS NOT NULL";

impl Storage {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            fs::create_dir_all(parent)
                .map_err(|error| format!("Cannot create database directory: {error}"))?;
        }
        let connection = Connection::open(path)
            .map_err(|error| format!("Cannot open local database: {error}"))?;
        connection
            .busy_timeout(Duration::from_secs(5))
            .map_err(|error| error.to_string())?;
        connection
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS settings (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                language TEXT NOT NULL,
                microphone TEXT,
                shortcut TEXT NOT NULL,
                speech_model_path TEXT,
                text_model_path TEXT,
                asr_binary TEXT NOT NULL,
                llama_binary TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS history (
                id INTEGER PRIMARY KEY,
                created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
                language TEXT NOT NULL,
                raw_transcript TEXT NOT NULL,
                final_text TEXT NOT NULL,
                status TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS history_created_at_idx ON history(created_at DESC, id DESC);
            CREATE TABLE IF NOT EXISTS dictionary (
                id INTEGER PRIMARY KEY,
                phrase TEXT NOT NULL COLLATE NOCASE UNIQUE,
                replacement TEXT NOT NULL,
                enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1))
            );
            CREATE TABLE IF NOT EXISTS snippets (
                id INTEGER PRIMARY KEY,
                phrase TEXT NOT NULL COLLATE NOCASE UNIQUE,
                replacement TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS dictation_draft (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                created_at TEXT NOT NULL,
                language TEXT NOT NULL,
                raw TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS scratchpad (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                content TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS notes (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                content TEXT NOT NULL,
                updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
                pinned INTEGER NOT NULL DEFAULT 0
            );",
            )
            .map_err(|error| format!("Cannot initialize local database: {error}"))?;
        // Scratchpad used to be one text. It becomes the first note.
        connection
            .execute_batch(
                "BEGIN;
                 INSERT INTO notes (content) SELECT content FROM scratchpad;
                 DELETE FROM scratchpad;
                 DELETE FROM notes WHERE trim(content, char(9, 10, 13, 32)) = '';
                 COMMIT;",
            )
            .map_err(|error| format!("Cannot upgrade local database: {error}"))?;
        if !connection
            .prepare("SELECT 1 FROM pragma_table_info('settings') WHERE name = 'preferences'")
            .and_then(|mut q| q.exists([]))
            .map_err(|e| e.to_string())?
        {
            connection
                .execute(
                    "ALTER TABLE settings ADD COLUMN preferences TEXT NOT NULL DEFAULT '{}'",
                    [],
                )
                .map_err(|e| e.to_string())?;
        }
        // Upgrade the old default once. A later explicit choice of toggle must persist.
        if connection
            .pragma_query_value(None, "user_version", |row| row.get::<_, i32>(0))
            .map_err(|e| e.to_string())?
            == 0
        {
            connection.execute_batch(
                "BEGIN;
                 UPDATE settings SET preferences = json_set(preferences, '$.shortcut_mode', 'hybrid')
                 WHERE json_extract(preferences, '$.shortcut_mode') = 'toggle';
                 PRAGMA user_version = 1;
                 COMMIT;"
            ).map_err(|e| e.to_string())?;
        }
        // The first versions for phones cleaned up every text. A later choice stays.
        if crate::platform::PHONE {
            connection
                .execute_batch(
                    "BEGIN;
                     UPDATE settings SET preferences = json_set(preferences, '$.fast_mode', json('true'))
                     WHERE (SELECT user_version FROM pragma_user_version) < 2;
                     PRAGMA user_version = 2;
                     COMMIT;",
                )
                .map_err(|e| e.to_string())?;
        }
        let has_overlay_column = connection
            .prepare("SELECT 1 FROM pragma_table_info('settings') WHERE name = 'overlay_over_fullscreen'")
            .and_then(|mut statement| statement.exists([]))
            .map_err(|error| format!("Cannot inspect local database: {error}"))?;
        if !has_overlay_column {
            connection
                .execute(
                    "ALTER TABLE settings ADD COLUMN overlay_over_fullscreen INTEGER NOT NULL DEFAULT 0",
                    [],
                )
                .map_err(|error| format!("Cannot upgrade local database: {error}"))?;
        }
        // Databases created before recordings were kept lack the audio column.
        let has_audio_column = connection
            .prepare("SELECT 1 FROM pragma_table_info('history') WHERE name = 'audio_file'")
            .and_then(|mut statement| statement.exists([]))
            .map_err(|error| format!("Cannot inspect local database: {error}"))?;
        if !has_audio_column {
            connection
                .execute("ALTER TABLE history ADD COLUMN audio_file TEXT", [])
                .map_err(|error| format!("Cannot upgrade local database: {error}"))?;
        }
        // Early test builds had notes that could not be pinned.
        let has_pinned_column = connection
            .prepare("SELECT 1 FROM pragma_table_info('notes') WHERE name = 'pinned'")
            .and_then(|mut statement| statement.exists([]))
            .map_err(|error| format!("Cannot inspect local database: {error}"))?;
        if !has_pinned_column {
            connection
                .execute(
                    "ALTER TABLE notes ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0",
                    [],
                )
                .map_err(|error| format!("Cannot upgrade local database: {error}"))?;
        }
        Ok(Self {
            connection: Mutex::new(connection),
            models: path.with_file_name("models"),
        })
    }

    /// Populate a fresh development database so the interface is useful before the first recording.
    /// Release builds do not contain this method.
    #[cfg(debug_assertions)]
    pub fn seed_demo_data(&self) -> Result<(), String> {
        let connection = self.connection()?;
        let history_count: i64 = connection
            .query_row("SELECT COUNT(*) FROM history", [], |row| row.get(0))
            .map_err(|error| error.to_string())?;
        if history_count == 0 {
            let samples = [
                (
                    "Plan the launch notes for next Tuesday and send them to the team",
                    "Plan the launch notes for next Tuesday and send them to the team.",
                ),
                (
                    "Remind me to call the design team after lunch",
                    "Remind me to call the design team after lunch.",
                ),
                (
                    "The new onboarding flow feels calm clear and much easier to use",
                    "The new onboarding flow feels calm, clear, and much easier to use.",
                ),
            ];
            for (raw, final_text) in samples {
                connection
                    .execute(
                        "INSERT INTO history (language, raw_transcript, final_text, status) VALUES ('en-US', ?1, ?2, 'completed')",
                        params![raw, final_text],
                    )
                    .map_err(|error| error.to_string())?;
            }
        }
        let dictionary_count: i64 = connection
            .query_row("SELECT COUNT(*) FROM dictionary", [], |row| row.get(0))
            .map_err(|error| error.to_string())?;
        if dictionary_count == 0 {
            for (phrase, replacement) in [
                ("riplet", "Riplet"),
                ("fig tree", "Figtree"),
                ("whisper flow", "WhisperFlow"),
                ("kasto labs", "Kasto Labs"),
            ] {
                connection
                    .execute(
                        "INSERT INTO dictionary (phrase, replacement) VALUES (?1, ?2)",
                        params![phrase, replacement],
                    )
                    .map_err(|error| error.to_string())?;
            }
        }
        Ok(())
    }

    fn connection(&self) -> Result<MutexGuard<'_, Connection>, String> {
        self.connection
            .lock()
            .map_err(|_| "Local database lock is poisoned".into())
    }

    pub fn get_settings(&self) -> Result<Settings, String> {
        self.connection()?.query_row(
            "SELECT language, microphone, shortcut, speech_model_path, text_model_path, asr_binary, llama_binary, overlay_over_fullscreen, preferences FROM settings WHERE id = 1",
            [],
            |row| Ok(Settings {
                language: row.get(0)?,
                microphone: row.get(1)?,
                shortcut: row.get(2)?,
                speech_model_path: row.get(3)?,
                text_model_path: row.get(4)?,
                asr_binary: row.get(5)?,
                llama_binary: row.get(6)?,
                overlay_over_fullscreen: row.get(7)?,
                preferences: serde_json::from_str(&row.get::<_,String>(8)?)
                    .map_err(|e|rusqlite::Error::FromSqlConversionFailure(8,rusqlite::types::Type::Text,Box::new(e)))?,
            }),
        ).optional().map(|value| value.unwrap_or_else(|| {
            // A preinstalled pair is only a default until the first settings save.
            let mut initial=Settings::default();
            if let Some((speech,text))=crate::model_config::bundled_models(&self.models){
                initial.speech_model_path=Some(speech);
                initial.text_model_path=Some(text);
            }
            initial
        })).map_err(|error| error.to_string())
    }

    pub fn save_settings(&self, settings: Settings) -> Result<(), String> {
        self.connection()?.execute(
            "INSERT INTO settings (id, language, microphone, shortcut, speech_model_path, text_model_path, asr_binary, llama_binary, overlay_over_fullscreen, preferences)
             VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET language = excluded.language, microphone = excluded.microphone,
             shortcut = excluded.shortcut, speech_model_path = excluded.speech_model_path,
             text_model_path = excluded.text_model_path, asr_binary = excluded.asr_binary,
             llama_binary = excluded.llama_binary, overlay_over_fullscreen = excluded.overlay_over_fullscreen, preferences = excluded.preferences",
            params![settings.language, settings.microphone, settings.shortcut, settings.speech_model_path,
                    settings.text_model_path, settings.asr_binary, settings.llama_binary,
                    settings.overlay_over_fullscreen, serde_json::to_string(&settings.preferences).map_err(|e|e.to_string())?],
        ).map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn list_snippets(&self) -> Result<Vec<DictionaryEntry>, String> {
        let db = self.connection()?;
        let mut stmt = db
            .prepare("SELECT id,phrase,replacement FROM snippets ORDER BY phrase COLLATE NOCASE")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(DictionaryEntry {
                    id: r.get(0)?,
                    phrase: r.get(1)?,
                    replacement: r.get(2)?,
                    enabled: true,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<rusqlite::Result<_>>()
            .map_err(|e| e.to_string())
    }
    pub fn upsert_snippet(&self, phrase: &str, replacement: &str) -> Result<(), String> {
        let phrase = phrase.trim();
        if phrase.is_empty()
            || phrase.chars().count() > 200
            || replacement.trim().is_empty()
            || replacement.chars().count() > 10000
        {
            return Err("Use a short trigger and up to 10,000 characters of text.".into());
        }
        self.connection()?.execute("INSERT INTO snippets (phrase,replacement) VALUES (?1,?2) ON CONFLICT(phrase) DO UPDATE SET replacement=excluded.replacement",params![phrase,replacement]).map_err(|e|e.to_string())?;
        Ok(())
    }
    pub fn delete_snippet(&self, id: i64) -> Result<(), String> {
        self.connection()?
            .execute("DELETE FROM snippets WHERE id=?1", [id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn last_dictation(&self) -> Result<String, String> {
        self.connection()?.query_row("SELECT final_text FROM history WHERE status IN ('completed','preview','insertion_failed','refined','translated','edited') AND final_text <> '' ORDER BY created_at DESC,id DESC LIMIT 1",[],|row|row.get(0)).optional().map_err(|e|e.to_string())?.ok_or_else(||"There is no finished dictation to paste.".into())
    }

    // Only forget a file after removal succeeds, so a locked recording can be retried.
    pub fn expire(
        &self,
        settings: &Settings,
        remove: impl Fn(&str) -> Result<(), String>,
    ) -> Result<bool, String> {
        if settings.history_days == 0 && settings.audio_days == 0 {
            return Ok(false);
        }
        let db = self.connection()?;
        let mut stmt=db.prepare("SELECT id,audio_file,?1 > 0 AND julianday(created_at) <= julianday('now') - ?1 AS expired FROM history
            WHERE expired OR (audio_file IS NOT NULL AND ?2 > 0 AND julianday(created_at) <= julianday('now') - ?2)").map_err(|e|e.to_string())?;
        let rows = stmt
            .query_map(params![settings.history_days, settings.audio_days], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, bool>(2)?,
                ))
            })
            .map_err(|e| e.to_string())?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| e.to_string())?;
        let mut failure = None;
        for (id, file, expired) in &rows {
            if let Some(name) = file {
                if let Err(e) = remove(name) {
                    failure = Some(e);
                    continue;
                }
            }
            db.execute(
                if *expired {
                    "DELETE FROM history WHERE id=?1"
                } else {
                    "UPDATE history SET audio_file=NULL WHERE id=?1"
                },
                [id],
            )
            .map_err(|e| e.to_string())?;
        }
        if let Some(e) = failure {
            return Err(e);
        }
        Ok(!rows.is_empty())
    }

    pub fn home_history(&self) -> Result<HomeHistory, String> {
        let connection = self.connection()?;
        let mut statement = connection
            .prepare(&format!(
                "SELECT {HISTORY_COLUMNS} FROM history ORDER BY created_at DESC, id DESC LIMIT 200"
            ))
            .map_err(|e| e.to_string())?;
        let mut rows = statement.query([]).map_err(|e| e.to_string())?;
        let mut entries = Vec::new();
        let mut counts = Vec::new();
        while let Some(row) = rows.next().map_err(|e| e.to_string())? {
            if entries.len() < 8 {
                entries.push(history_from_row(row).map_err(|e| e.to_string())?);
            }
            let date = row.get(1).map_err(|e| e.to_string())?;
            let text = row
                .get_ref(4)
                .map_err(|e| e.to_string())?
                .as_str()
                .map_err(|e| e.to_string())?;
            counts.push((date, text.split_whitespace().count()));
        }
        Ok(HomeHistory { entries, counts })
    }

    pub fn list_history(
        &self,
        query: &str,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<HistoryEntry>, String> {
        if offset < 0 || !(0..=1000).contains(&limit) {
            return Err(
                "History offset must be nonnegative and limit must be between 0 and 1000".into(),
            );
        }
        let connection = self.connection()?;
        let mut statement = connection
            .prepare(&format!(
                "SELECT {HISTORY_COLUMNS} FROM history
             WHERE ?1 = '' OR instr(lower(raw_transcript), lower(?1)) > 0
                 OR instr(lower(final_text), lower(?1)) > 0
             ORDER BY created_at DESC, id DESC LIMIT ?2 OFFSET ?3"
            ))
            .map_err(|error| error.to_string())?;
        let entries = statement
            .query_map(params![query.trim(), limit, offset], history_from_row)
            .map_err(|error| error.to_string())?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|error| error.to_string());
        entries
    }

    // One active microphone session. A crash leaves at most one unfinished draft.
    pub fn checkpoint(&self, language: &str, raw: &str) -> Result<(), String> {
        self.connection()?.execute(
            "INSERT OR REPLACE INTO dictation_draft VALUES(1,strftime('%Y-%m-%dT%H:%M:%fZ','now'),?1,?2)",
            params![language,raw]).map_err(|e|e.to_string())?;
        Ok(())
    }

    pub fn end_draft(&self, recover: bool) -> Result<(), String> {
        let mut db = self.connection()?;
        let tx = db.transaction().map_err(|e| e.to_string())?;
        if recover {
            tx.execute(
                "INSERT INTO history(created_at,language,raw_transcript,final_text,status)
                SELECT created_at,language,raw,'','interrupted' FROM dictation_draft",
                [],
            )
            .map_err(|e| e.to_string())?;
        }
        tx.execute("DELETE FROM dictation_draft", [])
            .map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())
    }

    pub fn commit_draft(&self, language: &str, raw: &str, status: &str) -> Result<i64, String> {
        let mut db = self.connection()?;
        let tx = db.transaction().map_err(|e| e.to_string())?;
        tx.execute(
            "INSERT INTO history(language,raw_transcript,final_text,status) VALUES(?1,?2,'',?3)",
            params![language, raw, status],
        )
        .map_err(|e| e.to_string())?;
        let id = tx.last_insert_rowid();
        tx.execute("DELETE FROM dictation_draft", [])
            .map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(id)
    }

    pub fn add_history(
        &self,
        language: &str,
        raw: &str,
        final_text: &str,
        status: &str,
    ) -> Result<i64, String> {
        let connection = self.connection()?;
        connection.execute(
            "INSERT INTO history (language, raw_transcript, final_text, status) VALUES (?1, ?2, ?3, ?4)",
            params![language, raw, final_text, status],
        ).map_err(|error| error.to_string())?;
        Ok(connection.last_insert_rowid())
    }

    pub fn update_history(&self, id: i64, final_text: &str, status: &str) -> Result<(), String> {
        let changed = self
            .connection()?
            .execute(
                "UPDATE history SET final_text = ?1, status = ?2 WHERE id = ?3",
                params![final_text, status, id],
            )
            .map_err(|error| error.to_string())?;
        if changed == 0 {
            return Err(format!("History entry {id} not found"));
        }
        Ok(())
    }

    pub fn get_history(&self, id: i64) -> Result<HistoryEntry, String> {
        self.connection()?
            .query_row(
                &format!("SELECT {HISTORY_COLUMNS} FROM history WHERE id = ?1"),
                params![id],
                history_from_row,
            )
            .optional()
            .map_err(|error| error.to_string())?
            .ok_or_else(|| format!("History entry {id} not found"))
    }

    pub fn set_history_audio(&self, id: i64, file: &str) -> Result<(), String> {
        self.connection()?
            .execute(
                "UPDATE history SET audio_file = ?1 WHERE id = ?2",
                params![file, id],
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn history_audio(&self, id: i64) -> Result<Option<String>, String> {
        self.connection()?
            .query_row(
                "SELECT audio_file FROM history WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| error.to_string())?
            .ok_or_else(|| format!("History entry {id} not found"))
    }

    /// Returns the entry's recording file name so the caller can remove it.
    pub fn delete_history(&self, id: i64) -> Result<Option<String>, String> {
        let audio = self.history_audio(id)?;
        let changed = self
            .connection()?
            .execute("DELETE FROM history WHERE id = ?1", params![id])
            .map_err(|error| error.to_string())?;
        if changed == 0 {
            return Err(format!("History entry {id} not found"));
        }
        Ok(audio)
    }

    /// Pinned notes first, then the newest. Blank notes stay hidden and disappear at the next start.
    pub fn list_notes(&self, query: &str) -> Result<Vec<Note>, String> {
        let query = query.trim().to_lowercase();
        let connection = self.connection()?;
        let mut statement = connection
            .prepare(
                "SELECT id, content, updated_at, pinned FROM notes
                 ORDER BY pinned DESC, updated_at DESC, id DESC",
            )
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get(0)?,
                    row.get::<_, String>(1)?,
                    row.get(2)?,
                    row.get(3)?,
                ))
            })
            .map_err(|error| error.to_string())?;
        let mut notes = Vec::new();
        for row in rows {
            let (id, content, updated_at, pinned) = row.map_err(|error| error.to_string())?;
            let Some(title) = content.lines().map(str::trim).find(|line| !line.is_empty()) else {
                continue;
            };
            if query.is_empty() || content.to_lowercase().contains(&query) {
                notes.push(Note {
                    id,
                    title: title.chars().take(120).collect(),
                    updated_at,
                    pinned,
                });
            }
        }
        Ok(notes)
    }

    pub fn get_note(&self, id: i64) -> Result<String, String> {
        self.connection()?
            .query_row(
                "SELECT content FROM notes WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|error| error.to_string())?
            .ok_or_else(|| "This note no longer exists.".into())
    }

    /// Without an id this adds a note. A deleted note comes back under its old id.
    pub fn save_note(&self, id: Option<i64>, content: &str) -> Result<i64, String> {
        if content.chars().count() > 1_000_000 {
            return Err("A note is limited to one million characters".into());
        }
        let connection = self.connection()?;
        connection
            .execute(
                "INSERT INTO notes (id, content) VALUES (?1, ?2)
             ON CONFLICT(id) DO UPDATE SET content = excluded.content, updated_at = excluded.updated_at
             WHERE content <> excluded.content",
                params![id, content],
            )
            .map_err(|error| error.to_string())?;
        Ok(id.unwrap_or_else(|| connection.last_insert_rowid()))
    }

    pub fn pin_note(&self, id: i64, pinned: bool) -> Result<(), String> {
        self.connection()?
            .execute(
                "UPDATE notes SET pinned = ?2 WHERE id = ?1",
                params![id, pinned],
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn delete_note(&self, id: i64) -> Result<(), String> {
        self.connection()?
            .execute("DELETE FROM notes WHERE id = ?1", params![id])
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn list_dictionary(&self) -> Result<Vec<DictionaryEntry>, String> {
        let connection = self.connection()?;
        let mut statement = connection.prepare("SELECT id, phrase, replacement, enabled FROM dictionary ORDER BY phrase COLLATE NOCASE, id")
            .map_err(|error| error.to_string())?;
        let entries = statement
            .query_map([], |row| {
                Ok(DictionaryEntry {
                    id: row.get(0)?,
                    phrase: row.get(1)?,
                    replacement: row.get(2)?,
                    enabled: row.get(3)?,
                })
            })
            .map_err(|error| error.to_string())?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|error| error.to_string());
        entries
    }

    pub fn upsert_dictionary(&self, phrase: &str, replacement: &str) -> Result<(), String> {
        let phrase = phrase.trim();
        let replacement = replacement.trim();
        if phrase.is_empty()
            || replacement.is_empty()
            || phrase.chars().count() > 200
            || replacement.chars().count() > 200
        {
            return Err(
                "Dictionary phrase and replacement must contain 1 to 200 characters".into(),
            );
        }
        self.connection()?
            .execute(
                "INSERT INTO dictionary (phrase, replacement) VALUES (?1, ?2)
             ON CONFLICT(phrase) DO UPDATE SET replacement = excluded.replacement, enabled = 1",
                params![phrase, replacement],
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn delete_dictionary(&self, id: i64) -> Result<(), String> {
        let changed = self
            .connection()?
            .execute("DELETE FROM dictionary WHERE id = ?1", params![id])
            .map_err(|error| error.to_string())?;
        if changed == 0 {
            return Err(format!("Dictionary entry {id} not found"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT_DB: AtomicUsize = AtomicUsize::new(0);

    fn db_path() -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "riplet-storage-{}-{}.sqlite",
            std::process::id(),
            NEXT_DB.fetch_add(1, Ordering::Relaxed)
        ))
    }

    #[test]
    fn home_keeps_only_visible_transcripts_but_counts_all_recent_entries() {
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(&directory.path().join("home.sqlite")).unwrap();
        assert!(storage.home_history().unwrap().entries.is_empty());
        for i in 0..10 {
            storage
                .add_history("de", &format!("raw {i}"), "Grüße\n aus  Berlin", "preview")
                .unwrap();
        }
        storage.add_history("de", "raw only", "", "raw").unwrap();
        let home = storage.home_history().unwrap();
        assert_eq!(home.entries, storage.list_history("", 0, 8).unwrap());
        assert_eq!(home.counts.len(), 11);
        assert_eq!(home.counts[0].1, 0);
        assert_eq!(
            home.counts.iter().map(|(_, words)| words).sum::<usize>(),
            30
        );
        assert!(!serde_json::to_string(&home).unwrap().contains("raw 0"));
    }

    #[test]
    fn previous_toggle_default_upgrades_only_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shortcut.sqlite");
        let db = Storage::open(&path).unwrap();
        let mut settings = db.get_settings().unwrap();
        settings.shortcut_mode = "toggle".into();
        settings.fast_mode = true;
        db.save_settings(settings.clone()).unwrap();
        db.connection()
            .unwrap()
            .execute_batch("PRAGMA user_version = 0")
            .unwrap();
        drop(db);
        let db = Storage::open(&path).unwrap();
        let upgraded = db.get_settings().unwrap();
        assert_eq!(upgraded.shortcut_mode, "hybrid");
        assert!(upgraded.fast_mode);
        db.save_settings(settings.clone()).unwrap();
        drop(db);
        assert_eq!(
            Storage::open(&path).unwrap().get_settings().unwrap(),
            settings
        );
    }

    #[test]
    fn old_settings_gain_safe_defaults_and_new_preferences_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("legacy.sqlite");
        Connection::open(&path).unwrap().execute_batch("CREATE TABLE settings(id INTEGER PRIMARY KEY,language TEXT,microphone TEXT,shortcut TEXT,speech_model_path TEXT,text_model_path TEXT,asr_binary TEXT,llama_binary TEXT);
        INSERT INTO settings VALUES(1,'de-DE','Long mic','Ctrl+Win','speech.gguf',NULL,'nemo-speech','llama-server');").unwrap();
        let db = Storage::open(&path).unwrap();
        let mut s = db.get_settings().unwrap();
        assert_eq!(s.preferences, Preferences::default());
        assert!(s.overlay_preview && !s.compact_overlay);
        assert_eq!(s.overlay_dock, "bottom");
        assert!(!s.overlay_shortcut_only);
        s.overlay_dock = "left".into();
        assert_eq!(s.bar_dock(), crate::dock::Dock::Left);
        s.overlay_shortcut_only = true;
        assert_eq!(s.bar_dock(), crate::dock::Dock::Bottom);
        assert_eq!(s.overlay_dock, "left");
        s.overlay_preview = false;
        s.compact_overlay = true;
        assert_eq!(s.language, "de-DE");
        s.fast_mode = true;
        s.warm_minutes = 5;
        s.keep_audio = false;
        s.translation = "de".into();
        s.app_styles.insert("teams.exe".into(), "chat".into());
        let json = serde_json::to_value(&s).unwrap();
        assert_eq!(json["warm_minutes"], 5);
        assert_eq!(serde_json::from_value::<Settings>(json).unwrap(), s);
        db.save_settings(s.clone()).unwrap();
        drop(db);
        assert_eq!(Storage::open(&path).unwrap().get_settings().unwrap(), s);
    }

    #[test]
    fn partial_drafts_recover_once_or_disappear_when_finished_or_cancelled() {
        let db = Storage::open(Path::new(":memory:")).unwrap();
        db.checkpoint("de-DE", "eins").unwrap();
        db.checkpoint("de-DE", "eins zwei").unwrap();
        db.end_draft(true).unwrap();
        db.end_draft(true).unwrap();
        db.checkpoint("auto", "cancel").unwrap();
        db.end_draft(false).unwrap();
        db.checkpoint("auto", "work").unwrap();
        db.commit_draft("auto", "work done", "raw").unwrap();
        db.end_draft(true).unwrap();
        let rows = db.list_history("", 0, 10).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].raw_transcript, "work done");
        assert_eq!(rows[1].raw_transcript, "eins zwei");
        assert!(db.last_dictation().is_err());
    }

    #[test]
    fn retention_expires_audio_and_text_separately_and_retries_locked_files() {
        let db = Storage::open(Path::new(":memory:")).unwrap();
        let mut s = Settings::default();
        s.history_days = 7;
        s.audio_days = 1;
        db.connection().unwrap().execute_batch("INSERT INTO history(created_at,language,raw_transcript,final_text,status,audio_file)
            VALUES(datetime('now','-2 days'),'auto','raw','ok','completed','locked.wav'),
            (datetime('now','-9 days'),'auto','raw','old','completed','old.wav');").unwrap();
        assert!(db
            .expire(&s, |name| if name == "locked.wav" {
                Err("busy".into())
            } else {
                Ok(())
            })
            .is_err());
        assert!(db.get_history(2).is_err());
        assert!(db.get_history(1).unwrap().has_audio);
        assert!(db.expire(&s, |_| Ok(())).unwrap());
        assert!(!db.get_history(1).unwrap().has_audio);
        assert!(!db.expire(&s, |_| panic!()).unwrap());
        assert_eq!(db.last_dictation().unwrap(), "ok");
    }

    #[test]
    fn snippets_preserve_exact_whitespace_and_paste_last_skips_cancelled_entries() {
        let db = Storage::open(Path::new(":memory:")).unwrap();
        let text = "  Best,\nMaya\nhttps://example.org  \n";
        db.upsert_snippet("Signature", text).unwrap();
        assert_eq!(db.list_snippets().unwrap()[0].replacement, text);
        db.add_history("auto", "signature", text, "preview")
            .unwrap();
        db.add_history("auto", "test", "discard", "cancelled")
            .unwrap();
        assert_eq!(db.last_dictation().unwrap(), text);
    }

    #[test]
    fn settings_and_entries_persist_in_a_local_file() {
        let path = db_path();
        let storage = Storage::open(&path).unwrap();
        assert_eq!(storage.get_settings().unwrap(), Settings::default());
        let settings = Settings {
            language: "de-DE".into(),
            microphone: Some("Mic".into()),
            overlay_over_fullscreen: true,
            ..Settings::default()
        };
        storage.save_settings(settings.clone()).unwrap();

        let id = storage
            .add_history("de-DE", "Hallo", "Hallo!", "completed")
            .unwrap();
        assert_eq!(storage.get_history(id).unwrap().raw_transcript, "Hallo");
        assert!(!storage.get_history(id).unwrap().has_audio);
        storage.set_history_audio(id, "take.wav").unwrap();
        assert!(storage.get_history(id).unwrap().has_audio);
        storage
            .update_history(id, "Hallo Welt!", "refined")
            .unwrap();
        assert_eq!(storage.list_history("welt", 0, 10).unwrap()[0].id, id);
        assert!(storage
            .list_history("' OR 1=1 --", 0, 10)
            .unwrap()
            .is_empty());
        assert!(storage.list_history("%", 0, 10).unwrap().is_empty());
        assert!(storage.list_history("", -1, 10).is_err());

        storage.upsert_dictionary("Riplet", "Riplet!").unwrap();
        storage.upsert_dictionary("riplet", "Riplet app").unwrap();
        let entries = storage.list_dictionary().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].replacement, "Riplet app");
        assert!(entries[0].enabled);
        assert!(storage.upsert_dictionary(" ", "missing").is_err());

        drop(storage);
        let storage = Storage::open(&path).unwrap();
        assert_eq!(storage.get_settings().unwrap(), settings);
        assert_eq!(storage.get_history(id).unwrap().final_text, "Hallo Welt!");
        assert_eq!(
            storage.delete_history(id).unwrap().as_deref(),
            Some("take.wav")
        );
        assert!(storage.get_history(id).is_err());
        storage.delete_dictionary(entries[0].id).unwrap();
        assert!(storage.list_dictionary().unwrap().is_empty());
        drop(storage);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn the_old_scratchpad_becomes_the_first_note_once() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("notes.sqlite");
        drop(Storage::open(&path).unwrap());
        Connection::open(&path)
            .unwrap()
            .execute("INSERT INTO scratchpad VALUES (1, 'Alte Notiz')", [])
            .unwrap();
        for _ in 0..2 {
            let storage = Storage::open(&path).unwrap();
            let notes = storage.list_notes("").unwrap();
            assert_eq!(notes.len(), 1);
            assert_eq!(storage.get_note(notes[0].id).unwrap(), "Alte Notiz");
        }
        // Once deleted, it must not come back from the old table.
        let storage = Storage::open(&path).unwrap();
        let id = storage.list_notes("").unwrap()[0].id;
        storage.delete_note(id).unwrap();
        drop(storage);
        assert!(Storage::open(&path)
            .unwrap()
            .list_notes("")
            .unwrap()
            .is_empty());
    }

    #[test]
    fn notes_are_saved_searched_deleted_and_restored() {
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(&directory.path().join("notes.sqlite")).unwrap();
        let trip = storage
            .save_note(None, "\n  Ausflug\nÜber den See")
            .unwrap();
        let list = storage.save_note(None, "Einkauf").unwrap();
        storage.save_note(None, " \n").unwrap();
        assert_ne!(trip, list);
        assert_eq!(storage.list_notes("").unwrap().len(), 2);
        let found = storage.list_notes(" über ").unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].id, found[0].title.as_str()), (trip, "Ausflug"));

        assert_eq!(storage.save_note(Some(trip), "Neu").unwrap(), trip);
        assert_eq!(storage.get_note(trip).unwrap(), "Neu");
        storage.delete_note(trip).unwrap();
        assert!(storage.get_note(trip).is_err());
        assert_eq!(storage.save_note(Some(trip), "Neu").unwrap(), trip);
        assert_eq!(storage.get_note(trip).unwrap(), "Neu");
    }

    #[test]
    fn a_pinned_note_stays_on_top_until_it_is_let_go() {
        let directory = tempfile::tempdir().unwrap();
        let storage = Storage::open(&directory.path().join("notes.sqlite")).unwrap();
        let old = storage.save_note(None, "Old").unwrap();
        let new = storage.save_note(None, "New").unwrap();
        let order = || {
            let notes = storage.list_notes("").unwrap();
            notes.iter().map(|n| (n.id, n.pinned)).collect::<Vec<_>>()
        };
        storage.pin_note(old, true).unwrap();
        storage.save_note(Some(new), "Newer").unwrap();
        assert_eq!(order(), [(old, true), (new, false)]);
        // Writing in a pinned note keeps it pinned.
        storage.save_note(Some(old), "Old, but longer").unwrap();
        assert_eq!(order(), [(old, true), (new, false)]);
        storage.pin_note(old, false).unwrap();
        storage.save_note(Some(new), "Newest").unwrap();
        assert!(order().iter().all(|(_, pinned)| !pinned));
    }
}
