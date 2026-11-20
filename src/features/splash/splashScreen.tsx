// Splash saat Arunika dibuka (Milestone 6A): status penyiapan LM Studio dan model, lalu jendela utama
// dibuka oleh Rust. Jika kendali otomatis tidak aktif, splash hanya tampil selama pemeriksaan awal.
import type { TFunction } from "i18next";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import logoUrl from "../../assets/arunikaLogo.svg";
import { Icon } from "../../components/icon";
import { tauriApi, type startupProgress } from "../../lib/tauriApi";
import { applyTheme, resolveTheme, systemPrefersDark } from "../../lib/theme";
import styles from "./splashScreen.module.css";

function statusText(t: TFunction, progress: startupProgress) {
  if (progress.issue) {
    return progress.issue.kind === "serverStart"
      ? t("splash.serverFailed")
      : t("splash.modelFailed", { model: progress.issue.model ?? "" });
  }
  switch (progress.step) {
    case "startingServer":
      return t("splash.startingServer");
    case "loadingChat":
    case "loadingEmbedding":
      return t("splash.loadingModel", { model: progress.modelName ?? "" });
    case "ready":
      return t("splash.opening");
    default:
      return t("splash.checking");
  }
}

export function SplashScreen() {
  const { t, i18n } = useTranslation();
  const [progress, setProgress] = useState<startupProgress | null>(null);

  useEffect(() => {
    // Jendela ditampilkan setelah tema dan bahasa diterapkan. requestAnimationFrame tidak dipakai, karena
    // WebView2 tidak menjalankannya selama jendela masih tersembunyi.
    const show = () => void tauriApi.showCurrentWindow().catch(() => {});
    tauriApi
      .getUiSettings()
      .then(async (settings) => {
        applyTheme(document.documentElement, resolveTheme(settings.theme, systemPrefersDark()));
        await i18n.changeLanguage(settings.language);
      })
      .catch(() => {})
      .finally(show);
    let unlisten: (() => void) | undefined;
    let active = true;
    void tauriApi.onStartupProgress(setProgress).then((stop) => (active ? (unlisten = stop) : stop()));
    // Progres dibaca setelah listener terpasang agar tidak ada event yang terlewat.
    void tauriApi
      .getStartupProgress()
      .then((current) => setProgress((latest) => latest ?? current))
      .catch(() => {});
    return () => {
      active = false;
      unlisten?.();
    };
  }, [i18n]);

  const current = progress ?? { step: "checking", modelName: null, completed: 0, total: 0, finished: false, issue: null };
  const share = current.total > 0 ? current.completed / current.total : 0;

  return (
    <main className={styles.splash} aria-busy={!current.finished}>
      <div className={styles.brand}>
        <img src={logoUrl} alt="" className={styles.logo} />
        <p className={styles.name}>Arunika</p>
      </div>
      <div className={styles.status} role="status">
        <p className={current.issue ? styles.textIssue : styles.text}>
          {current.issue && <Icon name="alert" size={16} />}
          {statusText(t, current)}
        </p>
        {current.issue && <p className={styles.detail}>{t("splash.opening")}</p>}
        {current.total > 0 && (
          <div className={styles.meterRow}>
            <span className={styles.meter} aria-hidden="true">
              <span className={styles.meterValue} style={{ width: `${share * 100}%` }} />
            </span>
            <span className={styles.count}>
              {t("splash.stepCount", { completed: current.completed, total: current.total })}
            </span>
          </div>
        )}
      </div>
    </main>
  );
}
