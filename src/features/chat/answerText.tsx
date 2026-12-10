// Teks jawaban chat dengan penanda sitasi [n] yang menjadi nomor yang bisa diklik.
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import type { chatCitation } from "../../lib/tauriApi";
import styles from "./answerText.module.css";

// Potongan teks atau nomor sitasi.
export type answerSegment = { kind: "text"; text: string } | { kind: "citation"; number: number };

// Pola penanda sitasi [n] atau [n, m].
const citationPattern = /\[(\d+(?:\s*,\s*\d+)*)\]/g;

// Memecah teks menjadi potongan teks dan nomor sitasi; spasi sebelum penanda dibuang.
export function citedSegments(text: string): answerSegment[] {
  const segments: answerSegment[] = [];
  let cursor = 0;
  for (const match of text.matchAll(citationPattern)) {
    const before = text.slice(cursor, match.index);
    if (before) segments.push({ kind: "text", text: before.replace(/\s+$/, "") });
    for (const part of match[1].split(",")) segments.push({ kind: "citation", number: Number(part.trim()) });
    cursor = match.index + match[0].length;
  }
  const rest = text.slice(cursor);
  if (rest) segments.push({ kind: "text", text: rest });
  return segments;
}

// Memecah jawaban menjadi paragraf berisi potongan teks dan nomor sitasi.
export function answerParagraphs(content: string): answerSegment[][] {
  return content
    .split(/\n\s*\n/)
    .map((paragraph) => paragraph.trim())
    .filter(Boolean)
    .map(citedSegments);
}

type citedProps = {
  citations: chatCitation[];
  onOpenCitation?: (citation: chatCitation) => void;
};

// Tanda baca yang ikut menempel setelah nomor sitasi.
const trailingPunctuation = /^[.,;:!?)]+/;
// Kata terakhir sebelum nomor sitasi.
const lastWord = /(\S+)$/;

type citedInlineProps = citedProps & { segments: answerSegment[] };

// Satu paragraf atau baris dengan nomor sitasi yang tidak terpisah dari kata sebelumnya.
export function CitedInline({ segments, citations, onOpenCitation }: citedInlineProps) {
  const { t } = useTranslation();

  // Nomor sitasi yang bisa diklik jika sitasinya ada, atau nomor biasa jika tidak.
  const marker = (number: number, key: string) => {
    const citation = citations.find((item) => item.number === number);
    return citation && onOpenCitation ? (
      <button
        key={key}
        type="button"
        className={styles.citation}
        aria-label={t("chat.citation", { number })}
        title={citation.sourceTitle}
        onClick={() => onOpenCitation(citation)}
      >
        {number}
      </button>
    ) : (
      <span key={key} className={styles.citationPending}>
        {number}
      </span>
    );
  };
  const nodes: ReactNode[] = [];
  let group: ReactNode[] | null = null;
  // Menutup kelompok kata dan nomor sitasi beserta tanda bacanya.
  const closeGroup = (tail: string) => {
    if (!group) return;
    nodes.push(
      <span key={`g${nodes.length}`} className={styles.keepTogether}>
        {group}
        {tail}
      </span>,
    );
    group = null;
  };
  segments.forEach((segment, index) => {
    if (segment.kind === "citation") {
      group ??= [];
      group.push(marker(segment.number, `c${index}`));
      return;
    }
    let text = segment.text;
    if (group) {
      const punctuation = text.match(trailingPunctuation)?.[0] ?? "";
      text = text.slice(punctuation.length);
      closeGroup(punctuation);
    }
    if (segments[index + 1]?.kind === "citation") {
      const word = text.match(lastWord);
      if (word) {
        text = text.slice(0, word.index);
        group = [word[1]];
      }
    }
    if (text) nodes.push(<span key={`t${index}`}>{text}</span>);
  });
  closeGroup("");
  return <>{nodes}</>;
}

type answerTextProps = citedProps & { content: string };

// Jawaban chat per paragraf dengan nomor sitasi.
export function AnswerText({ content, citations, onOpenCitation }: answerTextProps) {
  return (
    <div className={styles.answer}>
      {answerParagraphs(content).map((segments, index) => (
        <p key={index} className={styles.paragraph}>
          <CitedInline segments={segments} citations={citations} onOpenCitation={onOpenCitation} />
        </p>
      ))}
    </div>
  );
}
