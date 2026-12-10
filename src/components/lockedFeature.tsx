// Pembungkus fitur yang terkunci beserta tooltip Under development.
import { useId, type MouseEvent, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import styles from "./lockedFeature.module.css";

type lockedFeatureProps = { children: ReactNode; className?: string };

// Menahan klik agar tidak sampai ke kontrol yang dibungkus.
const blockClick = (event: MouseEvent) => {
  event.preventDefault();
  event.stopPropagation();
};

// Membungkus kontrol menjadi nonaktif dengan tooltip.
export function LockedFeature({ children, className }: lockedFeatureProps) {
  const { t } = useTranslation();
  const tooltipId = useId();
  return (
    <div
      role="button"
      tabIndex={0}
      aria-disabled="true"
      aria-describedby={tooltipId}
      className={[styles.locked, className].filter(Boolean).join(" ")}
      onClickCapture={blockClick}
    >
      <div className={styles.content}>{children}</div>
      <span role="tooltip" id={tooltipId} className={styles.tooltip}>
        {t("common.underDevelopment")}
      </span>
    </div>
  );
}
