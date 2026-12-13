// Tes Report dan kartu output Studio.
import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { studioDetail, studioSummary } from "../../lib/tauriApi";
import { citation } from "../chat/chatTestData";
import { CustomizeDialog } from "./customizeDialog";
import { reportBlocks } from "./reportDocument";
import { ReportView } from "./reportView";
import { StudioOutputCard } from "./studioOutputCard";

// Tiruan tauriApi untuk Studio.
const api = vi.hoisted(() => ({
  getStudioOptions: vi.fn(),
  generateStudio: vi.fn(),
  getStudioOutput: vi.fn(),
  getReportMarkdown: vi.fn(),
  exportReportMarkdown: vi.fn(),
  renameStudioOutput: vi.fn(),
  deleteStudioOutput: vi.fn(),
}));
vi.mock("../../lib/tauriApi", () => ({ tauriApi: api }));

// Membuat ringkasan output Studio contoh.
const summary = (extra: Partial<studioSummary> = {}): studioSummary => ({
  id: "o1",
  notebookId: "n1",
  type: "report",
  subtype: "briefingDoc",
  title: "Memory budgets",
  status: "ready",
  options: { template: "briefingDoc", focus: "", customPrompt: "", language: "en" },
  progress: null,
  progressLabel: null,
  errorKind: null,
  errorMessage: null,
  modelId: "google/gemma-4-e2b",
  excerpt: "Summary Q4_K_M needs 8 GB.",
  sourceCount: 2,
  createdAt: 1,
  completedAt: 2,
  ...extra,
});

// Detail laporan contoh.
const detail: studioDetail = {
  ...summary(),
  contentMarkdown: "## Summary\nQ4_K_M needs **8 GB** [1].\n\n- First theme [1].\n- Second *theme*.",
  contentJson: null,
  citations: [citation(1)],
};

beforeEach(() => {
  vi.clearAllMocks();
  api.getStudioOptions.mockResolvedValue({ template: "briefingDoc", focus: "", customPrompt: "", language: "en" });
  api.generateStudio.mockResolvedValue(summary({ status: "queued" }));
  api.getStudioOutput.mockResolvedValue(detail);
});

describe("reportBlocks", () => {
  it("reads headings, paragraphs, lists, and answers under numbered questions", () => {
    const blocks = reportBlocks("## Key concepts\n- Term: meaning\n- Other\n\n## Questions\n1. Why?\nBecause [2].\n2. How?\nLike this.\n\nA closing\nparagraph.");
    expect(blocks).toEqual([
      { kind: "heading", level: 2, text: "Key concepts" },
      { kind: "bullets", items: ["Term: meaning", "Other"] },
      { kind: "heading", level: 2, text: "Questions" },
      {
        kind: "numbered",
        items: [
          { text: "Why?", detail: ["Because [2]."] },
          { text: "How?", detail: ["Like this."] },
        ],
      },
      { kind: "paragraph", text: "A closing paragraph." },
    ]);
  });
});

describe("StudioOutputCard", () => {
  it("shows progress with Cancel while the report is being written (STD-02, STD-04)", () => {
    const onDelete = vi.fn();
    render(
      <StudioOutputCard output={summary({ status: "running", progress: 0.3 })} withoutGuide={1} onOpen={vi.fn()} onRetry={vi.fn()} onDelete={onDelete} />,
    );
    expect(screen.getByText("Generating Report...")).toBeInTheDocument();
    expect(screen.getByText(/Briefing doc · English · You can keep chatting\. 1 selected source is still being summarized/)).toBeInTheDocument();
    expect(screen.getByRole("progressbar")).toHaveAttribute("aria-valuenow", "30");
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onDelete).toHaveBeenCalled();
  });

  it("explains a failure and offers Try again", () => {
    const onRetry = vi.fn();
    render(
      <StudioOutputCard
        output={summary({ status: "failed", errorKind: "runtimeUnavailable", errorMessage: "x" })}
        withoutGuide={0}
        onOpen={vi.fn()}
        onRetry={onRetry}
        onDelete={vi.fn()}
      />,
    );
    expect(screen.getByText("LM Studio could not be reached.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(onRetry).toHaveBeenCalled();
  });

  it("labels a ready report with its template (NTE-03)", () => {
    const onOpen = vi.fn();
    render(<StudioOutputCard output={summary()} withoutGuide={0} onOpen={onOpen} onRetry={vi.fn()} onDelete={vi.fn()} />);
    expect(screen.getByText("Report · Briefing doc")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Open Memory budgets" }));
    expect(onOpen).toHaveBeenCalled();
  });
});

describe("CustomizeDialog", () => {
  it("needs a description for Create your own and generates with the chosen options (STD-11)", async () => {
    const onGenerated = vi.fn();
    render(<CustomizeDialog notebookId="n1" kind="report" withoutGuide={0} onClose={vi.fn()} onGenerated={onGenerated} />);
    fireEvent.click(await screen.findByText("Create your own"));
    const generate = screen.getByRole("button", { name: "Generate" });
    expect(generate).toBeDisabled();
    fireEvent.change(screen.getByLabelText("Describe the report"), { target: { value: "Compare runtimes" } });
    fireEvent.click(screen.getByRole("button", { name: "Language" }));
    fireEvent.click(screen.getByRole("option", { name: "Indonesian" }));
    await act(async () => fireEvent.click(generate));
    expect(api.generateStudio).toHaveBeenCalledWith("n1", "report", {
      template: "custom",
      focus: "",
      customPrompt: "Compare runtimes",
      language: "id",
    });
    expect(onGenerated).toHaveBeenCalled();
  });
});

describe("ReportView", () => {
  it("renders the report with clickable citations, copies, and exports (STD-06)", async () => {
    const onOpenCitation = vi.fn();
    api.getReportMarkdown.mockResolvedValue("# Memory budgets\n...");
    api.exportReportMarkdown.mockResolvedValue("C:\\Reports\\Memory budgets.md");
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.assign(navigator, { clipboard: { writeText } });
    render(
      <ReportView outputId="o1" modelName={() => "Gemma 4 E2B"} onClose={vi.fn()} onOpenCitation={onOpenCitation} onCustomize={vi.fn()} />,
    );
    expect(await screen.findByRole("heading", { name: "Memory budgets" })).toBeInTheDocument();
    expect(screen.getByText(/Generated from 2 sources by Gemma 4 E2B/)).toBeInTheDocument();
    expect(screen.getByText("8 GB").closest("strong")).not.toBeNull();
    expect(screen.getByText("theme").closest("em")).not.toBeNull();
    fireEvent.click(screen.getAllByRole("button", { name: "Open passage 1" })[0]);
    expect(onOpenCitation).toHaveBeenCalledWith(citation(1));
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Copy" })));
    expect(writeText).toHaveBeenCalledWith("# Memory budgets\n...");
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Export" })));
    expect(screen.getByRole("status")).toHaveTextContent("Saved to C:\\Reports\\Memory budgets.md");
  });
});
