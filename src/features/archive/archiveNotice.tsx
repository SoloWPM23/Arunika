// Pemberitahuan kecil di pojok kanan bawah saat export atau import selesai atau gagal.
import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { Button, IconButton } from "../../components/button";
import { Icon } from "../../components/icon";
import type { archiveProgress } from "../../lib/tauriApi";
import { archiveErrorKey } from "./useArchiveTasks";
import styles from "./archive.module.css";

// Lama pemberitahuan tampil sebelum hilang sendiri.
const noticeMs = 10_000;

type archiveNoticeProps = {
  notice: archiveProgress;
  onDismiss: () => void;
  onOpenNotebook: (notebookId: string) => void;
};

// Pemberitahuan hasil export atau import dengan tombol Buka untuk notebook hasil import.
export function ArchiveNotice({ notice, onDismiss, onOpenNotebook }: archiveNoticeProps) {
  const { t } = useTranslation();
  useEffect(() => {
    const timer = window.setTimeout(onDismiss, noticeMs);
    return () => window.clearTimeout(timer);
  }, [notice, onDismiss]);

  const failed = notice.status === "failed";
  const message = failed
    ? `${t(notice.operation === "export" ? "archive.exportFailed" : "archive.importFailed")} ${t(archiveErrorKey(notice.errorKind))}`
    : notice.operation === "export"
      ? t("archive.exported", { path: notice.path })
      : t("archive.importedNotice");

  return (
    <div className={styles.notice} role={failed ? "alert" : "status"}>
      <span className={failed ? styles.noticeIconFailed : styles.noticeIcon}>
        <Icon name={failed ? "alert" : "check"} size={18} />
      </span>
      <span className={styles.noticeText}>{message}</span>
      {!failed && notice.operation === "import" && notice.notebookId && (
        <Button variant="ghost" onClick={() => onOpenNotebook(notice.notebookId!)}>
          {t("archive.openNotebook")}
        </Button>
      )}
      <IconButton small icon="x" label={t("common.close")} onClick={onDismiss} />
    </div>
  );
}
