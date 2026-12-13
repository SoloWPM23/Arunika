// Menu titik tiga viewer Studio: ganti nama, hapus dengan konfirmasi, dan aksi tambahan per tipe.
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button, IconButton } from "../../components/button";
import { Icon } from "../../components/icon";
import { Modal } from "../../components/modal";
import { tauriApi, type studioType } from "../../lib/tauriApi";
import styles from "./studioView.module.css";

// Aksi tambahan di menu.
type menuItem = { icon: string; label: string; onSelect: () => void };

type studioOutputMenuProps = {
  outputId: string;
  kind: studioType;
  title: string | null;
  items?: menuItem[];
  onRenamed: (title: string) => void;
  onDeleted: () => void;
  onError: (message: string) => void;
};

// Tombol menu aksi beserta modal ganti nama dan hapus.
export function StudioOutputMenu({ outputId, kind, title, items = [], onRenamed, onDeleted, onError }: studioOutputMenuProps) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const [renaming, setRenaming] = useState<string | null>(null);
  const [deleting, setDeleting] = useState(false);
  const anchorRef = useRef<HTMLDivElement>(null);
  const name = t(`studio.typeName.${kind}`);

  useEffect(() => {
    if (!open) return;
    // Menutup menu saat klik di luar menu.
    const close = (event: MouseEvent) => {
      if (!anchorRef.current?.contains(event.target as Node)) setOpen(false);
    };
    window.addEventListener("mousedown", close);
    return () => window.removeEventListener("mousedown", close);
  }, [open]);

  // Mengganti judul output.
  const rename = async (next: string) => {
    setRenaming(null);
    try {
      await tauriApi.renameStudioOutput(outputId, next);
      onRenamed(next.trim());
    } catch (reason) {
      onError(String(reason));
    }
  };

  // Menghapus output lalu memberi tahu viewer.
  const remove = async () => {
    setDeleting(false);
    try {
      await tauriApi.deleteStudioOutput(outputId);
      onDeleted();
    } catch (reason) {
      onError(String(reason));
    }
  };

  // Menutup menu lalu menjalankan aksi.
  const select = (action: () => void) => () => {
    setOpen(false);
    action();
  };

  return (
    <>
      <div className={styles.menuAnchor} ref={anchorRef}>
        <IconButton icon="more" label={t("studio.actions")} aria-expanded={open} disabled={title === null} onClick={() => setOpen((value) => !value)} />
        {open && title !== null && (
          <div role="menu" className={styles.menu}>
            {items.map((item) => (
              <button key={item.label} type="button" role="menuitem" onClick={select(item.onSelect)}>
                <Icon name={item.icon} size={16} />
                {item.label}
              </button>
            ))}
            <button type="button" role="menuitem" onClick={select(() => setRenaming(title))}>
              <Icon name="edit" size={16} />
              {t("studio.rename")}
            </button>
            <button type="button" role="menuitem" className={styles.menuDanger} onClick={select(() => setDeleting(true))}>
              <Icon name="trash" size={16} />
              {t("studio.delete")}
            </button>
          </div>
        )}
      </div>

      {renaming !== null && (
        <Modal
          title={t("studio.renameTitle", { name })}
          onClose={() => setRenaming(null)}
          actions={
            <>
              <Button variant="ghost" onClick={() => setRenaming(null)}>
                {t("common.cancel")}
              </Button>
              <Button variant="primary" disabled={!renaming.trim()} onClick={() => void rename(renaming)}>
                {t("common.save")}
              </Button>
            </>
          }
        >
          <label className={styles.fieldLabel} htmlFor="studioTitle">
            {t("studio.renameLabel")}
          </label>
          <input id="studioTitle" className={styles.input} value={renaming} maxLength={200} onChange={(event) => setRenaming(event.target.value)} />
        </Modal>
      )}
      {deleting && title !== null && (
        <Modal
          title={t("studio.deleteTitle", { name })}
          onClose={() => setDeleting(false)}
          actions={
            <>
              <Button variant="ghost" onClick={() => setDeleting(false)}>
                {t("common.cancel")}
              </Button>
              <Button variant="danger" icon="trash" onClick={() => void remove()}>
                {t("studio.delete")}
              </Button>
            </>
          }
        >
          <p>{t("studio.deleteBody", { title })}</p>
        </Modal>
      )}
    </>
  );
}
