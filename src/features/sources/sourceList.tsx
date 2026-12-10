// Daftar sumber notebook: pilihan sumber, status dan progres, serta menu ganti nama, proses ulang, dan hapus.
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button, IconButton } from "../../components/button";
import { Icon } from "../../components/icon";
import { Modal } from "../../components/modal";
import { tauriApi, type sourceKind, type sourceSummary } from "../../lib/tauriApi";
import styles from "./sourceList.module.css";

// Ikon untuk setiap jenis sumber.
export const kindIcon: Record<sourceKind, string> = {
  pdf: "fileText",
  docx: "fileText",
  txt: "fileText",
  markdown: "fileText",
  epub: "book",
  html: "globe",
  pastedText: "clipboard",
  note: "edit",
};

// Status sumber yang masih diproses.
const activeStatuses = ["pending", "extracting", "embedding", "summarizing"];

// Mengambil pesan error sumber yang gagal.
export function sourceErrorText(t: (key: string) => string, source: sourceSummary): string {
  const known = ["unsupportedContent", "parseFailed", "runtimeUnavailable", "invalidStructuredOutput"];
  return source.errorKind && known.includes(source.errorKind)
    ? t(`sources.error.${source.errorKind}`)
    : (source.errorMessage ?? t("sources.error.internal"));
}

type sourceRowProps = {
  source: sourceSummary;
  onOpen: () => void;
  onToggle: (selected: boolean) => void;
  onRename: () => void;
  onRetry: () => void;
  onDelete: () => void;
};

// Satu baris sumber dengan checkbox dan menu aksi.
function SourceRow({ source, onOpen, onToggle, onRename, onRetry, onDelete }: sourceRowProps) {
  const { t } = useTranslation();
  const [menuOpen, setMenuOpen] = useState(false);
  const menuRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!menuOpen) return;
    // Menutup menu saat klik di luar menu.
    const close = (event: MouseEvent) => {
      if (!menuRef.current?.contains(event.target as Node)) setMenuOpen(false);
    };
    window.addEventListener("mousedown", close);
    return () => window.removeEventListener("mousedown", close);
  }, [menuOpen]);

  // Membuat handler menu yang menutup menu lalu menjalankan aksi.
  const choose = (action: () => void) => () => {
    setMenuOpen(false);
    action();
  };
  const active = activeStatuses.includes(source.status);
  const failed = source.status === "failed";

  return (
    <li className={styles.row}>
      <button type="button" className={styles.rowMain} onClick={onOpen}>
        <Icon name={kindIcon[source.kind]} size={18} />
        <span className={styles.rowText}>
          <span className={styles.rowTitle}>{source.title}</span>
          {active && (
            <span className={styles.rowStatus}>
              {t(`sources.status.${source.status}`)}
              {source.progress !== null && ` · ${Math.round(source.progress * 100)}%`}
            </span>
          )}
          {failed && <span className={styles.rowError}>{sourceErrorText(t, source)}</span>}
        </span>
      </button>
      <div className={styles.rowMenu} ref={menuRef}>
        <IconButton
          small
          icon="more"
          label={t("sources.actions", { title: source.title })}
          aria-expanded={menuOpen}
          onClick={() => setMenuOpen((open) => !open)}
        />
        {menuOpen && (
          <div role="menu" className={styles.menu}>
            <button type="button" role="menuitem" onClick={choose(onRename)}>
              <Icon name="edit" size={16} />
              {t("sources.rename")}
            </button>
            {failed && (
              <button type="button" role="menuitem" onClick={choose(onRetry)}>
                <Icon name="refresh" size={16} />
                {t("sources.retry")}
              </button>
            )}
            <button type="button" role="menuitem" className={styles.menuDanger} onClick={choose(onDelete)}>
              <Icon name="trash" size={16} />
              {t("sources.delete")}
            </button>
          </div>
        )}
      </div>
      <input
        type="checkbox"
        className={styles.checkbox}
        checked={source.status === "ready" && source.isSelected}
        disabled={source.status !== "ready"}
        aria-label={source.title}
        onChange={(event) => onToggle(event.target.checked)}
      />
    </li>
  );
}

type sourceListProps = {
  notebookId: string;
  sources: sourceSummary[];
  embeddingModel: string | null;
  onOpenSource: (sourceId: string) => void;
  onError: (message: string) => void;
};

