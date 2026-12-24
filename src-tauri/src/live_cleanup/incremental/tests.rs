use super::*;
use crate::format::polish_live_cleanup;
use tokio::sync::mpsc::UnboundedReceiver;

const PAUSES: &[(&[&str], &str)] = &[
    (
        &[
            "quiero que el botón",
            "sea de color azul",
            "cuando el usuario pase el mouse",
        ],
        "Quiero que el botón sea de color azul cuando el usuario pase el mouse.",
    ),
    (
        &[
            "necesito que revises el repositorio y",
            "ándame si las pruebas pasan",
        ],
        "Necesito que revises el repositorio y me digas si las pruebas pasan.",
    ),
    (
        &["ayer fui a la tienda", "a comprar pan para la cena"],
        "Ayer fui a la tienda a comprar pan para la cena.",
    ),
];

fn contextual(raw: &str) -> String {
    PAUSES
        .iter()
        .find(|(parts, _)| parts.join(" ") == raw)
        .map_or_else(
            || {
                let mut output = raw.to_owned();
                if !raw.ends_with(['.', '?', '!']) {
                    output.push('.');
                }
                output
            },
            |(_, expected)| (*expected).into(),
        )
}

fn recorded(
    entries: Vec<vocabulary::Entry>,
    mut reply: impl FnMut(&str) -> Result<String> + Send + 'static,
) -> (Incremental, UnboundedReceiver<String>) {
    let (tx, rx) = mpsc::unbounded_channel();
    let dictionary = entries.iter().map(|entry| entry.term.clone()).collect();
    let worker = Incremental::spawn(
        entries,
        dictionary,
        CancellationToken::new(),
        move |raw, dict, contextual| {
            tx.send(raw.clone()).unwrap();
            let result =
                reply(&raw).map(|output| polish_live_cleanup(&raw, &output, &dict, &contextual));
            async move { result }
        },
    );
    (worker, rx)
}

fn echo(entries: Vec<vocabulary::Entry>) -> (Incremental, UnboundedReceiver<String>) {
    recorded(entries, |raw| Ok(contextual(raw)))
}

async fn commit(
    worker: &mut Incremental,
    calls: &mut UnboundedReceiver<String>,
    part: &str,
    expected: &str,
) {
    worker.commit(part.into());
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(2), calls.recv())
            .await
            .unwrap()
            .unwrap(),
        expected
    );
}

async fn finish(worker: Incremental, raw: &str) -> Completion {
    worker
        .finish(
            raw,
            &vocabulary::apply(raw, &[]),
            vec![],
            vocabulary::Contextual::default(),
            TIMEOUT,
        )
        .await
        .unwrap()
}

#[tokio::test]
async fn pauses_keep_the_sentence_open_until_the_exact_input_is_reused() {
    for (parts, expected) in PAUSES {
        let (mut worker, mut calls) = echo(vec![]);
        let mut prefix = Vec::new();
        for &part in *parts {
            prefix.push(part);
            commit(&mut worker, &mut calls, part, &prefix.join(" ")).await;
        }
        let raw = parts.join(" ");
        let whole = polish_live_cleanup(
            &raw,
            &contextual(&raw),
            &[],
            &vocabulary::Contextual::default(),
        );
        if whole.reason.is_some() {
            // The validator rejects the ASR repair from “ándame” to “me digas”
            // even with the complete sentence. Both paths must preserve the raw text.
            assert!(raw.contains("ándame"));
            assert_eq!(whole.text, raw);
        } else {
            assert_eq!(whole.text, *expected);
        }
        let result = finish(worker, &raw).await;
        assert_eq!(result.cleanup, whole);
        assert_eq!(result.cleanup.polished(), whole.reason.is_none());
        assert_eq!(result.after_stop, 0);
    }
}

#[tokio::test]
async fn settles_sentences_and_only_sends_the_open_span_and_tail_at_stop() {
    let (mut worker, mut calls) = echo(vec![]);
    commit(
        &mut worker,
        &mut calls,
        "hola equipo. ya terminé",
        "hola equipo. ya terminé",
    )
    .await;
    commit(
        &mut worker,
        &mut calls,
        "la revisión",
        "ya terminé la revisión",
    )
    .await;
    let result = finish(worker, "hola equipo. ya terminé la revisión de hoy").await;
    assert_eq!(calls.try_recv().unwrap(), "ya terminé la revisión de hoy");
    assert_eq!(
        result.cleanup.text,
        "Hola equipo. Ya terminé la revisión de hoy."
    );
    assert_eq!((result.reused, result.after_stop), (1, 1));
}

