import { useRef, useState, type FormEvent } from "react";
import { AudioLines, Copy, Mic, Plus, Square } from "lucide-react";
import type { DictationPhase } from "../../../lib/types";
import { useT } from "../../../shared/i18n/I18nProvider";
import type { LastDictation } from "../api";

export function DictationPanel({ phase, model, installed, live, shortcut, shortcutMode, disabled, onRecord }: {
  phase: DictationPhase; model: string; installed?: boolean; live: boolean;
  shortcut: string; shortcutMode: string; disabled: boolean; onRecord: () => void;
}) {
  const t = useT();
  const listening = phase === "listening";
  const status = listening ? "dictation.recording" : phase === "formatting" ? "dictation.polishing"
    : phase === "transcribing" ? "dictation.processing" : "dictation.idle";
  return <div className="prisma-dictation">
    <div className="prisma-console">
      <div role="status">{t(status)}</div>
      <button type="button" className="record-button" disabled={disabled} onClick={onRecord}
        aria-label={t(listening ? "dictation.stop" : "dictation.start")}>
        {listening ? <Square size={23} fill="currentColor" /> : <Mic size={27} />}
      </button>
      <div>{t("dictation.shortcut")} <kbd>{shortcut}</kbd> <small>{shortcutMode}</small></div>
      <AudioLines className="prisma-console-wave" aria-hidden="true" />
    </div>
    <section className="card prisma-engine">
      <h2>{t("dictation.engine")}</h2>
      <span>{t(live ? "dictation.live" : "dictation.batch")}</span>
      <strong>{model}</strong>
      {installed !== undefined && <span>{t(installed ? "dictation.installed" : "dictation.missing")}</span>}
    </section>
  </div>;
}

export function LatestDictation({ value, onCopy, onSave }: {
  value: LastDictation | null;
  onCopy: (text: string) => Promise<void>;
  onSave: (term: string, variant: string) => Promise<unknown>;
}) {
  const t = useT();
  const raw = useRef<HTMLTextAreaElement>(null);
  const [draft, setDraft] = useState<{ term: string; variant: string }>();
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const [saved, setSaved] = useState(false);

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!draft || saving) return;
    setSaving(true);
    setError("");
    try { await onSave(draft.term, draft.variant); setDraft(undefined); setSaved(true); }
    catch (error) {
      const code = error && typeof error === "object" && "code" in error ? error.code : "";
      setError(code === "VariantTaken" || code === "DuplicateTerm" || code === "VariantIsTerm"
        ? t("dictation.collision") : code === "TooLong" || code === "InvalidChars"
        ? t("dictation.invalidTerm") : t("dictation.saveError"));
    } finally { setSaving(false); }
  }

  return <section className="card prisma-transcript">
    <header className="section-title"><h2>{t("dictation.last")}</h2>{value &&
      <button type="button" className="button secondary" onClick={() => void onCopy(value.finalText)}>
        <Copy size={15} />{t("dictation.copy")}
      </button>}</header>
    {value ? <>
      <div className="prisma-transcripts">
        <label>{t("dictation.raw")}
          <textarea key={value.raw} ref={raw} readOnly value={value.raw} rows={4} />
        </label>
        <div>{t(value.polished ? "dictation.polished" : "dictation.final")}<p>{value.finalText}</p></div>
      </div>
      {value.applied.length > 0 && <ul aria-label={t("dictation.corrections")}>
        {value.applied.map(({ from, to, start }) => <li key={start}>{from} → {to}</li>)}
      </ul>}
      <button type="button" className="button secondary" onClick={() => {
        const field = raw.current;
        const selection = field?.value.slice(field.selectionStart, field.selectionEnd).trim();
        const match = value.applied.find(item => item.from === selection) ?? (selection ? undefined : value.applied[0]);
        setSaved(false); setError(""); setDraft({ term: match?.to ?? "", variant: selection || match?.from || value.raw });
      }}><Plus size={16} />{t("dictation.add")}</button>
      {draft && <dialog open aria-label={t("dictation.add")} className="prisma-term">
        <form onSubmit={event => void submit(event)}>
          <label>{t("dictation.term")} <input className="input" autoFocus required value={draft.term}
            onChange={event => setDraft({ ...draft, term: event.target.value })} /></label>
          <label>{t("dictation.variant")} <input className="input" required value={draft.variant}
            onChange={event => setDraft({ ...draft, variant: event.target.value })} /></label>
          {error && <p role="alert">{error}</p>}
          <button type="submit" className="button primary" disabled={saving}>{t("dictation.save")}</button>
          <button type="button" className="button secondary" disabled={saving} onClick={() => setDraft(undefined)}>{t("dictation.cancel")}</button>
        </form>
      </dialog>}
      {saved && <p role="status">{t("dictation.saved")}</p>}
    </> : <p>{t("dictation.empty")}</p>}
  </section>;
}
