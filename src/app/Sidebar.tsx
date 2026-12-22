import { AudioLines, BookOpenText, HardDrive, Settings2 } from "lucide-react";
import { useT } from "../shared/i18n/I18nProvider";

const entries = [
  ["home", "nav.home", AudioLines],
  ["dictionary", "nav.vocabulary", BookOpenText],
  ["models", "nav.models", HardDrive],
  ["settings", "nav.settings", Settings2],
] as const;

export type Page = typeof entries[number][0];
export const isPage = (value: string | null): value is Page => entries.some(([id]) => id === value);

export function Sidebar({ page, onNavigate }: { page: Page; onNavigate: (page: Page) => void }) {
  const t = useT();
  return <aside className="sidebar">
    <div className="prisma-brand"><AudioLines size={17} aria-hidden />Dictum Local</div>
    <nav aria-label={t("nav.label")}>{entries.map(([id, key, Icon]) =>
      <button key={id} type="button" aria-current={page === id ? "page" : undefined} onClick={() => onNavigate(id)}>
        <Icon size={17} aria-hidden />{t(key)}
      </button>,
    )}</nav>
  </aside>;
}
