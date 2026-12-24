use std::fmt::Write;

use unicode_general_category::{get_general_category, GeneralCategory};

use super::Entry;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Contextual(Vec<Pair>);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Pair {
    term: String,
    variant: String,
    note: String,
}

fn prompt_data(value: &str, limit: usize) -> String {
    let mut escaped = String::new();
    for ch in value.chars().take(limit) {
        match get_general_category(ch) {
            GeneralCategory::Control
            | GeneralCategory::LineSeparator
            | GeneralCategory::ParagraphSeparator => escaped.push(' '),
            GeneralCategory::Format => {}
            _ if "<>«»()\\&".contains(ch) => escaped.extend(ch.escape_unicode()),
            _ => escaped.push(ch),
        }
    }
    escaped.trim().to_owned()
}

impl Contextual {
    pub(crate) fn from_entries(entries: &[Entry]) -> Self {
        let mut pairs = Vec::new();
        for entry in entries
            .iter()
            .filter(|entry| entry.enabled && entry.contextual)
        {
            let note = prompt_data(&entry.note, 160);
            pairs.extend(entry.variants.iter().map(|variant| Pair {
                term: entry.term.clone(),
                variant: variant.clone(),
                note: note.clone(),
            }));
        }
        pairs.sort_unstable();
        Self(pairs)
    }

    pub(crate) fn pairs(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0
            .iter()
            .map(|pair| (pair.variant.as_str(), pair.term.as_str()))
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn append_hint(&self, system: &mut String) {
        if self.is_empty() {
            return;
        }
        system.push_str(
            " Palabras dudosas: el reconocedor pudo escribir una palabra parecida en lugar de un término del vocabulario. \
             Decide por el sentido de la oración completa. Escribe el término solo si el contexto corresponde a su significado; \
             si la palabra escrita ya tiene sentido, consérvala.",
        );
        for pair in &self.0 {
            let variant = prompt_data(&pair.variant, 80);
            let term = prompt_data(&pair.term, 80);
            let _ = write!(system, " «{variant}» puede ser «{term}»");
            if !pair.note.is_empty() {
                let _ = write!(system, " ({})", pair.note);
            }
            system.push('.');
        }
    }
}
