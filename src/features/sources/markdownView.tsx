// Penampil teks hasil ekstraksi dengan sorotan passage yang dikutip.
import { useEffect, useMemo, useRef, type ReactNode } from "react";
import styles from "./markdownView.module.css";

// Rentang karakter di teks sumber.
export type textRange = { charStart: number; charEnd: number };

// Jenis blok Markdown.
export type blockKind = "heading" | "paragraph" | "listItem" | "code" | "tableRow";

// Blok Markdown dengan offset teks yang ditampilkan, tanpa penanda Markdown.
export type markdownBlock = { kind: blockKind; level: number; start: number; end: number };

// Pola awalan heading.
const headingPattern = /^(#{1,6})[ \t]+/;
// Pola awalan item daftar.
const listPattern = /^(?:[-*+]|\d+[.)])[ \t]+/;

// Memecah Markdown menjadi blok beserta offset teks yang ditampilkan.
export function markdownBlocks(markdown: string): markdownBlock[] {
  const blocks: markdownBlock[] = [];
  // Menambahkan satu blok dari rentang teks mentah.
  const push = (from: number, to: number) => {
    const raw = markdown.slice(from, to);
    const text = raw.trim();
    if (!text) return;
    const start = from + (raw.length - raw.trimStart().length);
    const end = start + text.length;
    const heading = headingPattern.exec(text);
    const list = listPattern.exec(text);
    if (heading) {
      blocks.push({ kind: "heading", level: heading[1].length, start: start + heading[0].length, end });
    } else if (text.startsWith("```")) {
      const bodyStart = text.includes("\n") ? text.indexOf("\n") + 1 : 3;
      const closing = text.lastIndexOf("```");
      blocks.push({ kind: "code", level: 0, start: start + bodyStart, end: start + (closing >= bodyStart ? closing : text.length) });
    } else if (list) {
      blocks.push({ kind: "listItem", level: 0, start: start + list[0].length, end });
    } else {
      blocks.push({ kind: text.startsWith("|") ? "tableRow" : "paragraph", level: 0, start, end });
    }
  };
  let cursor = 0;
  for (const match of markdown.matchAll(/\n[ \t]*\n/g)) {
    push(cursor, match.index);
    cursor = match.index + match[0].length;
  }
  push(cursor, markdown.length);
  return blocks;
}

// Memeriksa apakah blok beririsan dengan rentang.
const overlaps = (block: markdownBlock, range?: textRange) =>
  !!range && range.charStart < block.end && range.charEnd > block.start;

// Kelas CSS untuk setiap jenis blok.
const classFor: Record<blockKind, string> = {
  heading: styles.heading,
  paragraph: styles.paragraph,
  listItem: styles.listItem,
  code: styles.code,
  tableRow: styles.tableRow,
};

// Properti penampil; citedLabel tampil di atas blok pertama yang dikutip.
type markdownViewProps = { markdown: string; highlight?: textRange; citedLabel?: ReactNode };

// Menampilkan blok Markdown, menyorot rentang yang dikutip, dan menggulir ke sana.
export function MarkdownView({ markdown, highlight, citedLabel }: markdownViewProps) {
  const blocks = useMemo(() => markdownBlocks(markdown), [markdown]);
  const firstCited = blocks.findIndex((block) => overlaps(block, highlight));
  const citedRef = useRef<HTMLElement | null>(null);

  useEffect(() => {
    citedRef.current?.scrollIntoView({ block: "center" });
  }, [highlight?.charStart, highlight?.charEnd]);

  return (
    <div className={styles.view}>
      {blocks.map((block, index) => {
        const text = markdown.slice(block.start, block.end);
        const cited = overlaps(block, highlight);
        const from = cited ? Math.max(highlight!.charStart, block.start) - block.start : 0;
        const to = cited ? Math.min(highlight!.charEnd, block.end) - block.start : 0;
        const className = [classFor[block.kind], block.kind === "heading" && styles[`level${Math.min(block.level, 3)}`], cited && styles.cited]
          .filter(Boolean)
          .join(" ");
        const Tag = block.kind === "code" ? "pre" : "p";
        return (
          <Tag
            key={block.start}
            ref={index === firstCited ? (element: HTMLElement | null) => void (citedRef.current = element) : undefined}
            className={className}
          >
            {index === firstCited && citedLabel && <span className={styles.citedLabel}>{citedLabel}</span>}
            {cited ? (
              <>
                {text.slice(0, from)}
                <mark className={styles.mark}>{text.slice(from, to)}</mark>
                {text.slice(to)}
              </>
            ) : (
              text
            )}
          </Tag>
        );
      })}
    </div>
  );
}
