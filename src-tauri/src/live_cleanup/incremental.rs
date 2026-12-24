use std::{future::Future, sync::Arc, time::Duration};

use anyhow::Result;
use tokio::{
    sync::{mpsc, oneshot},
    task::JoinHandle,
};
use tokio_util::sync::CancellationToken;

use super::{clean, failure_code, LiveCleanup, MAX_INPUT_BYTES, TIMEOUT};
use crate::{
    format::{finalize_without_model, settled_sentence_ends},
    vocabulary,
};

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

/// Stop speculative work on unusually long open sentences. The final pass can still
/// use the full input limit, and no word boundary is invented to shorten a request.
const MAX_SPECULATIVE_BYTES: usize = 2_048;

/// Owned by one realtime session. Dropping it also stops its HTTP work.
pub(crate) struct Incremental {
    commits: Option<mpsc::UnboundedSender<String>>,
    finish: Option<oneshot::Sender<Finish>>,
    worker: JoinHandle<Option<Completion>>,
    queued_bytes: usize,
}

struct Finish {
    raw: String,
    corrected: vocabulary::Outcome,
    dictionary: Arc<[String]>,
    contextual: Arc<vocabulary::Contextual>,
    had_commits: bool,
}

#[derive(Default)]
struct Speculation {
    raw: String,
    settled: Vec<Settled>,
    latest: Option<Latest>,
}

struct Settled {
    raw_end: usize,
    input: String,
    output: String,
}

struct Latest {
    settled_before: usize,
    input: String,
    cleanup: LiveCleanup,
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
            move |text, dictionary, contextual| {
                let model = model.clone();
                async move { clean(&model, &text, &dictionary, &contextual).await }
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
        F: FnMut(String, Arc<[String]>, Arc<vocabulary::Contextual>) -> Fut + Send + 'static,
        Fut: Future<Output = Result<LiveCleanup>> + Send,
    {
        let (commits, mut pending) = mpsc::unbounded_channel::<String>();
        let (finish, mut finishing) = oneshot::channel::<Finish>();
        let dictionary: Arc<[String]> = dictionary.into();
        let contextual = Arc::new(vocabulary::Contextual::from_entries(&entries));
        let worker = tokio::spawn(async move {
            tokio::select! {
                biased;
                _ = cancellation.cancelled() => None,
                result = async {
                    let mut state = Speculation::default();
                    let request = loop {
                        tokio::select! {
                            biased;
                            request = &mut finishing => break request.ok()?,
                            Some(raw) = pending.recv() => {
                                state.append(&raw);
                                while let Ok(raw) = pending.try_recv() {
                                    state.append(&raw);
                                }
                                let corrected = vocabulary::apply(&state.raw, &entries);
                                let (count, end) = state.matching_prefix(&corrected);
                                state.settled.truncate(count);
                                let input = corrected.text[end..].trim_start();
                                if input.is_empty() || input.len() > MAX_SPECULATIVE_BYTES {
                                    continue;
                                }
                                state.latest = None;
                                if let Ok(cleanup) = polish(input.to_owned(), dictionary.clone(), contextual.clone()).await {
                                    state.record(&corrected, input, cleanup, &contextual);
                                }
                            }
                        }
                    };
                    if request.dictionary != dictionary || request.contextual != contextual
                        || !request.raw.strip_prefix(&state.raw).is_some_and(|tail| {
                            state.raw.is_empty() || tail.is_empty() || tail.starts_with(char::is_whitespace)
                        })
                    {
                        state = Speculation::default();
                    }
                    Some(request.resolve(state, polish).await)
                } => result,
            }
        });
        Self {
            commits: Some(commits),
            finish: Some(finish),
            worker,
            queued_bytes: 0,
        }
    }

    pub(crate) fn commit(&mut self, text: String) {
        let Some(commits) = &self.commits else { return };
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let size = self.queued_bytes + usize::from(self.queued_bytes != 0) + text.len();
        if size > MAX_INPUT_BYTES {
            self.commits = None;
            return;
        }
        self.queued_bytes = size;
        let _ = commits.send(text.to_owned());
    }

    pub(crate) async fn finish(
        mut self,
        raw: &str,
        corrected: &vocabulary::Outcome,
        dictionary: Vec<String>,
        contextual: vocabulary::Contextual,
        budget: Duration,
    ) -> Option<Completion> {
        let text = &corrected.text;
        let failure = |err| Completion::new(Err(err), text, &dictionary);
        if text.is_empty() || text.len() > MAX_INPUT_BYTES {
            return Some(failure(anyhow::anyhow!("unsupported dictation length")));
        }
        let request = Finish {
            raw: raw.to_owned(),
            corrected: vocabulary::Outcome {
                text: text.clone(),
                applied: corrected.applied.clone(),
            },
            dictionary: dictionary.clone().into(),
            contextual: Arc::new(contextual),
            had_commits: self.queued_bytes != 0,
        };
        let _ = self.finish.take()?.send(request);
        match tokio::time::timeout(budget.min(TIMEOUT), &mut self.worker).await {
            Ok(Ok(completion)) => completion,
            Ok(Err(err)) => Some(failure(err.into())),
            Err(_) => Some(failure(anyhow::anyhow!(super::TIMED_OUT))),
        }
    }
}

impl Drop for Incremental {
    fn drop(&mut self) {
        self.worker.abort();
    }
}

/// Translate only offsets outside replacements, keeping a canonical term indivisible.
fn translate_end(end: usize, edits: &[vocabulary::Applied], to_raw: bool) -> Option<usize> {
    let (mut raw, mut corrected) = (0, 0);
    for edit in edits {
        let start = corrected + (edit.start - raw);
        let stop = start + edit.to.len();
        let (from, to, target) = if to_raw {
            (start, stop, edit.start)
        } else {
            (edit.start, edit.end, start)
        };
        if end <= from {
            return Some(target - (from - end));
        }
        if end < to {
            return None;
        }
        raw = edit.end;
        corrected = stop;
    }
    let (from, to) = if to_raw {
        (corrected, raw)
    } else {
        (raw, corrected)
    };
    Some(to + (end - from))
}

impl Speculation {
    fn append(&mut self, raw: &str) {
        if !self.raw.is_empty() {
            self.raw.push(' ');
        }
        self.raw.push_str(raw);
    }

