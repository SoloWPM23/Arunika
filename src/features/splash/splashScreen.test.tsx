// Tes splash screen.
import { act, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { startupProgress } from "../../lib/tauriApi";
import { SplashScreen } from "./splashScreen";

// Tiruan tauriApi untuk splash.
const api = vi.hoisted(() => ({
  getUiSettings: vi.fn(),
  getStartupProgress: vi.fn(),
  onStartupProgress: vi.fn(),
  showCurrentWindow: vi.fn(),
}));
vi.mock("../../lib/tauriApi", () => ({ tauriApi: api }));

// Pengirim progres startup, diisi saat tiruan onStartupProgress dipanggil.
let push: (progress: startupProgress) => void = () => {};
// Membuat progres startup contoh.
const progress = (extra: Partial<startupProgress>): startupProgress => ({
  step: "checking",
  modelName: null,
  completed: 0,
  total: 3,
  finished: false,
  issue: null,
  ...extra,
});

beforeEach(() => {
  vi.clearAllMocks();
  api.getUiSettings.mockResolvedValue({ language: "en", theme: "light" });
  api.showCurrentWindow.mockResolvedValue(undefined);
  api.onStartupProgress.mockImplementation(async (handler: (value: startupProgress) => void) => {
    push = handler;
    return () => {};
  });
});

describe("SplashScreen", () => {
  it("shows the current step and how many steps are done", async () => {
    api.getStartupProgress.mockResolvedValue(progress({ step: "loadingChat", modelName: "Gemma 4 E2B", completed: 1 }));
    render(<SplashScreen />);
    expect(await screen.findByText("Loading Gemma 4 E2B")).toBeInTheDocument();
    expect(screen.getByText("1 of 3")).toBeInTheDocument();
    act(() => push(progress({ step: "loadingEmbedding", modelName: "Nomic Embed Text v1.5", completed: 2 })));
    expect(screen.getByText("Loading Nomic Embed Text v1.5")).toBeInTheDocument();
    expect(screen.getByText("2 of 3")).toBeInTheDocument();
    await vi.waitFor(() => expect(api.showCurrentWindow).toHaveBeenCalled());
  });

  it("explains a failure before the main window opens", async () => {
    api.getStartupProgress.mockResolvedValue(progress({ step: "startingServer" }));
    render(<SplashScreen />);
    expect(await screen.findByText("Starting LM Studio")).toBeInTheDocument();
    const issue = { kind: "modelLoad" as const, model: "Gemma 4 E2B", detail: "Failed to load model." };
    act(() => push(progress({ step: "ready", completed: 3, finished: true, issue })));
    expect(screen.getByText("Could not load Gemma 4 E2B")).toBeInTheDocument();
    expect(screen.getByText("Opening Arunika")).toBeInTheDocument();
  });

  it("hides the step count when Arunika does not manage LM Studio", async () => {
    api.getStartupProgress.mockResolvedValue(progress({ total: 0 }));
    render(<SplashScreen />);
    expect(await screen.findByText("Checking setup")).toBeInTheDocument();
    expect(screen.queryByText(/of 0/)).not.toBeInTheDocument();
  });
});
