//! Question intonation for the local streaming path.
//!
//! Nemotron sometimes emits "¿…?" on its own, but it is unreliable: it misses questions and
//! marks statements. We therefore look at the pitch of the end of every sentence: a final rise
//! over the preceding stretch marks a question, a clear fall overrides a spurious "¿…?".
//!
//! F0 is tracked with YIN (cumulative-mean-normalised difference), a Viterbi pass over the
//! candidates (continuity beats octave errors) and a light clean-up. Everything is pure, runs
//! once per sentence (never per chunk), keeps no audio and never logs text.

const SAMPLE_RATE: f32 = 16_000.0;
const HOP: usize = 160; // 10 ms
const HOP_MS: u32 = 10;
const WINDOW: usize = 512; // YIN integration window (32 ms)
const TAU_MIN: usize = 32; // 500 Hz
const TAU_MAX: usize = 320; // 50 Hz
const FRAME: usize = WINDOW + TAU_MAX;
const RMS_WINDOW: usize = 400;
const MIN_HZ: f32 = 60.0;
const MAX_HZ: f32 = 450.0;
const VOICED_CMNDF: f32 = 0.50;
const CANDIDATE_CMNDF: f32 = 0.60;
const SURE_CMNDF: f32 = 0.12;
const MAX_CANDIDATES: usize = 4;
const JUMP_COST: f32 = 0.06; // per semitone between consecutive frames
const MAX_JUMP_ST: f32 = 7.0;
const RANGE_RATIO: f32 = 1.8;
/// 3 s of audio before the cut are analysed; the features only need ~1 s of voiced speech.
const ANALYSIS_SAMPLES: usize = 48_000;
const TRIM_FRAMES: usize = 2; // creaky tail
const FINAL_FRAMES: usize = 25; // 250 ms of voiced frames
const PRE_FRAMES: usize = 25;
const MIN_PRE_FRAMES: usize = 8;
const MIN_FINAL_FRAMES: usize = 12;
const MAX_SPAN_S: f32 = 0.8;
const MIN_VOICED_MS: u32 = 300;

/// Leading silence fed to the recognizer before the audio of every segment (token timestamps
/// count it) and the delay with which Nemotron stamps a token relative to the acoustics.
pub const LEAD_PAD_S: f32 = 0.5;
const TOKEN_LAG_S: f32 = 0.2;
const MIN_CUT_SAMPLES: usize = 8_000;

const DEFAULT_RISE_ST: f32 = 2.0;
const DEFAULT_FALL_ST: f32 = -1.0;
const DEFAULT_FALL_SLOPE: f32 = -2.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Contour {
    pub voiced_ms: u32,
    /// Median F0 of the last ~80 ms of the final stretch vs. the preceding ~250 ms of voiced
    /// frames, in semitones. Positive = the sentence ends higher than it was.
    pub end_vs_body_st: f32,
    /// Linear-fit slope over the final ~250 ms of voiced frames, in semitones per second.
    pub final_slope_st: f32,
    /// Max - min of the final stretch, in semitones.
    pub excursion_st: f32,
    /// Median F0 of the last ~80 ms vs. the median of the whole analysed window, in semitones.
    pub end_vs_med_st: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Rising,
    Falling,
    Flat,
}

/// One finished segment: its raw recognizer text and one tone per sentence of that text.
#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub text: String,
    pub tones: Vec<Option<Tone>>,
}

fn median(values: &[f32]) -> f32 {
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let n = sorted.len();
    if n == 0 {
        0.0
    } else if n % 2 == 1 {
        sorted[n / 2]
    } else {
        (sorted[n / 2 - 1] + sorted[n / 2]) / 2.0
    }
}

fn semitones(a: f32, b: f32) -> f32 {
    12.0 * (a / b).log2()
}

