// Tes viewer Flashcards dan Quiz serta Customize jumlah dan kesulitan.
import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { flashcardState, quizAttempt, studioDetail } from "../../lib/tauriApi";
import { citation } from "../chat/chatTestData";
import { CustomizeDialog } from "./customizeDialog";
import { FlashcardsView, shuffled } from "./flashcardsView";
import { QuizView } from "./quizView";

// Tiruan tauriApi untuk Flashcards dan Quiz.
const api = vi.hoisted(() => ({
  getStudioOptions: vi.fn(),
  generateStudio: vi.fn(),
  getStudioOutput: vi.fn(),
  renameStudioOutput: vi.fn(),
  deleteStudioOutput: vi.fn(),
  getFlashcardStates: vi.fn(),
  setFlashcardState: vi.fn(),
  resetFlashcardStates: vi.fn(),
  getQuizAttempts: vi.fn(),
  startQuizAttempt: vi.fn(),
  answerQuizQuestion: vi.fn(),
}));
vi.mock("../../lib/tauriApi", () => ({ tauriApi: api }));

// Membuat detail output contoh dengan isi JSON tertentu.
const detail = (type: "flashcards" | "quiz", contentJson: unknown): studioDetail => ({
  id: "o1",
  notebookId: "n1",
  type,
  subtype: null,
  title: "Memory study",
  status: "ready",
  options: { focus: "", customPrompt: "", language: "en", count: "fewer", difficulty: "medium" },
  progress: null,
  progressLabel: null,
  errorKind: null,
  errorMessage: null,
  modelId: "google/gemma-4-e2b",
  excerpt: "",
  sourceCount: 2,
  createdAt: 1,
  completedAt: 2,
  contentMarkdown: null,
  contentJson,
  citations: [citation(1)],
});

// Dua kartu contoh.
const cards = [
  { question: "What does Q4_K_M need?", answer: "About 8 GB.", citations: [1] },
  { question: "What grows with context?", answer: "The KV cache.", citations: [] },
];
// Dua soal contoh dengan jawaban benar di opsi B dan A.
const questions = [
  { prompt: "How much memory does Q4_K_M need?", options: ["4 GB", "8 GB", "16 GB", "32 GB"], correctIndex: 1, explanation: "It needs 8 GB.", citations: [1] },
  { prompt: "What grows with context?", options: ["KV cache", "Weights", "Tokenizer", "Disk"], correctIndex: 0, explanation: "The cache grows.", citations: [] },
];

// Membuat percobaan contoh.
const attempt = (extra: Partial<quizAttempt> = {}): quizAttempt => ({ id: "a1", startedAt: 10, completedAt: null, score: 0, answers: [], ...extra });

beforeEach(() => {
  vi.clearAllMocks();
});

