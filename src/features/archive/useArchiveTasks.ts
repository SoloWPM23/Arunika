// Status export dan import dari event archiveProgress, beserta pemberitahuan hasil terakhir.
import { useCallback, useEffect, useState } from "react";
import { tauriApi, type archiveProgress } from "../../lib/tauriApi";

// Menyimpan progres terbaru per tugas dan hasil terakhir yang belum ditutup.
export function useArchiveTasks() {
  const [tasks, setTasks] = useState<Record<string, archiveProgress>>({});
  const [notice, setNotice] = useState<archiveProgress | null>(null);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let active = true;
    void tauriApi
      .onArchiveProgress((progress) => {
        setTasks((current) => ({ ...current, [progress.taskId]: progress }));
        if (progress.status !== "running") setNotice(progress);
      })
      .then((stop) => {
        if (!active) return stop();
        unlisten = stop;
      });
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  // Menutup pemberitahuan hasil terakhir.
  const dismissNotice = useCallback(() => setNotice(null), []);
  return { tasks, notice, dismissNotice };
}

// Persentase progres satu tugas arsip, 100 jika sudah selesai.
export const archivePercent = (task: archiveProgress) => (task.status === "done" ? 100 : Math.round((task.progress ?? 0) * 100));

// Kunci teks error arsip untuk UI, dengan cadangan umum untuk jenis yang tidak dikenal.
export const archiveErrorKey = (kind: string | undefined) =>
  [
    "unreadable",
    "unsupportedFormat",
    "newerSchema",
    "checksumMismatch",
    "unsafeEntry",
    "invalidContent",
    "notEnoughSpace",
    "notebookBusy",
    "conflict",
  ].includes(kind ?? "")
    ? `archive.errors.${kind}`
    : "archive.errors.generic";
