import { invoke, listen } from "../../shared/ipc/invoke";

export { copyText, listenDictation, listLocalModels, startRecording, stopRecording } from "../../lib/bridge";

export interface LastDictation {
  raw: string;
  corrected: string;
  finalText: string;
  applied: { from: string; to: string; start: number; end: number }[];
  polished: boolean;
  inserted: boolean;
  at: number;
}

export const getLastDictation = () => invoke<LastDictation | null>("get_last_dictation", undefined, () => null);
export const listenLastDictation = (onDictation: (value: LastDictation) => void) =>
  listen<LastDictation>("last-dictation", ({ payload }) => onDictation(payload), { target: "main" });
export const saveTerm = (term: string, variant: string) =>
  invoke("save_vocab_entry", { draft: { term: term.trim(), variants: [variant.trim()], enabled: true, note: "" } },
    () => { throw new Error("Desktop only"); });