describe("FlashcardsView", () => {
  it("flips with Space, marks cards, reviews the unknown ones, and explains in chat (STD-07)", async () => {
    let states: flashcardState[] = [];
    api.getStudioOutput.mockResolvedValue(detail("flashcards", { cards }));
    api.getFlashcardStates.mockResolvedValue(states);
    api.setFlashcardState.mockImplementation(async (_id: string, cardIndex: number, status: flashcardState["status"] | null) => {
      states = status ? [...states.filter((s) => s.cardIndex !== cardIndex), { cardIndex, status }] : states.filter((s) => s.cardIndex !== cardIndex);
      return states;
    });
    const onExplain = vi.fn();
    render(<FlashcardsView outputId="o1" onClose={vi.fn()} onOpenCitation={vi.fn()} onCustomize={vi.fn()} onExplain={onExplain} />);
    expect(await screen.findByText("What does Q4_K_M need?")).toBeInTheDocument();
    expect(screen.getByText("Card 1 of 2")).toBeInTheDocument();
    await act(async () => {});
    fireEvent.keyDown(window, { key: " " });
    expect(screen.getByText(/About 8/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Open passage 1" })).toBeInTheDocument();
    fireEvent.keyDown(window, { key: "ArrowRight" });
    expect(screen.getByText("What grows with context?")).toBeInTheDocument();
    const known = screen.getByRole("button", { name: "Mark as known" });
    known.focus();
    fireEvent.keyDown(known, { key: " " });
    expect(screen.getByText("What grows with context?")).toBeInTheDocument();
    fireEvent.pointerDown(known);
    fireEvent.keyDown(known, { key: " " });
    expect(screen.getByText("The KV cache.")).toBeInTheDocument();
    fireEvent.keyDown(window, { key: " " });
    fireEvent.pointerDown(known);
    fireEvent.keyDown(known, { key: "Tab" });
    fireEvent.keyDown(known, { key: " " });
    expect(screen.getByText("What grows with context?")).toBeInTheDocument();
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Mark as not known yet" })));
    expect(api.setFlashcardState).toHaveBeenCalledWith("o1", 1, "unknown");
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Review not known (1)" })));
    expect(screen.getByText("Card 1 of 1")).toBeInTheDocument();
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Mark as known" })));
    expect(screen.getByText(/1 known/)).toBeInTheDocument();
    expect(screen.getByText("No cards left to review.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Show all cards" }));
    fireEvent.click(screen.getByRole("button", { name: "Explain this in chat" }));
    expect(onExplain).toHaveBeenCalledWith(expect.stringContaining("Question: What does Q4_K_M need?"));
  });

  it("shuffles a copy without losing cards", () => {
    const order = shuffled([0, 1, 2, 3, 4]);
    expect([...order].sort()).toEqual([0, 1, 2, 3, 4]);
  });
});

describe("QuizView", () => {
  it("scores answers, explains them, and shows a summary with a retake (STD-08)", async () => {
    api.getStudioOutput.mockResolvedValue(detail("quiz", { questions }));
    api.getQuizAttempts.mockResolvedValue([]);
    api.startQuizAttempt.mockResolvedValueOnce([attempt()]);
    api.answerQuizQuestion
      .mockResolvedValueOnce([attempt({ score: 0, answers: [{ questionIndex: 0, selectedIndex: 0, isCorrect: false }] })])
      .mockResolvedValueOnce([
        attempt({
          score: 1,
          completedAt: 20,
          answers: [
            { questionIndex: 0, selectedIndex: 0, isCorrect: false },
            { questionIndex: 1, selectedIndex: 0, isCorrect: true },
          ],
        }),
      ]);
    render(<QuizView outputId="o1" onClose={vi.fn()} onOpenCitation={vi.fn()} onCustomize={vi.fn()} onExplain={vi.fn()} />);
    expect(await screen.findByText("How much memory does Q4_K_M need?")).toBeInTheDocument();
    await act(async () => fireEvent.click(screen.getByRole("button", { name: /4 GB/ })));
    expect(api.answerQuizQuestion).toHaveBeenCalledWith("o1", "a1", 0, 0);
    expect(screen.getByRole("button", { name: /4 GB.*Incorrect/ })).toBeDisabled();
    expect(screen.getByRole("button", { name: /8 GB.*Correct/ })).toBeInTheDocument();
    expect(screen.getByText(/It needs 8/)).toBeInTheDocument();
    expect(screen.getByText(/Score so far 0\/1/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Next question" }));
    await act(async () => fireEvent.click(screen.getByRole("button", { name: /KV cache/ })));
    fireEvent.click(screen.getByRole("button", { name: "See results" }));
    expect(screen.getByText("1 of 2 correct")).toBeInTheDocument();
    expect(screen.getByText("Your answer: 4 GB")).toBeInTheDocument();
    expect(screen.getByText("Correct answer: 8 GB")).toBeInTheDocument();
    api.startQuizAttempt.mockResolvedValueOnce([attempt({ id: "a2", startedAt: 30 }), attempt({ score: 1, completedAt: 20 })]);
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Retake quiz" })));
    expect(screen.getByText("Question 1 of 2")).toBeInTheDocument();
  });

  it("opens a finished quiz on its summary with earlier attempts", async () => {
    api.getStudioOutput.mockResolvedValue(detail("quiz", { questions }));
    api.getQuizAttempts.mockResolvedValue([
      attempt({ id: "a2", startedAt: 30, completedAt: 40, score: 2, answers: [{ questionIndex: 0, selectedIndex: 1, isCorrect: true }, { questionIndex: 1, selectedIndex: 0, isCorrect: true }] }),
      attempt({ completedAt: 20, score: 1 }),
      attempt({ id: "empty", startedAt: 5 }),
    ]);
    render(<QuizView outputId="o1" onClose={vi.fn()} onOpenCitation={vi.fn()} onCustomize={vi.fn()} onExplain={vi.fn()} />);
    expect(await screen.findByText("2 of 2 correct")).toBeInTheDocument();
    expect(screen.getByText("You answered every question correctly.")).toBeInTheDocument();
    expect(screen.getByText("Previous attempts")).toBeInTheDocument();
    expect(screen.getAllByRole("listitem").filter((item) => /\/2$/.test(item.textContent ?? ""))).toHaveLength(1);
    expect(api.startQuizAttempt).not.toHaveBeenCalled();
  });
});

describe("CustomizeDialog for practice", () => {
  it("chooses the number of items and the difficulty (STD-11)", async () => {
    api.getStudioOptions.mockResolvedValue({ focus: "", customPrompt: "", language: "en", count: "standard", difficulty: "medium" });
    api.generateStudio.mockResolvedValue(detail("quiz", null));
    render(<CustomizeDialog notebookId="n1" kind="quiz" withoutGuide={0} onClose={vi.fn()} onGenerated={vi.fn()} />);
    fireEvent.click(await screen.findByRole("radio", { name: "More" }));
    fireEvent.click(screen.getByRole("radio", { name: "Hard" }));
    expect(screen.queryByText("Format")).not.toBeInTheDocument();
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Generate" })));
    expect(api.generateStudio).toHaveBeenCalledWith("n1", "quiz", { focus: "", customPrompt: "", language: "en", count: "more", difficulty: "hard" });
  });
});
