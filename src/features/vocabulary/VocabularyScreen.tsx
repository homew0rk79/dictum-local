import { useEffect, useState } from "react";
import { Plus } from "lucide-react";
import { useT } from "../../shared/i18n/I18nProvider";
import type { Key } from "../../shared/i18n/catalog";
import * as api from "./api";
import { EntryDialog, VocabularyList, VocabularyPreview, type EntryAction } from "./components/VocabularyView";
import "./vocabulary.css";

const errors = {
  EmptyTerm: "vocab.errorEmpty",
  TooLong: "vocab.errorLength",
  InvalidChars: "vocab.errorChars",
  InvalidVariantChars: "vocab.errorVariantChars",
  DuplicateTerm: "vocab.errorDuplicate",
  VariantIsTerm: "vocab.errorIsTerm",
  VariantTaken: "vocab.errorTaken",
  DesktopOnly: "vocab.desktopOnly",
} as const satisfies Record<string, Key>;

export function VocabularyScreen() {
  const t = useT();
  const [entries, setEntries] = useState<api.Entry[]>();
  const [action, setAction] = useState<EntryAction>();
  const [busy, setBusy] = useState(false);
  const [preview, setPreview] = useState<api.Outcome>();
  const [error, setError] = useState<{ key: Key; vars?: Record<string, string> }>();

  useEffect(() => {
    void api.list().then(setEntries, () => setError({ key: "vocab.errorLoad" }));
  }, []);

  async function run(operation: () => Promise<void>, fallback: Key) {
    if (busy) return;
    setBusy(true);
    setError(undefined);
    setPreview(undefined);
    try { await operation(); }
    catch (cause) {
      const { code, other, variant } = (cause ?? {}) as Partial<Record<"code" | "other" | "variant", string>>;
      const key = code && Object.hasOwn(errors, code) ? errors[code as keyof typeof errors] : fallback;
      setError({ key, vars: { other: other ?? "", variant: variant ?? "" } });
    } finally { setBusy(false); }
  }

  const message = error && t(error.key, error.vars);
  return <section className="page prisma-vocab">
    <header className="vocab-toolbar"><h1>{t("nav.vocabulary")}</h1>
      <button className="button primary" disabled={!entries || busy} onClick={() => {
        setError(undefined); setAction({ kind: "edit" });
      }}><Plus size={16} aria-hidden />{t("vocab.add")}</button>
    </header>
    {!action && message && <p role="alert">{message}</p>}
    <div className="vocab-grid">
      <VocabularyList entries={entries} busy={busy} onAction={value => {
        setError(undefined); setAction(value);
      }} onToggle={entry => void run(async () => {
        const enabled = !entry.enabled;
        await api.toggle(entry.id, enabled);
        setEntries(rows => rows?.map(row => row.id === entry.id ? { ...row, enabled } : row));
      }, "vocab.errorChange")} />
      <VocabularyPreview busy={busy} outcome={preview} onChange={() => setPreview(undefined)}
        onTest={text => void run(async () => setPreview(await api.testVocabulary(text)), "vocab.errorTest")} />
    </div>
    {action && <EntryDialog action={action} busy={busy} error={message} onCancel={() => {
      setAction(undefined); setError(undefined);
    }} onSubmit={draft => void run(async () => {
      if (action.kind === "delete") {
        await api.remove(action.entry.id);
        setEntries(rows => rows?.filter(row => row.id !== action.entry.id));
      } else if (draft) {
        const saved = await api.save(draft);
        setEntries(rows => [...(rows ?? []).filter(row => row.id !== saved.id), saved]
          .sort((a, b) => a.term.localeCompare(b.term)));
      }
      setAction(undefined);
    }, "vocab.errorChange")} />}
  </section>;
}
