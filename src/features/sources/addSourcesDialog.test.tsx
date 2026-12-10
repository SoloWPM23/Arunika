// Tes dialog Add sources.
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { AddSourcesDialog } from "./addSourcesDialog";

// Tiruan tauriApi untuk dialog Add sources.
const api = vi.hoisted(() => ({
  getSourceCapacity: vi.fn(),
  pickSourceFiles: vi.fn(),
  addSourceFiles: vi.fn(),
  addPastedText: vi.fn(),
  onFileDrag: vi.fn(),
}));
vi.mock("../../lib/tauriApi", () => ({ tauriApi: api }));

// Pemicu drop file, diisi saat tiruan onFileDrop dipanggil.
let dropFiles: (paths: string[]) => void = () => {};

beforeEach(() => {
  vi.clearAllMocks();
  api.getSourceCapacity.mockResolvedValue({ count: 8, max: 300, freeDiskBytes: 41_000_000_000 });
  api.onFileDrag.mockImplementation(async (handlers: { onDrop: (paths: string[]) => void }) => {
    dropFiles = handlers.onDrop;
    return () => {};
  });
});

describe("AddSourcesDialog", () => {
  it("shows the source count and free disk space (SRC-16) and locks v2 options (SRC-03)", async () => {
    render(<AddSourcesDialog notebookId="n1" onClose={vi.fn()} />);
    expect(await screen.findByText("8 of 300 sources · 41 GB free on disk")).toBeInTheDocument();
    for (const name of [/Discover in my library/, /Watch a folder/, /Website/, /YouTube/, /Record audio/]) {
      expect(screen.getByRole("button", { name })).toHaveAttribute("aria-disabled", "true");
    }
    expect(screen.getByRole("button", { name: "Add sources" })).toBeDisabled();
  });

  it("queues browsed and dropped files, then adds them together", async () => {
    const onClose = vi.fn();
    api.pickSourceFiles.mockResolvedValue(["C:\\docs\\paper.pdf"]);
    api.addSourceFiles.mockResolvedValue([
      { fileName: "paper.pdf", status: "added", sourceId: "s1", message: null },
      { fileName: "notes.md", status: "added", sourceId: "s2", message: null },
    ]);
    render(<AddSourcesDialog notebookId="n1" onClose={onClose} />);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: /Drop files here/ }));
    });
    await waitFor(() => expect(api.onFileDrag).toHaveBeenCalled());
    act(() => dropFiles(["C:\\docs\\notes.md", "C:\\docs\\paper.pdf"]));
    expect(screen.getByText("paper.pdf")).toBeInTheDocument();
    expect(screen.getByText("notes.md")).toBeInTheDocument();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Add sources" }));
    });
    expect(api.addSourceFiles).toHaveBeenCalledWith("n1", ["C:\\docs\\paper.pdf", "C:\\docs\\notes.md"]);
    expect(onClose).toHaveBeenCalled();
  });

  it("can remove a queued file before adding", async () => {
    api.pickSourceFiles.mockResolvedValue(["C:\\a.pdf"]);
    render(<AddSourcesDialog notebookId="n1" onClose={vi.fn()} />);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: /Drop files here/ }));
    });
    fireEvent.click(screen.getByRole("button", { name: "Remove a.pdf" }));
    expect(screen.queryByText("a.pdf")).not.toBeInTheDocument();
  });

  it("explains duplicates and keeps the dialog open (SRC-05)", async () => {
    const onClose = vi.fn();
    api.pickSourceFiles.mockResolvedValue(["C:\\a.pdf"]);
    api.addSourceFiles.mockResolvedValue([{ fileName: "a.pdf", status: "duplicate", sourceId: null, message: "Paper.pdf" }]);
    render(<AddSourcesDialog notebookId="n1" onClose={onClose} />);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: /Drop files here/ }));
    });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Add sources" }));
    });
    expect(screen.getByRole("alert")).toHaveTextContent('"a.pdf" is already in this notebook as "Paper.pdf".');
    expect(onClose).not.toHaveBeenCalled();
    expect(screen.queryByRole("button", { name: "Remove a.pdf" })).not.toBeInTheDocument();
  });

  it("adds pasted text with its title (SRC-02)", async () => {
    api.addPastedText.mockResolvedValue({ fileName: "Meeting", status: "added", sourceId: "s3", message: null });
    render(<AddSourcesDialog notebookId="n1" onClose={vi.fn()} />);
    fireEvent.click(screen.getByRole("button", { name: /Paste text/ }));
    fireEvent.change(screen.getByLabelText("Title"), { target: { value: "Meeting" } });
    fireEvent.change(screen.getByLabelText("Text"), { target: { value: "Decisions from today." } });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Add sources" }));
    });
    expect(api.addPastedText).toHaveBeenCalledWith("n1", "Meeting", "Decisions from today.");
    expect(api.addSourceFiles).not.toHaveBeenCalled();
  });
});
