// Fitur v2+ yang tampil di desain tetapi terkunci di v1 (PRD bagian 5, NFR-UX-04).
// Konten tetap tampil sesuai desain; label "Under development" muncul sebagai tooltip saat hover atau fokus.
import { useId, type MouseEvent, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import styles from "./lockedFeature.module.css";

type lockedFeatureProps = { children: ReactNode; className?: string };

// Klik ditahan di fase capture agar tidak pernah sampai ke kontrol di dalamnya.
const blockClick = (event: MouseEvent) => {
  event.preventDefault();
  event.stopPropagation();
};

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
