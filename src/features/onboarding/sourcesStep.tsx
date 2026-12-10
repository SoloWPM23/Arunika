// Langkah onboarding ketiga: sumber pertama masuk ke notebook pertama, boleh dilewati.
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../../components/button";
import { tauriApi, type notebookSummary } from "../../lib/tauriApi";
import {
  SourcePicker,
  draftIsEmpty,
  emptyDraft,
  resultMessage,
  submitDraft,
  type sourceDraft,
} from "../sources/sourcePicker";
import styles from "./onboardingScreen.module.css";

type sourcesStepProps = { onBack: () => void; onFinished: (notebook: notebookSummary | null) => void };

// Langkah penambahan sumber pertama.
export function SourcesStep({ onBack, onFinished }: sourcesStepProps) {
  const { t } = useTranslation();
  const [draft, setDraft] = useState<sourceDraft>(emptyDraft);
  const [busy, setBusy] = useState(false);
  const [problems, setProblems] = useState<string[]>([]);
  const [created, setCreated] = useState<notebookSummary | null>(null);

  // Menandai onboarding selesai lalu membuka notebook atau Home.
  const finish = async (notebook: notebookSummary | null) => {
    setBusy(true);
    try {
      await tauriApi.completeOnboarding();
      onFinished(notebook);
    } catch (reason) {
      setProblems([String(reason)]);
      setBusy(false);
    }
  };

  // Membuat notebook pertama dan menambahkan sumbernya, lalu menampilkan sumber yang gagal.
  const create = async () => {
    setBusy(true);
    setProblems([]);
    try {
      const notebook = await tauriApi.createNotebook(t("onboarding.firstNotebook"));
      const results = await submitDraft(notebook.id, draft, t("addSources.pasteTitlePlaceholder"));
      const failed = [...results.files, ...(results.paste ? [results.paste] : [])].filter(
        (result) => result.status !== "added",
      );
      if (failed.length === 0) {
        await finish(notebook);
        return;
      }
      setCreated(notebook);
      setProblems(failed.map((result) => resultMessage(t, result)));
      setBusy(false);
    } catch (reason) {
      setProblems([String(reason)]);
      setBusy(false);
    }
  };

  return (
    <>
      <div className={styles.heading}>
        <h2 className={styles.title}>{t("onboarding.sourcesTitle")}</h2>
        <p className={styles.description}>{t("onboarding.sourcesDescription")}</p>
      </div>
      {!created && <SourcePicker draft={draft} onChange={setDraft} disabled={busy} />}
      {problems.length > 0 && (
        <ul className={styles.problems} role="alert">
          {problems.map((problem) => (
            <li key={problem}>{problem}</li>
          ))}
        </ul>
      )}
      <div className={styles.footer}>
        {!created && (
          <Button variant="ghost" icon="chevronLeft" onClick={onBack} disabled={busy}>
            {t("common.back")}
          </Button>
        )}
        <span className={styles.footerSpacer} />
        {created ? (
          <Button variant="primary" onClick={() => void finish(created)} disabled={busy}>
            {t("common.continue")}
          </Button>
        ) : (
          <>
            <Button onClick={() => void finish(null)} disabled={busy}>
              {t("onboarding.skip")}
            </Button>
            <Button variant="primary" onClick={create} disabled={busy || draftIsEmpty(draft)}>
              {t("onboarding.finish")}
            </Button>
          </>
        )}
      </div>
    </>
  );
}
