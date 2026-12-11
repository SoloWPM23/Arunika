# Parser teks biasa dan Markdown.
import re

from arunikaSidecar.parsers.markdownBuilder import extractedDocument, markdownBuilder

headingLine = re.compile(r"^#{1,6}\s+(.+?)\s*#*\s*$")
paragraphSplit = re.compile(r"\n\s*\n")


# Membaca file teks sesuai BOM Unicode 16-bit, selain itu sebagai UTF-8 lalu cp1252.
def readText(path: str) -> str:
    with open(path, "rb") as file:
        data = file.read()
    if data.startswith((b"\xff\xfe", b"\xfe\xff")):
        return data.decode("utf-16", errors="replace")
    for encoding in ("utf-8-sig", "cp1252"):
        try:
            return data.decode(encoding)
        except UnicodeDecodeError:
            continue
    return data.decode("utf-8", errors="replace")


# Menyeragamkan baris baru menjadi \n.
def normalizeNewlines(text: str) -> str:
    return text.replace("\r\n", "\n").replace("\r", "\n")


# Menyimpan Markdown per blok dan mengambil judul dari heading pertama.
def markdownToDocument(text: str) -> extractedDocument:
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


# Mengubah setiap blok teks biasa menjadi paragraf.
def plainTextToDocument(text: str) -> extractedDocument:
    builder = markdownBuilder()
    for block in paragraphSplit.split(normalizeNewlines(text)):
        builder.paragraph(block)
    return extractedDocument(builder.build(), None)


# Membaca file Markdown menjadi dokumen.
def parseMarkdown(path: str) -> extractedDocument:
    return markdownToDocument(readText(path))


# Membaca file teks biasa menjadi dokumen.
def parseText(path: str) -> extractedDocument:
    return plainTextToDocument(readText(path))
