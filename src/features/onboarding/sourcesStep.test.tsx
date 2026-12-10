// Tes langkah onboarding sumber pertama.
import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { SourcesStep } from "./sourcesStep";

// Tiruan tauriApi untuk langkah sumber.
const api = vi.hoisted(() => ({
  createNotebook: vi.fn(),
  addSourceFiles: vi.fn(),
  addPastedText: vi.fn(),
  pickSourceFiles: vi.fn(),
  completeOnboarding: vi.fn(),
  onFileDrag: vi.fn(),
}));
vi.mock("../../lib/tauriApi", () => ({ tauriApi: api }));

// Notebook contoh.
const notebook = { id: "nb1", title: "My first notebook", isPinned: false, sourceCount: 0, createdAt: 0, updatedAt: 0, lastOpenedAt: null };

beforeEach(() => {
  vi.clearAllMocks();
  api.onFileDrag.mockResolvedValue(() => {});
  api.completeOnboarding.mockResolvedValue(undefined);
  api.createNotebook.mockResolvedValue(notebook);
  api.pickSourceFiles.mockResolvedValue(["C:\\paper.pdf"]);
});

describe("SourcesStep", () => {
  it("can be skipped without creating a notebook (ONB-09)", async () => {
    const onFinished = vi.fn();
    render(<SourcesStep onBack={vi.fn()} onFinished={onFinished} />);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Skip for now" }));
    });
    expect(api.completeOnboarding).toHaveBeenCalled();
    expect(api.createNotebook).not.toHaveBeenCalled();
    expect(onFinished).toHaveBeenCalledWith(null);
  });

  it("creates the first notebook with the chosen sources", async () => {
    const onFinished = vi.fn();
    api.addSourceFiles.mockResolvedValue([{ fileName: "paper.pdf", status: "added", sourceId: "s1", message: null }]);
    render(<SourcesStep onBack={vi.fn()} onFinished={onFinished} />);
    expect(screen.getByRole("button", { name: "Create notebook" })).toBeDisabled();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: /Drop files here/ }));
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Create notebook" }));
    });
    expect(api.createNotebook).toHaveBeenCalledWith("My first notebook");
    expect(api.addSourceFiles).toHaveBeenCalledWith("nb1", ["C:\\paper.pdf"]);
    expect(api.completeOnboarding).toHaveBeenCalled();
    expect(onFinished).toHaveBeenCalledWith(notebook);
  });

  it("explains failed sources before continuing", async () => {
    const onFinished = vi.fn();
    api.addSourceFiles.mockResolvedValue([{ fileName: "scan.exe", status: "unsupported", sourceId: null, message: null }]);
    api.pickSourceFiles.mockResolvedValue(["C:\\scan.exe"]);
    render(<SourcesStep onBack={vi.fn()} onFinished={onFinished} />);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: /Drop files here/ }));
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Create notebook" }));
    });
    expect(screen.getByRole("alert")).toHaveTextContent('"scan.exe" is not a supported file type.');
    expect(onFinished).not.toHaveBeenCalled();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    });
    expect(onFinished).toHaveBeenCalledWith(notebook);
  });
});
