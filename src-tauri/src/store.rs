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
#[serde(rename_all = "camelCase")]
pub struct FormattingSettings {
    #[serde(default)]
    pub provider: Option<String>,
    pub enabled: bool,
    pub model: String,
    pub remove_fillers: bool,
    pub fix_grammar: bool,
    pub tone: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistorySettings {
    pub enabled: bool,
    pub retention_days: u32,
    pub store_audio: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RealtimeSettings {
    pub enabled: bool,
    pub provider: String,
    pub model: String,
    /// Local streaming: add ¿? from the final pitch contour. Missing in old configs -> true.
    pub intonation_questions: bool,
}

impl Default for RealtimeSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: "offline".into(),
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
#[serde(rename_all = "camelCase")]
pub struct SyncSettings {
    pub enabled: bool,
    pub endpoint: String,
    pub username: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    #[serde(default)]
    pub settings_schema: u32,
    pub ui_language: String,
    pub setup_verified: bool,
    pub provider_models: std::collections::HashMap<String, String>,
    pub provider_endpoints: std::collections::HashMap<String, String>,
    pub onboarding_complete: bool,
    pub provider: String,
    pub model: String,
    pub local_endpoint: String,
    pub hotkey: HotkeySettings,
    pub command_hotkey: String,
    pub language: String,
    pub microphone_id: Option<String>,
    pub injection: String,
    pub formatting: FormattingSettings,
    pub whisper_mode: bool,
    pub snippets_verbatim: bool,
    pub history: HistorySettings,
    pub autostart: bool,
    pub zero_retention: bool,
    pub fallback_provider: Option<String>,
    pub allow_cloud_fallback: bool,
    pub realtime: RealtimeSettings,
    pub live_cleanup: LiveCleanupSettings,
    pub sync: SyncSettings,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            settings_schema: settings_migration::CURRENT_SCHEMA,
            ui_language: "es".into(),
            setup_verified: false,
            provider_models: Default::default(),
            provider_endpoints: Default::default(),
            onboarding_complete: false,
            provider: "offline".into(),
            model: "whisper-base".into(),
            local_endpoint: "http://localhost:8000/v1".into(),
            hotkey: HotkeySettings {
                mode: "toggle".into(),
                combo: "CommandOrControl+Shift+Space".into(),
            },
            command_hotkey: "CommandOrControl+Shift+Period".into(),
            language: "auto".into(),
            microphone_id: None,
            injection: "clipboard".into(),
            formatting: FormattingSettings {
                provider: None,
                enabled: false,
                model: "mistralai/ministral-8b".into(),
                remove_fillers: true,
                fix_grammar: true,
                tone: "auto".into(),
            },
            whisper_mode: false,
            snippets_verbatim: true,
            history: HistorySettings {
                enabled: true,
                retention_days: 30,
                store_audio: false,
            },
            autostart: false,
            zero_retention: true,
            fallback_provider: None,
            allow_cloud_fallback: false,
            realtime: RealtimeSettings::default(),
            live_cleanup: LiveCleanupSettings::default(),
            sync: SyncSettings {
                enabled: false,
                endpoint: String::new(),
                username: String::new(),
            },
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snippet {
    pub id: i64,
    pub trigger: String,
    pub expansion: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryItem {
    pub id: i64,
    pub text: String,
    pub raw_text: Option<String>,
    pub app_bundle: Option<String>,
    pub audio_ms: i64,
    pub cost_usd: f64,
    pub cost_known: bool,
    pub segments: Vec<serde_json::Value>,
    pub model: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderManifest {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub transcription_path: String,
    pub chat_path: String,
    pub models: Vec<String>,
    pub supports_realtime: bool,
    pub requires_api_key: bool,
    #[serde(default = "openai_protocol")]
    pub protocol: String,
    #[serde(default = "bearer_auth")]
    pub auth: String,
    #[serde(default)]
    pub validation_path: Option<String>,
    #[serde(default)]
    pub key_url: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub model_info: Vec<ModelInfo>,
    #[serde(default)]
    pub chat_models: Vec<String>,
    #[serde(default)]
    pub recommended: bool,
    #[serde(default)]
    pub endpoint_required: bool,
}

fn openai_protocol() -> String {
    "openai".into()
}
fn bearer_auth() -> String {
    "bearer".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub languages: Vec<String>,
    #[serde(default)]
    pub live: bool,
    #[serde(default)]
    pub recommended: bool,
}

impl ProviderManifest {
    pub fn effective(mut self, settings: &AppSettings) -> Self {
        if self.id == "local" {
            self.base_url = settings.local_endpoint.clone();
        }
        if let Some(endpoint) = settings.provider_endpoints.get(&self.id) {
            self.base_url = endpoint.trim_end_matches('/').into();
        }
        self
    }
    pub fn supports_live_model(&self, model: &str) -> bool {
        self.supports_realtime
            && (self.model_info.is_empty()
                || self.model_info.iter().any(|m| m.id == model && m.live)
                || self.id == "local")
    }
    pub fn on_device(&self) -> bool {
        self.protocol == "native"
            || url::Url::parse(&self.base_url).ok().is_some_and(|u| {
                matches!(
                    u.host_str(),
                    Some("localhost" | "127.0.0.1" | "[::1]" | "::1")
                )
            })
    }
}

/// Repairs settings combinations that are no longer valid, so an existing install (or a synced
/// payload) written before a rule existed doesn't leave the user stuck unable to save. Realtime
/// live typing can't work in hold-to-talk - the held modifiers turn typed characters into
/// shortcuts - so that pairing resolves in favour of a shortcut behavior live mode can use.
fn normalize(mut settings: AppSettings) -> AppSettings {
    if settings.realtime.enabled && settings.hotkey.mode == "hold" {
        settings.hotkey.mode = "toggle".into();
    }
    settings
}

pub fn builtin_providers() -> Vec<ProviderManifest> {
    serde_json::from_str(include_str!("../catalog/providers.json"))
        .expect("validated provider catalogue")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncPayload {
    pub settings: AppSettings,
    pub dictionary: Vec<DictionaryTerm>,
    pub snippets: Vec<Snippet>,
    pub exported_at: i64,
}

#[derive(Clone)]
pub struct Store {
    path: PathBuf,
    config_path: PathBuf,
    provider_dir: PathBuf,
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
        let provider_dir = config_directory.join("providers");
        fs::create_dir_all(&provider_dir)?;
        let store = Self {
            path: data_directory.join("dictum.sqlite3"),
            config_path: config_directory.join("config.json"),
            provider_dir,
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
        transaction.execute_batch(
            "CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS dictionary (id INTEGER PRIMARY KEY, term TEXT NOT NULL UNIQUE COLLATE NOCASE, created_at INTEGER NOT NULL, source TEXT NOT NULL DEFAULT 'manual');
             CREATE TABLE IF NOT EXISTS snippets (id INTEGER PRIMARY KEY, trigger TEXT NOT NULL UNIQUE COLLATE NOCASE, expansion TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS history (id INTEGER PRIMARY KEY, text TEXT NOT NULL, raw_text TEXT, app_bundle TEXT, audio_ms INTEGER NOT NULL DEFAULT 0, cost_usd REAL NOT NULL DEFAULT 0, model TEXT NOT NULL DEFAULT '', created_at INTEGER NOT NULL);
             CREATE INDEX IF NOT EXISTS idx_history_created ON history(created_at DESC);"
        )?;
        let mut stmt = transaction.prepare("PRAGMA table_info(history)")?;
        let columns: Vec<String> = stmt
            .query_map([], |row| row.get(1))?
            .collect::<rusqlite::Result<_>>()?;
        drop(stmt);
        if !columns.iter().any(|c| c == "cost_known") {
            transaction.execute(
                "ALTER TABLE history ADD COLUMN cost_known INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
        }
        if !columns.iter().any(|c| c == "segments_json") {
            transaction.execute(
                "ALTER TABLE history ADD COLUMN segments_json TEXT NOT NULL DEFAULT '[]'",
                [],
            )?;
        }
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
            transaction.pragma_update(None, "user_version", 1)?;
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
        let raw = serde_json::to_string_pretty(settings)?;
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

    pub fn snippets(&self) -> Result<Vec<Snippet>> {
        let connection = self.connection()?;
        let mut statement = connection
            .prepare("SELECT id,trigger,expansion FROM snippets ORDER BY trigger COLLATE NOCASE")?;
        let items = statement
            .query_map([], |row| {
                Ok(Snippet {
                    id: row.get(0)?,
                    trigger: row.get(1)?,
                    expansion: row.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(items)
    }
    pub fn save_snippet(&self, id: Option<i64>, trigger: &str, expansion: &str) -> Result<()> {
        match id { Some(id) => self.connection()?.execute("UPDATE snippets SET trigger=?1, expansion=?2 WHERE id=?3", params![trigger, expansion, id])?, None => self.connection()?.execute("INSERT INTO snippets(trigger,expansion) VALUES(?1,?2) ON CONFLICT(trigger) DO UPDATE SET expansion=excluded.expansion", params![trigger, expansion])? };
        Ok(())
    }
    pub fn remove_snippet(&self, id: i64) -> Result<()> {
        self.connection()?
            .execute("DELETE FROM snippets WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn insert_history(
        &self,
        text: &str,
        raw_text: &str,
        app: Option<&str>,
        audio_ms: i64,
        cost: f64,
        model: &str,
    ) -> Result<()> {
        self.connection()?.execute("INSERT INTO history(text,raw_text,app_bundle,audio_ms,cost_usd,model,created_at) VALUES(?1,?2,?3,?4,?5,?6,unixepoch())", params![text, raw_text, app, audio_ms, cost, model])?;
        Ok(())
    }
    pub fn history_details(&self, details: &HistoryItem) -> Result<()> {
        self.connection()?.execute("INSERT INTO history(text,raw_text,app_bundle,audio_ms,cost_usd,model,created_at,cost_known,segments_json) VALUES(?1,?2,?3,?4,?5,?6,unixepoch(),?7,?8)",params![details.text,details.raw_text,details.app_bundle,details.audio_ms,details.cost_usd,details.model,details.cost_known,serde_json::to_string(&details.segments)?])?;
        Ok(())
    }
    pub fn history(&self, search: &str) -> Result<Vec<HistoryItem>> {
        let connection = self.connection()?;
        let pattern = format!("%{}%", search);
        let mut statement = connection.prepare("SELECT id,text,raw_text,app_bundle,audio_ms,cost_usd,model,created_at,cost_known,segments_json FROM history WHERE text LIKE ?1 ORDER BY created_at DESC LIMIT 1000")?;
        let items = statement
            .query_map([pattern], |row| {
                Ok(HistoryItem {
                    id: row.get(0)?,
                    text: row.get(1)?,
                    raw_text: row.get(2)?,
                    app_bundle: row.get(3)?,
                    audio_ms: row.get(4)?,
                    cost_usd: row.get(5)?,
                    model: row.get(6)?,
                    created_at: row.get(7)?,
                    cost_known: row.get(8)?,
                    segments: serde_json::from_str(&row.get::<_, String>(9)?).unwrap_or_default(),
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(items)
    }
    pub fn delete_history(&self, id: Option<i64>) -> Result<()> {
        if let Some(id) = id {
            self.connection()?
                .execute("DELETE FROM history WHERE id=?1", [id])?;
        } else {
            self.connection()?.execute("DELETE FROM history", [])?;
        }
        Ok(())
    }
    pub fn purge_history(&self, days: u32) -> Result<()> {
        self.connection()?.execute(
            "DELETE FROM history WHERE created_at < unixepoch() - (?1 * 86400)",
            [days],
        )?;
        Ok(())
    }

    pub fn save_provider(&self, manifest: &ProviderManifest) -> Result<()> {
        validate_manifest(manifest)?;
        anyhow::ensure!(
            !builtin_providers()
                .iter()
                .any(|provider| provider.id == manifest.id),
            "built-in provider identifiers are reserved"
        );
        fs::write(
            self.provider_dir.join(format!("{}.json", manifest.id)),
            serde_json::to_vec_pretty(manifest)?,
        )?;
        Ok(())
    }
    pub fn providers(&self) -> Result<Vec<ProviderManifest>> {
        let mut providers = builtin_providers();
        if let Ok(bytes) = fs::read(self.provider_dir.join("catalogue-cache.json")) {
            if let Ok(cached) = serde_json::from_slice::<Vec<ModelInfo>>(&bytes) {
                if let Some(provider) = providers.iter_mut().find(|p| p.id == "openrouter") {
                    for m in cached {
                        if !provider.models.contains(&m.id)
                            && m.id.len() < 180
                            && m.id
                                .chars()
                                .all(|c| c.is_ascii_alphanumeric() || "/.-_:".contains(c))
                        {
                            provider.models.push(m.id.clone());
                            provider.model_info.push(m);
                        }
                    }
                }
            }
        }
        for entry in fs::read_dir(&self.provider_dir)? {
            let path = entry?.path();
            if path.extension().and_then(|e| e.to_str()) == Some("json") {
                if let Ok(manifest) = serde_json::from_slice::<ProviderManifest>(&fs::read(path)?) {
                    if validate_manifest(&manifest).is_ok()
                        && !providers.iter().any(|provider| provider.id == manifest.id)
                    {
                        providers.push(manifest);
                    }
                }
            }
        }
        Ok(providers)
    }
    pub fn cache_catalogue(&self, models: &[ModelInfo]) -> Result<()> {
        let file = self.provider_dir.join("catalogue-cache.json");
        fs::write(file, serde_json::to_vec(models)?)?;
        Ok(())
    }
    pub fn provider(&self, id: &str) -> Result<ProviderManifest> {
        self.providers()?
            .into_iter()
            .find(|p| p.id == id)
            .context("unknown provider")
    }
    pub fn export_sync(&self) -> Result<SyncPayload> {
        Ok(SyncPayload {
            settings: self.settings()?,
            dictionary: self.dictionary()?,
            snippets: self.snippets()?,
            exported_at: chrono::Utc::now().timestamp(),
        })
    }
    pub fn import_sync(&self, payload: &SyncPayload) -> Result<()> {
        self.save_settings(&payload.settings)?;
        let mut connection = self.connection()?;
        let transaction = connection.transaction()?;
        transaction.execute("DELETE FROM dictionary", [])?;
        transaction.execute("DELETE FROM snippets", [])?;
        for item in &payload.dictionary {
            transaction.execute(
                "INSERT INTO dictionary(term,created_at,source) VALUES(?1,?2,?3)",
                params![item.term, item.created_at, item.source],
            )?;
        }
        for item in &payload.snippets {
            transaction.execute(
                "INSERT INTO snippets(trigger,expansion) VALUES(?1,?2)",
                params![item.trigger, item.expansion],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }
    pub fn path(&self) -> &Path {
        &self.path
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
        anyhow::ensure!(!settings.model.trim().is_empty(), "model is required");
        anyhow::ensure!(
            !settings.model.to_ascii_lowercase().contains("tts"),
            "text-to-speech models cannot transcribe audio"
        );
        anyhow::ensure!(
            !settings.history.store_audio,
            "audio persistence is not supported"
        );
        anyhow::ensure!(
            settings.history.retention_days > 0,
            "history retention must be positive"
        );
        let provider = self.provider(&settings.provider)?.effective(settings);
        if let Some(fallback) = &settings.fallback_provider {
            anyhow::ensure!(
                fallback != &settings.provider,
                "fallback must differ from primary provider"
            );
            let backup = self.provider(fallback)?.effective(settings);
            anyhow::ensure!(
                !provider.on_device() || backup.on_device() || settings.allow_cloud_fallback,
                "Allow cloud backup explicitly before sending local audio to another service"
            );
        }
        if let Some(id) = &settings.formatting.provider {
            self.provider(id)?;
        }
        anyhow::ensure!(
            matches!(settings.ui_language.as_str(), "auto" | "en" | "es")
                || (settings.settings_schema < settings_migration::CURRENT_SCHEMA
                    && settings.ui_language == "fr"),
            "unsupported interface language"
        );
        for endpoint in settings.provider_endpoints.values() {
            let parsed = url::Url::parse(endpoint)?;
            anyhow::ensure!(
                matches!(parsed.scheme(), "http" | "https")
                    && parsed.username().is_empty()
                    && parsed.password().is_none(),
                "server address must be HTTP(S) without credentials"
            );
        }
        if settings.realtime.enabled {
            let realtime = self.provider(&settings.realtime.provider)?;
            anyhow::ensure!(
                realtime.supports_live_model(&settings.realtime.model),
                "selected model does not support realtime"
            );
            anyhow::ensure!(
                !settings.realtime.model.trim().is_empty(),
                "realtime model is required"
            );
            // Live typing sends synthetic keystrokes while the user speaks. In hold-to-talk the
            // user is physically holding the shortcut's modifiers the whole time, so every
            // character would arrive as Ctrl/Shift+<key> and be swallowed or mangled. Rejected
            // here, not just hidden in the UI, so an edited config file or a synced settings
            // payload can't reintroduce the broken combination.
            anyhow::ensure!(
                settings.hotkey.mode != "hold",
                "live transcription needs a shortcut that isn't held down while you speak; choose press to start / stop, or double-tap right Shift"
            );
        }
        if provider.id == "local" || settings.realtime.provider == "local" {
            let url =
                url::Url::parse(&settings.local_endpoint).context("invalid local endpoint")?;
            anyhow::ensure!(
                matches!(url.scheme(), "http" | "https"),
                "local endpoint must use HTTP(S)"
            );
        }
        Ok(())
    }
    pub fn allows_batch_after_live(&self, settings: &AppSettings) -> Result<bool> {
        if !settings.realtime.enabled {
            return Ok(true);
        }
        let live = self
            .provider(&settings.realtime.provider)?
            .effective(settings);
        let batch = self.provider(&settings.provider)?.effective(settings);
        Ok(!live.on_device() || batch.on_device() || settings.allow_cloud_fallback)
    }
}

fn validate_manifest(manifest: &ProviderManifest) -> Result<()> {
    anyhow::ensure!(
        !manifest.id.is_empty()
            && manifest
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'),
        "invalid provider id"
    );
    if manifest.protocol == "native" {
        return Ok(());
    }
    let url = url::Url::parse(&manifest.base_url)?;
    anyhow::ensure!(
        matches!(url.scheme(), "http" | "https"),
        "provider URL must use HTTP(S)"
    );
    anyhow::ensure!(
        !manifest.models.is_empty(),
        "provider must advertise at least one model"
    );
    anyhow::ensure!(
        !manifest.name.trim().is_empty(),
        "provider name is required"
    );
    anyhow::ensure!(
        manifest.models.iter().all(|model| !model.trim().is_empty()),
        "provider models cannot be empty"
    );
    for path in [&manifest.transcription_path, &manifest.chat_path] {
        anyhow::ensure!(
            path.starts_with('/') && !path.contains("..") && !path.contains("://"),
            "provider paths must be absolute URL paths"
        );
    }
    Ok(())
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
            assert_eq!(version, 1);
            assert_eq!(store.dictionary().unwrap().len(), 3);
            for (id, term, created_at, source) in [
                (2_i64, "Tauri", 42_i64, "manual"),
                (5, "Claude Code", 43, "import"),
                (9, "Whisper", 44, "manual"),
            ] {
                let preserved: bool = connection.query_row(
                    "SELECT term = ?2 AND created_at = ?3 AND source = ?4 AND enabled = 1 AND note = ''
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
    fn defaults_are_private() {
        let s = AppSettings::default();
        assert!(!s.history.store_audio);
        assert!(s.zero_retention);
        assert_eq!(s.ui_language, "es");
    }
    #[test]
    fn local_backup_requires_explicit_cloud_consent_and_live_model_capability() {
        let (store, directory) = test_store();
        let mut settings = AppSettings {
            provider: "offline".into(),
            model: "whisper-small".into(),
            fallback_provider: Some("groq".into()),
            ..AppSettings::default()
        };
        assert!(store.validate_settings(&settings).is_err());
        settings.allow_cloud_fallback = true;
        assert!(store.validate_settings(&settings).is_ok());
        settings.realtime.enabled = true;
        settings.realtime.provider = "openai".into();
        settings.realtime.model = "whisper-1".into();
        settings.hotkey.mode = "toggle".into();
        assert!(store.validate_settings(&settings).is_err());
        settings.realtime.model = "gpt-live-transcribe".into();
        assert!(store.validate_settings(&settings).is_ok());
        settings.provider = "groq".into();
        settings.realtime.provider = "offline".into();
        settings.realtime.model = "nemotron-streaming".into();
        settings.allow_cloud_fallback = false;
        assert!(!store.allows_batch_after_live(&settings).unwrap());
        settings.allow_cloud_fallback = true;
        assert!(store.allows_batch_after_live(&settings).unwrap());
        fs::remove_dir_all(directory).unwrap();
    }
    #[test]
    fn old_settings_keep_formatting_preferences_and_history_charges_are_unknown() {
        let (store, directory) = test_store();
        let mut old = serde_json::to_value(AppSettings::default()).unwrap();
        old.as_object_mut().unwrap().remove("settingsSchema");
        old["onboardingComplete"] = serde_json::json!(true);
        old["provider"] = serde_json::json!("mistral");
        old["model"] = serde_json::json!("voxtral-mini-latest");
        old.as_object_mut().unwrap().remove("setupVerified");
        old.as_object_mut().unwrap().remove("uiLanguage");
        old.as_object_mut().unwrap().remove("liveCleanup");
        old["formatting"]
            .as_object_mut()
            .unwrap()
            .remove("provider");
        store
            .connection()
            .unwrap()
            .execute(
                "INSERT INTO settings(key,value) VALUES('app',?1)",
                [old.to_string()],
            )
            .unwrap();
        let settings = store.settings().unwrap();
        assert_eq!(settings.provider, "offline");
        assert_eq!(settings.live_cleanup, LiveCleanupSettings::default());
        assert_eq!(settings.formatting.provider.as_deref(), Some("mistral"));
        assert!(settings.setup_verified);
        store
            .insert_history("old", "old", None, 2000, 0.123, "old-model")
            .unwrap();
        assert!(!store.history("").unwrap()[0].cost_known);
        store
            .history_details(&HistoryItem {
                id: 0,
                text: "new".into(),
                raw_text: None,
                app_bundle: None,
                audio_ms: 2000,
                cost_usd: 0.01,
                cost_known: true,
                segments: vec![serde_json::json!({"start":1.2,"end":2.0})],
                model: "new-model".into(),
                created_at: 0,
            })
            .unwrap();
        let history = store.history("new").unwrap();
        assert!(history[0].cost_known);
        assert_eq!(history[0].segments[0]["start"], 1.2);
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn migrates_cloud_settings_once_with_an_installed_model_and_keeps_user_data() {
        let (store, directory) = test_store();
        for id in ["whisper-small", "parakeet-v3"] {
            let model = store.model_dir().join(id);
            fs::create_dir_all(&model).unwrap();
            fs::write(model.join("ready.json"), "{}").unwrap();
        }
        fs::write(&store.config_path, LEGACY_CLOUD).unwrap();
        let connection = store.connection().unwrap();
        connection
            .execute_batch(
                "INSERT INTO history(text, created_at) VALUES('old dictation', 42);
             INSERT INTO snippets(trigger, expansion) VALUES('sig', 'old signature');",
            )
            .unwrap();
        let provider_path = store.provider_dir.join("custom.json");
        fs::write(&provider_path, "{}").unwrap();

        let settings = store.settings().unwrap();
        assert_eq!(settings.provider, "offline");
        assert_eq!(settings.model, "parakeet-v3");
        assert_eq!(settings.fallback_provider, None);
        assert_eq!(settings.realtime.provider, "offline");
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
        assert_eq!(store.history("").unwrap()[0].text, "old dictation");
        assert_eq!(store.snippets().unwrap()[0].expansion, "old signature");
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
            assert_eq!(settings.history.retention_days, 30);
            assert!(settings.live_cleanup.enabled && settings.live_cleanup.paste_at_end);
            assert!(settings.live_cleanup.inline_draft);
            fs::remove_dir_all(directory).unwrap();
        }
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
    fn provider_ids_are_restricted() {
        let mut p = builtin_providers().remove(0);
        p.id = "../bad".into();
        assert!(validate_manifest(&p).is_err());
    }
    #[test]
    fn rejects_tts_audio_storage_and_builtin_provider_overrides() {
        let (store, directory) = test_store();
        let tts = AppSettings {
            model: "mistralai/voxtral-mini-tts-2603".into(),
            ..AppSettings::default()
        };
        assert!(store.save_settings(&tts).is_err());
        let audio = AppSettings {
            history: HistorySettings {
                store_audio: true,
                ..AppSettings::default().history
            },
            ..AppSettings::default()
        };
        assert!(store.save_settings(&audio).is_err());
        assert!(store.save_provider(&builtin_providers()[0]).is_err());
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn rejects_realtime_combined_with_hold_to_talk() {
        let (store, directory) = test_store();
        let base = AppSettings {
            realtime: RealtimeSettings {
                enabled: true,
                provider: "mistral".into(),
                model: "voxtral-mini-transcribe-realtime-2602".into(),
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
    fn settings_dictionary_snippets_and_history_round_trip_privately() {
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
        store
            .save_snippet(None, "my email", "me@example.com")
            .unwrap();
        assert_eq!(store.snippets().unwrap()[0].expansion, "me@example.com");
        store
            .insert_history("Hello", "hello", Some("Notion"), 900, 0.000_1, "mini")
            .unwrap();
        assert_eq!(
            store.history("Hell").unwrap()[0].app_bundle.as_deref(),
            Some("Notion")
        );

        let columns: Vec<String> = {
            let connection = store.connection().unwrap();
            let mut statement = connection.prepare("PRAGMA table_info(history)").unwrap();
            statement
                .query_map([], |row| row.get(1))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap()
        };
        assert!(!columns
            .iter()
            .any(|column| column.contains("audio") && column != "audio_ms"));

        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn retention_purge_removes_only_expired_history() {
        let (store, directory) = test_store();
        store
            .insert_history("new", "new", None, 1, 0.0, "mini")
            .unwrap();
        store
            .insert_history("old", "old", None, 1, 0.0, "mini")
            .unwrap();
        store
            .connection()
            .unwrap()
            .execute(
                "UPDATE history SET created_at = unixepoch() - (40 * 86400) WHERE text='old'",
                [],
            )
            .unwrap();
        store.purge_history(30).unwrap();
        let remaining = store.history("").unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].text, "new");
        fs::remove_dir_all(directory).unwrap();
    }
}
