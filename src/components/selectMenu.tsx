// Dropdown pilihan teks bergaya pemilih model, dengan daftar popup dan navigasi keyboard.
import { Icon } from "./icon";
import { useListbox } from "./useListbox";
import styles from "./modelPicker.module.css";

type selectMenuProps<T extends string> = {
  label: string;
  options: { value: T; label: string }[];
  value: T;
  onChange: (value: T) => void;
  icon?: string;
};

// Dropdown berbentuk field dengan ikon di kiri dan centang pada pilihan aktif.
export function SelectMenu<T extends string>({ label, options, value, onChange, icon }: selectMenuProps<T>) {
  const selectedIndex = options.findIndex((option) => option.value === value);
  const selected = options[selectedIndex];
  const { open, setOpen, active, setActive, rootRef, listRef, optionId, show, choose, onTriggerKey, onListKey } = useListbox(
    options.length,
    selectedIndex,
    (index) => options[index].value !== value && onChange(options[index].value),
  );

  return (
    <div ref={rootRef} className={`${styles.root} ${styles.field}`}>
      <button
        type="button"
        className={styles.trigger}
        aria-label={label}
        aria-haspopup="listbox"
        aria-expanded={open}
        onClick={() => (open ? setOpen(false) : show())}
        onKeyDown={onTriggerKey}
      >
        {icon && <Icon name={icon} size={18} />}
        <span className={styles.value}>{selected?.label ?? value}</span>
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
          {options.map((option, index) => (
            <li
              key={option.value}
              id={`${optionId}-${index}`}
              role="option"
              aria-selected={option.value === value}
              className={index === active ? styles.optionActive : styles.option}
              onMouseEnter={() => setActive(index)}
              onClick={() => choose(index)}
            >
              <span className={styles.optionHeader}>
                <span className={styles.optionName}>{option.label}</span>
                {option.value === value && <Icon name="check" size={16} />}
              </span>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
