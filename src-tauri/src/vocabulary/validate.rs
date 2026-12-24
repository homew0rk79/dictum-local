use super::{matcher::key, Entry};
use std::collections::{HashMap, HashSet};
use unicode_normalization::char::is_combining_mark;

#[derive(Clone, Debug, Default, serde::Deserialize)]
pub struct Draft {
    pub id: Option<i64>,
    pub term: String,
    pub variants: Vec<String>,
    pub note: String,
    pub enabled: bool,
    #[serde(default)]
    pub contextual: bool,
}

#[derive(Debug, serde::Serialize, thiserror::Error)]
#[serde(tag = "code")]
pub enum VocabError {
    #[error("The term is empty")]
    EmptyTerm,
    #[error("Vocabulary terms and variants are limited to 80 bytes")]
    TooLong,
    #[error("The term or variant contains invalid characters")]
    InvalidChars,
    #[error("Variants can only contain letters, numbers, combining marks, spaces and hyphens")]
    InvalidVariantChars,
    #[error("The term duplicates {other}")]
    DuplicateTerm { other: String },
    #[error("The variant {variant} matches the term {other}")]
    VariantIsTerm { variant: String, other: String },
    #[error("The variant {variant} is already reserved by {other}")]
    VariantTaken { variant: String, other: String },
}

pub fn validate(draft: &Draft, others: &[Entry]) -> Result<Draft, VocabError> {
    if draft.term.trim().is_empty() {
        return Err(VocabError::EmptyTerm);
    }
    let term = checked(&draft.term)?;
    let term_key = key(term);
    let mut terms = HashMap::new();
    let mut variants = HashMap::new();
    for entry in others.iter().filter(|entry| Some(entry.id) != draft.id) {
        terms.insert(key(&entry.term), entry.term.as_str());
        variants.extend(entry.variants.iter().map(|v| (key(v), entry.term.as_str())));
    }
    if let Some(other) = terms.insert(term_key.clone(), term) {
        return Err(VocabError::DuplicateTerm {
            other: other.into(),
        });
    }
    if let Some(&other) = variants.get(&term_key) {
        return Err(VocabError::VariantTaken {
            variant: term.into(),
            other: other.into(),
        });
    }
    let mut validated = Draft {
        term: term.into(),
        variants: Vec::new(),
        ..draft.clone()
    };
    let mut seen = HashSet::new();
    for variant in &draft.variants {
        let variant = checked(variant)?;
        if variant.contains(|ch: char| {
            !ch.is_alphanumeric() && !is_combining_mark(ch) && !matches!(ch, ' ' | '-')
        }) {
            return Err(VocabError::InvalidVariantChars);
        }
        let normalized = key(variant);
        if let Some(&other) = terms.get(&normalized) {
            return Err(VocabError::VariantIsTerm {
                variant: variant.into(),
                other: other.into(),
            });
        }
        if let Some(&other) = variants.get(&normalized) {
            return Err(VocabError::VariantTaken {
                variant: variant.into(),
                other: other.into(),
            });
        }
        if seen.insert(normalized) {
            validated.variants.push(variant.into());
        }
    }
    Ok(validated)
}

fn checked(value: &str) -> Result<&str, VocabError> {
    let trimmed = value.trim();
    if trimmed.len() > 80 {
        return Err(VocabError::TooLong);
    }
    if !trimmed.starts_with(char::is_alphanumeric)
        || !trimmed.ends_with(char::is_alphanumeric)
        || value.contains(|ch: char| ch.is_control() || "<>=".contains(ch))
    {
        return Err(VocabError::InvalidChars);
    }
    Ok(trimmed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_collisions_and_unsafe_values() {
        let mut draft = Draft::default();
        let saved = Entry {
            term: "Claude Code".into(),
            variants: vec!["cloud code".into()],
            ..Entry::default()
        };
        let too_long = "ó".repeat(41);
        for (term, variant, code) in [
            ("", "anything", "EmptyTerm"),
            ("claude code", "anything", "DuplicateTerm"),
            ("Taurí", "tauri", "VariantIsTerm"),
            ("Taurí", "Claude-Code", "VariantIsTerm"),
            ("Taurí", "Cloud  Code", "VariantTaken"),
            ("cloud code", "something", "VariantTaken"),
            ("Taurí", "", "InvalidChars"),
            ("Taurí", "new<line", "InvalidChars"),
            ("Taurí", "line\nbreak", "InvalidChars"),
            ("NextJS", "next.js", "InvalidVariantChars"),
            ("Node.js", "node/js", "InvalidVariantChars"),
            ("Taurí", too_long.as_str(), "TooLong"),
        ] {
            draft.term = term.into();
            draft.variants = vec![variant.into()];
            let error = validate(&draft, std::slice::from_ref(&saved)).unwrap_err();
            assert_eq!(serde_json::to_value(error).unwrap()["code"], code);
        }
        draft.term = "Taurí".into();
        draft.variants = vec!["táury".into(), "TAURY".into()];
        assert_eq!(validate(&draft, &[saved]).unwrap().variants, ["táury"]);
        draft.term = "Next.js".into();
        draft.variants = vec!["ne\u{301}kst-js 2".into()];
        assert!(validate(&draft, &[]).is_ok());
    }
}
