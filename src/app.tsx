// Akar aplikasi: status folder data, tema, bahasa, runtime, dan layar aktif.
import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { AppBar } from "./components/appBar";
import { Button } from "./components/button";
import { Icon } from "./components/icon";
import { ArchiveNotice } from "./features/archive/archiveNotice";
import { ImportDialog } from "./features/archive/importDialog";
import { ShareDialog } from "./features/archive/shareDialog";
import { useArchiveTasks } from "./features/archive/useArchiveTasks";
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

// Layar yang sedang tampil.
type screen =
  | { name: "home" }
  | { name: "notebook"; notebook: notebookSummary }
  | { name: "settings"; section?: settingsSection };

// Jeda deteksi ulang LM Studio saat belum terhubung.
const disconnectedPollMs = 5000;
// Jeda deteksi ulang LM Studio saat sudah terhubung.
const connectedPollMs = 15_000;

// Komponen akar yang memilih onboarding atau layar utama.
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
  const [sharing, setSharing] = useState<notebookSummary | null>(null);
  const [importPath, setImportPath] = useState<string | null>(null);
  const [libraryVersion, setLibraryVersion] = useState(0);
  const { tasks, notice, dismissNotice } = useArchiveTasks();
  const language = (i18n.language === "id" ? "id" : "en") as uiLanguage;
  const theme = resolveTheme(themePref, prefersDark);

  useEffect(() => {
    applyTheme(document.documentElement, theme);
  }, [theme]);

  useEffect(() => {
    const query = window.matchMedia("(prefers-color-scheme: dark)");
    // Mengikuti perubahan tema sistem.
    const onChange = (event: MediaQueryListEvent) => setPrefersDark(event.matches);
    query.addEventListener("change", onChange);
    return () => query.removeEventListener("change", onChange);
  }, []);

  // Memuat tema dan bahasa tersimpan.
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

  // Mendeteksi ulang runtime dan menyimpan hasilnya.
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

  const runtimeConnected = runtime?.status === "connected";
  useEffect(() => {
    if (!runtime) return;
    const timer = window.setInterval(() => void refreshRuntime(), runtimeConnected ? connectedPollMs : disconnectedPollMs);
    return () => window.clearInterval(timer);
  }, [runtime, runtimeConnected, refreshRuntime]);

  useEffect(() => {
    if (!status?.onboardingCompleted) return;
    // Memeriksa status sidecar.
    const check = () => void tauriApi.getSidecarHealth().then(setSidecar).catch(() => {});
    check();
    const timer = window.setInterval(check, 10_000);
    return () => window.clearInterval(timer);
  }, [status?.onboardingCompleted]);

  // Menjalankan ulang sidecar.
  const restartSidecar = () => void tauriApi.restartSidecar().then(setSidecar).catch(() => setSidecar("failed"));

  // Memuat status kendali otomatis LM Studio.
  const refreshControl = useCallback(() => void tauriApi.getRuntimeControl().then(setControl).catch(() => {}), []);

  useEffect(() => {
    if (!status?.onboardingCompleted) return;
    let unlisten: (() => void) | undefined;
    let active = true;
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

  // Menutup banner masalah runtime.
  const dismissIssue = () => {
    setControl((current) => current && { ...current, issue: null });
    void tauriApi.dismissRuntimeIssue();
  };

  // Menutup banner lalu menyalakan ulang kendali otomatis untuk mencoba lagi.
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

  // Menyimpan chat model yang dipilih di AppBar.
  const selectChatModel = async (chatModel: string) => {
    if (!runtime) return;
    try {
      const settings = await saveRuntimePatch(runtime.settings, { chatModel });
      setRuntime((current) => current && { ...current, settings });
    } catch {
      await refreshRuntime();
    }
  };

  // Menyimpan tema dan bahasa jika folder data sudah dikonfigurasi.
  const persist = (next: { theme: themePreference; language: uiLanguage }) => {
    if (status?.configured) void tauriApi.saveUiSettings(next).catch((reason) => setLoadError(String(reason)));
  };

  // Mengganti tema.
  const changeTheme = (next: themePreference) => {
    setThemePref(next);
    persist({ theme: next, language });
  };

  // Mengganti bahasa UI.
  const changeLanguage = (next: uiLanguage) => {
    void i18n.changeLanguage(next);
    persist({ theme: themePref, language: next });
  };

  // Menyimpan status baru dan pengaturan UI setelah folder data dikonfigurasi.
  const onConfigured = async (next: appStatus) => {
    setStatus(next);
    await tauriApi.saveUiSettings({ theme: themePref, language });
  };

  // Menandai onboarding selesai lalu membuka notebook pertama atau Home.
  const onOnboardingFinished = (notebook: notebookSummary | null) => {
    setStatus((current) => current && { ...current, onboardingCompleted: true });
    setScreen(notebook ? { name: "notebook", notebook } : { name: "home" });
  };

  useEffect(() => {
    if (notice?.operation === "import" && notice.status === "done") setLibraryVersion((version) => version + 1);
  }, [notice]);

  useEffect(() => {
    if (!status?.onboardingCompleted) return;
    // Membuka dialog import untuk file .arunika dari Explorer, saat aplikasi dibuka maupun sudah berjalan.
    const take = () => void tauriApi.takeOpenedArchive().then((path) => path && setImportPath(path));
    take();
    const unlisten = tauriApi.onArchiveOpened(take);
    return () => void unlisten.then((stop) => stop());
  }, [status?.onboardingCompleted]);

  // Memilih file .arunika lalu membuka dialog import.
  const startImport = async () => {
    const path = await tauriApi.pickArchive().catch(() => null);
    if (path) setImportPath(path);
  };

  // Membuka notebook hasil import dan menutup dialog serta pemberitahuan.
  const openImported = async (notebookId: string) => {
    setImportPath(null);
    dismissNotice();
    try {
      setScreen({ name: "notebook", notebook: await tauriApi.openNotebook(notebookId) });
    } catch (reason) {
      setLoadError(String(reason));
    }
  };

  // Membuka Settings di bagian Models.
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
        onShare={screen.name === "notebook" ? () => setSharing(screen.notebook) : undefined}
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
          onShare={setSharing}
          onImport={() => void startImport()}
          libraryVersion={libraryVersion}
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
          onStatusChange={setStatus}
        />
      )}
      {sharing && (
        <ShareDialog
          notebook={sharing}
          tasks={tasks}
          onClose={() => {
            setSharing(null);
            dismissNotice();
          }}
        />
      )}
      {importPath && (
        <ImportDialog
          key={importPath}
          path={importPath}
          tasks={tasks}
          onClose={() => {
            setImportPath(null);
            dismissNotice();
          }}
          onOpenNotebook={(id) => void openImported(id)}
        />
      )}
      {notice && !sharing && !importPath && (
        <ArchiveNotice notice={notice} onDismiss={dismissNotice} onOpenNotebook={(id) => void openImported(id)} />
      )}
    </>
  );
}
