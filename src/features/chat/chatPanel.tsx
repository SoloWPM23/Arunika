// Panel chat notebook: thread tersimpan, jawaban yang di-stream, sitasi, aksi jawaban, dan composer.
import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import logoUrl from "../../assets/arunikaLogo.svg";
import { Button, IconButton } from "../../components/button";
import { Icon } from "../../components/icon";
import { Modal } from "../../components/modal";
import { tauriApi, type chatCitation, type chatEvent, type chatMessage } from "../../lib/tauriApi";
import { AnswerText, answerParagraphs } from "./answerText";
import { ConfigureChatDialog } from "./configureChatDialog";
import styles from "./chatPanel.module.css";

// Jawaban yang sedang di-stream.
type liveAnswer = { messageId: string | null; reasoning: string; content: string };

type chatPanelProps = {
  className: string;
  notebookId: string;
  usableSourceCount: number;
  modelName: (modelId: string) => string;
  onOpenCitation: (citation: chatCitation) => void;
  savedMessageIds: ReadonlySet<string>;
  queuedQuestion?: { id: number; text: string } | null;
};

// Mengambil teks jawaban tanpa penanda sitasi untuk Copy.
export function plainAnswer(content: string): string {
  return answerParagraphs(content)
    .map((segments) => segments.map((segment) => (segment.kind === "text" ? segment.text : "")).join(""))
    .join("\n\n");
}

