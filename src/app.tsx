// Akar aplikasi: status folder data, tema, bahasa, dan layar aktif (navigasi berbasis state).
import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { AppBar } from "./components/appBar";
import { Button } from "./components/button";
import { Icon } from "./components/icon";
import { NotebookScreen } from "./features/notebook/notebookScreen";
import { HomeScreen } from "./features/notebooks/homeScreen";
import { OnboardingScreen } from "./features/onboarding/onboardingScreen";
import { SettingsScreen, type settingsSection } from "./features/settings/settingsScreen";
import {
  tauriApi,
  type appStatus,
  type notebookSummary,
  type runtimeControl,
  type runtimeOverview,
  type sidecarHealth,
  type uiLanguage,
} from "./lib/tauriApi";
import { saveRuntimePatch } from "./lib/runtime";
import { applyTheme, resolveTheme, systemPrefersDark, type themePreference } from "./lib/theme";

type screen =
  | { name: "home" }
  | { name: "notebook"; notebook: notebookSummary }
  | { name: "settings"; section?: settingsSection };

export function App() {
  const { t, i18n } = useTranslation();
  const [status, setStatus] = useState<appStatus | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [screen, setScreen] = useState<screen>({ name: "home" });
  const [themePref, setThemePref] = useState<themePreference>("system");
  const [prefersDark, setPrefersDark] = useState(systemPrefersDark);
  const [runtime, setRuntime] = useState<runtimeOverview | null>(null);
  const [sidecar, setSidecar] = useState<sidecarHealth>("idle");
  const [control, setControl] = useState<runtimeControl | null>(null);
  const language = (i18n.language === "id" ? "id" : "en") as uiLanguage;
  const theme = resolveTheme(themePref, prefersDark);

  useEffect(() => {
    applyTheme(document.documentElement, theme);
  }, [theme]);

  useEffect(() => {
    const query = window.matchMedia("(prefers-color-scheme: dark)");
    const onChange = (event: MediaQueryListEvent) => setPrefersDark(event.matches);
    query.addEventListener("change", onChange);
    return () => query.removeEventListener("change", onChange);
  }, []);

  const loadSettings = useCallback(async () => {
    const settings = await tauriApi.getUiSettings();
    setThemePref(settings.theme);
    await i18n.changeLanguage(settings.language);
  }, [i18n]);

  useEffect(() => {
    tauriApi
      .getAppStatus()
      .then(async (current) => {
        setStatus(current);
        await loadSettings();
      })
      .catch((reason) => setLoadError(String(reason)));
  }, [loadSettings]);

  // Status runtime dibaca setelah onboarding selesai; kegagalan deteksi tampil sebagai Not found.
  const refreshRuntime = useCallback(async () => {
    try {
      setRuntime(await tauriApi.detectRuntime());
    } catch (reason) {
      setLoadError(String(reason));
    }
  }, []);

  useEffect(() => {
    if (status?.onboardingCompleted) void refreshRuntime();
  }, [status?.onboardingCompleted, refreshRuntime]);

  // Selama LM Studio belum terhubung, deteksi diulang setiap 5 detik agar AppBar, Home,
  // dan Settings ikut berubah begitu server dinyalakan (sama seperti ONB-06).
  const runtimeConnected = runtime?.status === "connected";
  useEffect(() => {
    if (!runtime || runtimeConnected) return;
    const timer = window.setInterval(() => void refreshRuntime(), 5000);
    return () => window.clearInterval(timer);
  }, [runtime, runtimeConnected, refreshRuntime]);

  // Status sidecar diperiksa berkala; setelah 3 kegagalan berturut-turut UI menawarkan restart (NFR-REL-01).
  useEffect(() => {
    if (!status?.onboardingCompleted) return;
    const check = () => void tauriApi.getSidecarHealth().then(setSidecar).catch(() => {});
    check();
    const timer = window.setInterval(check, 10_000);
    return () => window.clearInterval(timer);
  }, [status?.onboardingCompleted]);

  const restartSidecar = () => void tauriApi.restartSidecar().then(setSidecar).catch(() => setSidecar("failed"));

  // Kendali otomatis LM Studio: masalah saat dibuka atau saat model diganti tampil sebagai banner (Milestone 6A).
  const refreshControl = useCallback(() => void tauriApi.getRuntimeControl().then(setControl).catch(() => {}), []);

  useEffect(() => {
    if (!status?.onboardingCompleted) return;
    let unlisten: (() => void) | undefined;
    let active = true;
    // Jendela utama dimuat selagi startup masih berjalan, jadi status dibaca setelah listener terpasang
    // agar hasil startup tidak terlewat di antara keduanya.
    void tauriApi
      .onRuntimeModelsChanged(() => {
        refreshControl();
        void refreshRuntime();
      })
      .then((stop) => {
        if (!active) return stop();
        unlisten = stop;
        refreshControl();
      });
    return () => {
      active = false;
      unlisten?.();
    };
  }, [status?.onboardingCompleted, refreshControl, refreshRuntime]);

  const dismissIssue = () => {
    setControl((current) => current && { ...current, issue: null });
    void tauriApi.dismissRuntimeIssue();
  };

  // Coba lagi menjalankan ulang penyiapan server dan model di latar; hasilnya datang lewat event.
  const retryRuntime = async () => {
    dismissIssue();
    setControl(await tauriApi.setRuntimeAutoManage(true));
  };

  const issue = control?.issue;
  const issueText = !issue
    ? null
    : issue.kind === "serverStart"
      ? t("runtimeIssue.serverStart")
      : issue.model
        ? t("runtimeIssue.modelLoad", { model: issue.model })
        : t("runtimeIssue.modelLoadUnknown");

  const selectChatModel = async (chatModel: string) => {
    if (!runtime) return;
    try {
      const settings = await saveRuntimePatch(runtime.settings, { chatModel });
      setRuntime((current) => current && { ...current, settings });
    } catch {
      // Jika gagal disimpan, tampilan dikembalikan ke kondisi runtime yang sebenarnya.
      await refreshRuntime();
    }
  };

  // Pengaturan baru disimpan setelah folder data dikonfigurasi; sebelum itu hanya berlaku di memori.
  const persist = (next: { theme: themePreference; language: uiLanguage }) => {
    if (status?.configured) void tauriApi.saveUiSettings(next).catch((reason) => setLoadError(String(reason)));
  };

  const changeTheme = (next: themePreference) => {
    setThemePref(next);
    persist({ theme: next, language });
  };

  const changeLanguage = (next: uiLanguage) => {
    void i18n.changeLanguage(next);
    persist({ theme: themePref, language: next });
  };

  const onConfigured = async (next: appStatus) => {
    setStatus(next);
    await tauriApi.saveUiSettings({ theme: themePref, language });
  };

  const onOnboardingFinished = (notebook: notebookSummary | null) => {
    setStatus((current) => current && { ...current, onboardingCompleted: true });
    setScreen(notebook ? { name: "notebook", notebook } : { name: "home" });
  };

  const openModels = () => setScreen({ name: "settings", section: "models" });

  if (loadError) return <p role="alert">{t("app.loadError", { error: loadError })}</p>;
  if (!status) return null;
  if (!status.configured || !status.onboardingCompleted) {
    return <OnboardingScreen status={status} onConfigured={onConfigured} onFinished={onOnboardingFinished} />;
  }

  const title =
    screen.name === "notebook" ? screen.notebook.title : screen.name === "settings" ? t("settings.title") : undefined;

  return (
    <>
      <AppBar
        title={title}
        theme={theme}
        runtime={runtime}
        onHome={() => setScreen({ name: "home" })}
        onSelectChatModel={(key) => void selectChatModel(key)}
        onOpenModels={openModels}
        onToggleTheme={() => changeTheme(theme === "dark" ? "light" : "dark")}
        onOpenSettings={() => setScreen({ name: "settings" })}
      />
      {sidecar === "failed" && (
        <div className="sidecarBanner" role="alert">
          <span>{t("app.sidecarFailed")}</span>
          <Button icon="refresh" onClick={restartSidecar}>
            {t("app.restartSidecar")}
          </Button>
        </div>
      )}
      {issue && (
        <div className="runtimeBanner" role="alert">
          <Icon name="alert" size={18} />
          <div className="runtimeBannerText">
            <span>{issueText}</span>
            <span className="runtimeBannerDetail">{issue.detail}</span>
          </div>
          <Button variant="ghost" onClick={dismissIssue}>
            {t("runtimeIssue.dismiss")}
          </Button>
          <Button icon="refresh" onClick={() => void retryRuntime()}>
            {t("runtimeIssue.retry")}
          </Button>
        </div>
      )}
      {screen.name === "home" && (
        <HomeScreen
          runtime={runtime}
          onManageModels={openModels}
          onOpenNotebook={(notebook) => setScreen({ name: "notebook", notebook })}
        />
      )}
      {screen.name === "notebook" && (
        <NotebookScreen
          key={screen.notebook.id}
          notebook={screen.notebook}
          embeddingModel={
            runtime?.embeddingModels.find((model) => model.key === runtime.settings.embeddingModel)?.displayName ??
            runtime?.settings.embeddingModel ??
            null
          }
          modelName={(key) => runtime?.chatModels.find((model) => model.key === key)?.displayName ?? key}
        />
      )}
      {screen.name === "settings" && (
        <SettingsScreen
          key={screen.section ?? "default"}
          status={status}
          theme={themePref}
          language={language}
          onChangeTheme={changeTheme}
          onChangeLanguage={changeLanguage}
          runtime={runtime}
          onRuntimeChange={setRuntime}
          managedRuntime={!!control?.enabled && control.availability === "available"}
          initialSection={screen.section}
        />
      )}
    </>
  );
}
