// Utilitas tampilan runtime yang dipakai onboarding, Home, AppBar, dan Settings.
import type { badgeTone } from "../components/statusBadge";
import type { runtimeModel, runtimeStatus } from "./tauriApi";

export const statusTone: Record<runtimeStatus, badgeTone> = {
  connected: "success",
  notFound: "neutral",
  error: "danger",
};

/** `http://127.0.0.1:505` menjadi `127.0.0.1:505`. */
export function hostOf(baseUrl: string): string {
  return baseUrl.replace(/^https?:\/\//, "");
}

/** Model tersimpan jika masih ada; selain itu model yang sedang dimuat, lalu model teruji, lalu model pertama. */
export function defaultModel(models: runtimeModel[], saved: string | null): string | null {
  const pick =
    models.find((model) => model.key === saved) ??
    models.find((model) => model.loadedContextLength !== null) ??
    models.find((model) => model.tested) ??
    models[0];
  return pick?.key ?? null;
}
