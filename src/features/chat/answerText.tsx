// Teks jawaban chat dengan nomor sitasi (layar 03, CHT-07). Penanda [n] dan [1, 2] menjadi nomor
// berwarna dawn; nomor yang punya sitasi tersimpan bisa diklik untuk membuka passage-nya (SRC-14).
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import type { chatCitation } from "../../lib/tauriApi";
import styles from "./answerText.module.css";

export type answerSegment = { kind: "text"; text: string } | { kind: "citation"; number: number };

const citationPattern = /\[(\d+(?:\s*,\s*\d+)*)\]/g;

/** Paragraf dipisahkan baris kosong; setiap paragraf menjadi teks dan nomor sitasi bergantian. */
export function answerParagraphs(content: string): answerSegment[][] {
  return content
    .split(/\n\s*\n/)
    .map((paragraph) => paragraph.trim())
    .filter(Boolean)
    .map((paragraph) => {
      const segments: answerSegment[] = [];
      let cursor = 0;
      for (const match of paragraph.matchAll(citationPattern)) {
        const before = paragraph.slice(cursor, match.index);
        if (before) segments.push({ kind: "text", text: before.replace(/\s+$/, "") });
        for (const part of match[1].split(",")) segments.push({ kind: "citation", number: Number(part.trim()) });
        cursor = match.index + match[0].length;
      }
      const rest = paragraph.slice(cursor);
      if (rest) segments.push({ kind: "text", text: rest });
      return segments;
    });
}

type answerTextProps = {
  content: string;
  citations: chatCitation[];
  onOpenCitation?: (citation: chatCitation) => void;
};

// Kata terakhir sebelum nomor sitasi, nomornya, dan tanda baca sesudahnya tidak dipisah baris.
const trailingPunctuation = /^[.,;:!?)]+/;
const lastWord = /(\S+)$/;

export function AnswerText({ content, citations, onOpenCitation }: answerTextProps) {
  const { t } = useTranslation();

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

  const paragraph = (segments: answerSegment[]) => {
    const nodes: ReactNode[] = [];
    let group: ReactNode[] | null = null;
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
    return nodes;
  };

  return (
    <div className={styles.answer}>
      {answerParagraphs(content).map((segments, index) => (
        <p key={index} className={styles.paragraph}>
          {paragraph(segments)}
        </p>
      ))}
    </div>
  );
}
