import type { Language } from "../shared/i18n/catalog";

export type HotkeyMode = "hold" | "toggle" | "doubleTap";
export type InjectionMode = "clipboard" | "keystroke";

export interface AppSettings {
  settingsSchema: number;
  uiLanguage: Language;
  setupVerified: boolean;
  onboardingComplete: boolean;
  model: string;
  hotkey: { mode: HotkeyMode; combo: string };
  language: string;
  microphoneId: string | null;
  injection: InjectionMode;
  whisperMode: boolean;
  snippetsVerbatim: boolean;
  history: { enabled: boolean; retentionDays: number; storeAudio: false };
  autostart: boolean;
  realtime: { enabled: boolean; model: string; intonationQuestions: boolean };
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
