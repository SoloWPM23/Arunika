// Tes langkah onboarding pemilihan model.
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { runtimeModel, runtimeOverview } from "../../lib/tauriApi";
import { ModelStep } from "./modelStep";

// Tiruan tauriApi untuk langkah model.
const api = vi.hoisted(() => ({ detectRuntime: vi.fn(), saveRuntimeSettings: vi.fn(), startRuntimeServer: vi.fn() }));
vi.mock("../../lib/tauriApi", () => ({ tauriApi: api }));

// Membuat model contoh.
const model = (key: string, kind: "llm" | "embedding", extra: Partial<runtimeModel> = {}): runtimeModel => ({
  key,
  displayName: key,
  kind,
  sizeBytes: 1_000_000_000,
  maxContextLength: 8192,
  loadedContextLength: null,
  loadedParallel: null,
  quantization: "Q4_K_M",
  paramsString: null,
  fit: kind === "llm" ? "fits" : null,
  tested: false,
  ...extra,
});

// Membuat hasil deteksi runtime contoh.
const overview = (extra: Partial<runtimeOverview> = {}): runtimeOverview => ({
  baseUrl: "http://127.0.0.1:505",
  status: "connected",
  message: null,
  chatModels: [model("qwen-coder", "llm"), model("google/gemma-4-e2b", "llm", { loadedContextLength: 131072 })],
  embeddingModels: [model("text-embedding-nomic-embed-text-v1.5", "embedding")],
  settings: { baseUrl: null, chatModel: null, embeddingModel: null, contextWindow: 8192 },
  ...extra,
});

beforeEach(() => {
  vi.clearAllMocks();
  api.saveRuntimeSettings.mockImplementation(async (settings) => settings);
});

afterEach(() => {
  vi.useRealTimers();
});

describe("ModelStep", () => {
  it("shows the connected runtime and preselects the loaded chat model", async () => {
    api.detectRuntime.mockResolvedValue(overview());
    render(<ModelStep onBack={vi.fn()} onFinished={vi.fn()} />);
    expect(await screen.findByText("Connected")).toBeInTheDocument();
    expect(screen.getByText("127.0.0.1:505 · 3 models installed")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Chat model" })).toHaveTextContent("google/gemma-4-e2b");
    expect(screen.getByRole("button", { name: /Embedding model/ })).toHaveTextContent("nomic");
  });

  it("saves the choice and moves on to the sources step on Continue", async () => {
    api.detectRuntime.mockResolvedValue(overview());
    const onFinished = vi.fn();
    render(<ModelStep onBack={vi.fn()} onFinished={onFinished} />);
    await screen.findByText("Connected");
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    });
    expect(api.saveRuntimeSettings).toHaveBeenCalledWith(
      {
        baseUrl: "http://127.0.0.1:505",
        chatModel: "google/gemma-4-e2b",
        embeddingModel: "text-embedding-nomic-embed-text-v1.5",
        contextWindow: 8192,
      },
      false,
    );
    expect(onFinished).toHaveBeenCalled();
  });

  it("blocks Continue and explains when no embedding model exists (ONB-08)", async () => {
    api.detectRuntime.mockResolvedValue(overview({ embeddingModels: [] }));
    render(<ModelStep onBack={vi.fn()} onFinished={vi.fn()} />);
    expect(await screen.findByText(/No embedding model found/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Continue" })).toBeDisabled();
  });

  it("starts the LM Studio server once and lists models when it answers (ONB-06)", async () => {
    api.startRuntimeServer.mockResolvedValue(true);
    api.detectRuntime.mockResolvedValueOnce(overview({ status: "notFound", chatModels: [], embeddingModels: [] })).mockResolvedValue(overview());
    render(<ModelStep onBack={vi.fn()} onFinished={vi.fn()} />);
    expect(await screen.findByText("Connected")).toBeInTheDocument();
    expect(api.startRuntimeServer).toHaveBeenCalledTimes(1);
    expect(api.detectRuntime).toHaveBeenCalledTimes(2);
  });

  it("shows a short instruction and checks again every 5 seconds when LM Studio is not found (ONB-06)", async () => {
    vi.useFakeTimers();
    api.startRuntimeServer.mockResolvedValue(false);
    api.detectRuntime.mockResolvedValue(overview({ status: "notFound", chatModels: [], embeddingModels: [] }));
    render(<ModelStep onBack={vi.fn()} onFinished={vi.fn()} />);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(screen.getByText("Not found")).toBeInTheDocument();
    expect(screen.getByText("Open LM Studio to continue.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Continue" })).toBeDisabled();
    expect(api.detectRuntime).toHaveBeenCalledTimes(1);
    api.detectRuntime.mockResolvedValue(overview());
    await act(async () => {
      await vi.advanceTimersByTimeAsync(5000);
    });
    expect(api.detectRuntime).toHaveBeenCalledTimes(2);
    expect(screen.getByText("Connected")).toBeInTheDocument();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(10_000);
    });
    expect(api.detectRuntime).toHaveBeenCalledTimes(2);
  });

  it("keeps Ollama locked with the Under development label (ONB-04)", async () => {
    api.detectRuntime.mockResolvedValue(overview());
    render(<ModelStep onBack={vi.fn()} onFinished={vi.fn()} />);
    await screen.findByText("Connected");
    const ollama = screen.getByRole("button", { name: /Ollama/ });
    expect(ollama).toHaveAttribute("aria-disabled", "true");
    expect(ollama).toHaveAccessibleName(/Under development/);
  });

  it("reports save errors", async () => {
    api.detectRuntime.mockResolvedValue(overview());
    api.saveRuntimeSettings.mockRejectedValue("disk full");
    render(<ModelStep onBack={vi.fn()} onFinished={vi.fn()} />);
    await screen.findByText("Connected");
    fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent("disk full"));
  });
});
