import { useEffect, useState } from "react";
import { listenDictation } from "../dictation/api";
import { isTauri } from "../../shared/ipc/invoke";
import { startMic, stopMic } from "./api";
import { MicrophoneField } from "./components/SettingsFields";
import type { AudioDevice } from "../../lib/types";

export function MicrophoneControl(props: { devices: AudioDevice[]; device: string | null; onChange: (value: string | null) => void }) {
  const [testing, setTesting] = useState(false);
  const [level, setLevel] = useState(0);
  const [error, setError] = useState(false);
  useEffect(() => {
    if (!testing) return;
    let active = true;
    const off = listenDictation(state => {
      if (active && state.phase === "listening" && state.level !== undefined)
        setLevel(Math.min(1, Math.sqrt(Math.max(0, state.level) * 8)));
    });
    const started = off.then(async () => {
      if (!active) return false;
      await startMic(props.device);
      return true;
    });
    const fail = () => { if (active) { setError(true); setTesting(false); } };
    void started.catch(fail);
    const timer = window.setTimeout(() => setTesting(false), 15_000);
    return () => {
      active = false;
      window.clearTimeout(timer);
      void off.then(unlisten => unlisten(), () => {});
      void started.then(async acquired => { if (acquired) await stopMic(); }).catch(() => {});
    };
  }, [testing, props.device]);

  return <MicrophoneField {...props} testing={testing} level={testing ? level : 0} error={error} onTest={() => {
    setLevel(0);
    setError(!isTauri());
    setTesting(isTauri() && !testing);
  }} />;
}
