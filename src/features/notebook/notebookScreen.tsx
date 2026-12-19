// Layar notebook tiga panel: Sources, chat atau output Studio, dan Studio dengan Notes.
import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Button, IconButton } from "../../components/button";
import { Icon } from "../../components/icon";
import { LockedFeature } from "../../components/lockedFeature";
import { Modal } from "../../components/modal";
import {
  tauriApi,
  type collapsiblePanel,
  type chatCitation,
  type note,
  type notebookSummary,
  type reportTemplate,
  type sourceSummary,
  type studioSummary,
  type studioType,
} from "../../lib/tauriApi";
import { ChatPanel } from "../chat/chatPanel";
import { NoteView } from "../notes/noteView";
import { NotesList } from "../notes/notesList";
import { AddSourcesDialog } from "../sources/addSourcesDialog";
import { SourceList } from "../sources/sourceList";
import { SourceViewer } from "../sources/sourceViewer";
import { CustomizeDialog } from "../studio/customizeDialog";
import { FlashcardsView } from "../studio/flashcardsView";
import { MindMapView } from "../studio/mindMapView";
import { QuizView } from "../studio/quizView";
import { ReportView } from "../studio/reportView";
import { StudioOutputCard } from "../studio/studioOutputCard";
import styles from "./notebookScreen.module.css";

// Lebar jendela tempat hanya satu panel samping yang terbuka penuh agar chat tetap lapang.
const narrowWindowQuery = "(max-width: 1100px)";

// Mengikuti apakah jendela sedang lebih sempit dari batas tiga panel.
function useNarrowWindow() {
  const [narrow, setNarrow] = useState(() => window.matchMedia(narrowWindowQuery).matches);
  useEffect(() => {
    const query = window.matchMedia(narrowWindowQuery);
    // Memperbarui status saat jendela melewati batas lebar.
    const onChange = (event: MediaQueryListEvent) => setNarrow(event.matches);
    query.addEventListener("change", onChange);
    return () => query.removeEventListener("change", onChange);
  }, []);
  return narrow;
}

// Panel samping yang diciutkan sementara karena jendela sempit: yang tidak terakhir dibuka, hanya jika keduanya terbuka.
export function widthHiddenPanel(
  narrow: boolean,
  sourcesOpen: boolean,
  studioOpen: boolean,
  lastOpened: collapsiblePanel,
): collapsiblePanel | null {
  if (!narrow || !sourcesOpen || !studioOpen) return null;
  return lastOpened === "sources" ? "studio" : "sources";
}

// Tile Studio beserta ikon, status kunci, dan tipe output-nya.
type studioTile = { key: string; icon: string; locked: boolean; kind?: studioType };

// Tile Studio sesuai urutan tampil.
export const studioTiles: studioTile[] = [
  { key: "audioOverview", icon: "headphones", locked: true },
  { key: "videoOverview", icon: "video", locked: true },
  { key: "mindMap", icon: "mindMap", locked: false, kind: "mindMap" },
  { key: "reports", icon: "report", locked: false, kind: "report" },
  { key: "flashcards", icon: "flashcards", locked: false, kind: "flashcards" },
  { key: "quiz", icon: "quiz", locked: false, kind: "quiz" },
  { key: "infographic", icon: "chart", locked: true },
  { key: "slideDeck", icon: "slides", locked: true },
  { key: "dataTable", icon: "table", locked: true },
];

// Tipe Studio yang sudah bisa dibuat.
const availableStudio: studioType[] = ["report", "flashcards", "quiz", "mindMap"];

type studioTileProps = {
  tile: studioTile;
  blocked: string | null;
  onGenerate: () => void;
  onCustomize: () => void;
};

