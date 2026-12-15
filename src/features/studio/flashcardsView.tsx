// Viewer Flashcards di panel tengah: balik kartu, maju mundur, tanda hafal, ulangi yang belum hafal, dan acak urutan.
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button, IconButton } from "../../components/button";
import { Icon } from "../../components/icon";
import { tauriApi, type chatCitation, type flashcardItem, type flashcardState, type studioDetail } from "../../lib/tauriApi";
import { CitedInline } from "../chat/answerText";
import { StudioOutputMenu } from "./studioOutputMenu";
import viewStyles from "./studioView.module.css";
import styles from "./practiceView.module.css";

type flashcardsViewProps = {
  outputId: string;
  onClose: () => void;
  onOpenCitation: (citation: chatCitation) => void;
  onCustomize: () => void;
  onExplain: (question: string) => void;
};

// Mengacak salinan urutan indeks kartu.
export function shuffled(indices: number[]): number[] {
  const copy = [...indices];
  for (let index = copy.length - 1; index > 0; index -= 1) {
    const other = Math.floor(Math.random() * (index + 1));
    [copy[index], copy[other]] = [copy[other], copy[index]];
  }
  return copy;
}

// Memeriksa apakah tombol keyboard ditekan di dalam kolom teks atau dialog.
const typingTarget = (target: EventTarget | null) =>
  target instanceof HTMLElement && (target.closest("input, textarea, [contenteditable], [role=dialog]") !== null);

