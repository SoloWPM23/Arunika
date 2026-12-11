// Tes overlay penutupan aplikasi.
import { act, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { shutdownStep } from "../../lib/tauriApi";
import { ShutdownGuard } from "./shutdownGuard";

// Tiruan tauriApi untuk overlay penutupan.
const api = vi.hoisted(() => ({ onShutdownProgress: vi.fn() }));
vi.mock("../../lib/tauriApi", () => ({ tauriApi: api }));

// Pengirim langkah penutupan, diisi saat tiruan onShutdownProgress dipanggil.
let push: (step: shutdownStep) => void = () => {};

beforeEach(() => {
  api.onShutdownProgress.mockImplementation(async (handler: (step: shutdownStep) => void) => {
    push = handler;
    return () => {};
  });
});

describe("ShutdownGuard", () => {
  it("shows nothing extra until Arunika starts closing", async () => {
    render(
      <ShutdownGuard>
        <button type="button">Ask</button>
      </ShutdownGuard>,
    );
    await act(async () => {});
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Ask" })).toBeInTheDocument();
  });

  it("shows the current step and blocks the app while closing", async () => {
    const { container } = render(
      <ShutdownGuard>
        <button type="button">Ask</button>
      </ShutdownGuard>,
    );
    await act(async () => {});
    act(() => push("releasingModels"));
    expect(screen.getByRole("status")).toHaveTextContent("Closing Arunika");
    expect(screen.getByRole("status")).toHaveTextContent("Releasing models in LM Studio");
    expect(container.querySelector("[inert]")).toContainElement(screen.getByText("Ask"));
    act(() => push("closingData"));
    expect(screen.getByRole("status")).toHaveTextContent("Saving your data");
  });
});
