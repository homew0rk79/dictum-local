use std::path::Path;

use anyhow::Result;
use tokio::sync::mpsc;

use super::{
    prosody,
    realtime::{RealtimeEvent, RealtimeSession},
    TranscribeOpts,
};

const LEAD_PAD_SAMPLES: usize = 8_000; // 0.5 s at 16 kHz
const TAIL_PAD_SAMPLES: usize = 24_000; // 1.5 s at 16 kHz
/// An endpoint over empty text is only silence (or speech that just began): resetting would
/// discard the audio the recognizer is about to decode, so it is ignored.
fn endpoint_has_speech(raw: &str) -> bool {
    !raw.trim().is_empty()
}
const MAX_SEGMENT_SAMPLES: usize = 16_000 * 30;
/// Tone of every sentence of a finished segment, judged on the audio up to its own end when the
/// recognizer gave token timestamps (sherpa-onnx exposes them for Nemotron).
fn judge_sentences(
    audio: &[f32],
    dropped_samples: usize,
    raw: &str,
    result: Option<&sherpa_onnx::RecognizerResult>,
    enabled: bool,
) -> Vec<Option<prosody::Tone>> {
    let (tokens, timestamps) = result.map_or((&[][..], None), |r| {
        (&r.tokens[..], r.timestamps.as_deref())
    });
    prosody::segment_tones(
        audio,
        raw,
        tokens,
        timestamps,
        dropped_samples as f32 / 16_000.0,
        enabled,
    )
}
pub(super) fn native(opts: &TranscribeOpts, root: &Path) -> Result<RealtimeSession> {
    let model = super::native::model(&opts.model)?;
    let root = root.to_owned();
    let options = opts.clone();
    let (audio_tx, mut audio_rx) = mpsc::channel::<Vec<i16>>(32);
    let (event_tx, events) = mpsc::channel(64);
    std::thread::spawn(move || {
        let result = super::native::with_online(&root, &model, |recognizer| {
            let stream = recognizer.create_stream();
            if let Some(lang) = &options.language {
                stream.set_option("language", lang);
            }
            let mut committed = String::new();
            // Finished segments (raw text + one tone per sentence) and the audio of the open one;
            // `segment_dropped` counts the samples trimmed from its front (token times need them).
            let mut segments: Vec<prosody::Segment> = Vec::new();
            let mut segment_audio: Vec<f32> = Vec::new();
            let mut segment_dropped = 0usize;
            // Leading silence: without it the model drops the first word of the stream.
            stream.accept_waveform(16000, &[0.0; LEAD_PAD_SAMPLES]);
            while let Some(samples) = audio_rx.blocking_recv() {
                if options.cancellation.is_cancelled() {
                    break;
                }
                let end = samples.is_empty();
                let samples: Vec<f32> = samples.into_iter().map(|s| s as f32 / 32768.0).collect();
                stream.accept_waveform(16000, &samples);
                segment_audio.extend_from_slice(&samples);
                if segment_audio.len() > MAX_SEGMENT_SAMPLES {
                    let excess = segment_audio.len() - MAX_SEGMENT_SAMPLES;
                    segment_audio.drain(..excess);
                    segment_dropped += excess;
                }
                if end {
                    // Trailing silence flushes the last word. Padding decodes faster than real
                    // time, so it adds a fraction of its length to the stop latency, not all of it.
                    stream.accept_waveform(16000, &[0.0; TAIL_PAD_SAMPLES]);
                    stream.input_finished();
                }
                while recognizer.is_ready(&stream) {
                    recognizer.decode(&stream);
                }
                let result = recognizer.get_result(&stream);
                let raw = result.as_ref().map(|r| r.text.clone()).unwrap_or_default();
                let text = if committed.is_empty() {
                    raw.clone()
                } else {
                    format!("{committed} {raw}")
                };
                let event = if end {
                    if !raw.trim().is_empty() {
                        let tones = judge_sentences(
                            &segment_audio,
                            segment_dropped,
                            &raw,
                            result.as_ref(),
                            options.intonation_questions,
                        );
                        segments.push(prosody::Segment { text: raw, tones });
                    }
                    RealtimeEvent::Final(prosody::join_segments(
                        &segments,
                        options.intonation_questions,
                    ))
                } else if recognizer.is_endpoint(&stream) && endpoint_has_speech(&raw) {
                    let tones = judge_sentences(
                        &segment_audio,
                        segment_dropped,
                        &raw,
                        result.as_ref(),
                        options.intonation_questions,
                    );
                    let segment = prosody::Segment { text: raw, tones };
                    let rendered = segment.render(options.intonation_questions);
                    segments.push(segment);
                    segment_audio.clear();
                    segment_dropped = 0;
                    committed = text.clone();
                    recognizer.reset(&stream);
                    // Fresh left context: without it the next short phrase after a pause is lost.
                    stream.accept_waveform(16000, &[0.0; LEAD_PAD_SAMPLES]);
                    RealtimeEvent::Committed {
                        text,
                        segment: rendered,
                    }
                } else {
                    RealtimeEvent::Partial(text)
                };
                if event_tx.blocking_send(event).is_err() || end {
                    break;
                }
            }
            Ok(())
        });
        if let Err(e) = result {
            let _ = event_tx.blocking_send(RealtimeEvent::Error(e.to_string()));
        }
    });
    Ok(RealtimeSession { audio_tx, events })
}
