import type { ButtonHTMLAttributes } from "react";
import { Icon } from "./icon";
import styles from "./button.module.css";

type buttonProps = ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: "primary" | "secondary" | "ghost" | "danger";
  icon?: string;
};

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

// Ukuran mengikuti komponen IconButton/Default (40px) dan IconButton/Small (32px) di figCraft.
type iconButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & { icon: string; label: string; small?: boolean };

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
