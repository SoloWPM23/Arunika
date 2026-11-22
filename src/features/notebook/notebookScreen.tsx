// Layout notebook tiga panel (layar 03). Panel Sources berisi daftar sumber atau source viewer
// (layar 09), panel tengah berisi chat, dan panel Studio berisi tile Studio (Milestone 7) serta
// daftar Notes, yang diganti editor catatan saat sebuah catatan dibuka (NTE-01 sampai NTE-04).
// Fitur v1 yang belum dibuat tampil nonaktif, fitur v2+ tampil terkunci (STD-01, SRC-03).
import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Button, IconButton } from "../../components/button";
import { Icon } from "../../components/icon";
import { LockedFeature } from "../../components/lockedFeature";
import { Modal } from "../../components/modal";
import { tauriApi, type chatCitation, type note, type notebookSummary, type sourceSummary } from "../../lib/tauriApi";
import { ChatPanel } from "../chat/chatPanel";
import { NoteView } from "../notes/noteView";
import { NotesList } from "../notes/notesList";
import { AddSourcesDialog } from "../sources/addSourcesDialog";
import { SourceList } from "../sources/sourceList";
import { SourceViewer } from "../sources/sourceViewer";
import styles from "./notebookScreen.module.css";

type studioTile = { key: string; icon: string; locked: boolean };

export const studioTiles: studioTile[] = [
  { key: "audioOverview", icon: "headphones", locked: true },
  { key: "videoOverview", icon: "video", locked: true },
  { key: "mindMap", icon: "mindMap", locked: false },
  { key: "reports", icon: "report", locked: false },
  { key: "flashcards", icon: "flashcards", locked: false },
  { key: "quiz", icon: "quiz", locked: false },
  { key: "infographic", icon: "chart", locked: true },
  { key: "slideDeck", icon: "slides", locked: true },
  { key: "dataTable", icon: "table", locked: true },
];

function StudioTile({ tile }: { tile: studioTile }) {
  const { t } = useTranslation();
  // Tile terkunci memakai ikon gembok di posisi ikon pensil (Customize).
  const body = (
    <>
      <span className={styles.tileTop}>
        <Icon name={tile.icon} size={18} />
        <Icon name={tile.locked ? "lock" : "edit"} size={16} />
      </span>
      <span className={styles.tileLabel}>{t(`studio.${tile.key}`)}</span>
    </>
  );
  if (tile.locked) {
    return (
      <LockedFeature>
        <div className={styles.tile}>{body}</div>
      </LockedFeature>
    );
  }
  return (
    <button type="button" className={styles.tile} disabled>
      {body}
    </button>
  );
}

function PanelHeader({ title, children }: { title: string; children?: ReactNode }) {
  return (
    <div className={styles.panelHeader}>
      <h2 className={styles.panelTitle}>{title}</h2>
      {children}
    </div>
  );
}

type notebookScreenProps = {
  notebook: notebookSummary;
  embeddingModel: string | null;
  /** Nama tampilan model dari key yang tersimpan di jawaban (CHT-09). */
  modelName: (modelId: string) => string;
};

type citedPassage = { charStart: number; charEnd: number; number: number };

