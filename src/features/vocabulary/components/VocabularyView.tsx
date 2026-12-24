import { useState } from "react";
import { Pencil, Trash2 } from "lucide-react";
import { useT } from "../../../shared/i18n/I18nProvider";
import type { Draft, Entry, Outcome } from "../api";

export type EntryAction = { kind: "edit"; entry?: Entry } | { kind: "delete"; entry: Entry };

export function VocabularyList({ entries, busy, onAction, onToggle }: {
  entries?: Entry[]; busy: boolean; onAction: (action: EntryAction) => void; onToggle: (entry: Entry) => void;
}) {
  const t = useT();
  const [search, setSearch] = useState("");
  const query = search.trim().toLowerCase();
  const visible = entries?.filter(({ term, variants, note }) => [term, ...variants, note]
    .some(value => value.toLowerCase().includes(query)));
  return <section className="card vocab-list" aria-label={t("nav.vocabulary")}>
    <input className="input" type="search" aria-label={t("vocab.search")} placeholder={t("vocab.search")}
      value={search} onChange={event => setSearch(event.target.value)} />
    {visible?.length ? <ul>{visible.map(entry => <li key={entry.id}>
      <div><strong>{entry.term}</strong>
        {entry.contextual && <span className="vocab-context-badge">{t("vocab.contextBadge")}</span>}
        {entry.note && <small>{entry.note}</small>}
      </div>
      <div className="vocab-chips" role="group" aria-label={t("dictation.variant")}>
        {entry.variants.map(variant => <span key={variant}>{variant}</span>)}
      </div>
      <div className="vocab-actions">
        <button type="button" role="switch" aria-label={entry.term} aria-checked={entry.enabled} disabled={busy}
          onClick={() => onToggle(entry)} />
        <button type="button" aria-label={t("vocab.editTerm", { term: entry.term })} disabled={busy}
          onClick={() => onAction({ kind: "edit", entry })}><Pencil size={16} aria-hidden /></button>
        <button type="button" aria-label={t("vocab.deleteTerm", { term: entry.term })} disabled={busy}
          onClick={() => onAction({ kind: "delete", entry })}><Trash2 size={16} aria-hidden /></button>
      </div>
    </li>)}</ul> : entries && <p>{t(entries.length ? "vocab.noMatches" : "vocab.empty")}</p>}
  </section>;
}

function openDialog(dialog: HTMLDialogElement | null) {
  if (!dialog) return;
  if (dialog.showModal) dialog.showModal();
  else dialog.open = true;
  return () => dialog.close?.();
}

export function EntryDialog({ action, busy, error, onCancel, onSubmit }: {
  action: EntryAction; busy: boolean; error?: string; onCancel: () => void; onSubmit: (draft?: Draft) => void;
}) {
  const t = useT();
  const { entry } = action;
  const [contextual, setContextual] = useState(entry?.contextual ?? false);
  const deleting = action.kind === "delete";
  const title = entry ? t(deleting ? "vocab.deleteTerm" : "vocab.editTerm", { term: entry.term }) : t("vocab.add");
  return <dialog ref={openDialog} className="card vocab-dialog" aria-label={title} onCancel={event => {
    event.preventDefault();
    if (!busy) onCancel();
  }}>
    <form onSubmit={event => {
      event.preventDefault();
      if (deleting) return onSubmit();
      const fields = new FormData(event.currentTarget);
      onSubmit({ id: entry?.id, term: String(fields.get("term")), note: String(fields.get("note")),
        variants: String(fields.get("variants")).split("\n").filter(value => value.trim()),
        enabled: entry?.enabled ?? true, contextual });
    }}>
      <h2>{title}</h2>
      {deleting ? <p>{t("vocab.deleteConfirm")}</p> : <>
        <label>{t("dictation.term")}<input className="input" name="term" defaultValue={entry?.term} disabled={busy} autoFocus /></label>
        <label>{t("dictation.variant")}<textarea className="input" name="variants" rows={3}
          aria-describedby="vocab-variant-hint" defaultValue={entry?.variants.join("\n")} disabled={busy} /></label>
        <small id="vocab-variant-hint">{t("vocab.variantHint")}</small>
        <div className="vocab-context-option">
          <label><input type="checkbox" role="switch" checked={contextual} disabled={busy}
            aria-describedby="vocab-context-help" onChange={event => setContextual(event.target.checked)} />
            {t("vocab.contextToggle")}
          </label>
          <small id="vocab-context-help">{t("vocab.contextHelp")}</small>
        </div>
        <label className={contextual ? "vocab-meaning" : undefined}>{t(contextual ? "vocab.meaning" : "vocab.note")}
          <input className="input" name="note" defaultValue={entry?.note} disabled={busy}
            placeholder={contextual ? t("vocab.meaningExample") : undefined} />
        </label>
      </>}
      {error && <p role="alert">{error}</p>}
      <footer>
        <button type="button" className="button secondary" autoFocus={deleting} disabled={busy} onClick={onCancel}>{t("dictation.cancel")}</button>
        <button type="submit" className="button primary" disabled={busy}>{t(deleting ? "vocab.delete" : "dictation.save")}</button>
      </footer>
    </form>
  </dialog>;
}

export function VocabularyPreview({ busy, outcome, onChange, onTest }: {
  busy: boolean; outcome?: Outcome; onChange: () => void; onTest: (text: string) => void;
}) {
  const t = useT();
  const [text, setText] = useState("");
  return <form className="card vocab-preview" onSubmit={event => {
    event.preventDefault();
    if (text.trim()) onTest(text);
  }}>
    <h2>{t("vocab.tryTitle")}</h2>
    <label>{t("dictation.raw")}<textarea className="input" rows={3} value={text} disabled={busy}
      onChange={event => { setText(event.target.value); onChange(); }} /></label>
    <button className="button primary" type="submit" disabled={busy || !text.trim()}>{t("vocab.try")}</button>
    <div role="status" className="vocab-result">{outcome && <>
      <strong>{t("vocab.result")}</strong><p>{outcome.text}</p>
      {outcome.applied.length ? <ul aria-label={t("dictation.corrections")}>
        {outcome.applied.map(change => <li key={change.start}>{change.from} → {change.to}</li>)}
      </ul> : !outcome.contextualMatch && <small>{t("vocab.noCorrections")}</small>}
      {outcome.contextualMatch && <small>{t("vocab.contextMatch")}</small>}
    </>}</div>
  </form>;
}
