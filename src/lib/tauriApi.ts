// Pembungkus bertipe untuk command dan event Tauri; komponen tidak memanggil invoke langsung.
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

// Perkiraan ukuran file export tanpa dan dengan indeks pencarian.
export type exportEstimate = { baseBytes: number; indexBytes: number };

// Ringkasan arsip .arunika yang lolos validasi.
export type archiveInfo = {
  notebookId: string;
  notebookTitle: string;
  exists: boolean;
  counts: { sources: number; chunks: number; notes: number; studioOutputs: number };
};

// Cara import saat notebook yang sama mungkin sudah ada.
export type importMode = "new" | "replace" | "copy";

// Progres atau hasil export dan import dari event archiveProgress.
export type archiveProgress = {
  taskId: string;
  operation: "export" | "import";
  status: "running" | "done" | "failed";
  path: string;
  progress?: number;
  notebookId?: string;
  errorKind?: string;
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

// Panel notebook yang bisa diciutkan.
export type collapsiblePanel = "sources" | "studio";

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

// Ketersediaan kendali otomatis LM Studio.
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
// Langkah penutupan aplikasi yang ditampilkan overlay.
export type shutdownStep = "stoppingWork" | "releasingModels" | "stoppingSidecar" | "closingData" | "done";
export type runtimeControl = { availability: controlAvailability; enabled: boolean; issue: runtimeIssue | null };

// Sitasi beserta lokasi passage-nya jika sumber masih ada.
export type chatCitation = {
  number: number;
  chunkId: number | null;
  sourceId: string | null;
  sourceTitle: string;
  excerpt: string;
  charStart: number | null;
  charEnd: number | null;
};
export type chatStatus = "streaming" | "complete" | "cancelled" | "failed" | "notFound";
export type studioType = "report" | "flashcards" | "quiz" | "mindMap";
export type reportTemplate = "briefingDoc" | "studyGuide" | "custom";
export type studioStatus = "queued" | "running" | "ready" | "failed" | "cancelled";
export type itemCount = "fewer" | "standard" | "more";
export type difficulty = "easy" | "medium" | "hard";

// Satu kartu Flashcards dengan nomor sitasi passage.
export type flashcardItem = { question: string; answer: string; citations: number[] };
// Satu soal Quiz empat opsi dengan nomor sitasi passage.
export type quizItem = { prompt: string; options: string[]; correctIndex: number; explanation: string; citations: number[] };
// Tanda hafal satu kartu.
export type flashcardState = { cardIndex: number; status: "known" | "unknown" };
// Jawaban satu soal dalam percobaan.
export type quizAnswer = { questionIndex: number; selectedIndex: number; isCorrect: boolean };
// Satu percobaan Quiz beserta jawaban dan skornya.
export type quizAttempt = { id: string; startedAt: number; completedAt: number | null; score: number; answers: quizAnswer[] };

// Pilihan Customize output Studio; template untuk Report, jumlah dan kesulitan untuk Flashcards dan Quiz.
export type studioOptions = {
  template?: reportTemplate;
  focus: string;
  customPrompt: string;
  language: uiLanguage;
  count?: itemCount;
  difficulty?: difficulty;
};

// Ringkasan output Studio beserta progres job-nya.
export type studioSummary = {
  id: string;
  notebookId: string;
  type: studioType;
  subtype: reportTemplate | null;
  title: string;
  status: studioStatus;
  options: studioOptions;
  progress: number | null;
  progressLabel: string | null;
  errorKind: string | null;
  errorMessage: string | null;
  modelId: string | null;
  excerpt: string;
  sourceCount: number;
  createdAt: number;
  completedAt: number | null;
};

export type studioDetail = studioSummary & {
  contentMarkdown: string | null;
  contentJson: unknown;
  citations: chatCitation[];
};

export type noteKind = "manual" | "savedResponse";

// Catatan; saved response membawa salinan sitasi jawabannya.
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

// Membuat channel yang meneruskan event jawaban ke handler.
function eventChannel(onEvent: (event: chatEvent) => void): Channel<chatEvent> {
  const channel = new Channel<chatEvent>();
  channel.onmessage = onEvent;
  return channel;
}

// Command dan event Tauri yang dipakai frontend.
export const tauriApi = {
  getAppStatus: () => invoke<appStatus>("getAppStatus"),
  configureDataDir: (dataDir: string) => invoke<appStatus>("configureDataDir", { dataDir }),
  checkOneDrive: (dataDir: string) => invoke<boolean>("checkOneDrive", { dataDir }),
  pickDataDir: () => invoke<string | null>("pickDataDir"),
  startRuntimeServer: () => invoke<boolean>("startRuntimeServer"),
  moveDataDir: (target: string) => invoke<appStatus>("moveDataDir", { target }),
  openFolder: (path: string) => invoke<void>("openFolder", { path }),
  onDataMoveProgress: (handler: (progress: { step: string; progress: number }) => void): Promise<UnlistenFn> =>
    listen<{ step: string; progress: number }>("dataMoveProgress", (event) => handler(event.payload)),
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
  getCollapsedPanels: () => invoke<collapsiblePanel[]>("getCollapsedPanels"),
  saveCollapsedPanels: (panels: collapsiblePanel[]) => invoke<void>("saveCollapsedPanels", { panels }),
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
  getRerankEnabled: () => invoke<boolean>("getRerankEnabled"),
  setRerankEnabled: (enabled: boolean) => invoke<boolean>("setRerankEnabled", { enabled }),
  setRuntimeAutoManage: (enabled: boolean) => invoke<runtimeControl>("setRuntimeAutoManage", { enabled }),
  dismissRuntimeIssue: () => invoke<void>("dismissRuntimeIssue"),
  showCurrentWindow: () => getCurrentWindow().show(),
  onShutdownProgress: (handler: (step: shutdownStep) => void): Promise<UnlistenFn> =>
    listen<shutdownStep>("shutdownProgress", (event) => handler(event.payload)),
  onStartupProgress: (handler: (progress: startupProgress) => void): Promise<UnlistenFn> =>
    listen<startupProgress>("startupProgress", (event) => handler(event.payload)),
  onRuntimeModelsChanged: (handler: () => void): Promise<UnlistenFn> => listen("runtimeModelsChanged", () => handler()),
  listChat: (notebookId: string) => invoke<chatMessage[]>("listChat", { notebookId }),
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
  listNotes: (notebookId: string) => invoke<note[]>("listNotes", { notebookId }),
  createNote: (notebookId: string, title: string, content: string) =>
    invoke<note>("createNote", { notebookId, title, content }),
  updateNote: (noteId: string, title: string, content: string) => invoke<note>("updateNote", { noteId, title, content }),
  deleteNote: (noteId: string) => invoke<void>("deleteNote", { noteId }),
  saveResponseToNote: (messageId: string) => invoke<note>("saveResponseToNote", { messageId }),
  convertNoteToSource: (noteId: string) => invoke<addResult>("convertNoteToSource", { noteId }),
  getStudioOptions: (notebookId: string, kind: studioType) => invoke<studioOptions>("getStudioOptions", { notebookId, kind }),
  generateStudio: (notebookId: string, kind: studioType, options: studioOptions) =>
    invoke<studioSummary>("generateStudio", { notebookId, kind, options }),
  listStudioOutputs: (notebookId: string) => invoke<studioSummary[]>("listStudioOutputs", { notebookId }),
  getStudioOutput: (outputId: string) => invoke<studioDetail>("getStudioOutput", { outputId }),
  retryStudioOutput: (outputId: string) => invoke<void>("retryStudioOutput", { outputId }),
  renameStudioOutput: (outputId: string, title: string) => invoke<void>("renameStudioOutput", { outputId, title }),
  deleteStudioOutput: (outputId: string) => invoke<void>("deleteStudioOutput", { outputId }),
  getReportMarkdown: (outputId: string) => invoke<string>("getReportMarkdown", { outputId }),
  exportReportMarkdown: (outputId: string) => invoke<string | null>("exportReportMarkdown", { outputId }),
  exportMindMapPng: (outputId: string, png: number[]) => invoke<string | null>("exportMindMapPng", { outputId, png }),
  getFlashcardStates: (outputId: string) => invoke<flashcardState[]>("getFlashcardStates", { outputId }),
  setFlashcardState: (outputId: string, cardIndex: number, status: flashcardState["status"] | null) =>
    invoke<flashcardState[]>("setFlashcardState", { outputId, cardIndex, status }),
  resetFlashcardStates: (outputId: string) => invoke<void>("resetFlashcardStates", { outputId }),
  getQuizAttempts: (outputId: string) => invoke<quizAttempt[]>("getQuizAttempts", { outputId }),
  startQuizAttempt: (outputId: string) => invoke<quizAttempt[]>("startQuizAttempt", { outputId }),
  answerQuizQuestion: (outputId: string, attemptId: string, questionIndex: number, selectedIndex: number) =>
    invoke<quizAttempt[]>("answerQuizQuestion", { outputId, attemptId, questionIndex, selectedIndex }),
  getExportEstimate: (notebookId: string) => invoke<exportEstimate>("getExportEstimate", { notebookId }),
  exportNotebook: (notebookId: string, includeIndex: boolean): Promise<string | null> =>
    invoke<string | null>("exportNotebook", { notebookId, includeIndex }),
  pickArchive: () => invoke<string | null>("pickArchive"),
  takeOpenedArchive: () => invoke<string | null>("takeOpenedArchive"),
  onArchiveOpened: (handler: () => void): Promise<UnlistenFn> => listen("archiveOpened", handler),
  inspectArchive: (path: string) => invoke<archiveInfo>("inspectArchive", { path }),
  importNotebook: (path: string, mode: importMode) => invoke<string>("importNotebook", { path, mode }),
  onArchiveProgress: (handler: (progress: archiveProgress) => void): Promise<UnlistenFn> =>
    listen<archiveProgress>("archiveProgress", (event) => handler(event.payload)),
  onStudioChanged: (handler: (notebookId: string) => void): Promise<UnlistenFn> =>
    listen<{ notebookId: string }>("studioChanged", (event) => handler(event.payload.notebookId)),
  onNotesChanged: (handler: (notebookId: string) => void): Promise<UnlistenFn> =>
    listen<{ notebookId: string }>("notesChanged", (event) => handler(event.payload.notebookId)),
  onSourcesChanged: (handler: (notebookId: string) => void): Promise<UnlistenFn> =>
    listen<{ notebookId: string }>("sourcesChanged", (event) => handler(event.payload.notebookId)),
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
