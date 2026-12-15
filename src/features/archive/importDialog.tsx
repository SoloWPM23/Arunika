// Modal import .arunika: validasi file, pilihan Replace atau Import as copy jika notebook sudah ada, lalu progres.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../../components/button";
import { Modal } from "../../components/modal";
import { tauriApi, type archiveInfo, type archiveProgress, type importMode } from "../../lib/tauriApi";
import { ProgressRow } from "../../components/progressRow";
import { archiveErrorKey, archivePercent } from "./useArchiveTasks";
import styles from "./archive.module.css";

type importDialogProps = {
  path: string;
  tasks: Record<string, archiveProgress>;
  onClose: () => void;
  onOpenNotebook: (notebookId: string) => void;
};

// Tahap dialog import.
type stage = { step: "checking" } | { step: "conflict"; info: archiveInfo } | { step: "importing"; title: string; taskId?: string } | { step: "invalid"; kind: string };

// Modal import untuk satu file yang sudah dipilih.
export function ImportDialog({ path, tasks, onClose, onOpenNotebook }: importDialogProps) {
  const { t } = useTranslation();
  const [stage, setStage] = useState<stage>({ step: "checking" });
  const task = stage.step === "importing" && stage.taskId ? tasks[stage.taskId] : undefined;

  // Memulai import di latar.
  const start = async (mode: importMode, title: string) => {
    setStage({ step: "importing", title });
    try {
      const taskId = await tauriApi.importNotebook(path, mode);
      setStage({ step: "importing", title, taskId });
    } catch (reason) {
      setStage({ step: "invalid", kind: String(reason) });
    }
  };

  useEffect(() => {
    let active = true;
    tauriApi
      .inspectArchive(path)
      .then((info) => {
        if (!active) return;
        if (info.exists) setStage({ step: "conflict", info });
        else void start("new", info.notebookTitle);
      })
      .catch((reason) => active && setStage({ step: "invalid", kind: String(reason) }));
    return () => {
      active = false;
    };
  }, [path]);

  const fileName = path.split(/[\\/]/).pop() ?? path;
  const done = task?.status === "done" && task.notebookId;
  const failed = stage.step === "invalid" || task?.status === "failed";

  const actions =
    stage.step === "conflict" ? (
      <>
        <Button variant="ghost" onClick={onClose}>
          {t("common.cancel")}
        </Button>
        <Button onClick={() => void start("copy", stage.info.notebookTitle)}>{t("archive.importAsCopy")}</Button>
        <Button variant="danger" onClick={() => void start("replace", stage.info.notebookTitle)}>
          {t("archive.replace")}
        </Button>
      </>
    ) : (
      <>
        <Button variant="ghost" onClick={onClose}>
          {t("common.close")}
        </Button>
        {done && (
          <Button variant="primary" icon="forward" onClick={() => onOpenNotebook(task.notebookId!)}>
            {t("archive.openNotebook")}
          </Button>
        )}
      </>
    );

  return (
    <Modal title={t("archive.importTitle")} onClose={onClose} actions={actions}>
      {stage.step === "checking" && <p>{t("archive.checking", { file: fileName })}</p>}
      {stage.step === "conflict" && (
        <>
          <p>{t("archive.conflictBody", { title: stage.info.notebookTitle })}</p>
          <p className={styles.warning}>{t("archive.replaceWarning")}</p>
        </>
      )}
      {stage.step === "importing" && (
        <>
          <p>{t("archive.importingBody", { title: stage.title })}</p>
          {task && task.status !== "failed" && <ProgressRow label={t("archive.importing")} percent={archivePercent(task)} />}
          {done && <p className={styles.result}>{t("archive.imported", { title: stage.title })}</p>}
        </>
      )}
      {failed && (
        <p className={styles.error} role="alert">
          {t(archiveErrorKey(stage.step === "invalid" ? stage.kind : task?.errorKind))}
        </p>
      )}
    </Modal>
  );
}
