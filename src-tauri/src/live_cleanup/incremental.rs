use std::{future::Future, ops::Range, sync::Arc, time::Duration};

use anyhow::Result;
use tokio::{
    sync::{mpsc, oneshot},
    task::JoinHandle,
};
use tokio_util::sync::CancellationToken;

use super::{clean, failure_code, LiveCleanup, MAX_INPUT_BYTES, TIMEOUT};
use crate::{format::finalize_without_model, vocabulary};

pub(crate) struct Completion {
    pub(crate) cleanup: LiveCleanup,
    pub(crate) failure: Option<&'static str>,
    pub(crate) reused: usize,
    pub(crate) repolished: usize,
    pub(crate) after_stop: usize,
}

impl Completion {
    pub(crate) fn new(result: Result<LiveCleanup>, text: &str, dictionary: &[String]) -> Self {
        let (cleanup, failure) = result.map_or_else(
            |err| {
                (
                    finalize_without_model(text, dictionary),
                    Some(failure_code(&err)),
                )
            },
            |cleanup| (cleanup, None),
        );
        Self {
            cleanup,
            failure,
            reused: 0,
            repolished: 0,
            after_stop: 0,
        }
    }
}

/// Owned by one realtime session. Dropping it also stops its HTTP work.
pub(crate) struct Incremental {
    commits: Option<mpsc::UnboundedSender<String>>,
    finish: Option<oneshot::Sender<Finish>>,
    worker: JoinHandle<Option<Completion>>,
    prefix: String,
    ends: Vec<usize>,
}

struct Finish {
    text: String,
    dictionary: Arc<[String]>,
    pieces: Vec<Piece>,
}

struct Piece {
    range: Range<usize>,
    cached_at: Option<usize>,
    committed: bool,
}

impl Incremental {
    pub(crate) fn new(
        model: String,
        entries: Vec<vocabulary::Entry>,
        dictionary: Vec<String>,
        cancellation: CancellationToken,
    ) -> Self {
        let model: Arc<str> = model.into();
        Self::spawn(
            entries,
            dictionary,
            cancellation,
            move |text, dictionary| {
                let model = model.clone();
                async move { clean(&model, &text, &dictionary).await }
            },
        )
    }

    fn spawn<F, Fut>(
        entries: Vec<vocabulary::Entry>,
        dictionary: Vec<String>,
        cancellation: CancellationToken,
        mut polish: F,
    ) -> Self
    where
        F: FnMut(String, Arc<[String]>) -> Fut + Send + 'static,
        Fut: Future<Output = Result<LiveCleanup>> + Send,
    {
        let (commits, mut pending) = mpsc::unbounded_channel::<String>();
        let (finish, mut finishing) = oneshot::channel::<Finish>();
        let dictionary: Arc<[String]> = dictionary.into();
        let worker = tokio::spawn(async move {
            tokio::select! {
                biased;
                _ = cancellation.cancelled() => None,
                result = async {
                    let mut cache = Vec::new();
                    let mut failed = false;
                    let request = loop {
                        tokio::select! {
                            biased;
                            request = &mut finishing => break request.ok()?,
                            Some(raw) = pending.recv(), if !failed => {
                                let text = vocabulary::apply(&raw, &entries).text;
                                let result = polish(text.clone(), dictionary.clone()).await;
                                failed = result.as_ref().map_or(true, |cleanup| cleanup.reason.is_some());
                                cache.push((text, result));
                            }
                        }
                    };
                    if request.dictionary != dictionary {
                        cache.clear();
                    }
                    Some(request.resolve(cache, polish).await)
                } => result,
            }
        });
        Self {
            commits: Some(commits),
            finish: Some(finish),
            worker,
            prefix: String::new(),
            ends: Vec::new(),
        }
    }

    /// The recognizer only enqueues confirmed segments. Bound the queued input by the
    /// existing whole-dictation size limit, keeping any remaining text for the final pass.
    pub(crate) fn commit(&mut self, text: String) {
        let Some(commits) = &self.commits else { return };
        let space = usize::from(!self.prefix.is_empty());
        if self.prefix.len() + space + text.len() > MAX_INPUT_BYTES {
            self.commits = None;
            return;
        }
        if text.is_empty() {
            return;
        }
        if space != 0 {
            self.prefix.push(' ');
        }
        self.prefix.push_str(&text);
        self.ends.push(self.prefix.len());
        let _ = commits.send(text);
    }

