// Bilah atas aplikasi: logo, judul layar, status offline, Share & export, pemilih model, tema, dan Settings.
import { useTranslation } from "react-i18next";
import logoUrl from "../assets/arunikaLogo.svg";
import type { runtimeOverview } from "../lib/tauriApi";
import type { resolvedTheme } from "../lib/theme";
import { IconButton } from "./button";
import { Icon } from "./icon";
import { ModelPicker } from "./modelPicker";
import styles from "./appBar.module.css";

type appBarProps = {
  title?: string;
  theme: resolvedTheme;
  runtime: runtimeOverview | null;
  onHome: () => void;
  onSelectChatModel: (key: string) => void;
  onOpenModels: () => void;
  onToggleTheme: () => void;
  onOpenSettings: () => void;
  onShare?: () => void;
};

// Bilah atas aplikasi.
export function AppBar({
  title,
  theme,
  runtime,
  onHome,
  onSelectChatModel,
  onOpenModels,
  onToggleTheme,
  onOpenSettings,
  onShare,
}: appBarProps) {
  const { t } = useTranslation();
  return (
    <header className={styles.bar}>
      <button type="button" className={styles.brand} onClick={onHome} aria-label={t("appBar.home")}>
        <img src={logoUrl} alt="" className={styles.logo} />
        <span className={styles.wordmark}>Arunika</span>
      </button>
      {title && (
        <>
          <span className={styles.separator} aria-hidden="true">
            /
          </span>
          <span className={styles.title}>{title}</span>
        </>
      )}
      <span className={styles.spacer} />
      <span className={styles.privacy}>
        <Icon name="shield" size={16} />
        {t("appBar.offline")}
      </span>
      {runtime?.status === "connected" && runtime.settings.chatModel ? (
        <ModelPicker
          label={t("appBar.chatModel")}
          models={runtime.chatModels}
          value={runtime.settings.chatModel}
          onChange={onSelectChatModel}
          runtimeLabel={t("runtime.lmStudio")}
        />
      ) : (
        <button type="button" className={styles.modelPicker} onClick={onOpenModels}>
          <span className={styles.statusDot} />
          {t("appBar.noModel")}
        </button>
      )}
      {onShare && <IconButton icon="share" label={t("archive.shareTitle")} onClick={onShare} />}
      <IconButton
        icon={theme === "dark" ? "sun" : "moon"}
        label={theme === "dark" ? t("appBar.lightMode") : t("appBar.darkMode")}
        onClick={onToggleTheme}
      />
      <IconButton icon="settings" label={t("appBar.settings")} onClick={onOpenSettings} />
    </header>
  );
}
