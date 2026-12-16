// Tes modal Share & export dan dialog import.
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { archiveProgress, notebookSummary } from "../../lib/tauriApi";
import { ImportDialog } from "./importDialog";
import { ShareDialog } from "./shareDialog";

// Tiruan tauriApi untuk export dan import.
const api = vi.hoisted(() => ({
  getExportEstimate: vi.fn(),
  exportNotebook: vi.fn(),
  inspectArchive: vi.fn(),
  importNotebook: vi.fn(),
}));
vi.mock("../../lib/tauriApi", () => ({ tauriApi: api }));

// Notebook contoh.
const notebook: notebookSummary = {
  id: "n1",
  title: "Research",
  isPinned: false,
  sourceCount: 3,
  createdAt: 0,
  updatedAt: 0,
  lastOpenedAt: null,
};

// Ringkasan arsip contoh.
const info = (exists: boolean) => ({
  notebookId: "n1",
  notebookTitle: "Research",
  exists,
  counts: { sources: 3, chunks: 40, notes: 1, studioOutputs: 2 },
});

beforeEach(() => {
  vi.clearAllMocks();
  api.getExportEstimate.mockResolvedValue({ baseBytes: 186_000_000, indexBytes: 142_000_000 });
  api.exportNotebook.mockResolvedValue("export1");
  api.importNotebook.mockResolvedValue("import2");
});

describe("ShareDialog", () => {
  it("shows the size, adds the index size, and exports with the chosen option", async () => {
    const { rerender } = render(<ShareDialog notebook={notebook} tasks={{}} onClose={vi.fn()} />);
    expect(await screen.findByText("Sources, notes and Studio outputs in one file · 186 MB")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("switch", { name: "Include search index" }));
    expect(screen.getByText("Sources, notes and Studio outputs in one file · 328 MB")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Export" }));
    await waitFor(() => expect(api.exportNotebook).toHaveBeenCalledWith("n1", true));
    const running: archiveProgress = { taskId: "export1", operation: "export", status: "running", path: "C:\\out\\Research.arunika", progress: 0.4 };
    rerender(<ShareDialog notebook={notebook} tasks={{ export1: running }} onClose={vi.fn()} />);
    expect(screen.getByRole("progressbar", { name: "Exporting" })).toHaveAttribute("aria-valuenow", "40");
    expect(screen.getByRole("button", { name: "Export" })).toBeDisabled();
    rerender(<ShareDialog notebook={notebook} tasks={{ export1: { ...running, status: "done" } }} onClose={vi.fn()} />);
    expect(screen.getByText("Saved to C:\\out\\Research.arunika")).toBeInTheDocument();
  });

  it("keeps Markdown notes and local network sharing locked", async () => {
    render(<ShareDialog notebook={notebook} tasks={{}} onClose={vi.fn()} />);
    await screen.findByText(/186 MB/);
    expect(screen.getAllByText("Under development")).toHaveLength(2);
  });

  it("warns that anyone with the file can read the notebook", async () => {
    render(<ShareDialog notebook={notebook} tasks={{}} onClose={vi.fn()} />);
    expect(await screen.findByText(/Anyone who has it can read the whole notebook/)).toBeInTheDocument();
  });
});

describe("ImportDialog", () => {
  it("imports a new notebook right away and offers to open it", async () => {
    api.inspectArchive.mockResolvedValue(info(false));
    const onOpen = vi.fn();
    const path = "C:\\in\\Research.arunika";
    const { rerender } = render(<ImportDialog path={path} tasks={{}} onClose={vi.fn()} onOpenNotebook={onOpen} />);
    await waitFor(() => expect(api.importNotebook).toHaveBeenCalledWith(path, "new"));
    const earlier: archiveProgress = { taskId: "import1", operation: "import", status: "done", path, notebookId: "old" };
    rerender(<ImportDialog path={path} tasks={{ import1: earlier }} onClose={vi.fn()} onOpenNotebook={onOpen} />);
    expect(screen.queryByRole("button", { name: "Open" })).not.toBeInTheDocument();
    const done: archiveProgress = { taskId: "import2", operation: "import", status: "done", path, notebookId: "n1" };
    rerender(<ImportDialog path={path} tasks={{ import1: earlier, import2: done }} onClose={vi.fn()} onOpenNotebook={onOpen} />);
    fireEvent.click(screen.getByRole("button", { name: "Open" }));
    expect(onOpen).toHaveBeenCalledWith("n1");
  });

  it("asks before replacing a notebook that already exists", async () => {
    api.inspectArchive.mockResolvedValue(info(true));
    render(<ImportDialog path={"C:\\in\\Research.arunika"} tasks={{}} onClose={vi.fn()} onOpenNotebook={vi.fn()} />);
    expect(await screen.findByText(/deletes the chat history and study progress/)).toBeInTheDocument();
    expect(api.importNotebook).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Import as copy" }));
    await waitFor(() => expect(api.importNotebook).toHaveBeenCalledWith("C:\\in\\Research.arunika", "copy"));
  });

  it("explains why a file was rejected", async () => {
    api.inspectArchive.mockRejectedValue("checksumMismatch");
    render(<ImportDialog path={"C:\\in\\bad.arunika"} tasks={{}} onClose={vi.fn()} onOpenNotebook={vi.fn()} />);
    expect(await screen.findByRole("alert")).toHaveTextContent("This file is damaged or was changed after export.");
  });
});
