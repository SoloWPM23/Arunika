// Tes Settings bagian Models.
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { runtimeModel, runtimeOverview } from "../../lib/tauriApi";
import { ModelsSettings } from "./modelsSettings";

// Tiruan tauriApi untuk Settings Models.
const api = vi.hoisted(() => ({
  probeRuntimeUrl: vi.fn(),
  saveRuntimeSettings: vi.fn(),
  getRerankEnabled: vi.fn(),
  setRerankEnabled: vi.fn(),
}));
vi.mock("../../lib/tauriApi", () => ({ tauriApi: api }));

// Membuat model contoh.
const model = (key: string, kind: "llm" | "embedding", extra: Partial<runtimeModel> = {}): runtimeModel => ({
  key,
  displayName: key,
  kind,
  sizeBytes: 1_000_000_000,
  maxContextLength: 32768,
  loadedContextLength: null,
  loadedParallel: null,
  quantization: "Q4_K_M",
  paramsString: null,
  fit: kind === "llm" ? "fits" : null,
  tested: false,
  ...extra,
});

// Hasil deteksi runtime contoh.
const runtime: runtimeOverview = {
  baseUrl: "http://127.0.0.1:505",
  status: "connected",
  message: null,
  chatModels: [model("google/gemma-4-e2b", "llm", { loadedContextLength: 8192 }), model("llama", "llm")],
  embeddingModels: [model("nomic", "embedding"), model("bge", "embedding")],
  settings: { baseUrl: "http://127.0.0.1:505", chatModel: "google/gemma-4-e2b", embeddingModel: "nomic", contextWindow: 8192 },
};

beforeEach(() => {
  vi.clearAllMocks();
  api.saveRuntimeSettings.mockImplementation(async (settings) => settings);
  api.getRerankEnabled.mockResolvedValue(true);
  api.setRerankEnabled.mockImplementation(async (enabled) => enabled);
});

describe("ModelsSettings", () => {
  it("turns the reranker off and explains it in a tooltip", async () => {
    await act(async () => {
      render(<ModelsSettings runtime={runtime} onRuntimeChange={vi.fn()} />);
    });
    const toggle = screen.getByRole("switch", { name: "Rerank search results" });
    expect(toggle).toHaveAttribute("aria-checked", "true");
    expect(toggle).toHaveAccessibleDescription(/most relevant parts of your sources/);
    await act(async () => {
      fireEvent.click(toggle);
    });
    expect(api.setRerankEnabled).toHaveBeenCalledWith(false);
    expect(toggle).toHaveAttribute("aria-checked", "false");
  });

  it("shows the runtime, models and locked v2 rows", () => {
    render(<ModelsSettings runtime={runtime} onRuntimeChange={vi.fn()} />);
    expect(screen.getByText("Connected")).toBeInTheDocument();
    expect(screen.getByLabelText("LM Studio server URL")).toHaveValue("http://127.0.0.1:505");
    expect(screen.getByRole("button", { name: "Chat model" })).toHaveTextContent("google/gemma-4-e2b");
    for (const name of [/Ollama/, /Speech/, /Transcription/]) {
      expect(screen.getByRole("button", { name })).toHaveAttribute("aria-disabled", "true");
    }
  });

  it("saves a new chat model right away", async () => {
    const onRuntimeChange = vi.fn();
    render(<ModelsSettings runtime={runtime} onRuntimeChange={onRuntimeChange} />);
    fireEvent.click(screen.getByRole("button", { name: "Chat model" }));
    await act(async () => {
      fireEvent.click(screen.getByRole("option", { name: /llama/ }));
    });
    expect(api.saveRuntimeSettings).toHaveBeenCalledWith({ ...runtime.settings, chatModel: "llama" }, false);
    expect(onRuntimeChange).toHaveBeenCalledWith({ ...runtime, settings: { ...runtime.settings, chatModel: "llama" } });
  });

  it("asks before changing the embedding model (SET-03)", async () => {
    render(<ModelsSettings runtime={runtime} onRuntimeChange={vi.fn()} />);
    fireEvent.click(screen.getByRole("button", { name: "Embedding model" }));
    fireEvent.click(screen.getByRole("option", { name: /bge/ }));
    const dialog = screen.getByRole("dialog", { name: "Change embedding model?" });
    fireEvent.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(api.saveRuntimeSettings).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Embedding model" }));
    fireEvent.click(screen.getByRole("option", { name: /bge/ }));
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Change model" }));
    });
    expect(api.saveRuntimeSettings).toHaveBeenCalledWith({ ...runtime.settings, embeddingModel: "bge" }, false);
  });

  it("limits the context window to what the loaded model allows (SET-04)", async () => {
    render(<ModelsSettings runtime={runtime} onRuntimeChange={vi.fn()} />);
    expect(screen.getByRole("radio", { name: "16K" })).toBeDisabled();
    expect(screen.getByRole("radio", { name: "8K" })).toBeChecked();
    expect(screen.getByText(/allows up to 8,192 tokens/)).toBeInTheDocument();
    await act(async () => {
      fireEvent.click(screen.getByRole("radio", { name: "4K" }));
    });
    expect(api.saveRuntimeSettings).toHaveBeenCalledWith({ ...runtime.settings, contextWindow: 4096 }, false);
  });

  it("checks a new URL and saves it once LM Studio answers there", async () => {
    const onRuntimeChange = vi.fn();
    const moved = { ...runtime, baseUrl: "http://192.168.1.5:1234" };
    api.probeRuntimeUrl.mockResolvedValue(moved);
    render(<ModelsSettings runtime={runtime} onRuntimeChange={onRuntimeChange} />);
    fireEvent.change(screen.getByLabelText("LM Studio server URL"), { target: { value: "192.168.1.5:1234" } });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    });
    expect(api.probeRuntimeUrl).toHaveBeenCalledWith("192.168.1.5:1234");
    expect(api.saveRuntimeSettings).toHaveBeenCalledWith(
      { ...runtime.settings, baseUrl: "http://192.168.1.5:1234" },
      false,
    );
  });

  it("shows why a URL is rejected", async () => {
    api.probeRuntimeUrl.mockRejectedValue("the runtime must run on this computer or the local network");
    render(<ModelsSettings runtime={runtime} onRuntimeChange={vi.fn()} />);
    fireEvent.change(screen.getByLabelText("LM Studio server URL"), { target: { value: "8.8.8.8" } });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    });
    expect(screen.getByRole("alert")).toHaveTextContent("local network");
    expect(api.saveRuntimeSettings).not.toHaveBeenCalled();
  });
});
