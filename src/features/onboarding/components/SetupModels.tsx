import type { DownloadProgress, ModelStatus } from "../../../lib/types";
import { useT } from "../../../shared/i18n/I18nProvider";
import { ModelRow } from "../../models/components/ModelsView";
import "../../models/models.css";

export function SetupModels({ rows, progress, busy, onDownload, onSelect, onPause }: {
  rows: ModelStatus[] | undefined; progress: DownloadProgress | undefined; busy: boolean;
  onDownload: (id: string) => void; onSelect: (id: string) => void; onPause: (id: string) => void;
}) {
  const t = useT();
  return <section className="card models-list">
    {!rows && <p role="status">{t("models.loading")}</p>}
    {rows?.filter(row => !row.model.live).map(row => {
      const id = row.model.id;
      return <ModelRow key={id} row={row} active={false} disabled={busy}
        progress={progress?.id === id ? progress : undefined}
        onDownload={() => onDownload(id)} onSelect={() => onSelect(id)} onPause={() => onPause(id)} />;
    })}
  </section>;
}
