import { invoke } from "../../shared/ipc/invoke";

export interface Draft {
  id?: number;
  term: string;
  variants: string[];
  note: string;
  enabled: boolean;
  contextual: boolean;
}

export interface Entry extends Draft { id: number }
export interface Outcome {
  text: string;
  applied: { from: string; to: string; start: number; end: number }[];
  contextualMatch: boolean;
}

function desktopOnly(): never {
  throw { code: "DesktopOnly" };
}

export const list = () => invoke<Entry[]>("list_vocabulary", undefined, () => []);
export const save = (draft: Draft) => invoke<Entry>("save_vocab_entry", { draft }, desktopOnly);
export const remove = (id: number) => invoke<void>("delete_vocab_entry", { id }, desktopOnly);
export const toggle = (id: number, enabled: boolean) => invoke<void>("toggle_vocab_entry", { id, enabled }, desktopOnly);
export const testVocabulary = (text: string) => invoke<Outcome>("test_vocabulary", { text }, desktopOnly);
