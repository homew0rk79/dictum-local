import { useState } from "react";
import { AudioLines, Download, Radio, Trash2 } from "lucide-react";
import { Button, Field, Input, Select } from "../../../components/Ui";
import type { DownloadProgress, ModelStatus } from "../../../lib/types";
import { useT } from "../../../shared/i18n/I18nProvider";

export function ModelRow({ row, active, progress, disabled, onDownload, onPause, onRemove, onSelect }: {
  row: ModelStatus; active: boolean; progress?: DownloadProgress; disabled: boolean;
  onDownload: () => void; onPause: () => void; onRemove: () => void; onSelect: () => void;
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
        <button className="icon-button" disabled={disabled} onClick={onRemove} aria-label={t("models.remove", { model: model.name })}><Trash2 aria-hidden size={16} /></button></>}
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
