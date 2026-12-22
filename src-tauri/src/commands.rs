use std::collections::HashMap;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Mutex,
};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio_util::sync::CancellationToken;

use crate::audio::{AudioDevice, AudioRecorder};
use crate::focus::{self, FocusedApp};
use crate::format::{self, FormatIntent, FormatProvider};
use crate::live_cleanup::{self, Preview, PreviewState, Ticket};
use crate::store::{AppSettings, DictionaryTerm, HistoryItem, ProviderManifest, Snippet, Store};
use crate::transcribe::{create_provider, TranscribeError, TranscribeOpts};
use crate::{autostart, hotkey, inject, keychain, sync, vocabulary};

pub struct AppState {
    pub store: Store,
    pub models: crate::transcribe::native::ModelManager,
    pub audio: AudioRecorder,
    pub command_mode: AtomicBool,
    pub busy: AtomicBool,
    pub paused: AtomicBool,
    pub target_app: Mutex<Option<FocusedApp>>,
    pub last_inserted: Mutex<Option<String>>,
    last_dictation: Mutex<Option<LastDictation>>,
    pub last_shortcut: Mutex<Option<Instant>>,
    pub realtime_final: Mutex<Option<String>>,
    pub realtime_done: Mutex<Option<tokio::sync::oneshot::Receiver<()>>>,
    pub realtime_live: Mutex<Option<String>>,
    /// Whether this dictation may type realtime text straight into the focused app. False in
    /// hold-to-talk mode: the user is physically holding the shortcut's modifiers (e.g.
    /// Ctrl+Shift) for as long as they speak, so every synthetic character we send arrives as
    /// Ctrl+Shift+<key> - swallowed as a shortcut or mangled into stray accented characters
    /// instead of inserted as text. Synthetically releasing a key the user is physically
    /// holding down doesn't work, so live typing is simply not possible in that mode.
    pub realtime_live_typing: AtomicBool,
    paste_polished_at_end: AtomicBool,
    /// Incremented once per dictation. A realtime session that is still draining when the next
    /// dictation begins would otherwise keep typing into it and overwrite the newer session's
    /// bookkeeping; each session captures the epoch it belongs to and goes silent once it no
    /// longer matches.
    pub dictation_epoch: AtomicU64,
    pub operation: Mutex<CancellationToken>,
    live_cleanup: Mutex<PreviewState>,
}

