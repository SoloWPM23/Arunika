// Tes panel chat: streaming, sitasi, aksi jawaban, dan riwayat.
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { chatEvent } from "../../lib/tauriApi";
import { ChatPanel, plainAnswer } from "./chatPanel";
import { citation, message } from "./chatTestData";

// Tiruan tauriApi untuk panel chat.
const api = vi.hoisted(() => ({
  listChat: vi.fn(),
  askQuestion: vi.fn(),
  regenerateAnswer: vi.fn(),
  cancelAnswer: vi.fn(),
  setMessageFeedback: vi.fn(),
  clearChat: vi.fn(),
  getChatConfig: vi.fn(),
  saveChatConfig: vi.fn(),
  saveResponseToNote: vi.fn(),
}));
vi.mock("../../lib/tauriApi", () => ({ tauriApi: api }));

// Pesan pertanyaan contoh.
const question = message("u1", { role: "user", content: "How much memory?", modelId: null, durationMs: null });
// Jawaban yang masih streaming.
const placeholder = message("a1", { status: "streaming", durationMs: null });
// Jawaban selesai dengan satu sitasi.
const answered = message("a1", { content: "About 8 GB [1].", citations: [citation(1)] });

// Membuat askQuestion tiruan yang mengirim event sesuai perintah tes dan selesai saat finish dipanggil.
function scriptedAsk() {
  // Penerus event ke panel, diisi saat askQuestion tiruan dipanggil.
  let send: (event: chatEvent) => void = () => {};
  // Penyelesai askQuestion tiruan.
  let finish: () => void = () => {};
  api.askQuestion.mockImplementation((_id: string, _q: string, onEvent: (event: chatEvent) => void) => {
    send = onEvent;
    return new Promise<void>((resolve) => (finish = resolve));
  });
  return { send: (event: chatEvent) => act(() => send(event)), finish: () => act(async () => finish()) };
}

// Elemen ChatPanel dengan jumlah sumber, handler sitasi, dan jawaban tersimpan tertentu.
const panel = (usableSourceCount = 3, onOpenCitation = vi.fn(), savedMessageIds: ReadonlySet<string> = new Set()) => (
  <ChatPanel
    className=""
    notebookId="n1"
    usableSourceCount={usableSourceCount}
    modelName={(key) => (key === "google/gemma-4-e2b" ? "Gemma 4 E2B" : key)}
    onOpenCitation={onOpenCitation}
    savedMessageIds={savedMessageIds}
  />
);

// Menampilkan ChatPanel.
const renderPanel = (usableSourceCount = 3, onOpenCitation = vi.fn()) => render(panel(usableSourceCount, onOpenCitation));

beforeEach(() => {
  vi.clearAllMocks();
  api.listChat.mockResolvedValue([]);
  api.cancelAnswer.mockResolvedValue(undefined);
  api.setMessageFeedback.mockResolvedValue(undefined);
  api.clearChat.mockResolvedValue(undefined);
});

