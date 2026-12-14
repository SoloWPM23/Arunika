// Baris progres export atau import dengan persentase.
import type { archiveProgress } from "../../lib/tauriApi";
import styles from "./archive.module.css";

// Menampilkan label, bilah progres, dan persentase satu tugas arsip.
export function ArchiveProgressBar({ task, label }: { task: archiveProgress; label: string }) {
  const percent = task.status === "done" ? 100 : Math.round((task.progress ?? 0) * 100);
  return (
    <div className={styles.progressRow}>
      <span className={styles.progressLabel}>
        <span>{label}</span>
        <span className={styles.percent}>{percent}%</span>
      </span>
      <span className={styles.progress} role="progressbar" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent}>
        <span className={styles.value} style={{ width: `${percent}%` }} />
      </span>
    </div>
  );
}
