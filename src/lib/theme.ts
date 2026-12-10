// Tema UI: light, dark, atau mengikuti sistem.
// Pilihan tema pengguna.
export type themePreference = "light" | "dark" | "system";
// Tema yang benar-benar diterapkan.
export type resolvedTheme = "light" | "dark";

// Menentukan tema yang diterapkan dari pilihan pengguna dan tema sistem.
export function resolveTheme(preference: themePreference, systemPrefersDark: boolean): resolvedTheme {
  if (preference === "system") return systemPrefersDark ? "dark" : "light";
  return preference;
}

// Menerapkan tema ke atribut data-theme.
export function applyTheme(root: HTMLElement, theme: resolvedTheme): void {
  root.dataset.theme = theme;
}

// Memeriksa apakah sistem memakai tema gelap.
export function systemPrefersDark(): boolean {
  return window.matchMedia("(prefers-color-scheme: dark)").matches;
}
