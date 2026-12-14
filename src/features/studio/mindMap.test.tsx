// Tes tata letak dan viewer Mind Map.
import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { studioDetail } from "../../lib/tauriApi";
import { fitLabel, layoutTree, sizes, type mindMapNode } from "./mindMapLayout";
import { MindMapView } from "./mindMapView";

// Tiruan tauriApi untuk Mind Map.
const api = vi.hoisted(() => ({
  getStudioOutput: vi.fn(),
  exportMindMapPng: vi.fn(),
  renameStudioOutput: vi.fn(),
  deleteStudioOutput: vi.fn(),
}));
vi.mock("../../lib/tauriApi", () => ({ tauriApi: api }));

// Pohon contoh dengan dua topik.
const root: mindMapNode = {
  label: "Local AI",
  children: [
    { label: "Quantization", children: [{ label: "GGUF format", children: [] }, { label: "Q4 vs Q5", children: [] }] },
    { label: "Privacy", children: [{ label: "Offline use", children: [] }, { label: "No telemetry", children: [] }] },
  ],
};

// Pengukur teks sederhana untuk tes.
const measure = (text: string) => text.length * 8;

beforeEach(() => {
  vi.clearAllMocks();
  api.getStudioOutput.mockResolvedValue({ id: "m1", type: "mindMap", title: "Local AI map", sourceCount: 3, contentJson: { root } } as unknown as studioDetail);
});

describe("layoutTree", () => {
  it("shows the topics only until a branch is opened, then centers the topic on its subtopics", () => {
    const closed = layoutTree(root, new Set(["0"]), measure);
    expect(closed.map((node) => node.id)).toEqual(["0", "0.0", "0.1"]);
    const open = layoutTree(root, new Set(["0", "0.0"]), measure);
    expect(open.map((node) => node.id)).toEqual(["0", "0.0", "0.0.0", "0.0.1", "0.1"]);
    const [, topic, first, second] = open;
    expect(topic.y).toBe((first.y + second.y) / 2);
    expect(first.x).toBeGreaterThan(topic.x + topic.width);
    expect(second.y - first.y).toBe(sizes.nodeHeight + sizes.gapY);
    expect(open[4].width).toBe(topic.width);
  });

  it("shortens long labels to the available width", () => {
    expect(fitLabel("Short", 100, measure)).toBe("Short");
    const cut = fitLabel("A very long label that does not fit", 120, measure);
    expect(cut.endsWith("...")).toBe(true);
    expect(measure(cut)).toBeLessThanOrEqual(120);
  });
});

describe("MindMapView", () => {
  it("navigates with the keyboard, opens branches, and asks about a topic in chat (STD-09)", async () => {
    const onExplain = vi.fn();
    render(<MindMapView outputId="m1" onClose={vi.fn()} onExplain={onExplain} />);
    const tree = await screen.findByRole("tree");
    expect(screen.getByText(/Based on 3 sources/)).toBeInTheDocument();
    expect((await screen.findAllByRole("treeitem")).map((item) => item.getAttribute("aria-label"))).toEqual(["Local AI", "Quantization", "Privacy"]);
    fireEvent.keyDown(tree, { key: "ArrowDown" });
    expect(tree).toHaveAttribute("aria-activedescendant", "mindMap-0.0");
    fireEvent.keyDown(tree, { key: "ArrowRight" });
    expect(screen.getByRole("treeitem", { name: "Quantization" })).toHaveAttribute("aria-expanded", "true");
    fireEvent.keyDown(tree, { key: "ArrowRight" });
    fireEvent.keyDown(tree, { key: "ArrowDown" });
    fireEvent.keyDown(tree, { key: "Enter" });
    expect(onExplain).toHaveBeenCalledWith("Explain Q4 vs Q5 in the context of Quantization.");
    fireEvent.keyDown(tree, { key: "ArrowLeft" });
    fireEvent.keyDown(tree, { key: "ArrowLeft" });
    expect(screen.getByRole("treeitem", { name: "Quantization" })).toHaveAttribute("aria-expanded", "false");
    fireEvent.doubleClick(screen.getByRole("treeitem", { name: "Privacy" }));
    expect(onExplain).toHaveBeenLastCalledWith("Explain Privacy.");
  });

  it("opens a branch with its chevron and zooms with the buttons", async () => {
    render(<MindMapView outputId="m1" onClose={vi.fn()} onExplain={vi.fn()} />);
    const privacy = await screen.findByRole("treeitem", { name: "Privacy" });
    await act(async () => fireEvent.click(privacy.querySelector("g") as Element));
    expect(screen.getByRole("treeitem", { name: "Offline use" })).toBeInTheDocument();
    // Membaca transformasi kanvas saat ini.
    const view = () => document.querySelector("[data-view]")?.getAttribute("transform");
    const before = view();
    fireEvent.click(screen.getByRole("button", { name: "Zoom in" }));
    expect(view()).not.toBe(before);
  });
});
