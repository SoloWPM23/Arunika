// Tes source viewer.
import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { SourceViewer } from "./sourceViewer";
import { detail } from "./sourceTestData";

// Tiruan tauriApi untuk source viewer.
const api = vi.hoisted(() => ({ getSourceDetail: vi.fn(), retrySource: vi.fn(), onSourcesChanged: vi.fn() }));
vi.mock("../../lib/tauriApi", () => ({ tauriApi: api }));

// Pemicu event sourcesChanged, diisi saat tiruan onSourcesChanged dipanggil.
let notifyChanged: (notebookId: string) => void = () => {};

beforeEach(() => {
  vi.clearAllMocks();
  api.retrySource.mockResolvedValue(undefined);
  api.onSourcesChanged.mockImplementation(async (handler: (notebookId: string) => void) => {
    notifyChanged = handler;
    return () => {};
  });
});

describe("SourceViewer", () => {
  it("shows the guide, topics, metadata and text (SRC-13)", async () => {
    api.getSourceDetail.mockResolvedValue(detail());
    render(<SourceViewer sourceId="s1" />);
    expect(await screen.findByText("A survey of retrieval-augmented generation.")).toBeInTheDocument();
    expect(screen.getByText("Dense retrieval")).toBeInTheDocument();
    expect(screen.getByText("PDF · 10 pages · Added Nov 14 · 31 passages indexed")).toBeInTheDocument();
    expect(screen.getByText("Doubling the context length doubles the cache.")).toBeInTheDocument();
  });

  it("refreshes while the source is still being processed", async () => {
    api.getSourceDetail.mockResolvedValueOnce(detail({ status: "summarizing", guideSummary: null, guideTopics: [] }));
    render(<SourceViewer sourceId="s1" />);
    expect(await screen.findByText("The source guide is being written.")).toBeInTheDocument();
    api.getSourceDetail.mockResolvedValueOnce(detail());
    await act(async () => notifyChanged("n1"));
    expect(screen.getByText("A survey of retrieval-augmented generation.")).toBeInTheDocument();
  });

  it("offers Retry for failed sources", async () => {
    api.getSourceDetail.mockResolvedValue(detail({ status: "failed", errorKind: "runtimeUnavailable", guideSummary: null }));
    render(<SourceViewer sourceId="s1" />);
    expect(await screen.findByText("LM Studio was not reachable.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /Retry/ }));
    expect(api.retrySource).toHaveBeenCalledWith("s1");
  });

  it("highlights a cited passage (SRC-14)", async () => {
    const value = detail();
    const start = value.markdown!.indexOf("doubles");
    api.getSourceDetail.mockResolvedValue(value);
    const { container } = render(<SourceViewer sourceId="s1" highlight={{ charStart: start, charEnd: start + 7 }} />);
    await screen.findByText("Dense retrieval");
    expect(container.querySelector("mark")).toHaveTextContent("doubles");
  });
});