#[tokio::test]
async fn contextual_expansion_is_reused_only_with_the_same_vocabulary() {
    for changed in [false, true] {
        let mut entries = vec![vocabulary::Entry {
            term: "Visual Studio Code".into(),
            variants: vec!["vscode".into()],
            note: "editor".into(),
            enabled: true,
            contextual: true,
            ..vocabulary::Entry::default()
        }];
        let raw = "tengo vscode. ya instalé todo";
        let (mut worker, mut calls) = recorded(std::mem::take(&mut entries), |raw| {
            Ok(raw.replace("vscode", "Visual Studio Code") + ".")
        });
        commit(&mut worker, &mut calls, raw, raw).await;
        let entries = [vocabulary::Entry {
            term: "Visual Studio Code".into(),
            variants: vec!["vscode".into()],
            note: if changed {
                "editor de Microsoft"
            } else {
                "editor"
            }
            .into(),
            enabled: true,
            contextual: true,
            ..vocabulary::Entry::default()
        }];
        let result = worker
            .finish(
                raw,
                &vocabulary::apply(raw, &entries),
                vec!["Visual Studio Code".into()],
                vocabulary::Contextual::from_entries(&entries),
                TIMEOUT,
            )
            .await
            .unwrap();
        assert_eq!(
            result.cleanup.text,
            "Tengo Visual Studio Code. Ya instalé todo."
        );
        assert_eq!(result.after_stop, usize::from(changed));
        assert_eq!(result.reused, usize::from(!changed));
        assert_eq!(calls.try_recv().ok().as_deref(), changed.then_some(raw));
    }
}

#[tokio::test]
async fn settles_a_sentence_inferred_by_the_model_and_reuses_the_latest_exact_request() {
    let (mut worker, mut calls) = recorded(vec![], |raw| {
        Ok(contextual(raw).replace("informe después", "informe. Después"))
    });
    commit(
        &mut worker,
        &mut calls,
        "ya envié el informe",
        "ya envié el informe",
    )
    .await;
    commit(
        &mut worker,
        &mut calls,
        "después te llamo",
        "ya envié el informe después te llamo",
    )
    .await;
    let result = finish(worker, "ya envié el informe después te llamo").await;
    assert_eq!(
        result.cleanup.text,
        "Ya envié el informe. Después te llamo."
    );
    assert_eq!(result.after_stop, 0);
}

#[tokio::test]
async fn polishes_final_text_again_when_a_committed_prefix_does_not_match() {
    let (mut worker, mut calls) = echo(vec![]);
    commit(&mut worker, &mut calls, "hola amigo", "hola amigo").await;
    let result = finish(worker, "hola amiga").await;
    assert_eq!(calls.try_recv().unwrap(), "hola amiga");
    assert_eq!(result.cleanup.text, "Hola amiga.");
    assert_eq!((result.reused, result.repolished), (0, 1));
}

fn entry(variant: &str) -> vocabulary::Entry {
    vocabulary::Entry {
        enabled: true,
        term: "Claude Code".into(),
        variants: vec![variant.into()],
        ..Default::default()
    }
}

#[tokio::test]
async fn applies_vocabulary_and_preserves_prosody_across_pauses() {
    let (mut worker, mut calls) = echo(vec![entry("cloud code")]);
    commit(
        &mut worker,
        &mut calls,
        "hola equipo. ¿puedes abrir cloud",
        "hola equipo. ¿puedes abrir cloud",
    )
    .await;
    commit(
        &mut worker,
        &mut calls,
        "code ahora?",
        "¿puedes abrir Claude Code ahora?",
    )
    .await;
    let raw = "hola equipo. ¿puedes abrir cloud code ahora?";
    let corrected = vocabulary::apply(raw, &[entry("cloud code")]);
    let result = worker
        .finish(
            raw,
            &corrected,
            vec!["Claude Code".into()],
            vocabulary::Contextual::default(),
            TIMEOUT,
        )
        .await
        .unwrap();
    assert_eq!(
        result.cleanup.text,
        "Hola equipo. ¿Puedes abrir Claude Code ahora?"
    );
    assert_eq!(result.after_stop, 0);
}

