import { useEffect, useState } from "react";
import { displayShortcut } from "../../lib/hotkey";
import type { AppSettings, DictationState, ModelStatus } from "../../lib/types";
import type { Key } from "../../shared/i18n/catalog";
import { useT } from "../../shared/i18n/I18nProvider";
import * as api from "./api";
import { DictationPanel, LatestDictation } from "./components/DictationView";
import "./dictation.css";

export function DictationScreen({ settings, onVocabularySaved }: { settings: AppSettings; onVocabularySaved: () => void }) {
  const t = useT();
  const [state, setState] = useState<DictationState>({ phase: "idle" });
  const [latest, setLatest] = useState<api.LastDictation | null>(null);
  const [models, setModels] = useState<ModelStatus[]>([]);
  const [pending, setPending] = useState(false);
  const [notice, setNotice] = useState<{ key: Key; error?: boolean }>();

  useEffect(() => {
    let disposed = false;
    let received = false;
    const watch = api.listenLastDictation(value => {
      received = true;
      if (!disposed) { setLatest(value); setNotice(undefined); }
    });
    const reportLoadError = () => { if (!disposed) setNotice({ key: "dictation.loadError", error: true }); };
    void watch.then(() => disposed ? null : api.getLastDictation()).then(value => {
      if (!disposed && !received) setLatest(value);
    }).catch(reportLoadError);
    const phases = api.listenDictation(value => { if (!disposed) setState(value); });
    void phases.catch(reportLoadError);
    void api.listLocalModels().then(value => { if (!disposed) setModels(value); }).catch(() => {});
    return () => {
      disposed = true;
      for (const subscription of [watch, phases]) void subscription.then(off => off(), () => {});
    };
  }, []);

  const listening = state.phase === "listening";
  const processing = state.phase === "transcribing" || state.phase === "formatting";
  const { hotkey, realtime } = settings;
  const modelId = realtime.enabled ? realtime.model : settings.model;
  const model = models.find(row => row.model.id === modelId);

  async function record() {
    setPending(true);
    setNotice(undefined);
    try { await (listening ? api.stopRecording() : api.startRecording()); }
    catch { setNotice({ key: "dictation.actionError", error: true }); }
    finally { setPending(false); }
  }

  return <section className="page prisma-home">
    <h1>{t("nav.home")}</h1>
    <DictationPanel phase={state.phase} model={model?.model.name ?? modelId} installed={model?.installed}
      live={realtime.enabled} shortcut={hotkey.mode === "doubleTap" ? t("dictation.doubleTap") : displayShortcut(hotkey.combo)}
      shortcutMode={hotkey.mode === "hold" ? t("dictation.hold") : t("dictation.toggle")}
      disabled={pending || processing} onRecord={() => void record()} />
    {state.phase === "error" && <div role="alert">
      <p>{t("dictation.actionError")}</p>
      {state.message && <small>{state.message}</small>}
    </div>}
    <LatestDictation value={latest} onSave={async (term, variant) => {
      await api.saveTerm(term, variant);
      onVocabularySaved();
    }} onCopy={async text => {
      try { await api.copyText(text); setNotice({ key: "dictation.copied" }); }
      catch { setNotice({ key: "dictation.copyError", error: true }); }
    }} />
    {notice && <p role={notice.error ? "alert" : "status"}>{t(notice.key)}</p>}
  </section>;
}
