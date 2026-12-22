import type { Language } from "../shared/i18n/catalog";

export type ProviderId = "openrouter" | "mistral" | "local" | string;
export type HotkeyMode = "hold" | "toggle" | "doubleTap";
export type Tone = "auto" | "formal" | "casual" | "code";
export type InjectionMode = "clipboard" | "keystroke";

export interface FormattingSettings {
  provider: string | null;
  enabled: boolean;
  model: string;
  removeFillers: boolean;
  fixGrammar: boolean;
  tone: Tone;
}

export interface AppSettings {
  settingsSchema: number;
  uiLanguage: Language;
  setupVerified: boolean;
  providerModels: Record<string, string>;
  providerEndpoints: Record<string, string>;
  onboardingComplete: boolean;
  provider: ProviderId;
  model: string;
  localEndpoint: string;
  hotkey: { mode: HotkeyMode; combo: string };
  commandHotkey: string;
  language: string;
  microphoneId: string | null;
  injection: InjectionMode;
  formatting: FormattingSettings;
  whisperMode: boolean;
  snippetsVerbatim: boolean;
  history: { enabled: boolean; retentionDays: number; storeAudio: false };
  autostart: boolean;
  zeroRetention: boolean;
  fallbackProvider: ProviderId | null;
  allowCloudFallback: boolean;
  realtime: { enabled: boolean; provider: ProviderId; model: string; intonationQuestions: boolean };
  liveCleanup: { enabled: boolean; pasteAtEnd: boolean; inlineDraft: boolean; model: string };
  sync: { enabled: boolean; endpoint: string; username: string };
}

export interface AudioDevice { id: string; name: string; isDefault: boolean }

export interface LocalModel { id: string; name: string; engine: string; url: string; sha256: string; size: number; ramGb: number; license: string; languages: string[]; live: boolean; files: Record<string, string>; archive: boolean }
export interface ModelStatus { model: LocalModel; installed: boolean; downloaded: number; downloading: boolean }
export interface DownloadProgress { id: string; downloaded: number; total: number; phase: string }

export interface BootstrapData {
  settings: AppSettings;
  devices: AudioDevice[];
}

export type DictationPhase = "idle" | "listening" | "transcribing" | "formatting" | "result" | "error" | "cancelled";

export interface DictationState {
  phase: DictationPhase;
  recordingStarted?: boolean;
  polished?: boolean;
  level?: number;
  message?: string;
  text?: string;
  errorCode?: string;
}