describe("ChatPanel", () => {
  it("streams thinking and the answer, then shows citations, meta, and suggestions", async () => {
    const onOpen = vi.fn();
    const script = scriptedAsk();
    renderPanel(3, onOpen);
    fireEvent.change(await screen.findByLabelText("Ask about your sources..."), { target: { value: "How much memory?" } });
    fireEvent.click(screen.getByRole("button", { name: "Send" }));
    expect(api.askQuestion).toHaveBeenCalledWith("n1", "How much memory?", expect.any(Function));

    script.send({ kind: "started", userMessage: question, assistantMessage: placeholder });
    script.send({ kind: "token", channel: "reasoning", delta: "Weights are 4 bits." });
    expect(screen.getByText("How much memory?")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /Thinking/ }));
    expect(screen.getByText("Weights are 4 bits.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Stop" })).toBeInTheDocument();

    script.send({ kind: "token", channel: "content", delta: "About 8 GB [1]." });
    script.send({ kind: "answer", message: answered });
    script.send({ kind: "suggestions", messageId: "a1", questions: ["Why Q4?", "What about Q5?", "Which GPU?"] });
    await script.finish();

    expect(screen.queryByText("Weights are 4 bits.")).not.toBeInTheDocument();
    expect(screen.getByText("Gemma 4 E2B · 1 citation · 6.2 s")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Open passage 1" }));
    expect(onOpen).toHaveBeenCalledWith(citation(1));

    scriptedAsk();
    fireEvent.click(screen.getByRole("button", { name: "What about Q5?" }));
    expect(api.askQuestion).toHaveBeenLastCalledWith("n1", "What about Q5?", expect.any(Function));
  });

  it("saves an answer to a note once (NTE-02)", async () => {
    api.listChat.mockResolvedValue([question, answered]);
    api.saveResponseToNote.mockResolvedValue({});
    const { rerender } = render(panel());
    fireEvent.click(await screen.findByRole("button", { name: "Save to note" }));
    expect(api.saveResponseToNote).toHaveBeenCalledWith("a1");
    rerender(panel(3, vi.fn(), new Set(["a1"])));
    expect(screen.getByRole("button", { name: "Saved" })).toBeDisabled();
  });

  it("keeps events that arrive before the call returns", async () => {
    api.askQuestion.mockImplementation((_id: string, _q: string, onEvent: (event: chatEvent) => void) => {
      onEvent({ kind: "started", userMessage: question, assistantMessage: placeholder });
      onEvent({ kind: "token", channel: "reasoning", delta: "Early reasoning." });
      return new Promise(() => {});
    });
    renderPanel();
    fireEvent.change(await screen.findByLabelText("Ask about your sources..."), { target: { value: "Quick?" } });
    fireEvent.click(screen.getByRole("button", { name: "Send" }));
    fireEvent.click(screen.getByRole("button", { name: /Thinking/ }));
    expect(screen.getByText("Early reasoning.")).toBeInTheDocument();
  });

  it("stops a running answer and shows what was kept (CHT-08)", async () => {
    const script = scriptedAsk();
    renderPanel();
    fireEvent.change(await screen.findByLabelText("Ask about your sources..."), { target: { value: "Long one?" } });
    fireEvent.click(screen.getByRole("button", { name: "Send" }));
    script.send({ kind: "started", userMessage: question, assistantMessage: placeholder });
    fireEvent.click(screen.getByRole("button", { name: "Stop" }));
    expect(api.cancelAnswer).toHaveBeenCalledWith("n1");
    script.send({ kind: "answer", message: message("a1", { status: "cancelled", content: "About" }) });
    await script.finish();
    expect(screen.getByText("About")).toBeInTheDocument();
    expect(screen.getByText("Stopped before the answer was finished.")).toBeInTheDocument();
  });

  it("explains answers that are not in the sources or failed", async () => {
    api.listChat.mockResolvedValue([
      question,
      message("a1", { status: "notFound" }),
      message("u2", { role: "user", content: "Again?" }),
      message("a2", { status: "failed", errorKind: "runtimeUnavailable" }),
    ]);
    renderPanel();
    expect(await screen.findByText("This is not covered in your selected sources.")).toBeInTheDocument();
    expect(screen.getByRole("alert")).toHaveTextContent("LM Studio could not be reached, so the answer stopped.");
    expect(screen.getAllByRole("button", { name: "Regenerate" })).toHaveLength(1);
  });

  it("rates, copies, and regenerates the last answer", async () => {
    api.listChat.mockResolvedValue([question, answered]);
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.assign(navigator, { clipboard: { writeText } });
    api.regenerateAnswer.mockResolvedValue(answered);
    renderPanel();
    fireEvent.click(await screen.findByRole("button", { name: "Good response" }));
    expect(api.setMessageFeedback).toHaveBeenCalledWith("a1", 1);
    expect(screen.getByRole("button", { name: "Good response" })).toHaveAttribute("aria-pressed", "true");
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Copy" }));
    });
    expect(writeText).toHaveBeenCalledWith("About 8 GB.");
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Regenerate" }));
    });
    expect(api.regenerateAnswer).toHaveBeenCalledWith("n1", expect.any(Function));
  });

  it("clears the history only after confirming (CHT-14)", async () => {
    api.listChat.mockResolvedValue([question, answered]);
    renderPanel();
    fireEvent.click(await screen.findByRole("button", { name: "Chat actions" }));
    fireEvent.click(screen.getByRole("menuitem", { name: /Clear chat history/ }));
    const dialog = screen.getByRole("dialog", { name: "Clear chat history?" });
    expect(api.clearChat).not.toHaveBeenCalled();
    await act(async () => {
      fireEvent.click(within(dialog).getByRole("button", { name: /Clear/ }));
    });
    expect(api.clearChat).toHaveBeenCalledWith("n1");
    expect(screen.getByText("Ask a question about your selected sources.")).toBeInTheDocument();
  });

  it("sends a queued question once, or fills the composer while an answer is running", async () => {
    const ask = scriptedAsk();
    const element = (queued: { id: number; text: string } | null) => (
      <ChatPanel className="" notebookId="n1" usableSourceCount={3} modelName={(key) => key} onOpenCitation={vi.fn()} savedMessageIds={new Set()} queuedQuestion={queued} />
    );
    const { rerender } = render(element(null));
    await act(async () => rerender(element({ id: 1, text: "Explain this card" })));
    expect(api.askQuestion).toHaveBeenCalledWith("n1", "Explain this card", expect.any(Function));
    await act(async () => rerender(element({ id: 1, text: "Explain this card" })));
    expect(api.askQuestion).toHaveBeenCalledTimes(1);
    await act(async () => rerender(element({ id: 2, text: "Explain this question" })));
    expect(api.askQuestion).toHaveBeenCalledTimes(1);
    expect(screen.getByRole("textbox")).toHaveValue("Explain this question");
    await ask.finish();
  });

  it("needs at least one ready selected source (CHT-02)", async () => {
    renderPanel(0);
    const input = await screen.findByLabelText("Ask about your sources...");
    expect(input).toBeDisabled();
    expect(input).toHaveAttribute("placeholder", "Select at least one ready source to ask questions.");
    expect(screen.getByText("0 sources")).toBeInTheDocument();
  });

  it("copies answers without citation markers", () => {
    expect(plainAnswer("One [1].\n\nTwo [2, 3].")).toBe("One.\n\nTwo.");
  });
});
