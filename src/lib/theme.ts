// Tema UI: light, dark, atau mengikuti sistem (SET-08).

export type themePreference = "light" | "dark" | "system";
export type resolvedTheme = "light" | "dark";

export function resolveTheme(preference: themePreference, systemPrefersDark: boolean): resolvedTheme {
  if (preference === "system") return systemPrefersDark ? "dark" : "light";
  return preference;
}

export function applyTheme(root: HTMLElement, theme: resolvedTheme): void {
  root.dataset.theme = theme;
}

export function systemPrefersDark(): boolean {
  return window.matchMedia("(prefers-color-scheme: dark)").matches;
}
