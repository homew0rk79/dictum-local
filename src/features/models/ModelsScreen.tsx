import LocalModels from "../../components/LocalModels";
import type { AppSettings } from "../../lib/types";
import { useT } from "../../shared/i18n/I18nProvider";

export function ModelsScreen({ settings }: { settings: AppSettings }) {
  const t = useT();
  const { realtime } = settings;
  const selected = realtime.enabled && realtime.provider === "offline" ? realtime.model
    : settings.provider === "offline" ? settings.model : "";
  return <section className="page">
    <h1>{t("nav.models")}</h1>
    <LocalModels selected={selected} spokenLanguage={settings.language} />
  </section>;
}
