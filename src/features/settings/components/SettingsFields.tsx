import { Button, Card, Field, Select } from "../../../components/Ui";
import type { AudioDevice } from "../../../lib/types";
import type { Language } from "../../../shared/i18n/catalog";
import { useT } from "../../../shared/i18n/I18nProvider";

export function LanguageField({ value, onChange }: { value: Language; onChange: (value: Language) => void }) {
  const t = useT();
  return <Field label={t("language.label")}><Select value={value} onChange={e => onChange(e.target.value as Language)}>
    <option value="auto">{t("language.auto")}</option><option value="es">Español</option><option value="en">English</option>
  </Select></Field>;
}

export function MicrophoneField({ devices, device, onChange, testing, onTest, level, error }: {
  devices: AudioDevice[]; device: string | null; onChange: (value: string | null) => void;
  testing: boolean; onTest: () => void; level: number; error: boolean;
}) {
  const t = useT();
  return <Card>
    <Field label={t("settings.mic")}><Select value={device ?? ""} disabled={testing} onChange={e => onChange(e.target.value || null)}>
      <option value="">{t("settings.defaultMic")}</option>
      {devices.map(item => <option key={item.id} value={item.id}>{item.name}</option>)}
    </Select></Field>
    <div className="mic-controls">
      <meter aria-label={t("settings.level")} max={1} value={level} />
      <Button type="button" variant="secondary" onClick={onTest}>{t(testing ? "settings.stopMic" : "settings.testMic")}</Button>
    </div>
    {error && <p role="alert">{t("settings.micError")}</p>}
  </Card>;
}
