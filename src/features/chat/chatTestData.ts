// Data chat untuk tes komponen chat.
import type { chatCitation, chatMessage } from "../../lib/tauriApi";

// Membuat sitasi contoh.
export const citation = (number: number, extra: Partial<chatCitation> = {}): chatCitation => ({
  number,
  chunkId: number,
  sourceId: "s1",
  sourceTitle: "Quantization.pdf",
  excerpt: "Q4_K_M needs about 8 GB.",
  charStart: 100,
  charEnd: 124,
  ...extra,
});

// Membuat pesan chat contoh.
export const message = (id: string, extra: Partial<chatMessage> = {}): chatMessage => ({
  id,
  role: "assistant",
  content: "",
  status: "complete",
  modelId: "google/gemma-4-e2b",
  durationMs: 6200,
  feedback: 0,
  suggestedQuestions: [],
  errorKind: null,
  createdAt: 0,
  citations: [],
  ...extra,
});
