use std::time::Instant;

use super::clean;
use crate::vocabulary::{normalize, Contextual, Entry};

// Synthetic held-out sentences. The prompt wording predates this set.
const CASES: &[(&str, &str, bool)] = &[
    ("pedí a cloud que resumiera el contrato", "Claude", true),
    ("subimos las copias a la cloud de Amazon", "Claude", false),
    ("estoy usando cloud para generar ideas", "Claude", true),
    (
        "nuestro proveedor de cloud factura por hora",
        "Claude",
        false,
    ),
    ("abre cloud y pídele una propuesta", "Claude", true),
    (
        "la cloud híbrida integra servidores propios",
        "Claude",
        false,
    ),
    (
        "cloud respondió con tres sugerencias de código",
        "Claude",
        true,
    ),
    (
        "el equipo migró de cloud pública a privada",
        "Claude",
        false,
    ),
    ("vamos a escribir la biblioteca en ras", "Rust", true),
    ("corta el tallo al ras de la maceta", "Rust", false),
    ("instala el compilador de ras en Windows", "Rust", true),
    ("el tornillo debe quedar al ras de la madera", "Rust", false),
    ("el compilador de ras detectó el problema", "Rust", true),
    ("dejaron la tapa al ras del suelo", "Rust", false),
    ("quiero aprender a programar en ras", "Rust", true),
    ("aplica el yeso al ras de la pared", "Rust", false),
    (
        "ejecuta o llama para iniciar el modelo local",
        "Ollama",
        true,
    ),
    ("escribe un correo o llama a recepción", "Ollama", false),
    (
        "descargué el modelo de lenguaje desde o llama",
        "Ollama",
        true,
    ),
    ("envía un mensaje o llama al encargado", "Ollama", false),
    ("o llama sirve el modelo en el puerto local", "Ollama", true),
    ("puedes ir en persona o llama primero", "Ollama", false),
    (
        "reinicia o llama para liberar la memoria del modelo",
        "Ollama",
        true,
    ),
    (
        "confirma la cita por chat o llama a la clínica",
        "Ollama",
        false,
    ),
];

#[derive(Default, Debug)]
struct Counts {
    correct: usize,
    incorrect: usize,
    ordinary_variant_changed: usize,
    rejected: usize,
    unavailable: usize,
}

#[tokio::test]
#[ignore = "requires both locally installed Ollama models on loopback"]
async fn compares_contextual_vocabulary_on_real_ollama() {
    let entries = [
        ("Claude", "cloud", "asistente de inteligencia artificial"),
        ("Rust", "ras", "lenguaje de programación"),
        (
            "Ollama",
            "o llama",
            "herramienta para ejecutar modelos de lenguaje locales",
        ),
    ]
    .map(|(term, variant, note)| Entry {
        term: term.into(),
        variants: vec![variant.into()],
        note: note.into(),
        enabled: true,
        contextual: true,
        ..Entry::default()
    });
    let contextual = Contextual::from_entries(&entries);
    let dictionary: Vec<_> = entries.iter().map(|entry| entry.term.clone()).collect();
    for model in ["qwen3:4b-instruct-2507-q4_K_M", "qwen3:8b"] {
        let mut positive = Counts::default();
        let mut negative = Counts::default();
        let mut latencies = Vec::new();
        for &(raw, term, should_replace) in CASES {
            let counts = if should_replace {
                &mut positive
            } else {
                &mut negative
            };
            let started = Instant::now();
            let result = clean(model, raw, &dictionary, &contextual).await;
            latencies.push(started.elapsed().as_millis());
            match result {
                Ok(cleanup) if cleanup.reason.is_some() => counts.rejected += 1,
                Err(_) => counts.unavailable += 1,
                Ok(cleanup) => {
                    let words: Vec<_> = cleanup
                        .text
                        .split(|ch: char| !ch.is_alphanumeric())
                        .filter(|word| !word.is_empty())
                        .map(normalize)
                        .collect();
                    let restored = words.contains(&normalize(term));
                    let variant = entries.iter().find(|entry| entry.term == term).unwrap();
                    let variant_words: Vec<_> = variant.variants[0].split_whitespace().collect();
                    let preserved = words
                        .windows(variant_words.len())
                        .any(|window| window == variant_words);
                    if should_replace == restored && (should_replace || preserved) {
                        counts.correct += 1;
                    } else if !should_replace && !restored {
                        counts.ordinary_variant_changed += 1;
                    } else {
                        counts.incorrect += 1;
                    }
                }
            }
        }
        latencies.sort_unstable();
        let p50 = latencies[latencies.len() / 2];
        let p95 = latencies[(latencies.len() * 95).div_ceil(100) - 1];
        println!("{model} positive={positive:?} negative={negative:?} p50_ms={p50} p95_ms={p95}");
        assert_eq!(
            positive.unavailable + negative.unavailable,
            0,
            "{model} unavailable"
        );
    }
}
