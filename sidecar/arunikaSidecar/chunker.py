"""Pemecah teks Markdown menjadi chunk (SRC-10, Architecture.md bagian 7.1).

- Panjang diukur dengan tokenizer model embedding nomic (dibundel di resources/).
- Target sekitar 400 token dengan overlap sekitar 50 token.
- Batas chunk diletakkan di awal blok (paragraf, item daftar, heading). Heading baru memulai
  chunk baru, tanpa overlap, jika chunk berjalan sudah cukup panjang.
- `text` selalu sama dengan `markdown[charStart:charEnd]`, sehingga passage bisa disorot persis
  di source viewer (SRC-14).
"""

import bisect
import re
from dataclasses import dataclass
from functools import lru_cache
from pathlib import Path

from tokenizers import Tokenizer

targetTokens = 400
overlapTokens = 50
# Heading memulai chunk baru hanya jika chunk berjalan sudah sepanjang ini.
minTokensBeforeHeading = 100

tokenizerPath = Path(__file__).parent / "resources" / "nomicTokenizer.json"
headingLine = re.compile(r"(#{1,6})[ \t]+(.+?)[ \t]*#*[ \t]*$")
blockStart = re.compile(r"(?:\A|\n\n)(?=\S)")


@dataclass
class chunk:
    text: str
    charStart: int
    charEnd: int
    pageStart: int | None
    pageEnd: int | None
    headingPath: str | None
    tokenCount: int


@lru_cache(maxsize=1)
def loadTokenizer() -> Tokenizer:
    tokenizer = Tokenizer.from_file(str(tokenizerPath))
    tokenizer.no_truncation()
    tokenizer.no_padding()
    return tokenizer


def blockStarts(markdown: str) -> list[int]:
    """Offset karakter awal setiap blok (blok dipisah baris kosong)."""
    return [match.end() for match in blockStart.finditer(markdown)]


def headingSpans(markdown: str, starts: list[int]) -> list[tuple[int, int, str]]:
    """(offset, level, teks) untuk setiap blok yang berupa heading Markdown."""
    spans = []
    for start in starts:
        lineEnd = markdown.find("\n", start)
        match = headingLine.match(markdown[start : lineEnd if lineEnd != -1 else len(markdown)])
        if match:
            spans.append((start, len(match.group(1)), match.group(2)))
    return spans


def headingPathAt(spans: list[tuple[int, int, str]], offset: int) -> str | None:
    """Path heading yang berlaku di offset tertentu, misalnya "4 Memory > 4.2 Cost"."""
    stack: list[tuple[int, str]] = []
    for start, level, text in spans:
        if start > offset:
            break
        while stack and stack[-1][0] >= level:
            stack.pop()
        stack.append((level, text))
    return " > ".join(text for _, text in stack) or None


def pageAt(pageMap: list[dict] | None, offset: int) -> int | None:
    if not pageMap:
        return None
    starts = [entry["charStart"] for entry in pageMap]
    index = bisect.bisect_right(starts, offset) - 1
    return pageMap[max(index, 0)]["page"]


def chunkMarkdown(
    markdown: str,
    pageMap: list[dict] | None = None,
    target: int = targetTokens,
    overlap: int = overlapTokens,
) -> list[chunk]:
    encoding = loadTokenizer().encode(markdown, add_special_tokens=False)
    # Token tanpa offset (misalnya spasi yang dinormalisasi) tidak bisa dipakai sebagai batas.
    offsets = [offset for offset in encoding.offsets if offset[1] > offset[0]]
    if not offsets:
        return []
    starts = blockStarts(markdown)
    headings = headingSpans(markdown, starts)
    headingStarts = {start for start, _, _ in headings}
    tokenStarts = [start for start, _ in offsets]

    def tokenIndexAt(charOffset: int) -> int:
        return bisect.bisect_left(tokenStarts, charOffset)

    blockTokens = sorted({tokenIndexAt(start) for start in starts if start < len(markdown)})
    headingTokens = {tokenIndexAt(start) for start in headingStarts}

    chunks: list[chunk] = []
    first = 0
    total = len(offsets)
    while first < total:
        limit = min(first + target, total)
        end = limit
        newSection = False
        if limit < total:
            # Batas terbaik: heading pertama setelah chunk cukup panjang, atau awal blok terakhir.
            candidates = [index for index in blockTokens if first < index <= limit]
            heading = next(
                (
                    index
                    for index in candidates
                    if index in headingTokens and index - first >= minTokensBeforeHeading
                ),
                None,
            )
            if heading is not None:
                end, newSection = heading, True
            elif candidates and candidates[-1] - first >= target // 2:
                end = candidates[-1]
        charStart = offsets[first][0]
        charEnd = offsets[end - 1][1]
        chunks.append(
            chunk(
                text=markdown[charStart:charEnd],
                charStart=charStart,
                charEnd=charEnd,
                pageStart=pageAt(pageMap, charStart),
                pageEnd=pageAt(pageMap, charEnd - 1),
                headingPath=headingPathAt(headings, charStart),
                tokenCount=end - first,
            )
        )
        if end >= total:
            break
        # Overlap dimulai dari awal blok jika ada di jendela overlap, agar tidak memotong kalimat.
        nextFirst = end if newSection else max(end - overlap, first + 1)
        if not newSection:
            aligned = [index for index in blockTokens if nextFirst <= index < end]
            if aligned:
                nextFirst = aligned[0]
        first = nextFirst
    return chunks
