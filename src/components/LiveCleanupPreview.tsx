import { useEffect, useId, useRef, useState } from "react";
import { Copy } from "lucide-react";
import { copyText, getLiveCleanup, listenLiveCleanup } from "../lib/bridge";
import { useI18n } from "../lib/i18n";
import type { LiveCleanupState } from "../lib/types";
import { Button, Card } from "./Ui";

export default function LiveCleanupPreview() {
  const { t } = useI18n();
  const headingId = useId();
  const [preview, setPreview] = useState<LiveCleanupState | null>(null);
  const [copied, setCopied] = useState<boolean | null>(null);
  const currentPreview = useRef<LiveCleanupState | null>(null);

  useEffect(() => {
    let disposed = false;
    let request = 0;
    let unlisten: (() => void) | undefined;

    async function refresh() {
      if (disposed) return;
      const currentRequest = ++request;
      currentPreview.current = null;
      setPreview(null);
      setCopied(null);
      const next = await getLiveCleanup().catch((): LiveCleanupState => ({ status: "unavailable" }));
      if (!disposed && currentRequest === request) {
        currentPreview.current = next;
        setPreview(next);
      }
    }

    void listenLiveCleanup(() => void refresh()).then((off) => {
      if (disposed) {
        off();
        return;
      }
      unlisten = off;
      // Read only after subscribing so changes during registration are not missed.
      void refresh();
    }).catch(() => {
      if (!disposed) setPreview({ status: "unavailable" });
    });

    return () => {
      disposed = true;
      currentPreview.current = null;
      unlisten?.();
    };
  }, []);

  if (!preview) return null;

  const text = preview.status === "ready" || preview.status === "unpasted" || preview.status === "original"
    ? preview.text : undefined;

  async function copy(current: LiveCleanupState, exactText: string) {
    if (currentPreview.current !== current) return;
    const succeeded = await copyText(exactText).then(() => true, () => false);
    if (currentPreview.current === current) setCopied(succeeded);
  }

  return <Card aria-labelledby={headingId}>
    <div className="section-title">
      <h2 id={headingId}>{t("Cleanup preview", "Aperçu du texte nettoyé")}</h2>
      {text ? <Button type="button" variant="secondary" onClick={() => void copy(preview, text)}>
        <Copy size={14} aria-hidden="true" />
        {preview.status === "original" ? t("Copy original text", "Copier le texte original") : t("Copy cleaned text", "Copier le texte corrigé")}
      </Button> : null}
    </div>
    {preview.status === "unpasted" ? <p className="field-help" role="status">
      {t("The corrected text could not be pasted into the original field, so it was copied to the clipboard. Paste it with Ctrl+V.", "Le texte corrigé n’a pas pu être inséré dans le champ d’origine : il a été copié dans le presse-papiers. Collez-le avec Ctrl+V.")}
    </p> : null}
    {preview.status === "original" ? <p className="field-help" role="status">
      {preview.inserted
        ? t("Your original dictation was inserted.", "Votre dictée originale a été insérée.")
        : t("Local cleanup is unavailable. You can copy the original dictation.", "Le nettoyage local est indisponible. Vous pouvez copier la dictée originale.")}
    </p> : null}
    {text ? <pre className="cleanup-preview-text">{text}</pre> : <p className="latest-text" role="status">
      {preview.status === "pending"
        ? t("Cleaning up your dictation locally…", "Nettoyage local de votre dictée…")
        : t("Local cleanup is unavailable for this dictation.", "Le nettoyage local est indisponible pour cette dictée.")}
    </p>}
    {copied !== null ? <p className="field-help" role="status">
      {copied ? t("Copied", "Copié") : t("Could not copy the text. Try again.", "Impossible de copier le texte. Réessayez.")}
    </p> : null}
  </Card>;
}
