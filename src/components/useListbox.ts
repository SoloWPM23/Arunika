// Perilaku daftar popup bersama untuk dropdown: buka, tutup saat klik di luar, dan navigasi keyboard.
import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";

// Mengelola daftar popup dengan jumlah pilihan, indeks terpilih, dan aksi saat pilihan diambil.
export function useListbox(count: number, selectedIndex: number, onChoose: (index: number) => void, disabled = false) {
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(0);
  const rootRef = useRef<HTMLDivElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const optionId = useId();

  useEffect(() => {
    if (!open) return;
    listRef.current?.focus();
    // Menutup daftar saat klik di luar dropdown.
    const close = (event: MouseEvent) => {
      if (!rootRef.current?.contains(event.target as Node)) setOpen(false);
    };
    window.addEventListener("mousedown", close);
    return () => window.removeEventListener("mousedown", close);
  }, [open]);

  // Membuka daftar dengan pilihan terpilih sebagai sorotan awal.
  const show = () => {
    if (disabled || count === 0) return;
    setActive(Math.max(0, selectedIndex));
    setOpen(true);
  };

  // Menutup daftar lalu menjalankan aksi untuk pilihan.
  const choose = (index: number) => {
    setOpen(false);
    onChoose(index);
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
    if (event.key === "ArrowDown") setActive((index) => Math.min(count - 1, index + 1));
    else if (event.key === "ArrowUp") setActive((index) => Math.max(0, index - 1));
    else if (event.key === "Enter" || event.key === " ") choose(active);
    else if (event.key === "Escape" || event.key === "Tab") setOpen(false);
    else return;
    event.preventDefault();
  };

  return { open, setOpen, active, setActive, rootRef, listRef, optionId, show, choose, onTriggerKey, onListKey };
}
