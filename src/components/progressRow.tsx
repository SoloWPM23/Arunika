// Baris progres dengan label, persentase, dan bilah.
import styles from "./progressRow.module.css";

// Menampilkan label, persentase, dan bilah progres untuk proses yang berjalan lama.
export function ProgressRow({ label, percent }: { label: string; percent: number }) {
  return (
    <div className={styles.row}>
      <span className={styles.label}>
        <span>{label}</span>
        <span className={styles.percent}>{percent}%</span>
      </span>
      <span className={styles.progress} role="progressbar" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent}>
        <span className={styles.value} style={{ width: `${percent}%` }} />
      </span>
    </div>
  );
}