#[tokio::test]
async fn rechecks_vocabulary_at_stop_even_for_settled_sentences() {
    let (mut worker, mut calls) = echo(vec![entry("clod")]);
    commit(
        &mut worker,
        &mut calls,
        "abre clod. muchas gracias",
        "abre Claude Code. muchas gracias",
    )
    .await;
    let raw = "abre clod. muchas gracias";
    let corrected = vocabulary::apply(raw, &[entry("cloud code")]);
    let result = worker
        .finish(
            raw,
            &corrected,
            vec!["Claude Code".into()],
            vocabulary::Contextual::default(),
            TIMEOUT,
        )
        .await
        .unwrap();
    assert_eq!(calls.try_recv().unwrap(), raw);
    assert_eq!(result.cleanup.text, "Abre clod. Muchas gracias.");
    assert_eq!((result.reused, result.repolished), (0, 1));
}

#[tokio::test]
async fn speculative_rejection_and_error_allow_more_context_or_a_final_retry() {
    for fail_instead_of_reject in [false, true] {
        for more_commits in [true, false] {
            let (mut worker, mut calls) = recorded(vec![], move |raw| {
                if raw == "sin azúcar" {
                    if fail_instead_of_reject {
                        anyhow::bail!("offline");
                    }
                    return Ok("con azúcar".into());
                }
                Ok(contextual(raw))
            });
            commit(&mut worker, &mut calls, "sin azúcar", "sin azúcar").await;
            let raw = "sin azúcar para la cena";
            if more_commits {
                commit(&mut worker, &mut calls, "para la cena", raw).await;
            }
            let result = finish(worker, raw).await;
            assert_eq!(result.cleanup.text, "Sin azúcar para la cena.");
            assert_eq!(result.after_stop, usize::from(!more_commits));
        }
    }
}

#[tokio::test]
async fn exact_speculative_error_retries_at_stop() {
    let mut attempted = false;
    let (mut worker, mut calls) = recorded(vec![], move |raw| {
        if !std::mem::replace(&mut attempted, true) {
            anyhow::bail!("offline");
        }
        Ok(contextual(raw))
    });
    commit(&mut worker, &mut calls, "hola equipo", "hola equipo").await;
    let result = finish(worker, "hola equipo").await;
    assert_eq!(result.cleanup.text, "Hola equipo.");
    assert_eq!(result.after_stop, 1);
}

#[tokio::test]
async fn rejection_used_at_stop_discards_even_settled_text() {
    for tail in ["", " para la cena"] {
        let (mut worker, mut calls) = recorded(vec![], |raw| {
            Ok(contextual(raw).replace("sin azúcar", "con azúcar"))
        });
        commit(
            &mut worker,
            &mut calls,
            "hola equipo. hoy pido",
            "hola equipo. hoy pido",
        )
        .await;
        commit(&mut worker, &mut calls, "sin azúcar", "hoy pido sin azúcar").await;
        let raw = format!("hola equipo. hoy pido sin azúcar{tail}");
        let result = finish(worker, &raw).await;
        assert_eq!(result.cleanup.text, raw);
        assert!(!result.cleanup.polished());
        assert!(result.cleanup.reason.is_some());
        assert_eq!(result.after_stop, usize::from(!tail.is_empty()));
    }
}

#[tokio::test]
async fn coalesces_all_commits_queued_during_a_request() {
    let (tx, mut calls) = mpsc::unbounded_channel();
    let (release, wait) = oneshot::channel();
    let mut wait = Some(wait);
    let mut worker = Incremental::spawn(
        vec![],
        vec![],
        CancellationToken::new(),
        move |raw, dict, contextual| {
            tx.send(raw.clone()).unwrap();
            let wait = wait.take();
            async move {
                if let Some(wait) = wait {
                    wait.await.unwrap();
                }
                Ok(polish_live_cleanup(
                    &raw,
                    &self::contextual(&raw),
                    &dict,
                    &contextual,
                ))
            }
        },
    );
    commit(
        &mut worker,
        &mut calls,
        "quiero que el botón",
        "quiero que el botón",
    )
    .await;
    worker.commit("sea de color azul".into());
    worker.commit("cuando el usuario pase el mouse".into());
    release.send(()).unwrap();
    let raw = PAUSES[0].0.join(" ");
    assert_eq!(calls.recv().await.unwrap(), raw);
    let result = finish(worker, &raw).await;
    assert_eq!(result.cleanup.text, PAUSES[0].1);
    assert_eq!(result.after_stop, 0);
}

