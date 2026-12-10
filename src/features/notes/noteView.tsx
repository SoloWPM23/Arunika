// Catatan yang dibuka di panel Studio: editor catatan manual dengan autosave, atau tampilan saved response.
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button, IconButton } from "../../components/button";
import { Icon } from "../../components/icon";
import { Modal } from "../../components/modal";
import { tauriApi, type chatCitation, type note } from "../../lib/tauriApi";
import { AnswerText } from "../chat/answerText";
import { noteKindIcon } from "./notesList";
import styles from "./noteView.module.css";

// Jeda setelah pengguna berhenti mengetik sebelum catatan disimpan.
export const autosaveDelayMs = 800;

// Isi catatan yang menunggu disimpan.
type draft = { title: string; content: string };
// Status penyimpanan catatan.
type saveState = "idle" | "saving" | "saved" | { error: string };

type noteViewProps = {
  notebookId: string;
  note: note | null;
  onClose: () => void;
  onOpenCitation: (citation: chatCitation) => void;
};

// Editor atau tampilan satu catatan beserta Convert to source dan Delete.
export function NoteView({ notebookId, note, onClose, onOpenCitation }: noteViewProps) {
  const { t } = useTranslation();
  const editable = note === null || note.kind === "manual";
  const [title, setTitle] = useState(note?.title ?? "");
  const [content, setContent] = useState(note?.contentMarkdown ?? "");
  const [saveState, setSaveState] = useState<saveState>("idle");
  const [notice, setNotice] = useState<string | null>(null);
  const [deleting, setDeleting] = useState(false);
  const noteId = useRef(note?.id ?? null);
  const pending = useRef<draft | null>(null);
  const timer = useRef<number | undefined>(undefined);
  const chain = useRef<Promise<void>>(Promise.resolve());

  // Menyimpan draft yang tertunda secara berurutan, membuat catatan baru jika belum ada.
  const flush = () => {
    window.clearTimeout(timer.current);
    const next = pending.current;
    pending.current = null;
    if (next) {
      chain.current = chain.current.then(async () => {
        const savedTitle = next.title.trim() || t("notes.untitled");
        try {
          if (noteId.current) {
            await tauriApi.updateNote(noteId.current, savedTitle, next.content);
          } else if (next.title.trim() || next.content.trim()) {
            noteId.current = (await tauriApi.createNote(notebookId, savedTitle, next.content)).id;
          }
          setSaveState(pending.current ? "saving" : "saved");
        } catch (reason) {
          setSaveState({ error: String(reason) });
        }
      });
    }
    return chain.current;
  };

  // Menerapkan perubahan dan menjadwalkan autosave.
  const change = (next: draft) => {
    setTitle(next.title);
    setContent(next.content);
    setSaveState("saving");
    pending.current = next;
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => void flush(), autosaveDelayMs);
  };

  const flushRef = useRef(flush);
  flushRef.current = flush;
  useEffect(() => () => void flushRef.current(), []);

  // Menyimpan draft lalu menutup catatan.
  const close = async () => {
    await flush();
    onClose();
  };

  // Menyimpan draft lalu menjadikan catatan sumber baru.
  const convert = async () => {
    setNotice(null);
    await flush();
    if (!noteId.current) return;
    try {
      const result = await tauriApi.convertNoteToSource(noteId.current);
      if (result.status === "added") setNotice(t("notes.converted"));
      else if (result.status === "duplicate") setNotice(t("notes.convertDuplicate", { title: result.message ?? "" }));
      else if (result.status === "limit") setNotice(t("notes.convertLimit"));
      else setNotice(result.message ?? result.status);
    } catch (reason) {
      setNotice(String(reason));
    }
  };

  // Membatalkan autosave, menunggu penyimpanan yang berjalan, lalu menghapus catatan.
  const remove = async () => {
    setDeleting(false);
    window.clearTimeout(timer.current);
    pending.current = null;
    await chain.current;
    try {
      if (noteId.current) await tauriApi.deleteNote(noteId.current);
      onClose();
    } catch (reason) {
      setNotice(String(reason));
    }
  };

  const shownTitle = (editable ? title : note?.title)?.trim() || t("notes.untitled");
  const hasContent = editable ? content.trim().length > 0 : true;

  return (
    <>
      <div className={styles.header}>
        <IconButton icon="chevronLeft" label={t("notes.back")} onClick={() => void close()} />
        <h2 className={styles.headerTitle}>{t("notebook.notes")}</h2>
      </div>

      <div className={styles.body}>
        <span className={styles.kind}>
          <Icon name={noteKindIcon[note?.kind ?? "manual"]} size={16} />
          {t(`notes.kind.${note?.kind ?? "manual"}`)}
        </span>
        {editable ? (
          <>
            <input
              className={styles.titleInput}
              aria-label={t("notes.titleLabel")}
              placeholder={t("notes.untitled")}
              value={title}
              maxLength={200}
              onChange={(event) => change({ title: event.target.value, content })}
            />
            <textarea
              className={styles.editor}
              aria-label={t("notes.bodyLabel")}
              placeholder={t("notes.bodyPlaceholder")}
              value={content}
              autoFocus={note === null}
              onChange={(event) => change({ title, content: event.target.value })}
            />
          </>
        ) : (
          <>
            <h3 className={styles.title}>{note?.title}</h3>
            <AnswerText content={note?.contentMarkdown ?? ""} citations={note?.citations ?? []} onOpenCitation={onOpenCitation} />
            <p className={styles.hint}>{t("notes.readOnly")}</p>
          </>
        )}
      </div>

      <div className={styles.footer}>
        <span className={styles.status} role="status">
          {notice ??
            (typeof saveState === "object"
              ? t("notes.saveFailed", { error: saveState.error })
              : saveState === "idle"
                ? ""
                : t(`notes.${saveState}`))}
        </span>
        <Button icon="fileText" disabled={!hasContent} onClick={() => void convert()}>
          {t("notes.convert")}
        </Button>
        <IconButton icon="trash" label={t("notes.delete")} onClick={() => setDeleting(true)} />
      </div>

      {deleting && (
        <Modal
          title={t("notes.deleteTitle")}
          onClose={() => setDeleting(false)}
          actions={
            <>
              <Button variant="ghost" onClick={() => setDeleting(false)}>
                {t("common.cancel")}
              </Button>
              <Button variant="danger" icon="trash" onClick={() => void remove()}>
                {t("notes.delete")}
              </Button>
            </>
          }
        >
          <p>{t("notes.deleteBody", { title: shownTitle })}</p>
        </Modal>
      )}
    </>
  );
}
