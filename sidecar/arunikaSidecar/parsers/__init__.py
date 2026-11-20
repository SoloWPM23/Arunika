"""Parser per format sumber (SRC-01). `kind` mengikuti kolom sources.kind (Schema.md 3.3)."""

from arunikaSidecar.parsers.docxParser import parseDocx
from arunikaSidecar.parsers.epubParser import parseEpub
from arunikaSidecar.parsers.htmlParser import parseHtml
from arunikaSidecar.parsers.markdownBuilder import extractedDocument
from arunikaSidecar.parsers.pdfParser import parsePdf
from arunikaSidecar.parsers.textParser import parseMarkdown, parseText
from arunikaSidecar.runtimeAdapter import runtimeError

parsersByKind = {
    "pdf": parsePdf,
    "docx": parseDocx,
    "txt": parseText,
    "markdown": parseMarkdown,
    "epub": parseEpub,
    "html": parseHtml,
    # Teks yang ditempel dan catatan disimpan sebagai file .md (Schema.md 3.3).
    "pastedText": parseMarkdown,
    "note": parseMarkdown,
}


def extractDocument(path: str, kind: str) -> extractedDocument:
    parser = parsersByKind.get(kind)
    if parser is None:
        raise runtimeError("unsupportedContent", f"unsupported source kind: {kind}")
    document = parser(path)
    if not document.markdown.strip():
        raise runtimeError("unsupportedContent", "no text could be extracted from this source")
    return document
