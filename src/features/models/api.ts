import { invoke, listen } from "../../shared/ipc/invoke";
import type { AppSettings, DownloadProgress, LocalModel, ModelStatus } from "../../lib/types";
export { copyText } from "../../shared/ipc/clipboard";

export const list = () => invoke<ModelStatus[]>("list_local_models", undefined, async () => {
  const { default: models } = await import("../../../src-tauri/catalog/local-models.json");
  return (models as unknown as LocalModel[]).map(model => ({ model, installed: false, downloaded: 0, downloading: false }));
});
export const download = (id: string) => invoke<void>("download_local_model", { id }, desktopOnly);
export const pause = (id: string) => invoke<void>("pause_local_model", { id }, desktopOnly);
export const remove = (id: string) => invoke<void>("delete_local_model", { id }, desktopOnly);
export const importModel = (id: string, path: string) => invoke<void>("import_local_model", { id, path }, desktopOnly);
export const onProgress = (handler: (event: DownloadProgress) => void) =>
  listen<DownloadProgress>("model:progress", ({ payload }) => handler(payload));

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
