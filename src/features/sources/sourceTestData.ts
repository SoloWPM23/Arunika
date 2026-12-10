// Data sumber untuk tes komponen sumber.
import type { sourceDetail, sourceSummary } from "../../lib/tauriApi";

// Membuat ringkasan sumber contoh.
export const source = (id: string, extra: Partial<sourceSummary> = {}): sourceSummary => ({
  id,
  notebookId: "n1",
  kind: "pdf",
  title: `${id}.pdf`,
  originalFileName: `${id}.pdf`,
  byteSize: 1000,
  pageCount: 10,
  status: "ready",
  errorKind: null,
  errorMessage: null,
  isSelected: true,
  chunkCount: 31,
  progress: null,
  progressLabel: null,
  createdAt: new Date(2026, 10, 14).getTime(),
  updatedAt: 0,
  ...extra,
});

// Membuat detail sumber contoh.
export const detail = (extra: Partial<sourceDetail> = {}): sourceDetail => ({
  ...source("s1", { title: "Survey.pdf" }),
  guideSummary: "A survey of retrieval-augmented generation.",
  guideTopics: ["Dense retrieval", "Chunking"],
  markdown: "# Survey\n\nDoubling the context length doubles the cache.",
  pageMap: [{ page: 1, charStart: 0 }],
  ...extra,
});
