#[cfg(not(target_os = "windows"))]
compile_error!("Dictum 1.0 supports Windows only.");

pub mod audio;
pub mod autostart;
pub mod commands;
pub mod focus;
pub mod format;
pub mod hotkey;
pub mod inject;
pub mod keychain;
mod live_cleanup;
mod model_commands;
mod settings_migration;
pub mod store;
pub mod sync;
pub mod transcribe;
pub mod vocabulary;

use std::sync::atomic::Ordering;

use anyhow::Result;
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    Emitter, Manager, WindowEvent,
};
use tauri_plugin_global_shortcut::Builder as ShortcutBuilder;
use tauri_plugin_global_shortcut::GlobalShortcutExt;

use commands::AppState;
use store::Store;
use vocabulary::commands as vocab_commands;

pub fn run() {
    // The store is opened *before* the builder so `AppState` can be managed up front. Windows
    // declared in tauri.conf.json are created before `setup` runs, so a webview could call
    // `bootstrap` while setup was still working - which surfaced as "state not managed for
    // field `state` on command `bootstrap`" on the loading screen, cleared by pressing Retry.
    // Managing state on the builder removes that race entirely.
    let store = match Store::new() {
        Ok(store) => store,
        Err(error) => {
            eprintln!("Dictum could not open its data directory: {error}");
            std::process::exit(1);
        }
    };
    let loaded_settings = store.settings();
    // Non-critical: never let history maintenance stop the app from starting.
    if let Ok(settings) = &loaded_settings {
        let _ = store.purge_history(settings.history.retention_days);
    }
    let settings_available = loaded_settings.is_ok();
    let settings = loaded_settings.unwrap_or_default();

    tauri::Builder::default()
        .manage(AppState::new(store))
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(ShortcutBuilder::new().with_handler(hotkey::handle).build())
        .setup(move |app| {
            let _ = setup_tray(app);
            let _ = hotkey::register(app.handle(), &settings);
            // Load the local model at startup so the first dictation does not pay for it.
            let local_model = if settings.realtime.enabled {
                (settings.realtime.provider == "offline"
                    && settings.live_cleanup.enabled
                    && settings.live_cleanup.paste_at_end)
                    .then(|| settings.realtime.model.clone())
            } else {
                (settings.provider == "offline").then(|| settings.model.clone())
            };
            if let Some(model) = local_model {
                let root = app.state::<AppState>().store.model_dir();
                tauri::async_runtime::spawn(async move {
                    let _ = transcribe::native::prepare(root, model).await;
                });
            }
            // Reconcile the OS launch-at-login entry with the saved preference. `save_settings`
            // only acts when the value *changes*, so anything that drops the entry behind the
            // app's back - reinstalling (the uninstaller removes it), moving the executable,
            // or another tool clearing it - would leave the setting reading "on" forever while
            // nothing actually launched at startup.
            if settings_available {
                if settings.autostart {
                    let _ = autostart::enable();
                } else if autostart::is_enabled() {
                    let _ = autostart::disable();
                }
            }
            if std::env::args().any(|arg| arg == "--hidden") {
                if let Some(window) = app.get_webview_window("main") {
                    window.hide()?;
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::import_local_model,
            commands::local_hardware,
            commands::save_settings,
            commands::save_api_key,
            commands::validate_api_key,
            model_commands::select_model,
            live_cleanup::check_ollama,
            commands::list_local_models,
            commands::download_local_model,
            commands::pause_local_model,
            commands::delete_local_model,
            commands::refresh_provider_catalog,
            commands::set_autostart,
            commands::start_mic_test,
            commands::stop_mic_test,
            commands::check_hotkey,
            commands::start_recording,
            commands::stop_recording,
            commands::cancel_recording,
            commands::get_live_cleanup,
            commands::get_last_dictation,
            vocab_commands::list_vocabulary,
            vocab_commands::save_vocab_entry,
            vocab_commands::delete_vocab_entry,
            vocab_commands::toggle_vocab_entry,
            vocab_commands::test_vocabulary,
            commands::get_history,
            commands::delete_history,
            commands::copy_text,
            commands::add_dictionary_term,
            commands::remove_dictionary_term,
            commands::learn_correction,
            commands::save_snippet,
            commands::remove_snippet,
            commands::save_provider,
            commands::run_sync,
            commands::open_permissions
        ])
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("failed to run Dictum");
}

fn setup_tray(app: &mut tauri::App) -> Result<()> {
    let show = MenuItem::with_id(app, "show", "Open Dictum Local", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", "Pause dictation", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &settings, &pause, &quit])?;
    let pause_item = pause.clone();
    let mut tray = TrayIconBuilder::with_id("dictum-tray")
        .tooltip("Dictum Local — ready")
        .menu(&menu)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "show" => {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
            "settings" => {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                    let _ = window.emit("navigation:settings", ());
                }
            }
            "pause" => {
                let state = app.state::<AppState>();
                let paused = !state.paused.load(Ordering::SeqCst);
                state.paused.store(paused, Ordering::SeqCst);
                let _ = pause_item.set_text(if paused {
                    "Resume dictation"
                } else {
                    "Pause dictation"
                });
                if paused {
                    commands::invalidate_live_cleanup(app, &state);
                    state.audio.cancel();
                    let _ = app.global_shortcut().unregister_all();
                } else if let Ok(settings) = state.store.settings() {
                    let _ = hotkey::register(app, &settings);
                }
            }
            "quit" => app.exit(0),
            _ => {}
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}
