// Dialog Customize output Studio: format Report atau jumlah dan kesulitan, bahasa, dan fokus atau deskripsi laporan kustom.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../../components/button";
import { Icon } from "../../components/icon";
import { LockedFeature } from "../../components/lockedFeature";
import { Modal } from "../../components/modal";
import { SelectMenu } from "../../components/selectMenu";
import { tauriApi, type difficulty, type itemCount, type reportTemplate, type studioOptions, type studioType, type uiLanguage } from "../../lib/tauriApi";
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
// Tingkat jumlah item Flashcards dan Quiz.
const counts: itemCount[] = ["fewer", "standard", "more"];
// Tingkat kesulitan Flashcards dan Quiz.
const difficulties: difficulty[] = ["easy", "medium", "hard"];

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
  const practice = kind === "flashcards" || kind === "quiz";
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
          {kind === "report" && (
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
          )}
          {practice && (
            <div className={styles.pair}>
              <div className={formStyles.group}>
                <span className={formStyles.label} id="studioCount">
                  {t(`studio.count.${kind}`)}
                </span>
                <div role="radiogroup" aria-labelledby="studioCount" className={formStyles.segmented}>
                  {counts.map((count) => (
                    <button
                      key={count}
                      type="button"
                      role="radio"
                      aria-checked={(options.count ?? "standard") === count}
                      className={(options.count ?? "standard") === count ? formStyles.segmentActive : formStyles.segment}
                      onClick={() => setOptions({ ...options, count })}
                    >
                      {t(`studio.countOption.${count}`)}
                    </button>
                  ))}
                </div>
              </div>
              <div className={formStyles.group}>
                <span className={formStyles.label} id="studioDifficulty">
                  {t("studio.difficulty")}
                </span>
                <div role="radiogroup" aria-labelledby="studioDifficulty" className={formStyles.segmented}>
                  {difficulties.map((level) => (
                    <button
                      key={level}
                      type="button"
                      role="radio"
                      aria-checked={(options.difficulty ?? "medium") === level}
                      className={(options.difficulty ?? "medium") === level ? formStyles.segmentActive : formStyles.segment}
                      onClick={() => setOptions({ ...options, difficulty: level })}
                    >
                      {t(`studio.difficultyOption.${level}`)}
                    </button>
                  ))}
                </div>
              </div>
            </div>
          )}

          <div className={formStyles.group}>
            <span className={formStyles.label}>{t("studio.language")}</span>
            <SelectMenu
              label={t("studio.language")}
              icon="languages"
              options={languages.map((option) => ({ value: option.value, label: t(`studio.language${option.key}`) }))}
              value={options.language}
              onChange={(language) => setOptions({ ...options, language })}
            />
          </div>

          <label className={formStyles.custom}>
            <span className={formStyles.label}>{custom ? t("studio.customLabel") : t(kind === "report" ? "studio.focusLabel" : "studio.focusLabelPractice")}</span>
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
