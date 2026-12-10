// Tes daftar sumber.
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { SourceList } from "./sourceList";
import { source } from "./sourceTestData";

// Tiruan tauriApi untuk daftar sumber.
const api = vi.hoisted(() => ({
  setSourcesSelected: vi.fn(),
  renameSource: vi.fn(),
  deleteSource: vi.fn(),
  retrySource: vi.fn(),
}));
vi.mock("../../lib/tauriApi", () => ({ tauriApi: api }));

beforeEach(() => {
  vi.clearAllMocks();
  for (const fn of Object.values(api)) fn.mockResolvedValue(undefined);
});

// Menampilkan SourceList dengan sumber contoh.
const renderList = (sources = [source("a"), source("b", { isSelected: false })], onOpen = vi.fn()) =>
  render(
    <SourceList notebookId="n1" sources={sources} embeddingModel="nomic" onOpenSource={onOpen} onError={vi.fn()} />,
  );

describe("SourceList", () => {
  it("selects sources one by one or all at once (SRC-12)", () => {
    renderList();
    const selectAll = screen.getByRole("checkbox", { name: "Select all sources" }) as HTMLInputElement;
    expect(selectAll.checked).toBe(false);
    expect(selectAll.indeterminate).toBe(true);
    fireEvent.click(selectAll);
    expect(api.setSourcesSelected).toHaveBeenCalledWith("n1", ["a", "b"], true);
    fireEvent.click(screen.getByRole("checkbox", { name: "b.pdf" }));
    expect(api.setSourcesSelected).toHaveBeenCalledWith("n1", ["b"], true);
  });

  it("locks the checkbox until a source is ready", () => {
    renderList([source("a"), source("b", { status: "embedding", progress: 0.4 }), source("c", { status: "failed" })]);
    expect(screen.getByRole("checkbox", { name: "a.pdf" })).toBeEnabled();
    expect(screen.getByRole("checkbox", { name: "b.pdf" })).toBeDisabled();
    expect(screen.getByRole("checkbox", { name: "c.pdf" })).not.toBeChecked();
    expect(screen.getByRole("checkbox", { name: "c.pdf" })).toBeDisabled();
    const selectAll = screen.getByRole("checkbox", { name: "Select all sources" }) as HTMLInputElement;
    expect(selectAll.checked).toBe(true);
    fireEvent.click(selectAll);
    expect(api.setSourcesSelected).toHaveBeenCalledWith("n1", ["a"], false);
  });

  it("shows progress for active sources and the embedding model (SRC-06)", () => {
    renderList([source("a", { status: "embedding", progress: 0.42 })]);
    expect(screen.getByText("Indexing · 42%")).toBeInTheDocument();
    expect(screen.getByText('Indexing "a.pdf" · 42%')).toBeInTheDocument();
    expect(screen.getByText("Embeddings: nomic")).toBeInTheDocument();
  });

  it("explains failures and offers Retry (SRC-17)", () => {
    renderList([source("a", { status: "failed", errorKind: "unsupportedContent" })]);
    expect(screen.getByText(/Scanned PDFs are not supported yet/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Actions for a.pdf" }));
    fireEvent.click(screen.getByRole("menuitem", { name: /Retry/ }));
    expect(api.retrySource).toHaveBeenCalledWith("a");
  });

  it("opens a source when its row is clicked", () => {
    const onOpen = vi.fn();
    renderList(undefined, onOpen);
    fireEvent.click(screen.getByText("a.pdf"));
    expect(onOpen).toHaveBeenCalledWith("a");
  });

  it("renames through a dialog", async () => {
    renderList();
    fireEvent.click(screen.getByRole("button", { name: "Actions for a.pdf" }));
    fireEvent.click(screen.getByRole("menuitem", { name: /Rename/ }));
    fireEvent.change(screen.getByLabelText("Source title"), { target: { value: "Better" } });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Save" }));
    });
    expect(api.renameSource).toHaveBeenCalledWith("a", "Better");
  });

  it("asks before deleting permanently (SRC-15)", async () => {
    renderList();
    fireEvent.click(screen.getByRole("button", { name: "Actions for a.pdf" }));
    fireEvent.click(screen.getByRole("menuitem", { name: /Delete/ }));
    const dialog = screen.getByRole("dialog", { name: "Delete source?" });
    expect(api.deleteSource).not.toHaveBeenCalled();
    await act(async () => {
      fireEvent.click(within(dialog).getByRole("button", { name: /Delete/ }));
    });
    expect(api.deleteSource).toHaveBeenCalledWith("a");
  });
});
