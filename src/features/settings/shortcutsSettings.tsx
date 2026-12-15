// Bagian Keyboard shortcuts: daftar baca saja dari shortcut yang tersedia di aplikasi.
import { useTranslation } from "react-i18next";
import styles from "./shortcutsSettings.module.css";

// Kelompok shortcut beserta tombol dan kunci teks aksinya.
const groups: { key: string; items: { keys: string[]; action: string; combo?: boolean }[] }[] = [
  {
    key: "general",
    items: [
      { keys: ["Esc"], action: "closeDialog" },
      { keys: ["Enter"], action: "sendMessage" },
      { keys: ["↑", "↓", "Enter"], action: "chooseOption" },
    ],
  },
  {
    key: "flashcards",
    items: [
      { keys: ["Space"], action: "flipCard" },
      { keys: ["←", "→"], action: "changeCard" },
    ],
  },
  {
    key: "mindMap",
    items: [
      { keys: ["↑", "↓"], action: "moveNode" },
      { keys: ["→"], action: "expandNode" },
      { keys: ["←"], action: "collapseNode" },
      { keys: ["Home", "End"], action: "firstLastNode" },
      { keys: ["Enter"], action: "askNode" },
      { keys: ["Ctrl", "Scroll"], action: "zoom", combo: true },
    ],
  },
];

// Daftar shortcut per kelompok dengan keycap kecil.
export function ShortcutsSettings() {
  const { t } = useTranslation();
  return (
    <div className={styles.groups}>
      {groups.map((group) => (
        <section key={group.key} className={styles.group} aria-label={t(`settings.shortcuts.group.${group.key}`)}>
          <h2 className={styles.title}>{t(`settings.shortcuts.group.${group.key}`)}</h2>
          <dl className={styles.list}>
            {group.items.map((item) => (
              <div key={item.action} className={styles.item}>
                <dt>{t(`settings.shortcuts.action.${item.action}`)}</dt>
                <dd className={styles.keys}>
                  {item.keys.map((key, index) => (
                    <span key={key} className={styles.keys}>
                      {item.combo && index > 0 && <span aria-hidden="true">+</span>}
                      <kbd className={styles.key}>
                        {key === "Space" || key === "Scroll" ? t(`settings.shortcuts.key.${key.toLowerCase()}`) : key}
                      </kbd>
                    </span>
                  ))}
                </dd>
              </div>
            ))}
          </dl>
        </section>
      ))}
    </div>
  );
}
