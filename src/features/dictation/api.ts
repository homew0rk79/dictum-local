import { invoke, listen } from "../../shared/ipc/invoke";
import type { DictationState } from "../../lib/types";

export { list as listLocalModels } from "../models/api";
export { copyText } from "../../shared/ipc/clipboard";
export const listenDictation = (handler: (state: DictationState) => void) =>
  listen<DictationState>("dictation:state", ({ payload }) => handler(payload));
export const startRecording = () => invoke<void>("start_recording", { commandMode: false }, () => {});
export const stopRecording = () => invoke<void>("stop_recording", undefined, () => {});
export const cancelRecording = () => invoke<void>("cancel_recording", undefined, () => {});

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
