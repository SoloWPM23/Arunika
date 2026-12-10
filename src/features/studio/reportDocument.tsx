// Isi Report: heading, paragraf, daftar, huruf tebal dan miring, serta nomor sitasi.
import type { chatCitation } from "../../lib/tauriApi";
import { citedSegments, CitedInline } from "../chat/answerText";
import styles from "./reportDocument.module.css";

// Blok isi Report.
export type reportBlock =
  | { kind: "heading"; level: number; text: string }
  | { kind: "paragraph"; text: string }
  | { kind: "bullets"; items: string[] }
  | { kind: "numbered"; items: { text: string; detail: string[] }[] };

// Pola baris heading.
const headingLine = /^(#{1,6})\s+(.*)$/;
// Pola baris daftar berbutir.
const bulletLine = /^\s*[-*+]\s+(.*)$/;
// Pola baris daftar bernomor.
const numberedLine = /^\s*\d+[.)]\s+(.*)$/;

// Memecah Markdown laporan menjadi blok; baris setelah butir bernomor ikut butir itu.
export function reportBlocks(markdown: string): reportBlock[] {
  const blocks: reportBlock[] = [];
  let afterBlank = true;
  for (const raw of markdown.split("\n")) {
    const line = raw.trim();
    const last = blocks[blocks.length - 1];
    if (!line) {
      afterBlank = true;
      continue;
    }
    const heading = line.match(headingLine);
    const bullet = raw.match(bulletLine);
    const numbered = raw.match(numberedLine);
    if (heading) {
      blocks.push({ kind: "heading", level: heading[1].length, text: heading[2] });
    } else if (bullet) {
      if (last?.kind === "bullets") last.items.push(bullet[1]);
      else blocks.push({ kind: "bullets", items: [bullet[1]] });
    } else if (numbered) {
      if (last?.kind === "numbered") last.items.push({ text: numbered[1], detail: [] });
      else blocks.push({ kind: "numbered", items: [{ text: numbered[1], detail: [] }] });
    } else if (last?.kind === "numbered" && !afterBlank) {
      last.items[last.items.length - 1].detail.push(line);
    } else if (last?.kind === "paragraph" && !afterBlank) {
      last.text = `${last.text} ${line}`;
    } else {
      blocks.push({ kind: "paragraph", text: line });
    }
    afterBlank = false;
  }
  return blocks;
}

// Pola huruf tebal atau miring.
const emphasis = /(\*\*[^*]+\*\*|\*[^*\s][^*]*\*)/;

type reportDocumentProps = {
  markdown: string;
  citations: chatCitation[];
  onOpenCitation: (citation: chatCitation) => void;
};

// Menampilkan blok laporan dengan nomor sitasi yang bisa diklik.
export function ReportDocument({ markdown, citations, onOpenCitation }: reportDocumentProps) {
  // Memecah teks menjadi huruf tebal, miring, dan biasa lalu memasang nomor sitasi di setiap potongan.
  const inline = (text: string) =>
    text
      .replace(/`/g, "")
      .split(emphasis)
      .filter(Boolean)
      .map((part, index) => {
        const bold = part.length > 4 && part.startsWith("**") && part.endsWith("**");
        const italic = !bold && part.length > 2 && part.startsWith("*") && part.endsWith("*");
        const inner = bold ? part.slice(2, -2) : italic ? part.slice(1, -1) : part.replace(/\*+/g, "");
        const cited = <CitedInline segments={citedSegments(inner)} citations={citations} onOpenCitation={onOpenCitation} />;
        if (bold) return <strong key={index}>{cited}</strong>;
        if (italic) return <em key={index}>{cited}</em>;
        return <span key={index}>{cited}</span>;
      });
  return (
    <div className={styles.document}>
      {reportBlocks(markdown).map((block, index) => {
        switch (block.kind) {
          case "heading":
            return block.level <= 2 ? (
              <h3 key={index} className={styles.heading}>
                {inline(block.text)}
              </h3>
            ) : (
              <h4 key={index} className={styles.subheading}>
                {inline(block.text)}
              </h4>
            );
          case "paragraph":
            return (
              <p key={index} className={styles.paragraph}>
                {inline(block.text)}
              </p>
            );
          case "bullets":
            return (
              <ul key={index} className={styles.list}>
                {block.items.map((item, itemIndex) => (
                  <li key={itemIndex}>{inline(item)}</li>
                ))}
              </ul>
            );
          case "numbered":
            return (
              <ol key={index} className={styles.list}>
                {block.items.map((item, itemIndex) => (
                  <li key={itemIndex}>
                    {inline(item.text)}
                    {item.detail.map((detail, detailIndex) => (
                      <p key={detailIndex} className={styles.detail}>
                        {inline(detail)}
                      </p>
                    ))}
                  </li>
                ))}
              </ol>
            );
        }
      })}
    </div>
  );
}
