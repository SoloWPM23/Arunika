// Utilitas runtime untuk onboarding, Home, AppBar, dan Settings.
import type { badgeTone } from "../components/statusBadge";
import { tauriApi, type runtimeModel, type runtimeSettings, type runtimeStatus } from "./tauriApi";

// Warna badge untuk setiap status runtime.
export const statusTone: Record<runtimeStatus, badgeTone> = {
  connected: "success",
  notFound: "neutral",
  error: "danger",
};

// Menghapus skema dari URL runtime.
export function hostOf(baseUrl: string): string {
  return baseUrl.replace(/^https?:\/\//, "");
}

// Memilih model tersimpan, lalu yang sedang dimuat, lalu yang teruji, lalu yang pertama.
export function defaultModel(models: runtimeModel[], saved: string | null): string | null {
  const pick =
    models.find((model) => model.key === saved) ??
    models.find((model) => model.loadedContextLength !== null) ??
    models.find((model) => model.tested) ??
    models[0];
  return pick?.key ?? null;
}

// Antrian penyimpanan pengaturan runtime.
let queue: Promise<unknown> = Promise.resolve();
// Jumlah penyimpanan yang belum selesai.
let pending = 0;
// Pengaturan hasil penyimpanan terakhir selama antrian belum kosong.
let latest: runtimeSettings | null = null;

// Menyimpan patch secara berurutan di atas hasil penyimpanan sebelumnya.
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