    pub(crate) async fn finish(
        mut self,
        raw: &str,
        corrected: &vocabulary::Outcome,
        dictionary: Vec<String>,
        budget: Duration,
    ) -> Option<Completion> {
        let text = &corrected.text;
        let failure = |err| Completion::new(Err(err), text, &dictionary);
        if text.is_empty() || text.len() > MAX_INPUT_BYTES {
            return Some(failure(anyhow::anyhow!("unsupported dictation length")));
        }
        let request = Finish {
            text: text.clone(),
            dictionary: dictionary.clone().into(),
            pieces: self.pieces(raw, corrected),
        };
        let _ = self.finish.take()?.send(request);
        match tokio::time::timeout(budget.min(TIMEOUT), &mut self.worker).await {
            Ok(Ok(completion)) => completion,
            Ok(Err(err)) => Some(failure(err.into())),
            Err(_) => Some(failure(anyhow::anyhow!(super::TIMED_OUT))),
        }
    }

    fn pieces(&self, raw: &str, corrected: &vocabulary::Outcome) -> Vec<Piece> {
        let mut pieces = Vec::new();
        let mut start = 0;
        let mut first = 0;
        if raw == self.prefix
            || raw
                .strip_prefix(&self.prefix)
                .is_some_and(|tail| tail.starts_with(' '))
        {
            let mut edits = corrected.applied.iter().peekable();
            let (mut removed, mut added) = (0, 0);
            for (index, &end) in self.ends.iter().enumerate() {
                while let Some(edit) = edits.next_if(|edit| edit.end <= end) {
                    removed += edit.end - edit.start;
                    added += edit.to.len();
                }
                // A replacement can span a pause. Its canonical term must stay whole.
                if edits.peek().is_some_and(|edit| edit.start < end) {
                    continue;
                }
                let end = end - removed + added;
                pieces.push(Piece {
                    range: start..end,
                    cached_at: (first == index).then_some(index),
                    committed: true,
                });
                start = end + 1;
                first = index + 1;
            }
        }
        if start < corrected.text.len() {
            pieces.push(Piece {
                range: start..corrected.text.len(),
                cached_at: None,
                committed: first < self.ends.len(),
            });
        }
        pieces
    }
}

impl Drop for Incremental {
    fn drop(&mut self) {
        self.worker.abort();
    }
}

impl Finish {
    async fn resolve<F, Fut>(
        self,
        cache: Vec<(String, Result<LiveCleanup>)>,
        mut polish: F,
    ) -> Completion
    where
        F: FnMut(String, Arc<[String]>) -> Fut,
        Fut: Future<Output = Result<LiveCleanup>>,
    {
        let Self {
            text,
            dictionary,
            pieces,
        } = self;
        let cached = |piece: &Piece| {
            let (input, result) = cache.get(piece.cached_at?)?;
            (input == &text[piece.range.clone()]).then_some(result)
        };
        let original = |reason| LiveCleanup {
            text: text.clone(),
            units_total: finalize_without_model(&text, &dictionary).units_total,
            units_polished: 0,
            reason,
        };
        // Only results validated against the exact final input count, including rejections.
        for result in pieces
            .iter()
            .filter_map(cached)
            .filter_map(|result| result.as_ref().ok())
        {
            if result.reason.is_some() {
                return Completion::new(Ok(original(result.reason)), &text, &dictionary);
            }
        }
        let mut completion = Completion::new(
            Ok(LiveCleanup {
                text: String::new(),
                units_total: 0,
                units_polished: 0,
                reason: None,
            }),
            &text,
            &dictionary,
        );
        let mut remaining = pieces.iter().peekable();
        while let Some(piece) = remaining.next() {
            let result = if let Some(result) = cached(piece) {
                completion.reused += 1;
                match result {
                    Ok(cleanup) => Ok(cleanup.clone()),
                    Err(err) => Err(failure_code(err)),
                }
            } else {
                // Make one request for consecutive missing pieces, including the open tail.
                let (mut end, mut committed) = (piece.range.end, piece.committed);
                while let Some(next) = remaining.next_if(|next| cached(next).is_none()) {
                    end = next.range.end;
                    committed |= next.committed;
                }
                completion.after_stop += 1;
                completion.repolished += usize::from(committed);
                polish(text[piece.range.start..end].to_owned(), dictionary.clone())
                    .await
                    .map_err(|err| failure_code(&err))
            };
            match result {
                Ok(cleanup) if cleanup.reason.is_some() => {
                    completion.cleanup = original(cleanup.reason);
                    break;
                }
                Ok(cleanup) => {
                    if !completion.cleanup.text.is_empty() {
                        completion.cleanup.text.push(' ');
                    }
                    completion.cleanup.text.push_str(&cleanup.text);
                    completion.cleanup.units_total += cleanup.units_total;
                    completion.cleanup.units_polished += cleanup.units_polished;
                }
                Err(code) => {
                    completion.cleanup = finalize_without_model(&text, &dictionary);
                    completion.failure = Some(code);
                    break;
                }
            }
        }
        completion
    }
}

#[cfg(test)]
mod tests;
