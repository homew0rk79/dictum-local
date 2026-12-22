use std::sync::atomic::Ordering;

use anyhow::{Context, Result};
use tauri::{AppHandle, State};

use crate::{
    commands::{invalidate_live_cleanup, AppState},
    store::{AppSettings, Store},
    transcribe::native::ModelManager,
};

#[tauri::command]
pub(crate) fn select_model(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<AppSettings, String> {
    if state.audio.is_active() || state.busy.load(Ordering::SeqCst) {
        return Err("Finish or cancel your dictation before changing settings.".into());
    }
    let settings =
        persist_selection(&state.store, &state.models, &id).map_err(|error| error.to_string())?;
    invalidate_live_cleanup(&app, &state);
    Ok(settings)
}

fn persist_selection(store: &Store, models: &ModelManager, id: &str) -> Result<AppSettings> {
    let status = models
        .list()
        .into_iter()
        .find(|entry| entry.model.id == id && entry.installed && !entry.downloading)
        .context("Choose an installed model from the local catalogue.")?;
    let mut settings = store.settings()?;
    if status.model.live {
        settings.realtime.provider = "offline".into();
        settings.realtime.model = id.into();
        settings.realtime.enabled = true;
        if settings.hotkey.mode == "hold" {
            settings.hotkey.mode = "toggle".into();
        }
    } else {
        settings.provider = "offline".into();
        settings.model = id.into();
        if settings.fallback_provider.as_deref() == Some("offline") {
            settings.fallback_provider = None;
        }
    }
    store.save_settings(&settings)?;
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_persists_only_installed_catalogue_models() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let store = Store::in_directory(&dir).unwrap();
        let models = ModelManager::new(store.model_dir());
        let mut initial = store.settings().unwrap();
        initial.model = "whisper-small".into();
        initial.hotkey.mode = "hold".into();
        initial.onboarding_complete = true;
        store.save_settings(&initial).unwrap();

        for id in ["whisper-base", "../other"] {
            assert!(persist_selection(&store, &models, id).is_err());
            assert_eq!(store.settings().unwrap().model, initial.model);
        }
        for id in ["whisper-base", "nemotron-streaming"] {
            let model = models.root.join(id);
            std::fs::create_dir_all(&model).unwrap();
            std::fs::write(model.join("ready.json"), "{}").unwrap();
            persist_selection(&store, &models, id).unwrap();
        }
        let saved = store.settings().unwrap();
        assert_eq!(saved.provider, "offline");
        assert_eq!(saved.model, "whisper-base");
        assert_eq!(saved.realtime.provider, "offline");
        assert_eq!(saved.realtime.model, "nemotron-streaming");
        assert!(saved.realtime.enabled && saved.onboarding_complete);
        assert_eq!(saved.hotkey.mode, "toggle");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
