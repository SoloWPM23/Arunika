// Penampil teks hasil ekstraksi untuk source viewer (SRC-13, SRC-14).
// Markdown dirender per blok tanpa HTML mentah (Architecture.md bagian 10), dengan offset karakter
// yang dipertahankan sehingga passage sitasi bisa disorot persis dan digulir ke tampilan.
import { useEffect, useMemo, useRef, type ReactNode } from "react";
import styles from "./markdownView.module.css";

export type textRange = { charStart: number; charEnd: number };

export type blockKind = "heading" | "paragraph" | "listItem" | "code" | "tableRow";

/** `start` dan `end` menunjuk teks yang ditampilkan, tanpa penanda Markdown seperti "## " atau "- ". */
export type markdownBlock = { kind: blockKind; level: number; start: number; end: number };

const headingPattern = /^(#{1,6})[ \t]+/;
const listPattern = /^(?:[-*+]|\d+[.)])[ \t]+/;

export function markdownBlocks(markdown: string): markdownBlock[] {
  const blocks: markdownBlock[] = [];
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

const overlaps = (block: markdownBlock, range?: textRange) =>
  !!range && range.charStart < block.end && range.charEnd > block.start;

const classFor: Record<blockKind, string> = {
  heading: styles.heading,
  paragraph: styles.paragraph,
  listItem: styles.listItem,
  code: styles.code,
  tableRow: styles.tableRow,
};

/** `citedLabel` tampil di atas blok pertama yang dikutip, misalnya nomor sitasi (layar 09). */
type markdownViewProps = { markdown: string; highlight?: textRange; citedLabel?: ReactNode };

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
