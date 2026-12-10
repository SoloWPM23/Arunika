// Tes antrian penyimpanan pengaturan runtime.
import { describe, expect, it, vi } from "vitest";
import { saveRuntimePatch } from "./runtime";
import type { runtimeSettings } from "./tauriApi";

// Tiruan tauriApi untuk pengaturan runtime.
const api = vi.hoisted(() => ({ saveRuntimeSettings: vi.fn() }));
vi.mock("./tauriApi", () => ({ tauriApi: api }));

// Pengaturan runtime contoh.
const base: runtimeSettings = {
  baseUrl: "http://127.0.0.1:505",
  chatModel: "qwen",
  embeddingModel: "nomic",
  contextWindow: 8192,
};

describe("saveRuntimePatch", () => {
  it("applies a quick second change on top of the first one instead of overwriting it", async () => {
    // Penyelesai penyimpanan pertama yang ditahan.
    let finishFirst: (settings: runtimeSettings) => void = () => {};
    api.saveRuntimeSettings
      .mockImplementationOnce(() => new Promise((resolve) => (finishFirst = resolve)))
      .mockImplementationOnce(async (settings: runtimeSettings) => settings);
    const first = saveRuntimePatch(base, { chatModel: "gemma" });
    const second = saveRuntimePatch(base, { contextWindow: 16384 });
    await vi.waitFor(() => expect(api.saveRuntimeSettings).toHaveBeenCalledTimes(1));
    finishFirst({ ...base, chatModel: "gemma" });
    expect(await first).toEqual({ ...base, chatModel: "gemma" });
    expect(await second).toEqual({ ...base, chatModel: "gemma", contextWindow: 16384 });
    expect(api.saveRuntimeSettings).toHaveBeenLastCalledWith({ ...base, chatModel: "gemma", contextWindow: 16384 }, false);
  });

  it("uses the caller's settings again once nothing is pending, and survives a failed save", async () => {
    api.saveRuntimeSettings.mockRejectedValueOnce("offline").mockImplementationOnce(async (settings: runtimeSettings) => settings);
    await expect(saveRuntimePatch(base, { chatModel: "broken" })).rejects.toBe("offline");
    const fresh = { ...base, chatModel: "llama" };
    expect(await saveRuntimePatch(fresh, { contextWindow: 4096 })).toEqual({ ...fresh, contextWindow: 4096 });
  });
});