/// YIN cumulative-mean-normalised difference for lags 0..=TAU_MAX. `x` needs FRAME samples.
fn cmndf(x: &[f32]) -> [f32; TAU_MAX + 1] {
    let mut out = [1.0f32; TAU_MAX + 1];
    let mut running = 0.0f64;
    for tau in 1..=TAU_MAX {
        let mut d = 0.0f32;
        for (a, b) in x[..WINDOW].iter().zip(&x[tau..tau + WINDOW]) {
            let diff = a - b;
            d += diff * diff;
        }
        running += d as f64;
        out[tau] = (d as f64 * tau as f64 / running.max(1e-12)) as f32;
    }
    out
}

/// Local minima of the CMNDF with parabolic interpolation: (F0 in Hz, CMNDF), best first.
fn candidates(cm: &[f32; TAU_MAX + 1]) -> Vec<(f32, f32)> {
    let mut out = Vec::new();
    for t in TAU_MIN + 1..TAU_MAX {
        if cm[t] < CANDIDATE_CMNDF && cm[t] <= cm[t - 1] && cm[t] < cm[t + 1] {
            let (a, b, c) = (cm[t - 1], cm[t], cm[t + 1]);
            let den = a - 2.0 * b + c;
            let off = if den.abs() > 1e-12 {
                0.5 * (a - c) / den
            } else {
                0.0
            };
            out.push((SAMPLE_RATE / (t as f32 + off), b));
        }
    }
    out.sort_by(|p, q| p.1.total_cmp(&q.1));
    out.truncate(MAX_CANDIDATES);
    out
}

/// Best path through one run of frames that all have candidates (continuity beats octave errors).
fn viterbi(run: &[Vec<(f32, f32)>]) -> Vec<(f32, f32)> {
    let mut cost: Vec<f32> = run[0].iter().map(|c| c.1).collect();
    let mut back: Vec<Vec<usize>> = Vec::with_capacity(run.len());
    for k in 1..run.len() {
        let mut next = Vec::with_capacity(run[k].len());
        let mut bp = Vec::with_capacity(run[k].len());
        for &(f, v) in &run[k] {
            let (mut best, mut best_m) = (f32::INFINITY, 0);
            for (m, &(pf, _)) in run[k - 1].iter().enumerate() {
                let c = cost[m] + JUMP_COST * semitones(f, pf).abs();
                if c < best {
                    best = c;
                    best_m = m;
                }
            }
            next.push(best + v);
            bp.push(best_m);
        }
        cost = next;
        back.push(bp);
    }
    let mut m = cost
        .iter()
        .enumerate()
        .min_by(|a, b| a.1.total_cmp(b.1))
        .map_or(0, |(i, _)| i);
    let mut path = vec![m];
    for bp in back.iter().rev() {
        m = bp[m];
        path.push(m);
    }
    path.reverse();
    path.iter().enumerate().map(|(k, &m)| run[k][m]).collect()
}

