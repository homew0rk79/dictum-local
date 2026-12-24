use std::time::Duration;

use anyhow::{ensure, Context, Result};
use reqwest::{redirect::Policy, Client, RequestBuilder};
use serde::Serialize;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use crate::format::{live_cleanup_messages, polish_live_cleanup, LiveCleanup};
use crate::vocabulary::Contextual;

#[cfg(test)]
mod contextual_comparison;
mod incremental;
pub(crate) use incremental::{Completion, Incremental};

const OLLAMA_LOOPBACK: &str = "http://127.0.0.1:11434";
pub(crate) const TIMEOUT: Duration = Duration::from_secs(20);
const MAX_INPUT_BYTES: usize = 6_000;
const KEEP_ALIVE: &str = "15m";
const TIMED_OUT: &str = "local cleanup timed out";

#[derive(Clone, Serialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum Preview {
    Pending,
    Ready { text: String },
    Unpasted { text: String },
    Original { text: String, inserted: bool },
    Unavailable,
}

#[derive(Clone)]
pub(crate) struct Ticket {
    generation: u64,
    pub(crate) cancellation: CancellationToken,
}

#[derive(Default)]
pub(crate) struct PreviewState {
    generation: u64,
    cancellation: CancellationToken,
    pub(crate) preview: Option<Preview>,
}

impl PreviewState {
    pub(crate) fn begin(&mut self) -> bool {
        let changed = self.clear();
        self.cancellation = CancellationToken::new();
        changed
    }

    pub(crate) fn clear(&mut self) -> bool {
        self.cancellation.cancel();
        self.generation = self.generation.wrapping_add(1);
        self.preview.take().is_some()
    }

    pub(crate) fn ticket(&self) -> Ticket {
        Ticket {
            generation: self.generation,
            cancellation: self.cancellation.clone(),
        }
    }

    pub(crate) fn publish(&mut self, ticket: &Ticket, preview: Preview) -> bool {
        if self.generation != ticket.generation || ticket.cancellation.is_cancelled() {
            return false;
        }
        self.preview = Some(preview);
        true
    }
}

/// Polish `raw` with the local model, sentence by sentence (see `format::polish_live_cleanup`).
/// An `Err` means the model produced nothing at all; the caller falls back to
/// `format::finalize_without_model`.
pub(crate) async fn clean(
    model: &str,
    raw: &str,
    dictionary: &[String],
    contextual: &Contextual,
) -> Result<LiveCleanup> {
    tokio::time::timeout(TIMEOUT, clean_inner(model, raw, dictionary, contextual))
        .await
        .context(TIMED_OUT)?
}

/// Short code for logs (never text) describing why `clean` failed.
pub(crate) fn failure_code(error: &anyhow::Error) -> &'static str {
    if error.to_string() == TIMED_OUT {
        "timeout"
    } else {
        "model_error"
    }
}

pub(crate) async fn prepare(model: &str) {
    let _ = tokio::time::timeout(TIMEOUT, async {
        let (client, model) = checked_model(model).await?;
        response_json(
            client
                .post(format!("{OLLAMA_LOOPBACK}/api/chat"))
                .json(&json!({
                    "model": model,
                    "messages": [],
                    "stream": false,
                    "keep_alive": KEEP_ALIVE,
                    "options": {"num_ctx": 8192}
                })),
        )
        .await
    })
    .await;
}

