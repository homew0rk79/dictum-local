import { useCallback, useEffect, useState } from "react";
import { I18nProvider } from "./shared/i18n/I18nProvider";
import { isPage, type Page } from "./app/Sidebar";
import { Shell } from "./app/Shell";
import { bootstrap, onNavigate } from "./features/settings/api";
import { SettingsScreen, type Theme } from "./features/settings/SettingsScreen";
import { ModelsScreen } from "./features/models/ModelsScreen";
import type { AppSettings, BootstrapData } from "./lib/types";
import { VocabularyScreen } from "./features/vocabulary/VocabularyScreen";
import { DictationScreen } from "./features/dictation/DictationScreen";
import { OnboardingScreen } from "./features/onboarding/OnboardingScreen";
import dictumLogo from "../logos/Dictum_png.png";

export default function App() {
  const [data, setData] = useState<BootstrapData | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [theme, setTheme] = useState<Theme>(() => {
    const saved = localStorage.getItem("dictum.theme");
    return saved === "light" || saved === "dark" ? saved : "auto";
  });
  const updateSettings = (settings: AppSettings) => setData(current => current && { ...current, settings });
  const [page, setPage] = useState<Page>(() => {
    const preview = new URLSearchParams(location.search).get("preview");
    return isPage(preview) ? preview : "home";
  });
  const reload = useCallback(async () => {
    setError(null);
    try {
      // Never let a slow or wedged backend leave the app stuck on the loader forever:
      // bail out after 15s and show an actionable error with a retry button instead.
      const result = await Promise.race([
        bootstrap(),
        new Promise<never>((_, reject) => setTimeout(() => reject(new Error("Dictum took too long to start. A microphone driver or the app data may be unavailable.")), 15000)),
      ]);
      setData(result);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }, []);
  useEffect(() => { void reload(); }, [reload]);
  useEffect(() => {
    const subscription = onNavigate(() => setPage("settings"));
    void subscription.catch(() => {});
    return () => { void subscription.then(off => off(), () => {}); };
  }, []);
  if (!data && error) return <div className="app-loader"><div className="app-error">
    <div className="brand-mark"><img src={dictumLogo} alt="Dictum" /></div>
    <h1>Dictum couldn't start</h1>
    <p>{error}</p>
    <button className="app-error-retry" onClick={() => void reload()}>Retry</button>
  </div></div>;
  if (!data) return <div className="app-loader"><div className="brand-mark pulse"><img src={dictumLogo} alt="Dictum" /></div></div>;
  if (!data.settings.onboardingComplete) return <OnboardingScreen initial={data.settings} devices={data.devices}
    onComplete={settings => { setPage("home"); updateSettings(settings); }} />;
  return <I18nProvider language={data.settings.uiLanguage}><Shell page={page} onNavigate={setPage} theme={theme}>
    {page === "home" ? <DictationScreen settings={data.settings} onVocabularySaved={reload} /> : null}
    {page === "dictionary" ? <VocabularyScreen /> : null}
    {page === "models" ? <ModelsScreen settings={data.settings} onSelected={updateSettings} /> : null}
    {page === "settings" ? <SettingsScreen initial={data.settings} devices={data.devices} theme={theme}
      onTheme={value => { localStorage.setItem("dictum.theme", value); setTheme(value); }} onSaved={updateSettings} /> : null}
  </Shell></I18nProvider>;
}
