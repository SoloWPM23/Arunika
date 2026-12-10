// Dialog Customize output Studio: format Report, bahasa, dan fokus atau deskripsi laporan kustom.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../../components/button";
import { Icon } from "../../components/icon";
import { LockedFeature } from "../../components/lockedFeature";
import { Modal } from "../../components/modal";
import { tauriApi, type reportTemplate, type studioOptions, type studioType, type uiLanguage } from "../../lib/tauriApi";
import formStyles from "../chat/configureChatDialog.module.css";
import styles from "./customizeDialog.module.css";

// Template Report yang bisa dipilih.
const templates: reportTemplate[] = ["briefingDoc", "studyGuide", "custom"];
// Template Report yang tampil terkunci.
const lockedTemplates = ["blogPost", "faq", "timeline"];
// Nama grup radio template Report.
const templateGroup = "reportTemplate";
// Pilihan bahasa output.
const languages: { value: uiLanguage; key: string }[] = [
  { value: "en", key: "En" },
  { value: "id", key: "Id" },
];

type customizeDialogProps = {
  notebookId: string;
  kind: studioType;
  initialTemplate?: reportTemplate;
  withoutGuide: number;
  onClose: () => void;
  onGenerated: () => void;
};

// Dialog Customize yang memuat pilihan terakhir lalu membuat output.
export function CustomizeDialog({ notebookId, kind, initialTemplate, withoutGuide, onClose, onGenerated }: customizeDialogProps) {
  const { t } = useTranslation();
  const [options, setOptions] = useState<studioOptions | null>(null);
  const [generating, setGenerating] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    tauriApi
      .getStudioOptions(notebookId, kind)
      .then((saved) => setOptions(initialTemplate ? { ...saved, template: initialTemplate } : saved))
      .catch((reason) => setError(String(reason)));
  }, [notebookId, kind, initialTemplate]);

  const custom = options?.template === "custom";
  const missingDescription = custom && !options?.customPrompt.trim();

  // Membuat output dengan pilihan saat ini lalu menutup dialog.
  const generate = async () => {
    if (!options) return;
    setGenerating(true);
    setError(null);
    try {
      await tauriApi.generateStudio(notebookId, kind, options);
      onGenerated();
    } catch (reason) {
      setError(String(reason));
      setGenerating(false);
    }
  };

  return (
    <Modal
      medium
      title={t("studio.customize", { name: t(`studio.typeName.${kind}`) })}
      onClose={onClose}
      actions={
        <>
          <Button variant="ghost" onClick={onClose}>
            {t("common.cancel")}
          </Button>
          <Button variant="primary" onClick={() => void generate()} disabled={!options || generating || missingDescription}>
            {t("studio.generate")}
          </Button>
        </>
      }
    >
      {options && (
        <div className={formStyles.form}>
          <fieldset className={formStyles.group}>
            <legend className={formStyles.label}>{t("studio.format")}</legend>
            <div className={styles.formats}>
              {templates.map((template) => (
                <label key={template} className={options.template === template ? styles.formatActive : styles.format}>
                  <input
                    type="radio"
                    name={templateGroup}
                    className={styles.hiddenRadio}
                    checked={options.template === template}
                    onChange={() => setOptions({ ...options, template })}
                  />
                  <span className={formStyles.cardTitle}>{t(`studio.template.${template}`)}</span>
                  <span className={formStyles.cardDetail}>{t(`studio.templateDetail.${template}`)}</span>
                </label>
              ))}
              {lockedTemplates.map((template) => (
                <LockedFeature key={template}>
                  <span className={styles.formatLocked}>
                    <span className={formStyles.cardTitle}>{t(`studio.template.${template}`)}</span>
                    <Icon name="lock" size={16} />
                  </span>
                </LockedFeature>
              ))}
            </div>
          </fieldset>

          <label className={formStyles.group}>
            <span className={formStyles.label}>{t("studio.language")}</span>
            <span className={formStyles.select}>
              <Icon name="languages" size={18} />
              <select value={options.language} onChange={(event) => setOptions({ ...options, language: event.target.value as uiLanguage })}>
                {languages.map((option) => (
                  <option key={option.value} value={option.value}>
                    {t(`studio.language${option.key}`)}
                  </option>
                ))}
              </select>
              <Icon name="chevronDown" size={18} />
            </span>
          </label>

          <label className={formStyles.custom}>
            <span className={formStyles.label}>{custom ? t("studio.customLabel") : t("studio.focusLabel")}</span>
            <textarea
              rows={3}
              maxLength={custom ? 2000 : 500}
              value={custom ? options.customPrompt : options.focus}
              placeholder={custom ? t("studio.customPlaceholder") : t("studio.focusPlaceholder")}
              onChange={(event) =>
                setOptions(custom ? { ...options, customPrompt: event.target.value } : { ...options, focus: event.target.value })
              }
            />
          </label>
          {withoutGuide > 0 && <p className={formStyles.help}>{t("studio.withoutGuide", { count: withoutGuide })}</p>}
        </div>
      )}
      {error && (
        <p className={formStyles.error} role="alert">
          {error}
        </p>
      )}
    </Modal>
  );
}
