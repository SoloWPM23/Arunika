// Kartu output Studio di daftar Notes: progres, gagal, atau siap dibuka.
import type { TFunction } from "i18next";
import { useTranslation } from "react-i18next";
import { Button } from "../../components/button";
import { Icon } from "../../components/icon";
import type { studioSummary, studioType } from "../../lib/tauriApi";
import notesStyles from "../notes/notesList.module.css";
import styles from "./studioOutputCard.module.css";

// Ikon untuk setiap tipe output Studio.
export const studioIcon: Record<studioType, string> = {
  report: "report",
  flashcards: "flashcards",
  quiz: "quiz",
  mindMap: "mindMap",
};

// Mengambil nama tunggal tipe output.
export function studioName(t: TFunction, output: studioSummary): string {
  return t(`studio.typeName.${output.type}`);
}

// Menyusun label tipe output beserta template-nya.
export function studioKindLabel(t: TFunction, output: studioSummary): string {
  return output.subtype ? t("studio.kindLabel", { template: t(`studio.template.${output.subtype}`) }) : studioName(t, output);
}

type studioOutputCardProps = {
  output: studioSummary;
  withoutGuide: number;
  onOpen: () => void;
  onRetry: () => void;
  onDelete: () => void;
};

// Kartu output Studio sesuai statusnya.
export function StudioOutputCard({ output, withoutGuide, onOpen, onRetry, onDelete }: studioOutputCardProps) {
  const { t } = useTranslation();
  const name = studioName(t, output);

  if (output.status === "queued" || output.status === "running") {
    const template = output.subtype ? t(`studio.template.${output.subtype}`) : name;
    const language = t(output.options.language === "id" ? "studio.languageId" : "studio.languageEn");
    return (
      <div className={styles.generating} aria-busy="true">
        <span className={styles.row}>
          <Icon name={studioIcon[output.type]} size={18} />
          <span className={styles.title}>
            {t(output.status === "running" ? "studio.generating" : "studio.queued", { name })}
          </span>
        </span>
        <span className={styles.detail}>
          {t("studio.progressDetail", { template, language })}
          {withoutGuide > 0 && ` ${t("studio.withoutGuide", { count: withoutGuide })}`}
        </span>
        <span
          className={styles.progress}
          role="progressbar"
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={Math.round((output.progress ?? 0) * 100)}
        >
          <span className={styles.value} style={{ width: `${Math.round((output.progress ?? 0) * 100)}%` }} />
        </span>
        <span className={styles.actions}>
          <Button variant="ghost" onClick={onDelete}>
            {t("studio.cancel")}
          </Button>
        </span>
      </div>
    );
  }

  if (output.status === "failed") {
    const reason = t(`studio.error.${output.errorKind ?? "internal"}`, { defaultValue: output.errorMessage ?? "" });
    return (
      <div className={styles.failed} role="alert">
        <span className={styles.row}>
          <Icon name="alert" size={18} />
          <span className={styles.failedTitle}>{t("studio.failed", { name })}</span>
        </span>
        {reason && <span className={styles.detail}>{reason}</span>}
        <span className={styles.actions}>
          <Button variant="ghost" onClick={onDelete}>
            {t("studio.delete")}
          </Button>
          <Button icon="refresh" onClick={onRetry}>
            {t("studio.retry")}
          </Button>
        </span>
      </div>
    );
  }

  return (
    <button type="button" className={notesStyles.card} aria-label={t("studio.open", { title: output.title })} onClick={onOpen}>
      <span className={notesStyles.kind}>
        <Icon name={studioIcon[output.type]} size={16} />
        {studioKindLabel(t, output)}
      </span>
      <span className={notesStyles.title}>{output.title}</span>
      {output.excerpt && <span className={notesStyles.excerpt}>{output.excerpt}</span>}
    </button>
  );
}
