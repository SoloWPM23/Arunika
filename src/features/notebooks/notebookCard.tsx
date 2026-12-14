// Kartu notebook di Home beserta menu aksinya.
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { IconButton } from "../../components/button";
import { Icon } from "../../components/icon";
import { formatRelativeDay } from "../../lib/format";
import type { notebookSummary } from "../../lib/tauriApi";
import styles from "./homeScreen.module.css";

type notebookCardProps = {
  notebook: notebookSummary;
  now: number;
  onOpen: () => void;
  onRename: () => void;
  onTogglePin: () => void;
  onShare: () => void;
  onDelete: () => void;
};

// Kartu notebook dengan menu ganti nama, sematkan, Share & export, dan hapus.
export function NotebookCard({ notebook, now, onOpen, onRename, onTogglePin, onShare, onDelete }: notebookCardProps) {
  const { t, i18n } = useTranslation();
  const [menuOpen, setMenuOpen] = useState(false);
  const menuRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!menuOpen) return;
    // Menutup menu saat klik di luar menu.
    const close = (event: MouseEvent) => {
      if (!menuRef.current?.contains(event.target as Node)) setMenuOpen(false);
    };
    window.addEventListener("mousedown", close);
    return () => window.removeEventListener("mousedown", close);
  }, [menuOpen]);

  // Membuat handler menu yang menutup menu lalu menjalankan aksi.
  const choose = (action: () => void) => () => {
    setMenuOpen(false);
    action();
  };

  return (
    <article className={styles.card}>
      <button type="button" className={styles.cardOpen} onClick={onOpen} aria-label={notebook.title}>
        <span className={styles.thumbnail} aria-hidden="true" />
        <span className={styles.cardTitle}>{notebook.title}</span>
        <span className={styles.cardMeta}>
          {t("home.cardMeta", {
            count: notebook.sourceCount,
            edited: formatRelativeDay(notebook.updatedAt, now, i18n.language),
          })}
        </span>
      </button>
      <div className={styles.cardMenu} ref={menuRef}>
        {notebook.isPinned && (
          <span className={styles.pinBadge} title={t("home.pinned")}>
            <Icon name="pin" size={16} />
          </span>
        )}
        <IconButton
          small
          icon="more"
          label={t("home.notebookActions", { title: notebook.title })}
          aria-expanded={menuOpen}
          onClick={() => setMenuOpen((open) => !open)}
        />
        {menuOpen && (
          <div role="menu" className={styles.menu}>
            <button type="button" role="menuitem" onClick={choose(onRename)}>
              <Icon name="edit" size={16} />
              {t("home.rename")}
            </button>
            <button type="button" role="menuitem" onClick={choose(onTogglePin)}>
              <Icon name="pin" size={16} />
              {notebook.isPinned ? t("home.unpin") : t("home.pin")}
            </button>
            <button type="button" role="menuitem" onClick={choose(onShare)}>
              <Icon name="share" size={16} />
              {t("archive.shareTitle")}
            </button>
            <button type="button" role="menuitem" className={styles.menuDanger} onClick={choose(onDelete)}>
              <Icon name="trash" size={16} />
              {t("home.delete")}
            </button>
          </div>
        )}
      </div>
    </article>
  );
}