impl AppState {
    pub fn new(store: Store) -> Self {
        Self {
            models: crate::transcribe::native::ModelManager::new(store.model_dir()),
            store,
            audio: AudioRecorder::default(),
            command_mode: AtomicBool::new(false),
            busy: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            target_app: Mutex::new(None),
            last_inserted: Mutex::new(None),
            last_dictation: Mutex::new(None),
            last_shortcut: Mutex::new(None),
            realtime_final: Mutex::new(None),
            realtime_done: Mutex::new(None),
            realtime_live: Mutex::new(None),
            realtime_live_typing: AtomicBool::new(false),
            paste_polished_at_end: AtomicBool::new(false),
            dictation_epoch: AtomicU64::new(0),
            operation: Mutex::new(CancellationToken::new()),
            live_cleanup: Mutex::new(PreviewState::default()),
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapData {
    settings: AppSettings,
    /// Per provider, a masked preview of the stored key (e.g. "••••••••a1b2"), present only for
    /// providers that actually have one saved. Lets the UI show *which* key is in place instead
    /// of prompting as if none existed, without ever handing the secret back to the frontend.
    api_key_hints: HashMap<String, String>,
    devices: Vec<AudioDevice>,
    dictionary: Vec<DictionaryTerm>,
    snippets: Vec<Snippet>,
    providers: Vec<ProviderManifest>,
    version: &'static str,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DictationEvent<'a> {
    phase: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    level: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error_code: Option<&'a str>,
}

#[tauri::command]
pub fn bootstrap(state: State<'_, AppState>) -> Result<BootstrapData, String> {
    let settings = state.store.settings().map_err(display)?;
    let providers = state.store.providers().map_err(display)?;
    let api_key_hints = providers
        .iter()
        .filter_map(|provider| {
            keychain::get(&provider.id)
                .ok()
                .flatten()
                .map(|key| (provider.id.clone(), mask_api_key(&key)))
        })
        .collect();
    Ok(BootstrapData {
        settings,
        api_key_hints,
        devices: AudioRecorder::devices().unwrap_or_default(),
        dictionary: state.store.dictionary().map_err(display)?,
        snippets: state.store.snippets().map_err(display)?,
        providers,
        version: env!("CARGO_PKG_VERSION"),
    })
}

#[tauri::command]
pub fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<(), String> {
    if state.audio.is_active() || state.busy.load(Ordering::SeqCst) {
        return Err("Finish or cancel your dictation before changing settings.".into());
    }
    let previous = state.store.settings().map_err(display)?;
    state.store.validate_settings(&settings).map_err(display)?;
    hotkey::check_available(&app, &previous, &settings.hotkey.combo).map_err(display)?;
    hotkey::check_available(&app, &previous, &settings.command_hotkey).map_err(display)?;
    if let Err(error) = hotkey::register(&app, &settings) {
        let _ = hotkey::register(&app, &previous);
        return Err(display(error));
    }
    let autostart_changed = settings.autostart != previous.autostart;
    if autostart_changed {
        let autostart = if settings.autostart {
            autostart::enable()
        } else {
            autostart::disable()
        };
        if let Err(error) = autostart {
            let _ = hotkey::register(&app, &previous);
            return Err(display(error));
        }
    }
    if let Err(error) = state.store.save_settings(&settings) {
        let _ = hotkey::register(&app, &previous);
        if autostart_changed {
            let _ = if previous.autostart {
                autostart::enable()
            } else {
                autostart::disable()
            };
        }
        return Err(display(error));
    }
    if settings.live_cleanup != previous.live_cleanup
        || settings.realtime.enabled != previous.realtime.enabled
        || settings.realtime.provider != previous.realtime.provider
        || settings.realtime.model != previous.realtime.model
    {
        invalidate_live_cleanup(&app, &state);
    }
    state
        .store
        .purge_history(settings.history.retention_days)
        .map_err(display)?;
    Ok(())
}

#[tauri::command]
pub fn save_api_key(provider: String, api_key: String) -> Result<(), String> {
    keychain::set(&provider, &api_key).map_err(display)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionCheck {
    status: String,
    message: String,
}
#[tauri::command]
pub async fn validate_api_key(
    state: State<'_, AppState>,
    provider: String,
    api_key: Option<String>,
    endpoint: Option<String>,
    model: Option<String>,
) -> Result<ConnectionCheck, String> {
    let settings = state.store.settings().map_err(display)?;
    let mut manifest = state
        .store
        .provider(&provider)
        .map_err(display)?
        .effective(&settings);
    if let Some(endpoint) = endpoint {
        let u = url::Url::parse(&endpoint).map_err(display)?;
        if !matches!(u.scheme(), "http" | "https")
            || !u.username().is_empty()
            || u.password().is_some()
        {
            return Err("Enter an HTTP(S) server address without credentials.".into());
        }
        manifest.base_url = endpoint.trim_end_matches('/').into();
    }
    if manifest.protocol == "native" {
        crate::transcribe::native::prepare(
            state.store.model_dir(),
            model.unwrap_or(settings.model),
        )
        .await
        .map_err(display)?;
        return Ok(ConnectionCheck {
            status: "ready".into(),
            message: "The local model is ready.".into(),
        });
    }
    let key = api_key.or_else(|| keychain::get(&provider).ok().flatten());
    if manifest.requires_api_key && key.as_deref().is_none_or(str::is_empty) {
        return Err("Enter your API key first.".into());
    }
    let path = manifest.validation_path.as_deref().unwrap_or("/models");
    if path.is_empty() {
        return Ok(ConnectionCheck {
            status: "saved".into(),
            message: "Connection saved. Your first dictation will verify access.".into(),
        });
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(display)?;
    let service = crate::transcribe::HttpTranscriptionProvider::new(manifest.clone(), key);
    let response = service
        .check_request(client.get(format!("{}{}", manifest.base_url, path)))
        .send()
        .await
        .map_err(|_| {
            "Could not reach the service. Check your connection and server address.".to_owned()
        })?;
    if matches!(response.status().as_u16(), 401 | 403) {
        return Err("API key rejected. Check the key and account permissions.".into());
    }
    if !response.status().is_success() {
        return Err(format!(
            "The service returned HTTP {}. Your first dictation can test a restricted key.",
            response.status().as_u16()
        ));
    }
    Ok(ConnectionCheck {
        status: "authenticated".into(),
        message: "Key accepted. The dictation test will check inference access and credits.".into(),
    })
}

#[tauri::command]
pub fn list_local_models(
    state: State<'_, AppState>,
) -> Vec<crate::transcribe::native::ModelStatus> {
    state.models.list()
}
#[tauri::command]
pub async fn download_local_model(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    state
        .models
        .download(&id, |progress| {
            let _ = app.emit("model:progress", progress);
        })
        .await
        .map_err(display)
}
#[tauri::command]
pub fn pause_local_model(state: State<'_, AppState>, id: String) {
    state.models.pause(&id);
}
#[tauri::command]
pub async fn import_local_model(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    path: String,
) -> Result<(), String> {
    state
        .models
        .import(&id, path.into(), |progress| {
            let _ = app.emit("model:progress", progress);
        })
        .await
        .map_err(display)
}
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalHardware {
    ram_gb: u64,
    cpu_threads: usize,
    model_directory: String,
}
#[tauri::command]
pub fn local_hardware(state: State<'_, AppState>) -> LocalHardware {
    #[cfg(windows)]
    let ram_gb = {
        use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut memory = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        if unsafe { GlobalMemoryStatusEx(&mut memory) }.is_ok() {
            (memory.ullTotalPhys + (1 << 30) - 1) >> 30
        } else {
            0
        }
    };
    #[cfg(not(windows))]
    let ram_gb = 0;
    LocalHardware {
        ram_gb,
        cpu_threads: std::thread::available_parallelism().map_or(1, usize::from),
        model_directory: state.models.root.display().to_string(),
    }
}
#[tauri::command]
pub fn delete_local_model(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let settings = state.store.settings().map_err(display)?;
    if (settings.provider == "offline" && settings.model == id)
        || (settings.realtime.enabled
            && settings.realtime.provider == "offline"
            && settings.realtime.model == id)
    {
        return Err("Choose another model before removing the active model.".into());
    }
    state.models.delete(&id).map_err(display)
}
#[tauri::command]
pub async fn refresh_provider_catalog(
    state: State<'_, AppState>,
) -> Result<Vec<ProviderManifest>, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(display)?;
    let response = client
        .get("https://openrouter.ai/api/v1/models?output_modalities=transcription")
        .send()
        .await
        .map_err(|_| {
            "The catalogue is unavailable. Your saved models remain available.".to_owned()
        })?;
    if !response.status().is_success() {
        return Err("The catalogue is unavailable. Try again later.".into());
    }
    let body: serde_json::Value = response.json().await.map_err(display)?;
    let mut providers = state.store.providers().map_err(display)?;
    if let Some(provider) = providers.iter_mut().find(|p| p.id == "openrouter") {
        for item in body["data"]
            .as_array()
            .ok_or("The service returned an invalid catalogue.")?
        {
            let Some(id) = item["id"].as_str() else {
                continue;
            };
            if id.len() > 180
                || !id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "/.-_:".contains(c))
            {
                continue;
            }
            if !provider.models.iter().any(|m| m == id) {
                provider.models.push(id.into());
                provider.model_info.push(crate::store::ModelInfo {
                    id: id.into(),
                    name: item["name"].as_str().unwrap_or(id).into(),
                    languages: Vec::new(),
                    live: false,
                    recommended: false,
                });
            }
        }
    }
    if let Some(p) = providers.iter().find(|p| p.id == "openrouter") {
        state
            .store
            .cache_catalogue(&p.model_info)
            .map_err(display)?;
    }
    Ok(providers)
}

/// Opens a microphone purely to show its live signal level, so the user can confirm a device
/// works before relying on it. Takes the device explicitly rather than reading saved settings:
/// in Settings the microphone dropdown may have been changed but not saved yet, and the whole
/// point is to test the one being considered. Nothing is transcribed or inserted - the audio is
/// discarded by `stop_mic_test`.
#[tauri::command]
pub fn start_mic_test(
    app: AppHandle,
    state: State<'_, AppState>,
    device_id: Option<String>,
) -> Result<(), String> {
    if state.audio.is_active() {
        return Err("stop the current dictation before testing the microphone".into());
    }
    state
        .audio
        .start(app, device_id.as_deref(), false, None)
        .map_err(display)
}

#[tauri::command]
pub fn stop_mic_test(state: State<'_, AppState>) {
    state.audio.cancel();
}

#[tauri::command]
pub fn set_autostart(enabled: bool) -> Result<(), String> {
    if enabled {
        autostart::enable()
    } else {
        autostart::disable()
    }
    .map_err(display)
}

#[tauri::command]
pub fn check_hotkey(
    app: AppHandle,
    state: State<'_, AppState>,
    combo: String,
) -> Result<(), String> {
    hotkey::check_available(&app, &state.store.settings().map_err(display)?, &combo)
        .map_err(display)
}

#[tauri::command]
pub fn start_recording(
    app: AppHandle,
    state: State<'_, AppState>,
    command_mode: bool,
) -> Result<(), String> {
    start(&app, &state, command_mode).map_err(|error| {
        emit_error(&app, "microphone", &error.to_string());
        display(error)
    })
}

pub fn start(app: &AppHandle, state: &AppState, command_mode: bool) -> Result<()> {
    if state.paused.load(Ordering::SeqCst) {
        anyhow::bail!("Dictum is paused from the tray");
    }
    if state.busy.swap(false, Ordering::SeqCst) {
        state.operation.lock().unwrap().cancel();
    }
    if state.audio.is_active() {
        return Ok(());
    }
    if state.live_cleanup.lock().unwrap().begin() {
        notify_live_cleanup(app);
    }
    *state.operation.lock().unwrap() = CancellationToken::new();
    let settings = state.store.settings()?;
    let target = focus::current();
    *state.target_app.lock().unwrap() = Some(target.clone());
    state.command_mode.store(command_mode, Ordering::SeqCst);
    *state.realtime_final.lock().unwrap() = None;
    *state.realtime_done.lock().unwrap() = None;
    *state.realtime_live.lock().unwrap() = None;
    // Live typing needs a shortcut mode that leaves no key held while the user speaks; in
    // hold-to-talk the held Ctrl/Shift turn every character we type into a shortcut. There,
    // fall back to previewing in the HUD and inserting once at the end (which also keeps AI
    // formatting, unavailable on the live path).
    let paste_polished = should_paste_polished(
        command_mode,
        settings.realtime.enabled,
        &settings.realtime.provider,
        &settings.provider,
        settings.live_cleanup.enabled && settings.live_cleanup.paste_at_end,
    );
    state
        .paste_polished_at_end
        .store(paste_polished, Ordering::SeqCst);
    // Batch Whisper has no live stream: nothing is typed until the polished text is inserted.
    let live_typing = !command_mode
        && settings.realtime.enabled
        && settings.hotkey.mode != "hold"
        && (!paste_polished || settings.live_cleanup.inline_draft);
    state
        .realtime_live_typing
        .store(live_typing, Ordering::SeqCst);
    let epoch = state.dictation_epoch.fetch_add(1, Ordering::SeqCst) + 1;
    let live_tx = if settings.realtime.enabled {
        let (tx, rx) = tokio::sync::mpsc::channel(128);
        let (done_tx, done_rx) = tokio::sync::oneshot::channel();
        *state.realtime_done.lock().unwrap() = Some(done_rx);
        let provider = settings.realtime.provider.clone();
        let endpoint = state
            .store
            .provider(&provider)?
            .effective(&settings)
            .base_url;
        let key = keychain::get(&provider)?;
        let model = settings.realtime.model.clone();
        let realtime_app = app.clone();
        let cancellation = state.operation.lock().unwrap().clone();
        tauri::async_runtime::spawn(async move {
            run_realtime(
                realtime_app,
                provider,
                endpoint,
                model,
                key,
                rx,
                done_tx,
                epoch,
                cancellation,
            )
            .await;
        });
        Some(tx)
    } else {
        None
    };
    state.audio.start(
        app.clone(),
        settings.microphone_id.as_deref(),
        settings.whisper_mode,
        live_tx,
    )?;
    if paste_polished {
        let model = settings.live_cleanup.model;
        tauri::async_runtime::spawn(async move { live_cleanup::prepare(&model).await });
    }
    show_recording_overlay(app, target, epoch);
    emit(
        app,
        serde_json::json!({"phase": "listening", "level": 0.0, "recordingStarted": true}),
    );
    let _ = app.emit("recording:start", ());
    Ok(())
}

#[tauri::command]
pub async fn stop_recording(app: AppHandle) -> Result<(), String> {
    stop_pipeline(app).await.map_err(display)
}

pub async fn stop_pipeline(app: AppHandle) -> Result<()> {
    let state = app.state::<AppState>();
    if !state.audio.is_active() {
        return Ok(());
    }
    let epoch = state.dictation_epoch.load(Ordering::SeqCst);
    let cleanup_ticket = state.live_cleanup.lock().unwrap().ticket();
    let _ = app.emit("recording:stop", ());
    let capture = match state.audio.stop() {
        Ok(capture) => capture,
        Err(error) => {
            if state.dictation_epoch.load(Ordering::SeqCst) == epoch {
                emit_error(&app, "empty_audio", &error.to_string());
                hide_overlay_later(app.clone(), 1800, epoch);
            }
            return Err(error);
        }
    };
    if state.dictation_epoch.load(Ordering::SeqCst) != epoch
        || state.busy.swap(true, Ordering::SeqCst)
    {
        return Ok(());
    }
    emit(
        &app,
        DictationEvent {
            phase: "transcribing",
            level: None,
            message: Some("Turning speech into text"),
            text: None,
            error_code: None,
        },
    );
    let result = process_capture(&app, capture, cleanup_ticket).await;
    if state.dictation_epoch.load(Ordering::SeqCst) != epoch {
        return Ok(());
    }
    if let Ok(dictation) = &result {
        *state.last_dictation.lock().unwrap() = Some(dictation.clone());
        let _ = app.emit_to("main", "last-dictation", dictation);
    }
    state.busy.store(false, Ordering::SeqCst);
    match &result {
        Ok(dictation) => {
            let ready_to_copy = matches!(
                state.live_cleanup.lock().unwrap().preview.as_ref(),
                Some(
                    Preview::Unpasted { .. }
                        | Preview::Original {
                            inserted: false,
                            ..
                        }
                )
            );
            emit(
                &app,
                serde_json::json!({
                    "phase": "result",
                    "message": ready_to_copy.then_some("Text copied. Paste it with Ctrl+V"),
                    "text": &dictation.final_text,
                    "polished": dictation.polished,
                }),
            );
            let linger_ms = if ready_to_copy { 4000 } else { 1500 };
            hide_overlay_later(app.clone(), linger_ms, epoch);
        }
        Err(error)
            if error
                .downcast_ref::<TranscribeError>()
                .is_some_and(|error| matches!(error, TranscribeError::Cancelled)) =>
        {
            set_overlay_visible(&app, false, None);
        }
        Err(error) => {
            emit_error(
                &app,
                error
                    .downcast_ref::<TranscribeError>()
                    .map_or("pipeline_error", TranscribeError::code),
                &error.to_string(),
            );
            hide_overlay_later(app.clone(), 2800, epoch);
        }
    }
    result.map(|_| ())
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LastDictation {
    raw: String,
    corrected: String,
    final_text: String,
    applied: Vec<vocabulary::Applied>,
    polished: bool,
    inserted: bool,
    at: i64,
}

impl LastDictation {
    fn new(
        raw: String,
        fixed: vocabulary::Outcome,
        final_text: String,
        polished: bool,
        inserted: bool,
    ) -> Self {
        Self {
            raw,
            corrected: fixed.text,
            final_text,
            applied: fixed.applied,
            polished,
            inserted,
            at: chrono::Utc::now().timestamp(),
        }
    }
}

#[tauri::command]
pub fn get_last_dictation(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> Option<LastDictation> {
    if window.label() != "main" {
        return None;
    }
    state.last_dictation.lock().unwrap().clone()
}

async fn process_capture(
    app: &AppHandle,
    capture: crate::audio::AudioCapture,
    cleanup_ticket: Ticket,
) -> Result<LastDictation> {
    let started = Instant::now();
    let state = app.state::<AppState>();
    let settings = state.store.settings()?;
    let cancellation = state.operation.lock().unwrap().clone();
    let paste_polished = state.paste_polished_at_end.load(Ordering::SeqCst);
    let target = state
        .target_app
        .lock()
        .unwrap()
        .clone()
        .unwrap_or_else(focus::current);
    let entries = vocabulary::repo::list(&state.store)?;
    let dictionary = enabled_terms(&entries);
    let manifest = state
        .store
        .provider(&settings.provider)?
        .effective(&settings);
    let api_key = keychain::get(&settings.provider)?;
    let provider = create_provider(
        manifest.clone(),
        api_key.clone(),
        None,
        state.store.model_dir(),
    );
    let options = TranscribeOpts {
        model: settings.model.clone(),
        language: (settings.language != "auto").then(|| settings.language.clone()),
        biasing: dictionary.clone(),
        zero_retention: settings.zero_retention,
        cancellation: cancellation.clone(),
        intonation_questions: settings.realtime.intonation_questions,
    };
    if settings.realtime.enabled {
        // Wait for the realtime session to signal it's done (final transcript, error, or
        // exhausted reconnects) rather than a fixed guess. Bounded so a hung connection
        // can't stall the dictation indefinitely - it just falls back to batch transcription.
        let done_rx = state.realtime_done.lock().unwrap().take();
        if let Some(done_rx) = done_rx {
            let _ = tokio::time::timeout(Duration::from_secs(15), done_rx).await;
        }
    }
    let realtime_text = state
        .realtime_final
        .lock()
        .unwrap()
        .take()
        .filter(|_| capture.realtime_complete);
    let mut raw_parts = Vec::new();
    let mut cost = 0.0;
    let mut cost_known = true;
    let mut segments = Vec::new();
    let mut history_model = settings.model.clone();
    if let Some(text) = realtime_text.filter(|text| !text.trim().is_empty()) {
        raw_parts.push(text);
        history_model = settings.realtime.model.clone();
        cost_known = state
            .store
            .provider(&settings.realtime.provider)?
            .effective(&settings)
            .on_device();
    }
    let used_realtime = !raw_parts.is_empty();
    if paste_polished {
        state.realtime_live_typing.store(false, Ordering::SeqCst);
    }
    let chunks = if raw_parts.is_empty() {
        capture.chunks.as_slice()
    } else {
        &[]
    };
    if !chunks.is_empty() {
        anyhow::ensure!(state.store.allows_batch_after_live(&settings)?, "Local live transcription failed. Cloud backup is disabled; choose a local batch model or explicitly allow cloud backup in Settings.");
        if manifest.requires_api_key && api_key.is_none() {
            anyhow::bail!(TranscribeError::InvalidKey);
        }
    }
    // Transcribe every part concurrently instead of awaiting them one at a time - a long
    // dictation with several parts no longer takes N times as long as a single request.
    // The "part X of Y" progress wording is intentionally gone: the caller already shows
    // "Turning speech into text" once, and the user shouldn't need to know internally that
    // their recording was split at all.
    let concurrency = std::sync::Arc::new(tokio::sync::Semaphore::new(if manifest.on_device() {
        1
    } else {
        3
    }));
    let outcomes = futures_util::future::join_all(chunks.iter().map(|chunk| {
        let options = &options;
        let cancellation = &cancellation;
        let provider = provider.as_ref();
        let state = &state;
        let settings = &settings;
        let concurrency = concurrency.clone();
        async move {
            let _permit = tokio::select! { _ = cancellation.cancelled() => return Err(anyhow::Error::new(TranscribeError::Cancelled)), permit = concurrency.acquire_owned() => permit? };
            let primary = tokio::select! { _ = cancellation.cancelled() => return Err(TranscribeError::Cancelled.into()), result = provider.transcribe(chunk, options) => result };
            match primary {
                Ok(value) => Ok((value, settings.model.clone(), settings.provider.clone())),
                Err(primary_error) => {
                    if let Some(fallback_id) = &settings.fallback_provider {
                        let fallback_manifest = state.store.provider(fallback_id)?.effective(settings);
                        let fallback_key = keychain::get(fallback_id)?;
                        if fallback_manifest.requires_api_key && fallback_key.is_none() {
                            return Err(anyhow::Error::new(primary_error)
                                .context("transcription part failed"));
                        }
                        let fallback_model = settings.provider_models.get(fallback_id).or_else(|| fallback_manifest
                            .models
                            .iter()
                            .find(|model| *model == &settings.model))
                            .or_else(|| fallback_manifest.models.first())
                            .context("fallback provider has no model")?
                            .clone();
                        let fallback = create_provider(
                            fallback_manifest,
                            fallback_key,
                            None,
                            state.store.model_dir(),
                        );
                        let mut fallback_options = options.clone();
                        fallback_options.model = fallback_model.clone();
                        let transcript = tokio::select! { _ = cancellation.cancelled() => return Err(TranscribeError::Cancelled.into()), result = fallback.transcribe(chunk, &fallback_options) => result };
                        let transcript = transcript.map_err(|_| {
                            anyhow::Error::new(primary_error)
                                .context("transcription part failed")
                        })?;
                        emit(
                            app,
                            DictationEvent {
                                phase: "transcribing",
                                level: None,
                                message: Some("Switched to your backup provider"),
                                text: None,
                                error_code: None,
                            },
                        );
                        Ok((transcript, fallback_model, fallback_id.clone()))
                    } else {
                        Err(anyhow::Error::new(primary_error).context("transcription part failed"))
                    }
                }
            }
        }
    }))
    .await;
    let mut offset = 0.0;
    for (outcome, chunk) in outcomes.into_iter().zip(chunks.iter()) {
        let (transcript, billed_model, _billed_provider) = outcome?;
        cost_known &= transcript.cost_usd.is_some();
        cost += transcript.cost_usd.unwrap_or(0.0);
        segments.extend(transcript.segments.into_iter().map(|mut segment| {
            if let Some(object) = segment.as_object_mut() {
                object.insert("chunkOffsetSeconds".into(), serde_json::json!(offset));
            }
            segment
        }));
        offset += chunk.duration_ms as f64 / 1000.0;
        raw_parts.push(transcript.text);
        history_model = billed_model;
    }
    let (raw, fixed) = correct_transcript(&raw_parts, &entries);
    let keep_inserted = |text: &str| -> Result<()> {
        *state.last_inserted.lock().unwrap() = Some(text.to_owned());
        if settings.history.enabled {
            state.store.history_details(&HistoryItem {
                id: 0,
                text: text.to_owned(),
                raw_text: Some(raw.clone()),
                app_bundle: Some(target.name.clone()),
                audio_ms: capture.duration_ms as i64,
                cost_usd: cost,
                cost_known,
                segments: segments.clone(),
                model: history_model.clone(),
                created_at: 0,
            })?;
            state.store.purge_history(settings.history.retention_days)?;
        }
        Ok(())
    };
    if paste_polished {
        let cleanup_started = Instant::now();
        if !publish_live_cleanup(app, &cleanup_ticket, Preview::Pending) {
            return Err(TranscribeError::Cancelled.into());
        }
        emit(
            app,
            DictationEvent {
                phase: "formatting",
                level: None,
                message: Some("Polishing your words"),
                text: None,
                error_code: None,
            },
        );
        let result = tokio::select! {
            biased;
            _ = cancellation.cancelled() => return Err(TranscribeError::Cancelled.into()),
            _ = cleanup_ticket.cancellation.cancelled() => return Err(TranscribeError::Cancelled.into()),
            result = live_cleanup::clean(&settings.live_cleanup.model, &fixed.text, &dictionary) => result,
        };
        // If polish fails, add capitals and punctuation to the corrected transcript.
        let (cleanup, failure) = match result {
            Ok(cleanup) => (cleanup, None),
            Err(error) => (
                format::finalize_without_model(&fixed.text, &dictionary),
                Some(live_cleanup::failure_code(&error)),
            ),
        };
        let polished = cleanup.polished();
        let (units_total, units_polished) = (cleanup.units_total, cleanup.units_polished);
        let reject_reason = failure.or(cleanup.reason).unwrap_or("none");
        let text = cleanup.text;
        let cleanup_ms = cleanup_started.elapsed().as_millis();
        let modifiers_released = tokio::select! {
            biased;
            _ = cancellation.cancelled() => return Err(TranscribeError::Cancelled.into()),
            _ = cleanup_ticket.cancellation.cancelled() => return Err(TranscribeError::Cancelled.into()),
            released = inject::wait_for_modifiers_to_release() => released,
        };
        if cleanup_ticket.cancellation.is_cancelled() || cancellation.is_cancelled() {
            return Err(TranscribeError::Cancelled.into());
        }
        let target_focused = target.still_focused();
        let may_insert = !text.is_empty() && modifiers_released && target_focused;
        let draft = state.realtime_live.lock().unwrap().take();
        let inserted = match draft {
            Some(draft) if draft == text => true,
            Some(draft) if may_insert => {
                let target = target.clone();
                let text = text.clone();
                let cancelled = cancellation.clone();
                let cleanup_cancelled = cleanup_ticket.cancellation.clone();
                let budget = Duration::from_millis(1400);
                let deadline = Instant::now() + budget;
                let edit = tokio::task::spawn_blocking(move || {
                    inject::replace_verified_draft(&draft, &text, || {
                        Instant::now() < deadline
                            && !cancelled.is_cancelled()
                            && !cleanup_cancelled.is_cancelled()
                            && target.still_focused()
                    })
                });
                matches!(tokio::time::timeout(budget, edit).await, Ok(Ok(Ok(true))))
            }
            Some(_) => false,
            None => may_insert && inject::type_only(&text).is_ok(),
        };
        if std::env::var_os("DICTUM_LOCAL_TIMINGS").is_some() {
            eprintln!(
                "local dictation: realtime={used_realtime} recognize_ms={} cleanup_ms={cleanup_ms} polished={polished} units_total={units_total} units_polished={units_polished} reject_reason={reject_reason} target_focused={target_focused} modifiers_released={modifiers_released} inserted={inserted}",
                cleanup_started.duration_since(started).as_millis(),
            );
        }
        let preview = if !polished {
            Preview::Original {
                text: text.clone(),
                inserted,
            }
        } else if inserted {
            Preview::Ready { text: text.clone() }
        } else {
            Preview::Unpasted { text: text.clone() }
        };
        publish_live_cleanup(app, &cleanup_ticket, preview);
        if inserted {
            keep_inserted(&text)?;
        } else if !text.is_empty() {
            // The user switched windows while we were processing: never type into whatever
            // has focus now, but leave the text on the clipboard so Ctrl+V recovers it.
            let _ = inject::copy(&text);
        }
        return Ok(LastDictation::new(raw, fixed, text, polished, inserted));
    }
    let live_typed = state.realtime_live.lock().unwrap().take();
    match (&live_typed, used_realtime) {
        // Realtime already typed a draft at the cursor. Apply the final correction once.
        // Legacy AI formatting and snippets are unavailable on this path.
        (Some(live), true) => {
            let text = fixed.text.clone();
            if live != &text {
                inject::live_update(live, &text)?;
            }
            keep_inserted(&text)?;
            if settings.live_cleanup.enabled
                && settings.realtime.enabled
                && settings.realtime.provider == "offline"
            {
                spawn_live_cleanup(
                    app,
                    cleanup_ticket,
                    settings.live_cleanup.model,
                    text.clone(),
                    dictionary,
                );
            }
            return Ok(LastDictation::new(raw, fixed, text, false, true));
        }
        // Realtime typed a partial transcript live, then failed before finishing, so `raw` came
        // from batch transcription instead and doesn't match what's on screen. Remove the stale
        // partial text and let the normal path insert the complete result, rather than leaving
        // the document short while history records the full sentence.
        (Some(live), false) => {
            let _ = inject::live_update(live, "");
        }
        _ => {}
    }
    let snippets: Vec<_> = state
        .store
        .snippets()?
        .into_iter()
        .map(|s| (s.trigger, s.expansion))
        .collect();
    let (expanded, snippet_fired) = format::expand_snippets(&fixed.text, &snippets);
    // When a snippet fires and verbatim insertion is enabled, insert the expansion exactly as
    // configured — skip AI formatting so it can't reword an email, signature, or code block.
    let skip_formatting = snippet_fired && settings.snippets_verbatim;
    let formatter = settings
        .formatting
        .provider
        .as_deref()
        .unwrap_or(&settings.provider);
    let format_manifest = state.store.provider(formatter)?.effective(&settings);
    let format_key = keychain::get(formatter)?;
    let command_mode = state.command_mode.swap(false, Ordering::SeqCst);
    anyhow::ensure!(
        !command_mode || format_manifest.protocol != "native",
        "Choose an AI clean-up service in Settings before using voice commands."
    );
    let mut replace_previous = None;
    let final_text = if command_mode {
        let assistant = expanded.to_lowercase().starts_with("ask dictum")
            || expanded.to_lowercase().starts_with("answer ");
        let previous = if assistant {
            None
        } else {
            Some(
                state
                    .last_inserted
                    .lock()
                    .unwrap()
                    .clone()
                    .context("there is no previous dictation to transform")?,
            )
        };
        replace_previous = previous.clone();
        emit(
            app,
            DictationEvent {
                phase: "formatting",
                level: None,
                message: Some(if assistant {
                    "Answering your question"
                } else {
                    "Applying voice command"
                }),
                text: None,
                error_code: None,
            },
        );
        let intent = if assistant {
            FormatIntent::Assistant
        } else {
            FormatIntent::Command {
                instruction: &expanded,
                previous: previous.as_deref().expect("previous text was checked"),
            }
        };
        let formatter_input = if assistant {
            format::assistant_query(&expanded)
        } else {
            &expanded
        };
        tokio::select! { _ = cancellation.cancelled() => return Err(TranscribeError::Cancelled.into()), result = format::format_text(
            formatter_input,
            &target.context,
            &dictionary,
            &settings.formatting,
            FormatProvider { manifest: &format_manifest, api_key: format_key.as_deref(), zero_retention: settings.zero_retention },
            intent,
        ) => result? }
    } else if settings.formatting.enabled
        && !skip_formatting
        && format_manifest.protocol != "native"
    {
        emit(
            app,
            DictationEvent {
                phase: "formatting",
                level: None,
                message: Some("Polishing your words"),
                text: None,
                error_code: None,
            },
        );
        tokio::select! { _ = cancellation.cancelled() => return Err(TranscribeError::Cancelled.into()), result = format::format_text(
            &expanded,
            &target.context,
            &dictionary,
            &settings.formatting,
            FormatProvider { manifest: &format_manifest, api_key: format_key.as_deref(), zero_retention: settings.zero_retention },
            FormatIntent::Dictation,
        ) => result.unwrap_or(expanded.clone()) }
    } else {
        expanded
    };
    if cancellation.is_cancelled() {
        return Err(TranscribeError::Cancelled.into());
    }
    if let Some(previous) = replace_previous {
        inject::replace_previous(&final_text, &previous, &settings.injection)?;
    } else {
        inject::inject(&final_text, &settings.injection)?;
    }
    keep_inserted(&final_text)?;
    Ok(LastDictation::new(raw, fixed, final_text, false, true))
}

/// The local Ollama polish runs for on-device dictation only: live (realtime provider "offline")
/// or batch (realtime off, local batch provider "offline"). Never for cloud providers.
fn should_paste_polished(
    command_mode: bool,
    realtime_enabled: bool,
    realtime_provider: &str,
    batch_provider: &str,
    cleanup_at_end: bool,
) -> bool {
    let local = if realtime_enabled {
        realtime_provider == "offline"
    } else {
        batch_provider == "offline"
    };
    !command_mode && local && cleanup_at_end
}

fn enabled_terms(entries: &[vocabulary::Entry]) -> Vec<String> {
    entries
        .iter()
        .filter(|entry| entry.enabled)
        .map(|entry| entry.term.clone())
        .collect()
}

fn correct_transcript(
    parts: &[String],
    entries: &[vocabulary::Entry],
) -> (String, vocabulary::Outcome) {
    let raw = combine_transcript_parts(parts);
    let fixed = vocabulary::apply(&raw, entries);
    (raw, fixed)
}

fn combine_transcript_parts(parts: &[String]) -> String {
    parts
        .iter()
        .map(|part| part.trim())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

const REALTIME_MAX_ATTEMPTS: u8 = 3;
// The HUD is a small, fixed-size window; keep a server error readable within it instead of
// letting a long validation-error payload overflow past its bounds.
const REALTIME_ERROR_PREVIEW_CHARS: usize = 150;

fn append_realtime_text(state: &AppState, transcript: &str) {
    if state.paste_polished_at_end.load(Ordering::SeqCst) {
        if !state
            .target_app
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(FocusedApp::still_focused)
        {
            state.realtime_live_typing.store(false, Ordering::SeqCst);
            return;
        }
        if inject::modifiers_held() {
            return;
        }
    }

    let mut live = state.realtime_live.lock().unwrap();
    let previous = live.as_deref().unwrap_or_default();
    if let Some(suffix) = transcript
        .strip_prefix(previous)
        .filter(|suffix| !suffix.is_empty())
    {
        *live = Some(transcript.to_owned());
        drop(live);
        let _ = inject::type_only(suffix);
    }
}

fn truncate_reason(reason: &str) -> String {
    if reason.chars().count() <= REALTIME_ERROR_PREVIEW_CHARS {
        reason.to_string()
    } else {
        let truncated: String = reason.chars().take(REALTIME_ERROR_PREVIEW_CHARS).collect();
        format!("{truncated}…")
    }
}

/// Streams microphone audio to a realtime transcription session and relays partial/final
/// text back to the UI. Unlike the original version, failures are never silent: a failed
/// or dropped connection surfaces a short notice (via the "listening" phase's `message`)
/// instead of quietly falling back to batch transcription with no explanation. A mid-stream
/// drop is retried a bounded number of times, carrying the transcript accumulated so far
/// forward as a prefix so a reconnect doesn't lose what was already recognized.
#[allow(clippy::too_many_arguments)]
async fn run_realtime(
    app: AppHandle,
    provider: String,
    endpoint: String,
    model: String,
    key: Option<String>,
    mut audio_rx: tokio::sync::mpsc::Receiver<Vec<i16>>,
    done: tokio::sync::oneshot::Sender<()>,
    epoch: u64,
    cancellation: CancellationToken,
) {
    use crate::transcribe::realtime::{RealtimeDialect, RealtimeEvent, RealtimeSession};
    // This session may only touch shared state or the user's document while it is still the
    // current dictation and hasn't been cancelled - otherwise a late delta could type into a
    // newer dictation, or re-insert text that Escape just removed.
    let owns_dictation = |app: &AppHandle| {
        !cancellation.is_cancelled()
            && app
                .state::<AppState>()
                .dictation_epoch
                .load(Ordering::SeqCst)
                == epoch
    };
    let dialect = RealtimeDialect::for_provider(&provider);
    let incremental = matches!(
        dialect,
        RealtimeDialect::Mistral | RealtimeDialect::OpenAiCompatible
    );
    let initial_settings = app.state::<AppState>().store.settings().unwrap_or_default();
    let options = TranscribeOpts {
        model: model.clone(),
        language: (initial_settings.language != "auto").then_some(initial_settings.language),
        biasing: vocabulary::repo::list(&app.state::<AppState>().store)
            .map(|entries| enabled_terms(&entries))
            .unwrap_or_default(),
        zero_retention: initial_settings.zero_retention,
        cancellation: cancellation.clone(),
        intonation_questions: initial_settings.realtime.intonation_questions,
    };
    let model_dir = app.state::<AppState>().store.model_dir();
    let mut transcript = String::new();
    let mut finished = false;
    let mut attempt = 0u8;
    loop {
        let session = match RealtimeSession::connect_extended(
            &endpoint,
            &model,
            key.as_deref(),
            dialect,
            &options,
            &model_dir,
        )
        .await
        {
            Ok(session) => session,
            Err(_) => {
                let notice = if attempt == 0 {
                    "Realtime unavailable — recording normally"
                } else {
                    "Realtime connection lost — recording normally"
                };
                emit(
                    &app,
                    DictationEvent {
                        phase: "listening",
                        level: None,
                        message: Some(notice),
                        text: None,
                        error_code: None,
                    },
                );
                break;
            }
        };
        attempt += 1;
        let tx = session.sender();
        let mut events = session.events;
        let prefix = transcript.clone();
        let mut last_error: Option<String> = None;
        loop {
            tokio::select! {
                audio = audio_rx.recv(), if !finished => match audio {
                    Some(samples) => { let _ = tx.send(samples).await; }
                    None => { let _ = tx.send(Vec::new()).await; finished = true; }
                },
                event = events.recv() => match event {
                    Some(RealtimeEvent::Partial(text)) => {
                        transcript = format!("{prefix}{text}");
                        if !owns_dictation(&app) { return; }
                        // Type the live transcript straight into the focused app when the
                        // shortcut mode allows it; otherwise just preview it in the HUD. Only
                        // ever *appends*: if the new transcript isn't a pure extension of
                        // what's on screen (Voxtral revising a word), leave it be rather than
                        // risk a Backspace-based fixup racing the target app.
                        let state = app.state::<AppState>();
                        if state.realtime_live_typing.load(Ordering::SeqCst) {
                            append_realtime_text(&state, &transcript);
                        }
                        if !state.command_mode.load(Ordering::SeqCst) {
                            emit(&app, DictationEvent { phase: "listening", level: None, message: None, text: Some(&transcript), error_code: None });
                        }
                    }
                    Some(RealtimeEvent::Committed(text)) => {
                        transcript = format!("{prefix}{text}");
                        if !owns_dictation(&app) { return; }
                        let state = app.state::<AppState>();
                        if state.realtime_live_typing.load(Ordering::SeqCst) {
                            append_realtime_text(&state, &transcript);
                        }
                        if !state.command_mode.load(Ordering::SeqCst) {
                            emit(&app, DictationEvent { phase: "listening", level: None, message: None, text: Some(&transcript), error_code: None });
                        }
                    }
                    Some(RealtimeEvent::Final(text)) => {
                        transcript = format!("{prefix}{text}");
                        if !owns_dictation(&app) { return; }
                        // Same append-only rule as partials - never a backspace-based fixup in
                        // the live path. Since Voxtral's deltas are incremental (monotonic),
                        // the final text is just the last append, so this types the remaining
                        // suffix and nothing is ever deleted mid-stream.
                        let state = app.state::<AppState>();
                        if state.realtime_live_typing.load(Ordering::SeqCst) {
                            append_realtime_text(&state, &transcript);
                        }
                        *state.realtime_final.lock().unwrap() = Some(transcript);
                        let _ = done.send(());
                        return;
                    }
                    Some(RealtimeEvent::Error(reason)) => { last_error = Some(reason); break; }
                    None => break,
                }
            }
        }
        if finished || !incremental || attempt >= REALTIME_MAX_ATTEMPTS {
            if !finished {
                let notice = match &last_error {
                    Some(reason) => format!(
                        "Realtime connection lost ({}) — recording normally",
                        truncate_reason(reason)
                    ),
                    None => "Realtime connection lost — recording normally".to_string(),
                };
                emit(
                    &app,
                    DictationEvent {
                        phase: "listening",
                        level: None,
                        message: Some(&notice),
                        text: None,
                        error_code: None,
                    },
                );
            }
            break;
        }
        let notice = match &last_error {
            Some(reason) => format!(
                "Realtime connection lost ({}) — reconnecting…",
                truncate_reason(reason)
            ),
            None => "Realtime connection lost — reconnecting…".to_string(),
        };
        emit(
            &app,
            DictationEvent {
                phase: "listening",
                level: None,
                message: Some(&notice),
                text: None,
                error_code: None,
            },
        );
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    let _ = done.send(());
}

#[tauri::command]
pub fn cancel_recording(app: AppHandle, state: State<'_, AppState>) {
    cancel(&app, &state);
}

pub fn cancel(app: &AppHandle, state: &AppState) {
    invalidate_live_cleanup(app, state);
    state.audio.cancel();
    state.operation.lock().unwrap().cancel();
    state.busy.store(false, Ordering::SeqCst);
    state.command_mode.store(false, Ordering::SeqCst);
    let previous = state.realtime_live.lock().unwrap().take();
    if let Some(live) = previous.filter(|_| !state.paste_polished_at_end.load(Ordering::SeqCst)) {
        // Realtime may have already typed the in-progress transcript at the cursor; cancelling
        // must mean nothing gets inserted, so remove it rather than leaving it behind.
        let _ = inject::live_update(&live, "");
    }
    emit(
        app,
        DictationEvent {
            phase: "cancelled",
            level: None,
            message: None,
            text: None,
            error_code: None,
        },
    );
    set_overlay_visible(app, false, None);
    let _ = app.emit("recording:cancel", ());
}

#[tauri::command]
pub fn get_live_cleanup(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> Option<Preview> {
    if window.label() != "main" {
        return None;
    }
    state.live_cleanup.lock().unwrap().preview.clone()
}

fn notify_live_cleanup(app: &AppHandle) {
    let _ = app.emit_to("main", "live-cleanup-state", ());
}

pub(crate) fn invalidate_live_cleanup(app: &AppHandle, state: &AppState) {
    if state.live_cleanup.lock().unwrap().clear() {
        notify_live_cleanup(app);
    }
}

fn publish_live_cleanup(app: &AppHandle, ticket: &Ticket, preview: Preview) -> bool {
    let state = app.state::<AppState>();
    let published = state.live_cleanup.lock().unwrap().publish(ticket, preview);
    if published {
        notify_live_cleanup(app);
    }
    published
}

fn spawn_live_cleanup(
    app: &AppHandle,
    ticket: Ticket,
    model: String,
    raw: String,
    dictionary: Vec<String>,
) {
    if !publish_live_cleanup(app, &ticket, Preview::Pending) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let result = tokio::select! {
            biased;
            _ = ticket.cancellation.cancelled() => return,
            result = live_cleanup::clean(&model, &raw, &dictionary) => result,
        };
        let preview = match result {
            Ok(cleanup) => Preview::Ready { text: cleanup.text },
            Err(_) => Preview::Unavailable,
        };
        publish_live_cleanup(&app, &ticket, preview);
    });
}

#[tauri::command]
pub fn get_history(state: State<'_, AppState>, search: String) -> Result<Vec<HistoryItem>, String> {
    state.store.history(&search).map_err(display)
}
#[tauri::command]
pub fn delete_history(state: State<'_, AppState>, id: Option<i64>) -> Result<(), String> {
    state.store.delete_history(id).map_err(display)
}
#[tauri::command]
pub fn copy_text(text: String) -> Result<(), String> {
    inject::copy(&text).map_err(display)
}
#[tauri::command]
pub fn add_dictionary_term(state: State<'_, AppState>, term: String) -> Result<(), String> {
    state
        .store
        .add_dictionary(term.trim(), "manual")
        .map_err(display)
}
#[tauri::command]
pub fn remove_dictionary_term(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    state.store.remove_dictionary(id).map_err(display)
}
#[tauri::command]
pub fn learn_correction(
    state: State<'_, AppState>,
    original: String,
    corrected: String,
) -> Result<Vec<String>, String> {
    let learned = correction_terms(&original, &corrected);
    for word in &learned {
        state.store.add_dictionary(word, "auto").map_err(display)?;
    }
    Ok(learned)
}
#[tauri::command]
pub fn save_snippet(
    state: State<'_, AppState>,
    id: Option<i64>,
    trigger: String,
    expansion: String,
) -> Result<(), String> {
    state
        .store
        .save_snippet(id, trigger.trim(), expansion.trim())
        .map_err(display)
}
#[tauri::command]
pub fn remove_snippet(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    state.store.remove_snippet(id).map_err(display)
}
#[tauri::command]
pub fn save_provider(state: State<'_, AppState>, manifest: ProviderManifest) -> Result<(), String> {
    state.store.save_provider(&manifest).map_err(display)
}

#[tauri::command]
pub async fn run_sync(
    state: State<'_, AppState>,
    direction: String,
    password: String,
    auth_password: Option<String>,
) -> Result<(), String> {
    let settings = state.store.settings().map_err(display)?.sync;
    let auth = auth_password.as_deref().filter(|value| !value.is_empty());
    let result = match direction.as_str() {
        "push" => sync::push(&state.store, &settings, &password, auth).await,
        "pull" => sync::pull(&state.store, &settings, &password, auth).await,
        _ => Err(anyhow::anyhow!("invalid sync direction")),
    };
    result.map_err(display)
}

#[tauri::command]
pub fn open_permissions(kind: String) -> Result<(), String> {
    let url = if kind == "microphone" {
        "ms-settings:privacy-microphone"
    } else {
        "ms-settings:easeofaccess-keyboard"
    };
    tauri_plugin_opener::open_url(url, None::<&str>).map_err(display)?;
    Ok(())
}

fn emit<T: Serialize + Clone>(app: &AppHandle, payload: T) {
    let _ = app.emit("dictation:state", payload);
}
fn emit_error(app: &AppHandle, code: &str, message: &str) {
    set_overlay_visible(app, true, None);
    emit(
        app,
        DictationEvent {
            phase: "error",
            level: None,
            message: Some(message),
            text: None,
            error_code: Some(code),
        },
    );
}
fn show_recording_overlay(app: &AppHandle, target: FocusedApp, epoch: u64) {
    if let Some(caret) = target.caret_bounds() {
        set_overlay_visible(app, true, Some(caret));
        return;
    }

    let fallback = target.fallback_anchor();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let editor = tokio::time::timeout(
            Duration::from_millis(220),
            tokio::task::spawn_blocking(move || target.focused_edit_bounds()),
        )
        .await;
        let bounds = match editor {
            Ok(Ok(bounds)) => bounds.or(fallback),
            _ => fallback,
        };
        let state = app.state::<AppState>();
        if state.dictation_epoch.load(Ordering::SeqCst) == epoch
            && (state.audio.is_active() || state.busy.load(Ordering::SeqCst))
        {
            set_overlay_visible(&app, true, bounds);
        }
    });
}

/// Show and raise the HUD in one non-activating Win32 call. Showing it through the window
/// abstraction first can activate it on subsequent recordings, before the raise runs.
fn set_overlay_visible(
    app: &AppHandle,
    visible: bool,
    anchor: Option<windows::Win32::Foundation::RECT>,
) {
    use windows::Win32::Foundation::{HWND, POINT, RECT};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowRect, SetWindowPos, HWND_TOPMOST, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
    };
    let Some(window) = app.get_webview_window("overlay") else {
        return;
    };
    if visible {
        let _ = window.set_ignore_cursor_events(true);
    }
    let Ok(handle) = window.hwnd() else { return };
    // Tauri hands back an HWND from its own version of the windows crate; rebuilding ours from
    // the raw handle avoids having to keep the two versions in lockstep.
    let hwnd = HWND(handle.0 as _);
    let visibility = if visible {
        SWP_SHOWWINDOW
    } else {
        SWP_HIDEWINDOW | SWP_NOZORDER
    };
    let mut flags = SWP_NOSIZE | SWP_NOACTIVATE | visibility;
    let position = anchor.and_then(|anchor| {
        let point = POINT {
            x: anchor.left + (anchor.right - anchor.left) / 2,
            y: anchor.top,
        };
        let monitor = unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) };
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let mut rect = RECT::default();
        if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool()
            || unsafe { GetWindowRect(hwnd, &mut rect) }.is_err()
        {
            return None;
        }
        Some(overlay_position(
            anchor,
            rect.right - rect.left,
            rect.bottom - rect.top,
            info.rcWork,
        ))
    });
    let (x, y) = position.unwrap_or_else(|| {
        flags |= SWP_NOMOVE;
        (0, 0)
    });
    let _ = unsafe { SetWindowPos(hwnd, HWND_TOPMOST, x, y, 0, 0, flags) };
}

fn overlay_position(
    anchor: windows::Win32::Foundation::RECT,
    width: i32,
    height: i32,
    work: windows::Win32::Foundation::RECT,
) -> (i32, i32) {
    const GAP: i32 = 8;
    let left = work.left + GAP;
    let right = (work.right - width - GAP).max(left);
    let top = work.top + GAP;
    let bottom = (work.bottom - height - GAP).max(top);
    let below = anchor.bottom + GAP;
    let y = if below <= bottom {
        below
    } else {
        anchor.top - height - GAP
    };
    let x = anchor.left + (anchor.right - anchor.left) / 2 - width / 2;
    (x.clamp(left, right), y.clamp(top, bottom))
}
fn hide_overlay_later(app: AppHandle, delay: u64, epoch: u64) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(delay)).await;
        let state = app.state::<AppState>();
        if state.dictation_epoch.load(Ordering::SeqCst) != epoch
            || state.audio.is_active()
            || state.busy.load(Ordering::SeqCst)
        {
            return;
        }
        set_overlay_visible(&app, false, None);
        emit(
            &app,
            DictationEvent {
                phase: "idle",
                level: None,
                message: None,
                text: None,
                error_code: None,
            },
        );
    });
}
fn display(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// Shows only the last four characters of a stored key - enough to recognise which key is
/// saved, not enough to reconstruct it. Very short values are masked completely rather than
/// leaking most of themselves.
fn mask_api_key(key: &str) -> String {
    const VISIBLE: usize = 4;
    let count = key.chars().count();
    if count <= VISIBLE * 2 {
        return "••••••••".into();
    }
    let tail: String = key.chars().skip(count - VISIBLE).collect();
    format!("••••••••{tail}")
}
fn normalize_word(word: &str) -> String {
    word.trim_matches(|c: char| !c.is_alphanumeric() && c != '-' && c != '_')
        .to_string()
}
#[derive(PartialEq)]
enum DiffOp {
    Match,
    Delete,
    Insert,
}

/// Word-level diff via LCS backtracking. Unlike a positional (index-by-index) comparison,
/// this stays aligned when the user's correction adds or removes words instead of only
/// swapping one word for another, so a diff op reflects a real edit rather than a shift.
fn diff_ops(old: &[String], new: &[String]) -> Vec<DiffOp> {
    let (n, m) = (old.len(), new.len());
    let mut table = vec![vec![0u32; m + 1]; n + 1];
    for i in 1..=n {
        for j in 1..=m {
            table[i][j] = if old[i - 1] == new[j - 1] {
                table[i - 1][j - 1] + 1
            } else {
                table[i - 1][j].max(table[i][j - 1])
            };
        }
    }
    let (mut i, mut j) = (n, m);
    let mut ops = Vec::new();
    while i > 0 && j > 0 {
        if old[i - 1] == new[j - 1] {
            ops.push(DiffOp::Match);
            i -= 1;
            j -= 1;
        } else if table[i - 1][j] >= table[i][j - 1] {
            ops.push(DiffOp::Delete);
            i -= 1;
        } else {
            ops.push(DiffOp::Insert);
            j -= 1;
        }
    }
    for _ in 0..i {
        ops.push(DiffOp::Delete);
    }
    for _ in 0..j {
        ops.push(DiffOp::Insert);
    }
    ops.reverse();
    ops
}

/// Only words inserted where something was also removed count as a learned correction
/// (a misheard word replaced by the right one). Words merely added or removed, with nothing
/// on the other side, are ordinary edits and are not vocabulary corrections.
fn flush_hunk(
    had_removal: bool,
    additions: &mut Vec<String>,
    old: &[String],
    learned: &mut Vec<String>,
) {
    if had_removal {
        for word in additions.drain(..) {
            if word.len() > 1 && !old.contains(&word) && !learned.contains(&word) {
                learned.push(word);
            }
        }
    } else {
        additions.clear();
    }
}

fn correction_terms(original: &str, corrected: &str) -> Vec<String> {
    let old: Vec<String> = original.split_whitespace().map(normalize_word).collect();
    let new: Vec<String> = corrected.split_whitespace().map(normalize_word).collect();
    let ops = diff_ops(&old, &new);

    let mut learned = Vec::new();
    let mut new_index = 0usize;
    let mut had_removal = false;
    let mut additions: Vec<String> = Vec::new();
    for op in &ops {
        match op {
            DiffOp::Match => {
                flush_hunk(had_removal, &mut additions, &old, &mut learned);
                had_removal = false;
                new_index += 1;
            }
            DiffOp::Delete => had_removal = true,
            DiffOp::Insert => {
                additions.push(new[new_index].clone());
                new_index += 1;
            }
        }
    }
    flush_hunk(had_removal, &mut additions, &old, &mut learned);
    learned
}

#[cfg(test)]
mod tests {
    use super::should_paste_polished;

    #[test]
    fn polish_covers_local_live_and_local_batch_only() {
        // live local, batch local
        assert!(should_paste_polished(
            false, true, "offline", "openai", true
        ));
        assert!(should_paste_polished(
            false, false, "offline", "offline", true
        ));
        // cloud batch / cloud live, command mode, polish off
        assert!(!should_paste_polished(
            false, false, "offline", "openai", true
        ));
        assert!(!should_paste_polished(
            false, true, "deepgram", "offline", true
        ));
        assert!(!should_paste_polished(
            true, false, "offline", "offline", true
        ));
        assert!(!should_paste_polished(
            false, false, "offline", "offline", false
        ));
    }

    #[test]
    fn indicator_stays_near_the_anchor_inside_the_monitor_work_area() {
        use windows::Win32::Foundation::RECT;

        let work = RECT {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1040,
        };
        let upper_caret = RECT {
            left: -900,
            top: 200,
            right: -898,
            bottom: 220,
        };
        let bottom_caret = RECT {
            left: -24,
            top: 990,
            right: -22,
            bottom: 1010,
        };
        assert_eq!(
            super::overlay_position(upper_caret, 430, 110, work),
            (-1114, 228)
        );
        assert_eq!(
            super::overlay_position(bottom_caret, 430, 110, work),
            (-438, 872)
        );
    }

    use super::*;

    #[test]
    fn local_transcription_has_no_inference_cost() {
        assert!(crate::store::builtin_providers()
            .iter()
            .find(|p| p.id == "offline")
            .unwrap()
            .on_device());
    }

    #[test]
    fn hosted_cost_is_unknown_without_provider_receipt() {
        assert!(!crate::store::builtin_providers()
            .iter()
            .find(|p| p.id == "openrouter")
            .unwrap()
            .on_device());
    }

    #[test]
    fn masked_keys_reveal_only_the_last_four_characters() {
        assert_eq!(mask_api_key("sk-or-v1-abcdef123456"), "••••••••3456");
        // Anything short enough that four characters would give most of it away is fully masked.
        assert_eq!(mask_api_key("abcd1234"), "••••••••");
        assert_eq!(mask_api_key(""), "••••••••");
    }

    #[test]
    fn learns_new_terms_from_a_user_correction() {
        assert_eq!(
            correction_terms("Meet Victor at noon", "Meet Viktor at noon"),
            vec!["Viktor"]
        );
    }

    #[test]
    fn inserting_a_word_does_not_learn_it_as_a_correction() {
        // Adding "really" shifts every later word by one position; a naive index-based
        // comparison would misread that shift as a vocabulary correction.
        assert_eq!(
            correction_terms("I love Victor", "I really love Viktor"),
            vec!["Viktor"]
        );
    }

    #[test]
    fn removing_a_word_learns_nothing() {
        assert_eq!(
            correction_terms("Hello there friend", "Hello friend"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn preview_matches_final_capture_and_cleanup_protects_the_correction() {
        use crate::vocabulary::{commands::preview, repo, Draft};

        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let store = Store::in_directory(&dir).unwrap();
        let entry = repo::save(
            &store,
            &Draft {
                term: "Claude Code".into(),
                variants: vec!["cloud code".into()],
                enabled: true,
                ..Draft::default()
            },
        )
        .unwrap();
        let entries = repo::list(&store).unwrap();
        let (raw, fixed) =
            correct_transcript(&["abre cloud".into(), "code ahora".into()], &entries);
        assert_eq!(raw, "abre cloud code ahora");
        assert_eq!(fixed, preview(&store, &raw).unwrap());
        assert_eq!(fixed.text, "abre Claude Code ahora");
        assert_eq!(fixed.applied.len(), 1);
        let cleanup = format::polish_live_cleanup(
            &fixed.text,
            "Abre cloud code ahora.",
            &enabled_terms(&entries),
        );
        assert_eq!(cleanup.reason, Some("protected"));
        assert_eq!(cleanup.text, "Abre Claude Code ahora.");
        assert!(!cleanup.polished());
        repo::toggle(&store, entry.id, false).unwrap();
        assert_eq!(preview(&store, &raw).unwrap().text, raw);
        assert!(enabled_terms(&repo::list(&store).unwrap()).is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn completed_dictation_keeps_raw_and_corrected_text_in_memory() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let store = Store::in_directory(&dir).unwrap();
        let state = AppState::new(store.clone());
        let result = LastDictation::new(
            "cloud".into(),
            vocabulary::Outcome {
                text: "Claude".into(),
                applied: Vec::new(),
            },
            "Claude.".into(),
            true,
            false,
        );
        *state.last_dictation.lock().unwrap() = Some(result);
        let data = serde_json::to_value(&*state.last_dictation.lock().unwrap()).unwrap();
        assert_eq!(data["raw"], "cloud");
        assert_eq!(data["corrected"], "Claude");
        assert_eq!(data["finalText"], "Claude.");
        assert_eq!(data["polished"], true);
        assert_eq!(data["inserted"], false);
        assert!(AppState::new(store)
            .last_dictation
            .lock()
            .unwrap()
            .is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn combines_every_long_recording_part_in_order() {
        let parts = vec![
            "first twenty-five seconds".to_string(),
            " second twenty-five seconds ".to_string(),
            "final twenty-five seconds".to_string(),
        ];
        assert_eq!(
            combine_transcript_parts(&parts),
            "first twenty-five seconds second twenty-five seconds final twenty-five seconds"
        );
    }
}
