// Dialog modal sederhana untuk konfirmasi dan input singkat.
import { useEffect, useRef, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { IconButton } from "./button";
import styles from "./modal.module.css";

/** `wide` dipakai dialog besar seperti Add sources (720px, layar 04); `medium` dipakai Configure chat (600px, layar 08). */
type modalProps = {
  title: string;
  onClose: () => void;
  children: ReactNode;
  actions: ReactNode;
  wide?: boolean;
  medium?: boolean;
};

export function Modal({ title, onClose, children, actions, wide, medium }: modalProps) {
  const { t } = useTranslation();
  const dialogRef = useRef<HTMLDivElement>(null);
  // onClose disimpan di ref agar efek fokus hanya berjalan sekali saat modal dibuka.
  // Jika efek bergantung pada onClose, setiap render ulang (misalnya saat mengetik) memindahkan fokus.
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  useEffect(() => {
    const previous = document.activeElement as HTMLElement | null;
    const dialog = dialogRef.current;
    // Input diutamakan; tombol tutup di header bukan tujuan fokus awal.
    (dialog?.querySelector<HTMLElement>("input") ?? dialog?.querySelector<HTMLElement>(`.${styles.actions} button`))?.focus();
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") onCloseRef.current();
    };
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
      previous?.focus();
    };
  }, []);

  return (
    <div className={styles.scrim} onMouseDown={(event) => event.target === event.currentTarget && onClose()}>
      <div ref={dialogRef} role="dialog" aria-modal="true" aria-label={title} className={[styles.dialog, wide && styles.wide, medium && styles.medium].filter(Boolean).join(" ")}>
        <div className={styles.header}>
          <h2 className={styles.title}>{title}</h2>
          <IconButton icon="x" label={t("common.close")} onClick={onClose} />
        </div>
        <div className={styles.body}>{children}</div>
        <div className={styles.actions}>{actions}</div>
      </div>
    </div>
  );
}
