use super::*;
use crate::format::polish_live_cleanup;
use tokio::sync::mpsc::UnboundedReceiver;

fn echo(entries: Vec<vocabulary::Entry>) -> (Incremental, UnboundedReceiver<String>) {
    let (tx, rx) = mpsc::unbounded_channel();
    let dictionary = entries.iter().map(|entry| entry.term.clone()).collect();
    let worker = Incremental::spawn(
        entries,
        dictionary,
        CancellationToken::new(),
        move |raw, dict| {
            let tx = tx.clone();
            async move {
                tx.send(raw.clone()).unwrap();
                let output = if raw.ends_with(['.', '?', '!']) {
                    raw.clone()
                } else {
                    format!("{raw}.")
                };
                Ok(polish_live_cleanup(&raw, &output, &dict))
            }
        },
    );
    (worker, rx)
}

async fn finish(worker: Incremental, raw: &str) -> Completion {
    worker
        .finish(raw, &vocabulary::apply(raw, &[]), vec![], TIMEOUT)
        .await
        .unwrap()
}

#[tokio::test]
async fn reuses_completed_segments_in_order_and_polishes_only_the_tail() {
    let (mut worker, mut calls) = echo(vec![]);
    worker.commit("hola equipo".into());
    worker.commit("¿tienen hora?".into());
    assert_eq!(calls.recv().await.unwrap(), "hola equipo");
    assert_eq!(calls.recv().await.unwrap(), "¿tienen hora?");
    let result = finish(worker, "hola equipo ¿tienen hora? muchas gracias").await;
    assert_eq!(calls.recv().await.unwrap(), "muchas gracias");
    assert_eq!(
        result.cleanup.text,
        "Hola equipo. ¿Tienen hora? Muchas gracias."
    );
    assert!(result.cleanup.polished());
    assert_eq!((result.reused, result.after_stop), (2, 1));
}

#[tokio::test]
async fn polishes_final_text_again_when_a_committed_prefix_does_not_match() {
    let (mut worker, mut calls) = echo(vec![]);
    worker.commit("hola amigo".into());
    assert_eq!(calls.recv().await.unwrap(), "hola amigo");
    let result = finish(worker, "hola amiga").await;
    assert_eq!(calls.recv().await.unwrap(), "hola amiga");
    assert_eq!(result.cleanup.text, "Hola amiga.");
    assert_eq!((result.reused, result.repolished), (0, 1));
}

#[tokio::test]
async fn matches_vocabulary_across_a_boundary_and_reuses_unaffected_segments() {
    let entry = || vocabulary::Entry {
        enabled: true,
        term: "Claude Code".into(),
        variants: vec!["cloud code".into()],
        ..Default::default()
    };
    let (mut worker, mut calls) = echo(vec![entry()]);
    for piece in ["buen día", "abre cloud", "code ahora", "muchas gracias"] {
        worker.commit(piece.into());
        assert_eq!(calls.recv().await.unwrap(), piece);
    }
    let raw = "buen día abre cloud code ahora muchas gracias";
    let corrected = vocabulary::apply(raw, &[entry()]);
    assert_eq!(
        corrected.text,
        "buen día abre Claude Code ahora muchas gracias"
    );
    let result = worker
        .finish(raw, &corrected, vec!["Claude Code".into()], TIMEOUT)
        .await
        .unwrap();
    assert_eq!(calls.recv().await.unwrap(), "abre Claude Code ahora");
    assert_eq!(
        result.cleanup.text,
        "Buen día. Abre Claude Code ahora. Muchas gracias."
    );
    assert_eq!((result.reused, result.repolished), (2, 1));
}

#[tokio::test]
async fn corrects_vocabulary_before_polishing_and_rechecks_it_at_stop() {
    let entry = |variant: &str| vocabulary::Entry {
        enabled: true,
        term: "Claude Code".into(),
        variants: vec![variant.into()],
        ..Default::default()
    };
    let (mut worker, mut calls) = echo(vec![entry("clod")]);
    worker.commit("abre clod".into());
    worker.commit("muchas gracias".into());
    assert_eq!(calls.recv().await.unwrap(), "abre Claude Code");
    assert_eq!(calls.recv().await.unwrap(), "muchas gracias");
    let raw = "abre clod muchas gracias";
    let corrected = vocabulary::apply(raw, &[entry("cloud code")]);
    let result = worker
        .finish(raw, &corrected, vec!["Claude Code".into()], TIMEOUT)
        .await
        .unwrap();
    assert_eq!(calls.recv().await.unwrap(), "abre clod");
    assert_eq!(result.cleanup.text, "Abre clod. Muchas gracias.");
    assert_eq!((result.reused, result.repolished), (1, 1));
}

#[tokio::test]
async fn rejection_of_a_piece_returns_the_whole_corrected_dictation_verbatim() {
    let (tx, mut calls) = mpsc::unbounded_channel();
    let mut worker = Incremental::spawn(
        vec![],
        vec![],
        CancellationToken::new(),
        move |raw, dict| {
            let tx = tx.clone();
            async move {
                tx.send(raw.clone()).unwrap();
                let output = if raw == "sin azúcar" {
                    "con azúcar"
                } else {
                    &raw
                };
                Ok(polish_live_cleanup(&raw, output, &dict))
            }
        },
    );
    worker.commit("hola equipo".into());
    worker.commit("sin azúcar".into());
    calls.recv().await.unwrap();
    calls.recv().await.unwrap();
    let raw = "hola equipo sin azúcar gracias";
    let result = finish(worker, raw).await;
    assert_eq!(result.cleanup.text, raw);
    assert!(!result.cleanup.polished());
    assert!(result.cleanup.reason.is_some());
    assert!(calls.try_recv().is_err());
}

#[tokio::test]
async fn model_failure_uses_deterministic_formatting_for_the_whole_text() {
    let (tx, mut calls) = mpsc::unbounded_channel();
    let mut worker = Incremental::spawn(vec![], vec![], CancellationToken::new(), move |raw, _| {
        let tx = tx.clone();
        async move {
            tx.send(raw).unwrap();
            anyhow::bail!("offline");
        }
    });
    worker.commit("hola equipo".into());
    calls.recv().await.unwrap();
    let raw = "hola equipo y gracias";
    let result = finish(worker, raw).await;
    assert_eq!(
        result.cleanup,
        crate::format::finalize_without_model(raw, &[])
    );
    assert_eq!(result.failure, Some("model_error"));
    assert!(calls.try_recv().is_err());
}

fn stalled(token: CancellationToken) -> (Incremental, oneshot::Receiver<oneshot::Receiver<()>>) {
    let (tx, started) = oneshot::channel();
    let mut tx = Some(tx);
    let mut worker = Incremental::spawn(vec![], vec![], token, move |_, _| {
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
