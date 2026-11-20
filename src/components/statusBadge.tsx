// Badge status (komponen Badge/Status di Arunika.figcraft): titik warna dan label singkat.
import styles from "./statusBadge.module.css";

export type badgeTone = "success" | "neutral" | "warning" | "danger";

export function StatusBadge({ tone, label }: { tone: badgeTone; label: string }) {
  return (
    <span className={`${styles.badge} ${styles[tone]}`}>
      <span className={styles.dot} aria-hidden="true" />
      {label}
    </span>
  );
}
