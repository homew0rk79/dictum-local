import { useState } from "react";
import { Button, Card, Field, Select, Toggle } from "../../components/Ui";
import { displayShortcut, shortcutFromKeyEvent } from "../../lib/hotkey";
import type { AppSettings, AudioDevice, HotkeyMode, InjectionMode } from "../../lib/types";
import { useT } from "../../shared/i18n/I18nProvider";
import { isTauri } from "../../shared/ipc/invoke";
import { listModels, save } from "./api";
import { LanguageField } from "./components/SettingsFields";
import { MicrophoneControl } from "./MicrophoneControl";
import "./settings.css";

export type Theme = "auto" | "light" | "dark";
const modes = ["hold", "toggle", "doubleTap"] as const;
const liveModel = "nemotron-streaming";

export function SettingsScreen({ initial, devices, theme, onTheme, onSaved }: {
  initial: AppSettings; devices: AudioDevice[]; theme: Theme;
  onTheme: (theme: Theme) => void; onSaved: (settings: AppSettings) => void;
}) {
  const t = useT();
  const [settings, setSettings] = useState(initial);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<"settings.error" | "settings.liveMissing">();
  const [capturing, setCapturing] = useState(false);
  const { hotkey, realtime, liveCleanup } = settings;
  const patch = (value: Partial<AppSettings>) => setSettings(current => ({ ...current, ...value }));
  async function run(action: () => Promise<void>) {
    setBusy(true);
    setError(undefined);
    try { await action(); }
    catch { setError("settings.error"); }
    finally { setBusy(false); }
  }

  return <section className="page prisma-settings">
    <h1>{t("nav.settings")}</h1>
    <form className="settings-grid" onSubmit={e => {
      e.preventDefault();
      if (!busy) void run(async () => { await save(settings); onSaved(settings); });
    }}>
      <MicrophoneControl devices={devices} device={settings.microphoneId} onChange={microphoneId => patch({ microphoneId })} />
      <Card>
        <h2>{t("settings.dictation")}</h2>
        <Field label={t("settings.hotkey")}><Select value={hotkey.mode} onChange={e => patch({ hotkey: { ...hotkey, mode: e.target.value as HotkeyMode } })}>
          {modes.map(mode => <option key={mode} value={mode} disabled={mode === "hold" && realtime.enabled}>{t(`dictation.${mode}`)}</option>)}
        </Select></Field>
        {hotkey.mode !== "doubleTap" && <Button type="button" variant="secondary" onClick={() => setCapturing(true)}
          onBlur={() => setCapturing(false)} onKeyDown={e => {
            if (!capturing) return;
            e.preventDefault();
            const result = shortcutFromKeyEvent(e.nativeEvent);
            if (result.combo) patch({ hotkey: { ...hotkey, combo: result.combo } });
            if (result.combo || result.cancelled) setCapturing(false);
          }}>{capturing ? t("settings.capture") : `${t("dictation.shortcut")} · ${displayShortcut(hotkey.combo)}`}</Button>}
        <Toggle label={t("settings.live")} checked={realtime.enabled} disabled={busy} onChange={enabled => void run(async () => {
          if (enabled && isTauri() && !(await listModels()).some(row => row.model.id === liveModel && row.installed && !row.downloading)) {
            setError("settings.liveMissing");
            return;
          }
          setSettings(current => ({
            ...current,
            realtime: enabled ? { ...current.realtime, enabled, model: liveModel } : { ...current.realtime, enabled },
            hotkey: enabled && current.hotkey.mode === "hold" ? { ...current.hotkey, mode: "toggle" } : current.hotkey,
          }));
        })} />
        <Toggle label={t("settings.polish")} checked={liveCleanup.enabled}
          onChange={enabled => patch({ liveCleanup: { ...liveCleanup, enabled, pasteAtEnd: enabled } })} />
        <Toggle label={t("settings.inlineDraft")} description={t("settings.inlineDraftHint")}
          checked={realtime.enabled && (!liveCleanup.enabled || liveCleanup.inlineDraft)}
          disabled={!realtime.enabled || !liveCleanup.enabled}
          onChange={inlineDraft => patch({ liveCleanup: { ...liveCleanup, inlineDraft } })} />
        <Toggle label={t("settings.prosody")} checked={realtime.intonationQuestions} disabled={!realtime.enabled}
          onChange={intonationQuestions => patch({ realtime: { ...realtime, intonationQuestions } })} />
        <Toggle label={t("settings.boost")} checked={settings.whisperMode} onChange={whisperMode => patch({ whisperMode })} />
      </Card>
      <Card>
        <h2>{t("settings.system")}</h2>
        <Field label={t("settings.insertion")}><Select value={settings.injection} onChange={e => patch({ injection: e.target.value as InjectionMode })}>
          <option value="clipboard">{t("settings.paste")}</option><option value="keystroke">{t("settings.type")}</option>
        </Select></Field>
        <Toggle label={t("settings.autostart")} checked={settings.autostart} onChange={autostart => patch({ autostart })} />
        <LanguageField value={settings.uiLanguage} onChange={uiLanguage => patch({ uiLanguage })} />
        <Field label={t("settings.theme")}><Select value={theme} onChange={e => onTheme(e.target.value as Theme)}>
          {(["auto", "light", "dark"] as const).map(value => <option key={value} value={value}>{t(`settings.theme.${value}`)}</option>)}
        </Select></Field>
      </Card>
      <div><Button busy={busy}>{t("settings.save")}</Button>{error && <p role="alert">{t(error)}</p>}</div>
    </form>
  </section>;
}
