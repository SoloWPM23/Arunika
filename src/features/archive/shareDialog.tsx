// Modal Share & export: export notebook ke file .arunika dengan opsi indeks pencarian dan progres di latar.
import { useEffect, useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../../components/button";
import { Icon } from "../../components/icon";
import { LockedFeature } from "../../components/lockedFeature";
import { Modal } from "../../components/modal";
import { Toggle } from "../../components/toggle";
import { formatBytes } from "../../lib/format";
import { tauriApi, type archiveProgress, type exportEstimate, type notebookSummary } from "../../lib/tauriApi";
import { ProgressRow } from "../../components/progressRow";
import { archiveErrorKey, archivePercent } from "./useArchiveTasks";
import styles from "./archive.module.css";

type shareDialogProps = {
  notebook: notebookSummary;
  tasks: Record<string, archiveProgress>;
  onClose: () => void;
};

// Modal export notebook; progres export yang dimulai dari modal ini tampil di bawah opsi.
export function ShareDialog({ notebook, tasks, onClose }: shareDialogProps) {
  const { t, i18n } = useTranslation();
  const ids = useId();
  const [estimate, setEstimate] = useState<exportEstimate | null>(null);
  const [notebookFile, setNotebookFile] = useState(true);
  const [includeIndex, setIncludeIndex] = useState(false);
  const [taskId, setTaskId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const task = taskId ? tasks[taskId] : undefined;
  const running = !!taskId && task?.status !== "done" && task?.status !== "failed";

  useEffect(() => {
    void tauriApi.getExportEstimate(notebook.id).then(setEstimate).catch(() => {});
  }, [notebook.id]);

  // Meminta lokasi simpan lalu memulai export di latar.
  const startExport = async () => {
    setError(null);
    try {
      const started = await tauriApi.exportNotebook(notebook.id, includeIndex);
      if (started) setTaskId(started);
    } catch (reason) {
      setError(t(archiveErrorKey(String(reason))));
    }
  };

  // Memformat ukuran byte sesuai bahasa UI.
  const size = (bytes: number) => formatBytes(bytes, i18n.language).replace(" ", "\u00a0");
  const fileSize = estimate && size(estimate.baseBytes + (includeIndex ? estimate.indexBytes : 0));

  return (
    <Modal
      title={t("archive.shareTitle")}
      onClose={onClose}
      medium
      actions={
        <>
          <Button variant="ghost" onClick={onClose}>
            {running || task ? t("common.close") : t("common.cancel")}
          </Button>
          <Button variant="primary" icon="download" onClick={() => void startExport()} disabled={!notebookFile || running}>
            {t("archive.export")}
          </Button>
        </>
      }
    >
      <div className={styles.options}>
        <label className={styles.option}>
          <Icon name="book" size={18} />
          <span className={styles.optionText}>
            <span className={styles.optionTitle}>{t("archive.notebookFile")}</span>
            <span className={styles.optionDetail}>
              {fileSize ? t("archive.notebookFileDetail", { size: fileSize }) : t("archive.notebookFileDetailNoSize")}
            </span>
          </span>
          <input
            type="checkbox"
            className={styles.checkbox}
            checked={notebookFile}
            disabled={running}
            onChange={(event) => setNotebookFile(event.target.checked)}
          />
        </label>
        <LockedFeature className={styles.lockedOption}>
          <span className={styles.option}>
            <Icon name="fileText" size={18} />
            <span className={styles.optionText}>
              <span className={styles.optionTitle}>{t("archive.notesMarkdown")}</span>
              <span className={styles.optionDetail}>{t("archive.notesMarkdownDetail")}</span>
            </span>
            <input type="checkbox" className={styles.checkbox} checked={false} readOnly tabIndex={-1} aria-label={t("archive.notesMarkdown")} />
          </span>
        </LockedFeature>
        <div className={styles.option}>
          <Icon name="shield" size={18} />
          <span className={styles.optionText}>
            <span className={styles.optionTitle} id={`${ids}index`}>
              {t("archive.searchIndex")}
            </span>
            <span className={styles.optionDetail} id={`${ids}indexDetail`}>
              {estimate
                ? t("archive.searchIndexDetail", { size: size(estimate.indexBytes) })
                : t("archive.searchIndexDetailNoSize")}
            </span>
          </span>
          <Toggle
            checked={includeIndex}
            onChange={setIncludeIndex}
            disabled={running || !notebookFile || estimate?.indexBytes === 0}
            labelledBy={`${ids}index`}
            describedBy={`${ids}indexDetail`}
          />
        </div>
      </div>
      <LockedFeature className={styles.networkLocked}>
        <span className={styles.network}>
          <Icon name="globe" size={18} />
          <span className={styles.optionText}>
            <span className={styles.optionTitle} id={`${ids}network`}>
              {t("archive.localNetwork")}
            </span>
            <span className={styles.optionDetail}>{t("archive.localNetworkDetail")}</span>
          </span>
          <Toggle checked={false} onChange={() => {}} labelledBy={`${ids}network`} />
        </span>
      </LockedFeature>
      <p className={styles.result}>{t("archive.unencrypted")}</p>
      {task && <ProgressRow label={t("archive.exporting")} percent={archivePercent(task)} />}
      {task?.status === "done" && <p className={styles.result}>{t("archive.exported", { path: task.path })}</p>}
      {(error || task?.status === "failed") && (
        <p className={styles.error} role="alert">
          {error ?? t(archiveErrorKey(task?.errorKind))}
        </p>
      )}
    </Modal>
  );
}
