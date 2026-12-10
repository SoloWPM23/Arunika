// Tombol teks dan tombol ikon bersama.
import type { ButtonHTMLAttributes } from "react";
import { Icon } from "./icon";
import styles from "./button.module.css";

type buttonProps = ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: "primary" | "secondary" | "ghost" | "danger";
  icon?: string;
};

// Tombol dengan varian dan ikon opsional.
export function Button({ variant = "secondary", icon, className, children, ...rest }: buttonProps) {
  return (
    <button
      type="button"
      className={[styles.button, styles[variant], icon && styles.withIcon, className].filter(Boolean).join(" ")}
      {...rest}
    >
      {icon && <Icon name={icon} size={18} />}
      {children}
    </button>
  );
}

// Properti tombol ikon; small untuk ukuran 32px.
type iconButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & { icon: string; label: string; small?: boolean };

// Tombol ikon dengan label untuk pembaca layar.
export function IconButton({ icon, label, small, className, ...rest }: iconButtonProps) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      className={[styles.iconButton, small && styles.small, className].filter(Boolean).join(" ")}
      {...rest}
    >
      <Icon name={icon} size={18} />
    </button>
  );
}
