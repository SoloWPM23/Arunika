# Pemecah Markdown hasil ekstraksi menjadi chunk untuk embedding dan retrieval.
import bisect
import re
from dataclasses import dataclass
from functools import lru_cache
from pathlib import Path

from tokenizers import Tokenizer

# Target panjang chunk dalam token.
targetTokens = 400
# Jumlah token overlap antar-chunk.
overlapTokens = 50
# Panjang minimum chunk berjalan sebelum heading boleh memulai chunk baru.
minTokensBeforeHeading = 100

# Tokenizer model embedding yang dibundel.
tokenizerPath = Path(__file__).parent / "resources" / "nomicTokenizer.json"
headingLine = re.compile(r"(#{1,6})[ \t]+(.+?)[ \t]*#*[ \t]*$")
blockStart = re.compile(r"(?:\A|\n\n)(?=\S)")


# Satu chunk beserta offset karakter, halaman, path heading, dan jumlah token.
@dataclass
class chunk:
    text: str
    charStart: int
    charEnd: int
    pageStart: int | None
    pageEnd: int | None
    headingPath: str | None
    tokenCount: int


# Memuat tokenizer sekali dan mematikan truncation serta padding.
@lru_cache(maxsize=1)
def loadTokenizer() -> Tokenizer:
    tokenizer = Tokenizer.from_file(str(tokenizerPath))
    tokenizer.no_truncation()
    tokenizer.no_padding()
    return tokenizer


# Mengembalikan offset awal setiap blok yang dipisah baris kosong.
def blockStarts(markdown: str) -> list[int]:
    return [match.end() for match in blockStart.finditer(markdown)]


# Mengembalikan offset, level, dan teks setiap blok heading Markdown.
def headingSpans(markdown: str, starts: list[int]) -> list[tuple[int, int, str]]:
    spans = []
    for start in starts:
        lineEnd = markdown.find("\n", start)
        match = headingLine.match(markdown[start : lineEnd if lineEnd != -1 else len(markdown)])
        if match:
            spans.append((start, len(match.group(1)), match.group(2)))
    return spans


# Menyusun path heading yang berlaku di offset tertentu.
def headingPathAt(spans: list[tuple[int, int, str]], offset: int) -> str | None:
    stack: list[tuple[int, str]] = []
    for start, level, text in spans:
        if start > offset:
            break
        while stack and stack[-1][0] >= level:
            stack.pop()
        stack.append((level, text))
    return " > ".join(text for _, text in stack) or None


# Mencari nomor halaman untuk offset karakter dari peta halaman.
def pageAt(pageMap: list[dict] | None, offset: int) -> int | None:
    if not pageMap:
        return None
    starts = [entry["charStart"] for entry in pageMap]
    index = bisect.bisect_right(starts, offset) - 1
    return pageMap[max(index, 0)]["page"]


# Memecah Markdown menjadi chunk sesuai target token, batas blok, dan heading.
def chunkMarkdown(
    markdown: str,
    pageMap: list[dict] | None = None,
    target: int = targetTokens,
    overlap: int = overlapTokens,
) -> list[chunk]:
    encoding = loadTokenizer().encode(markdown, add_special_tokens=False)
    offsets = [offset for offset in encoding.offsets if offset[1] > offset[0]]
    if not offsets:
        return []
    starts = blockStarts(markdown)
    headings = headingSpans(markdown, starts)
    headingStarts = {start for start, _, _ in headings}
    tokenStarts = [start for start, _ in offsets]

    # Mencari indeks token pertama yang dimulai di atau setelah offset karakter.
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
        nextFirst = end if newSection else max(end - overlap, first + 1)
        if not newSection:
            aligned = [index for index in blockTokens if nextFirst <= index < end]
            if aligned:
                nextFirst = aligned[0]
        first = nextFirst
    return chunks