// Tile Studio: terkunci, nonaktif, atau tombol buat dengan tombol Customize.
function StudioTile({ tile, blocked, onGenerate, onCustomize }: studioTileProps) {
  const { t } = useTranslation();
  const label = t(`studio.${tile.key}`);
  const body = (
    <>
      <span className={styles.tileTop}>
        <Icon name={tile.icon} size={18} />
        <Icon name={tile.locked ? "lock" : "edit"} size={16} />
      </span>
      <span className={styles.tileLabel}>{label}</span>
    </>
  );
  if (tile.locked) {
    return (
      <LockedFeature>
        <div className={styles.tile}>{body}</div>
      </LockedFeature>
    );
  }
  if (!tile.kind || !availableStudio.includes(tile.kind)) {
    return (
      <button type="button" className={styles.tile} disabled>
        {body}
      </button>
    );
  }
  return (
    <div className={styles.tileWrap} title={blocked ?? undefined}>
      <button type="button" className={styles.tileMain} disabled={blocked !== null} onClick={onGenerate}>
        <span className={styles.tileTop}>
          <Icon name={tile.icon} size={18} />
        </span>
        <span className={styles.tileLabel}>{label}</span>
      </button>
      <IconButton
        small
        icon="edit"
        className={styles.tileEdit}
        label={t("studio.customize", { name: label })}
        disabled={blocked !== null}
        onClick={onCustomize}
      />
    </div>
  );
}

// Judul panel beserta tombol di sebelahnya.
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
  modelName: (modelId: string) => string;
};

// Passage yang disorot di viewer sumber.
type citedPassage = { charStart: number; charEnd: number; number: number };

