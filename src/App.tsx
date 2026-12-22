import { useCallback, useEffect, useState } from "react";
import { I18nProvider } from "./shared/i18n/I18nProvider";
import { resolveLocale, translate } from "./shared/i18n/catalog";
import { isPage, type Page } from "./app/Sidebar";
import { Shell } from "./app/Shell";
import { saveSettings, bootstrap, isTauri, listenSettingsNavigation, windowLabel } from "./lib/bridge";
import { ModelsScreen } from "./features/models/ModelsScreen";
import type { BootstrapData } from "./lib/types";
import Dictionary from "./routes/Dictionary";
import { DictationScreen } from "./features/dictation/DictationScreen";
import Overlay from "./routes/Overlay";
import Onboarding from "./routes/Onboarding";
import Settings from "./routes/Settings";
import dictumLogo from "../logos/Dictum_png.png";

export default function App() {
  const [data, setData] = useState<BootstrapData | null>(null);
  const [error, setError] = useState<string | null>(null);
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
    const subscription = listenSettingsNavigation(() => setPage("settings"));
    return () => { void subscription.then(off => off()); };
  }, []);
  if (windowLabel() === "overlay") return <Overlay />;
  if (!data && error) return <div className="app-loader"><div className="app-error">
    <div className="brand-mark"><img src={dictumLogo} alt="Dictum" /></div>
    <h1>Dictum couldn't start</h1>
    <p>{error}</p>
    <button className="app-error-retry" onClick={() => void reload()}>Retry</button>
  </div></div>;
  if (!data) return <div className="app-loader"><div className="brand-mark pulse"><img src={dictumLogo} alt="Dictum" /></div></div>;
  const previewDashboard = !isTauri() && new URLSearchParams(location.search).has("preview");
  if (!data.settings.onboardingComplete && !previewDashboard) return <Onboarding providers={data.providers} initial={data.settings} devices={data.devices} apiKeyHints={data.apiKeyHints} onComplete={reload} />;
  return <I18nProvider language={data.settings.uiLanguage}><Shell page={page} onNavigate={setPage}>
    {!data.settings.setupVerified ? <div className="setup-incomplete" role="status"><span>{translate(resolveLocale(data.settings.uiLanguage), "setup.prompt")}</span><button className="button secondary" onClick={async () => { await saveSettings({ ...data.settings, onboardingComplete: false }); await reload(); }}>{translate(resolveLocale(data.settings.uiLanguage), "setup.resume")}</button></div> : null}
    {page === "home" ? <DictationScreen settings={data.settings} onVocabularySaved={reload} /> : null}
    {page === "dictionary" ? <Dictionary terms={data.dictionary} reload={reload} liveMode={data.settings.realtime.enabled} /> : null}
    {page === "models" ? <ModelsScreen settings={data.settings} /> : null}
    {page === "settings" ? <Settings key={JSON.stringify(data.settings)} initial={data.settings} providers={data.providers} devices={data.devices} apiKeyHints={data.apiKeyHints} onSaved={reload} /> : null}
  </Shell></I18nProvider>;
}