/// F0 per 10 ms hop (0.0 = unvoiced). The speaker's range is estimated from the audio itself.
pub fn pitch_track(samples: &[f32]) -> Vec<f32> {
    if samples.len() < FRAME {
        return Vec::new();
    }
    let n = (samples.len() - FRAME) / HOP + 1;
    let rms: Vec<f32> = (0..n)
        .map(|i| {
            let w = &samples[i * HOP..i * HOP + RMS_WINDOW];
            (w.iter().map(|v| v * v).sum::<f32>() / RMS_WINDOW as f32).sqrt()
        })
        .collect();
    let gate = (rms.iter().copied().fold(0.0, f32::max) * 0.03).max(1e-4);
    let mut cands: Vec<Vec<(f32, f32)>> = (0..n)
        .map(|i| {
            if rms[i] < gate {
                return Vec::new();
            }
            candidates(&cmndf(&samples[i * HOP..i * HOP + FRAME]))
                .into_iter()
                .filter(|&(f, _)| (MIN_HZ..=MAX_HZ).contains(&f))
                .collect()
        })
        .collect();
    let sure: Vec<f32> = cands
        .iter()
        .filter_map(|c| c.first().filter(|p| p.1 < SURE_CMNDF).map(|p| p.0))
        .collect();
    if sure.len() >= 10 {
        let med = median(&sure);
        let (lo, hi) = (med / RANGE_RATIO, med * RANGE_RATIO);
        for c in &mut cands {
            c.retain(|&(f, _)| (lo..=hi).contains(&f));
        }
    }
    let mut f0 = vec![0.0f32; n];
    let mut i = 0;
    while i < n {
        if cands[i].is_empty() {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < n && !cands[j].is_empty() {
            j += 1;
        }
        for (k, (f, conf)) in viterbi(&cands[i..j]).into_iter().enumerate() {
            if conf <= VOICED_CMNDF {
                f0[i + k] = f;
            }
        }
        i = j;
    }
    f0
}

/// Drops frames more than MAX_JUMP_ST from the running median of their neighbours, drops voiced
/// islands shorter than 4 frames and smooths with a 5-frame median.
fn clean_track(f0: &[f32]) -> Vec<f32> {
    let mut f = f0.to_vec();
    let st: Vec<f32> = f
        .iter()
        .map(|&v| if v > 0.0 { 12.0 * v.log2() } else { 0.0 })
        .collect();
    for i in 0..f.len() {
        if f[i] <= 0.0 {
            continue;
        }
        let lo = i.saturating_sub(8);
        let hi = (i + 9).min(f.len());
        let near: Vec<f32> = (lo..hi)
            .filter(|&k| k != i && f[k] > 0.0)
            .map(|k| st[k])
            .collect();
        if near.len() >= 3 && (st[i] - median(&near)).abs() > MAX_JUMP_ST {
            f[i] = 0.0;
        }
    }
    let mut i = 0;
    while i < f.len() {
        if f[i] > 0.0 {
            let mut j = i;
            while j < f.len() && f[j] > 0.0 {
                j += 1;
            }
            if j - i < 4 {
                f[i..j].fill(0.0);
            }
            i = j;
        } else {
            i += 1;
        }
    }
    let mut g = f.clone();
    for i in 0..f.len() {
        if f[i] > 0.0 {
            let lo = i.saturating_sub(2);
            let hi = (i + 3).min(f.len());
            let w: Vec<f32> = (lo..hi).filter(|&k| f[k] > 0.0).map(|k| f[k]).collect();
            g[i] = median(&w);
        }
    }
    g
}

fn contour_of(f0: &[f32]) -> Option<Contour> {
    let voiced: Vec<usize> = (0..f0.len()).filter(|&i| f0[i] > 0.0).collect();
    if voiced.len() < (MIN_VOICED_MS / HOP_MS) as usize {
        return None;
    }
    let med = median(&voiced.iter().map(|&i| f0[i]).collect::<Vec<_>>());
    let mut st: Vec<f32> = voiced.iter().map(|&i| semitones(f0[i], med)).collect();
    let mut t: Vec<f32> = voiced
        .iter()
        .map(|&i| i as f32 * HOP_MS as f32 / 1000.0)
        .collect();
    st.truncate(st.len().saturating_sub(TRIM_FRAMES));
    t.truncate(st.len());
    let last = *t.last()?;
    let kept = t.iter().filter(|&&x| x >= last - MAX_SPAN_S).count();
    let len = kept.min(FINAL_FRAMES);
    if len < MIN_FINAL_FRAMES {
        return None;
    }
    let split = st.len() - len;
    let (fin, fin_t) = (&st[split..], &t[split..]);
    let pre = &st[split.saturating_sub(PRE_FRAMES)..split];
    if pre.len() < MIN_PRE_FRAMES {
        return None;
    }
    let tail = median(&fin[fin.len() - 8..]);
    // Least-squares slope of the final stretch.
    let n = fin.len() as f32;
    let (mt, ms) = (fin_t.iter().sum::<f32>() / n, fin.iter().sum::<f32>() / n);
    let num: f32 = fin_t
        .iter()
        .zip(fin)
        .map(|(x, y)| (x - mt) * (y - ms))
        .sum();
    let den: f32 = fin_t.iter().map(|x| (x - mt) * (x - mt)).sum();
    let max = fin.iter().copied().fold(f32::MIN, f32::max);
    let min = fin.iter().copied().fold(f32::MAX, f32::min);
    Some(Contour {
        voiced_ms: voiced.len() as u32 * HOP_MS,
        end_vs_body_st: tail - median(pre),
        final_slope_st: if den > 0.0 { num / den } else { 0.0 },
        excursion_st: max - min,
        end_vs_med_st: tail,
    })
}

/// Pitch features of the end of `samples` (only the last 3 s are analysed).
pub fn final_contour(samples: &[f32]) -> Option<Contour> {
    let window = &samples[samples.len().saturating_sub(ANALYSIS_SAMPLES)..];
    contour_of(&clean_track(&pitch_track(window)))
}

fn env_f32(name: &str, default: f32) -> f32 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.trim().parse::<f32>().ok())
        .unwrap_or(default)
}

