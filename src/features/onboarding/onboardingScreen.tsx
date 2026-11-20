// Onboarding (layar 01): langkah 1 memilih folder penyimpanan (ONB-01 sampai ONB-03),
// langkah 2 menghubungkan model lokal (ONB-04 sampai ONB-08), langkah 3 menambah sumber pertama (ONB-09).
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import logoUrl from "../../assets/arunikaLogo.svg";
import { Button } from "../../components/button";
import { Icon } from "../../components/icon";
import { tauriApi, type appStatus, type notebookSummary } from "../../lib/tauriApi";
import { ModelStep } from "./modelStep";
import styles from "./onboardingScreen.module.css";
import { ReadingDeskIllustration } from "./readingDeskIllustration";
import { SourcesStep } from "./sourcesStep";

type onboardingProps = {
  status: appStatus;
  onConfigured: (status: appStatus) => void;
  /** Notebook pertama jika dibuat di langkah 3, atau null jika langkah 3 dilewati. */
  onFinished: (notebook: notebookSummary | null) => void;
};

function StorageStep({ status, onConfigured }: Omit<onboardingProps, "onFinished">) {
  const { t } = useTranslation();
  const [dataDir, setDataDir] = useState(status.dataDir ?? status.defaultDataDir ?? "");
  const [insideOneDrive, setInsideOneDrive] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(status.lastError);

  useEffect(() => {
    if (!dataDir) return;
    tauriApi.checkOneDrive(dataDir).then(setInsideOneDrive).catch(() => setInsideOneDrive(false));
  }, [dataDir]);

  const browse = async () => {
    const picked = await tauriApi.pickDataDir();
    if (picked) setDataDir(picked);
  };

  const confirm = async () => {
    setBusy(true);
    setError(null);
    try {
      onConfigured(await tauriApi.configureDataDir(dataDir));
    } catch (reason) {
      setError(String(reason));
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <div className={styles.heading}>
        <h2 className={styles.title}>{t("onboarding.storageTitle")}</h2>
        <p className={styles.description}>{t("onboarding.storageDescription")}</p>
      </div>
      <div className={styles.fields}>
        <label className={styles.fieldLabel} htmlFor="dataDir">
          {t("onboarding.storageLabel")}
        </label>
        <div className={styles.pathRow}>
          <input id="dataDir" className={styles.pathInput} value={dataDir} readOnly />
          <Button icon="folder" onClick={browse} disabled={busy}>
            {t("onboarding.browse")}
          </Button>
        </div>
      </div>
      {insideOneDrive && (
        <p className={styles.warning} role="alert">
          <Icon name="alert" size={18} />
          {t("onboarding.oneDriveWarning")}
        </p>
      )}
      {error && (
        <p className={styles.error} role="alert">
          {t("onboarding.storageError", { error })}
        </p>
      )}
      <div className={styles.footer}>
        <span className={styles.footerSpacer} />
        <Button variant="primary" onClick={confirm} disabled={busy || !dataDir}>
          {t("common.continue")}
        </Button>
      </div>
    </>
  );
}

export function OnboardingScreen({ status, onConfigured, onFinished }: onboardingProps) {
  const { t } = useTranslation();
  // Folder data yang sudah dikonfigurasi berarti langkah 1 selesai.
  const [step, setStep] = useState(status.configured ? 2 : 1);
  const steps = [t("onboarding.stepStorage"), t("onboarding.stepModel"), t("onboarding.stepSources")];

  const indicator = (number: number) =>
    number < step ? styles.indicatorDone : number === step ? styles.indicatorCurrent : styles.indicatorNext;

  return (
    <main className={styles.page}>
      <div className={styles.card}>
        <aside className={styles.intro}>
          <img src={logoUrl} alt="" className={styles.logo} />
          <h1 className={styles.headline}>{t("onboarding.headline")}</h1>
          <p className={styles.lead}>{t("onboarding.lead")}</p>
          <ReadingDeskIllustration className={styles.illustration} />
          <ol className={styles.steps}>
            {steps.map((label, index) => {
              const number = index + 1;
              return (
                <li
                  key={label}
                  className={number === step ? styles.stepActive : styles.step}
                  aria-current={number === step ? "step" : undefined}
                >
                  <span className={indicator(number)} aria-hidden="true">
                    {number < step && <Icon name="check" size={14} />}
                  </span>
                  {`${number}  ${label}`}
                </li>
              );
            })}
          </ol>
        </aside>
        <section className={styles.content}>
          <p className={styles.stepCount}>{t("onboarding.stepCount", { current: step, total: 3 })}</p>
          {step === 1 ? (
            <StorageStep
              status={status}
              onConfigured={(next) => {
                onConfigured(next);
                setStep(2);
              }}
            />
          ) : step === 2 ? (
            <ModelStep onBack={() => setStep(1)} onFinished={() => setStep(3)} />
          ) : (
            <SourcesStep onBack={() => setStep(2)} onFinished={onFinished} />
          )}
        </section>
      </div>
    </main>
  );
}
