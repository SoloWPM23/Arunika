// Layar Home: daftar notebook, pencarian, urutan, status runtime, dan statistik library.
import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../../components/button";
import { Icon } from "../../components/icon";
import { Modal } from "../../components/modal";
import { StatusBadge } from "../../components/statusBadge";
import { formatBytes } from "../../lib/format";
import { hostOf, statusTone } from "../../lib/runtime";
import {
  tauriApi,
  type libraryStats,
  type notebookSort,
  type notebookSummary,
  type runtimeOverview,
} from "../../lib/tauriApi";
import { NotebookCard } from "./notebookCard";
import styles from "./homeScreen.module.css";

type homeScreenProps = {
  runtime: runtimeOverview | null;
  onOpenNotebook: (notebook: notebookSummary) => void;
  onManageModels: () => void;
  onShare: (notebook: notebookSummary) => void;
  onImport: () => void;
  libraryVersion: number;
};

// Pilihan urutan notebook.
const sorts: notebookSort[] = ["recent", "title", "pinned"];

// Layar Home.
export function HomeScreen({ runtime, onOpenNotebook, onManageModels, onShare, onImport, libraryVersion }: homeScreenProps) {
  const { t, i18n } = useTranslation();
  const [search, setSearch] = useState("");
  const [sort, setSort] = useState<notebookSort>("recent");
  const [notebooks, setNotebooks] = useState<notebookSummary[]>([]);
  const [stats, setStats] = useState<libraryStats | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [renaming, setRenaming] = useState<notebookSummary | null>(null);
  const [renameTitle, setRenameTitle] = useState("");
  const [deleting, setDeleting] = useState<notebookSummary | null>(null);

  // Memuat ulang daftar notebook dan statistik library.
  const refresh = useCallback(async () => {
    try {
      const [list, library] = await Promise.all([
        tauriApi.listNotebooks(search, sort),
        tauriApi.getLibraryStats(),
      ]);
      setNotebooks(list);
      setStats(library);
      setError(null);
    } catch (reason) {
      setError(String(reason));
    }
  }, [search, sort, libraryVersion]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  // Menjalankan aksi notebook lalu memuat ulang daftar.
  const run = async (work: () => Promise<unknown>) => {
    try {
      await work();
      await refresh();
    } catch (reason) {
      setError(String(reason));
    }
  };

  // Membuat notebook baru lalu membukanya.
  const createNotebook = () =>
    run(async () => onOpenNotebook(await tauriApi.createNotebook(t("home.untitled"))));

  // Mencatat waktu buka notebook lalu membukanya.
  const openNotebook = (notebook: notebookSummary) =>
    run(async () => onOpenNotebook(await tauriApi.openNotebook(notebook.id)));

  // Membuka dialog ganti nama notebook.
  const startRename = (notebook: notebookSummary) => {
    setRenaming(notebook);
    setRenameTitle(notebook.title);
  };

  // Menyimpan nama baru notebook.
  const confirmRename = () => {
    const target = renaming;
    setRenaming(null);
    if (target) void run(() => tauriApi.renameNotebook(target.id, renameTitle));
  };

  // Menghapus notebook yang dikonfirmasi.
  const confirmDelete = () => {
    const target = deleting;
    setDeleting(null);
    if (target) void run(() => tauriApi.deleteNotebook(target.id));
  };

  const now = Date.now();

  // Mengambil nama tampilan model dari key-nya.
  const modelName = (models: runtimeOverview["chatModels"], key: string | null) =>
    models.find((model) => model.key === key)?.displayName ?? key ?? "";
  const connected = runtime?.status === "connected";
  const runtimeTitle = !runtime
    ? t("home.runtimeTitle")
    : connected
      ? t("home.runtimeConnected", { host: hostOf(runtime.baseUrl) })
      : t("home.runtimeNotFound");
  const runtimeDetail = !runtime
    ? t("home.runtimeDetail")
    : connected
      ? t("home.runtimeModels", {
          chat: modelName(runtime.chatModels, runtime.settings.chatModel),
          embedding: modelName(runtime.embeddingModels, runtime.settings.embeddingModel),
        })
      : t("home.runtimeNotFoundDetail");

  return (
    <main className={styles.page}>
      <div className={styles.header}>
        <div>
          <h1 className={styles.heading}>{t("home.title")}</h1>
          {stats && (
            <p className={styles.stats}>
              {t("home.stats", {
                count: stats.sourceCount,
                size: formatBytes(stats.dataBytes, i18n.language),
              })}
            </p>
          )}
        </div>
        <div className={styles.controls}>
          <label className={styles.search}>
            <Icon name="search" size={18} />
            <input
              type="search"
              value={search}
              placeholder={t("home.searchPlaceholder")}
              aria-label={t("home.searchPlaceholder")}
              onChange={(event) => setSearch(event.target.value)}
            />
          </label>
          <div role="tablist" aria-label={t("home.sortLabel")} className={styles.segmented}>
            {sorts.map((option) => (
              <button
                key={option}
                type="button"
                role="tab"
                aria-selected={sort === option}
                className={sort === option ? styles.segmentActive : styles.segment}
                onClick={() => setSort(option)}
              >
                {t(`home.sort.${option}`)}
              </button>
            ))}
          </div>
          <Button icon="upload" onClick={onImport}>
            {t("archive.import")}
          </Button>
          <Button variant="primary" icon="plus" onClick={createNotebook}>
            {t("home.newNotebook")}
          </Button>
        </div>
      </div>

      <section className={styles.runtimeCard} aria-label={runtimeTitle}>
        <span className={styles.runtimeIcon}>
          <Icon name="server" size={18} />
        </span>
        <div className={styles.runtimeText}>
          <p className={styles.runtimeTitle}>{runtimeTitle}</p>
          <p className={styles.runtimeDetail}>{runtimeDetail}</p>
        </div>
        {runtime && <StatusBadge tone={statusTone[runtime.status]} label={t(`runtime.status.${runtime.status}`)} />}
        <Button icon="cpu" onClick={onManageModels}>
          {t("home.manageModels")}
        </Button>
      </section>

      {error && (
        <p className={styles.error} role="alert">
          {error}
        </p>
      )}

      <h2 className={styles.sectionTitle}>{t(`home.section.${sort}`)}</h2>
      <div className={styles.grid}>
        <button type="button" className={styles.newCard} onClick={createNotebook}>
          <span className={styles.newCardIcon}>
            <Icon name="plus" size={22} />
          </span>
          {t("home.newNotebook")}
        </button>
        {notebooks.map((notebook) => (
          <NotebookCard
            key={notebook.id}
            notebook={notebook}
            now={now}
            onOpen={() => openNotebook(notebook)}
            onRename={() => startRename(notebook)}
            onTogglePin={() => run(() => tauriApi.setNotebookPinned(notebook.id, !notebook.isPinned))}
            onShare={() => onShare(notebook)}
            onDelete={() => setDeleting(notebook)}
          />
        ))}
      </div>
      {notebooks.length === 0 && (
        <p className={styles.empty}>{search.trim() ? t("home.noResults") : t(`home.empty.${sort}`)}</p>
      )}

      {renaming && (
        <Modal
          title={t("home.renameTitle")}
          onClose={() => setRenaming(null)}
          actions={
            <>
              <Button variant="ghost" onClick={() => setRenaming(null)}>
                {t("common.cancel")}
              </Button>
              <Button variant="primary" onClick={confirmRename} disabled={!renameTitle.trim()}>
                {t("common.save")}
              </Button>
            </>
          }
        >
          <label className={styles.renameLabel} htmlFor="renameTitle">
            {t("home.renameLabel")}
          </label>
          <input
            id="renameTitle"
            className={styles.renameInput}
            value={renameTitle}
            maxLength={200}
            onChange={(event) => setRenameTitle(event.target.value)}
            onKeyDown={(event) => event.key === "Enter" && renameTitle.trim() && confirmRename()}
          />
        </Modal>
      )}

      {deleting && (
        <Modal
          title={t("home.deleteTitle")}
          onClose={() => setDeleting(null)}
          actions={
            <>
              <Button variant="ghost" onClick={() => setDeleting(null)}>
                {t("common.cancel")}
              </Button>
              <Button variant="danger" icon="trash" onClick={confirmDelete}>
                {t("home.delete")}
              </Button>
            </>
          }
        >
          <p>{t("home.deleteBody", { title: deleting.title })}</p>
        </Modal>
      )}
    </main>
  );
}
