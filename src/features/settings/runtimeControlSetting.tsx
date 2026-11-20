// Settings > General: switch kendali otomatis LM Studio (Milestone 6A). Switch nonaktif jika LM Studio
// tidak ada di komputer ini atau runtime berada di komputer lain, disertai penjelasannya.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Icon } from "../../components/icon";
import { Toggle } from "../../components/toggle";
import { tauriApi, type runtimeControl } from "../../lib/tauriApi";
import styles from "./runtimeControlSetting.module.css";

export function RuntimeControlSetting() {
  const { t } = useTranslation();
  const [control, setControl] = useState<runtimeControl | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    tauriApi
      .getRuntimeControl()
      .then(setControl)
      .catch((reason) => setError(String(reason)));
  }, []);

  const change = async (enabled: boolean) => {
    setSaving(true);
    setError(null);
    try {
      setControl(await tauriApi.setRuntimeAutoManage(enabled));
    } catch (reason) {
      setError(String(reason));
    } finally {
      setSaving(false);
    }
  };

  if (!control) {
    return error ? (
      <p className={styles.error} role="alert">
        {error}
      </p>
    ) : null;
  }
  const available = control.availability === "available";

  return (
    <div className={styles.row}>
      <div className={styles.text}>
        <p id="autoManageTitle" className={styles.title}>
          {t("settings.autoManage.title")}
        </p>
        <p id="autoManageDetail" className={styles.detail}>
          {t("settings.autoManage.detail")}
        </p>
        {!available && (
          <p className={styles.note}>
            <Icon name="info" size={16} />
            {t(`settings.autoManage.${control.availability}`)}
          </p>
        )}
        {error && (
          <p className={styles.error} role="alert">
            {error}
          </p>
        )}
      </div>
      <Toggle
        checked={available && control.enabled}
        disabled={!available || saving}
        labelledBy="autoManageTitle"
        describedBy="autoManageDetail"
        onChange={(enabled) => void change(enabled)}
      />
    </div>
  );
}