#[tokio::test]
async fn an_ambiguous_sentence_boundary_keeps_the_span_open() {
    let (mut worker, mut calls) = recorded(vec![], |raw| {
        Ok(contextual(raw).replace("informe eh después", "informe. Después"))
    });
    commit(
        &mut worker,
        &mut calls,
        "ya envié el informe eh después te llamo",
        "ya envié el informe eh después te llamo",
    )
    .await;
    let raw = "ya envié el informe eh después te llamo por teléfono";
    let result = finish(worker, raw).await;
    assert_eq!(calls.try_recv().unwrap(), raw);
    assert_eq!(
        result.cleanup.text,
        "Ya envié el informe. Después te llamo por teléfono."
    );
}

fn stalled(token: CancellationToken) -> (Incremental, oneshot::Receiver<oneshot::Receiver<()>>) {
    let (tx, started) = oneshot::channel();
    let mut tx = Some(tx);
    let mut worker = Incremental::spawn(vec![], vec![], token, move |_, _, _| {
        let tx = tx.take().unwrap();
        async move {
            let (in_flight, dropped) = oneshot::channel::<()>();
            tx.send(dropped).unwrap();
            std::future::pending::<()>().await;
            drop(in_flight);
            unreachable!()
        }
    });
    worker.commit("dictado anterior".into());
    (worker, started)
}

#[tokio::test]
async fn cancelling_drops_the_running_request() {
    let token = CancellationToken::new();
    let (worker, started) = stalled(token.clone());
    let dropped = started.await.unwrap();
    token.cancel();
    assert!(dropped.await.is_err());
    assert!(worker
        .finish(
            "dictado anterior",
            &vocabulary::apply("dictado anterior", &[]),
            vec![],
            vocabulary::Contextual::default(),
            TIMEOUT
        )
        .await
        .is_none());
}

#[tokio::test]
async fn a_new_epoch_cancels_the_old_worker_without_leaking_pieces() {
    let mut state = crate::live_cleanup::PreviewState::default();
    state.begin();
    let (previous, started) = stalled(state.ticket().cancellation);
    let dropped = started.await.unwrap();
    state.begin();
    assert!(dropped.await.is_err());
    drop(previous);
    let (current, mut calls) = echo(vec![]);
    let result = finish(current, "dictado nuevo").await;
    assert_eq!(calls.recv().await.unwrap(), "dictado nuevo");
    assert_eq!(result.cleanup.text, "Dictado nuevo.");
    assert_eq!(result.reused, 0);
}

#[tokio::test]
async fn the_stop_budget_aborts_in_flight_work_and_falls_back() {
    let (worker, started) = stalled(CancellationToken::new());
    let dropped = started.await.unwrap();
    let raw = "dictado anterior y actual";
    let result = worker
        .finish(
            raw,
            &vocabulary::apply(raw, &[]),
            vec![],
            vocabulary::Contextual::default(),
            Duration::from_millis(5),
        )
        .await
        .unwrap();
    assert!(dropped.await.is_err());
    assert_eq!(
        result.cleanup,
        crate::format::finalize_without_model(raw, &[])
    );
    assert_eq!(result.failure, Some("timeout"));
}

#[tokio::test]
async fn a_new_vocabulary_match_can_reopen_a_model_inferred_boundary() {
    let (mut worker, mut calls) = recorded(vec![entry("cloud code para hoy")], |raw| {
        Ok(contextual(raw).replace("cloud code para", "cloud. Code para"))
    });
    let first = "ya abrí cloud code para";
    commit(&mut worker, &mut calls, first, first).await;
    // A vocabulary match that crosses a model-inferred boundary appears at stop.
    let raw = "ya abrí cloud code para hoy";
    let corrected = vocabulary::apply(raw, &[entry("cloud code para hoy")]);
    let result = worker
        .finish(
            raw,
            &corrected,
            vec!["Claude Code".into()],
            vocabulary::Contextual::default(),
            TIMEOUT,
        )
        .await
        .unwrap();
    assert_eq!(calls.try_recv().unwrap(), "ya abrí Claude Code");
    assert_eq!(result.cleanup.text, "Ya abrí Claude Code.");
}

