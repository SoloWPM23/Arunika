// Daftar Notes di panel Studio (layar 03, komponen Note/Card). Output Studio ikut tampil di sini
// setelah Milestone 7 (NTE-03).
import { useTranslation } from "react-i18next";
import { Icon } from "../../components/icon";
import type { note, noteKind } from "../../lib/tauriApi";
import { plainAnswer } from "../chat/chatPanel";
import styles from "./notesList.module.css";

export const noteKindIcon: Record<noteKind, string> = {
  manual: "edit",
  savedResponse: "bookmark",
};

/** Cuplikan isi catatan tanpa sintaks Markdown dan nomor sitasi. */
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
};

export function NotesList({ notes, onOpen }: notesListProps) {
  const { t } = useTranslation();
  return (
    <ul className={styles.list}>
      {notes.map((item) => (
        <li key={item.id}>
          <button
            type="button"
            className={styles.card}
            aria-label={t("notes.open", { title: item.title })}
            onClick={() => onOpen(item.id)}
          >
            <span className={styles.kind}>
              <Icon name={noteKindIcon[item.kind]} size={16} />
              {t(`notes.kind.${item.kind}`)}
            </span>
            <span className={styles.title}>{item.title}</span>
            {noteExcerpt(item) && <span className={styles.excerpt}>{noteExcerpt(item)}</span>}
          </button>
        </li>
      ))}
    </ul>
  );
}