async fn clean_inner(
    model: &str,
    raw: &str,
    dictionary: &[String],
    contextual: &Contextual,
) -> Result<LiveCleanup> {
    ensure!(
        !raw.is_empty() && raw.len() <= MAX_INPUT_BYTES,
        "unsupported dictation length"
    );
    let (client, model) = checked_model(model).await?;
    let response = response_json(
        client
            .post(format!("{OLLAMA_LOOPBACK}/api/chat"))
            .json(&json!({
                "model": model,
                "messages": live_cleanup_messages(raw, dictionary, contextual),
                "stream": false,
                "think": false,
                "keep_alive": KEEP_ALIVE,
                "options": {"temperature": 0, "num_ctx": 8192, "num_predict": 2048}
            })),
    )
    .await?;
    ensure!(
        has_no_remote_model(&response)
            && response["done"].as_bool() == Some(true)
            && matches!(response["done_reason"].as_str(), Some("stop") | None),
        "incomplete local cleanup"
    );
    let output = response
        .pointer("/message/content")
        .and_then(Value::as_str)
        .context("local cleanup returned no text")?;
    Ok(polish_live_cleanup(raw, output, dictionary, contextual))
}

fn loopback_client() -> reqwest::ClientBuilder {
    Client::builder()
        .connect_timeout(Duration::from_secs(2))
        .redirect(Policy::none())
        .no_proxy()
}

#[derive(Serialize)]
pub(crate) struct OllamaStatus {
    reachable: bool,
    local_only: Option<bool>,
    model_present: bool,
    models: Vec<String>,
    model: Option<String>,
}

#[tauri::command]
pub(crate) async fn check_ollama(model: String) -> Result<OllamaStatus, String> {
    let client = loopback_client()
        .timeout(Duration::from_secs(2))
        .build()
        .map_err(|error| error.to_string())?;
    let (status, tags) = tokio::join!(
        response_json(client.get(format!("{OLLAMA_LOOPBACK}/api/status"))),
        response_json(client.get(format!("{OLLAMA_LOOPBACK}/api/tags"))),
    );
    Ok(ollama_status(
        status.unwrap_or_default(),
        tags.unwrap_or_default(),
        &model,
    ))
}

fn ollama_status(status: Value, tags: Value, model: &str) -> OllamaStatus {
    let local_only = status.pointer("/cloud/disabled").and_then(Value::as_bool);
    let model = local_model_name(model);
    let models: Vec<_> = local_models(&tags).map(str::to_owned).collect();
    OllamaStatus {
        reachable: local_only.is_some() || tags["models"].is_array(),
        local_only,
        model_present: model.as_ref().is_some_and(|name| models.contains(name)),
        models,
        model,
    }
}

async fn checked_model(model: &str) -> Result<(Client, String)> {
    let model = local_model_name(model).context("invalid local model name")?;
    let client = loopback_client().build()?;

    let status = response_json(client.get(format!("{OLLAMA_LOOPBACK}/api/status"))).await?;
    ensure!(
        cloud_is_disabled(&status),
        "Ollama must run in local-only mode"
    );
    let tags = response_json(client.get(format!("{OLLAMA_LOOPBACK}/api/tags"))).await?;
    ensure!(
        is_installed_local_model(&tags, &model),
        "Ollama model is not installed locally"
    );
    let metadata = response_json(
        client
            .post(format!("{OLLAMA_LOOPBACK}/api/show"))
            .json(&json!({"model": &model})),
    )
    .await?;
    ensure!(
        has_no_remote_model(&metadata)
            && metadata["model_info"]
                .as_object()
                .is_some_and(|info| !info.is_empty()),
        "Ollama model is not local"
    );

    Ok((client, model))
}

async fn response_json(request: RequestBuilder) -> Result<Value> {
    let response = request
        .send()
        .await
        .context("local Ollama not responding")?;
    ensure!(
        response.status().is_success(),
        "local Ollama request failed"
    );
    response
        .json()
        .await
        .context("invalid local Ollama response")
}

fn local_model_name(model: &str) -> Option<String> {
    let model = model.trim();
    if model.is_empty()
        || model.len() > 128
        || !model
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, ':' | '/' | '_' | '-' | '.'))
    {
        return None;
    }
    let lower = model.to_ascii_lowercase();
    if lower.ends_with(":cloud") || lower.ends_with("-cloud") {
        return None;
    }
    let last_part = model.rsplit('/').next()?;
    let name = if last_part.contains(':') {
        model.to_string()
    } else {
        format!("{model}:latest")
    };
    Some(name)
}

