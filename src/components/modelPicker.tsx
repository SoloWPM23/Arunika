// Pemilih model dengan daftar popup, penanda kecocokan memori, dan navigasi keyboard.
import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import { formatBytes } from "../lib/format";
import type { modelFit, runtimeModel } from "../lib/tauriApi";
import { Icon } from "./icon";
import { StatusBadge, type badgeTone } from "./statusBadge";
import styles from "./modelPicker.module.css";

// Warna badge untuk setiap penanda kecocokan.
const fitTone: Record<modelFit, badgeTone> = { fits: "success", tight: "warning", tooLarge: "danger" };

type modelPickerProps = {
  label: string;
  models: runtimeModel[];
  value: string | null;
  onChange: (key: string) => void;
  disabled?: boolean;
  variant?: "pill" | "field";
  icon?: string;
  runtimeLabel?: string;
  connected?: boolean;
};

// Pemilih model berbentuk pill atau field.
export function ModelPicker({
  label,
  models,
  value,
  onChange,
  disabled,
  variant = "pill",
  icon,
  runtimeLabel,
  connected = true,
}: modelPickerProps) {
  const { t, i18n } = useTranslation();
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(0);
  const rootRef = useRef<HTMLDivElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const optionId = useId();
  const selected = models.find((model) => model.key === value);

  useEffect(() => {
    if (!open) return;
    listRef.current?.focus();
    // Menutup daftar saat klik di luar pemilih.
    const close = (event: MouseEvent) => {
      if (!rootRef.current?.contains(event.target as Node)) setOpen(false);
    };
    window.addEventListener("mousedown", close);
    return () => window.removeEventListener("mousedown", close);
  }, [open]);

  // Membuka daftar dengan model terpilih sebagai pilihan aktif.
  const show = () => {
    if (disabled || models.length === 0) return;
    setActive(Math.max(0, models.findIndex((model) => model.key === value)));
    setOpen(true);
  };

  // Menutup daftar dan melaporkan model baru jika berbeda.
  const choose = (key: string) => {
    setOpen(false);
    if (key !== value) onChange(key);
  };

  // Membuka daftar dengan panah atas atau bawah.
  const onTriggerKey = (event: KeyboardEvent) => {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      show();
    }
  };

  // Navigasi daftar dengan panah, Enter, spasi, Escape, dan Tab.
  const onListKey = (event: KeyboardEvent) => {
    if (event.key === "ArrowDown") setActive((index) => Math.min(models.length - 1, index + 1));
    else if (event.key === "ArrowUp") setActive((index) => Math.max(0, index - 1));
    else if (event.key === "Enter" || event.key === " ") choose(models[active].key);
    else if (event.key === "Escape" || event.key === "Tab") setOpen(false);
    else return;
    event.preventDefault();
  };

  // Menyusun keterangan ukuran dan kuantisasi model.
  const meta = (model: runtimeModel) =>
    model.quantization
      ? t("runtime.modelMeta", { size: formatBytes(model.sizeBytes, i18n.language), quantization: model.quantization })
      : formatBytes(model.sizeBytes, i18n.language);

  return (
    <div ref={rootRef} className={`${styles.root} ${styles[variant]}`}>
      <button
        type="button"
        className={styles.trigger}
        aria-label={label}
        aria-haspopup="listbox"
        aria-expanded={open}
        disabled={disabled}
        onClick={() => (open ? setOpen(false) : show())}
        onKeyDown={onTriggerKey}
      >
        {variant === "pill" ? (
          <span className={connected ? styles.dotOn : styles.dotOff} aria-hidden="true" />
        ) : (
          icon && <Icon name={icon} size={18} />
        )}
        <span className={styles.value}>{selected?.displayName ?? value ?? t("runtime.selectModel")}</span>
        {variant === "field" && selected && <span className={styles.meta}>{meta(selected)}</span>}
        {variant === "pill" && runtimeLabel && <span className={styles.runtime}>{runtimeLabel}</span>}
        <span className={styles.chevron}>
          <Icon name="chevronDown" size={16} />
        </span>
      </button>
      {open && (
        <ul
          ref={listRef}
          role="listbox"
          aria-label={label}
          aria-activedescendant={`${optionId}-${active}`}
          tabIndex={-1}
          className={styles.list}
          onKeyDown={onListKey}
        >
          {models.map((model, index) => (
            <li
              key={model.key}
              id={`${optionId}-${index}`}
              role="option"
              aria-selected={model.key === value}
              className={index === active ? styles.optionActive : styles.option}
              onMouseEnter={() => setActive(index)}
              onClick={() => choose(model.key)}
            >
              <span className={styles.optionHeader}>
                <span className={styles.optionName}>{model.displayName}</span>
                {model.key === value && <Icon name="check" size={16} />}
              </span>
              <span className={styles.optionMeta}>
                {meta(model)}
                {model.loadedContextLength !== null && ` · ${t("runtime.loaded")}`}
              </span>
              {(model.fit || model.tested) && (
                <span className={styles.optionBadges}>
                  {model.fit && <StatusBadge tone={fitTone[model.fit]} label={t(`runtime.fit.${model.fit}`)} />}
                  {model.tested && <StatusBadge tone="neutral" label={t("runtime.tested")} />}
                </span>
              )}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
