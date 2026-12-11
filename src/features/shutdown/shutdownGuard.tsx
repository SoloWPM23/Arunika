// Overlay penutupan aplikasi yang menampilkan langkah yang berjalan dan memblokir input ke aplikasi.
import { useEffect, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import logoUrl from "../../assets/arunikaLogo.svg";
import { tauriApi, type shutdownStep } from "../../lib/tauriApi";
import styles from "./shutdownGuard.module.css";

// Membungkus aplikasi dan menampilkan overlay begitu penutupan dimulai.
export function ShutdownGuard({ children }: { children: ReactNode }) {
  const { t } = useTranslation();
  const [step, setStep] = useState<shutdownStep | null>(null);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let active = true;
    void tauriApi.onShutdownProgress(setStep).then((stop) => (active ? (unlisten = stop) : stop()));
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  return (
    <>
      <div className={styles.app} inert={step !== null}>
        {children}
      </div>
      {step !== null && (
        <div className={styles.scrim}>
          <div className={styles.card} role="status" aria-live="polite" aria-busy="true">
            <img src={logoUrl} alt="" className={styles.logo} />
            <p className={styles.title}>{t("shutdown.title")}</p>
            <p className={styles.step}>{t(`shutdown.step.${step}`)}</p>
          </div>
        </div>
      )}
    </>
  );
}
