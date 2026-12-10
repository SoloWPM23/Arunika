// Daftar Notes di panel Studio: catatan dan output Studio, yang terbaru di atas.
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Icon } from "../../components/icon";
import type { note, noteKind, studioSummary } from "../../lib/tauriApi";
import { plainAnswer } from "../chat/chatPanel";
import styles from "./notesList.module.css";

// Ikon untuk setiap jenis catatan.
export const noteKindIcon: Record<noteKind, string> = {
  manual: "edit",
  savedResponse: "bookmark",
};

// Membuat cuplikan catatan tanpa sintaks Markdown dan nomor sitasi.
export function noteExcerpt(item: note): string {
  const text = item.kind === "savedResponse" ? plainAnswer(item.contentMarkdown) : item.contentMarkdown;
  return text
    .split("\n")
    .map((line) => line.replace(/^\s*(#{1,6}\s|[-*+]\s|\d+[.)]\s|>\s?)/, "").replace(/[*`]/g, ""))
    .join(" ")
    .replace(/\s+/g, " ")
    .trim();
}

type notesListProps = {
  notes: note[];
  onOpen: (noteId: string) => void;
  outputs?: studioSummary[];
  renderOutput?: (output: studioSummary) => ReactNode;
};

// Item daftar beserta waktu urutnya.
type listItem = { time: number; key: string; content: ReactNode };

// Daftar catatan dan output Studio yang diurutkan dari yang terbaru.
export function NotesList({ notes, onOpen, outputs = [], renderOutput }: notesListProps) {
  const { t } = useTranslation();
  // Kartu satu catatan.
  const noteCard = (item: note) => (
    <button type="button" className={styles.card} aria-label={t("notes.open", { title: item.title })} onClick={() => onOpen(item.id)}>
      <span className={styles.kind}>
        <Icon name={noteKindIcon[item.kind]} size={16} />
        {t(`notes.kind.${item.kind}`)}
      </span>
      <span className={styles.title}>{item.title}</span>
      {noteExcerpt(item) && <span className={styles.excerpt}>{noteExcerpt(item)}</span>}
    </button>
  );
  const items: listItem[] = [
    ...notes.map((item) => ({ time: item.updatedAt, key: item.id, content: noteCard(item) })),
    ...outputs.map((output) => ({ time: output.createdAt, key: output.id, content: renderOutput?.(output) })),
  ].sort((a, b) => b.time - a.time);
  return (
    <ul className={styles.list}>
      {items.map((item) => (
        <li key={item.key}>{item.content}</li>
      ))}
    </ul>
  );
}
