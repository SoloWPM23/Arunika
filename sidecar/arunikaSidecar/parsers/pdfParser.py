"""Parser PDF dengan PyMuPDF (SRC-08, SRC-09).

- Urutan baca mengikuti urutan konten PDF. Pengurutan posisi (`sort=True`) mencampur kolom
  pada makalah dua kolom, jadi tidak dipakai.
- Heading dikenali dari ukuran font: blok pendek dengan font paling tidak 1,15 kali teks isi.
  Ukuran yang lebih besar mendapat level lebih tinggi.
- Teks yang tidak horizontal (misalnya watermark arXiv di tepi halaman) dilewati.
- Huruf awal besar (drop cap) digabung ke paragraf sesudahnya.
- Nomor halaman setiap blok dicatat lewat pageMap.
"""

from collections import Counter

import pymupdf

from arunikaSidecar.parsers.markdownBuilder import cleanInline, extractedDocument, markdownBuilder
from arunikaSidecar.runtimeAdapter import runtimeError

headingRatio = 1.15
maxHeadingChars = 200
# PDF dianggap hasil scan jika rata-rata teksnya kurang dari ini per halaman.
minCharsPerPage = 20
bulletPrefixes = ("•", "●", "▪")


def isHorizontal(line: dict) -> bool:
    dx, dy = line.get("dir", (1.0, 0.0))
    return dx > 0.9 and abs(dy) < 0.1


def joinLine(text: str, lineText: str) -> str:
    """Kata yang terpotong tanda hubung di akhir baris disambung."""
    if text.endswith("-") and lineText[:1].islower():
        return text[:-1] + lineText
    return f"{text} {lineText}" if text else lineText


def blockSegments(block: dict) -> list[tuple[str, float]]:
    """Memecah satu blok menjadi segmen berukuran font sama.

    Heading yang berada satu blok dengan paragraf sesudahnya (misalnya "4.2 Judul" lalu isi
    di baris berikutnya) dengan begitu tetap terpisah dari paragrafnya.
    """
    segments: list[tuple[str, float]] = []
    for line in block.get("lines", []):
        if not isHorizontal(line):
            continue
        lineText = "".join(span["text"] for span in line["spans"]).strip()
        sizes = [span["size"] for span in line["spans"] if span["text"].strip()]
        if not lineText or not sizes:
            continue
        size = round(max(sizes), 1)
        if segments and segments[-1][1] == size:
            segments[-1] = (joinLine(segments[-1][0], lineText), size)
        else:
            segments.append((lineText, size))
    return [(cleanInline(text), size) for text, size in segments if cleanInline(text)]


def looksLikeHeading(text: str) -> bool:
    letters = sum(character.isalpha() for character in text)
    return 3 <= len(text) <= maxHeadingChars and letters >= 3


def parsePdf(path: str) -> extractedDocument:
    try:
        doc = pymupdf.open(path)
    except Exception as error:
        raise runtimeError("parseFailed", f"this PDF could not be opened: {error}")
    with doc:
        if doc.needs_pass:
            raise runtimeError("parseFailed", "this PDF is password-protected")
        pages = []
        sizeChars: Counter = Counter()
        for page in doc:
            blocks = []
            for block in page.get_text("dict")["blocks"]:
                if block.get("type") != 0:
                    continue
                for text, size in blockSegments(block):
                    blocks.append((text, size))
                    sizeChars[size] += len(text)
            pages.append(blocks)

        totalChars = sum(len(text) for blocks in pages for text, _ in blocks)
        if doc.page_count == 0 or totalChars < minCharsPerPage * doc.page_count:
            raise runtimeError(
                "unsupportedContent",
                "this PDF has no text layer (it looks scanned); OCR is not supported yet",
            )

        bodySize = sizeChars.most_common(1)[0][0]
        isHeadingSize = lambda size: size >= bodySize * headingRatio  # noqa: E731
        headingSizes = sorted(
            {
                size
                for blocks in pages
                for text, size in blocks
                if isHeadingSize(size) and looksLikeHeading(text)
            },
            reverse=True,
        )
        level = {size: min(index + 1, 6) for index, size in enumerate(headingSizes)}

        builder = markdownBuilder()
        dropCap = ""
        for pageNumber, blocks in enumerate(pages, start=1):
            builder.startPage(pageNumber)
            for text, size in blocks:
                if isHeadingSize(size) and len(text) <= 2 and text.isalpha():
                    dropCap = text
                    continue
                text, dropCap = dropCap + text, ""
                if size in level and looksLikeHeading(text):
                    builder.heading(level[size], text)
                elif text.startswith(bulletPrefixes):
                    builder.listItem(text.lstrip("".join(bulletPrefixes)))
                else:
                    builder.paragraph(text)
        title = (doc.metadata or {}).get("title") or None
        return extractedDocument(builder.build(), title, doc.page_count, builder.pageMap)
