use super::{normalize, Applied, Entry, Outcome};
use std::cmp::Reverse;
use unicode_normalization::char::is_combining_mark;

const SEPARATORS: [char; 2] = [' ', '-'];

pub(super) fn key(text: &str) -> String {
    normalize(text)
        .split(SEPARATORS)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn apply(text: &str, entries: &[Entry]) -> Outcome {
    apply_mode(text, entries, false)
}

pub(super) fn has_contextual_match(text: &str, entries: &[Entry]) -> bool {
    !apply_mode(text, entries, true).applied.is_empty()
}

fn apply_mode(text: &str, entries: &[Entry], contextual: bool) -> Outcome {
    let mut variants = Vec::new();
    for entry in entries
        .iter()
        .filter(|entry| entry.enabled && entry.contextual == contextual)
    {
        for variant in &entry.variants {
            let norm = key(variant);
            if !norm.is_empty() {
                let count = norm.split(' ').count();
                variants.push((norm, count, variant.chars().count(), &entry.term));
            }
        }
    }
    variants.sort_by_key(|(_, count, chars, _)| Reverse((*count, *chars)));

    let delimiter = |ch: char| !ch.is_alphanumeric() && !is_combining_mark(ch);
    let tokens: Vec<_> = text
        .split_inclusive(delimiter)
        .scan(0, |offset, part| {
            let start = *offset;
            *offset += part.len();
            let word = part.trim_end_matches(delimiter);
            Some((start, start + word.len(), normalize(word)))
        })
        .filter(|(_, _, word)| !word.is_empty())
        .collect();

    let mut outcome = Outcome::default();
    let (mut index, mut cursor) = (0, 0);
    while let Some(&(start, _, _)) = tokens.get(index) {
        if let Some((count, end, term)) = variants.iter().find_map(|(norm, count, _, term)| {
            let window = tokens.get(index..index + count)?;
            let matches = window
                .iter()
                .map(|(_, _, word)| word.as_str())
                .eq(norm.split(' '))
                && window.windows(2).all(|pair| {
                    text[pair[0].1..pair[1].0]
                        .chars()
                        .all(|ch| SEPARATORS.contains(&ch))
                });
            matches.then(|| (*count, window[window.len() - 1].1, *term))
        }) {
            outcome.text.push_str(&text[cursor..start]);
            outcome.text.push_str(term);
            outcome.applied.push(Applied {
                from: text[start..end].into(),
                to: term.clone(),
                start,
                end,
            });
            cursor = end;
            index += count;
        } else {
            index += 1;
        }
    }
    outcome.text.push_str(&text[cursor..]);
    outcome
}

#[cfg(test)]
mod tests {
    use super::apply;
    use crate::vocabulary::Entry;

    #[test]
    fn contextual_variants_never_shadow_fixed_matches() {
        let entries = [
            ("Claude", "cloud", true, true),
            ("Claude Code", "cloud code", true, false),
            ("Cloud Computing", "cloud code remoto", true, true),
            ("Tauri", "taury", false, true),
            ("Ollama", "o llama", true, true),
        ]
        .map(|(term, variant, enabled, contextual)| Entry {
            term: term.into(),
            variants: vec![variant.into()],
            enabled,
            contextual,
            ..Entry::default()
        });
        let raw = "cloud code remoto y la CLOUD de Amazon, taury";
        let fixed = apply(raw, &entries);
        assert_eq!(fixed.text, "Claude Code remoto y la CLOUD de Amazon, taury");
        assert_eq!(fixed.applied.len(), 1);
        assert!(super::has_contextual_match(&fixed.text, &entries));
        assert!(!super::has_contextual_match("cloudflare y taury", &entries));
        assert!(!super::has_contextual_match("o. llama", &entries));
    }

    #[test]
    fn matches_whole_tokens_longest_first_in_one_pass() {
        let entries = [
            ("Claude", "cloud", true),
            ("Claude Code", "cloud code", true),
            ("Taurí", "táury", true),
            ("Disabled", "mute", false),
            ("A B", "B C", true),
        ]
        .map(|(term, variant, enabled)| Entry {
            term: term.into(),
            variants: vec![variant.into()],
            enabled,
            ..Entry::default()
        });
        for (input, expected, count) in [
            ("abre cloud code ahora", "abre Claude Code ahora", 1),
            ("año: CLOUD-Code y TAURY", "año: Claude Code y Taurí", 2),
            ("cloudflare y cloud. code", "cloudflare y Claude. code", 1),
            ("cloud\ncode", "Claude\ncode", 1),
            ("Claude Code y mute", "Claude Code y mute", 0),
            ("B C C", "A B C", 1),
        ] {
            let result = apply(input, &entries);
            assert_eq!(
                (result.text.as_str(), result.applied.len()),
                (expected, count)
            );
            assert_eq!(result, apply(input, &entries));
            for correction in result.applied {
                assert_eq!(&input[correction.start..correction.end], correction.from);
            }
        }
    }
}
