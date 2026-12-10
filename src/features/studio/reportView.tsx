// Viewer Report di panel tengah: chip format, judul, meta, isi bersitasi, Copy, Export, ganti nama, dan hapus.
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button, IconButton } from "../../components/button";
import { Icon } from "../../components/icon";
import { LockedFeature } from "../../components/lockedFeature";
import { Modal } from "../../components/modal";
import { formatRelativeDay } from "../../lib/format";
import { tauriApi, type chatCitation, type reportTemplate, type studioDetail } from "../../lib/tauriApi";
import { ReportDocument } from "./reportDocument";
import styles from "./reportView.module.css";

// Chip template yang bisa dipilih.
const chips: reportTemplate[] = ["custom", "briefingDoc", "studyGuide"];
// Chip template yang tampil terkunci.
const lockedChips = ["blogPost", "faq", "timeline"];
// Kecepatan baca untuk perkiraan menit baca.
const wordsPerMinute = 200;

type reportViewProps = {
  outputId: string;
  modelName: (modelId: string) => string;
  onClose: () => void;
  onOpenCitation: (citation: chatCitation) => void;
  onCustomize: (template: reportTemplate) => void;
};

// Viewer satu laporan beserta aksinya.
export function ReportView({ outputId, modelName, onClose, onOpenCitation, onCustomize }: reportViewProps) {
  const { t, i18n } = useTranslation();
  const [detail, setDetail] = useState<studioDetail | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const [renaming, setRenaming] = useState<string | null>(null);
  const [deleting, setDeleting] = useState(false);
  const menuRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    tauriApi
      .getStudioOutput(outputId)
      .then(setDetail)
      .catch((reason) => setError(String(reason)));
  }, [outputId]);

  useEffect(() => {
    if (!menuOpen) return;
    // Menutup menu saat klik di luar menu.
    const close = (event: MouseEvent) => {
      if (!menuRef.current?.contains(event.target as Node)) setMenuOpen(false);
    };
    window.addEventListener("mousedown", close);
    return () => window.removeEventListener("mousedown", close);
  }, [menuOpen]);

  // Menyalin Markdown laporan dan menampilkan tanda Copied sebentar.
  const copy = async () => {
    await navigator.clipboard.writeText(await tauriApi.getReportMarkdown(outputId));
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1500);
  };

  // Menyimpan laporan ke file Markdown dan menampilkan path-nya.
  const exportFile = async () => {
    setNotice(null);
    try {
      const path = await tauriApi.exportReportMarkdown(outputId);
      if (path) setNotice(t("studio.exported", { path }));
    } catch (reason) {
      setNotice(String(reason));
    }
  };

  // Mengganti judul laporan.
  const rename = async (title: string) => {
    setRenaming(null);
    try {
      await tauriApi.renameStudioOutput(outputId, title);
      setDetail((current) => current && { ...current, title: title.trim() });
    } catch (reason) {
      setNotice(String(reason));
    }
  };

  // Menghapus laporan lalu menutup viewer.
  const remove = async () => {
    setDeleting(false);
    try {
      await tauriApi.deleteStudioOutput(outputId);
      onClose();
    } catch (reason) {
      setNotice(String(reason));
    }
  };

  const markdown = detail?.contentMarkdown ?? "";
  const minutes = Math.max(1, Math.round(markdown.split(/\s+/).filter(Boolean).length / wordsPerMinute));
  const finished = detail?.completedAt ?? detail?.createdAt ?? 0;
  const day = formatRelativeDay(finished, Date.now(), i18n.language);
  const time = new Intl.DateTimeFormat(i18n.language, { hour: "2-digit", minute: "2-digit" }).format(finished);

  return (
    <>
      <div className={styles.header}>
        <IconButton icon="chevronLeft" label={t("studio.backToChat")} onClick={onClose} />
        <h2 className={styles.headerTitle}>{t("studio.reports")}</h2>
        <Button variant="ghost" icon={copied ? "check" : "copy"} disabled={!detail} onClick={() => void copy()}>
          {copied ? t("studio.copied") : t("studio.copy")}
        </Button>
        <Button icon="download" disabled={!detail} onClick={() => void exportFile()}>
          {t("studio.export")}
        </Button>
        <div className={styles.menuAnchor} ref={menuRef}>
          <IconButton icon="more" label={t("studio.actions")} aria-expanded={menuOpen} disabled={!detail} onClick={() => setMenuOpen((open) => !open)} />
          {menuOpen && detail && (
            <div role="menu" className={styles.menu}>
              <button
                type="button"
                role="menuitem"
                onClick={() => {
                  setMenuOpen(false);
                  setRenaming(detail.title);
                }}
              >
                <Icon name="edit" size={16} />
                {t("studio.rename")}
              </button>
              <button
                type="button"
                role="menuitem"
                className={styles.menuDanger}
                onClick={() => {
                  setMenuOpen(false);
                  setDeleting(true);
                }}
              >
                <Icon name="trash" size={16} />
                {t("studio.delete")}
              </button>
            </div>
          )}
        </div>
      </div>

      <div className={styles.formats}>
        {chips.map((template) =>
          detail?.subtype === template ? (
            <span key={template} className={styles.chipActive} aria-current="true">
              <Icon name="check" size={16} />
              {t(`studio.template.${template}`)}
            </span>
          ) : (
            <button key={template} type="button" className={styles.chip} onClick={() => onCustomize(template)}>
              {template === "custom" ? `+ ${t("studio.template.custom")}` : t(`studio.template.${template}`)}
            </button>
          ),
        )}
        {lockedChips.map((template) => (
          <LockedFeature key={template}>
            <span className={styles.chip}>{t(`studio.template.${template}`)}</span>
          </LockedFeature>
        ))}
      </div>

      <div className={styles.document}>
        {error && (
          <p className={styles.error} role="alert">
            {error}
          </p>
        )}
        {detail && (
          <>
            <h1 className={styles.title}>{detail.title}</h1>
            <p className={styles.meta}>
              {t("studio.meta", {
                count: detail.sourceCount,
                model: detail.modelId ? modelName(detail.modelId) : "",
                date: `${day.charAt(0).toUpperCase()}${day.slice(1)}, ${time}`,
                minutes,
              })}
            </p>
            {notice && (
              <p className={styles.notice} role="status">
                {notice}
              </p>
            )}
            <ReportDocument markdown={markdown} citations={detail.citations} onOpenCitation={onOpenCitation} />
          </>
        )}
      </div>

      {renaming !== null && (
        <Modal
          title={t("studio.renameTitle")}
          onClose={() => setRenaming(null)}
          actions={
            <>
              <Button variant="ghost" onClick={() => setRenaming(null)}>
                {t("common.cancel")}
              </Button>
              <Button variant="primary" disabled={!renaming.trim()} onClick={() => void rename(renaming)}>
                {t("common.save")}
              </Button>
            </>
          }
        >
          <label className={styles.fieldLabel} htmlFor="studioTitle">
            {t("studio.renameLabel")}
          </label>
          <input id="studioTitle" className={styles.input} value={renaming} maxLength={200} onChange={(event) => setRenaming(event.target.value)} />
        </Modal>
      )}
      {deleting && detail && (
        <Modal
          title={t("studio.deleteTitle")}
          onClose={() => setDeleting(false)}
          actions={
            <>
              <Button variant="ghost" onClick={() => setDeleting(false)}>
                {t("common.cancel")}
              </Button>
              <Button variant="danger" icon="trash" onClick={() => void remove()}>
                {t("studio.delete")}
              </Button>
            </>
          }
        >
          <p>{t("studio.deleteBody", { title: detail.title })}</p>
        </Modal>
      )}
    </>
  );
}
