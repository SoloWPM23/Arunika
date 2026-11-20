// Settings (layar 16): General, Appearance, Models & runtimes, Language, About.
// Storage & privacy dan Keyboard shortcuts dikerjakan di milestone berikutnya; Audio & voices terkunci (SET-06).
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { getVersion } from "@tauri-apps/api/app";
import { Icon } from "../../components/icon";
import { LockedFeature } from "../../components/lockedFeature";
import type { appStatus, runtimeOverview, uiLanguage } from "../../lib/tauriApi";
import type { themePreference } from "../../lib/theme";
import { ModelsSettings } from "./modelsSettings";
import { RuntimeControlSetting } from "./runtimeControlSetting";
import styles from "./settingsScreen.module.css";

export type settingsSection = "general" | "appearance" | "models" | "language" | "about";

type settingsScreenProps = {
  status: appStatus;
  theme: themePreference;
  language: uiLanguage;
  onChangeTheme: (theme: themePreference) => void;
  onChangeLanguage: (language: uiLanguage) => void;
  runtime: runtimeOverview | null;
  onRuntimeChange: (runtime: runtimeOverview) => void;
  /** Arunika sendiri yang memuat model di LM Studio (Milestone 6A). */
  managedRuntime: boolean;
  initialSection?: settingsSection;
};

// Urutan menu mengikuti layar 16. Bagian v1 yang belum dibuat nonaktif; Audio & voices terkunci (v2+).
type navItem = { key: string; icon: string; state: "ready" | "later" | "locked" };

const navItems: navItem[] = [
  { key: "general", icon: "settings", state: "ready" },
  { key: "appearance", icon: "sun", state: "ready" },
  { key: "models", icon: "cpu", state: "ready" },
  { key: "audio", icon: "volume", state: "locked" },
  { key: "language", icon: "languages", state: "ready" },
  { key: "storage", icon: "shield", state: "later" },
  { key: "shortcuts", icon: "keyboard", state: "later" },
  { key: "about", icon: "info", state: "ready" },
];

const themes: themePreference[] = ["light", "dark", "system"];
const languages: uiLanguage[] = ["en", "id"];

export function SettingsScreen({
  status,
  theme,
  language,
  onChangeTheme,
  onChangeLanguage,
  runtime,
  onRuntimeChange,
  managedRuntime,
  initialSection = "appearance",
}: settingsScreenProps) {
  const { t } = useTranslation();
  const [active, setActive] = useState<settingsSection>(initialSection);
  const [version, setVersion] = useState("");

  useEffect(() => {
    getVersion().then(setVersion).catch(() => setVersion(""));
  }, []);

  return (
    <main className={styles.layout}>
      <nav className={styles.nav} aria-label={t("settings.title")}>
        {navItems.map((item) => {
          const label = (
            <>
              <Icon name={item.icon} size={18} />
              {t(`settings.section.${item.key}`)}
            </>
          );
          if (item.state === "locked") {
            return (
              <LockedFeature key={item.key}>
                <span className={styles.navItem}>
                  {label}
                  <span className={styles.navLock}>
                    <Icon name="lock" size={14} />
                  </span>
                </span>
              </LockedFeature>
            );
          }
          const key = item.key as settingsSection;
          return (
            <button
              key={item.key}
              type="button"
              className={active === key ? styles.navActive : styles.navItem}
              aria-current={active === key ? "page" : undefined}
              disabled={item.state === "later"}
              onClick={() => setActive(key)}
            >
              {label}
            </button>
          );
        })}
      </nav>

      <section className={styles.content}>
        <h1 className={styles.heading}>{t(`settings.section.${active}`)}</h1>
        {active === "general" && (
          <div className={styles.rows}>
            <div className={styles.row}>
              <div>
                <p className={styles.rowTitle}>{t("settings.dataFolder")}</p>
                <p className={styles.rowDetail}>{status.dataDir}</p>
              </div>
            </div>
            <RuntimeControlSetting />
          </div>
        )}
        {active === "appearance" && (
          <div className={styles.row}>
            <p className={styles.rowTitle}>{t("settings.theme")}</p>
            <div role="radiogroup" aria-label={t("settings.theme")} className={styles.segmented}>
              {themes.map((option) => (
                <button
                  key={option}
                  type="button"
                  role="radio"
                  aria-checked={theme === option}
                  className={theme === option ? styles.segmentActive : styles.segment}
                  onClick={() => onChangeTheme(option)}
                >
                  {t(`settings.themeOption.${option}`)}
                </button>
              ))}
            </div>
          </div>
        )}
        {active === "models" && (
          <ModelsSettings runtime={runtime} onRuntimeChange={onRuntimeChange} managedRuntime={managedRuntime} />
        )}
        {active === "language" && (
          <div className={styles.row}>
            <label className={styles.rowTitle} htmlFor="uiLanguage">
              {t("settings.uiLanguage")}
            </label>
            <select
              id="uiLanguage"
              className={styles.select}
              value={language}
              onChange={(event) => onChangeLanguage(event.target.value as uiLanguage)}
            >
              {languages.map((option) => (
                <option key={option} value={option}>
                  {t(`settings.languageOption.${option}`)}
                </option>
              ))}
            </select>
          </div>
        )}
        {active === "about" && (
          <div className={styles.row}>
            <div>
              <p className={styles.rowTitle}>Arunika</p>
              <p className={styles.rowDetail}>{t("settings.version", { version })}</p>
            </div>
          </div>
        )}
      </section>
    </main>
  );
}
