// Pembungkus bertipe untuk command Tauri. Komponen tidak memanggil invoke secara langsung.
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { themePreference } from "./theme";

export type appStatus = {
  configured: boolean;
  dataDir: string | null;
  defaultDataDir: string | null;
  schemaVersion: number | null;
  lastError: string | null;
  onboardingCompleted: boolean;
};

export type notebookSummary = {
  id: string;
  title: string;
  isPinned: boolean;
  sourceCount: number;
  createdAt: number;
  updatedAt: number;
  lastOpenedAt: number | null;
};

export type notebookSort = "recent" | "title" | "pinned";

export type libraryStats = { notebookCount: number; sourceCount: number; dataBytes: number };

export type uiLanguage = "en" | "id";

export type uiSettings = { language: uiLanguage; theme: themePreference };

export type modelFit = "fits" | "tight" | "tooLarge";

export type runtimeModel = {
  key: string;
  displayName: string;
  kind: "llm" | "embedding";
  sizeBytes: number;
  maxContextLength: number;
  loadedContextLength: number | null;
  loadedParallel: number | null;
  quantization: string | null;
  paramsString: string | null;
  fit: modelFit | null;
  tested: boolean;
};

export type runtimeSettings = {
  baseUrl: string | null;
  chatModel: string | null;
  embeddingModel: string | null;
  contextWindow: number;
};

export type runtimeStatus = "connected" | "notFound" | "error";

export type runtimeOverview = {
  baseUrl: string;
  status: runtimeStatus;
  message: string | null;
  chatModels: runtimeModel[];
  embeddingModels: runtimeModel[];
  settings: runtimeSettings;
};

export type sourceKind = "pdf" | "docx" | "txt" | "markdown" | "epub" | "html" | "pastedText" | "note";

export type sourceStatus = "pending" | "extracting" | "embedding" | "summarizing" | "ready" | "failed";

export type sourceSummary = {
  id: string;
  notebookId: string;
  kind: sourceKind;
  title: string;
  originalFileName: string | null;
  byteSize: number;
  pageCount: number | null;
  status: sourceStatus;
  errorKind: string | null;
  errorMessage: string | null;
  isSelected: boolean;
  chunkCount: number;
  progress: number | null;
  progressLabel: string | null;
  createdAt: number;
  updatedAt: number;
};

export type sourceDetail = sourceSummary & {
  guideSummary: string | null;
  guideTopics: string[];
  markdown: string | null;
  pageMap: { page: number; charStart: number }[] | null;
};

export type addResult = {
  fileName: string;
  status: "added" | "duplicate" | "unsupported" | "limit" | "failed";
  sourceId: string | null;
  message: string | null;
};

export type sourceCapacity = { count: number; max: number; freeDiskBytes: number | null };

export type sidecarHealth = "idle" | "running" | "failed";

/** Kendali otomatis LM Studio (Milestone 6A). */
export type controlAvailability = "available" | "noLms" | "remoteRuntime";
export type startupStep = "checking" | "startingServer" | "loadingChat" | "loadingEmbedding" | "ready";
export type runtimeIssue = { kind: "serverStart" | "modelLoad"; model: string | null; detail: string };
export type startupProgress = {
  step: startupStep;
  modelName: string | null;
  completed: number;
  total: number;
  finished: boolean;
  issue: runtimeIssue | null;
};
export type runtimeControl = { availability: controlAvailability; enabled: boolean; issue: runtimeIssue | null };

/** Chat (Milestone 6B). */
export type chatCitation = {
  number: number;
  /** null jika sumbernya sudah dihapus; judul dan kutipan tetap tersimpan. */
  chunkId: number | null;
  sourceId: string | null;
  sourceTitle: string;
  excerpt: string;
  charStart: number | null;
  charEnd: number | null;
};
export type chatStatus = "streaming" | "complete" | "cancelled" | "failed" | "notFound";
export type noteKind = "manual" | "savedResponse";

/** Catatan (NTE-01, NTE-02). Saved response membawa salinan sitasi jawabannya. */
export type note = {
  id: string;
  notebookId: string;
  kind: noteKind;
  title: string;
  contentMarkdown: string;
  originMessageId: string | null;
  createdAt: number;
  updatedAt: number;
  citations: chatCitation[];
};

