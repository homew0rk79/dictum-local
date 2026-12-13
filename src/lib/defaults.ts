import type { AppSettings, BootstrapData } from "./types";
import providers from "../../src-tauri/catalog/providers.json";

export const defaultSettings: AppSettings = {
  uiLanguage: "auto",
  setupVerified: false,
  providerModels: {},
  providerEndpoints: {},
  onboardingComplete: false,
  provider: "offline",
  model: "whisper-base",
  localEndpoint: "http://localhost:8000/v1",
  hotkey: { mode: "toggle", combo: "CommandOrControl+Shift+Space" },
  commandHotkey: "CommandOrControl+Shift+Period",
  language: "auto",
  microphoneId: null,
  injection: "clipboard",
  formatting: {
    provider: null,
    enabled: false,
    model: "mistralai/ministral-8b",
    removeFillers: true,
    fixGrammar: true,
    tone: "auto",
  },
  whisperMode: false,
  snippetsVerbatim: true,
  history: { enabled: true, retentionDays: 30, storeAudio: false },
  autostart: false,
  zeroRetention: true,
  fallbackProvider: null,
  allowCloudFallback: false,
  realtime: { enabled: false, provider: "offline", model: "nemotron-streaming", intonationQuestions: true },
  liveCleanup: { enabled: false, pasteAtEnd: false, inlineDraft: false, model: "qwen3:4b-instruct-2507-q4_K_M" },
  sync: { enabled: false, endpoint: "", username: "" },
};

export const browserBootstrap: BootstrapData = {
  settings: defaultSettings,
  apiKeyHints: {},
  devices: [{ id: "default", name: "Default microphone", isDefault: true }],
  dictionary: [],
  snippets: [],
  version: "dev",
  providers,
};
