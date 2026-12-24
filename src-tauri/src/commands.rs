use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Mutex,
};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

use crate::audio::{AudioDevice, AudioRecorder};
use crate::focus::{self, FocusedApp};
#[cfg(test)]
use crate::format;
use crate::live_cleanup::{self, Completion, Incremental, Preview, PreviewState, Ticket};
use crate::store::{AppSettings, DictionaryTerm, Store};
use crate::transcribe::{native::NativeProvider, TranscribeError, TranscribeOpts};
use crate::{autostart, hotkey, inject, vocabulary};

pub struct AppState {
    pub store: Store,
    pub models: crate::transcribe::native::ModelManager,
    pub audio: AudioRecorder,
    pub busy: AtomicBool,
    pub paused: AtomicBool,
    pub target_app: Mutex<Option<FocusedApp>>,
    last_dictation: Mutex<Option<LastDictation>>,
    pub last_shortcut: Mutex<Option<Instant>>,
    realtime_result: Mutex<Option<RealtimeCapture>>,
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

struct RealtimeFinal {
    text: String,
    incremental: Option<Incremental>,
}

struct RealtimeCapture {
    epoch: u64,
    result: oneshot::Receiver<RealtimeFinal>,
}

impl AppState {
    pub fn new(store: Store) -> Self {
        Self {
            models: crate::transcribe::native::ModelManager::new(store.model_dir()),
            store,
            audio: AudioRecorder::default(),
            busy: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            target_app: Mutex::new(None),
            last_dictation: Mutex::new(None),
            last_shortcut: Mutex::new(None),
            realtime_result: Mutex::new(None),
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
    devices: Vec<AudioDevice>,
    dictionary: Vec<DictionaryTerm>,
    version: &'static str,
}

#[tauri::command]
pub fn bootstrap(state: State<'_, AppState>) -> Result<BootstrapData, String> {
    let settings = state.store.settings().map_err(display)?;
    Ok(BootstrapData {
        settings,
        devices: AudioRecorder::devices().unwrap_or_default(),
        dictionary: state.store.dictionary().map_err(display)?,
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
        || settings.realtime.model != previous.realtime.model
    {
        invalidate_live_cleanup(&app, &state);
    }
    Ok(())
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
    if settings.model == id || (settings.realtime.enabled && settings.realtime.model == id) {
        return Err("Choose another model before removing the active model.".into());
    }
    state.models.delete(&id).map_err(display)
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
pub fn start_recording(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    start(&app, &state).map_err(|error| {
        emit_error(&app, "microphone", &error.to_string());
        display(error)
    })
}

pub fn start(app: &AppHandle, state: &AppState) -> Result<()> {
    if state.paused.load(Ordering::SeqCst) {
        anyhow::bail!("Dictum is paused from the tray");
    }
    if state.busy.swap(false, Ordering::SeqCst) {
        state.operation.lock().unwrap().cancel();
    }
    if state.audio.is_active() {
        return Ok(());
    }
    let (preview_changed, ticket) = {
        let mut cleanup = state.live_cleanup.lock().unwrap();
        (cleanup.begin(), cleanup.ticket())
    };
    if preview_changed {
        notify_live_cleanup(app);
    }
    *state.operation.lock().unwrap() = CancellationToken::new();
    let settings = state.store.settings()?;
    let target = focus::current();
    *state.target_app.lock().unwrap() = Some(target.clone());
    *state.realtime_live.lock().unwrap() = None;
    let paste_polished = settings.live_cleanup.enabled && settings.live_cleanup.paste_at_end;
    state
        .paste_polished_at_end
        .store(paste_polished, Ordering::SeqCst);
    // Batch Whisper has no live stream: nothing is typed until the polished text is inserted.
    let live_typing = settings.realtime.enabled
        && settings.hotkey.mode != "hold"
        && (!paste_polished || settings.live_cleanup.inline_draft);
    state
        .realtime_live_typing
        .store(live_typing, Ordering::SeqCst);
    let epoch = state.dictation_epoch.fetch_add(1, Ordering::SeqCst) + 1;
    let mut realtime_result = state.realtime_result.lock().unwrap();
    *realtime_result = None;
    let live_tx = if settings.realtime.enabled {
        let (tx, rx) = tokio::sync::mpsc::channel(128);
        let (done_tx, done_rx) = oneshot::channel();
        *realtime_result = Some(RealtimeCapture {
            epoch,
            result: done_rx,
        });
        let model = settings.realtime.model.clone();
        let realtime_app = app.clone();
        let cancellation = state.operation.lock().unwrap().clone();
        let cleanup = paste_polished.then_some((settings.live_cleanup.model.clone(), ticket));
        tauri::async_runtime::spawn(async move {
            run_realtime(
                realtime_app,
                model,
                rx,
                done_tx,
                epoch,
                cancellation,
                cleanup,
            )
            .await;
        });
        Some(tx)
    } else {
        None
    };
    drop(realtime_result);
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
        serde_json::json!({
            "phase": "listening",
            "level": 0.0,
            "recordingStarted": true,
            "uiLanguage": settings.ui_language,
        }),
    );
    let _ = app.emit("recording:start", ());
    Ok(())
}

#[tauri::command]
pub async fn stop_recording(app: AppHandle) -> Result<(), String> {
    stop_pipeline(app).await.map_err(display)
}

pub async fn stop_pipeline(app: AppHandle) -> Result<()> {
    let stopped_at = Instant::now();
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
    let realtime_result = state
        .realtime_result
        .lock()
        .unwrap()
        .take_if(|capture| capture.epoch == epoch)
        .map(|capture| capture.result);
    emit(&app, serde_json::json!({"phase": "transcribing"}));
    let result = process_capture(&app, capture, cleanup_ticket, realtime_result, stopped_at).await;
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
                    "statusCode": ready_to_copy.then_some("copied"),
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
    realtime_result: Option<oneshot::Receiver<RealtimeFinal>>,
    stopped_at: Instant,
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
    let provider = NativeProvider::new(state.store.model_dir());
    let options = TranscribeOpts {
        model: settings.model.clone(),
        language: (settings.language != "auto").then(|| settings.language.clone()),
        biasing: dictionary.clone(),
        cancellation: cancellation.clone(),
        intonation_questions: settings.realtime.intonation_questions,
    };
    let realtime = match realtime_result.filter(|_| settings.realtime.enabled) {
        Some(done_rx) => tokio::select! {
            biased;
            _ = cancellation.cancelled() => return Err(TranscribeError::Cancelled.into()),
            // Bound the wait for the native final event before falling back to local batch.
            result = tokio::time::timeout(Duration::from_secs(15), done_rx) => result.ok().and_then(Result::ok),
        },
        None => None,
    }.filter(|_| capture.realtime_complete);
    let mut raw_parts = Vec::new();
    let mut incremental = None;
    if let Some(RealtimeFinal {
        text,
        incremental: worker,
    }) = realtime.filter(|result| !result.text.trim().is_empty())
    {
        raw_parts.push(text);
        incremental = worker;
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
    // Native inference is serialized. Keep recording parts in order and stop on cancellation.
    for chunk in chunks {
        let transcript = tokio::select! {
            _ = cancellation.cancelled() => return Err(TranscribeError::Cancelled.into()),
            result = provider.transcribe(chunk, &options) => result.context("transcription part failed")?,
        };
        raw_parts.push(transcript.text);
    }
    let (raw, fixed) = correct_transcript(&raw_parts, &entries);
    let contextual = vocabulary::Contextual::from_entries(&entries);
    if paste_polished {
        let cleanup_started = Instant::now();
        if !publish_live_cleanup(app, &cleanup_ticket, Preview::Pending) {
            return Err(TranscribeError::Cancelled.into());
        }
        emit(app, serde_json::json!({"phase": "formatting"}));
        let completion = tokio::select! {
            biased;
            _ = cancellation.cancelled() => return Err(TranscribeError::Cancelled.into()),
            _ = cleanup_ticket.cancellation.cancelled() => return Err(TranscribeError::Cancelled.into()),
            completion = async {
                if let Some(worker) = incremental {
                    let budget = live_cleanup::TIMEOUT.saturating_sub(stopped_at.elapsed());
                    worker.finish(&raw, &fixed, dictionary.clone(), contextual, budget).await
                } else {
                    let result = live_cleanup::clean(&settings.live_cleanup.model, &fixed.text, &dictionary, &contextual).await;
                    Some(Completion::new(result, &fixed.text, &dictionary))
                }
            } => completion,
        };
        let Completion {
            cleanup,
            failure,
            reused,
            repolished,
            after_stop,
        } = completion.ok_or(TranscribeError::Cancelled)?;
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
            let stop_to_insert_ms = if inserted {
                stopped_at.elapsed().as_millis() as i64
            } else {
                -1
            };
            eprintln!(
                "local dictation: realtime={used_realtime} recognize_ms={} cleanup_ms={cleanup_ms} polished={polished} units_total={units_total} units_polished={units_polished} pieces_reused={reused} pieces_repolished={repolished} pieces_after_stop={after_stop} stop_to_insert_ms={stop_to_insert_ms} reject_reason={reject_reason} target_focused={target_focused} modifiers_released={modifiers_released} inserted={inserted}",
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
        if !publish_live_cleanup(app, &cleanup_ticket, preview) {
            return Err(TranscribeError::Cancelled.into());
        }
        if !inserted && !text.is_empty() {
            // The user switched windows while we were processing: never type into whatever
            // has focus now, but leave the text on the clipboard so Ctrl+V recovers it.
            let _ = inject::copy(&text);
        }
        return Ok(LastDictation::new(raw, fixed, text, polished, inserted));
    }
    let live_typed = state.realtime_live.lock().unwrap().take();
    match (&live_typed, used_realtime) {
        // Realtime already typed a draft at the cursor. Apply the final correction once.
        (Some(live), true) => {
            let text = fixed.text.clone();
            match live_final_action(
                live,
                &text,
                target.still_focused(),
                inject::modifiers_held(),
            ) {
                LiveFinal::Unchanged => {}
                LiveFinal::Apply => inject::live_update(live, &text)?,
                // Focus moved or modifiers are held: Backspace could erase text that isn't
                // ours. Leave the draft as typed and offer the corrected text via Ctrl+V.
                LiveFinal::CopyOnly => {
                    let _ = inject::copy(&text);
                }
            }
            if settings.live_cleanup.enabled && settings.realtime.enabled {
                spawn_live_cleanup(
                    app,
                    cleanup_ticket,
                    settings.live_cleanup.model,
                    text.clone(),
                    dictionary,
                    contextual,
                );
            }
            return Ok(LastDictation::new(raw, fixed, text, false, true));
        }
        // Realtime typed a partial transcript live, then failed before finishing, so `raw` came
        // from batch transcription instead and doesn't match what's on screen. Remove the stale
        // partial text so batch can insert the complete result.
        (Some(live), false) => {
            let _ = inject::live_update(live, "");
        }
        _ => {}
    }
    finish_batch(
        raw,
        fixed,
        &settings.injection,
        &cancellation,
        inject::inject,
    )
}

fn finish_batch(
    raw: String,
    fixed: vocabulary::Outcome,
    mode: &str,
    cancellation: &CancellationToken,
    insert: impl FnOnce(&str, &str) -> Result<()>,
) -> Result<LastDictation> {
    if cancellation.is_cancelled() {
        return Err(TranscribeError::Cancelled.into());
    }
    insert(&fixed.text, mode)?;
    let final_text = fixed.text.clone();
    Ok(LastDictation::new(raw, fixed, final_text, false, true))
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

// The HUD is a small, fixed-size window; keep engine errors readable within it.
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

/// Streams microphone audio to the native engine and relays partial/final text.
async fn run_realtime(
    app: AppHandle,
    model: String,
    mut audio_rx: tokio::sync::mpsc::Receiver<Vec<i16>>,
    mut done: oneshot::Sender<RealtimeFinal>,
    epoch: u64,
    cancellation: CancellationToken,
    cleanup: Option<(String, Ticket)>,
) {
    use crate::transcribe::realtime::{RealtimeEvent, RealtimeSession};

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
    let initial_settings = app.state::<AppState>().store.settings().unwrap_or_default();
    let entries = vocabulary::repo::list(&app.state::<AppState>().store).unwrap_or_default();
    let dictionary = enabled_terms(&entries);
    let options = TranscribeOpts {
        model,
        language: (initial_settings.language != "auto").then_some(initial_settings.language),
        biasing: dictionary.clone(),
        cancellation: cancellation.clone(),
        intonation_questions: initial_settings.realtime.intonation_questions,
    };
    let mut incremental = cleanup
        .map(|(model, ticket)| Incremental::new(model, entries, dictionary, ticket.cancellation));
    let model_dir = app.state::<AppState>().store.model_dir();
    let mut finished = false;
    let error = match RealtimeSession::native(&options, &model_dir) {
        Ok(session) => {
            let tx = session.sender();
            let mut events = session.events;
            loop {
                tokio::select! {
                    _ = cancellation.cancelled() => return,
                    _ = done.closed() => return,
                    audio = audio_rx.recv(), if !finished => match audio {
                        Some(samples) => { let _ = tx.send(samples).await; }
                        None => { let _ = tx.send(Vec::new()).await; finished = true; }
                    },
                    event = events.recv() => {
                        if !owns_dictation(&app) { return; }
                        let state = app.state::<AppState>();
                        let text = match event {
                            Some(RealtimeEvent::Partial(text)) => text,
                            Some(RealtimeEvent::Committed { text, segment }) => {
                                if let Some(worker) = &mut incremental {
                                    worker.commit(segment);
                                }
                                text
                            }
                            Some(RealtimeEvent::Final(text)) => {
                                if state.realtime_live_typing.load(Ordering::SeqCst) {
                                    append_realtime_text(&state, &text);
                                }
                                let _ = done.send(RealtimeFinal { text, incremental });
                                return;
                            }
                            Some(RealtimeEvent::Error(reason)) => break Some(reason),
                            None => break None,
                        };
                        if state.realtime_live_typing.load(Ordering::SeqCst) {
                            append_realtime_text(&state, &text);
                        }
                        emit(&app, serde_json::json!({"phase": "listening", "text": text}));
                    }
                }
            }
        }
        Err(error) => Some(error.to_string()),
    };
    if !finished && owns_dictation(&app) {
        emit(
            &app,
            serde_json::json!({
                "phase": "listening",
                "statusCode": "liveFallback",
                "message": error.as_deref().map(truncate_reason),
            }),
        );
    }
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
    let previous = state.realtime_live.lock().unwrap().take();
    if let Some(live) = previous.filter(|_| !state.paste_polished_at_end.load(Ordering::SeqCst)) {
        // Realtime may have already typed the in-progress transcript at the cursor; cancelling
        // must mean nothing gets inserted, so remove it rather than leaving it behind.
        let _ = inject::live_update(&live, "");
    }
    emit(app, serde_json::json!({"phase": "cancelled"}));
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
    contextual: vocabulary::Contextual,
) {
    if !publish_live_cleanup(app, &ticket, Preview::Pending) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let result = tokio::select! {
            biased;
            _ = ticket.cancellation.cancelled() => return,
            result = live_cleanup::clean(&model, &raw, &dictionary, &contextual) => result,
        };
        let preview = match result {
            Ok(cleanup) => Preview::Ready { text: cleanup.text },
            Err(_) => Preview::Unavailable,
        };
        publish_live_cleanup(&app, &ticket, preview);
    });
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
    let language = app
        .state::<AppState>()
        .store
        .settings()
        .map_or_else(|_| "auto".into(), |settings| settings.ui_language);
    emit(
        app,
        serde_json::json!({
            "phase": "error",
            "errorCode": code,
            "message": message,
            "uiLanguage": language,
        }),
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
        emit(&app, serde_json::json!({"phase": "idle"}));
    });
}
fn display(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// Shows only the last four characters of a stored key - enough to recognise which key is
/// saved, not enough to reconstruct it. Very short values are masked completely rather than
/// leaking most of themselves.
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

#[derive(Debug, PartialEq, Eq)]
enum LiveFinal {
    Unchanged,
    Apply,
    CopyOnly,
}

/// Decides whether the final Live correction may edit the typed draft in place. Editing sends
/// Backspace keystrokes, so it is only safe while the original control keeps focus and no
/// modifier is held.
fn live_final_action(live: &str, text: &str, focused: bool, modifiers_held: bool) -> LiveFinal {
    if live == text {
        LiveFinal::Unchanged
    } else if focused && !modifiers_held {
        LiveFinal::Apply
    } else {
        LiveFinal::CopyOnly
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn live_final_correction_only_types_into_the_original_unmodified_target() {
        use super::LiveFinal;
        let decide = super::live_final_action;
        assert_eq!(
            decide("hola cloud", "hola Claude", true, false),
            LiveFinal::Apply
        );
        assert_eq!(decide("hola", "hola", true, false), LiveFinal::Unchanged);
        assert_eq!(decide("hola", "hola", false, true), LiveFinal::Unchanged);
        // Focus moved elsewhere: never send Backspace into another window.
        assert_eq!(
            decide("hola cloud", "hola Claude", false, false),
            LiveFinal::CopyOnly
        );
        // Modifiers still held: Backspace would delete words or trigger shortcuts.
        assert_eq!(
            decide("hola cloud", "hola Claude", true, true),
            LiveFinal::CopyOnly
        );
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
        assert_eq!(fixed, preview(&store, &raw).unwrap().fixed);
        assert_eq!(fixed.text, "abre Claude Code ahora");
        assert_eq!(fixed.applied.len(), 1);
        let cleanup = format::polish_live_cleanup(
            &fixed.text,
            "Abre cloud code ahora.",
            &enabled_terms(&entries),
            &vocabulary::Contextual::default(),
        );
        assert_eq!(cleanup.reason, Some("protected"));
        assert_eq!(cleanup.text, fixed.text);
        assert!(!cleanup.polished());
        repo::save(
            &store,
            &Draft {
                term: "Claude".into(),
                variants: vec!["cloud".into()],
                enabled: true,
                contextual: true,
                ..Draft::default()
            },
        )
        .unwrap();
        let contextual =
            serde_json::to_value(preview(&store, "cloud code y cloud").unwrap()).unwrap();
        assert_eq!(contextual["text"], "Claude Code y cloud");
        assert_eq!(contextual["contextualMatch"], true);
        let fixed_only = serde_json::to_value(preview(&store, "cloud code").unwrap()).unwrap();
        assert_eq!(fixed_only["contextualMatch"], false);
        let entries = repo::list(&store).unwrap();
        repo::toggle(
            &store,
            entries.iter().find(|row| row.term == "Claude").unwrap().id,
            false,
        )
        .unwrap();
        repo::toggle(&store, entry.id, false).unwrap();
        assert_eq!(preview(&store, &raw).unwrap().fixed.text, raw);
        assert!(enabled_terms(&repo::list(&store).unwrap()).is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn batch_inserts_corrected_text_and_leaves_legacy_data_untouched() {
        use crate::vocabulary::{repo, Draft};

        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let store = Store::in_directory(&dir).unwrap();
        let connection = store.connection().unwrap();
        connection
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS history (text TEXT, created_at INTEGER);
                 CREATE TABLE IF NOT EXISTS snippets (trigger TEXT, expansion TEXT);
                 INSERT INTO history (text, created_at) VALUES ('old dictation', 42);
                 INSERT INTO snippets (trigger, expansion) VALUES ('ahora', 'cuando termine');",
            )
            .unwrap();
        repo::save(
            &store,
            &Draft {
                term: "Claude Code".into(),
                variants: vec!["cloud code".into()],
                enabled: true,
                ..Draft::default()
            },
        )
        .unwrap();
        let (raw, fixed) = correct_transcript(
            &["abre cloud code ahora".into()],
            &repo::list(&store).unwrap(),
        );
        let mut inserted = None;
        let dictation = finish_batch(
            raw,
            fixed,
            "keystroke",
            &CancellationToken::new(),
            |text, mode| {
                inserted = Some((text.to_owned(), mode.to_owned()));
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(
            inserted,
            Some(("abre Claude Code ahora".into(), "keystroke".into()))
        );
        assert_eq!(dictation.raw, "abre cloud code ahora");
        assert_eq!(dictation.final_text, "abre Claude Code ahora");
        assert!(dictation.inserted && !dictation.polished);
        let history = connection
            .query_row("SELECT count(*), min(text) FROM history", [], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })
            .unwrap();
        assert_eq!(history, (1, "old dictation".into()));
        drop(connection);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn cancelled_batch_does_not_insert() {
        let cancellation = CancellationToken::new();
        cancellation.cancel();
        let (raw, fixed) = correct_transcript(&["hola".into()], &[]);
        let error = finish_batch(raw, fixed, "clipboard", &cancellation, |_, _| {
            panic!("a cancelled dictation must not insert")
        })
        .err()
        .expect("expected cancellation");
        assert!(matches!(
            error.downcast_ref::<TranscribeError>(),
            Some(TranscribeError::Cancelled)
        ));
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
