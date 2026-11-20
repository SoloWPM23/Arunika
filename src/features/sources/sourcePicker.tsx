// Isi pemilih sumber (layar 04): area drop, cara lain menambah sumber, dan form teks tempelan.
// Dipakai dialog Add sources dan onboarding langkah 3. File diantrikan dulu, lalu ditambahkan
// bersama lewat `submitDraft`.
import type { TFunction } from "i18next";
import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { IconButton } from "../../components/button";
import { Icon } from "../../components/icon";
import { LockedFeature } from "../../components/lockedFeature";
import { tauriApi, type addResult } from "../../lib/tauriApi";
import styles from "./sourcePicker.module.css";

export type sourceDraft = {
  files: string[];
  pasteOpen: boolean;
  pasteTitle: string;
  pasteText: string;
};

export const emptyDraft: sourceDraft = { files: [], pasteOpen: false, pasteTitle: "", pasteText: "" };

export const fileNameOf = (path: string) => path.split(/[\\/]/).pop() ?? path;

export function draftIsEmpty(draft: sourceDraft): boolean {
  return draft.files.length === 0 && !(draft.pasteOpen && draft.pasteText.trim());
}

export type draftResults = { files: addResult[]; paste: addResult | null };

/** Menambahkan semua file dan teks tempelan di draft ke notebook. */
export async function submitDraft(notebookId: string, draft: sourceDraft, fallbackTitle: string): Promise<draftResults> {
  const files = draft.files.length ? await tauriApi.addSourceFiles(notebookId, draft.files) : [];
  const paste =
    draft.pasteOpen && draft.pasteText.trim()
      ? await tauriApi.addPastedText(notebookId, draft.pasteTitle.trim() || fallbackTitle, draft.pasteText)
      : null;
  return { files, paste };
}

/** Draft berikutnya: hanya yang gagal karena error (bisa dicoba lagi) yang tetap tinggal.
 * Duplikat, format tidak didukung, dan batas 300 sumber tidak akan berhasil jika diulang. */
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

const lockedOptions = [
  { key: "watchFolder", icon: "folder" },
  { key: "website", icon: "link" },
  { key: "youtube", icon: "youtube" },
] as const;

export function SourcePicker({ draft, onChange, disabled }: sourcePickerProps) {
  const { t } = useTranslation();
  const [dragging, setDragging] = useState(false);

  const addFiles = useCallback(
    (paths: string[]) => {
      const files = [...draft.files];
      for (const path of paths) if (!files.includes(path)) files.push(path);
      onChange({ ...draft, files });
    },
    [draft, onChange],
  );

  // File yang di-drop ke jendela masuk ke antrian selama pemilih ini tampil (SRC-01).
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

/** Pesan untuk hasil yang tidak berhasil ditambahkan. */
export function resultMessage(t: TFunction, result: addResult): string {
  return t(`addSources.result.${result.status}`, {
    name: result.fileName,
    existing: result.message ?? "",
    message: result.message ?? "",
  });
}
