use serde_json::{json, Value};
use tauri::State;

use crate::{commands::AppState, store::Store};

use super::{apply, repo, Draft, Entry, Outcome, VocabError};

#[derive(serde::Serialize)]
pub struct TestOutcome {
    #[serde(flatten)]
    pub(crate) fixed: Outcome,
    #[serde(rename = "contextualMatch")]
    contextual_match: bool,
}

fn command_error(error: anyhow::Error) -> Value {
    error
        .downcast_ref::<VocabError>()
        .map_or_else(|| json!({"code": "Storage"}), |error| json!(error))
}

#[tauri::command]
pub fn list_vocabulary(state: State<'_, AppState>) -> Result<Vec<Entry>, Value> {
    repo::list(&state.store).map_err(command_error)
}

#[tauri::command]
pub fn save_vocab_entry(state: State<'_, AppState>, draft: Draft) -> Result<Entry, Value> {
    repo::save(&state.store, &draft).map_err(command_error)
}

#[tauri::command]
pub fn delete_vocab_entry(state: State<'_, AppState>, id: i64) -> Result<(), Value> {
    repo::delete(&state.store, id).map_err(command_error)
}

#[tauri::command]
pub fn toggle_vocab_entry(state: State<'_, AppState>, id: i64, enabled: bool) -> Result<(), Value> {
    repo::toggle(&state.store, id, enabled).map_err(command_error)
}

#[tauri::command]
pub fn test_vocabulary(state: State<'_, AppState>, text: String) -> Result<TestOutcome, Value> {
    preview(&state.store, &text).map_err(command_error)
}

pub(crate) fn preview(store: &Store, text: &str) -> anyhow::Result<TestOutcome> {
    let entries = repo::list(store)?;
    let fixed = apply(text, &entries);
    let contextual_match = super::matcher::has_contextual_match(&fixed.text, &entries);
    Ok(TestOutcome {
        fixed,
        contextual_match,
    })
}
