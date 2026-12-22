import { useState } from "react";
import { AudioLines, Copy, Download, Radio, Trash2 } from "lucide-react";
import { Button, Field, Input, Select } from "../../../components/Ui";
import type { DownloadProgress, ModelStatus } from "../../../lib/types";
import { useT } from "../../../shared/i18n/I18nProvider";
import type { OllamaStatus } from "../api";

function OllamaPull({ model, onCopy }: { model: string; onCopy: (text: string) => Promise<void> }) {
  const t = useT();
  const [copied, setCopied] = useState<boolean>();
  const command = `ollama pull ${model}`;

  return <>
    <p>{t("models.ollamaPull")}</p>
    <div className="ollama-command"><code>{command}</code>
      <button type="button" className="icon-button" aria-label={t("models.ollamaCopy")}
        onClick={() => void onCopy(command).then(() => setCopied(true), () => setCopied(false))}>
        <Copy size={16} aria-hidden />
      </button>
    </div>
    {copied !== undefined && <p role="status">{t(copied ? "models.ollamaCopied" : "models.ollamaCopyError")}</p>}
  </>;
}

export function OllamaPanel({ result, model, onCopy, onCheck }: {
  result: OllamaStatus | null | undefined; model: string;
  onCopy: (text: string) => Promise<void>; onCheck: () => void;
}) {
  const t = useT();
  const needsLocalMode = result !== null && result !== undefined && result.local_only !== true;
  const checking = result === undefined;

  return <section className="card ollama-panel" aria-label="Ollama">
    <h2>Ollama</h2>
    {result === null && <p role="alert">{t("models.ollamaError")}</p>}
    {result && !result.reachable && <>
      <p role="status">{t("models.ollamaOffline")}</p>
      <a className="text-link" href="https://ollama.com/download/windows" target="_blank" rel="noreferrer">
        {t("models.ollamaDownload")}
      </a>
    </>}
    {result?.reachable && needsLocalMode && <p role="alert">{t("models.ollamaCloud")}</p>}
    {needsLocalMode && <p>{t("models.ollamaLocalMode")}</p>}
    {result?.reachable && !result.model && <p role="alert">{t("models.ollamaInvalid")}</p>}
    {result?.reachable && result.model_present && !needsLocalMode &&
      <p className="ollama-installed" role="status">{t("models.ollamaInstalled", { model })}</p>}
    {result?.reachable && result.model && !result.model_present && <OllamaPull model={model} onCopy={onCopy} />}
    <Button variant="secondary" busy={checking} aria-busy={checking} onClick={onCheck}>
      {t("models.ollamaCheck")}
    </Button>
  </section>;
}

export function ModelRow({ row, active, progress, disabled, onDownload, onPause, onRemove, onSelect }: {
  row: ModelStatus; active: boolean; progress?: DownloadProgress; disabled: boolean;
  onDownload: () => void; onPause: () => void; onRemove?: () => void; onSelect: () => void;
}) {
  const t = useT(), { model } = row;
  const running = progress ? !["paused", "installed"].includes(progress.phase) : row.downloading;
  const installed = row.installed || progress?.phase === "installed";
  const Icon = model.live ? Radio : AudioLines;
  return <article className="prisma-model-row">
    <span className="model-symbol"><Icon aria-hidden size={18} /></span>
    <div><strong>{model.name}</strong>
      <p>{t(model.live ? "dictation.live" : "dictation.batch")} · {Math.round(model.size / 1_000_000)} MB
        {installed && !running && <span className="model-badge">{t(active ? "models.active" : "dictation.installed")}</span>}</p>
      {running && <progress aria-label={model.name} max={progress?.total || model.size} value={progress?.downloaded ?? row.downloaded} />}
    </div>
    <div className="model-actions">{running ? <Button variant="secondary" onClick={onPause}>{t("models.pause")}</Button>
      : !installed ? <Button variant="secondary" disabled={disabled} onClick={onDownload}><Download aria-hidden size={15} />{t(row.downloaded || progress?.phase === "paused" ? "models.resume" : "models.download")}</Button>
      : !active && <><Button variant="secondary" disabled={disabled} onClick={onSelect}>{t("models.use")}</Button>
        {onRemove && <button className="icon-button" disabled={disabled} onClick={onRemove} aria-label={t("models.remove", { model: model.name })}><Trash2 aria-hidden size={16} /></button>}</>}
    </div>
  </article>;
}

export function ImportModel({ rows, disabled, onImport }: {
  rows: ModelStatus[]; disabled: boolean; onImport: (id: string, path: string) => Promise<void>;
}) {
  const t = useT(), [id, setId] = useState(""), [path, setPath] = useState("");
  const options = rows.filter(row => !row.installed && !row.downloading);
  const chosen = options.find(row => row.model.id === id)?.model.id ?? options[0]?.model.id ?? "";
  return <details className="model-import"><summary>{t("models.import")}</summary>
    <form onSubmit={event => { event.preventDefault(); if (chosen && path.trim()) void onImport(chosen, path.trim()); }}>
      <Field label={t("nav.models")}><Select value={chosen} onChange={event => setId(event.target.value)}>
        {options.map(({ model }) => <option key={model.id} value={model.id}>{model.name}</option>)}
      </Select></Field>
      <Field label={t("models.path")}><Input value={path} onChange={event => setPath(event.target.value)} /></Field>
      <Button variant="secondary" disabled={disabled || !chosen || !path.trim()}>{t("models.verify")}</Button>
    </form>
  </details>;
}