// Viewer satu set Flashcards beserta progres hafalannya.
export function FlashcardsView({ outputId, onClose, onOpenCitation, onCustomize, onExplain }: flashcardsViewProps) {
  const { t } = useTranslation();
  const [detail, setDetail] = useState<studioDetail | null>(null);
  const [states, setStates] = useState<flashcardState[]>([]);
  const [order, setOrder] = useState<number[] | null>(null);
  const pointerButton = useRef<Element | null>(null);
  const [reviewing, setReviewing] = useState(false);
  const [position, setPosition] = useState(0);
  const [revealed, setRevealed] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    Promise.all([tauriApi.getStudioOutput(outputId), tauriApi.getFlashcardStates(outputId)])
      .then(([loaded, saved]) => {
        setDetail(loaded);
        setStates(saved);
      })
      .catch((reason) => setError(String(reason)));
  }, [outputId]);

  const cards = ((detail?.contentJson as { cards?: flashcardItem[] } | undefined)?.cards ?? []) as flashcardItem[];
  // Mengambil tanda hafal satu kartu.
  const statusOf = (index: number) => states.find((state) => state.cardIndex === index)?.status;
  const baseOrder = order ?? cards.map((_, index) => index);
  const visible = reviewing ? baseOrder.filter((index) => statusOf(index) === "unknown") : baseOrder;
  const current = Math.min(position, Math.max(0, visible.length - 1));
  const cardIndex = visible[current];
  const card = cardIndex === undefined ? undefined : cards[cardIndex];
  const known = states.filter((state) => state.status === "known").length;
  const unknown = states.filter((state) => state.status === "unknown").length;

  // Pindah ke kartu lain dan menampilkan sisi pertanyaan.
  const go = (next: number) => {
    setPosition(Math.max(0, Math.min(visible.length - 1, next)));
    setRevealed(false);
  };

  // Menandai kartu, atau menghapus tanda jika tanda yang sama ditekan lagi.
  const mark = async (status: flashcardState["status"]) => {
    if (cardIndex === undefined) return;
    try {
      setStates(await tauriApi.setFlashcardState(outputId, cardIndex, statusOf(cardIndex) === status ? null : status));
    } catch (reason) {
      setError(String(reason));
    }
  };

  // Menghapus semua tanda hafal dan kembali ke kartu pertama.
  const reset = async () => {
    try {
      await tauriApi.resetFlashcardStates(outputId);
      setStates([]);
      setReviewing(false);
      go(0);
    } catch (reason) {
      setError(String(reason));
    }
  };

  useEffect(() => {
    // Mencatat tombol yang ditekan dengan pointer, agar Space tetap membalik kartu selama tombol itu masih terfokus.
    const onPointer = (event: PointerEvent) => {
      pointerButton.current = event.target instanceof Element ? event.target.closest("button") : null;
    };
    window.addEventListener("pointerdown", onPointer, true);
    return () => window.removeEventListener("pointerdown", onPointer, true);
  }, []);

  useEffect(() => {
    // Space membalik kartu, panah kiri dan kanan berpindah kartu.
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Tab") pointerButton.current = null;
      const button = event.target instanceof Element ? event.target.closest("button") : null;
      if (typingTarget(event.target) || !card || (event.key === " " && button && button !== pointerButton.current)) return;
      if (event.key === " ") setRevealed((value) => !value);
      else if (event.key === "ArrowLeft") go(current - 1);
      else if (event.key === "ArrowRight") go(current + 1);
      else return;
      event.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  const difficulty = detail?.options.difficulty ?? "medium";
  const status = cardIndex === undefined ? undefined : statusOf(cardIndex);

  return (
    <>
      <div className={viewStyles.header}>
        <IconButton icon="chevronLeft" label={t("studio.backToChat")} onClick={onClose} />
        <div className={styles.headerText}>
          <h2 className={styles.headerTitle}>{t("studio.flashcards")}</h2>
          {detail && (
            <span className={styles.headerMeta}>
              {t("flashcards.meta", {
                cards: cards.length,
                difficulty: t(`studio.difficultyLabel.${difficulty}`),
                count: detail.sourceCount,
                known,
              })}
            </span>
          )}
        </div>
        {(unknown > 0 || reviewing) && (
          <Button
            variant="ghost"
            aria-pressed={reviewing}
            onClick={() => {
              setReviewing((value) => !value);
              go(0);
            }}
          >
            {reviewing ? t("flashcards.showAll") : t("flashcards.reviewUnknown", { count: unknown })}
          </Button>
        )}
        <Button icon="edit" disabled={!detail} onClick={onCustomize}>
          {t("studio.customizeAction")}
        </Button>
        <StudioOutputMenu
          outputId={outputId}
          kind="flashcards"
          title={detail?.title ?? null}
          items={[
            {
              icon: "refresh",
              label: order ? t("flashcards.originalOrder") : t("flashcards.shuffle"),
              onSelect: () => {
                setOrder(order ? null : shuffled(cards.map((_, index) => index)));
                go(0);
              },
            },
            { icon: "rewind", label: t("flashcards.resetProgress"), onSelect: () => void reset() },
          ]}
          onRenamed={(title) => setDetail((value) => value && { ...value, title })}
          onDeleted={onClose}
          onError={setError}
        />
      </div>

      <div className={styles.body}>
        {error && (
          <p className={styles.error} role="alert">
            {error}
          </p>
        )}
        {detail && !card && <p className={styles.empty}>{t("flashcards.nothingToReview")}</p>}
        {detail && card && cardIndex !== undefined && (
          <div className={styles.column}>
            <div className={styles.progress}>
              <span className={styles.progressLabel}>{t("flashcards.cardOf", { current: current + 1, total: visible.length })}</span>
              <span className={styles.bar} role="progressbar" aria-valuemin={1} aria-valuemax={visible.length} aria-valuenow={current + 1}>
                <span className={styles.barValue} style={{ width: `${((current + 1) / visible.length) * 100}%` }} />
              </span>
            </div>

            <div className={styles.card}>
              <div className={styles.marks}>
                <button
                  type="button"
                  className={status === "unknown" ? styles.markActive : styles.mark}
                  aria-pressed={status === "unknown"}
                  aria-label={t("flashcards.markUnknown")}
                  title={t("flashcards.markUnknown")}
                  onClick={() => void mark("unknown")}
                >
                  <Icon name="x" size={16} />
                </button>
                <button
                  type="button"
                  className={status === "known" ? styles.markActive : styles.mark}
                  aria-pressed={status === "known"}
                  aria-label={t("flashcards.markKnown")}
                  title={t("flashcards.markKnown")}
                  onClick={() => void mark("known")}
                >
                  <Icon name="check" size={16} />
                </button>
              </div>
              <span className={styles.side}>{revealed ? t("flashcards.answer") : t("flashcards.question")}</span>
              {revealed ? (
                <p className={styles.answerText}>
                  <CitedInline
                    segments={[{ kind: "text", text: card.answer }, ...card.citations.map((number) => ({ kind: "citation" as const, number }))]}
                    citations={detail.citations}
                    onOpenCitation={onOpenCitation}
                  />
                </p>
              ) : (
                <p className={styles.cardText}>{card.question}</p>
              )}
              <span className={styles.hint}>
                {t("flashcards.flipBefore")}
                <kbd className={styles.keycap}>Space</kbd>
                {t("flashcards.flipAfter")}
              </span>
            </div>

            <div className={styles.controls}>
              <Button icon="chevronLeft" disabled={current === 0} onClick={() => go(current - 1)}>
                {t("flashcards.previous")}
              </Button>
              <Button variant="primary" icon="eye" onClick={() => setRevealed((value) => !value)}>
                {revealed ? t("flashcards.showQuestion") : t("flashcards.reveal")}
              </Button>
              <Button disabled={current === visible.length - 1} onClick={() => go(current + 1)}>
                {t("flashcards.next")}
              </Button>
            </div>
            <div className={styles.center}>
              <Button
                variant="ghost"
                icon="chat"
                onClick={() => onExplain(t("flashcards.explainPrompt", { question: card.question, answer: card.answer }))}
              >
                {t("flashcards.explain")}
              </Button>
            </div>
          </div>
        )}
      </div>
    </>
  );
}
