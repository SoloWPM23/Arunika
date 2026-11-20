// Dialog Add sources (layar 04, SRC-01 sampai SRC-05, SRC-16). Tab Discover in my library terkunci.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../../components/button";
import { LockedFeature } from "../../components/lockedFeature";
import { Modal } from "../../components/modal";
import { formatBytes } from "../../lib/format";
import { tauriApi, type sourceCapacity } from "../../lib/tauriApi";
import {
  SourcePicker,
  draftIsEmpty,
  emptyDraft,
  remainingDraft,
  resultMessage,
  submitDraft,
  type sourceDraft,
} from "./sourcePicker";
import styles from "./addSourcesDialog.module.css";

type addSourcesDialogProps = { notebookId: string; onClose: () => void };

export function AddSourcesDialog({ notebookId, onClose }: addSourcesDialogProps) {
  const { t, i18n } = useTranslation();
  const [draft, setDraft] = useState<sourceDraft>(emptyDraft);
  const [capacity, setCapacity] = useState<sourceCapacity | null>(null);
  const [busy, setBusy] = useState(false);
  const [problems, setProblems] = useState<string[]>([]);

  useEffect(() => {
    tauriApi.getSourceCapacity(notebookId).then(setCapacity).catch(() => setCapacity(null));
  }, [notebookId]);

  const add = async () => {
    setBusy(true);
    setProblems([]);
    try {
      const results = await submitDraft(notebookId, draft, t("addSources.pasteTitlePlaceholder"));
      const failed = [...results.files, ...(results.paste ? [results.paste] : [])].filter(
        (result) => result.status !== "added",
      );
      if (failed.length === 0) {
        onClose();
        return;
      }
      // Yang berhasil keluar dari antrian; yang gagal tetap ada beserta penjelasannya.
      setProblems(failed.map((result) => resultMessage(t, result)));
      setDraft(remainingDraft(draft, results));
      setCapacity(await tauriApi.getSourceCapacity(notebookId));
    } catch (reason) {
      setProblems([String(reason)]);
    } finally {
      setBusy(false);
    }
  };

  const used = capacity ? Math.min(1, capacity.count / capacity.max) : 0;
  const capacityText = capacity
    ? capacity.freeDiskBytes === null
      ? t("addSources.capacityNoDisk", { count: capacity.count, max: capacity.max })
      : t("addSources.capacity", {
          count: capacity.count,
          max: capacity.max,
          free: formatBytes(capacity.freeDiskBytes, i18n.language),
        })
    : "";

  return (
    <Modal
      wide
      title={t("addSources.title")}
      onClose={onClose}
      actions={
        <>
          <div className={styles.capacity}>
            <span>{capacityText}</span>
            <span className={styles.meter} aria-hidden="true">
              <span className={styles.meterValue} style={{ width: `${used * 100}%` }} />
            </span>
          </div>
          <Button variant="ghost" onClick={onClose} disabled={busy}>
            {t("common.cancel")}
          </Button>
          <Button variant="primary" icon="plus" onClick={add} disabled={busy || draftIsEmpty(draft)}>
            {t("addSources.add")}
          </Button>
        </>
      }
    >
      <div className={styles.tabs} role="tablist">
        <span role="tab" aria-selected="true" className={styles.tabActive}>
          {t("addSources.tabUpload")}
        </span>
        <LockedFeature>
          <span className={styles.tab}>{t("addSources.tabDiscover")}</span>
        </LockedFeature>
      </div>
      <SourcePicker draft={draft} onChange={setDraft} disabled={busy} />
      {problems.length > 0 && (
        <ul className={styles.problems} role="alert">
          {problems.map((problem) => (
            <li key={problem}>{problem}</li>
          ))}
        </ul>
      )}
    </Modal>
  );
}
