// Dialog modal untuk konfirmasi dan input singkat.
import { useEffect, useRef, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { IconButton } from "./button";
import styles from "./modal.module.css";

// Properti Modal; wide dan medium mengatur lebar dialog.
type modalProps = {
  title: string;
  onClose: () => void;
  children: ReactNode;
  actions: ReactNode;
  wide?: boolean;
  medium?: boolean;
};

// Dialog modal dengan fokus awal, Escape untuk menutup, dan fokus kembali saat ditutup.
export function Modal({ title, onClose, children, actions, wide, medium }: modalProps) {
  const { t } = useTranslation();
  const dialogRef = useRef<HTMLDivElement>(null);
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  useEffect(() => {
    const previous = document.activeElement as HTMLElement | null;
    const dialog = dialogRef.current;
    (dialog?.querySelector<HTMLElement>("input") ?? dialog?.querySelector<HTMLElement>(`.${styles.actions} button`))?.focus();
    // Menutup dialog saat Escape ditekan.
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