/// `None` = not enough voiced speech to judge. Thresholds (semitones) can be overridden with
/// DICTUM_PROSODY_RISE_ST (rising: end vs. body >= this), DICTUM_PROSODY_FALL_ST and
/// DICTUM_PROSODY_SLOPE_ST (falling: end vs. body <= FALL and final slope <= SLOPE st/s).
pub fn tone(c: &Contour) -> Option<Tone> {
    if c.voiced_ms < MIN_VOICED_MS {
        return None;
    }
    let rise = env_f32("DICTUM_PROSODY_RISE_ST", DEFAULT_RISE_ST);
    let fall = env_f32("DICTUM_PROSODY_FALL_ST", DEFAULT_FALL_ST);
    let slope = env_f32("DICTUM_PROSODY_SLOPE_ST", DEFAULT_FALL_SLOPE);
    Some(if c.end_vs_body_st >= rise {
        Tone::Rising
    } else if c.end_vs_body_st <= fall && c.final_slope_st <= slope {
        Tone::Falling
    } else {
        Tone::Flat
    })
}

fn is_terminal(c: char) -> bool {
    matches!(c, '.' | '!' | '?')
}

/// Byte ranges of the sentences of `text`: split after . ! ? followed by whitespace or the end.
fn sentence_ranges(text: &str) -> Vec<(usize, usize)> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut out = Vec::new();
    let mut start = 0;
    for (n, &(i, c)) in chars.iter().enumerate() {
        let boundary = chars
            .get(n + 1)
            .is_none_or(|(_, next)| next.is_whitespace());
        if is_terminal(c) && boundary {
            out.push((start, i + c.len_utf8()));
            start = i + c.len_utf8();
        }
    }
    out.push((start, text.len()));
    out.into_iter()
        .filter_map(|(a, b)| {
            let s = &text[a..b];
            let lead = s.len() - s.trim_start().len();
            let trimmed = s.trim();
            (!trimmed.is_empty()).then_some((a + lead, a + lead + trimmed.len()))
        })
        .collect()
}

/// Stream time (s) of the last word before every sentence-final punctuation token. The
/// punctuation token itself is emitted late (often when the next sentence starts).
fn sentence_cuts(tokens: &[String], timestamps: &[f32]) -> Vec<f32> {
    let mut cuts = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        let t = token.trim();
        let punct = !t.is_empty() && t.chars().all(is_terminal);
        let next_ok = tokens
            .get(i + 1)
            .is_none_or(|n| n.starts_with(char::is_whitespace));
        if !(punct && next_ok) {
            continue;
        }
        let word = (0..i).rev().find(|&j| {
            let w = tokens[j].trim();
            !w.is_empty() && !w.chars().all(is_terminal)
        });
        if let Some(ts) = word.and_then(|j| timestamps.get(j)) {
            cuts.push(*ts);
        }
    }
    cuts
}

