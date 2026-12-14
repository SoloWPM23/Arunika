// Tes layar Home.
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { notebookSummary, runtimeOverview } from "../../lib/tauriApi";
import { HomeScreen } from "./homeScreen";

// Tiruan tauriApi untuk Home.
const api = vi.hoisted(() => ({
  listNotebooks: vi.fn(),
  getLibraryStats: vi.fn(),
  createNotebook: vi.fn(),
  openNotebook: vi.fn(),
  renameNotebook: vi.fn(),
  setNotebookPinned: vi.fn(),
  deleteNotebook: vi.fn(),
}));
vi.mock("../../lib/tauriApi", () => ({ tauriApi: api }));

// Membuat ringkasan notebook contoh.
const notebook = (id: string, title: string, extra: Partial<notebookSummary> = {}): notebookSummary => ({
  id,
  title,
  isPinned: false,
  sourceCount: 0,
  createdAt: Date.now(),
  updatedAt: Date.now(),
  lastOpenedAt: null,
  ...extra,
});

beforeEach(() => {
  vi.clearAllMocks();
  api.listNotebooks.mockResolvedValue([notebook("a", "Thesis", { sourceCount: 14 }), notebook("b", "Podcast")]);
  api.getLibraryStats.mockResolvedValue({ notebookCount: 2, sourceCount: 14, dataBytes: 1_200_000_000 });
});

describe("HomeScreen", () => {
  it("shows notebooks, source counts and library stats", async () => {
    render(<HomeScreen runtime={null} onManageModels={vi.fn()} onShare={vi.fn()} onImport={vi.fn()} libraryVersion={0} onOpenNotebook={vi.fn()} />);
    expect(await screen.findByText("Thesis")).toBeInTheDocument();
    expect(screen.getByText("14 sources · Edited today")).toBeInTheDocument();
    expect(screen.getByText("0 sources · Edited today")).toBeInTheDocument();
    expect(screen.getByText("Stored on this device · 14 sources · 1.2 GB")).toBeInTheDocument();
    expect(api.listNotebooks).toHaveBeenCalledWith("", "recent");
  });

  it("requests the selected sort and search", async () => {
    render(<HomeScreen runtime={null} onManageModels={vi.fn()} onShare={vi.fn()} onImport={vi.fn()} libraryVersion={0} onOpenNotebook={vi.fn()} />);
    await screen.findByText("Thesis");
    fireEvent.click(screen.getByRole("tab", { name: "Pinned" }));
    await waitFor(() => expect(api.listNotebooks).toHaveBeenLastCalledWith("", "pinned"));
    fireEvent.change(screen.getByRole("searchbox"), { target: { value: "the" } });
    await waitFor(() => expect(api.listNotebooks).toHaveBeenLastCalledWith("the", "pinned"));
  });

  it("creates an untitled notebook and opens it", async () => {
    const onOpen = vi.fn();
    const created = notebook("c", "Untitled notebook");
    api.createNotebook.mockResolvedValue(created);
    render(<HomeScreen runtime={null} onManageModels={vi.fn()} onShare={vi.fn()} onImport={vi.fn()} libraryVersion={0} onOpenNotebook={onOpen} />);
    await screen.findByText("Thesis");
    fireEvent.click(screen.getAllByRole("button", { name: /New notebook/ })[0]);
    await waitFor(() => expect(onOpen).toHaveBeenCalledWith(created));
    expect(api.createNotebook).toHaveBeenCalledWith("Untitled notebook");
  });

  it("asks for confirmation before deleting", async () => {
    api.deleteNotebook.mockResolvedValue(undefined);
    render(<HomeScreen runtime={null} onManageModels={vi.fn()} onShare={vi.fn()} onImport={vi.fn()} libraryVersion={0} onOpenNotebook={vi.fn()} />);
    await screen.findByText("Thesis");
    fireEvent.click(screen.getByRole("button", { name: "Actions for Thesis" }));
    fireEvent.click(screen.getByRole("menuitem", { name: /Delete/ }));
    const dialog = screen.getByRole("dialog", { name: "Delete notebook?" });
    expect(api.deleteNotebook).not.toHaveBeenCalled();
    await act(async () => {
      fireEvent.click(within(dialog).getByRole("button", { name: /Delete/ }));
    });
    expect(api.deleteNotebook).toHaveBeenCalledWith("a");
  });

  it("renames through the dialog", async () => {
    api.renameNotebook.mockResolvedValue(notebook("a", "Final thesis"));
    render(<HomeScreen runtime={null} onManageModels={vi.fn()} onShare={vi.fn()} onImport={vi.fn()} libraryVersion={0} onOpenNotebook={vi.fn()} />);
    await screen.findByText("Thesis");
    fireEvent.click(screen.getByRole("button", { name: "Actions for Thesis" }));
    fireEvent.click(screen.getByRole("menuitem", { name: /Rename/ }));
    fireEvent.change(screen.getByLabelText("Notebook title"), { target: { value: "Final thesis" } });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Save" }));
    });
    expect(api.renameNotebook).toHaveBeenCalledWith("a", "Final thesis");
  });

  it("shows backend errors instead of failing silently", async () => {
    api.listNotebooks.mockRejectedValue("data folder is not configured");
    render(<HomeScreen runtime={null} onManageModels={vi.fn()} onShare={vi.fn()} onImport={vi.fn()} libraryVersion={0} onOpenNotebook={vi.fn()} />);
    expect(await screen.findByRole("alert")).toHaveTextContent("data folder is not configured");
  });
});

describe("HomeScreen runtime card", () => {
  const runtime: runtimeOverview = {
    baseUrl: "http://127.0.0.1:505",
    status: "connected",
    message: null,
    chatModels: [
      {
        key: "google/gemma-4-e2b",
        displayName: "Gemma 4 E2B",
        kind: "llm",
        sizeBytes: 1,
        maxContextLength: 1,
        loadedContextLength: null,
        loadedParallel: null,
        quantization: null,
        paramsString: null,
        fit: null,
        tested: false,
      },
    ],
    embeddingModels: [],
    settings: {
      baseUrl: "http://127.0.0.1:505",
      chatModel: "google/gemma-4-e2b",
      embeddingModel: "text-embedding-nomic-embed-text-v1.5",
      contextWindow: 8192,
    },
  };

  it("shows where LM Studio runs and which models are used", async () => {
    const onManageModels = vi.fn();
    render(<HomeScreen runtime={runtime} onManageModels={onManageModels} onShare={vi.fn()} onImport={vi.fn()} libraryVersion={0} onOpenNotebook={vi.fn()} />);
    expect(await screen.findByText("LM Studio is running at 127.0.0.1:505")).toBeInTheDocument();
    expect(screen.getByText("Chat: Gemma 4 E2B · Embeddings: text-embedding-nomic-embed-text-v1.5")).toBeInTheDocument();
    expect(screen.getByText("Connected")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /Manage models/ }));
    expect(onManageModels).toHaveBeenCalled();
  });

  it("tells the user to start LM Studio when it is not found", async () => {
    render(
      <HomeScreen runtime={{ ...runtime, status: "notFound" }} onManageModels={vi.fn()} onShare={vi.fn()} onImport={vi.fn()} libraryVersion={0} onOpenNotebook={vi.fn()} />,
    );
    expect(await screen.findByText("LM Studio is not running")).toBeInTheDocument();
    expect(screen.getByText("Not found")).toBeInTheDocument();
  });
});
