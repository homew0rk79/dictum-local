import { invoke } from "../../shared/ipc/invoke";
import type { AppSettings } from "../../lib/types";

export {
  listLocalModels as list, downloadLocalModel as download, pauseLocalModel as pause, deleteLocalModel as remove,
  importLocalModel as importModel, listenModelProgress as onProgress, copyText,
} from "../../lib/bridge";

function desktopOnly(): never { throw new Error("Desktop only"); }
export const select = (id: string) => invoke<AppSettings>("select_model", { id }, desktopOnly);

export type OllamaStatus = {
  reachable: boolean;
  local_only: boolean | null;
  model_present: boolean;
  models: string[];
  model: string | null;
};

export const checkOllama = (model: string) => invoke<OllamaStatus>("check_ollama", { model }, desktopOnly);