// Layar notebook yang memuat sumber, catatan, dan output Studio serta mengikuti event perubahannya.
export function NotebookScreen({ notebook, embeddingModel, modelName }: notebookScreenProps) {
  const { t } = useTranslation();
  const [sources, setSources] = useState<sourceSummary[]>([]);
  const [viewing, setViewing] = useState<string | null>(null);
  const [cited, setCited] = useState<citedPassage | null>(null);
  const [deletedCitation, setDeletedCitation] = useState<chatCitation | null>(null);
  const [adding, setAdding] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notes, setNotes] = useState<note[]>([]);
  const [openNote, setOpenNote] = useState<string | null>(null);
  const [outputs, setOutputs] = useState<studioSummary[]>([]);
  const [openOutput, setOpenOutput] = useState<string | null>(null);
  const [customizing, setCustomizing] = useState<{ kind: studioType; template?: reportTemplate } | null>(null);
  const [queuedQuestion, setQueuedQuestion] = useState<{ id: number; text: string } | null>(null);
  const [collapsed, setCollapsed] = useState<collapsiblePanel[]>([]);
  const [lastOpened, setLastOpened] = useState<collapsiblePanel>("sources");
  const narrow = useNarrowWindow();

  useEffect(() => {
    void tauriApi.getCollapsedPanels().then(setCollapsed).catch(() => {});
  }, []);

  useEffect(() => {
    if (viewing) setLastOpened("sources");
  }, [viewing]);

  useEffect(() => {
    if (openNote) setLastOpened("studio");
  }, [openNote]);

  // Menciutkan atau membuka panel lalu menyimpannya; panel yang hanya diciutkan karena jendela sempit cukup ditukar tanpa disimpan.
  const togglePanel = (panel: collapsiblePanel) => {
    setError(null);
    if (panel === hiddenByWidth) {
      setLastOpened(panel);
      return;
    }
    const opening = collapsed.includes(panel);
    const next = opening ? collapsed.filter((item) => item !== panel) : [...collapsed, panel];
    if (opening) setLastOpened(panel);
    setCollapsed(next);
    void tauriApi.saveCollapsedPanels(next).catch((reason) => setError(String(reason)));
  };

  // Memuat ulang daftar sumber.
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

  // Memuat ulang daftar catatan.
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

  // Memuat ulang daftar output Studio.
  const refreshOutputs = useCallback(() => {
    tauriApi
      .listStudioOutputs(notebook.id)
      .then(setOutputs)
      .catch((reason) => setError(String(reason)));
  }, [notebook.id]);

  useEffect(() => {
    refreshOutputs();
    let unlisten: (() => void) | undefined;
    let active = true;
    void tauriApi
      .onStudioChanged((notebookId) => notebookId === notebook.id && refreshOutputs())
      .then((stop) => (active ? (unlisten = stop) : stop()));
    return () => {
      active = false;
      unlisten?.();
    };
  }, [notebook.id, refreshOutputs]);

  // Membuat output Studio dengan pilihan Customize terakhir.
  const generate = async (kind: studioType) => {
    try {
      await tauriApi.generateStudio(notebook.id, kind, await tauriApi.getStudioOptions(notebook.id, kind));
    } catch (reason) {
      setError(String(reason));
    }
  };

  // Menjalankan aksi output Studio dan menampilkan error-nya.
  const runStudioAction = (action: Promise<void>) => void action.catch((reason) => setError(String(reason)));

  const savedMessageIds = useMemo(
    () => new Set(notes.flatMap((item) => (item.originMessageId ? [item.originMessageId] : []))),
    [notes],
  );
  const shownNote = notes.find((item) => item.id === openNote);
  const editingNote = openNote === "new" || shownNote !== undefined;

  const viewed = sources.find((source) => source.id === viewing);
  const sourcesOpen = !collapsed.includes("sources") || !!viewed || !!error;
  const studioOpen = !collapsed.includes("studio") || editingNote;
  const hiddenByWidth = widthHiddenPanel(narrow, sourcesOpen, studioOpen, lastOpened);
  const sourcesCollapsed = !sourcesOpen || hiddenByWidth === "sources";
  const studioCollapsed = !studioOpen || hiddenByWidth === "studio";
  const usableSourceCount = sources.filter((source) => source.status === "ready" && source.isSelected).length;
  const withoutGuide = sources.filter((source) => source.status === "summarizing" && source.isSelected).length;
  const studioBlocked = usableSourceCount + withoutGuide === 0 ? t("studio.noSources") : null;
  const shownOutput = outputs.find((output) => output.id === openOutput && output.status === "ready");

  // Menutup viewer Studio lalu mengirim pertanyaan penjelasan ke chat.
  const explainInChat = (text: string) => {
    setOpenOutput(null);
    setQueuedQuestion((current) => ({ id: (current?.id ?? 0) + 1, text }));
  };

  // Membuka sumber di viewer tanpa sorotan.
  const openSource = (sourceId: string | null) => {
    setCited(null);
    setViewing(sourceId);
  };

  // Membuka passage sitasi di viewer, atau kutipan tersimpan jika sumbernya sudah dihapus.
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
      className={[
        styles.layout,
        viewed && styles.layoutViewer,
        editingNote && styles.layoutNote,
        sourcesCollapsed && styles.sourcesCollapsed,
        studioCollapsed && styles.studioCollapsed,
      ]
        .filter(Boolean)
        .join(" ")}
    >
      {sourcesCollapsed ? (
        <section className={`${styles.panel} ${styles.rail}`} aria-label={t("notebook.sources")}>
          <IconButton small icon="panelLeft" label={t("notebook.expandPanel", { name: t("notebook.sources") })} onClick={() => togglePanel("sources")} />
          <IconButton small icon="plus" label={t("notebook.addSource")} onClick={() => setAdding(true)} />
        </section>
      ) : (
        <section className={styles.panel} aria-label={t("notebook.sources")}>
          {viewed ? (
            <div className={styles.viewerHeader}>
              <IconButton icon="chevronLeft" label={t("viewer.back")} onClick={() => openSource(null)} />
              <h2 className={styles.viewerTitle}>{viewed.title}</h2>
              <IconButton
                small
                icon="panelLeft"
                label={t("notebook.collapsePanel")}
                onClick={() => {
                  openSource(null);
                  togglePanel("sources");
                }}
              />
            </div>
          ) : (
            <PanelHeader title={t("notebook.sources")}>
              <IconButton small icon="panelLeft" label={t("notebook.collapsePanel")} onClick={() => togglePanel("sources")} />
            </PanelHeader>
          )}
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
      )}

      {shownOutput && (
        <section className={styles.panel} aria-label={t(`studio.typeName.${shownOutput.type}`)}>
          {shownOutput.type === "report" && (
            <ReportView
              key={shownOutput.id}
              outputId={shownOutput.id}
              modelName={modelName}
              onClose={() => setOpenOutput(null)}
              onOpenCitation={openCitation}
              onCustomize={(template) => setCustomizing({ kind: "report", template })}
            />
          )}
          {shownOutput.type === "flashcards" && (
            <FlashcardsView
              key={shownOutput.id}
              outputId={shownOutput.id}
              onClose={() => setOpenOutput(null)}
              onOpenCitation={openCitation}
              onCustomize={() => setCustomizing({ kind: "flashcards" })}
              onExplain={explainInChat}
            />
          )}
          {shownOutput.type === "mindMap" && (
            <MindMapView key={shownOutput.id} outputId={shownOutput.id} onClose={() => setOpenOutput(null)} onExplain={explainInChat} />
          )}
          {shownOutput.type === "quiz" && (
            <QuizView
              key={shownOutput.id}
              outputId={shownOutput.id}
              onClose={() => setOpenOutput(null)}
              onOpenCitation={openCitation}
              onCustomize={() => setCustomizing({ kind: "quiz" })}
              onExplain={explainInChat}
            />
          )}
        </section>
      )}
      <ChatPanel
        className={shownOutput ? `${styles.panel} ${styles.hidden}` : styles.panel}
        notebookId={notebook.id}
        usableSourceCount={usableSourceCount}
        modelName={modelName}
        onOpenCitation={openCitation}
        savedMessageIds={savedMessageIds}
        queuedQuestion={queuedQuestion}
      />

      {studioCollapsed ? (
        <section className={`${styles.panel} ${styles.rail}`} aria-label={t("notebook.studio")}>
          <IconButton small icon="panelLeft" label={t("notebook.expandPanel", { name: t("notebook.studio") })} onClick={() => togglePanel("studio")} />
          {studioTiles
            .filter((tile) => tile.kind)
            .map((tile) => (
              <IconButton
                key={tile.key}
                small
                icon={tile.icon}
                label={studioBlocked ?? t(`studio.${tile.key}`)}
                disabled={!!studioBlocked}
                onClick={() => tile.kind && void generate(tile.kind)}
              />
            ))}
          <IconButton small icon="plus" label={t("notebook.addNote")} onClick={() => setOpenNote("new")} />
        </section>
      ) : (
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
                <IconButton small icon="panelLeft" label={t("notebook.collapsePanel")} onClick={() => togglePanel("studio")} />
              </PanelHeader>
              <div className={styles.studioGrid}>
                {studioTiles.map((tile) => (
                  <StudioTile
                    key={tile.key}
                    tile={tile}
                    blocked={studioBlocked}
                    onGenerate={() => tile.kind && void generate(tile.kind)}
                    onCustomize={() => tile.kind && setCustomizing({ kind: tile.kind })}
                  />
                ))}
              </div>
              <div className={styles.notesHeader}>
                <h3 className={styles.notesTitle}>{t("notebook.notes")}</h3>
                <Button variant="ghost" icon="plus" onClick={() => setOpenNote("new")}>
                  {t("notebook.addNote")}
                </Button>
              </div>
              {notes.length + outputs.length === 0 ? (
                <p className={styles.empty}>{t("notebook.notesEmpty")}</p>
              ) : (
                <NotesList
                  notes={notes}
                  onOpen={setOpenNote}
                  outputs={outputs}
                  renderOutput={(output) => (
                    <StudioOutputCard
                      output={output}
                      withoutGuide={withoutGuide}
                      onOpen={() => setOpenOutput(output.id)}
                      onRetry={() => runStudioAction(tauriApi.retryStudioOutput(output.id))}
                      onDelete={() => runStudioAction(tauriApi.deleteStudioOutput(output.id))}
                    />
                  )}
                />
              )}
            </>
          )}
        </section>
      )}
      {adding && <AddSourcesDialog notebookId={notebook.id} onClose={() => setAdding(false)} />}
      {customizing && (
        <CustomizeDialog
          notebookId={notebook.id}
          kind={customizing.kind}
          initialTemplate={customizing.template}
          withoutGuide={withoutGuide}
          onClose={() => setCustomizing(null)}
          onGenerated={() => {
            setCustomizing(null);
            setOpenOutput(null);
          }}
        />
      )}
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
