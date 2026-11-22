// Utilitas tampilan runtime yang dipakai onboarding, Home, AppBar, dan Settings.
import type { badgeTone } from "../components/statusBadge";
import { tauriApi, type runtimeModel, type runtimeSettings, type runtimeStatus } from "./tauriApi";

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

// Simpanan pengaturan runtime dari AppBar dan Settings dijalankan berurutan. Selama masih ada simpanan
// yang berjalan, patch berikutnya diterapkan di atas hasil simpanan itu, bukan di atas pengaturan lama
// yang dipegang pemanggil, sehingga pilihan model tidak tertimpa oleh perubahan context yang cepat.
let queue: Promise<unknown> = Promise.resolve();
let pending = 0;
let latest: runtimeSettings | null = null;

export function saveRuntimePatch(base: runtimeSettings, patch: Partial<runtimeSettings>): Promise<runtimeSettings> {
  pending += 1;
  const run = queue.then(async () => {
    try {
      const saved = await tauriApi.saveRuntimeSettings({ ...(latest ?? base), ...patch }, false);
      latest = saved;
      return saved;
    } finally {
      pending -= 1;
      if (pending === 0) latest = null;
    }
  });
  queue = run.catch(() => {});
  return run;
}
