import { useCallback, useEffect, useState, type ReactNode } from "react";
import type { AppSettings, DownloadProgress, ModelStatus } from "../../lib/types";
import type { Key } from "../../shared/i18n/catalog";
import { useT } from "../../shared/i18n/I18nProvider";
import { isTauri } from "../../shared/ipc/invoke";
import * as api from "./api";
import { ImportModel, ModelRow, OllamaPanel } from "./components/ModelsView";
import "./models.css";

export function OllamaSection({ model, renderChoice }: { model: string; renderChoice?: (ready: boolean) => ReactNode }) {
  const [result, setResult] = useState<api.OllamaStatus | null>();
  const [check, setCheck] = useState(0);

  useEffect(() => {
    let current = true;
    api.checkOllama(model).then(
      status => { if (current) setResult(status); },
      () => { if (current) setResult(null); },
    );
    return () => { current = false; };
  }, [model, check]);

  return <><OllamaPanel result={result} model={model.trim()} onCopy={api.copyText} onCheck={() => {
    setResult(undefined);
    setCheck(previous => previous + 1);
  }} />{renderChoice?.(!!(result?.reachable && result.local_only && result.model_present))}</>;
}

export function ModelsScreen({ settings, onSelected }: { settings: AppSettings; onSelected: (settings: AppSettings) => void }) {
  const t = useT(), desktop = isTauri();
  const [rows, setRows] = useState<ModelStatus[]>();
  const [progress, setProgress] = useState<Record<string, DownloadProgress | undefined>>({});
  const [busy, setBusy] = useState(false);
  const [dismissedMissing, setDismissedMissing] = useState<string>();
  const [error, setError] = useState<Key>();
  const refresh = useCallback(() => api.list().then(setRows).catch(() => setError("models.error")), []);

  useEffect(() => {
    const off = api.onProgress(event => {
      setProgress(previous => ({ ...previous, [event.id]: event }));
      if (event.phase === "installed" || event.phase === "paused") void refresh();
    });
    void off.then(refresh, () => { setError("models.error"); void refresh(); });
    return () => { void off.then(unlisten => unlisten(), () => undefined); };
  }, [refresh]);

  async function run(id: string, action: () => Promise<void>, pause = false) {
    setError(undefined);
    if (!pause) { setBusy(true); setProgress(previous => ({ ...previous, [id]: undefined })); }
    try { await action(); }
    catch (failure) {
      const message = String(failure);
      if (message === "invalidModelSource") setError("models.invalidModelSource");
      else if (message === "incompleteModelFolder") setError("models.incompleteModelFolder");
      else setError(message.includes("failed verification") ? "models.verifyError" : "models.error");
    } finally {
      if (!pause) {
      await refresh();
      setProgress(previous => ({ ...previous, [id]: undefined }));
      setBusy(false);
      }
    }
  }

  const selected = [settings.model];
  if (settings.realtime.enabled) selected.push(settings.realtime.model);
  const missing = rows && selected.filter(id => !rows.some(row => row.model.id === id && row.installed)).join(",");
  return <section className="page prisma-models">
    <h1>{t("nav.models")}</h1>
    {error && <p role="alert" className="field-error">{t(error)}</p>}
    {!desktop && <p role="status">{t("vocab.desktopOnly")}</p>}
    {missing && missing !== dismissedMissing && <div className="models-missing">
      <span role="status">{t("models.missing")}</span>
      <button type="button" className="button secondary" onClick={() => setDismissedMissing(missing)}>{t("models.dismiss")}</button>
    </div>}
    <section className="card models-list">
      <h2>{t("models.speech")}</h2>
      {!rows && !error && <p role="status">{t("models.loading")}</p>}
      {rows?.map(row => {
        const { id } = row.model;
        return <ModelRow key={id} row={row} active={selected.includes(id)} progress={progress[id]}
          disabled={!desktop || busy} onDownload={() => void run(id, () => api.download(id))}
          onPause={() => void run(id, () => api.pause(id), true)} onRemove={() => void run(id, () => api.remove(id))}
          onSelect={() => void run(id, async () => onSelected(await api.select(id)))} />;
      })}
      {desktop && rows && <ImportModel rows={rows} disabled={busy} onImport={(id, path) => run(id, () => api.importModel(id, path))} />}
    </section>
    {desktop && <OllamaSection key={settings.liveCleanup.model} model={settings.liveCleanup.model} />}
  </section>;
}