    fn matching_prefix(&self, corrected: &vocabulary::Outcome) -> (usize, usize) {
        let mut start = 0;
        for (i, piece) in self.settled.iter().enumerate() {
            let end = translate_end(piece.raw_end, &corrected.applied, false);
            let Some(end) = end.filter(|&end| {
                corrected
                    .text
                    .get(start..end)
                    .is_some_and(|input| input.trim_start() == piece.input)
                    && corrected
                        .text
                        .get(end..)
                        .is_some_and(|tail| tail.starts_with(char::is_whitespace))
            }) else {
                return (i, start);
            };
            start = end;
        }
        (self.settled.len(), start)
    }

    fn record(
        &mut self,
        corrected: &vocabulary::Outcome,
        input: &str,
        cleanup: LiveCleanup,
        contextual: &vocabulary::Contextual,
    ) {
        let settled_before = self.settled.len();
        if cleanup.reason.is_none() {
            let offset = corrected.text.len() - input.len();
            let mut start = 0;
            let mut output_start = 0;
            let pieces: Option<Vec<_>> = settled_sentence_ends(input, &cleanup.text, contextual)
                .into_iter()
                .map(|(end, output_end)| {
                    let raw_end = translate_end(offset + end, &corrected.applied, true)?;
                    let piece = Settled {
                        raw_end,
                        input: input[start..end].trim_start().to_owned(),
                        output: cleanup.text[output_start..output_end].to_owned(),
                    };
                    start = end;
                    output_start = output_end;
                    Some(piece)
                })
                .collect();
            if let Some(pieces) = pieces {
                self.settled.extend(pieces);
            }
        }
        self.latest = Some(Latest {
            settled_before,
            input: input.to_owned(),
            cleanup,
        });
    }
}

impl Finish {
    async fn resolve<F, Fut>(self, state: Speculation, mut polish: F) -> Completion
    where
        F: FnMut(String, Arc<[String]>, Arc<vocabulary::Contextual>) -> Fut,
        Fut: Future<Output = Result<LiveCleanup>>,
    {
        let (mut count, end) = state.matching_prefix(&self.corrected);
        let text = &self.corrected.text;
        let dictionary = &self.dictionary;
        // The most recent validated response may cover sentences it just settled.
        // Reuse that entire response only if its original input still matches exactly.
        let latest = state.latest.filter(|latest| {
            if latest.settled_before > count {
                return false;
            }
            let start = latest
                .settled_before
                .checked_sub(1)
                .map_or(Some(0), |index| {
                    translate_end(state.settled[index].raw_end, &self.corrected.applied, false)
                });
            start.is_some_and(|start| text[start..].trim_start() == latest.input)
        });
        let (result, after_stop) = match latest {
            Some(latest) => {
                count = latest.settled_before;
                (Ok(latest.cleanup), 0)
            }
            None => (
                polish(
                    text[end..].trim_start().to_owned(),
                    dictionary.clone(),
                    self.contextual.clone(),
                )
                .await,
                1,
            ),
        };
        let mut completion = Completion::new(result, text, dictionary);
        completion.after_stop = after_stop;
        completion.repolished = after_stop * usize::from(self.had_commits);
        if completion.failure.is_some() {
            return completion;
        }
        if completion.cleanup.reason.is_some() {
            completion.cleanup.text = text.clone();
            completion.cleanup.units_total = finalize_without_model(text, dictionary).units_total;
            return completion;
        }
        completion.reused = count + usize::from(after_stop == 0);
        if count != 0 {
            let prefix: String = state.settled[..count]
                .iter()
                .map(|piece| piece.output.as_str())
                .collect();
            completion.cleanup.text.insert_str(0, &prefix);
            completion.cleanup.units_total += count;
            completion.cleanup.units_polished += count;
        }
        completion
    }
}

#[cfg(test)]
mod tests;
