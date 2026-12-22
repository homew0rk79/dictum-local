import type { AppSettings, BootstrapData } from "./types";

export const defaultSettings: AppSettings = {
  settingsSchema: 2,
  uiLanguage: "es",
  setupVerified: false,
  onboardingComplete: false,
  model: "whisper-base",
  hotkey: { mode: "toggle", combo: "CommandOrControl+Shift+Space" },
  language: "auto",
  microphoneId: null,
  injection: "clipboard",
  whisperMode: false,
  snippetsVerbatim: true,
  history: { enabled: true, retentionDays: 30, storeAudio: false },
  autostart: false,
  realtime: { enabled: false, model: "nemotron-streaming", intonationQuestions: true },
  liveCleanup: { enabled: false, pasteAtEnd: false, inlineDraft: false, model: "qwen3:4b-instruct-2507-q4_K_M" },
  sync: { enabled: false, endpoint: "", username: "" },
};

export const browserBootstrap: BootstrapData = {
  settings: defaultSettings,
  devices: [{ id: "default", name: "Default microphone", isDefault: true }],
};
