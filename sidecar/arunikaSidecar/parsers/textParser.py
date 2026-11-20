"""Parser teks biasa dan Markdown (SRC-01, SRC-02, SRC-09)."""

import re

from arunikaSidecar.parsers.markdownBuilder import extractedDocument, markdownBuilder

headingLine = re.compile(r"^#{1,6}\s+(.+?)\s*#*\s*$")
paragraphSplit = re.compile(r"\n\s*\n")


def readText(path: str) -> str:
    """UTF-8 (dengan atau tanpa BOM), lalu cp1252 untuk file lama dari Windows."""
    with open(path, "rb") as file:
        data = file.read()
    for encoding in ("utf-8-sig", "cp1252"):
        try:
            return data.decode(encoding)
        except UnicodeDecodeError:
            continue
    return data.decode("utf-8", errors="replace")


def normalizeNewlines(text: str) -> str:
    return text.replace("\r\n", "\n").replace("\r", "\n")


def markdownToDocument(text: str) -> extractedDocument:
    """File .md disimpan apa adanya per blok; judul diambil dari heading pertama."""
    builder = markdownBuilder()
    title = None
    for block in paragraphSplit.split(normalizeNewlines(text)):
        if not block.strip():
            continue
        builder.raw(block.rstrip())
        match = headingLine.match(block.strip().splitlines()[0])
        if title is None and match:
            title = match.group(1)
    return extractedDocument(builder.build(), title)


def plainTextToDocument(text: str) -> extractedDocument:
    """Teks biasa: setiap blok yang dipisah baris kosong menjadi satu paragraf."""
    builder = markdownBuilder()
    for block in paragraphSplit.split(normalizeNewlines(text)):
        builder.paragraph(block)
    return extractedDocument(builder.build(), None)


def parseMarkdown(path: str) -> extractedDocument:
    return markdownToDocument(readText(path))


def parseText(path: str) -> extractedDocument:
    return plainTextToDocument(readText(path))
