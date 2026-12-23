import { useCallback, useEffect, useState } from "react";
import { I18nProvider, useT } from "./shared/i18n/I18nProvider";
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
  const t = useT("auto");
  const [error, setError] = useState<{ detail?: string } | null>(null);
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
    let timer: ReturnType<typeof setTimeout> | undefined;
    try {
      const result = await Promise.race([
        bootstrap(),
        new Promise<null>(resolve => { timer = setTimeout(() => resolve(null), 15_000); }),
      ]);
      if (result) setData(result);
      else setError({});
    } catch (e) {
      setError({ detail: e instanceof Error ? e.message : String(e) });
    } finally {
      clearTimeout(timer);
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
    <h1>{t("app.startError")}</h1>
    <p>{error.detail ?? t("app.startTimeout")}</p>
    <button className="app-error-retry" onClick={() => void reload()}>{t("setup.retry")}</button>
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
