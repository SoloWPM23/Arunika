// Tes penampil Markdown sumber.
import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { MarkdownView, markdownBlocks } from "./markdownView";

// Markdown contoh dengan berbagai jenis blok.
const markdown = "# Guide\n\nFirst paragraph about memory.\n\n- A list item\n\n```\ncode()\n```\n\n| a | b |";

describe("markdownBlocks", () => {
  it("keeps offsets that point at the visible text of each block", () => {
    const blocks = markdownBlocks(markdown);
    expect(blocks.map((block) => block.kind)).toEqual(["heading", "paragraph", "listItem", "code", "tableRow"]);
    const visible = blocks.map((block) => markdown.slice(block.start, block.end));
    expect(visible).toEqual(["Guide", "First paragraph about memory.", "A list item", "code()\n", "| a | b |"]);
    expect(blocks[0].level).toBe(1);
  });

  it("ignores empty input", () => {
    expect(markdownBlocks("\n\n  \n")).toEqual([]);
  });
});

describe("MarkdownView", () => {
  it("renders blocks as text without raw HTML", () => {
    render(<MarkdownView markdown={"Plain <b>bold</b> text."} />);
    expect(screen.getByText("Plain <b>bold</b> text.")).toBeInTheDocument();
  });

  it("highlights exactly the cited range and scrolls it into view (SRC-14)", () => {
    const start = markdown.indexOf("paragraph");
    const { container } = render(<MarkdownView markdown={markdown} highlight={{ charStart: start, charEnd: start + 9 }} />);
    const mark = container.querySelector("mark");
    expect(mark).toHaveTextContent("paragraph");
    expect(mark?.parentElement).toHaveTextContent("First paragraph about memory.");
    expect(Element.prototype.scrollIntoView).toHaveBeenCalled();
  });
});
