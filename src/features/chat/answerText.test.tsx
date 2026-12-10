// Tes teks jawaban bersitasi.
import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { AnswerText, answerParagraphs } from "./answerText";
import { citation } from "./chatTestData";

describe("answerParagraphs", () => {
  it("splits paragraphs and turns markers into citation numbers", () => {
    expect(answerParagraphs("About 8 GB [1]. Faster [1, 2].\n\nSecond [3]")).toEqual([
      [
        { kind: "text", text: "About 8 GB" },
        { kind: "citation", number: 1 },
        { kind: "text", text: ". Faster" },
        { kind: "citation", number: 1 },
        { kind: "citation", number: 2 },
        { kind: "text", text: "." },
      ],
      [{ kind: "text", text: "Second" }, { kind: "citation", number: 3 }],
    ]);
  });
});

describe("AnswerText", () => {
  it("opens the cited passage and leaves unknown numbers inert (CHT-07)", () => {
    const onOpen = vi.fn();
    render(<AnswerText content="About 8 GB [1]. Maybe [4]." citations={[citation(1)]} onOpenCitation={onOpen} />);
    fireEvent.click(screen.getByRole("button", { name: "Open passage 1" }));
    expect(onOpen).toHaveBeenCalledWith(citation(1));
    expect(screen.queryByRole("button", { name: "Open passage 4" })).not.toBeInTheDocument();
    expect(screen.getByText("4")).toBeInTheDocument();
  });
});
