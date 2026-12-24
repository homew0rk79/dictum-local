use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use directories::ProjectDirs;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};

use crate::{settings_migration, transcribe::native::ModelManager};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeySettings {
    pub mode: String,
    pub combo: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RealtimeSettings {
    pub enabled: bool,
    pub model: String,
    /// Local streaming: add ¿? from the final pitch contour. Missing in old configs -> true.
    pub intonation_questions: bool,
}

impl Default for RealtimeSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            model: "nemotron-streaming".into(),
            intonation_questions: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LiveCleanupSettings {
    pub enabled: bool,
    pub paste_at_end: bool,
    pub inline_draft: bool,
    pub model: String,
}

impl Default for LiveCleanupSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            paste_at_end: false,
            inline_draft: false,
            model: "qwen3:4b-instruct-2507-q4_K_M".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    #[serde(default)]
    pub settings_schema: u32,
    pub ui_language: String,
    pub setup_verified: bool,
    pub onboarding_complete: bool,
    pub model: String,
    pub hotkey: HotkeySettings,
    pub language: String,
    pub microphone_id: Option<String>,
    pub injection: String,
    pub whisper_mode: bool,
    pub autostart: bool,
    pub realtime: RealtimeSettings,
    pub live_cleanup: LiveCleanupSettings,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            settings_schema: settings_migration::CURRENT_SCHEMA,
            ui_language: "es".into(),
            setup_verified: false,
            onboarding_complete: false,
            model: "whisper-base".into(),
            hotkey: HotkeySettings {
                mode: "toggle".into(),
                combo: "CommandOrControl+Shift+Space".into(),
            },
            language: "auto".into(),
            microphone_id: None,
            injection: "clipboard".into(),
            whisper_mode: false,
            autostart: false,
            realtime: RealtimeSettings::default(),
            live_cleanup: LiveCleanupSettings::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DictionaryTerm {
    pub id: i64,
    pub term: String,
    pub created_at: i64,
    pub source: String,
}

fn normalize(mut settings: AppSettings) -> AppSettings {
    // Older settings can pair Live with hold-to-talk, leaving modifiers held during typing.
    if settings.realtime.enabled && settings.hotkey.mode == "hold" {
        settings.hotkey.mode = "toggle".into();
    }
    let polish = settings.live_cleanup.enabled || settings.live_cleanup.paste_at_end;
    settings.live_cleanup.enabled = polish;
    settings.live_cleanup.paste_at_end = polish;
    settings
}

#[derive(Clone)]
pub struct Store {
    path: PathBuf,
    config_path: PathBuf,
}

impl Store {
    pub fn new() -> Result<Self> {
        if let Some(directory) = std::env::var_os("DICTUM_DATA_DIR").map(PathBuf::from) {
            return Self::from_directories(&directory, &directory);
        }
        let dirs = ProjectDirs::from("io.github", "homew0rk79", "Dictum Local")
            .context("could not resolve the application data directory")?;
        Self::from_directories(dirs.data_local_dir(), dirs.config_dir())
    }

    fn from_directories(data_directory: &Path, config_directory: &Path) -> Result<Self> {
        fs::create_dir_all(data_directory)?;
        fs::create_dir_all(config_directory)?;
        let store = Self {
            path: data_directory.join("dictum.sqlite3"),
            config_path: config_directory.join("config.json"),
        };
        store.migrate()?;
        Ok(store)
    }

    #[cfg(test)]
    pub(crate) fn in_directory(directory: &Path) -> Result<Self> {
        Self::from_directories(directory, directory)
    }

    pub(crate) fn connection(&self) -> Result<Connection> {
        let connection = Connection::open(&self.path)?;
        connection.pragma_update(None, "journal_mode", "WAL")?;
        connection.pragma_update(None, "foreign_keys", "ON")?;
        Ok(connection)
    }

    fn migrate(&self) -> Result<()> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        // Retired history and snippet tables stay untouched in existing databases.
        transaction.execute_batch(
            "CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS dictionary (id INTEGER PRIMARY KEY, term TEXT NOT NULL UNIQUE COLLATE NOCASE, created_at INTEGER NOT NULL, source TEXT NOT NULL DEFAULT 'manual');"
        )?;
        let version: i64 =
            transaction.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version == 0 {
            transaction.execute_batch(
                "ALTER TABLE dictionary ADD COLUMN enabled INTEGER NOT NULL DEFAULT 1;
                 ALTER TABLE dictionary ADD COLUMN note TEXT NOT NULL DEFAULT '';
                 CREATE TABLE vocabulary_variant (
                    id INTEGER PRIMARY KEY,
                    term_id INTEGER NOT NULL REFERENCES dictionary(id) ON DELETE CASCADE,
                    variant TEXT NOT NULL,
                    norm TEXT NOT NULL UNIQUE
                 );
                 CREATE INDEX idx_vocabulary_variant_term ON vocabulary_variant(term_id);",
            )?;
        }
        if version < 2 {
            transaction.execute_batch(
                "ALTER TABLE dictionary ADD COLUMN contextual INTEGER NOT NULL DEFAULT 0 CHECK(contextual IN (0,1));",
            )?;
            transaction.pragma_update(None, "user_version", 2)?;
        }
        transaction.commit()?;
        Ok(())
    }

    pub fn model_dir(&self) -> PathBuf {
        self.path.parent().expect("data directory").join("models")
    }

    pub fn settings(&self) -> Result<AppSettings> {
        let connection = self.connection()?;
        loop {
            let raw: Option<String> = connection
                .query_row("SELECT value FROM settings WHERE key='app'", [], |row| {
                    row.get(0)
                })
                .optional()?;
            let stored = raw
                .as_deref()
                .and_then(|raw| settings_migration::parse(raw.as_bytes()));
            let from_backup = stored.is_none();
            let mut settings = if let Some(settings) = stored {
                settings
            } else {
                match fs::read(&self.config_path) {
                    Ok(backup) => settings_migration::parse(&backup)
                        .context("invalid config.json settings")?,
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound && raw.is_none() => {
                        return Ok(AppSettings::default());
                    }
                    Err(error) => {
                        return Err(error)
                            .context("could not recover application settings from config.json")
                    }
                }
            };
            let needs_migration = settings.settings_schema < settings_migration::CURRENT_SCHEMA;
            if needs_migration {
                settings_migration::migrate_legacy(
                    &mut settings,
                    &ModelManager::new(self.model_dir()).list(),
                );
            }
            if !needs_migration
                && (!crate::transcribe::native::model(&settings.model)
                    .is_ok_and(|model| !model.live)
                    || !crate::transcribe::native::model(&settings.realtime.model)
                        .is_ok_and(|model| model.live))
            {
                settings_migration::migrate_model_selections(
                    &mut settings,
                    &ModelManager::new(self.model_dir()).list(),
                );
            }
            settings = normalize(settings);
            if !needs_migration && !from_backup {
                return Ok(settings);
            }
            // Keep config.json available for recovery. Only rewrite the SQLite row we read.
            let migrated = serde_json::to_string_pretty(&settings)?;
            let written = connection.execute(
                "INSERT INTO settings(key,value) VALUES('app',?1)
                 ON CONFLICT(key) DO UPDATE SET value=excluded.value WHERE settings.value IS ?2",
                params![migrated, raw],
            )?;
            if written != 0 {
                return Ok(settings);
            }
        }
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<()> {
        self.validate_settings(settings)?;
        let raw = serde_json::to_string_pretty(&normalize(settings.clone()))?;
        self.connection()?.execute("INSERT INTO settings(key,value) VALUES('app',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [&raw])?;
        fs::write(&self.config_path, raw)?;
        Ok(())
    }

    pub fn dictionary(&self) -> Result<Vec<DictionaryTerm>> {
        let connection = self.connection()?;
        let mut statement = connection.prepare(
            "SELECT id,term,created_at,source FROM dictionary ORDER BY term COLLATE NOCASE",
        )?;
        let items = statement
            .query_map([], |row| {
                Ok(DictionaryTerm {
                    id: row.get(0)?,
                    term: row.get(1)?,
                    created_at: row.get(2)?,
                    source: row.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(items)
    }

    pub fn add_dictionary(&self, term: &str, source: &str) -> Result<()> {
        self.connection()?.execute("INSERT INTO dictionary(term,created_at,source) VALUES(?1,unixepoch(),?2) ON CONFLICT(term) DO NOTHING", params![term, source])?;
        Ok(())
    }
    pub fn remove_dictionary(&self, id: i64) -> Result<()> {
        self.connection()?
            .execute("DELETE FROM dictionary WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn validate_settings(&self, settings: &AppSettings) -> Result<()> {
        anyhow::ensure!(
            matches!(
                settings.hotkey.mode.as_str(),
                "hold" | "toggle" | "doubleTap"
            ),
            "invalid shortcut mode"
        );
        anyhow::ensure!(
            matches!(settings.injection.as_str(), "clipboard" | "keystroke"),
            "invalid injection mode"
        );
        anyhow::ensure!(
            crate::transcribe::native::model(&settings.model).is_ok_and(|model| !model.live),
            "choose a local batch model"
        );
        anyhow::ensure!(
            matches!(settings.ui_language.as_str(), "auto" | "en" | "es")
                || (settings.settings_schema < settings_migration::CURRENT_SCHEMA
                    && settings.ui_language == "fr"),
            "unsupported interface language"
        );
        if settings.realtime.enabled {
            anyhow::ensure!(
                crate::transcribe::native::model(&settings.realtime.model)
                    .is_ok_and(|model| model.live),
                "selected model does not support realtime"
            );
            // Live typing sends synthetic keystrokes while the user speaks. In hold-to-talk the
            // user is physically holding the shortcut's modifiers the whole time, so every
            // character would arrive as Ctrl/Shift+<key> and be swallowed or mangled.
            anyhow::ensure!(
                settings.hotkey.mode != "hold",
                "live transcription needs a shortcut that isn't held down while you speak; choose press to start / stop, or double-tap right Shift"
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEGACY_CLOUD: &str = include_str!("../tests/fixtures/legacy-cloud-config.json");
    const LEGACY_DAMAGED: &str = include_str!("../tests/fixtures/legacy-damaged-config.json");

    fn test_store() -> (Store, PathBuf) {
        let directory =
            std::env::temp_dir().join(format!("dictum-store-test-{}", uuid::Uuid::new_v4()));
        (Store::in_directory(&directory).unwrap(), directory)
    }

    #[test]
    fn migrates_legacy_vocabulary_once_and_cascades_deletion() {
        let directory = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir_all(&directory).unwrap();
        Connection::open(directory.join("dictum.sqlite3"))
            .unwrap()
            .execute_batch(
                "CREATE TABLE dictionary (id INTEGER PRIMARY KEY, term TEXT NOT NULL UNIQUE COLLATE NOCASE,
                    created_at INTEGER NOT NULL, source TEXT NOT NULL DEFAULT 'manual');
                 INSERT INTO dictionary VALUES (2, 'Tauri', 42, 'manual'),
                    (5, 'Claude Code', 43, 'import'), (9, 'Whisper', 44, 'manual');",
            )
            .unwrap();

        for _ in 0..2 {
            let store = Store::in_directory(&directory).unwrap();
            let connection = store.connection().unwrap();
            let version: i64 = connection
                .pragma_query_value(None, "user_version", |r| r.get(0))
                .unwrap();
            assert_eq!(version, 2);
            assert_eq!(store.dictionary().unwrap().len(), 3);
            for (id, term, created_at, source) in [
                (2_i64, "Tauri", 42_i64, "manual"),
                (5, "Claude Code", 43, "import"),
                (9, "Whisper", 44, "manual"),
            ] {
                let preserved: bool = connection.query_row(
                    "SELECT term = ?2 AND created_at = ?3 AND source = ?4 AND enabled = 1 AND note = '' AND contextual = 0
                     FROM dictionary WHERE id = ?1",
                    params![id, term, created_at, source],
                    |r| r.get(0),
                ).unwrap();
                assert!(preserved, "legacy row {id} changed");
            }
        }

        let store = Store::in_directory(&directory).unwrap();
        let connection = store.connection().unwrap();
        connection
            .execute(
                "INSERT INTO vocabulary_variant (term_id, variant, norm)
                 VALUES (5, 'Cloud Code', 'cloud code'), (5, 'Clod Code', 'clod code')",
                [],
            )
            .unwrap();
        assert!(connection
            .execute(
                "INSERT INTO vocabulary_variant (term_id, variant, norm)
                 VALUES (2, 'cloud code', 'cloud code')",
                []
            )
            .is_err());
        store.remove_dictionary(5).unwrap();
        let remaining: i64 = connection
            .query_row("SELECT COUNT(*) FROM vocabulary_variant", [], |r| r.get(0))
            .unwrap();
        assert_eq!(remaining, 0);
        drop(connection);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn migrates_v1_with_variants_and_reopens() {
        let directory = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir_all(&directory).unwrap();
        Connection::open(directory.join("dictum.sqlite3"))
            .unwrap()
            .execute_batch(
                "PRAGMA user_version = 1;
                 CREATE TABLE dictionary (id INTEGER PRIMARY KEY, term TEXT NOT NULL,
                    created_at INTEGER NOT NULL, source TEXT NOT NULL, enabled INTEGER NOT NULL, note TEXT NOT NULL);
                 CREATE TABLE vocabulary_variant (id INTEGER PRIMARY KEY, term_id INTEGER NOT NULL
                    REFERENCES dictionary(id) ON DELETE CASCADE, variant TEXT NOT NULL, norm TEXT NOT NULL UNIQUE);
                 INSERT INTO dictionary VALUES (7, 'Claude', 42, 'import', 0, 'asistente');
                 INSERT INTO vocabulary_variant VALUES (12, 7, 'Clóud', 'cloud');",
            )
            .unwrap();
        for _ in 0..2 {
            let store = Store::in_directory(&directory).unwrap();
            let entry = crate::vocabulary::repo::list(&store)
                .unwrap()
                .pop()
                .unwrap();
            assert_eq!(
                (entry.id, entry.created_at, entry.source.as_str()),
                (7, 42, "import")
            );
            assert_eq!(
                (entry.term.as_str(), entry.note.as_str()),
                ("Claude", "asistente")
            );
            assert!(!entry.enabled && !entry.contextual);
            assert_eq!(entry.variants, ["Clóud"]);
        }
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn supports_both_interface_languages() {
        let (store, directory) = test_store();
        let mut settings = AppSettings::default();
        for language in ["es", "en"] {
            settings.ui_language = language.into();
            store.save_settings(&settings).unwrap();
            assert_eq!(store.settings().unwrap().ui_language, language);
        }
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn defaults_to_spanish() {
        let s = AppSettings::default();
        assert_eq!(s.ui_language, "es");
    }
    #[test]
    fn old_settings_infer_verification() {
        let (store, directory) = test_store();
        let mut old = serde_json::to_value(AppSettings::default()).unwrap();
        old.as_object_mut().unwrap().remove("settingsSchema");
        old["onboardingComplete"] = serde_json::json!(true);
        old["provider"] = serde_json::json!("mistral");
        old["model"] = serde_json::json!("voxtral-mini-latest");
        old.as_object_mut().unwrap().remove("setupVerified");
        old.as_object_mut().unwrap().remove("uiLanguage");
        old.as_object_mut().unwrap().remove("liveCleanup");
        store
            .connection()
            .unwrap()
            .execute(
                "INSERT INTO settings(key,value) VALUES('app',?1)",
                [old.to_string()],
            )
            .unwrap();
        let settings = store.settings().unwrap();
        assert_eq!(settings.live_cleanup, LiveCleanupSettings::default());
        assert!(settings.setup_verified);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn ignores_retired_settings_in_v1_and_v2_without_resetting_onboarding() {
        for schema in [1, 2] {
            let (store, directory) = test_store();
            let mut legacy: serde_json::Value = serde_json::from_str(LEGACY_CLOUD).unwrap();
            legacy["settingsSchema"] = schema.into();
            let legacy_json = legacy.to_string();
            let decoded: AppSettings = serde_json::from_str(&legacy_json).unwrap();
            assert!(decoded.onboarding_complete);
            fs::write(&store.config_path, &legacy_json).unwrap();
            let settings = store.settings().unwrap();
            assert!(settings.onboarding_complete);
            assert!(!settings.setup_verified);
            assert_eq!(settings.model, "whisper-base");
            assert_eq!(settings.realtime.model, "nemotron-streaming");
            assert_eq!(settings.hotkey.combo, "CommandOrControl+Alt+D");
            let active = serde_json::to_value(settings).unwrap();
            for retired in [
                "formatting",
                "commandHotkey",
                "provider",
                "fallbackProvider",
                "history",
                "sync",
                "snippetsVerbatim",
                "zeroRetention",
            ] {
                assert!(active.get(retired).is_none(), "active setting: {retired}");
            }
            assert_eq!(fs::read_to_string(&store.config_path).unwrap(), legacy_json);
            fs::remove_dir_all(directory).unwrap();
        }
    }

    #[test]
    fn migrates_cloud_settings_once_with_an_installed_model_and_keeps_user_data() {
        let directory = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        fs::create_dir_all(&directory).unwrap();
        let connection = Connection::open(directory.join("dictum.sqlite3")).unwrap();
        connection
            .execute_batch(
                "CREATE TABLE history (text TEXT, created_at INTEGER);
                 CREATE TABLE snippets (trigger TEXT, expansion TEXT);
                 INSERT INTO history VALUES ('old dictation', 42);
                 INSERT INTO snippets VALUES ('sig', 'old signature');",
            )
            .unwrap();
        let store = Store::in_directory(&directory).unwrap();
        for id in ["whisper-small", "parakeet-v3"] {
            let model = store.model_dir().join(id);
            fs::create_dir_all(&model).unwrap();
            fs::write(model.join("ready.json"), "{}").unwrap();
        }
        fs::write(&store.config_path, LEGACY_CLOUD).unwrap();
        let provider_path = directory.join("providers/custom.json");
        fs::create_dir_all(provider_path.parent().unwrap()).unwrap();
        fs::write(&provider_path, "{}").unwrap();

        let settings = store.settings().unwrap();
        assert_eq!(settings.model, "parakeet-v3");
        assert_eq!(settings.realtime.model, "nemotron-streaming");
        assert_eq!(settings.ui_language, "auto");
        assert!(settings.onboarding_complete && !settings.setup_verified);
        assert_eq!(settings.hotkey.combo, "CommandOrControl+Alt+D");
        assert!(settings.live_cleanup.enabled && settings.live_cleanup.paste_at_end);
        assert!(settings.live_cleanup.inline_draft);
        let saved: String = connection
            .query_row("SELECT value FROM settings WHERE key='app'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&saved).unwrap()["settingsSchema"],
            2
        );
        connection
            .execute_batch(
                "CREATE TRIGGER reject_settings_rewrite BEFORE UPDATE ON settings
            BEGIN SELECT RAISE(ABORT, 'unexpected settings rewrite'); END;",
            )
            .unwrap();
        assert_eq!(store.settings().unwrap().model, "parakeet-v3");
        let history = connection
            .query_row("SELECT text, created_at FROM history", [], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
            })
            .unwrap();
        assert_eq!(history, ("old dictation".into(), 42));
        let snippet = connection
            .query_row("SELECT trigger, expansion FROM snippets", [], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .unwrap();
        assert_eq!(snippet, ("sig".into(), "old signature".into()));
        let history_columns: i64 = connection
            .query_row(
                "SELECT count(*) FROM pragma_table_info('history')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(history_columns, 2);
        assert_eq!(fs::read_to_string(provider_path).unwrap(), "{}");
        drop(connection);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn recovers_onboarding_from_damaged_fields_or_the_config_backup() {
        for raw in [LEGACY_DAMAGED, "{\"onboardingComplete\":true,"] {
            let (store, directory) = test_store();
            if raw != LEGACY_DAMAGED {
                fs::write(&store.config_path, LEGACY_DAMAGED).unwrap();
            }
            store
                .connection()
                .unwrap()
                .execute("INSERT INTO settings(key,value) VALUES('app',?1)", [raw])
                .unwrap();
            let settings = store.settings().unwrap();
            assert!(settings.onboarding_complete && settings.setup_verified);
            assert_eq!(settings.model, "whisper-base");
            assert_eq!(settings.injection, "clipboard");
            assert!(settings.live_cleanup.enabled && settings.live_cleanup.paste_at_end);
            assert!(settings.live_cleanup.inline_draft);
            fs::remove_dir_all(directory).unwrap();
        }
    }

    #[test]
    fn normalizes_v2_polish_flags_on_read_and_save() {
        let (store, directory) = test_store();
        let connection = store.connection().unwrap();
        for (enabled, paste_at_end) in [(true, false), (false, true), (false, false)] {
            let raw = serde_json::json!({
                "settingsSchema": 2,
                "onboardingComplete": true,
                "liveCleanup": { "enabled": enabled, "pasteAtEnd": paste_at_end, "inlineDraft": true },
            });
            connection
                .execute(
                    "INSERT OR REPLACE INTO settings(key,value) VALUES('app',?1)",
                    [raw.to_string()],
                )
                .unwrap();

            let active = enabled || paste_at_end;
            let read = store.settings().unwrap();
            assert_eq!(
                (read.live_cleanup.enabled, read.live_cleanup.paste_at_end),
                (active, active)
            );
            assert!(read.live_cleanup.inline_draft && read.onboarding_complete);

            let submitted = serde_json::from_value(raw).unwrap();
            store.save_settings(&submitted).unwrap();
            let stored: String = connection
                .query_row("SELECT value FROM settings WHERE key='app'", [], |row| {
                    row.get(0)
                })
                .unwrap();
            let backup = fs::read_to_string(&store.config_path).unwrap();
            for saved in [stored, backup] {
                let saved: AppSettings = serde_json::from_str(&saved).unwrap();
                assert_eq!(
                    (saved.live_cleanup.enabled, saved.live_cleanup.paste_at_end),
                    (active, active)
                );
                assert!(saved.live_cleanup.inline_draft && saved.onboarding_complete);
            }
        }
        drop(connection);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn leaves_unrecoverable_settings_in_place() {
        let (store, directory) = test_store();
        let connection = store.connection().unwrap();
        let damaged = "{\"onboardingComplete\":true,";
        connection
            .execute(
                "INSERT INTO settings(key,value) VALUES('app',?1)",
                [damaged],
            )
            .unwrap();
        assert!(store.settings().is_err());
        let raw: String = connection
            .query_row("SELECT value FROM settings WHERE key='app'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(raw, damaged);
        drop(connection);
        fs::remove_dir_all(directory).unwrap();
    }
    #[test]
    fn rejects_tts_models() {
        let (store, directory) = test_store();
        let tts = AppSettings {
            model: "mistralai/voxtral-mini-tts-2603".into(),
            ..AppSettings::default()
        };
        assert!(store.save_settings(&tts).is_err());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn rejects_realtime_combined_with_hold_to_talk() {
        let (store, directory) = test_store();
        let base = AppSettings {
            realtime: RealtimeSettings {
                enabled: true,
                model: "nemotron-streaming".into(),
                intonation_questions: true,
            },
            ..AppSettings::default()
        };
        let held = AppSettings {
            hotkey: HotkeySettings {
                mode: "hold".into(),
                ..base.hotkey.clone()
            },
            ..base.clone()
        };
        assert!(store.save_settings(&held).is_err());
        for mode in ["toggle", "doubleTap"] {
            let allowed = AppSettings {
                hotkey: HotkeySettings {
                    mode: mode.into(),
                    ..base.hotkey.clone()
                },
                ..base.clone()
            };
            assert!(
                store.save_settings(&allowed).is_ok(),
                "{mode} should be allowed"
            );
        }
        // Hold-to-talk stays valid whenever realtime is off.
        let mut batch = AppSettings::default();
        batch.hotkey.mode = "hold".into();
        assert!(store.save_settings(&batch).is_ok());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn repairs_an_existing_config_that_pairs_realtime_with_hold() {
        assert_eq!(
            normalize(AppSettings {
                realtime: RealtimeSettings {
                    enabled: true,
                    ..AppSettings::default().realtime
                },
                hotkey: HotkeySettings {
                    mode: "hold".into(),
                    ..AppSettings::default().hotkey
                },
                ..AppSettings::default()
            })
            .hotkey
            .mode,
            "toggle"
        );
        // Hold-to-talk is left alone when realtime is off.
        let mut batch = AppSettings::default();
        batch.hotkey.mode = "hold".into();
        assert_eq!(normalize(batch).hotkey.mode, "hold");
    }

    #[test]
    fn settings_and_dictionary_round_trip_privately() {
        let (store, directory) = test_store();
        let settings = AppSettings {
            language: "fr".into(),
            ..AppSettings::default()
        };
        store.save_settings(&settings).unwrap();
        assert_eq!(store.settings().unwrap().language, "fr");

        let config = fs::read_to_string(directory.join("config.json")).unwrap();
        assert!(!config.to_lowercase().contains("api_key"));
        assert!(!config.to_lowercase().contains("apikey"));

        store.add_dictionary("Voxtral", "manual").unwrap();
        assert_eq!(store.dictionary().unwrap()[0].term, "Voxtral");
        fs::remove_dir_all(directory).unwrap();
    }
}
