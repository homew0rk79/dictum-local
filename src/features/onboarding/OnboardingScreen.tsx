import { useEffect, useRef, useState } from "react";
import { Button, Card } from "../../components/Ui";
import type { AppSettings, AudioDevice, DownloadProgress, ModelStatus } from "../../lib/types";
import { I18nProvider, useT } from "../../shared/i18n/I18nProvider";
import { isTauri } from "../../shared/ipc/invoke";
import { OllamaSection } from "../models/ModelsScreen";
import { MicrophoneControl } from "../settings/MicrophoneControl";
import { LanguageField } from "../settings/components/SettingsFields";
import * as api from "./api";
import { SetupModels } from "./components/SetupModels";

const headings = ["setup.welcome", "setup.models", "settings.polish", "setup.trial"] as const;

export function OnboardingScreen({ initial, devices, onComplete }: {
  initial: AppSettings; devices: AudioDevice[]; onComplete: (value: AppSettings) => void;
}) {
  const [settings, setSettings] = useState(initial);
  const [step, setStep] = useState(0);
  const [rows, setRows] = useState<ModelStatus[]>();
  const [progress, setProgress] = useState<DownloadProgress>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState(false);
  const [capture, setCapture] = useState<"idle" | "listening" | "processing">("idle");
  const [text, setText] = useState("");
  const trial = useRef(false);
  const t = useT(settings.uiLanguage);

  useEffect(() => {
    let active = true;
    const events = api.onProgress(setProgress);
    const dictation = api.listenDictation(state => {
      if (!trial.current || !["result", "error", "cancelled"].includes(state.phase)) return;
      trial.current = false;
      const transcript = state.phase === "result" ? state.text?.trim() ?? "" : "";
      setText(transcript);
      setError(!transcript);
      setCapture("idle");
    });
    void Promise.all([events, dictation]).then(api.list).then(
      value => { if (active) setRows(value); }, () => { if (active) setError(true); },
    );
    return () => {
      active = false;
      for (const subscription of [events, dictation]) void subscription.then(off => off(), () => {});
      if (trial.current) void api.cancelRecording().catch(() => {});
    };
  }, []);

  async function run(action: () => Promise<void>) {
    setBusy(true);
    setError(false);
    try { await action(); }
    catch { setError(true); }
    finally { setBusy(false); }
  }

  async function record() {
    try {
      if (capture === "listening") {
        setCapture("processing");
        await api.stopRecording();
      } else {
        setText("");
        await api.save({ ...settings, setupVerified: false });
        trial.current = true;
        setCapture("listening");
        await api.startRecording();
      }
    } catch (failure) {
      trial.current = false;
      setCapture("idle");
      throw failure;
    }
  }

  return <I18nProvider language={settings.uiLanguage}>
    <main className="prisma-setup settings-grid" data-theme="auto">
      <ol className="setup-steps" aria-label={t("setup.progress")}>
        {headings.map((key, index) => <li key={key} aria-current={index === step ? "step" : undefined}>{t(key)}</li>)}
      </ol>
      <h1>{t(headings[step])}</h1>
      {step === 0 && <>
        <Card><LanguageField value={settings.uiLanguage} onChange={uiLanguage => setSettings({ ...settings, uiLanguage })} /></Card>
        <MicrophoneControl devices={devices} device={settings.microphoneId} onChange={microphoneId => setSettings({ ...settings, microphoneId })} />
      </>}
      {step === 1 && <SetupModels rows={rows} progress={progress} busy={busy || !isTauri()}
        onDownload={id => void run(async () => {
          try { await api.download(id); } finally { setRows(await api.list()); setProgress(undefined); }
        })}
        onPause={id => void api.pause(id).catch(() => setError(true))}
        onSelect={id => void run(async () => {
          const selected = await api.select(id);
          setSettings({ ...selected, uiLanguage: settings.uiLanguage, microphoneId: settings.microphoneId,
            fallbackProvider: null, realtime: { ...selected.realtime, enabled: false },
            formatting: { ...selected.formatting, enabled: false } });
          setStep(2);
        })} />}
      {step === 2 && <OllamaSection model={settings.liveCleanup.model} renderChoice={ready =>
        <div><Button disabled={!ready} onClick={() => choosePolish(true)}>{t("settings.polish")}</Button></div>} />}
      {step === 3 && <Card>
        <p>{t("setup.speak")}</p>
        <Button busy={busy} disabled={busy || capture === "processing"} onClick={() => void run(record)}>
          {t(capture === "listening" ? "dictation.stop" : "dictation.start")}
        </Button>
        {capture === "processing" && <p role="status">{t("dictation.processing")}</p>}
        {text && <output>{text}</output>}
      </Card>}
      {error && <p role="alert">{t("setup.error")}</p>}
      {step === 1 && error && !rows && <Button busy={busy}
        onClick={() => void run(async () => setRows(await api.list()))}>{t("setup.retry")}</Button>}
      {step === 1 && !isTauri() && <p role="status">{t("vocab.desktopOnly")}</p>}
      <footer className="setup-actions">
        {step > 0 && <Button variant="secondary" disabled={busy || capture !== "idle"}
          onClick={() => { setError(false); setText(""); setStep(step - 1); }}>{t("setup.back")}</Button>}
        {step === 0 && <Button onClick={() => setStep(1)}>{t("setup.next")}</Button>}
        {step === 2 && <Button variant="secondary" onClick={() => choosePolish(false)}>{t("setup.skip")}</Button>}
        {step === 3 && <Button disabled={busy || !text} onClick={() => void run(async () => {
          const completed = { ...settings, onboardingComplete: true, setupVerified: true };
          await api.save(completed);
          onComplete(completed);
        })}>{t("setup.finish")}</Button>}
      </footer>
    </main>
  </I18nProvider>;

  function choosePolish(enabled: boolean) {
    setSettings({ ...settings, liveCleanup: { ...settings.liveCleanup, enabled, pasteAtEnd: enabled } });
    setStep(3);
  }
}
