import { useEffect, useState } from "react";
import { AlertCircle, Check, LoaderCircle } from "lucide-react";
import { listenDictation } from "../lib/bridge";
import type { DictationState } from "../lib/types";

const silence = Array<number>(26).fill(0);

function RecordingTime() {
  const [elapsed, setElapsed] = useState(0);
  useEffect(() => {
    const started = performance.now();
    const interval = window.setInterval(() => setElapsed(performance.now() - started), 100);
    return () => window.clearInterval(interval);
  }, []);

  const tenths = Math.floor(elapsed / 100);
  const minutes = Math.floor(tenths / 600);
  const seconds = String(Math.floor(tenths / 10) % 60).padStart(2, "0");
  return <div className="signal-time" role="timer" aria-label="Elapsed recording time">
    {minutes}:{seconds}<span>.{tenths % 10}</span>
  </div>;
}

export default function Overlay() {
  const [state, setState] = useState<{ phase: DictationState["phase"]; message?: string; levels: number[] }>({
    phase: "idle",
    levels: silence,
  });
  useEffect(() => {
    let off: (() => void) | undefined;
    let disposed = false;
    listenDictation((next) => {
      if (disposed) return;
      setState((prev) => {
        if (next.phase !== "listening") return { phase: next.phase, message: next.message, levels: silence };
        // A queued meter sample can arrive after recording has already stopped.
        if (!next.recordingStarted && prev.phase !== "idle" && prev.phase !== "listening") return prev;
        const levels = prev.phase === "listening" && !next.recordingStarted ? prev.levels : silence;
        return {
          phase: next.phase,
          levels: next.level === undefined ? levels : [...levels.slice(1), next.level],
        };
      });
    }).then((fn) => {
      if (disposed) fn();
      else off = fn;
    });
    return () => { disposed = true; off?.(); };
  }, []);

  if (state.phase === "idle" || state.phase === "cancelled") return null;
  const listening = state.phase === "listening";
  const working = state.phase === "transcribing" || state.phase === "formatting";
  const problem = state.phase === "error" || (state.phase === "result" && Boolean(state.message));
  const label = listening ? "Recording" : state.message || (working
    ? "Processing dictation" : problem ? "Dictation interrupted" : "Dictation finished");

  return <main className="overlay-page">
    <div className={`dictation-signal ${state.phase}${listening || working ? " signal-active" : ""}${problem ? " has-problem" : ""}`}>
      {listening || working ? <>
        <div className="signal-recording">
          <div className="signal-label" role="status" aria-label={label}>
            {listening ? <span className="signal-dot" aria-hidden="true" />
              : <LoaderCircle className="signal-spinner" size={18} aria-hidden="true" />}
            {label}
          </div>
          {listening ? <RecordingTime /> : null}
        </div>
        <div className="signal-audio">
          {listening ? <><div className="voice-meter" aria-hidden="true">
            {state.levels.map((level, index) => {
              const strength = Math.min(1, Math.sqrt(Math.max(0, level - 0.004) * 12));
              return <i key={index} style={{ height: 4 + strength * 30 }} />;
            })}
          </div>
          <div className="signal-cancel"><strong>Esc</strong> to cancel</div></>
            : <div className="signal-progress" role="progressbar" aria-label={label}><span /></div>}
        </div>
      </> : <div className="signal-label" role="status" aria-label={label}>
        {problem ? <AlertCircle size={18} aria-hidden="true" /> : <Check size={18} aria-hidden="true" />}
        <span className="signal-message">{label}</span>
      </div>}
    </div>
  </main>;
}
