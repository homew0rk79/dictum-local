import { useEffect, useState } from "react";
import { AlertCircle, Check, LoaderCircle } from "lucide-react";
import { listenDictation } from "../features/dictation/api";
import type { DictationState } from "../lib/types";
import type { Language } from "../shared/i18n/catalog";
import { useT } from "../shared/i18n/I18nProvider";
import "./overlay.css";

const silence = Array<number>(26).fill(0);

function RecordingTime({ label }: { label: string }) {
  const [elapsed, setElapsed] = useState(0);
  useEffect(() => {
    const started = performance.now();
    const interval = window.setInterval(() => setElapsed(performance.now() - started), 100);
    return () => window.clearInterval(interval);
  }, []);

  const tenths = Math.floor(elapsed / 100);
  const minutes = Math.floor(tenths / 600);
  const seconds = String(Math.floor(tenths / 10) % 60).padStart(2, "0");
  return <div className="signal-time" role="timer" aria-label={label}>
    {minutes}:{seconds}<span>.{tenths % 10}</span>
  </div>;
}

export default function OverlayApp() {
  const [language, setLanguage] = useState<Language>("auto");
  const t = useT(language);
  const [state, setState] = useState<DictationState & { levels: number[] }>({
    phase: "idle",
    levels: silence,
  });
  useEffect(() => {
    let off: (() => void) | undefined;
    let disposed = false;
    listenDictation((next) => {
      if (disposed) return;
      if (next.uiLanguage || next.recordingStarted) setLanguage(next.uiLanguage ?? "auto");
      setState((prev) => {
        if (next.phase !== "listening") return { ...next, levels: silence };
        // A queued meter sample can arrive after recording has already stopped.
        if (!next.recordingStarted && prev.phase !== "idle" && prev.phase !== "listening") return prev;
        const levels = prev.phase === "listening" && !next.recordingStarted ? prev.levels : silence;
        return {
          phase: next.phase,
          statusCode: next.statusCode ?? (next.recordingStarted ? undefined : prev.statusCode),
          message: next.message ?? (next.recordingStarted ? undefined : prev.message),
          text: next.text ?? (next.recordingStarted ? undefined : prev.text),
          levels: next.level === undefined ? levels : [...levels.slice(1), next.level],
        };
      });
    }).then((fn) => {
      if (disposed) fn();
      else off = fn;
    }, () => {});
    return () => { disposed = true; off?.(); };
  }, []);

  if (state.phase === "idle" || state.phase === "cancelled") return null;
  const listening = state.phase === "listening";
  const working = state.phase === "transcribing" || state.phase === "formatting";
  const copied = state.phase === "result" && state.statusCode === "copied";
  const problem = state.phase === "error" || copied;
  const label = t(listening ? "dictation.recording" : state.phase === "formatting"
    ? "dictation.polishing" : working ? "dictation.processing" : copied ? "overlay.copied"
    : problem ? "dictation.actionError" : state.polished ? "overlay.polished" : "overlay.finished");

  return <main className="overlay-page" data-theme="auto">
    <div className={`dictation-signal ${state.phase}${listening || working ? " signal-active" : ""}${problem ? " has-problem" : ""}`}>
      {listening || working ? <>
        <div className="signal-recording">
          <div className="signal-label" role="status" aria-label={label}>
            {listening ? <span className="signal-dot" aria-hidden="true" />
              : <LoaderCircle className="signal-spinner" size={18} aria-hidden="true" />}
            {label}
          </div>
          {listening ? <RecordingTime label={t("overlay.elapsed")} /> : null}
        </div>
        <div className={`signal-audio${listening && state.text ? " has-partial" : ""}`}>
          {listening ? <><div className="voice-meter" aria-hidden="true">
            {state.levels.map((level, index) => {
              const strength = Math.min(1, Math.sqrt(Math.max(0, level - 0.004) * 12));
              return <i key={index} style={{ height: 4 + strength * 30 }} />;
            })}
          </div>
          {state.text && <div className="signal-partial"><p dir="auto">{state.text}</p></div>}
          {state.statusCode === "liveFallback" ? <div className="signal-cancel" title={state.message ?? undefined}>
            {t("overlay.liveFallback")}
          </div> : !state.text && <div className="signal-cancel">{t("overlay.cancel")}</div>}</>
            : <div className="signal-progress" role="progressbar" aria-label={label}><span /></div>}
        </div>
      </> : <div className="signal-label" role={state.phase === "error" ? "alert" : "status"} aria-label={label}>
        {problem ? <AlertCircle size={18} aria-hidden="true" /> : <Check size={18} aria-hidden="true" />}
        <span className="signal-message">{label}
          {state.phase === "error" && state.message && <small className="signal-detail">{state.message}</small>}
        </span>
      </div>}
    </div>
  </main>;
}
