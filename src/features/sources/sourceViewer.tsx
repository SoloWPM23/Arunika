// Source viewer (layar 09, SRC-13): source guide, metadata, dan teks hasil ekstraksi.
// `highlight` menyorot passage yang dikutip dan menggulirnya ke tampilan (SRC-14, dipakai sitasi chat).
import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../../components/button";
import { Icon } from "../../components/icon";
import { tauriApi, type sourceDetail } from "../../lib/tauriApi";
import { MarkdownView, type textRange } from "./markdownView";
import { sourceErrorText } from "./sourceList";
import styles from "./sourceViewer.module.css";

type sourceViewerProps = { sourceId: string; highlight?: textRange; citedNumber?: number };

export function SourceViewer({ sourceId, highlight, citedNumber }: sourceViewerProps) {
  const { t, i18n } = useTranslation();
  const [detail, setDetail] = useState<sourceDetail | null>(null);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(() => {
    tauriApi
      .getSourceDetail(sourceId)
      .then(setDetail)
      .catch((reason) => setError(String(reason)));
  }, [sourceId]);

  useEffect(() => {
    load();
  }, [load]);

  // Status, guide, dan teks berubah selama ingest; viewer ikut diperbarui.
  useEffect(() => {
    if (!detail) return;
    let unlisten: (() => void) | undefined;
    let active = true;
    void tauriApi
      .onSourcesChanged((notebookId) => notebookId === detail.notebookId && load())
      .then((stop) => (active ? (unlisten = stop) : stop()));
    return () => {
      active = false;
      unlisten?.();
    };
  }, [detail?.notebookId, load]);

  if (error) {
    return (
      <p className={styles.error} role="alert">
        {error}
      </p>
    );
  }
  if (!detail) return null;

  const added = new Intl.DateTimeFormat(i18n.language, { day: "numeric", month: "short" }).format(detail.createdAt);
  const meta = [
    t(`viewer.kind.${detail.kind}`),
    detail.pageCount !== null && t("viewer.pages", { count: detail.pageCount }),
    t("viewer.added", { date: added }),
    detail.chunkCount > 0 && t("viewer.passages", { count: detail.chunkCount }),
  ].filter(Boolean);

  return (
    <div className={styles.viewer}>
      {detail.status === "failed" ? (
        <div className={styles.failed} role="alert">
          <p>{sourceErrorText(t, detail)}</p>
          <Button icon="refresh" onClick={() => void tauriApi.retrySource(detail.id)}>
            {t("sources.retry")}
          </Button>
        </div>
      ) : (
        <section className={styles.guide} aria-label={t("viewer.guide")}>
          <p className={styles.guideTitle}>
            <Icon name="book" size={18} />
            {t("viewer.guide")}
          </p>
          {detail.guideSummary ? (
            <>
              <p className={styles.guideSummary}>{detail.guideSummary}</p>
              <ul className={styles.topics}>
                {detail.guideTopics.map((topic) => (
                  <li key={topic} className={styles.topic}>
                    {topic}
                  </li>
                ))}
              </ul>
            </>
          ) : (
            <p className={styles.guidePending}>{t("viewer.guidePending")}</p>
          )}
        </section>
      )}
      <p className={styles.meta}>{meta.join(" · ")}</p>
      {detail.markdown ? (
        <MarkdownView
          markdown={detail.markdown}
          highlight={highlight}
          citedLabel={
            citedNumber !== undefined && (
              <>
                <span className={styles.citedNumber}>{citedNumber}</span>
                {t("viewer.cited")}
              </>
            )
          }
        />
      ) : (
        <p className={styles.guidePending}>{t("viewer.textPending")}</p>
      )}
    </div>
  );
}
