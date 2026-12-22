use serde_json::{Map, Value};

use crate::{store::AppSettings, transcribe::native::ModelStatus};

pub(crate) const CURRENT_SCHEMA: u32 = 2;

pub(crate) fn parse(raw: &[u8]) -> Option<AppSettings> {
    let document: Value = serde_json::from_slice(raw).ok()?;
    let fields = document.as_object()?;
    let mut settings = serde_json::from_value(document.clone()).ok().or_else(|| {
        let valid: Map<String, Value> = fields
            .iter()
            .filter_map(|(key, value)| {
                let field = (key.clone(), value.clone());
                let isolated = Value::Object(Map::from_iter([field.clone()]));
                serde_json::from_value::<AppSettings>(isolated)
                    .ok()
                    .map(|_| field)
            })
            .collect();
        serde_json::from_value::<AppSettings>(Value::Object(valid)).ok()
    })?;
    if let Some(completed) = fields.get("onboardingComplete").and_then(Value::as_bool) {
        settings.onboarding_complete = completed;
        // Older builds inferred verification when the field was missing.
        if completed
            && settings.settings_schema < CURRENT_SCHEMA
            && !fields.contains_key("setupVerified")
        {
            settings.setup_verified = true;
        }
    }
    Some(settings)
}

pub(crate) fn migrate_legacy(settings: &mut AppSettings, models: &[ModelStatus]) {
    if settings.formatting.provider.is_none()
        && !matches!(settings.provider.as_str(), "offline" | "local")
    {
        settings.formatting.provider = Some(settings.provider.clone());
    }
    settings.settings_schema = CURRENT_SCHEMA;
    settings.provider = "offline".into();
    settings.realtime.provider = "offline".into();
    settings.fallback_provider = None;

    if !models
        .iter()
        .any(|entry| !entry.model.live && entry.model.id == settings.model)
    {
        settings.model = models
            .iter()
            .filter(|entry| entry.installed && !entry.downloading && !entry.model.live)
            .min_by_key(|entry| entry.model.id != "parakeet-v3")
            .map_or("whisper-base", |entry| entry.model.id.as_str())
            .into();
    }
    if !models
        .iter()
        .any(|entry| entry.model.live && entry.model.id == settings.realtime.model)
    {
        settings.realtime.model = "nemotron-streaming".into();
    }
    if !matches!(settings.ui_language.as_str(), "auto" | "es" | "en") {
        settings.ui_language = "auto".into();
    }
    let polish = settings.live_cleanup.enabled || settings.live_cleanup.paste_at_end;
    settings.live_cleanup.enabled = polish;
    settings.live_cleanup.paste_at_end = polish;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcribe::native::catalogue;

    #[test]
    fn chooses_an_installed_batch_model_and_keeps_valid_local_selections() {
        let models: Vec<_> = catalogue()
            .into_iter()
            .map(|model| ModelStatus {
                installed: matches!(model.id.as_str(), "whisper-small" | "nemotron-streaming"),
                downloading: false,
                downloaded: 0,
                model,
            })
            .collect();
        let fixture = include_bytes!("../tests/fixtures/legacy-cloud-config.json");
        let mut cloud = parse(fixture).unwrap();
        migrate_legacy(&mut cloud, &models);
        assert_eq!(cloud.model, "whisper-small");
        assert_eq!(cloud.settings_schema, CURRENT_SCHEMA);

        let mut local = parse(fixture).unwrap();
        local.model = "whisper-tiny".into();
        local.realtime.model = "nemotron-streaming".into();
        local.live_cleanup.enabled = false;
        migrate_legacy(&mut local, &models);
        assert_eq!(local.model, "whisper-tiny");
        assert_eq!(local.realtime.model, "nemotron-streaming");
        assert!(!local.live_cleanup.enabled && !local.live_cleanup.paste_at_end);
    }
}
