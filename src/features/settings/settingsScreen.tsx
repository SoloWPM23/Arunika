// Layar Settings: General, Appearance, Models, Language, dan About.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { getVersion } from "@tauri-apps/api/app";
import { Icon } from "../../components/icon";
import { LockedFeature } from "../../components/lockedFeature";
import { SelectMenu } from "../../components/selectMenu";
import type { appStatus, runtimeOverview, uiLanguage } from "../../lib/tauriApi";
import type { themePreference } from "../../lib/theme";
import { ModelsSettings } from "./modelsSettings";
import { RuntimeControlSetting } from "./runtimeControlSetting";
import { ShortcutsSettings } from "./shortcutsSettings";
import { StorageSettings } from "./storageSettings";
import styles from "./settingsScreen.module.css";

// Bagian Settings yang bisa dibuka.
export type settingsSection = "general" | "appearance" | "models" | "language" | "storage" | "shortcuts" | "about";

type settingsScreenProps = {
  status: appStatus;
  theme: themePreference;
  language: uiLanguage;
  onChangeTheme: (theme: themePreference) => void;
  onChangeLanguage: (language: uiLanguage) => void;
  runtime: runtimeOverview | null;
  onRuntimeChange: (runtime: runtimeOverview) => void;
  managedRuntime: boolean;
  initialSection?: settingsSection;
  onStatusChange: (status: appStatus) => void;
};

// Item menu Settings beserta statusnya: siap, belum dibuat, atau terkunci.
type navItem = { key: string; icon: string; state: "ready" | "later" | "locked" };

// Item menu Settings sesuai urutan tampil.
const navItems: navItem[] = [
  { key: "general", icon: "settings", state: "ready" },
  { key: "appearance", icon: "sun", state: "ready" },
  { key: "models", icon: "cpu", state: "ready" },
  { key: "audio", icon: "volume", state: "locked" },
  { key: "language", icon: "languages", state: "ready" },
  { key: "storage", icon: "shield", state: "ready" },
  { key: "shortcuts", icon: "keyboard", state: "ready" },
  { key: "about", icon: "info", state: "ready" },
];

// Pilihan tema.
const themes: themePreference[] = ["light", "dark", "system"];
// Pilihan bahasa UI.
const languages: uiLanguage[] = ["en", "id"];

// Layar Settings dengan menu samping dan isi bagian aktif.
export function SettingsScreen({
  status,
  theme,
  language,
  onChangeTheme,
  onChangeLanguage,
  runtime,
  onRuntimeChange,
  managedRuntime,
  onStatusChange,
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
            <span className={styles.rowTitle}>{t("settings.uiLanguage")}</span>
            <div className={styles.select}>
              <SelectMenu
                label={t("settings.uiLanguage")}
                icon="languages"
                options={languages.map((option) => ({ value: option, label: t(`settings.languageOption.${option}`) }))}
                value={language}
                onChange={onChangeLanguage}
              />
            </div>
          </div>
        )}
        {active === "storage" && <StorageSettings status={status} onStatusChange={onStatusChange} />}
        {active === "shortcuts" && <ShortcutsSettings />}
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