fn cloud_is_disabled(status: &Value) -> bool {
    status.pointer("/cloud/disabled").and_then(Value::as_bool) == Some(true)
}

fn has_no_remote_model(value: &Value) -> bool {
    ["remote_host", "remote_model"]
        .iter()
        .all(|key| match value.get(*key) {
            None | Some(Value::Null) => true,
            Some(Value::String(data)) => data.is_empty(),
            _ => false,
        })
}

fn local_models(tags: &Value) -> impl Iterator<Item = &str> {
    tags["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            if entry["size"].as_u64().is_some_and(|size| size > 0) && has_no_remote_model(entry) {
                entry["model"]
                    .as_str()
                    .or_else(|| entry["name"].as_str())
                    .filter(|name| local_model_name(name).is_some())
            } else {
                None
            }
        })
}

fn is_installed_local_model(tags: &Value, model: &str) -> bool {
    local_models(tags).any(|name| name == model)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_distinguishes_unreachable_missing_and_installed() {
        let model = "qwen3:4b-instruct-2507-q4_K_M";
        let unavailable = ollama_status(Value::Null, Value::Null, model);
        assert!(!unavailable.reachable && !unavailable.model_present);
        assert_eq!(unavailable.local_only, None);
        let tags = json!({"models":[]});
        let missing = ollama_status(json!({"cloud":{"disabled":false}}), tags, model);
        assert!(missing.reachable && !missing.model_present);
        assert_eq!(missing.local_only, Some(false));
        let tags = json!({"models":[{"name":model,"size":10}]});
        let installed = ollama_status(json!({"cloud":{"disabled":true}}), tags, model);
        assert!(installed.reachable && installed.model_present);
        assert_eq!(installed.local_only, Some(true));
        assert_eq!(installed.models, vec![model]);
    }

    #[test]
    fn only_current_ticket_can_publish_after_invalidation() {
        let mut state = PreviewState::default();
        let previous = state.ticket();
        assert!(state.publish(&previous, Preview::Pending));
        assert!(state.clear());
        assert!(!state.publish(&state.ticket(), Preview::Pending));
        state.begin();
        let current = state.ticket();
        assert!(previous.cancellation.is_cancelled());
        assert!(state.publish(&current, Preview::Pending));
        assert!(!state.publish(
            &previous,
            Preview::Ready {
                text: "stale".into()
            }
        ));
        assert!(matches!(state.preview, Some(Preview::Pending)));
    }

    #[test]
    fn cloud_mode_and_remote_or_missing_models_are_rejected() {
        assert!(!cloud_is_disabled(&json!({"cloud": {"disabled": false}})));
        assert!(!cloud_is_disabled(&json!({})));
        assert!(cloud_is_disabled(&json!({"cloud": {"disabled": true}})));
        assert!(local_model_name("gpt-oss:20b-cloud").is_none());
        assert!(local_model_name("gpt-oss:cloud").is_none());
        assert_eq!(local_model_name("qwen3:4b").as_deref(), Some("qwen3:4b"));

        let tags = json!({"models": [
            {"model": "qwen3:4b", "size": 10},
            {"model": "cloud-alias:latest", "size": 10, "remote_host": "https://example.com"},
            {"model": "cloud-other:latest", "size": 10, "remote_model": "upstream"},
            {"model": "placeholder:latest", "size": 0}
        ]});
        assert!(is_installed_local_model(&tags, "qwen3:4b"));
        assert!(!is_installed_local_model(&tags, "cloud-alias:latest"));
        assert!(!is_installed_local_model(&tags, "cloud-other:latest"));
        assert!(!is_installed_local_model(&tags, "placeholder:latest"));
        assert!(!is_installed_local_model(&tags, "missing:latest"));
    }
}
