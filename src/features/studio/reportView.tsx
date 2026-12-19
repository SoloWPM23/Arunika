// Viewer Report di panel tengah: chip format, judul, meta, isi bersitasi, Copy, Export, ganti nama, dan hapus.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button, IconButton } from "../../components/button";
import { Icon } from "../../components/icon";
import { LockedFeature } from "../../components/lockedFeature";
import { formatRelativeDay } from "../../lib/format";
import { tauriApi, type chatCitation, type reportTemplate, type studioDetail } from "../../lib/tauriApi";
import { ReportDocument } from "./reportDocument";
import { StudioOutputMenu } from "./studioOutputMenu";
import styles from "./studioView.module.css";

// Chip template yang bisa dipilih.
const chips: reportTemplate[] = ["custom", "briefingDoc", "studyGuide"];
// Chip template yang tampil terkunci.
const lockedChips = ["blogPost", "faq", "timeline"];
// Kecepatan baca untuk perkiraan menit baca.
const wordsPerMinute = 200;

type reportViewProps = {
  outputId: string;
  modelName: (modelId: string) => string;
  onClose: () => void;
  onOpenCitation: (citation: chatCitation) => void;
  onCustomize: (template: reportTemplate) => void;
};

// Viewer satu laporan beserta aksinya.
export function ReportView({ outputId, modelName, onClose, onOpenCitation, onCustomize }: reportViewProps) {
  const { t, i18n } = useTranslation();
  const [detail, setDetail] = useState<studioDetail | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    tauriApi
      .getStudioOutput(outputId)
      .then(setDetail)
      .catch((reason) => setError(String(reason)));
  }, [outputId]);

  // Menyalin Markdown laporan dan menampilkan tanda Copied sebentar.
  const copy = async () => {
    await navigator.clipboard.writeText(await tauriApi.getReportMarkdown(outputId));
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1500);
  };

  // Menyimpan laporan ke file Markdown dan menampilkan path-nya.
  const exportFile = async () => {
    setNotice(null);
    try {
      const path = await tauriApi.exportReportMarkdown(outputId);
      if (path) setNotice(t("studio.exported", { path }));
    } catch (reason) {
      setNotice(String(reason));
    }
  };

  const markdown = detail?.contentMarkdown ?? "";
  const minutes = Math.max(1, Math.round(markdown.split(/\s+/).filter(Boolean).length / wordsPerMinute));
  const finished = detail?.completedAt ?? detail?.createdAt ?? 0;
  const day = formatRelativeDay(finished, Date.now(), i18n.language);
  const time = new Intl.DateTimeFormat(i18n.language, { hour: "2-digit", minute: "2-digit" }).format(finished);

  return (
    <>
      <div className={styles.header}>
        <IconButton icon="chevronLeft" label={t("studio.backToChat")} onClick={onClose} />
        <h2 className={styles.headerTitle}>{t("studio.reports")}</h2>
        <Button
          variant="ghost"
          icon={copied ? "check" : "copy"}
          className={styles.compactButton}
          aria-label={copied ? t("studio.copied") : t("studio.copy")}
          disabled={!detail}
          onClick={() => void copy()}
        >
          <span className={styles.buttonLabel}>{copied ? t("studio.copied") : t("studio.copy")}</span>
        </Button>
        <Button
          icon="download"
          className={styles.compactButton}
          aria-label={t("studio.export")}
          disabled={!detail}
          onClick={() => void exportFile()}
        >
          <span className={styles.buttonLabel}>{t("studio.export")}</span>
        </Button>
        <StudioOutputMenu
          outputId={outputId}
          kind="report"
          title={detail?.title ?? null}
          onRenamed={(title) => setDetail((current) => current && { ...current, title })}
          onDeleted={onClose}
          onError={setNotice}
        />
      </div>

      <div className={styles.formats}>
        {chips.map((template) =>
          detail?.subtype === template ? (
            <span key={template} className={styles.chipActive} aria-current="true">
              <Icon name="check" size={16} />
              {t(`studio.template.${template}`)}
            </span>
          ) : (
            <button key={template} type="button" className={styles.chip} onClick={() => onCustomize(template)}>
              {template === "custom" ? `+ ${t("studio.template.custom")}` : t(`studio.template.${template}`)}
            </button>
          ),
        )}
        {lockedChips.map((template) => (
          <LockedFeature key={template}>
            <span className={styles.chip}>{t(`studio.template.${template}`)}</span>
          </LockedFeature>
        ))}
      </div>

      <div className={styles.document}>
        {error && (
          <p className={styles.error} role="alert">
            {error}
          </p>
        )}
        {detail && (
          <>
            <h1 className={styles.title}>{detail.title}</h1>
            <p className={styles.meta}>
              {t("studio.meta", {
                count: detail.sourceCount,
                model: detail.modelId ? modelName(detail.modelId) : "",
                date: `${day.charAt(0).toUpperCase()}${day.slice(1)}, ${time}`,
                minutes,
              })}
            </p>
            {notice && (
              <p className={styles.notice} role="status">
                {notice}
              </p>
            )}
            <ReportDocument markdown={markdown} citations={detail.citations} onOpenCitation={onOpenCitation} />
          </>
        )}
      </div>
    </>
  );
}