export function NotebookScreen({ notebook, embeddingModel, modelName }: notebookScreenProps) {
  const { t } = useTranslation();
  const [sources, setSources] = useState<sourceSummary[]>([]);
  const [viewing, setViewing] = useState<string | null>(null);
  const [cited, setCited] = useState<citedPassage | null>(null);
  const [deletedCitation, setDeletedCitation] = useState<chatCitation | null>(null);
  const [adding, setAdding] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notes, setNotes] = useState<note[]>([]);
  // "new" berarti catatan manual yang belum tersimpan; id catatan dibuat saat isinya pertama kali disimpan.
  const [openNote, setOpenNote] = useState<string | null>(null);

  const refresh = useCallback(() => {
    tauriApi
      .listSources(notebook.id)
      .then(setSources)
      .catch((reason) => setError(String(reason)));
  }, [notebook.id]);

  useEffect(() => {
    refresh();
    let unlisten: (() => void) | undefined;
    let active = true;
    void tauriApi
      .onSourcesChanged((notebookId) => notebookId === notebook.id && refresh())
      .then((stop) => (active ? (unlisten = stop) : stop()));
    return () => {
      active = false;
      unlisten?.();
    };
  }, [notebook.id, refresh]);

  const refreshNotes = useCallback(() => {
    tauriApi
      .listNotes(notebook.id)
      .then(setNotes)
      .catch((reason) => setError(String(reason)));
  }, [notebook.id]);

  useEffect(() => {
    refreshNotes();
    let unlisten: (() => void) | undefined;
    let active = true;
    void tauriApi
      .onNotesChanged((notebookId) => notebookId === notebook.id && refreshNotes())
      .then((stop) => (active ? (unlisten = stop) : stop()));
    return () => {
      active = false;
      unlisten?.();
    };
  }, [notebook.id, refreshNotes]);

  const savedMessageIds = useMemo(
    () => new Set(notes.flatMap((item) => (item.originMessageId ? [item.originMessageId] : []))),
    [notes],
  );
  const shownNote = notes.find((item) => item.id === openNote);
  const editingNote = openNote === "new" || shownNote !== undefined;

  const viewed = sources.find((source) => source.id === viewing);
  const usableSourceCount = sources.filter((source) => source.status === "ready" && source.isSelected).length;

  const openSource = (sourceId: string | null) => {
    setCited(null);
    setViewing(sourceId);
  };

  // Sitasi membuka passage di viewer (layar 09); sumber yang sudah dihapus ditampilkan dari kutipan tersimpan.
  const openCitation = (citation: chatCitation) => {
    if (citation.sourceId === null || citation.charStart === null || citation.charEnd === null) {
      setDeletedCitation(citation);
      return;
    }
    setViewing(citation.sourceId);
    setCited({ charStart: citation.charStart, charEnd: citation.charEnd, number: citation.number });
  };

  return (
    <main
      className={[styles.layout, viewed && styles.layoutViewer, editingNote && styles.layoutNote]
        .filter(Boolean)
        .join(" ")}
    >
      <section className={styles.panel} aria-label={t("notebook.sources")}>
        {viewed ? (
          <div className={styles.viewerHeader}>
            <IconButton icon="chevronLeft" label={t("viewer.back")} onClick={() => openSource(null)} />
            <h2 className={styles.viewerTitle}>{viewed.title}</h2>
            <IconButton small icon="panelLeft" label={t("notebook.collapsePanel")} disabled />
          </div>
        ) : (
          <PanelHeader title={t("notebook.sources")}>
            <IconButton small icon="panelLeft" label={t("notebook.collapsePanel")} disabled />
          </PanelHeader>
        )}
        {/* Layar 09: tombol Add dan Discover disembunyikan selama viewer terbuka. */}
        {!viewed && (
          <div className={styles.sourceActions}>
            <Button icon="plus" onClick={() => setAdding(true)}>
              {t("notebook.addSource")}
            </Button>
            <LockedFeature>
              <Button icon="compass" tabIndex={-1}>
                {t("notebook.discover")}
                <Icon name="lock" size={14} />
              </Button>
            </LockedFeature>
          </div>
        )}
        {error && (
          <p className={styles.error} role="alert">
            {error}
          </p>
        )}
        {viewed ? (
          <SourceViewer
            key={viewed.id}
            sourceId={viewed.id}
            highlight={cited ?? undefined}
            citedNumber={cited?.number}
          />
        ) : sources.length === 0 ? (
          <p className={styles.empty}>{t("notebook.sourcesEmpty")}</p>
        ) : (
          <SourceList
            notebookId={notebook.id}
            sources={sources}
            embeddingModel={embeddingModel}
            onOpenSource={openSource}
            onError={setError}
          />
        )}
      </section>

      <ChatPanel
        className={styles.panel}
        notebookId={notebook.id}
        usableSourceCount={usableSourceCount}
        modelName={modelName}
        onOpenCitation={openCitation}
        savedMessageIds={savedMessageIds}
      />

      <section className={styles.panel} aria-label={t("notebook.studio")}>
        {editingNote ? (
          <NoteView
            key={openNote}
            notebookId={notebook.id}
            note={shownNote ?? null}
            onClose={() => setOpenNote(null)}
            onOpenCitation={openCitation}
          />
        ) : (
          <>
            <PanelHeader title={t("notebook.studio")}>
              <IconButton small icon="panelLeft" label={t("notebook.collapsePanel")} disabled />
            </PanelHeader>
            <div className={styles.studioGrid}>
              {studioTiles.map((tile) => (
                <StudioTile key={tile.key} tile={tile} />
              ))}
            </div>
            <div className={styles.notesHeader}>
              <h3 className={styles.notesTitle}>{t("notebook.notes")}</h3>
              <Button variant="ghost" icon="plus" onClick={() => setOpenNote("new")}>
                {t("notebook.addNote")}
              </Button>
            </div>
            {notes.length === 0 ? (
              <p className={styles.empty}>{t("notebook.notesEmpty")}</p>
            ) : (
              <NotesList notes={notes} onOpen={setOpenNote} />
            )}
          </>
        )}
      </section>
      {adding && <AddSourcesDialog notebookId={notebook.id} onClose={() => setAdding(false)} />}
      {deletedCitation && (
        <Modal
          title={t("chat.deletedTitle")}
          onClose={() => setDeletedCitation(null)}
          actions={
            <Button variant="primary" onClick={() => setDeletedCitation(null)}>
              {t("common.close")}
            </Button>
          }
        >
          <p>{t("chat.deletedBody", { title: deletedCitation.sourceTitle })}</p>
          <blockquote className={styles.excerpt}>{deletedCitation.excerpt}</blockquote>
        </Modal>
      )}
    </main>
  );
}