/// Question words: a falling contour is normal there, so a "¿…?" on them is never removed.
const WH_WORDS: [&str; 14] = [
    "que", "quien", "quienes", "cual", "cuales", "cuando", "como", "donde", "adonde", "cuanto",
    "cuanta", "cuantos", "cuantas", "por",
];

fn strip_accent(c: char) -> char {
    match c {
        'á' => 'a',
        'é' => 'e',
        'í' => 'i',
        'ó' => 'o',
        'ú' => 'u',
        other => other,
    }
}

fn starts_with_wh(sentence: &str) -> bool {
    let word: String = sentence
        .trim_start_matches('¿')
        .chars()
        .take_while(|c| c.is_alphabetic())
        .flat_map(char::to_lowercase)
        .map(strip_accent)
        .collect();
    WH_WORDS.contains(&word.as_str())
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    let first: String = chars
        .next()
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_default();
    format!("{first}{}", chars.as_str())
}

/// Applies one sentence's tone: wraps a rising statement in ¿…?, or unwraps a falling yes/no
/// "¿…?" the recognizer invented. Anything else is returned untouched.
fn apply_tone(sentence: &str, tone: Option<Tone>) -> String {
    match tone {
        Some(Tone::Rising) => {
            let body = sentence.strip_suffix('.').unwrap_or(sentence).trim();
            let marked = body.contains(['¿', '?', '¡', '!']) || sentence.ends_with(['!', '?']);
            if marked || body.split_whitespace().count() < 2 {
                return sentence.to_string();
            }
            format!("¿{}?", capitalize(body))
        }
        Some(Tone::Falling) => {
            let whole = sentence.starts_with('¿')
                && sentence.ends_with('?')
                && sentence.matches('¿').count() == 1
                && sentence.matches('?').count() == 1;
            if !whole || starts_with_wh(sentence) {
                return sentence.to_string();
            }
            let inner = &sentence['¿'.len_utf8()..sentence.len() - 1];
            format!("{}.", capitalize(inner.trim()))
        }
        _ => sentence.to_string(),
    }
}

/// Final text of a segment: each sentence gets the tone judged for it.
pub fn apply_tones(text: &str, tones: &[Option<Tone>]) -> String {
    sentence_ranges(text)
        .iter()
        .enumerate()
        .map(|(k, &(a, b))| apply_tone(&text[a..b], tones.get(k).copied().flatten()))
        .collect::<Vec<_>>()
        .join(" ")
}

fn log_contour(label: &str, c: &Contour, tone: Option<Tone>) {
    if std::env::var_os("DICTUM_LOCAL_TIMINGS").is_some() {
        let flag = |t: Tone| tone.map_or("none", |x| if x == t { "true" } else { "false" });
        eprintln!(
            "[prosody] {label} voiced_ms={} end_vs_body_st={:.2} final_slope_st={:.2} excursion_st={:.2} end_vs_med_st={:.2} rising={} falling={}",
            c.voiced_ms,
            c.end_vs_body_st,
            c.final_slope_st,
            c.excursion_st,
            c.end_vs_med_st,
            flag(Tone::Rising),
            flag(Tone::Falling),
        );
    }
}

