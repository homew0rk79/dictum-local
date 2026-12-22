import { invoke, listen } from "../../shared/ipc/invoke";
import { browserBootstrap } from "../../lib/defaults";
import type { AppSettings, BootstrapData } from "../../lib/types";
export { list as listModels } from "../models/api";

export const bootstrap = () => invoke<BootstrapData>("bootstrap", undefined, () => browserBootstrap);
export const save = (settings: AppSettings) =>
  invoke<void>("save_settings", { settings }, () => { browserBootstrap.settings = settings; });
export const onNavigate = (open: () => void) => listen("navigation:settings", open);
export const startMic = (deviceId: string | null) => invoke<void>("start_mic_test", { deviceId }, () => {});
export const stopMic = () => invoke<void>("stop_mic_test", undefined, () => {});
