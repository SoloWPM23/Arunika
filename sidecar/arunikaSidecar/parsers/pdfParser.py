# Parser PDF menjadi Markdown dengan heading dari ukuran font dan peta halaman.
from collections import Counter

import pymupdf

from arunikaSidecar.parsers.markdownBuilder import cleanInline, extractedDocument, markdownBuilder
from arunikaSidecar.runtimeAdapter import runtimeError

# Rasio ukuran font terhadap font isi agar dianggap heading.
headingRatio = 1.15
# Panjang maksimum teks heading.
maxHeadingChars = 200
# Rata-rata karakter per halaman minimum agar PDF tidak dianggap hasil scan.
minCharsPerPage = 20
# Karakter awalan item daftar.
bulletPrefixes = ("•", "●", "▪")


# Memeriksa apakah baris teks horizontal.
def isHorizontal(line: dict) -> bool:
    dx, dy = line.get("dir", (1.0, 0.0))
    return dx > 0.9 and abs(dy) < 0.1


# Menyambung baris, termasuk kata yang terpotong tanda hubung.
def joinLine(text: str, lineText: str) -> str:
    if text.endswith("-") and lineText[:1].islower():
        return text[:-1] + lineText
    return f"{text} {lineText}" if text else lineText


# Memecah blok PDF menjadi segmen berukuran font sama.
def blockSegments(block: dict) -> list[tuple[str, float]]:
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


# Memeriksa apakah teks cukup pendek dan berhuruf untuk dianggap heading.
def looksLikeHeading(text: str) -> bool:
    letters = sum(character.isalpha() for character in text)
    return 3 <= len(text) <= maxHeadingChars and letters >= 3


# Mengubah PDF menjadi Markdown dan menolak PDF terkunci atau tanpa lapisan teks.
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
        # Memeriksa apakah ukuran font termasuk ukuran heading.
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
