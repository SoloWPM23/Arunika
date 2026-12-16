// Bagian Storage & privacy: lokasi dan ukuran folder data, buka folder, dan pindah folder data.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../../components/button";
import { Modal } from "../../components/modal";
import { ProgressRow } from "../../components/progressRow";
import { formatBytes } from "../../lib/format";
import { tauriApi, type appStatus } from "../../lib/tauriApi";
import styles from "./settingsScreen.module.css";

// Jenis error pindah folder yang punya teks sendiri.
const moveErrors = ["sameFolder", "insideDataFolder", "notEmpty", "notEnoughSpace", "notAFolder", "busy", "copyFailed"];

// Tahap modal pindah folder data.
type moveStage =
  | { step: "confirm"; target: string; oneDrive: boolean; error?: string }
  | { step: "moving"; target: string; phase: string; progress: number }
  | { step: "done"; oldDir: string };

type storageSettingsProps = { status: appStatus; onStatusChange: (status: appStatus) => void };

// Baris lokasi dan ukuran folder data beserta alur pindah folder.
export function StorageSettings({ status, onStatusChange }: storageSettingsProps) {
  const { t, i18n } = useTranslation();
  const [dataBytes, setDataBytes] = useState<number | null>(null);
  const [stage, setStage] = useState<moveStage | null>(null);

  useEffect(() => {
    void tauriApi.getLibraryStats().then((stats) => setDataBytes(stats.dataBytes)).catch(() => {});
  }, [status.dataDir]);

  // Memilih folder tujuan lalu membuka konfirmasi beserta peringatan OneDrive.
  const chooseTarget = async () => {
    const target = await tauriApi.pickDataDir().catch(() => null);
    if (target) setStage({ step: "confirm", target, oneDrive: await tauriApi.checkOneDrive(target).catch(() => false) });
  };

  // Menjalankan pindah folder dengan progres dari event dataMoveProgress.
  const move = async (target: string, oneDrive: boolean) => {
    const oldDir = status.dataDir ?? "";
    setStage({ step: "moving", target, phase: "pausing", progress: 0 });
    const stop = await tauriApi.onDataMoveProgress(({ step, progress }) => setStage({ step: "moving", target, phase: step, progress }));
    try {
      onStatusChange(await tauriApi.moveDataDir(target));
      setStage({ step: "done", oldDir });
    } catch (reason) {
      const kind = String(reason);
      setStage({ step: "confirm", target, oneDrive, error: t(`settings.storage.errors.${moveErrors.includes(kind) ? kind : "generic"}`) });
    } finally {
      stop();
    }
  };

  const percent = stage?.step === "moving" ? Math.round(stage.progress * 100) : 0;

  return (
    <div className={styles.rows}>
      <div className={styles.row}>
        <div>
          <p className={styles.rowTitle}>{t("settings.storage.location")}</p>
          <p className={styles.rowDetail}>{status.dataDir}</p>
        </div>
        <div className={styles.rowActions}>
          <Button icon="folder" onClick={() => status.dataDir && void tauriApi.openFolder(status.dataDir)}>
            {t("settings.storage.open")}
          </Button>
          <Button onClick={() => void chooseTarget()}>{t("settings.storage.move")}</Button>
        </div>
      </div>
      <div className={styles.row}>
        <p className={styles.rowTitle}>{t("settings.storage.size")}</p>
        <p className={styles.rowValue}>{dataBytes === null ? "" : formatBytes(dataBytes, i18n.language)}</p>
      </div>
      <p className={styles.note}>{t("settings.storage.privacy")}</p>
      <p className={styles.note}>{t("settings.storage.encryption")}</p>

      {stage && (
        <Modal
          title={t("settings.storage.moveTitle")}
          onClose={() => stage.step !== "moving" && setStage(null)}
          actions={
            stage.step === "confirm" ? (
              <>
                <Button variant="ghost" onClick={() => setStage(null)}>
                  {t("common.cancel")}
                </Button>
                <Button variant="primary" onClick={() => void move(stage.target, stage.oneDrive)}>
                  {t("settings.storage.moveConfirm")}
                </Button>
              </>
            ) : stage.step === "done" ? (
              <>
                <Button icon="folder" onClick={() => void tauriApi.openFolder(stage.oldDir)}>
                  {t("settings.storage.openOld")}
                </Button>
                <Button variant="primary" onClick={() => setStage(null)}>
                  {t("common.close")}
                </Button>
              </>
            ) : null
          }
        >
          {stage.step === "confirm" && (
            <>
              <p className={styles.pathText}>{t("settings.storage.moveBody", { target: stage.target })}</p>
              {stage.oneDrive && <p className={styles.warning}>{t("onboarding.oneDriveWarning")}</p>}
              {stage.error && (
                <p className={styles.error} role="alert">
                  {stage.error}
                </p>
              )}
            </>
          )}
          {stage.step === "moving" && (
            <ProgressRow label={t(`settings.storage.phase.${stage.phase}`)} percent={percent} />
          )}
          {stage.step === "done" && <p className={styles.pathText}>{t("settings.storage.moved", { path: status.dataDir, old: stage.oldDir })}</p>}
        </Modal>
      )}
    </div>
  );
}