export type chatMessage = {
  id: string;
  role: "user" | "assistant";
  content: string;
  status: chatStatus;
  modelId: string | null;
  durationMs: number | null;
  feedback: -1 | 0 | 1;
  suggestedQuestions: string[];
  errorKind: string | null;
  createdAt: number;
  citations: chatCitation[];
};
export type chatEvent =
  | { kind: "started"; userMessage: chatMessage; assistantMessage: chatMessage }
  | { kind: "token"; channel: "reasoning" | "content"; delta: string }
  | { kind: "answer"; message: chatMessage }
  | { kind: "suggestions"; messageId: string; questions: string[] };
export type chatStyle = "default" | "learningGuide" | "custom";
export type responseLength = "shorter" | "default" | "longer";
export type chatConfig = {
  style: chatStyle;
  customPrompt: string | null;
  responseLength: responseLength;
  outputLanguage: uiLanguage;
};

function eventChannel(onEvent: (event: chatEvent) => void): Channel<chatEvent> {
  const channel = new Channel<chatEvent>();
  channel.onmessage = onEvent;
  return channel;
}

export const tauriApi = {
  getAppStatus: () => invoke<appStatus>("getAppStatus"),
  configureDataDir: (dataDir: string) => invoke<appStatus>("configureDataDir", { dataDir }),
  checkOneDrive: (dataDir: string) => invoke<boolean>("checkOneDrive", { dataDir }),
  pickDataDir: () => invoke<string | null>("pickDataDir"),
  listNotebooks: (search: string, sort: notebookSort) =>
    invoke<notebookSummary[]>("listNotebooks", { search, sort }),
  createNotebook: (title: string) => invoke<notebookSummary>("createNotebook", { title }),
  renameNotebook: (id: string, title: string) =>
    invoke<notebookSummary>("renameNotebook", { id, title }),
  setNotebookPinned: (id: string, pinned: boolean) =>
    invoke<notebookSummary>("setNotebookPinned", { id, pinned }),
  openNotebook: (id: string) => invoke<notebookSummary>("openNotebook", { id }),
  deleteNotebook: (id: string) => invoke<void>("deleteNotebook", { id }),
  getLibraryStats: () => invoke<libraryStats>("getLibraryStats"),
  getUiSettings: () => invoke<uiSettings>("getUiSettings"),
  saveUiSettings: (settings: uiSettings) => invoke<uiSettings>("saveUiSettings", { settings }),
  detectRuntime: () => invoke<runtimeOverview>("detectRuntime"),
  probeRuntimeUrl: (url: string) => invoke<runtimeOverview>("probeRuntimeUrl", { url }),
  saveRuntimeSettings: (settings: runtimeSettings, completeOnboarding: boolean) =>
    invoke<runtimeSettings>("saveRuntimeSettings", { settings, completeOnboarding }),
  completeOnboarding: () => invoke<void>("completeOnboarding"),
  pickSourceFiles: () => invoke<string[]>("pickSourceFiles"),
  addSourceFiles: (notebookId: string, paths: string[]) =>
    invoke<addResult[]>("addSourceFiles", { notebookId, paths }),
  addPastedText: (notebookId: string, title: string, text: string) =>
    invoke<addResult>("addPastedText", { notebookId, title, text }),
  listSources: (notebookId: string) => invoke<sourceSummary[]>("listSources", { notebookId }),
  getSourceDetail: (sourceId: string) => invoke<sourceDetail>("getSourceDetail", { sourceId }),
  getSourceCapacity: (notebookId: string) => invoke<sourceCapacity>("getSourceCapacity", { notebookId }),
  renameSource: (sourceId: string, title: string) => invoke<sourceSummary>("renameSource", { sourceId, title }),
  deleteSource: (sourceId: string) => invoke<void>("deleteSource", { sourceId }),
  retrySource: (sourceId: string) => invoke<void>("retrySource", { sourceId }),
  setSourcesSelected: (notebookId: string, sourceIds: string[] | null, selected: boolean) =>
    invoke<void>("setSourcesSelected", { notebookId, sourceIds, selected }),
  getSidecarHealth: () => invoke<sidecarHealth>("getSidecarHealth"),
  restartSidecar: () => invoke<sidecarHealth>("restartSidecar"),
  getStartupProgress: () => invoke<startupProgress>("getStartupProgress"),
  getRuntimeControl: () => invoke<runtimeControl>("getRuntimeControl"),
  setRuntimeAutoManage: (enabled: boolean) => invoke<runtimeControl>("setRuntimeAutoManage", { enabled }),
  dismissRuntimeIssue: () => invoke<void>("dismissRuntimeIssue"),
  /** Splash disembunyikan sampai isinya siap digambar, agar tidak tampil kosong sesaat. */
  showCurrentWindow: () => getCurrentWindow().show(),
  onStartupProgress: (handler: (progress: startupProgress) => void): Promise<UnlistenFn> =>
    listen<startupProgress>("startupProgress", (event) => handler(event.payload)),
  /** Model selesai dimuat ulang setelah pengaturan diganti, berhasil atau gagal. */
  onRuntimeModelsChanged: (handler: () => void): Promise<UnlistenFn> => listen("runtimeModelsChanged", () => handler()),
  listChat: (notebookId: string) => invoke<chatMessage[]>("listChat", { notebookId }),
  /** Jawaban di-stream lewat `onEvent`; promise selesai setelah pertanyaan lanjutan dibuat. */
  askQuestion: (notebookId: string, question: string, onEvent: (event: chatEvent) => void) =>
    invoke<chatMessage>("askQuestion", { notebookId, question, onEvent: eventChannel(onEvent) }),
  regenerateAnswer: (notebookId: string, onEvent: (event: chatEvent) => void) =>
    invoke<chatMessage>("regenerateAnswer", { notebookId, onEvent: eventChannel(onEvent) }),
  cancelAnswer: (notebookId: string) => invoke<void>("cancelAnswer", { notebookId }),
  setMessageFeedback: (messageId: string, feedback: -1 | 0 | 1) =>
    invoke<void>("setMessageFeedback", { messageId, feedback }),
  clearChat: (notebookId: string) => invoke<void>("clearChat", { notebookId }),
  getChatConfig: (notebookId: string) => invoke<chatConfig>("getChatConfig", { notebookId }),
  saveChatConfig: (notebookId: string, config: chatConfig) =>
    invoke<chatConfig>("saveChatConfig", { notebookId, config }),
  /** Event dari Rust setiap kali sumber sebuah notebook berubah (status, progres, judul). */
  listNotes: (notebookId: string) => invoke<note[]>("listNotes", { notebookId }),
  createNote: (notebookId: string, title: string, content: string) =>
    invoke<note>("createNote", { notebookId, title, content }),
  updateNote: (noteId: string, title: string, content: string) => invoke<note>("updateNote", { noteId, title, content }),
  deleteNote: (noteId: string) => invoke<void>("deleteNote", { noteId }),
  saveResponseToNote: (messageId: string) => invoke<note>("saveResponseToNote", { messageId }),
  convertNoteToSource: (noteId: string) => invoke<addResult>("convertNoteToSource", { noteId }),
  onNotesChanged: (handler: (notebookId: string) => void): Promise<UnlistenFn> =>
    listen<{ notebookId: string }>("notesChanged", (event) => handler(event.payload.notebookId)),
  onSourcesChanged: (handler: (notebookId: string) => void): Promise<UnlistenFn> =>
    listen<{ notebookId: string }>("sourcesChanged", (event) => handler(event.payload.notebookId)),
  /** File yang diseret ke jendela aplikasi (SRC-01). Event HTML drag tidak terpicu untuk file dari OS. */
  onFileDrag: (handlers: { onHover: (hovering: boolean) => void; onDrop: (paths: string[]) => void }): Promise<UnlistenFn> =>
    getCurrentWebview().onDragDropEvent((event) => {
      const payload = event.payload;
      if (payload.type === "enter" || payload.type === "over") handlers.onHover(true);
      else if (payload.type === "leave") handlers.onHover(false);
      else {
        handlers.onHover(false);
        handlers.onDrop(payload.paths);
      }
    }),
};