/// One tone per sentence of `text`. With token timestamps every sentence is judged on the audio
/// up to its own end; without them (or when tokens and text disagree) only the last sentence is
/// judged, on the whole segment. `audio_start_s` is the stream time of `audio[0]` without the
/// leading pad. With DICTUM_LOCAL_TIMINGS set it prints numbers only.
pub fn segment_tones(
    audio: &[f32],
    text: &str,
    tokens: &[String],
    timestamps: Option<&[f32]>,
    audio_start_s: f32,
    enabled: bool,
) -> Vec<Option<Tone>> {
    let sentences = sentence_ranges(text);
    let mut tones = vec![None; sentences.len()];
    if !enabled || sentences.is_empty() {
        return tones;
    }
    let ends_with_punct = text.trim_end().ends_with(is_terminal);
    let marked = sentences.len() - usize::from(!ends_with_punct);
    let cuts = match timestamps {
        Some(ts) if ts.len() == tokens.len() => sentence_cuts(tokens, ts),
        _ => Vec::new(),
    };
    let per_sentence = !cuts.is_empty() && cuts.len() == marked;
    for (k, tone) in tones.iter_mut().enumerate() {
        let last = k + 1 == sentences.len();
        let end = if last || !per_sentence {
            audio.len()
        } else {
            let s = cuts[k] - LEAD_PAD_S - TOKEN_LAG_S - audio_start_s;
            ((s.max(0.0) * SAMPLE_RATE) as usize).min(audio.len())
        };
        if (!last && !per_sentence) || end < MIN_CUT_SAMPLES {
            continue;
        }
        if let Some(c) = final_contour(&audio[..end]) {
            *tone = self::tone(&c);
            let (a, b) = sentences[k];
            let asr_q = text[a..b].contains(['¿', '?']);
            log_contour(
                &format!("sentence={}/{} asr_q={asr_q}", k + 1, sentences.len()),
                &c,
                *tone,
            );
        }
    }
    tones
}