// Daftar sumber dengan Select all, progres, dan dialog ganti nama serta hapus.
export function SourceList({ notebookId, sources, embeddingModel, onOpenSource, onError }: sourceListProps) {
  const { t } = useTranslation();
  const [renaming, setRenaming] = useState<sourceSummary | null>(null);
  const [renameTitle, setRenameTitle] = useState("");
  const [deleting, setDeleting] = useState<sourceSummary | null>(null);
  const selectAllRef = useRef<HTMLInputElement>(null);

  const readyIds = sources.filter((source) => source.status === "ready").map((source) => source.id);
  const selectedCount = sources.filter((source) => source.status === "ready" && source.isSelected).length;
  const allSelected = readyIds.length > 0 && selectedCount === readyIds.length;
  useEffect(() => {
    if (selectAllRef.current) selectAllRef.current.indeterminate = selectedCount > 0 && !allSelected;
  }, [selectedCount, allSelected]);

  // Menjalankan aksi sumber dan melaporkan error-nya.
  const run = (work: Promise<unknown>) => void work.catch((reason) => onError(String(reason)));
  const active = sources.find((source) => activeStatuses.includes(source.status));

  return (
    <>
      <ul className={styles.list}>
        {sources.length > 0 && (
          <>
            <li className={styles.row}>
              <span className={styles.rowMain}>
                <Icon name="list" size={18} />
                <span className={styles.rowTitle}>{t("sources.selectAll")}</span>
              </span>
              <input
                ref={selectAllRef}
                type="checkbox"
                className={styles.checkbox}
                checked={allSelected}
                disabled={readyIds.length === 0}
                aria-label={t("sources.selectAll")}
                onChange={(event) => run(tauriApi.setSourcesSelected(notebookId, readyIds, event.target.checked))}
              />
            </li>
            <li className={styles.divider} role="presentation" />
          </>
        )}
        {sources.map((source) => (
          <SourceRow
            key={source.id}
            source={source}
            onOpen={() => onOpenSource(source.id)}
            onToggle={(selected) => run(tauriApi.setSourcesSelected(notebookId, [source.id], selected))}
            onRename={() => {
              setRenaming(source);
              setRenameTitle(source.title);
            }}
            onRetry={() => run(tauriApi.retrySource(source.id))}
            onDelete={() => setDeleting(source)}
          />
        ))}
      </ul>

      {(active || embeddingModel) && (
        <div className={styles.footer}>
          {active && (
            <>
              <span className={styles.footerStatus}>
                {t("sources.progress", {
                  status: t(`sources.status.${active.status}`),
                  title: active.title,
                  percent: Math.round((active.progress ?? 0) * 100),
                })}
              </span>
              <span className={styles.meter} aria-hidden="true">
                <span className={styles.meterValue} style={{ width: `${(active.progress ?? 0) * 100}%` }} />
              </span>
            </>
          )}
          {embeddingModel && <span className={styles.footerModel}>{t("sources.embeddings", { model: embeddingModel })}</span>}
        </div>
      )}

      {renaming && (
        <Modal
          title={t("sources.renameTitle")}
          onClose={() => setRenaming(null)}
          actions={
            <>
              <Button variant="ghost" onClick={() => setRenaming(null)}>
                {t("common.cancel")}
              </Button>
              <Button
                variant="primary"
                disabled={!renameTitle.trim()}
                onClick={() => {
                  run(tauriApi.renameSource(renaming.id, renameTitle));
                  setRenaming(null);
                }}
              >
                {t("common.save")}
              </Button>
            </>
          }
        >
          <label className={styles.fieldLabel} htmlFor="sourceTitle">
            {t("sources.renameLabel")}
          </label>
          <input
            id="sourceTitle"
            className={styles.input}
            value={renameTitle}
            maxLength={200}
            onChange={(event) => setRenameTitle(event.target.value)}
          />
        </Modal>
      )}

      {deleting && (
        <Modal
          title={t("sources.deleteTitle")}
          onClose={() => setDeleting(null)}
          actions={
            <>
              <Button variant="ghost" onClick={() => setDeleting(null)}>
                {t("common.cancel")}
              </Button>
              <Button
                variant="danger"
                icon="trash"
                onClick={() => {
                  run(tauriApi.deleteSource(deleting.id));
                  setDeleting(null);
                }}
              >
                {t("sources.delete")}
              </Button>
            </>
          }
        >
          <p>{t("sources.deleteBody", { title: deleting.title })}</p>
        </Modal>
      )}
    </>
  );
}