// Panel chat notebook.
export function ChatPanel({
  className,
  notebookId,
  usableSourceCount,
  modelName,
  onOpenCitation,
  savedMessageIds,
  queuedQuestion,
}: chatPanelProps) {
  const { t } = useTranslation();
  const [messages, setMessages] = useState<chatMessage[]>([]);
  const [live, setLive] = useState<liveAnswer | null>(null);
  const [showThinking, setShowThinking] = useState(false);
  const [question, setQuestion] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [menuOpen, setMenuOpen] = useState(false);
  const [clearing, setClearing] = useState(false);
  const [configuring, setConfiguring] = useState(false);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [savingId, setSavingId] = useState<string | null>(null);
  const threadRef = useRef<HTMLDivElement>(null);
  const followRef = useRef(true);
  const userScrollAt = useRef(0);
  const busy = live !== null;

  useEffect(() => {
    tauriApi
      .listChat(notebookId)
      .then(setMessages)
      .catch((reason) => setError(String(reason)));
  }, [notebookId]);

  useEffect(() => {
    const thread = threadRef.current;
    if (thread && followRef.current) thread.scrollTop = thread.scrollHeight;
  }, [messages, live]);

  // Mencatat waktu gestur gulir pengguna di thread.
  const markUserScroll = () => {
    userScrollAt.current = performance.now();
  };

  // Mengikuti thread ke bawah hanya jika pengguna menggulir sampai dekat akhir; scroll tanpa gestur pengguna diabaikan.
  const onScroll = () => {
    if (performance.now() - userScrollAt.current > 500) return;
    const thread = threadRef.current;
    if (thread) followRef.current = thread.scrollHeight - thread.scrollTop - thread.clientHeight < 80;
  };

  // Menerapkan event jawaban ke pesan dan jawaban yang sedang di-stream.
  const onEvent = useCallback((event: chatEvent) => {
    switch (event.kind) {
      case "started":
        setLive({ messageId: event.assistantMessage.id, reasoning: "", content: "" });
        setMessages((current) => {
          const userIndex = current.findIndex((message) => message.id === event.userMessage.id);
          const base = userIndex >= 0 ? current.slice(0, userIndex + 1) : [...current, event.userMessage];
          return [...base, event.assistantMessage];
        });
        break;
      case "token":
        setLive((current) =>
          current && {
            ...current,
            [event.channel]: current[event.channel] + event.delta,
          },
        );
        break;
      case "answer":
        setLive(null);
        setMessages((current) => current.map((message) => (message.id === event.message.id ? event.message : message)));
        break;
      case "suggestions":
        setMessages((current) =>
          current.map((message) =>
            message.id === event.messageId ? { ...message, suggestedQuestions: event.questions } : message,
          ),
        );
        break;
    }
  }, []);

  // Menyiapkan state stream lalu menjalankan permintaan jawaban.
  const run = async (start: () => Promise<unknown>) => {
    setError(null);
    setShowThinking(false);
    followRef.current = true;
    setLive({ messageId: null, reasoning: "", content: "" });
    try {
      await start();
    } catch (reason) {
      setError(String(reason));
    } finally {
      setLive(null);
    }
  };

  // Mengirim pertanyaan jika ada sumber dan tidak ada jawaban yang berjalan.
  const ask = (text: string) => {
    const trimmed = text.trim();
    if (!trimmed || busy || usableSourceCount === 0) return;
    setQuestion("");
    void run(() => tauriApi.askQuestion(notebookId, trimmed, onEvent));
  };

  useEffect(() => {
    if (!queuedQuestion) return;
    if (busy) setQuestion(queuedQuestion.text);
    else ask(queuedQuestion.text);
  }, [queuedQuestion?.id]);

  // Mengirim pertanyaan dari form.
  const submit = (event: FormEvent) => {
    event.preventDefault();
    ask(question);
  };

  // Menyalin jawaban tanpa sitasi dan menampilkan tanda Copied sebentar.
  const copy = async (message: chatMessage) => {
    await navigator.clipboard.writeText(plainAnswer(message.content));
    setCopiedId(message.id);
    window.setTimeout(() => setCopiedId((current) => (current === message.id ? null : current)), 1500);
  };

  // Menyimpan jawaban sebagai catatan.
  const saveToNote = async (message: chatMessage) => {
    setSavingId(message.id);
    try {
      await tauriApi.saveResponseToNote(message.id);
    } catch (reason) {
      setError(String(reason));
    } finally {
      setSavingId(null);
    }
  };

  // Memberi atau membatalkan feedback jawaban.
  const rate = (message: chatMessage, value: 1 | -1) => {
    const feedback = message.feedback === value ? 0 : value;
    setMessages((current) => current.map((item) => (item.id === message.id ? { ...item, feedback } : item)));
    void tauriApi.setMessageFeedback(message.id, feedback).catch((reason) => setError(String(reason)));
  };

  // Menghapus riwayat chat.
  const clearHistory = async () => {
    setClearing(false);
    try {
      await tauriApi.clearChat(notebookId);
      setMessages([]);
    } catch (reason) {
      setError(String(reason));
    }
  };

  const lastAssistant = [...messages].reverse().find((message) => message.role === "assistant");

  // Menampilkan satu jawaban beserta status, aksi, dan saran pertanyaannya.
  const renderAssistant = (message: chatMessage) => {
    const streaming = message.status === "streaming";
    const isLast = message.id === lastAssistant?.id;
    const content = streaming ? (live?.messageId === message.id ? live.content : "") : message.content;
    const reasoning = streaming && live?.messageId === message.id ? live.reasoning : "";
    const seconds = message.durationMs !== null ? (message.durationMs / 1000).toFixed(1) : null;
    const failureKey = `chat.failed.${message.errorKind ?? "internal"}`;
    return (
      <article key={message.id} className={styles.assistant} aria-busy={streaming}>
        <div className={styles.byline}>
          <span className={styles.mark}>
            <img src={logoUrl} alt="" />
          </span>
          <span className={styles.name}>Arunika</span>
          {message.status === "complete" && message.modelId && seconds && (
            <span className={styles.meta}>
              {t("chat.meta", { model: modelName(message.modelId), count: message.citations.length, seconds })}
            </span>
          )}
        </div>
        {streaming && (reasoning || !content) && (
          <div className={styles.thinking}>
            <button
              type="button"
              className={styles.thinkingToggle}
              aria-expanded={showThinking}
              onClick={() => setShowThinking((open) => !open)}
            >
              {t("chat.thinking")}
              <Icon name={showThinking ? "chevronDown" : "chevronRight"} size={16} />
            </button>
            {showThinking && reasoning && <p className={styles.reasoning}>{reasoning}</p>}
          </div>
        )}
        {content && <AnswerText content={content} citations={message.citations} onOpenCitation={onOpenCitation} />}
        {message.status === "notFound" && <p className={styles.notice}>{t("chat.notFound")}</p>}
        {message.status === "cancelled" && <p className={styles.notice}>{t("chat.stopped")}</p>}
        {message.status === "failed" && (
          <p className={styles.failure} role="alert">
            <Icon name="alert" size={16} />
            {t(failureKey, { defaultValue: t("chat.failed.internal") })}
          </p>
        )}
        {!streaming && (
          <div className={styles.actions}>
            {message.status === "complete" && (
              <>
                <Button
                  icon={savedMessageIds.has(message.id) ? "check" : "pin"}
                  disabled={savedMessageIds.has(message.id) || savingId === message.id}
                  onClick={() => void saveToNote(message)}
                >
                  {savedMessageIds.has(message.id) ? t("chat.savedToNote") : t("chat.saveToNote")}
                </Button>
                <IconButton
                  icon={copiedId === message.id ? "check" : "copy"}
                  label={copiedId === message.id ? t("chat.copied") : t("chat.copy")}
                  onClick={() => void copy(message)}
                />
                <IconButton
                  icon="thumbsUp"
                  label={t("chat.goodResponse")}
                  aria-pressed={message.feedback === 1}
                  className={message.feedback === 1 ? styles.rated : undefined}
                  onClick={() => rate(message, 1)}
                />
                <IconButton
                  icon="thumbsDown"
                  label={t("chat.badResponse")}
                  aria-pressed={message.feedback === -1}
                  className={message.feedback === -1 ? styles.rated : undefined}
                  onClick={() => rate(message, -1)}
                />
              </>
            )}
            {isLast && (
              <IconButton
                icon="refresh"
                label={t("chat.regenerate")}
                disabled={busy}
                onClick={() => void run(() => tauriApi.regenerateAnswer(notebookId, onEvent))}
              />
            )}
          </div>
        )}
        {isLast && !busy && message.suggestedQuestions.length > 0 && (
          <ul className={styles.suggestions} aria-label={t("chat.suggestions")}>
            {message.suggestedQuestions.map((text) => (
              <li key={text}>
                <button
                  type="button"
                  className={styles.chip}
                  disabled={usableSourceCount === 0}
                  onClick={() => ask(text)}
                >
                  {text}
                </button>
              </li>
            ))}
          </ul>
        )}
      </article>
    );
  };

  return (
    <section className={className} aria-label={t("notebook.chat")}>
      <div className={styles.header}>
        <h2 className={styles.title}>{t("notebook.chat")}</h2>
        <span className={styles.tools}>
          <IconButton small icon="slidersH" label={t("notebook.configureChat")} onClick={() => setConfiguring(true)} />
          <span className={styles.menuAnchor}>
            <IconButton
              small
              icon="more"
              label={t("notebook.chatActions")}
              aria-expanded={menuOpen}
              onClick={() => setMenuOpen((open) => !open)}
            />
            {menuOpen && (
              <div role="menu" className={styles.menu} onMouseLeave={() => setMenuOpen(false)}>
                <button
                  type="button"
                  role="menuitem"
                  className={styles.menuDanger}
                  disabled={messages.length === 0 || busy}
                  onClick={() => {
                    setMenuOpen(false);
                    setClearing(true);
                  }}
                >
                  <Icon name="trash" size={16} />
                  {t("chat.clearHistory")}
                </button>
              </div>
            )}
          </span>
        </span>
      </div>

      <div
        className={styles.thread}
        ref={threadRef}
        onScroll={onScroll}
        onWheel={markUserScroll}
        onTouchMove={markUserScroll}
        onPointerDown={markUserScroll}
        onKeyDown={markUserScroll}
      >
        {messages.length === 0 ? (
          <div className={styles.empty}>
            <Icon name="chat" size={32} />
            <p>{usableSourceCount > 0 ? t("chat.emptyReady") : t("notebook.chatEmpty")}</p>
          </div>
        ) : (
          <div className={styles.column}>
            {messages.map((message, index) =>
              message.role === "user" ? (
                <div key={message.id} className={styles.userRow}>
                  {index > 0 && <hr className={styles.divider} />}
                  <p className={styles.bubble}>{message.content}</p>
                </div>
              ) : (
                renderAssistant(message)
              ),
            )}
          </div>
        )}
      </div>

      <div className={styles.composerArea}>
        {error && (
          <p className={styles.error} role="alert">
            {error}
          </p>
        )}
        <form className={styles.composer} onSubmit={submit}>
          <input
            value={question}
            maxLength={4000}
            disabled={usableSourceCount === 0}
            placeholder={usableSourceCount > 0 ? t("notebook.askPlaceholder") : t("chat.emptyNoneSelected")}
            aria-label={t("notebook.askPlaceholder")}
            onChange={(event) => setQuestion(event.target.value)}
          />
          <span className={styles.count}>{t("chat.sourceCount", { count: usableSourceCount })}</span>
          {busy ? (
            <button
              type="button"
              className={styles.stop}
              aria-label={t("chat.stop")}
              onClick={() => void tauriApi.cancelAnswer(notebookId)}
            >
              <span className={styles.stopSquare} />
            </button>
          ) : (
            <button
              type="submit"
              className={styles.send}
              aria-label={t("chat.send")}
              disabled={!question.trim() || usableSourceCount === 0}
            >
              <Icon name="arrowUp" size={18} />
            </button>
          )}
        </form>
        <p className={styles.disclaimer}>{t("notebook.disclaimer")}</p>
      </div>

      {clearing && (
        <Modal
          title={t("chat.clearTitle")}
          onClose={() => setClearing(false)}
          actions={
            <>
              <Button variant="ghost" onClick={() => setClearing(false)}>
                {t("common.cancel")}
              </Button>
              <Button variant="danger" icon="trash" onClick={() => void clearHistory()}>
                {t("chat.clear")}
              </Button>
            </>
          }
        >
          <p>{t("chat.clearBody")}</p>
        </Modal>
      )}
      {configuring && <ConfigureChatDialog notebookId={notebookId} onClose={() => setConfiguring(false)} />}
    </section>
  );
}
