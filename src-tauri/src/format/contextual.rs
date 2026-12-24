use crate::vocabulary::{normalize, Contextual};

use super::{contextual_words, Word};

#[derive(Clone, Copy)]
pub(super) struct Match {
    pub source: usize,
    pub target: usize,
}

#[derive(Default)]
pub(super) struct Matches {
    // Each source occurrence points to the output occurrences of its declared term.
    sources: Vec<Vec<(usize, usize)>>,
    targets: Vec<Vec<(usize, usize)>>,
    pub extra_bytes: usize,
}

impl Matches {
    pub fn new(
        raw: &str,
        raw_words: &[Word],
        output: &str,
        out_words: &[Word],
        contextual: &Contextual,
    ) -> Self {
        if contextual.is_empty() {
            return Self::default();
        }
        let mut sources = vec![vec![]; raw_words.len()];
        let mut targets = Vec::new();
        let mut extra_bytes = 0;
        for (variant, term) in contextual.pairs() {
            let hits: Vec<_> = occurrences(raw, raw_words, variant, true).collect();
            if hits.is_empty() {
                continue;
            }
            let term_hits: Vec<_> = occurrences(output, out_words, term, false).collect();
            if term_hits.is_empty() {
                continue;
            }
            let id = targets.len();
            for (at, width) in hits {
                sources[at].push((width, id));
                extra_bytes += term.len();
            }
            targets.push(term_hits);
        }
        for candidates in &mut sources {
            candidates.sort_unstable_by(|left, right| right.cmp(left));
        }
        Self {
            sources,
            targets,
            extra_bytes,
        }
    }

    pub fn at(&self, source: usize, target: usize) -> impl Iterator<Item = Match> + '_ {
        self.sources
            .get(source)
            .into_iter()
            .flatten()
            .filter_map(move |&(width, id)| {
                let hits = &self.targets[id];
                let hit = hits.binary_search_by_key(&target, |&(at, _)| at).ok()?;
                Some(Match {
                    source: width,
                    target: hits[hit].1,
                })
            })
    }

    pub fn is_empty(&self) -> bool {
        self.targets.is_empty()
    }
}

fn occurrences<'a>(
    text: &'a str,
    words: &'a [Word],
    phrase: &str,
    variant: bool,
) -> impl Iterator<Item = (usize, usize)> + 'a {
    let width = contextual_words(phrase).len();
    let fold = if variant { variant_key } else { normalize };
    let expected = fold(phrase);
    (0..words.len()).filter_map(move |index| {
        let end = index + width.checked_sub(1)?;
        let matched = &text[words[index].0..words.get(end)?.1];
        (fold(matched) == expected).then_some((index, width))
    })
}

fn variant_key(text: &str) -> String {
    normalize(text)
        .split([' ', '-'])
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}
