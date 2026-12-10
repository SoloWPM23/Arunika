// Badge status berupa titik warna dan label singkat.
import styles from "./statusBadge.module.css";

// Warna badge status.
export type badgeTone = "success" | "neutral" | "warning" | "danger";

// Badge status dengan warna dan label.
export function StatusBadge({ tone, label }: { tone: badgeTone; label: string }) {
  return (
    <span className={`${styles.badge} ${styles[tone]}`}>
      <span className={styles.dot} aria-hidden="true" />
      {label}
    </span>
  );
}
