# Parser DOCX menjadi Markdown.
import zipfile

from docx import Document
from docx.table import Table
from docx.text.paragraph import Paragraph

from arunikaSidecar.parsers.markdownBuilder import cleanInline, extractedDocument, markdownBuilder
from arunikaSidecar.runtimeAdapter import runtimeError


# Menentukan level heading dari nama gaya paragraf.
def headingLevel(styleName: str) -> int | None:
    if styleName == "Title":
        return 1
    if styleName.startswith("Heading "):
        number = styleName.removeprefix("Heading ").strip()
        return int(number) if number.isdigit() else None
    return None


# Mengubah DOCX menjadi Markdown: heading, daftar, paragraf, dan tabel.
def parseDocx(path: str) -> extractedDocument:
    try:
        document = Document(path)
    except (zipfile.BadZipFile, KeyError, ValueError) as error:
        raise runtimeError("parseFailed", f"this DOCX could not be opened: {error}")
    builder = markdownBuilder()
    firstHeading = None
    for item in document.iter_inner_content():
        if isinstance(item, Table):
            for row in item.rows:
                cells = [cleanInline(cell.text) for cell in row.cells]
                if any(cells):
                    builder.paragraph("| " + " | ".join(cells) + " |")
            continue
        if not isinstance(item, Paragraph):
            continue
        text = item.text
        if not text.strip():
            continue
        style = item.style.name if item.style is not None else ""
        level = headingLevel(style)
        if level is not None:
            builder.heading(level, text)
            firstHeading = firstHeading or cleanInline(text)
        elif style.startswith("List"):
            builder.listItem(text, ordered="Number" in style)
        else:
            builder.paragraph(text)
    title = document.core_properties.title or firstHeading
    return extractedDocument(builder.build(), title or None)
