// Switch on dan off.
import styles from "./toggle.module.css";

type toggleProps = {
  checked: boolean;
  onChange: (checked: boolean) => void;
  disabled?: boolean;
  labelledBy: string;
  describedBy?: string;
};

// Switch yang melaporkan nilai kebalikannya saat diklik.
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
