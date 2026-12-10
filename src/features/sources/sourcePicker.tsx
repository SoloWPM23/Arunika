// Pemilih sumber: area drop, opsi penambahan sumber, teks tempelan, dan antrian file.
import type { TFunction } from "i18next";
import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { IconButton } from "../../components/button";
import { Icon } from "../../components/icon";
import { LockedFeature } from "../../components/lockedFeature";
import { tauriApi, type addResult } from "../../lib/tauriApi";
import styles from "./sourcePicker.module.css";

// Draft sumber yang akan ditambahkan.
export type sourceDraft = {
  files: string[];
  pasteOpen: boolean;
  pasteTitle: string;
  pasteText: string;
};

// Draft kosong.
export const emptyDraft: sourceDraft = { files: [], pasteOpen: false, pasteTitle: "", pasteText: "" };

// Mengambil nama file dari path.
export const fileNameOf = (path: string) => path.split(/[\\/]/).pop() ?? path;

// Memeriksa apakah draft tidak berisi file maupun teks tempelan.
export function draftIsEmpty(draft: sourceDraft): boolean {
  return draft.files.length === 0 && !(draft.pasteOpen && draft.pasteText.trim());
}

// Hasil penambahan file dan teks tempelan.
export type draftResults = { files: addResult[]; paste: addResult | null };

// Menambahkan semua file dan teks tempelan di draft ke notebook.
export async function submitDraft(notebookId: string, draft: sourceDraft, fallbackTitle: string): Promise<draftResults> {
  const files = draft.files.length ? await tauriApi.addSourceFiles(notebookId, draft.files) : [];
  const paste =
    draft.pasteOpen && draft.pasteText.trim()
      ? await tauriApi.addPastedText(notebookId, draft.pasteTitle.trim() || fallbackTitle, draft.pasteText)
      : null;
  return { files, paste };
}

// Menyisakan item draft yang gagal karena error sehingga bisa dicoba lagi.
export function remainingDraft(draft: sourceDraft, results: draftResults): sourceDraft {
  const pasteFailed = results.paste !== null && results.paste.status !== "added";
  return {
    files: draft.files.filter((_, index) => results.files[index]?.status === "failed"),
    pasteOpen: pasteFailed,
    pasteTitle: pasteFailed ? draft.pasteTitle : "",
    pasteText: pasteFailed ? draft.pasteText : "",
  };
}

type sourcePickerProps = { draft: sourceDraft; onChange: (draft: sourceDraft) => void; disabled?: boolean };

// Opsi penambahan sumber yang terkunci.
const lockedOptions = [
  { key: "watchFolder", icon: "folder" },
  { key: "website", icon: "link" },
  { key: "youtube", icon: "youtube" },
] as const;

// Pemilih sumber dengan dialog file, drag and drop, dan form teks tempelan.
export function SourcePicker({ draft, onChange, disabled }: sourcePickerProps) {
  const { t } = useTranslation();
  const [dragging, setDragging] = useState(false);

  // Menambahkan path ke antrian tanpa duplikat.
  const addFiles = useCallback(
    (paths: string[]) => {
      const files = [...draft.files];
      for (const path of paths) if (!files.includes(path)) files.push(path);
      onChange({ ...draft, files });
    },
    [draft, onChange],
  );

  useEffect(() => {
    if (disabled) return;
    let unlisten: (() => void) | undefined;
    let active = true;
    void tauriApi
      .onFileDrag({ onHover: setDragging, onDrop: addFiles })
      .then((stop) => (active ? (unlisten = stop) : stop()));
    return () => {
      active = false;
      unlisten?.();
    };
  }, [addFiles, disabled]);

  // Membuka dialog pemilih file sumber.
  const browse = async () => {
    const paths = await tauriApi.pickSourceFiles();
    if (paths.length) addFiles(paths);
  };

  return (
    <div className={styles.picker}>
      <button
        type="button"
        className={dragging ? styles.dropZoneActive : styles.dropZone}
        onClick={browse}
        disabled={disabled}
      >
        <span className={styles.dropIcon}>
          <Icon name="upload" size={18} />
        </span>
        <span className={styles.dropTitle}>{t("addSources.dropTitle")}</span>
        <span className={styles.dropFormats}>{t("addSources.formats")}</span>
      </button>

      <div className={styles.options}>
        {lockedOptions.map((option) => (
          <LockedFeature key={option.key}>
            <span className={styles.option}>
              <Icon name={option.icon} size={18} />
              {t(`addSources.${option.key}`)}
            </span>
          </LockedFeature>
        ))}
        <button
          type="button"
          className={draft.pasteOpen ? styles.optionActive : styles.option}
          aria-pressed={draft.pasteOpen}
          onClick={() => onChange({ ...draft, pasteOpen: !draft.pasteOpen })}
          disabled={disabled}
        >
          <Icon name="clipboard" size={18} />
          {t("addSources.pasteText")}
        </button>
        <LockedFeature>
          <span className={styles.option}>
            <Icon name="mic" size={18} />
            {t("addSources.recordAudio")}
          </span>
        </LockedFeature>
      </div>

      {draft.pasteOpen && (
        <div className={styles.paste}>
          <label className={styles.fieldLabel} htmlFor="pasteTitle">
            {t("addSources.pasteTitle")}
          </label>
          <input
            id="pasteTitle"
            className={styles.input}
            value={draft.pasteTitle}
            placeholder={t("addSources.pasteTitlePlaceholder")}
            maxLength={200}
            onChange={(event) => onChange({ ...draft, pasteTitle: event.target.value })}
          />
          <label className={styles.fieldLabel} htmlFor="pasteText">
            {t("addSources.pasteBody")}
          </label>
          <textarea
            id="pasteText"
            className={styles.textarea}
            value={draft.pasteText}
            rows={5}
            onChange={(event) => onChange({ ...draft, pasteText: event.target.value })}
          />
        </div>
      )}

      {draft.files.length > 0 && (
        <div className={styles.queue}>
          <p className={styles.fieldLabel}>{t("addSources.queued")}</p>
          <ul className={styles.queueList}>
            {draft.files.map((path) => (
              <li key={path} className={styles.queueItem}>
                <Icon name="fileText" size={16} />
                <span className={styles.queueName}>{fileNameOf(path)}</span>
                <IconButton
                  small
                  icon="x"
                  label={t("addSources.remove", { name: fileNameOf(path) })}
                  onClick={() => onChange({ ...draft, files: draft.files.filter((file) => file !== path) })}
                />
              </li>
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}

// Menyusun pesan untuk hasil penambahan yang tidak berhasil.
export function resultMessage(t: TFunction, result: addResult): string {
  return t(`addSources.result.${result.status}`, {
    name: result.fileName,
    existing: result.message ?? "",
    message: result.message ?? "",
  });
}
