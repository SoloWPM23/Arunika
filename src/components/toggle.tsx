// Switch on/off dari komponen Toggle/On dan Toggle/Off di Arunika.figcraft (layar 15).
import styles from "./toggle.module.css";

type toggleProps = {
  checked: boolean;
  onChange: (checked: boolean) => void;
  disabled?: boolean;
  /** Id elemen yang menamai switch, biasanya judul baris pengaturan. */
  labelledBy: string;
  describedBy?: string;
};

export function Toggle({ checked, onChange, disabled, labelledBy, describedBy }: toggleProps) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-labelledby={labelledBy}
      aria-describedby={describedBy}
      className={checked ? styles.on : styles.off}
      disabled={disabled}
      onClick={() => onChange(!checked)}
    >
      <span className={styles.knob} />
    </button>
  );
}