#[tokio::test]
async fn a_long_sentence_waits_for_stop_without_splitting_at_a_pause() {
    let (mut worker, mut calls) = echo(vec![]);
    let raw = "palabra ".repeat(MAX_INPUT_BYTES / 10) + "final";
    worker.commit(raw.clone());
    tokio::task::yield_now().await;
    let result = finish(worker, &raw).await;
    assert_eq!(calls.try_recv().unwrap(), raw);
    assert!(calls.try_recv().is_err());
    assert_eq!(result.after_stop, 1);
    assert!(result.cleanup.polished());
}

#[tokio::test]
#[ignore = "requires local-only Ollama with the comparison model installed"]
async fn compare_real_ollama_with_whole_dictations() {
    let model: Arc<str> = std::env::var("DICTUM_COMPARE_MODEL")
        .unwrap_or_else(|_| crate::store::LiveCleanupSettings::default().model)
        .into();
    let extra: &[&[&str]] = &[
        &[
            "cuando termines de revisar",
            "envíame el informe por correo",
            "antes de las cinco",
        ],
        &[
            "la reunión del jueves",
            "se mueve a la tarde",
            "porque Ana tiene una cita",
        ],
        &[
            "no guardes el borrador",
            "hasta que yo confirme",
            "que cambié la fecha",
        ],
        &[
            "el equipo ya publicó la versión. ¿puedes revisar",
            "si el botón funciona",
            "en Windows?",
        ],
        &[
            "necesito el cable que dejé",
            "encima de la mesa",
            "junto a la impresora",
        ],
    ];
    for (i, parts) in PAUSES
        .iter()
        .map(|(parts, _)| *parts)
        .chain(extra.iter().copied())
        .enumerate()
    {
        let raw = parts.join(" ");
        let (tx, mut calls) = mpsc::unbounded_channel();
        let incremental_model = model.clone();
        let mut worker = Incremental::spawn(
            vec![],
            vec![],
            CancellationToken::new(),
            move |input, dict, _| {
                let tx = tx.clone();
                let model = incremental_model.clone();
                async move {
                    let result = diagnostic_clean(&model, &input, &dict).await;
                    let _ = tx.send(result.as_ref().err().map(ToString::to_string));
                    result
                }
            },
        );
        let leave_tail = i % 2 == 1 && parts.len() > 2;
        for part in &parts[..parts.len() - usize::from(leave_tail)] {
            worker.commit((*part).into());
            let error =
                tokio::time::timeout(DIAGNOSTIC_TIMEOUT + Duration::from_secs(2), calls.recv())
                    .await
                    .unwrap()
                    .unwrap();
            if let Some(error) = error {
                println!("case {} speculative_error={error}", i + 1);
            }
        }
        let request = Finish {
            corrected: vocabulary::apply(&raw, &[]),
            raw: raw.clone(),
            dictionary: Arc::from([]),
            contextual: Arc::default(),
            had_commits: true,
        };
        assert!(worker.finish.take().unwrap().send(request).is_ok());
        let incremental = tokio::time::timeout(DIAGNOSTIC_TIMEOUT, &mut worker.worker)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let whole = Completion::new(diagnostic_clean(&model, &raw, &[]).await, &raw, &[]);
        println!(
            "{} after_stop={} reused={} incremental={:?} whole={:?} incremental_error={:?} whole_error={:?}",
            i + 1,
            incremental.after_stop,
            incremental.reused,
            incremental.cleanup,
            whole.cleanup,
            incremental.failure,
            whole.failure
        );
    }
}

const DIAGNOSTIC_TIMEOUT: Duration = Duration::from_secs(120);

// Measure output quality even if the local host exceeds the app's 20-second deadline.
async fn diagnostic_clean(model: &str, input: &str, dictionary: &[String]) -> Result<LiveCleanup> {
    let started = std::time::Instant::now();
    let result = tokio::time::timeout(
        DIAGNOSTIC_TIMEOUT,
        super::super::clean_inner(model, input, dictionary, &vocabulary::Contextual::default()),
    )
    .await?;
    println!("request elapsed_ms={}", started.elapsed().as_millis());
    result
}
