// Tes daftar Notes dan editor catatan.
import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { note } from "../../lib/tauriApi";
import { citation } from "../chat/chatTestData";
import { noteExcerpt, NotesList } from "./notesList";
import { autosaveDelayMs, NoteView } from "./noteView";

// Tiruan tauriApi untuk catatan.
const api = vi.hoisted(() => ({
  createNote: vi.fn(),
  updateNote: vi.fn(),
  deleteNote: vi.fn(),
  convertNoteToSource: vi.fn(),
}));
vi.mock("../../lib/tauriApi", () => ({ tauriApi: api }));

// Membuat catatan manual contoh.
const written = (extra: Partial<note> = {}): note => ({
  id: "w1",
  notebookId: "n1",
  kind: "manual",
  title: "Reading plan",
  contentMarkdown: "## Week 1\n- **Chapter** Q4_K_M",
  originMessageId: null,
  createdAt: 1,
  updatedAt: 1,
  citations: [],
  ...extra,
});
// Saved response contoh beserta sitasinya.
const savedResponse = written({
  id: "s1",
  kind: "savedResponse",
  title: "How much memory?",
  contentMarkdown: "About 8 GB [1].",
  originMessageId: "a1",
  citations: [citation(1)],
});

// Memajukan timer sejauh jeda autosave.
const advance = () => act(async () => vi.advanceTimersByTime(autosaveDelayMs));

beforeEach(() => {
  vi.clearAllMocks();
  vi.useFakeTimers();
  api.createNote.mockResolvedValue(written({ id: "new1" }));
  api.updateNote.mockResolvedValue(written());
  api.deleteNote.mockResolvedValue(undefined);
});

afterEach(() => vi.useRealTimers());

describe("NotesList", () => {
  it("shows the kind, title, and a plain excerpt of each note", () => {
    const onOpen = vi.fn();
    render(<NotesList notes={[written(), savedResponse]} onOpen={onOpen} />);
    expect(screen.getByText("Written note")).toBeInTheDocument();
    expect(screen.getByText("Saved response")).toBeInTheDocument();
    expect(noteExcerpt(written())).toBe("Week 1 Chapter Q4_K_M");
    expect(noteExcerpt(savedResponse)).toBe("About 8 GB.");
    fireEvent.click(screen.getByRole("button", { name: "Open note How much memory?" }));
    expect(onOpen).toHaveBeenCalledWith("s1");
  });
});

describe("NoteView", () => {
  it("creates a new note once, then saves later edits to it (NTE-01)", async () => {
    render(<NoteView notebookId="n1" note={null} onClose={vi.fn()} onOpenCitation={vi.fn()} />);
    const body = screen.getByLabelText("Note");
    fireEvent.change(body, { target: { value: "First" } });
    fireEvent.change(body, { target: { value: "First line" } });
    await advance();
    expect(api.createNote).toHaveBeenCalledTimes(1);
    expect(api.createNote).toHaveBeenCalledWith("n1", "Untitled note", "First line");
    fireEvent.change(screen.getByLabelText("Note title"), { target: { value: "Plan" } });
    await advance();
    expect(api.updateNote).toHaveBeenCalledWith("new1", "Plan", "First line");
    expect(screen.getByRole("status")).toHaveTextContent("Saved");
  });

  it("writes pending changes when the note is closed", async () => {
    const onClose = vi.fn();
    render(<NoteView notebookId="n1" note={written()} onClose={onClose} onOpenCitation={vi.fn()} />);
    fireEvent.change(screen.getByLabelText("Note"), { target: { value: "Changed" } });
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Back to Studio" })));
    expect(api.updateNote).toHaveBeenCalledWith("w1", "Reading plan", "Changed");
    expect(onClose).toHaveBeenCalled();
  });

  it("shows a saved response read-only with working citations (NTE-02)", () => {
    const onOpenCitation = vi.fn();
    render(<NoteView notebookId="n1" note={savedResponse} onClose={vi.fn()} onOpenCitation={onOpenCitation} />);
    expect(screen.queryByLabelText("Note")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Open passage 1" }));
    expect(onOpenCitation).toHaveBeenCalledWith(citation(1));
  });

  it("converts a note to a source and reports duplicates (NTE-04)", async () => {
    api.convertNoteToSource.mockResolvedValueOnce({ fileName: "x", status: "added", sourceId: "src1", message: null });
    api.convertNoteToSource.mockResolvedValueOnce({ fileName: "x", status: "duplicate", sourceId: null, message: "Reading plan" });
    render(<NoteView notebookId="n1" note={written()} onClose={vi.fn()} onOpenCitation={vi.fn()} />);
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Convert to source" })));
    expect(api.convertNoteToSource).toHaveBeenCalledWith("w1");
    expect(screen.getByRole("status")).toHaveTextContent("Added to Sources.");
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Convert to source" })));
    expect(screen.getByRole("status")).toHaveTextContent('Already in Sources as "Reading plan".');
  });

  it("deletes only after confirming", async () => {
    const onClose = vi.fn();
    render(<NoteView notebookId="n1" note={written()} onClose={onClose} onOpenCitation={vi.fn()} />);
    fireEvent.click(screen.getByRole("button", { name: "Delete note" }));
    expect(api.deleteNote).not.toHaveBeenCalled();
    await act(async () => fireEvent.click(screen.getAllByRole("button", { name: "Delete note" }).at(-1)!));
    expect(api.deleteNote).toHaveBeenCalledWith("w1");
    expect(onClose).toHaveBeenCalled();
  });
});
