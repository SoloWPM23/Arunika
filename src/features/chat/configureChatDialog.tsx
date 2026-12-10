// Dialog Configure chat: gaya, panjang jawaban, dan bahasa output per notebook.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../../components/button";
import { Icon } from "../../components/icon";
import { Modal } from "../../components/modal";
import { tauriApi, type chatConfig, type chatStyle, type responseLength, type uiLanguage } from "../../lib/tauriApi";
import styles from "./configureChatDialog.module.css";

// Pilihan gaya jawaban.
const styleOptions: { value: chatStyle; key: string }[] = [
  { value: "default", key: "Default" },
  { value: "learningGuide", key: "LearningGuide" },
  { value: "custom", key: "Custom" },
];
// Pilihan panjang jawaban.
const lengths: { value: responseLength; key: string }[] = [
  { value: "shorter", key: "Shorter" },
  { value: "default", key: "Default" },
  { value: "longer", key: "Longer" },
];
// Nama grup radio gaya jawaban.
const styleGroup = "chatStyle";
// Pilihan bahasa output.
const languages: { value: uiLanguage; key: string }[] = [
  { value: "en", key: "En" },
  { value: "id", key: "Id" },
];

type configureChatDialogProps = { notebookId: string; onClose: () => void };

// Dialog konfigurasi chat notebook.
export function ConfigureChatDialog({ notebookId, onClose }: configureChatDialogProps) {
  const { t } = useTranslation();
  const [config, setConfig] = useState<chatConfig | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    tauriApi
      .getChatConfig(notebookId)
      .then(setConfig)
      .catch((reason) => setError(String(reason)));
  }, [notebookId]);

  const customMissing = config?.style === "custom" && !config.customPrompt?.trim();

  // Menyimpan konfigurasi lalu menutup dialog.
  const save = async () => {
    if (!config) return;
    setSaving(true);
    setError(null);
    try {
      await tauriApi.saveChatConfig(notebookId, config);
      onClose();
    } catch (reason) {
      setError(String(reason));
      setSaving(false);
    }
  };

  return (
    <Modal
      medium
      title={t("configure.title")}
      onClose={onClose}
      actions={
        <>
          <Button variant="ghost" icon="x" onClick={onClose}>
            {t("common.cancel")}
          </Button>
          <Button variant="primary" icon="check" onClick={() => void save()} disabled={!config || saving || customMissing}>
            {t("common.save")}
          </Button>
        </>
      }
    >
      {config && (
        <div className={styles.form}>
          <fieldset className={styles.group}>
            <legend className={styles.label}>{t("configure.style")}</legend>
            {styleOptions.map((option) => (
              <label key={option.value} className={config.style === option.value ? styles.cardActive : styles.card}>
                <input
                  type="radio"
                  name={styleGroup}
                  className={styles.radio}
                  checked={config.style === option.value}
                  onChange={() => setConfig({ ...config, style: option.value })}
                />
                <span className={styles.cardText}>
                  <span className={styles.cardTitle}>{t(`configure.style${option.key}`)}</span>
                  <span className={styles.cardDetail}>{t(`configure.style${option.key}Detail`)}</span>
                </span>
              </label>
            ))}
            {config.style === "custom" && (
              <label className={styles.custom}>
                <span className={styles.label}>{t("configure.customLabel")}</span>
                <textarea
                  rows={3}
                  maxLength={2000}
                  value={config.customPrompt ?? ""}
                  placeholder={t("configure.customPlaceholder")}
                  onChange={(event) => setConfig({ ...config, customPrompt: event.target.value })}
                />
              </label>
            )}
          </fieldset>

          <div className={styles.group}>
            <span className={styles.label} id="responseLength">
              {t("configure.length")}
            </span>
            <div role="radiogroup" aria-labelledby="responseLength" className={styles.segmented}>
              {lengths.map((option) => (
                <button
                  key={option.value}
                  type="button"
                  role="radio"
                  aria-checked={config.responseLength === option.value}
                  className={config.responseLength === option.value ? styles.segmentActive : styles.segment}
                  onClick={() => setConfig({ ...config, responseLength: option.value })}
                >
                  {t(`configure.length${option.key}`)}
                </button>
              ))}
            </div>
          </div>

          <label className={styles.group}>
            <span className={styles.label}>{t("configure.language")}</span>
            <span className={styles.select}>
              <Icon name="languages" size={18} />
              <select
                value={config.outputLanguage}
                onChange={(event) => setConfig({ ...config, outputLanguage: event.target.value as uiLanguage })}
              >
                {languages.map((option) => (
                  <option key={option.value} value={option.value}>
                    {t(`configure.language${option.key}`)}
                  </option>
                ))}
              </select>
              <Icon name="chevronDown" size={18} />
            </span>
            <span className={styles.help}>{t("configure.languageHelp")}</span>
          </label>
        </div>
      )}
      {error && (
        <p className={styles.error} role="alert">
          {error}
        </p>
      )}
    </Modal>
  );
}