/// Joins finished segments with single spaces, applying the per-sentence tones when `questions`.
pub fn join_segments(segments: &[Segment], questions: bool) -> String {
    segments
        .iter()
        .map(|segment| segment.render(questions))
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

impl Segment {
    pub(super) fn render(&self, questions: bool) -> String {
        if questions {
            apply_tones(self.text.trim(), &self.tones)
        } else {
            self.text.trim().to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Harmonic tone: 1.1 s steady at `from` Hz, then a linear glide to `to` Hz over the last 400 ms.
    fn glide(from: f32, to: f32) -> Vec<f32> {
        let total = 24_000;
        let glide_start = total - 6_400;
        let mut phase = 0.0f32;
        (0..total)
            .map(|i| {
                let f = if i < glide_start {
                    from
                } else {
                    from + (to - from) * (i - glide_start) as f32 / 6_400.0
                };
                phase += 2.0 * std::f32::consts::PI * f / SAMPLE_RATE;
                (1..=4)
                    .map(|k| (phase * k as f32).sin() / k as f32)
                    .sum::<f32>()
                    * 0.2
            })
            .collect()
    }

    fn contour(from: f32, to: f32) -> Contour {
        final_contour(&glide(from, to)).expect("voiced")
    }

    #[test]
    fn rising_glide_is_detected() {
        let c = contour(150.0, 230.0);
        assert!(c.end_vs_body_st > 4.0, "{c:?}");
        assert!(c.final_slope_st > 4.0, "{c:?}");
        assert_eq!(tone(&c), Some(Tone::Rising));
    }

    #[test]
    fn falling_glide_is_falling() {
        let c = contour(230.0, 150.0);
        assert!(c.end_vs_body_st < -4.0, "{c:?}");
        assert_eq!(tone(&c), Some(Tone::Falling));
    }

    #[test]
    fn flat_tone_is_flat() {
        let c = contour(180.0, 180.0);
        assert!(c.end_vs_body_st.abs() < 1.0, "{c:?}");
        assert_eq!(tone(&c), Some(Tone::Flat));
    }

    #[test]
    fn rise_is_relative_to_the_speaker_not_absolute() {
        // A deep male voice and a high voice with the same 5-semitone rise.
        for base in [95.0f32, 220.0] {
            let c = contour(base, base * 2f32.powf(5.0 / 12.0));
            assert_eq!(tone(&c), Some(Tone::Rising), "{base}: {c:?}");
            assert!((c.end_vs_body_st - 5.0).abs() < 1.5, "{base}: {c:?}");
        }
    }

    #[test]
    fn octave_errors_do_not_fake_a_rise() {
        // Steady 150 Hz voice whose last 300 ms alternate pulse amplitudes (period doubling), the
        // classic case where a per-frame argmin jumps to 75 Hz.
        let mut x = glide(150.0, 150.0);
        let n = x.len();
        let period = (SAMPLE_RATE / 150.0) as usize;
        for (i, s) in x.iter_mut().enumerate().skip(n - 4_800) {
            if (i / period) % 2 == 1 {
                *s *= 0.55;
            }
        }
        let c = final_contour(&x).expect("voiced");
        assert!(c.end_vs_body_st.abs() < 3.0, "{c:?}");
        assert_ne!(tone(&c), Some(Tone::Rising), "{c:?}");
    }

    #[test]
    fn isolated_octave_jumps_are_removed_from_the_track() {
        let mut track = vec![0.0; 5];
        track.extend(vec![120.0; 40]);
        for i in [12usize, 13, 30] {
            track[i] = 240.0;
        }
        let cleaned = clean_track(&track);
        assert!(
            cleaned.iter().all(|&v| v == 0.0 || (v - 120.0).abs() < 1.0),
            "{cleaned:?}"
        );
    }

    #[test]
    fn silence_has_no_contour() {
        assert!(final_contour(&[0.0; 24_000]).is_none());
        assert!(final_contour(&[]).is_none());
    }

    #[test]
    fn white_noise_is_never_rising() {
        let mut state = 12345u32;
        let noise: Vec<f32> = (0..24_000)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                ((state >> 8) as f32 / (1u32 << 24) as f32 - 0.5) * 0.6
            })
            .collect();
        let tone = final_contour(&noise).and_then(|c| tone(&c));
        assert_ne!(tone, Some(Tone::Rising));
    }

    fn manual(voiced_ms: u32, rise: f32, slope: f32) -> Contour {
        Contour {
            voiced_ms,
            end_vs_body_st: rise,
            final_slope_st: slope,
            excursion_st: 0.0,
            end_vs_med_st: 0.0,
        }
    }

    #[test]
    fn short_voiced_stretch_is_inconclusive() {
        assert_eq!(tone(&manual(200, 9.0, 9.0)), None);
    }

    #[test]
    fn thresholds_decide_rising_falling_and_flat() {
        assert_eq!(tone(&manual(600, 2.5, -4.0)), Some(Tone::Rising));
        assert_eq!(tone(&manual(600, 1.9, 5.0)), Some(Tone::Flat));
        assert_eq!(tone(&manual(600, -1.5, -6.0)), Some(Tone::Falling));
        // Falling needs the slope too: a small dip with a flat slope is not "clearly falling".
        assert_eq!(tone(&manual(600, -1.5, -0.5)), Some(Tone::Flat));
        assert_eq!(tone(&manual(600, -0.4, -7.0)), Some(Tone::Flat));
    }

    #[test]
    fn sentences_split_on_terminal_punctuation_only() {
        let text = "Terminé el refactor.  lo revisas hoy";
        let parts: Vec<&str> = sentence_ranges(text)
            .iter()
            .map(|&(a, b)| &text[a..b])
            .collect();
        assert_eq!(parts, ["Terminé el refactor.", "lo revisas hoy"]);
        let text = "Son 3.5 euros. ¿Hola?";
        let parts: Vec<&str> = sentence_ranges(text)
            .iter()
            .map(|&(a, b)| &text[a..b])
            .collect();
        assert_eq!(parts, ["Son 3.5 euros.", "¿Hola?"]);
        assert!(sentence_ranges("  ").is_empty());
    }

    #[test]
    fn cuts_use_the_last_word_before_each_final_punctuation() {
        let tokens: Vec<String> = [" Ho", "la", ".", " ", " Qu", "e", " ", " 3", ".", "5", "?"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let ts = [1.0, 1.2, 1.9, 1.9, 2.5, 2.6, 2.6, 3.0, 3.1, 3.2, 3.4];
        // "." after "la" (followed by a space token) and the final "?"; "3.5" is not a boundary.
        assert_eq!(sentence_cuts(&tokens, &ts), vec![1.2, 3.2]);
    }

    #[test]
    fn rising_sentence_gets_question_marks() {
        let up = Some(Tone::Rising);
        assert_eq!(apply_tone("tienes hora.", up), "¿Tienes hora?");
        assert_eq!(apply_tone("tienes hora", up), "¿Tienes hora?");
        assert_eq!(apply_tone("Son 3.5 euros", up), "¿Son 3.5 euros?");
    }

    #[test]
    fn rising_leaves_marked_or_tiny_sentences_alone() {
        let up = Some(Tone::Rising);
        for text in ["¿Qué hora es", "Qué hora es?", "Qué bien!", "Hola", ""] {
            assert_eq!(apply_tone(text, up), text);
        }
        for tone in [Some(Tone::Flat), None] {
            assert_eq!(apply_tone("lo revisas hoy", tone), "lo revisas hoy");
        }
    }

    #[test]
    fn falling_removes_a_spurious_yes_no_question() {
        let down = Some(Tone::Falling);
        assert_eq!(apply_tone("¿Lo revisas hoy?", down), "Lo revisas hoy.");
        assert_eq!(
            apply_tone("¿Primero actualizo las dependencias?", down),
            "Primero actualizo las dependencias."
        );
    }

    #[test]
    fn falling_keeps_wh_questions_tags_and_partial_marks() {
        let down = Some(Tone::Falling);
        for text in [
            "¿Qué hora es?",
            "¿Por qué falla el test?",
            "¿Cómo configuro el webhook?",
            "Hiciste el commit, ¿verdad?",
            "Hola, ¿qué tal?",
            "Lo revisas hoy.",
        ] {
            assert_eq!(apply_tone(text, down), text);
        }
    }

    #[test]
    fn tones_apply_sentence_by_sentence() {
        let text = "Terminé el refactor. lo revisas hoy";
        let tones = [Some(Tone::Flat), Some(Tone::Rising)];
        assert_eq!(
            apply_tones(text, &tones),
            "Terminé el refactor. ¿Lo revisas hoy?"
        );
        // Fewer tones than sentences: the rest stay untouched.
        assert_eq!(
            apply_tones(text, &[]),
            "Terminé el refactor. lo revisas hoy"
        );
        let both = "¿Ya terminó? ¿Lo revisas hoy?";
        assert_eq!(
            apply_tones(both, &[Some(Tone::Rising), Some(Tone::Falling)]),
            "¿Ya terminó? Lo revisas hoy."
        );
    }

    #[test]
    fn segments_join_with_single_spaces_and_tones() {
        let segment = |text: &str, tones: Vec<Option<Tone>>| Segment {
            text: text.to_string(),
            tones,
        };
        let segments = vec![
            segment("Hola", vec![Some(Tone::Flat)]),
            segment(" ", vec![]),
            segment("tienes hora ", vec![Some(Tone::Rising)]),
            segment("Gracias", vec![None]),
        ];
        assert_eq!(join_segments(&segments, true), "Hola ¿Tienes hora? Gracias");
        assert_eq!(join_segments(&segments, false), "Hola tienes hora Gracias");
        assert_eq!(join_segments(&[], true), "");
    }

    #[test]
    fn disabled_or_unalignable_segments_judge_nothing_extra() {
        let audio = glide(150.0, 230.0);
        assert_eq!(
            segment_tones(&audio, "Hola. tienes hora", &[], None, 0.0, false),
            vec![None, None]
        );
        // No timestamps: only the last sentence is judged, on the whole segment.
        let tones = segment_tones(&audio, "Hola. tienes hora", &[], None, 0.0, true);
        assert_eq!(tones, vec![None, Some(Tone::Rising)]);
    }
}
